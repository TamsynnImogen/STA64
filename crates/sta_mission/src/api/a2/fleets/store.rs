//! The fleets of one mission: membership, the per-tick weeding and the orders a fleet gives.
//!
//! Rules (read from the Armada II executable, static; not measured):
//!
//! - Every AI tick, independent of any team's AI switch, each fleet in creation order first drops
//!   the members that are gone, dying, not a craft or on another team than the fleet, then runs
//!   its stage. A fleet with no member at that point is deleted, also one made and not yet filled.
//! - `AddShip` does nothing for a handle that names no live craft. A ship already in a fleet
//!   (this one too) leaves it first; the fleet's team becomes the added ship's. No order is given.
//! - A fleet move is one group move of all its members: the formation the stage asks for, then
//!   a move (`TryToWarp` chooses a warp move) whose followers keep their slot
//!   (`SetStayInFormationWhileMoving(true)`, the default) or fly the leader's route at their own
//!   speed. Leader choice, speed matching and warp follow the sim's group record (ADR 0011).
//!
//! - A member leaves its fleet when the player orders it to move alone (a single-ship move or warp
//!   move from a seat the computer does not run; a script's own move does not count), and in Roots
//!   also on a build, mine or colonize order, or, for a ship of a team the computer does not run,
//!   a repair, search-and-destroy or scout order.
//! - The fleet's leader is the movement group's leader of its last send, kept after the move.
//!   A member on an attack order whose target is not its leader's (or that has no live leader)
//!   leaves the fleet on the second such check in a row; the check runs only below a movement
//!   autonomy (stock: not at high; Roots: only at low).
//! - When the leader is lost while a stay-in-formation send is under way, the new leader stops
//!   and the others take their slots on it: the fleet halts where it is (the engine's leader
//!   replacement does not send a script fleet's move again; that the fleet then halts is inferred)
//!   until its stage machine sends it again.
//!   STA64 makes that halt one formation move to the new leader's position. A player's group
//!   instead goes on under its new leader (ADR 0011 G9).
//!
//! STA64 runs the fleets once per mission tick, before the script's own step, so a destination
//! set by the script acts on the next tick as in the original. A member that is a `BuildObject`
//! handle still being built stays in the fleet and joins the next send once built; one whose
//! spawn failed is dropped (the original's handle is 0 then, `AddShip` a no-op).

use std::collections::BTreeMap;

use mlua::Lua;
use sta_core::{EntityId, PlayerId};
use sta_sim::command::{CommandKind, MoveMode, Order};
use sta_sim::view::{Relation, UnitFlags};
use sta_sim::world::EntityKind;
use sta_sim::attrs::{OrderRow, RepairJob};
use sta_sim::command::Edit;
use sta_sim::{OrderedKind, SimEvent};

use super::super::conditions::derelict;
use super::super::dll_objects::{self, Named};
use super::rules::{FleetRules, List, ticks};
use super::stages;
use crate::api::{Ctx, Shared, pos_f64, to_vec3};

pub(super) type P3 = (f64, f64, f64);

/// The fleet classes a script can make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Move,
    Siege,
    Attack,
    Defend,
}

impl Kind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Kind::Move => "MoveFleet",
            Kind::Siege => "SiegeFleet",
            Kind::Attack => "AttackFleet",
            Kind::Defend => "DefendFleet",
        }
    }
}

/// Where a fleet is in its stage machine. Each class uses its own subset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Idle,
    /// Move fleet: on its way.
    Transit,
    /// Siege and defend fleets: gathering at the rally point; attack fleet: the wait before
    /// moving in.
    Rally,
    /// Siege fleet: breaking through the defences around the rally point.
    Breach,
    /// Siege fleet: at the destination (never left); attack fleet: fighting.
    Attack,
    /// Siege fleet: no ship to assault with, gather again; defend fleet: guarding.
    Defense,
    /// Attack fleet: moving in.
    MoveIn,
}

/// A siege fleet's defence list and the defence it works on.
#[derive(Debug, Clone, Default)]
pub(super) struct Breach {
    pub list: Vec<EntityId>,
    pub index: usize,
    /// Whether the current defence was given to the assault ships.
    pub assigned: bool,
    pub spotter: Option<(EntityId, EntityId)>,
    pub built_at: Option<u64>,
}

#[derive(Debug, Clone)]
pub(super) struct Fleet {
    pub kind: Kind,
    pub team: Option<PlayerId>,
    /// Entity ids, or `BuildObject` tokens still being built, in `AddShip` order.
    pub members: Vec<u32>,
    pub dest: P3,
    pub dest_set: bool,
    pub warp: bool,
    pub stay: bool,
    pub formation: i64,
    pub stage: Stage,
    pub since: u64,
    /// The attack and defend fleets' second clock (time in stage, last reposition).
    pub mark: u64,
    pub rally: P3,
    pub breach: Breach,
    /// The last victim that called defenders, and when.
    pub defended: Option<(EntityId, u64)>,
    /// Defend fleet: the allied stations it guards, and when the list was built.
    pub stations: Vec<EntityId>,
    pub stations_at: Option<u64>,
    /// The leader of the last send (kept after the move ends; a new one on its loss).
    pub leader: Option<EntityId>,
    /// Failed leader checks in a row of members on an attack order.
    pub strikes: BTreeMap<EntityId, u8>,
}

impl Fleet {
    fn new(kind: Kind) -> Fleet {
        Fleet {
            kind,
            team: None,
            members: Vec::new(),
            dest: (0.0, 0.0, 0.0),
            dest_set: false,
            warp: true,
            stay: true,
            // The move fleet starts in the column formation, the others in formation 0.
            formation: if kind == Kind::Move { 1 } else { 0 },
            stage: Stage::Idle,
            since: 0,
            mark: 0,
            rally: (0.0, 0.0, 0.0),
            breach: Breach::default(),
            defended: None,
            stations: Vec::new(),
            stations_at: None,
            leader: None,
            strikes: BTreeMap::new(),
        }
    }
}

/// A live member as one tick sees it.
#[derive(Debug, Clone)]
pub(super) struct Live {
    pub id: EntityId,
    pub pos: P3,
    pub list: List,
    /// Movement autonomy, 0 low.
    pub autonomy: u8,
    /// Not derelict and engines on: may spot.
    pub can_spot: bool,
    pub sensor: f64,
}

#[derive(Default)]
pub(super) struct Store {
    next: u32,
    pub fleets: BTreeMap<u32, Fleet>,
    /// The last enemy hit each object took (game clock tick) and by whom.
    pub hits: BTreeMap<EntityId, (u64, EntityId)>,
}

pub(super) type St = std::rc::Rc<std::cell::RefCell<Store>>;

impl Store {
    pub(super) fn create(&mut self, kind: Kind) -> u32 {
        self.next += 1;
        self.fleets.insert(self.next, Fleet::new(kind));
        self.next
    }

    /// Take `raw` out of every fleet; `true` when one held it.
    pub(super) fn remove_everywhere(&mut self, lua: &Lua, raw: u32) -> bool {
        let id = canonical(lua, raw);
        let mut found = false;
        for f in self.fleets.values_mut() {
            let before = f.members.len();
            f.members.retain(|m| canonical(lua, *m) != id);
            found |= f.members.len() != before;
        }
        found
    }
}

/// A handle as the fleet compares it: a built token is its entity id.
pub(super) fn canonical(lua: &Lua, raw: u32) -> u32 {
    match dll_objects::named(lua, raw) {
        Named::Id(id) => id.0,
        Named::Pending(_) | Named::Nothing => raw,
    }
}

/// Whether `c` sees a live craft (or station: the engine's craft class holds both) with this id.
pub(super) fn live_craft(c: &Ctx, id: EntityId) -> Option<PlayerId> {
    let unit = c.alive(id)?;
    let kind_ok = c.def(unit).is_none_or(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station));
    kind_ok.then_some(unit.owner)
}

/// The team a handle would give the fleet, if `AddShip` accepts it.
pub(super) fn joining_team(lua: &Lua, c: &Ctx, raw: u32) -> Option<PlayerId> {
    match dll_objects::named(lua, raw) {
        Named::Id(id) => live_craft(c, id),
        Named::Pending(handle) => Some(handle.hint.owner),
        Named::Nothing => None,
    }
}

/// Run every fleet once (the host calls this each mission tick, before the script's step).
pub(crate) fn tick(lua: &Lua, ctx: &Shared) {
    let Some(st) = lua.app_data_ref::<St>().map(|s| s.clone()) else { return };
    let mut store = st.borrow_mut();
    let mut c = ctx.borrow_mut();
    let now = c.view.clock;
    // Only a registered hit by an enemy of the object's team counts (`SimEvent::enemy_hit`).
    let enemies = |target: EntityId, by: EntityId| {
        let (of, from) = c.view.unit(target).zip(c.view.unit(by))?;
        Some(c.relation(of.owner, from.owner) == Relation::Enemy)
    };
    for (target, by) in c.events.iter().filter_map(|e| e.enemy_hit(c.content.as_deref(), enemies)) {
        store.hits.insert(target, (now, by));
    }
    // Only the longest window is ever asked for.
    let keep = ticks(30.0);
    store.hits.retain(|_, (at, _)| now.saturating_sub(*at) <= keep);
    let rules = FleetRules::for_profile(c.content.as_deref().map(|db| db.profile()).unwrap_or_default());
    let leaving = leavers(&c, &rules);
    let ids: Vec<u32> = store.fleets.keys().copied().collect();
    for fid in ids {
        let Some(mut fleet) = store.fleets.remove(&fid) else { continue };
        fleet.members.retain(|&raw| !leaving.contains(&EntityId(canonical(lua, raw))));
        weed(lua, &c, &mut fleet);
        if fleet.members.is_empty() {
            continue; // deleted: later calls on it do nothing
        }
        let mut live = live_members(lua, &c, &fleet);
        if !live.is_empty() {
            let mut t = Turn { c: &mut c, rules: &rules, now, hits: &store.hits, fid };
            follow_leader(&mut t, &mut fleet, &live);
            let dropped = drop_outs(&t, &mut fleet, &live);
            if !dropped.is_empty() {
                fleet.members.retain(|&raw| !dropped.contains(&EntityId(canonical(lua, raw))));
                live.retain(|l| !dropped.contains(&l.id));
            }
            if !live.is_empty() {
                stages::run(&mut t, &mut fleet, &live);
            }
        }
        store.fleets.insert(fid, fleet);
    }
}

/// Whether the computer runs `seat`: the AI hub's answer; without a hub every seat but the
/// mission's own player.
fn computer(c: &Ctx, seat: PlayerId) -> bool {
    match crate::api::state_queries::ai_state(c, seat) {
        Some((ai, _)) => ai,
        None => seat != c.seat,
    }
}

/// The craft an order accepted in the last tick takes out of their fleets (read from the
/// executables, static): the engine turns the player's single-ship move or warp move into its own
/// command, which leaves the fleet; a script's move and a fleet's send do not. Roots' order intake
/// also takes a ship out on build, mine, colonize and an order into a wormhole, and one of a team the computer does not run
/// on repair, search-and-destroy and scout.
fn leavers(c: &Ctx, rules: &FleetRules) -> Vec<EntityId> {
    let ordered: Vec<(Vec<EntityId>, PlayerId, OrderedKind, bool)> = c
        .events
        .iter()
        .filter_map(|e| match e {
            SimEvent::Ordered { units, player, kind, by_script, .. } => Some((units.clone(), *player, *kind, *by_script)),
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for (units, player, kind, by_script) in ordered {
        match kind {
            OrderedKind::Move | OrderedKind::MoveWarp => {
                if !by_script && player.is_player() && !computer(c, player) {
                    out.extend(units);
                }
            }
            OrderedKind::Build | OrderedKind::Mine | OrderedKind::Colonize | OrderedKind::Wormhole if rules.leave_on_work_orders => out.extend(units),
            OrderedKind::Repair | OrderedKind::SearchAndDestroy | OrderedKind::Scout if rules.leave_on_work_orders => {
                out.extend(units.into_iter().filter(|id| c.unit(*id).is_some_and(|u| !computer(c, u.owner))));
            }
            _ => {}
        }
    }
    out
}

fn order_row(c: &Ctx, id: EntityId) -> Option<OrderRow> {
    let rows = &c.view.attrs.order_rows;
    rows.binary_search_by_key(&id, |r| r.unit).ok().map(|i| rows[i])
}

/// Keep the fleet's leader: the movement group's while a send is under way (with several
/// clusters the last member's group, as the engine's last cluster wins). A lost leader is
/// replaced, and a stay-in-formation send under way halts on the new one.
fn follow_leader(t: &mut Turn<'_>, f: &mut Fleet, live: &[Live]) {
    let grouped = live
        .iter()
        .rev()
        .find_map(|l| order_row(t.c, l.id).and_then(|r| r.leader))
        .filter(|leader| live.iter().any(|l| l.id == *leader));
    let lost = f.leader.is_some_and(|leader| !live.iter().any(|l| l.id == leader));
    if lost {
        let new = grouped.unwrap_or(live[0].id);
        f.leader = Some(new);
        if grouped.is_some() && f.stay && live.len() > 1 {
            let at = live.iter().find(|l| l.id == new).map_or(live[0].pos, |l| l.pos);
            t.halt(live, at);
        }
    } else if grouped.is_some() {
        f.leader = grouped;
    }
}

/// The members on an attack order that fail the leader check a second time in a row.
fn drop_outs(t: &Turn<'_>, f: &mut Fleet, live: &[Live]) -> Vec<EntityId> {
    let leader = f.leader.filter(|leader| live.iter().any(|l| l.id == *leader));
    let leader_target = leader.and_then(|id| order_row(t.c, id)).and_then(|r| r.attack);
    f.strikes.retain(|id, _| live.iter().any(|l| l.id == *id));
    let mut out = Vec::new();
    for l in live {
        let Some(target) = order_row(t.c, l.id).and_then(|r| r.attack) else { continue };
        if l.autonomy >= t.rules.sync_below_autonomy {
            continue;
        }
        if Some(l.id) == leader || (leader.is_some() && leader_target == Some(target)) {
            f.strikes.remove(&l.id);
            continue;
        }
        let n = f.strikes.entry(l.id).or_default();
        *n += 1;
        if *n >= 2 {
            f.strikes.remove(&l.id);
            out.push(l.id);
        }
    }
    out
}

/// Whether a defender is busy with a repair the engine does not take it off: repairing another
/// ship always, on its way to a yard under the Fleet Operations hook.
pub(super) fn repair_busy(t: &Turn<'_>, id: EntityId) -> bool {
    match order_row(t.c, id).map_or(RepairJob::None, |r| r.repair) {
        RepairJob::RepairingOther => true,
        RepairJob::GettingRepaired => t.rules.defender_skips_repair_trip,
        _ => false,
    }
}

/// Drop the members that are gone, dying, not a craft or on another team; built tokens become
/// their ids. A derelict member stays: the removal tests of the script fleet classes do not read
/// the derelict state, only the player's own fleets do (read from the executable, static).
fn weed(lua: &Lua, c: &Ctx, f: &mut Fleet) {
    let team = f.team;
    f.members = std::mem::take(&mut f.members)
        .into_iter()
        .filter_map(|raw| match dll_objects::named(lua, raw) {
            Named::Id(id) => (live_craft(c, id).is_some() && live_craft(c, id) == team).then_some(id.0),
            Named::Pending(handle) => (Some(handle.hint.owner) == team).then_some(raw),
            Named::Nothing => None,
        })
        .collect();
}

fn live_members(lua: &Lua, c: &Ctx, f: &Fleet) -> Vec<Live> {
    f.members
        .iter()
        .filter_map(|&raw| match dll_objects::named(lua, raw) {
            Named::Id(id) => c.alive(id),
            Named::Pending(_) | Named::Nothing => None,
        })
        .map(|u| {
            let def = c.def(u);
            let letter = def.and_then(|d| d.stats.ship_type.as_deref()).and_then(|s| s.chars().next()).map(|ch| ch.to_ascii_uppercase());
            Live {
                id: u.id,
                pos: pos_f64(u.pos),
                list: List::of(letter, def.map_or("", |d| d.class.0.as_str())),
                autonomy: u.autonomy.map_or(2, |a| a[0]),
                can_spot: !derelict::latched(u) && !u.flags.contains(UnitFlags::ENGINES_OFF),
                sensor: def.map_or(0.0, |d| d.sensor.to_f32() as f64),
            }
        })
        .collect()
}

/// What one fleet's stage step may read and write.
pub(super) struct Turn<'a> {
    pub c: &'a mut Ctx,
    pub rules: &'a FleetRules,
    pub now: u64,
    pub hits: &'a BTreeMap<EntityId, (u64, EntityId)>,
    pub fid: u32,
}

impl Turn<'_> {
    pub(super) fn elapsed(&self, since: u64, seconds: f64) -> bool {
        self.now.saturating_sub(since) >= ticks(seconds)
    }

    /// Whether `id` was hit within the last `seconds`, and by whom.
    pub(super) fn hit_within(&self, id: EntityId, seconds: f64) -> Option<EntityId> {
        let (at, by) = *self.hits.get(&id)?;
        (self.now.saturating_sub(at) <= ticks(seconds)).then_some(by)
    }

    pub(super) fn relation(&self, from: PlayerId, to: PlayerId) -> Relation {
        self.c.relation(from, to)
    }

    /// Queue `order` for `units` as their owner (all members share the fleet's team), or as the
    /// script when that owner is no player seat or is out of the game.
    pub(super) fn order(&mut self, units: Vec<EntityId>, make: impl FnOnce(Vec<EntityId>) -> Order) {
        let Some(&first) = units.first() else { return };
        let owner = self.c.unit(first).map(|u| u.owner).unwrap_or(PlayerId::SCRIPT);
        let out = self.c.view.players.iter().any(|p| p.id == owner && p.eliminated);
        let from = if owner.is_player() && !out { owner } else { PlayerId::SCRIPT };
        if let Err(why) = self.c.try_push(from, CommandKind::Order(make(units))) {
            self.c.unsupported(&format!("fleet order: {why}"));
        }
    }

    /// The fleet's group move (`SendFleet`): the formation, then one move of every live member.
    pub(super) fn send(&mut self, f: &Fleet, live: &[Live], to: P3, formation: i64, warp: bool) {
        let units: Vec<EntityId> = live.iter().map(|l| l.id).collect();
        if let Some(kind) = self.formation_kind(formation) {
            self.order(units.clone(), |units| Order::Formation { units, kind });
        }
        let to = to_vec3(to.0, to.1, to.2);
        let mode = if f.stay { MoveMode::Formation } else { MoveMode::Group };
        if warp {
            self.order(units.clone(), |units| Order::MoveWarp { units, to, queue: false, mode: Some(mode) });
        } else {
            self.order(units.clone(), |units| Order::Move { units, to, queue: false, mode: Some(mode) });
        }
        self.mark(units_of(live));
    }

    /// Mark the move just sent as a script fleet's: its followers leave warp each on its own.
    fn mark(&mut self, units: Vec<EntityId>) {
        if units.len() > 1 {
            self.c.edit(Edit::ScriptFleet { units });
        }
    }

    /// The fleet stops where its new leader is: the others take their slots on it.
    fn halt(&mut self, live: &[Live], at: P3) {
        let units = units_of(live);
        let to = to_vec3(at.0, at.1, at.2);
        self.order(units.clone(), |units| Order::Move { units, to, queue: false, mode: Some(MoveMode::Formation) });
        self.mark(units);
    }

    /// Form `formation` where the fleet is (`SetFleetFormation`): the engine splits the fleet into
    /// the clusters a group move makes and sends each cluster, in the formation, to where its
    /// centre ship stands, the member nearest the cluster's middle (read from the executable,
    /// static; the same code in Fleet Operations and Roots).
    pub(super) fn form_in_place(&mut self, live: &[Live], formation: i64) {
        // Without content every member is one cluster.
        let radius = self.c.content.as_deref().map_or(f64::INFINITY, |db| f64::from(db.group_rules().cluster_radius.to_f32()));
        let kind = self.formation_kind(formation);
        for cluster in clusters(live, radius) {
            let units: Vec<EntityId> = cluster.iter().map(|l| l.id).collect();
            let at = centre_ship(&cluster);
            if let Some(kind) = kind {
                self.order(units.clone(), |units| Order::Formation { units, kind });
            }
            let to = to_vec3(at.0, at.1, at.2);
            self.order(units.clone(), |units| Order::Move { units, to, queue: false, mode: Some(MoveMode::Formation) });
            self.mark(units);
        }
    }

    /// The sim's formation kind for an engine formation id: the content's formation file of that
    /// id, else the built-in X formation for id 2 (the attack fleet's; read from the executable,
    /// static), else none (each craft keeps its own).
    fn formation_kind(&self, id: i64) -> Option<u8> {
        let id = i32::try_from(id).ok()?;
        match self.c.content.as_deref() {
            Some(db) => sta_sim::group::engine_formation_kind(db, id),
            None => (id == 2).then_some(sta_sim::group::FORM_BUILTIN_X),
        }
    }
}

fn units_of(live: &[Live]) -> Vec<EntityId> {
    live.iter().map(|l| l.id).collect()
}

/// The clusters a group move makes of `live` (`sta_sim::group`, ADR 0011 G1): in ascending id
/// order each craft joins the nearest cluster whose middle is within `radius` in the map plane,
/// else starts one.
fn clusters(live: &[Live], radius: f64) -> Vec<Vec<&Live>> {
    let mut sorted: Vec<&Live> = live.iter().collect();
    sorted.sort_by_key(|l| l.id);
    let mut out: Vec<Vec<&Live>> = Vec::new();
    for l in sorted {
        let near = out
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let m = middle(c);
                ((l.pos.0 - m.0).powi(2) + (l.pos.2 - m.2).powi(2), i)
            })
            .filter(|&(d, _)| d <= radius * radius)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match near {
            Some((_, i)) => out[i].push(l),
            None => out.push(vec![l]),
        }
    }
    out
}

fn middle(cluster: &[&Live]) -> P3 {
    let n = cluster.len() as f64;
    cluster.iter().fold((0.0, 0.0, 0.0), |a, l| (a.0 + l.pos.0 / n, a.1 + l.pos.1 / n, a.2 + l.pos.2 / n))
}

/// Where the cluster's centre ship stands: the first member nearest its middle, height counted.
fn centre_ship(cluster: &[&Live]) -> P3 {
    let m = middle(cluster);
    let far = |l: &&Live| (l.pos.0 - m.0).powi(2) + (l.pos.1 - m.1).powi(2) + (l.pos.2 - m.2).powi(2);
    cluster.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map_or(m, |l| l.pos)
}
