//! Queued Entity.add handles. One mission runtime owns the SCRIPT stream.
//! No Lua values are stored here: pending actions contain only typed data and
//! references whose state is resolved from the simulation's actual receipts.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};
use sta_sim::SimEvent;
use sta_sim::world::{EntityKind, NEUTRAL};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target, WormholeEdit};

use super::Ctx;
use super::entity_action::{AttrEdit, EntityAction, OrderIntent, TargetRef};
use super::entity_ref::{EntityRef, SpawnHandle, SpawnStatus};

#[derive(Default)]
pub(crate) struct SpawnStore {
    next: u64,
    outstanding: BTreeMap<u64, Rc<SpawnHandle>>,
    actions: Vec<QueuedAction>,
    /// Entities removed by the script since the last tick's receipts: (def, owner, place, label).
    /// A spawn of the same def for the same owner at the same place takes the label over.
    removed: Vec<(EntityId, ContentKey, PlayerId, Vec3, String)>,
    /// Entities the script removed since the last tick's receipts: gone to `EntityFinder` at once.
    killed: BTreeSet<EntityId>,
    /// Ids removed through `Entity.remove` that a host has not taken yet ([`take_removed`]).
    removed_log: Vec<EntityId>,
    /// What the script has just assigned, read back at once: the sim applies an edit on the next
    /// tick, the original's setters are synchronous (read from the executable, static). Keyed by
    /// the unit (or the pending request) and the attribute; a row of a resolved unit is valid in the
    /// view tick it was set in only.
    overlay: BTreeMap<(OverlayKey, &'static str), (u64, Overlay)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OverlayKey {
    Id(EntityId),
    Request(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Overlay {
    Num(f64),
    Text(String),
    /// A byte string kept as the script gave it (a wormhole's name).
    Bytes(Vec<u8>),
}

fn overlay_key(actor: &EntityRef) -> Option<OverlayKey> {
    match (actor.id(), actor) {
        (Some(id), _) => Some(OverlayKey::Id(id)),
        (None, EntityRef::Spawn(h)) if actor.pending() => Some(OverlayKey::Request(h.request)),
        _ => None,
    }
}

/// Remember an assignment for read-back until the sim's view shows it.
pub(super) fn overlay_set(c: &mut Ctx, actor: &EntityRef, attr: &'static str, value: Overlay) {
    if let Some(key) = overlay_key(actor) {
        let tick = c.view.tick;
        c.spawns.overlay.insert((key, attr), (tick, value));
    }
}

pub(super) fn overlay_get(c: &Ctx, actor: &EntityRef, attr: &'static str) -> Option<Overlay> {
    let key = overlay_key(actor)?;
    let (tick, value) = c.spawns.overlay.get(&(key, attr))?;
    (matches!(key, OverlayKey::Request(_)) || *tick == c.view.tick).then(|| value.clone())
}

/// The numeric overlay of an attribute, if any.
pub(super) fn overlay_num(c: &Ctx, actor: &EntityRef, attr: &'static str) -> Option<f64> {
    match overlay_get(c, actor, attr)? {
        Overlay::Num(v) => Some(v),
        Overlay::Text(_) | Overlay::Bytes(_) => None,
    }
}

/// Assign an attribute: held for a pending spawn, else queued as its sim edit now.
pub(super) fn assign(c: &mut Ctx, actor: &EntityRef, edit: AttrEdit) -> bool {
    let attr = edit.label();
    let value = edit.overlay();
    if !queue_action(c, actor.clone(), EntityAction::Attr(edit)) {
        return false;
    }
    if let Some(value) = value {
        overlay_set(c, actor, attr, value);
    }
    true
}

/// Spawns the script has asked for that the sim has not answered yet. `EntityFinder` lists them
/// after the live units: the original adds an entity at once, and scripts look it up right after
/// `Entity.add` (a Roots mission does, then sets its crew and shields).
pub(super) fn pending_spawns(c: &Ctx) -> Vec<Rc<SpawnHandle>> {
    c.spawns
        .outstanding
        .values()
        .filter(|h| matches!(h.state.get(), SpawnStatus::Queued | SpawnStatus::Submitted(_)))
        .filter(|h| !removed_pending(c, h.request))
        .cloned()
        .collect()
}

/// Whether the script has removed the pending spawn `request` already: the original adds and
/// removes at once, so `EntityFinder` no longer lists it, as it drops a removed live unit
/// ([`is_killed`]).
fn removed_pending(c: &Ctx, request: u64) -> bool {
    c.spawns.actions.iter().any(|q| {
        matches!(q.action, EntityAction::Remove) && matches!(&q.actor, EntityRef::Spawn(h) if h.request == request)
    })
}

/// Lists `id` as a scripted removal (a call the original performs silently), next to `Entity.remove`'s.
///
/// Only a unit alive at the call is listed: one that died on this very tick keeps its real death
/// effect. The list is bounded for a host that never takes it.
pub(crate) fn note_removed(c: &mut Ctx, id: EntityId) {
    const BOUND: usize = 4096;
    if c.alive(id).is_none() {
        return;
    }
    if c.spawns.removed_log.len() >= BOUND {
        c.spawns.removed_log.remove(0);
    }
    c.spawns.removed_log.push(id);
}

/// The ids the script removed with `Entity.remove` since the last call (a plain removal, as opposed
/// to a destruction the script causes on purpose: `A2.ExplodeNow`, damage or hull edits).
pub(crate) fn take_removed(c: &mut Ctx) -> Vec<EntityId> {
    std::mem::take(&mut c.spawns.removed_log)
}

/// Whether the script removed `id` since the last tick's receipts.
pub(super) fn is_killed(c: &Ctx, id: EntityId) -> bool {
    c.spawns.killed.contains(&id)
}

/// How near (squared, sim units) a spawn must be to a removed entity's place to replace it. The
/// script's position went through floating point on its way back.
const REPLACE_RADIUS_SQ: f64 = 1.0;

struct QueuedAction {
    actor: EntityRef,
    action: EntityAction,
}

/// [`queue_spawn_any_class`] with the rule of `Entity.add` on what the neutral owner may hold.
pub(super) fn queue_spawn(c: &mut Ctx, odf: ContentKey, owner: PlayerId, pos: Vec3) -> Result<EntityRef, &'static str> {
    queue_spawn_facing(c, odf, owner, pos, (Fixed::ZERO, Fixed::ONE))
}

pub(super) fn queue_spawn_facing(
    c: &mut Ctx, odf: ContentKey, owner: PlayerId, pos: Vec3, heading: (Fixed, Fixed),
) -> Result<EntityRef, &'static str> {
    // Neutral is the owner of what no team plays: resources and the map's
    // fixtures (props: gates, wormholes, background objects), as the core
    // classifies them (explicit resource metadata counts as a resource). Craft
    // and stations need a player: a neutral one would have no one to order it.
    if owner == NEUTRAL
        && c.content.as_ref().and_then(|content| content.unit(odf)).is_some_and(|def| {
            matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station | EntityKind::Projectile)
                && def.resource.is_none()
        })
    {
        return Err("Entity.add neutral ownership requires a resource or a prop definition");
    }
    queue_spawn_at(c, odf, owner, pos, heading, None)
}

/// Queue a spawn for a player or the neutral owner, whatever the definition's class. Armada I's
/// `BuildObject` puts story craft and stations on team 0 (read from data).
pub(super) fn queue_spawn_any_class(c: &mut Ctx, odf: ContentKey, owner: PlayerId, pos: Vec3) -> Result<EntityRef, &'static str> {
    queue_spawn_at(c, odf, owner, pos, (Fixed::ZERO, Fixed::ONE), None)
}

/// `ReplaceObject`: on the Fleet Operations hook profiles the hook's replacement
/// ([`Edit::ScriptReplace`]: the label and a replacement link carry over, other handles follow),
/// elsewhere the stock removal and spawn ([`Edit::A1ReplaceRequest`]).
pub(super) fn queue_replacement(c: &mut Ctx, odf: ContentKey, old: EntityId) -> Result<EntityRef, &'static str> {
    let unit = c.alive(old).ok_or("replacement requires a live object")?;
    queue_spawn_at(c, odf, unit.owner, c.placed(old, unit.pos), unit.heading, Some(old))
}

/// Whether `ReplaceObject` is the Fleet Operations hook's ([`queue_replacement`]).
pub(super) fn hook_replaces(c: &Ctx) -> bool {
    c.content.as_ref().is_some_and(|db| db.profile().has_fo_hook())
}

fn queue_spawn_at(c: &mut Ctx, odf: ContentKey, owner: PlayerId, pos: Vec3, heading: (Fixed, Fixed), replace: Option<EntityId>) -> Result<EntityRef, &'static str> {
    if !owner.is_player() && owner != NEUTRAL {
        return Err("Entity.add requires a player slot 0..7 or the neutral owner");
    }
    let content = c.content.as_ref().ok_or("Entity.add requires content")?;
    let def = content.unit(odf).ok_or("Entity.add requires a unit definition")?;
    // This is request data for getters, not a unit inserted in the world.
    // Its NONE id must never be emitted in a command or exposed as a real ID.
    let hint = sta_sim::world::Entity::from_def(def, content.features(), owner, pos, heading).view();
    let class_label = def.stats.label.clone();
    let request = c.spawns.next.checked_add(1).ok_or("spawn request ids exhausted")?;
    let hooked = hook_replaces(c);
    let edit = match replace {
        Some(old) if hooked => Edit::ScriptReplace { request, old, odf },
        Some(old) => Edit::A1ReplaceRequest { request, old, odf },
        None => Edit::SpawnRequest { request, odf, player: owner, pos, heading },
    };
    let seq = c.try_push(PlayerId::SCRIPT, CommandKind::Edit(edit))?;
    // MMM scripts replace a unit with `Entity.remove(u) ; Entity.add(u.odf, owner, u.position)` and
    // go on to find it by its map label. The label belongs to the place the unit held, so the
    // replacement takes it (rule inferred from a shipped Roots mission, not measured on the original).
    let near = |a: Vec3, b: Vec3| {
        let (dx, dz) = (f64::from(a.x.to_f32()) - f64::from(b.x.to_f32()), f64::from(a.z.to_f32()) - f64::from(b.z.to_f32()));
        dx * dx + dz * dz < REPLACE_RADIUS_SQ
    };
    let inherit_label = if replace.is_none() {
        c.spawns.removed.iter()
            .position(|(_, def, who, at, _)| *def == odf && *who == owner && near(*at, pos))
            .map(|i| {
                let (old, _, _, _, label) = c.spawns.removed.remove(i);
                (old, label)
            })
            // Else the class `label`, as every object made without a label takes it (read from
            // the executables, static, Armada I and II). The old id is none: nothing to move.
            .or_else(|| class_label.map(|label| (EntityId::NONE, label)))
    } else if hooked {
        // The hook's replacement takes the old object's label.
        replace.and_then(|old| c.labels.get(&old).map(|label| (old, label.clone())))
    } else {
        None
    };
    let handle = Rc::new(SpawnHandle {
        request,
        seq,
        hint,
        state: Cell::new(SpawnStatus::Queued),
        inherit_label,
    });
    c.spawns.next = request;
    c.spawns.outstanding.insert(request, handle.clone());
    Ok(EntityRef::Spawn(handle))
}

/// The label table learns the units it sees for the first time: one nothing labelled takes its
/// class `label`, as every object the engine constructs does (a yard's or a constructor's product
/// included), so `GetHandle` finds it by that label (read from the executables, static, every
/// game). A spawn receipt's own label replaces it afterwards.
pub(crate) fn note_class_labels(c: &mut Ctx) {
    let Some(db) = c.content.clone() else { return };
    let fresh: Vec<(EntityId, sta_core::ContentKey)> = c.view.units.iter().filter(|u| c.fresh.contains(&u.id)).map(|u| (u.id, u.def)).collect();
    for (id, def) in fresh {
        if c.labels.contains_key(&id) {
            continue;
        }
        if let Some(label) = db.unit(def).and_then(|def| def.stats.label.clone()) {
            c.labels.insert(id, label);
        }
    }
}

/// Queue a mining or trading station's `buildFreighter` ([`Edit::BuildFreighter`]): a pending
/// handle like a spawn's, which the receipt resolves. `odf` is the station's free freighter.
pub(super) fn queue_freighter(c: &mut Ctx, station: EntityId, odf: ContentKey) -> Result<EntityRef, &'static str> {
    let unit = c.alive(station).ok_or("buildFreighter requires a live station")?;
    let (owner, pos, heading) = (unit.owner, unit.pos, unit.heading);
    let content = c.content.as_ref().ok_or("buildFreighter requires content")?;
    let def = content.unit(odf).ok_or("buildFreighter requires a unit definition")?;
    // Request data for getters until the receipt: at the station, where the sim puts it at the dock.
    let hint = sta_sim::world::Entity::from_def(def, content.features(), owner, pos, heading).view();
    let inherit_label = def.stats.label.clone().map(|label| (EntityId::NONE, label));
    let request = c.spawns.next.checked_add(1).ok_or("spawn request ids exhausted")?;
    let seq = c.try_push(PlayerId::SCRIPT, CommandKind::Edit(Edit::BuildFreighter { request, station }))?;
    let handle = Rc::new(SpawnHandle { request, seq, hint, state: Cell::new(SpawnStatus::Queued), inherit_label });
    c.spawns.next = request;
    c.spawns.outstanding.insert(request, handle.clone());
    Ok(EntityRef::Spawn(handle))
}

/// Mark only requests actually drained to the host as submitted. A queued
/// handle cannot accidentally consume a receipt that predates its command.
pub(super) fn drain(c: &mut Ctx) -> Vec<Command> {
    for seat in c.roots.take_forced_travel() {
        c.edit(Edit::Wormhole(sta_sim::command::WormholeEdit::Travel(seat, true)));
    }
    let commands = std::mem::take(&mut c.commands);
    for command in &commands {
        if command.player != PlayerId::SCRIPT {
            continue;
        }
        let CommandKind::Edit(Edit::SpawnRequest { request, .. } | Edit::A1ReplaceRequest { request, .. } | Edit::ScriptReplace { request, .. } | Edit::BuildFreighter { request, .. }) = &command.kind else {
            continue;
        };
        if let Some(handle) = c.spawns.outstanding.get(request)
            && handle.seq == command.seq
            && handle.state.get() == SpawnStatus::Queued
        {
            handle.state.set(SpawnStatus::Submitted(c.view.tick));
        }
    }
    commands
}

pub(super) fn queue_action(c: &mut Ctx, actor: EntityRef, action: EntityAction) -> bool {
    let mut references = action.dependencies();
    references.push(&actor);
    if references.iter().any(|r| r.id().is_none() && !r.pending()) {
        c.unsupported("pending entity action: failed spawn");
        return false;
    }
    // Once an actor waits for a reference, later intents stay behind it.
    // Otherwise an older deferred Attack could override a newer Stop.
    let blocked = c.spawns.actions.iter().any(|q| q.actor.same_entity(&actor));
    if references.iter().any(|r| r.pending()) || blocked {
        c.spawns.actions.push(QueuedAction { actor, action });
        return true;
    }
    dispatch(c, actor, action)
}

/// Called after replacing the view/events, before any Lua callbacks. WorldSource
/// must deliver the complete events of a submitted batch on the next view.
pub(super) fn process(c: &mut Ctx) {
    c.spawns.removed.clear();
    c.spawns.killed.clear();
    let tick = c.view.tick;
    c.spawns.overlay.retain(|(key, _), (set, _)| match key {
        OverlayKey::Id(_) => *set >= tick,
        OverlayKey::Request(_) => true,
    });
    let mut receipts: BTreeMap<u64, Vec<EntityId>> = BTreeMap::new();
    let mut ids: BTreeMap<EntityId, usize> = BTreeMap::new();
    let mut rejected = BTreeSet::new();
    for event in &c.events {
        match *event {
            SimEvent::ScriptSpawned { request, id } => {
                receipts.entry(request).or_default().push(id);
                *ids.entry(id).or_default() += 1;
            }
            SimEvent::Rejected {
                player: PlayerId::SCRIPT,
                seq,
            } => {
                rejected.insert(seq);
            }
            _ => {}
        }
    }
    for token in receipts.keys() {
        let expected = c
            .spawns
            .outstanding
            .get(token)
            .is_some_and(|h| matches!(h.state.get(), SpawnStatus::Submitted(t) if c.view.tick > t));
        if !expected {
            c.unsupported("Entity.add: unexpected spawn receipt");
        }
    }
    let outstanding: Vec<_> = c.spawns.outstanding.values().cloned().collect();
    for handle in outstanding {
        let SpawnStatus::Submitted(tick) = handle.state.get() else {
            continue;
        };
        if c.view.tick <= tick {
            continue;
        }
        let receipt = receipts.get(&handle.request);
        let failure = rejected.contains(&handle.seq);
        let resolved = match receipt.map(Vec::as_slice) {
            Some([id]) if !failure && *id != EntityId::NONE && ids.get(id) == Some(&1) => Some(*id),
            _ => None,
        };
        match resolved {
            Some(id) => {
                // Keep the actual ID even if a later command killed it in
                // this tick. Liveness comes from the view; actions below drop.
                handle.state.set(SpawnStatus::Resolved(id));
                if let Some((old, label)) = &handle.inherit_label {
                    c.labels.remove(old);
                    c.labels.insert(id, label.clone());
                }
            }
            None => {
                handle.state.set(SpawnStatus::Failed);
                c.unsupported(if failure {
                    "Entity.add: spawn rejected"
                } else {
                    "Entity.add: missing or conflicting spawn receipt"
                });
            }
        }
        c.spawns.outstanding.remove(&handle.request);
        c.spawns.overlay.retain(|(k, _), _| *k != OverlayKey::Request(handle.request));
    }
    for queued in std::mem::take(&mut c.spawns.actions) {
        let mut references = queued.action.dependencies();
        references.push(&queued.actor);
        if references.iter().any(|r| r.id().is_none() && !r.pending()) {
            c.unsupported("pending entity action: failed spawn");
        } else if references.iter().any(|r| r.pending())
            || c.spawns.actions.iter().any(|q| q.actor.same_entity(&queued.actor))
        {
            c.spawns.actions.push(queued);
        } else if references.iter().any(|r| r.id().is_none_or(|id| c.alive(id).is_none())) {
            c.unsupported("pending entity action: entity no longer alive");
        } else {
            dispatch(c, queued.actor, queued.action);
        }
    }
}

fn edit(c: &mut Ctx, value: Edit) -> bool {
    match c.try_push(PlayerId::SCRIPT, CommandKind::Edit(value)) {
        Ok(_) => true,
        Err(reason) => {
            c.unsupported(reason);
            false
        }
    }
}

fn dispatch(c: &mut Ctx, actor: EntityRef, action: EntityAction) -> bool {
    let Some(id) = actor.id() else { return false };
    match action {
        EntityAction::Remove => {
            let row = c.alive(id).and_then(|u| c.labels.get(&id).map(|l| (id, u.def, u.owner, u.pos, l.clone())));
            let queued = edit(c, Edit::Remove(id));
            if queued {
                c.spawns.killed.insert(id);
                note_removed(c, id);
                c.spawns.removed.extend(row);
            }
            queued
        }
        EntityAction::Invincible(on) => edit(c, Edit::Invincible(id, on)),
        EntityAction::ForceOntoMap(enabled) => {
            if c.alive(id).is_none() { return false; }
            match super::edit_feedback::queue(c, "Entity.forceOntoMap", Edit::ForceOntoMap { id, enabled }) {
                Ok(()) => true,
                Err(_) => {
                    c.unsupported("Entity.forceOntoMap: command could not be queued");
                    false
                }
            }
        }
        EntityAction::PerceivedTeam(to) => {
            if c.alive(id).is_none() { return false; }
            match super::edit_feedback::queue(c, "Entity.perceivedTeam", Edit::PerceivedTeam(id, to)) {
                Ok(()) => true,
                Err(_) => {
                    c.unsupported("Entity.perceivedTeam: command could not be queued");
                    false
                }
            }
        }
        EntityAction::Cloak(on) => c.order(id, |units| Order::Cloak { units, on }),
        // The MMM binding calls the engine routine directly: no craft, dying or special-forces
        // check, and nothing without a cloaking device (read from the executable, static).
        EntityAction::ImmediateCloak => {
            let has = c.alive(id).and_then(|u| Some((c.content.as_deref()?, u.def)))
                .and_then(|(db, def)| db.unit(def).map(|d| (db, d)))
                .is_some_and(|(db, d)| sta_sim::specials::cloak_def(db, d).is_some());
            has && edit(c, Edit::ImmediateCloak(id))
        }
        EntityAction::Explode => c.alive(id).is_some() && edit(c, Edit::Kill(id)),
        EntityAction::Attr(attr) => {
            if c.alive(id).is_none() {
                c.unsupported(&format!("{}: entity not alive", attr.label()));
                return false;
            }
            let queued = super::edit_feedback::queue(c, attr.label(), attr.edit(id)).is_ok();
            if !queued {
                c.unsupported(&format!("{}: command could not be queued", attr.label()));
            } else {
                if let Some(value) = attr.overlay() {
                    overlay_set(c, &EntityRef::Existing(id), attr.label(), value);
                }
            }
            queued
        }
        // As the A2 calls: only between live wormholes (`wormhole_obj`), anything else is ignored.
        EntityAction::WormholeLink(other) => {
            let gate = |c: &Ctx, id| c.alive(id).and_then(|u| c.def(u)).is_some_and(|d| d.class.0 == "wormhole_obj");
            match other.id() {
                Some(other) if gate(c, id) && gate(c, other) => {
                    super::edit_feedback::queue(c, "Entity.link", Edit::Wormhole(WormholeEdit::Link(id, other))).is_ok()
                }
                _ => false,
            }
        }
        EntityAction::WormholeExpireOnClose => {
            let gate = c.alive(id).and_then(|u| c.def(u)).is_some_and(|d| d.class.0 == "wormhole_obj");
            gate && super::edit_feedback::queue(c, "Entity.expireOnClose", Edit::Wormhole(WormholeEdit::ExpireOnClose(id))).is_ok()
        }
        EntityAction::SelfOrder(intent) => {
            let craft = c.alive(id).is_some_and(|unit| super::a2::queries::engine_craft(c, unit));
            craft && dispatch(c, EntityRef::Existing(id), EntityAction::Order(intent))
        }
        EntityAction::Order(intent) => match intent {
            OrderIntent::Move { to, queue } => c.order(id, |units| Order::Move { units, to, queue, mode: None }),
            OrderIntent::MoveWarp { to, queue } => c.order(id, |units| Order::MoveWarp { units, to, queue, mode: None }),
            // As `Goto` along a path: the first leg asks for warp under GO_WARP, the rest queue.
            OrderIntent::Path { points, warp } => points.into_iter().enumerate().all(|(n, to)| {
                if warp && n == 0 {
                    c.order(id, |units| Order::MoveWarp { units, to, queue: false, mode: None })
                } else {
                    c.order(id, |units| Order::Move { units, to, queue: n > 0, mode: None })
                }
            }),
            OrderIntent::Patrol { points } => c.order(id, |units| Order::Patrol { units, points }),
            OrderIntent::AttackPoint { at } => c.order(id, |units| Order::AttackPoint { units, at }),
            // The engine sets the special-weapon level only while the match allows automatic special
            // weapons, on by default; STA64 has no such option yet and plays the default.
            OrderIntent::Engine(command) => command.orders(id).into_iter().all(|order| c.order(id, |_| order)),
            OrderIntent::Stop => c.order(id, |units| Order::Stop { units }),
            OrderIntent::Attack { target } => match target.id() {
                Some(target) => c.order(id, |units| Order::Attack { units, target }),
                None => false,
            },
            OrderIntent::Mine { node: None } => c.order(id, |units| Order::Mine { units, node: EntityId::NONE }),
            OrderIntent::MineSelf => c.order(id, |units| Order::Mine { units, node: id }),
            OrderIntent::Mine { node: Some(node) } => match node.id() {
                Some(node) => c.order(id, |units| Order::Mine { units, node }),
                None => false,
            },
            OrderIntent::Special { slot, target } => {
                let target = match target {
                    TargetRef::None => Target::None,
                    TargetRef::Point(p) => Target::Point(p),
                    TargetRef::Entity(e) => match e.id() {
                        Some(id) => Target::Entity(id),
                        None => return false,
                    },
                };
                c.order(id, |units| Order::Special { units, slot, target })
            }
            // The engine's setter, called directly: no owner check and no Stop.
            OrderIntent::SetAutonomy { kind, level } => {
                let order = Order::Autonomy { units: vec![id], kind, level };
                match c.try_push(PlayerId::SCRIPT, CommandKind::Order(order)) {
                    Ok(_) => true,
                    Err(reason) => {
                        c.unsupported(reason);
                        false
                    }
                }
            }
        },
    }
}

#[cfg(test)]
mod tests;
