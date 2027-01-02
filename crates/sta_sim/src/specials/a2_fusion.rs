//! Fusing weapons: several ships gather in a formation, close in and become one (Armada II family; the
//! rules below are read from the executable, static, the same in every Fleet Operations build and Roots.
//! Armada I has no such weapon class; Native follows the same rule).
//!
//! - **Who.** An order's ships are split into groups that each satisfy the weapon's `multiReqClass#` rows
//!   ([`groups`]). Each group is one fusion. STA64: an order that names a single ship, as those
//!   of computer players and scripts do, takes the nearest others that are free ([`Sim::fuse_with_nearest`]).
//! - **Start.** The metal is paid, or the fusion is called off at once. [`SimEvent::FusionStarted`].
//! - **Gathering**, for at most `disbandTime`. The ship on the formation's first place leads: it stays where it is
//!   and faces as it does, the others fly to their places round it ([`offset`]). One is in place within its class's
//!   `tooCloseToTurn`. A solid on a place moves the goal, as on any move, and that goal counts.
//! - **Turning**: nobody's engines do anything any more; each ship turns to the leader's facing ([`TURN`]).
//! - **Closing in**: each ship slides straight to its place in the formation shrunk to `finalDistance`
//!   ([`CLOSING`]), through whatever is there.
//! - **The ship** ([`Sim::build_fused`]) appears in the middle of the formation.
//!
//! A fusion is called off ([`Sim::call_off`]) when the time to gather is over, when the ships left no longer
//! satisfy the rows (lost, captured), when one of them takes another order, and when the weapon is switched off
//! again. A stop does not call it off, but a stopped ship never gets to its place. The metal is given back
//! and everybody is free. Until then the ships can be selected and shot at, and their weapons fire.
//!
//! STA64's own: a ship whose move ended by itself short of its place (somebody is parked there) counts as in place
//! within one `initialDistance`; ships past the formation's own places get more of them behind it; and closing in
//! ends after the time the longest way takes, so that a fusion always ends.

use serde::{Deserialize, Serialize};
use sta_content::def::{LogOrigin, MultiShipRow};
use sta_content::resources::METAL;
use sta_content::{A2Effect, ContentDb, FederationWeaponDef, UnitDef, WeaponDef};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::{close_gap, stock, weapon_at_with};
use crate::Sim;
use crate::command::{Command, Order, Target};
use crate::event::SimEvent;
use crate::view::{UnitFlags, WorldView};
use crate::world::{Entities, Entity, EntityKind};

/// Closing in, units a second (read from the executable, static).
const CLOSING: i32 = 10;
/// Turning to the formation's facing, radians a second (read from the executable, static).
const TURN: i32 = 1;
/// A leader at or below this speed stands still, units a second. STA64's value for the engine's own.
const STANDING: i32 = 5;
/// How far a place may move, with its leader still coming to rest, before the ship is sent there again.
const RESEND: i32 = 20;
/// The least distance that counts as in place, where a class has no `tooCloseToTurn`.
const IN_PLACE: i32 = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Fusion {
    owner: PlayerId,
    weapon: ContentKey,
    /// By place, so the first one left leads.
    members: Vec<Member>,
    phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Member {
    id: EntityId,
    /// Its special with the weapon; `None` for a ship taken along without one.
    slot: Option<u8>,
    place: u8,
    /// Where it was sent, and where its move goes now (off a solid on the place).
    sent: Vec3,
    goal: Vec3,
    /// It was told to stop, or could not set out.
    stopped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Phase {
    Gather { until: Tick },
    Turn { frame: Frame, until: Tick },
    Close { frame: Frame, until: Tick },
}

/// The middle and the facing of the formation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Frame {
    at: Vec3,
    heading: (Fixed, Fixed),
}

enum Step {
    Goes,
    CalledOff,
    Done,
}

/// What a fusing weapon says, without the clutter of its effect.
#[derive(Clone, Copy)]
struct Rule<'a> {
    weapon: &'a WeaponDef,
    combined: ContentKey,
    rows: &'a [MultiShipRow],
    initial: Fixed,
    final_distance: Fixed,
    gather: Tick,
    saucer: bool,
    metal: Fixed,
}

impl<'a> Rule<'a> {
    fn of(db: &ContentDb, weapon: &'a WeaponDef) -> Option<Self> {
        let Some(A2Effect::Fuse { initial, final_distance, gather, saucer, metal }) = weapon.a2_special.map(|s| s.effect) else { return None };
        let Some(FederationWeaponDef::Fuse { combined, rows }) = &weapon.federation else { return None };
        let combined = super::federation::craft_key(db, combined)?;
        Some(Self { weapon, combined, rows, initial, final_distance, gather, saucer, metal })
    }

    fn offset(&self, place: u8) -> Vec3 {
        offset(self.saucer, self.initial, place)
    }
}

/// A place of the formation from its middle: right, up, ahead. The pair's: one ship above and ahead, one below and
/// behind. The cube's: its eight corners. Read from the executable, static; the places past those are STA64's.
fn offset(saucer: bool, spacing: Fixed, place: u8) -> Vec3 {
    let half = spacing / Fixed::from_int(2);
    let side = |far: bool| if far { half } else { -half };
    if saucer {
        let at = side(place.is_multiple_of(2));
        Vec3 { x: spacing * Fixed::from_int(i32::from(place / 2)), y: at, z: at }
    } else {
        Vec3 {
            x: side(place & 1 != 0),
            y: side(place & 2 != 0),
            z: side(place & 4 != 0) - spacing * Fixed::from_int(2 * i32::from(place / 8)),
        }
    }
}

fn plus(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

fn minus(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z }
}

fn times(a: Vec3, by: Fixed) -> Vec3 {
    Vec3 { x: a.x * by, y: a.y * by, z: a.z * by }
}

fn distance(a: Vec3, b: Vec3) -> Fixed {
    let d = minus(a, b);
    (d.x * d.x + d.y * d.y + d.z * d.z).sqrt()
}

/// `local` (right, up, ahead) in the world, facing `heading`.
fn turned(local: Vec3, heading: (Fixed, Fixed)) -> Vec3 {
    let (hx, hz) = heading;
    Vec3 { x: hz * local.x + hx * local.z, y: local.y, z: hz * local.z - hx * local.x }
}

fn alive(u: &Entity) -> bool {
    u.hull[0] > Fixed::ZERO && !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)
}

/// Whether the classes in `of` satisfy every row's minimum.
pub(in crate::specials) fn satisfied(db: &ContentDb, rows: &[MultiShipRow], of: impl Iterator<Item = ContentKey> + Clone) -> bool {
    rows.iter().all(|row| row.min == 0 || db.key(&row.class).is_some_and(|class| of.clone().filter(|&def| def == class).count() >= row.min))
}

/// One ship that may take part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::specials) struct Candidate {
    pub id: EntityId,
    pub def: ContentKey,
    pub at: Vec3,
}

/// The groups an order's ships make (read from the executable, static): each starts with the ship farthest from
/// the one before it of the row with the smallest minimum and takes the nearest of every row's class up to the
/// row's minimum, while the ships left satisfy the rows. Those left over join the nearest group with room under a
/// row's maximum. The ship a group starts with is its first.
pub(in crate::specials) fn groups(db: &ContentDb, rows: &[MultiShipRow], mut left: Vec<Candidate>) -> Vec<Vec<Candidate>> {
    let classes: Vec<_> = rows.iter().map(|row| db.key(&row.class)).collect();
    let Some(first) = sta_content::def::first_row(rows) else { return Vec::new() };
    let mut made: Vec<(Vec<Candidate>, Vec<usize>)> = Vec::new();
    let mut from = Vec3::ZERO;
    while satisfied(db, rows, left.iter().map(|c| c.def)) {
        let Some(seed) = left.iter().copied().filter(|c| Some(c.def) == classes[first])
            .max_by_key(|c| (distance(c.at, from), std::cmp::Reverse(c.id))) else { break };
        from = seed.at;
        left.sort_by_key(|c| (distance(c.at, from), c.id));
        let (mut group, mut count) = (vec![seed], vec![0; rows.len()]);
        count[first] = 1;
        left.retain(|&c| {
            let row = (0..rows.len()).find(|&i| classes[i] == Some(c.def) && count[i] < rows[i].min);
            if c.id == seed.id {
                return false;
            }
            row.is_none_or(|i| {
                count[i] += 1;
                group.push(c);
                false
            })
        });
        made.push((group, count));
    }
    loop {
        let before = left.len();
        for (group, count) in &mut made {
            let at = group[0].at;
            left.sort_by_key(|c| (distance(c.at, at), c.id));
            let room = |c: &Candidate| (0..rows.len()).find(|&i| classes[i] == Some(c.def) && count[i] < rows[i].max);
            if let Some((n, i)) = left.iter().enumerate().find_map(|(n, c)| Some((n, room(c)?))) {
                count[i] += 1;
                group.push(left.remove(n));
            }
        }
        if left.len() == before {
            break;
        }
    }
    made.into_iter().map(|(group, _)| group).collect()
}

/// The ships an order to the special of `unit` in `slot` names when it is a fusing weapon: those of `selected` that
/// its rows ask for, none when they are too few, which turns the button off (read from the executable, static);
/// `unit` alone when it fuses already and the press ends that. `None` for any other weapon.
pub fn ships_to_fuse(view: &WorldView, db: &ContentDb, unit: EntityId, slot: u8, selected: &[EntityId]) -> Option<Vec<EntityId>> {
    let def = view.unit(unit).and_then(|u| db.unit(u.def))?;
    let (_, weapon) = crate::specials::specials_in_view(db, def, view, unit).nth(usize::from(slot))?;
    let Some(FederationWeaponDef::Fuse { rows, .. }) = &weapon.federation else { return None };
    if crate::specials::a1_special_active(view, unit, slot) {
        return Some(vec![unit]);
    }
    let classes: Vec<_> = rows.iter().filter_map(|row| db.key(&row.class)).collect();
    let ships: Vec<_> = selected.iter().filter_map(|&id| view.unit(id)).filter(|u| classes.contains(&u.def)).collect();
    Some(if satisfied(db, rows, ships.iter().map(|u| u.def)) { ships.iter().map(|u| u.id).collect() } else { Vec::new() })
}

impl Fusion {
    pub(super) fn has(&self, id: EntityId) -> bool {
        self.members.iter().any(|m| m.id == id)
    }

    /// Whether nothing but the fusion moves its ships now.
    pub(super) fn guides(&self) -> bool {
        !matches!(self.phase, Phase::Gather { .. })
    }

    pub(super) fn slots(&self) -> impl Iterator<Item = (EntityId, u8)> + '_ {
        self.members.iter().filter_map(|m| Some((m.id, m.slot?)))
    }

    pub(super) fn drop_ship(&mut self, id: EntityId) {
        self.members.retain(|m| m.id != id);
    }

    /// The special of `id` in slot `gone` left it: a ship without the weapon leaves the fusion.
    pub(super) fn vacate_slot(&mut self, id: EntityId, gone: u8) {
        self.members.retain_mut(|m| m.id != id || m.slot.as_mut().is_none_or(|slot| close_gap(slot, gone)));
    }

    /// `weapon_at`: the weapon of a unit's special slot.
    pub(super) fn valid(&self, tick: Tick, units: &Entities, db: Option<&ContentDb>, weapon_at: impl Fn(EntityId, u8) -> Option<ContentKey>) -> bool {
        let until = match self.phase {
            Phase::Gather { until } | Phase::Turn { until, .. } | Phase::Close { until, .. } => until,
        };
        until >= tick
            && db.is_some_and(|db| db.weapon(self.weapon).is_some_and(|w| Rule::of(db, w).is_some()))
            && self.members.windows(2).all(|m| m[0].place < m[1].place)
            && self.members.iter().enumerate().all(|(n, m)| {
                units.get(m.id).is_some_and(|u| u.kind == EntityKind::Craft)
                    && self.members[..n].iter().all(|other| other.id != m.id)
                    && m.slot.is_none_or(|slot| weapon_at(m.id, slot) == Some(self.weapon))
            })
    }
}

impl Sim {
    /// The slot of the fusing weapon `weapon` among the specials of `id`.
    fn fusing_slot(&self, db: &ContentDb, id: EntityId, weapon: ContentKey) -> Option<u8> {
        let def = db.unit(self.units.get(id)?.def)?;
        let n = crate::specials::with_assimilated(db, def, self.specials.assimilated(id)).position(|(_, _, w)| w.key == weapon)?;
        u8::try_from(n).ok()
    }

    /// Whether `u` is free to set out for a fusion.
    fn free_to_fuse(&self, u: &Entity) -> bool {
        u.kind == EntityKind::Craft
            && alive(u)
            && u.orderable()
            && u.mobile()
            && !self.specials.a2.federation.fusing(u.id)
            && !self.production.is_welding(u.id)
            && !self.specials.engines_held(u.id, self.clock)
            && !self.specials.stasis(u.id, self.clock)
    }

    /// An `Order::Special` without a target to `units` whose special in `slot` is a fusing weapon: all of them make
    /// groups together, each with the weapon wherever it mounts it. A ship that fuses already is switched
    /// off, which calls its fusion off. `None`: no such order.
    pub(crate) fn order_fusion(&mut self, db: &ContentDb, player: PlayerId, units: &[EntityId], slot: u8, target: Target) -> Option<bool> {
        if target != Target::None {
            return None;
        }
        let own = |sim: &Self, id: EntityId| sim.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player);
        let weapon = units.iter().filter(|&&id| own(self, id)).find_map(|&id| {
            let def = db.unit(self.units.get(id)?.def)?;
            let (_, w, rule) = weapon_at_with(db, def, slot, self.specials.assimilated(id))?;
            matches!(rule.effect, A2Effect::Fuse { .. }).then_some(w)
        })?;
        if self.fleet_cease_fire() && !weapon.fleet_policy.override_cease_fire {
            return Some(false);
        }
        let mut units: Vec<_> = units.iter().copied().filter(|&id| own(self, id)).collect();
        units.sort_unstable();
        units.dedup();
        let fusions = &mut self.specials.a2.federation.fusions;
        let off: Vec<_> = fusions.extract_if(.., |f| units.iter().any(|&id| f.has(id))).collect();
        if !off.is_empty() {
            for fusion in off {
                self.call_off(db, fusion);
            }
            return Some(true);
        }
        let Some(rule) = Rule::of(db, weapon) else { return Some(false) };
        units.retain(|&id| self.weapon_lets_fuse(db, player, id, weapon));
        let ready: Vec<_> = units.iter().filter_map(|&id| self.units.get(id)).filter(|u| self.free_to_fuse(u)).collect();
        let Some(owner) = ready.first().map(|u| u.owner) else { return Some(false) };
        let ready: Vec<_> = ready.into_iter().filter(|u| u.owner == owner).map(|u| Candidate { id: u.id, def: u.def, at: u.pos }).collect();
        let first = ready[0].id;
        let made = groups(db, rule.rows, ready);
        if made.is_empty() {
            return Some(units.len() == 1 && self.fuse_with_nearest(db, first, weapon));
        }
        let mut began = false;
        for group in made {
            began |= self.begin_fusion(db, owner, rule, &group);
        }
        Some(began)
    }

    /// Whether the weapon of `id` is researched and ready. A ship of the group needs none of its own.
    fn weapon_lets_fuse(&mut self, db: &ContentDb, player: PlayerId, id: EntityId, weapon: &WeaponDef) -> bool {
        self.make_first_waits(db, id);
        let Some(slot) = self.fusing_slot(db, id, weapon.key) else { return true };
        let Some(u) = self.units.get(id) else { return false };
        let Some(def) = db.unit(u.def) else { return false };
        let dip = self.diplomacy();
        let cooldown = self.specials.a2.cooling.binary_search_by_key(&(id, slot), |r| (r.0, r.1));
        (!self.a2_order_asks_research(db, player) || self.a2_researched(db, u, weapon, dip))
            && self.a2_weapon_ready(db, u, def, weapon, cooldown, dip)
    }

    /// STA64's: `id` fuses with the nearest free ships of its team that the rows still ask for. For orders
    /// that name one ship, as those of computer players and scripts do.
    pub(super) fn fuse_with_nearest(&mut self, db: &ContentDb, id: EntityId, weapon: &WeaponDef) -> bool {
        let Some(rule) = Rule::of(db, weapon) else { return false };
        let Some(caster) = self.units.get(id).filter(|u| self.free_to_fuse(u)) else { return false };
        let owner = caster.owner;
        let candidate = |u: &Entity| Candidate { id: u.id, def: u.def, at: u.pos };
        let mut others: Vec<_> = self.units.iter().filter(|u| u.id != id && u.owner == owner && self.free_to_fuse(u)).map(candidate).collect();
        others.sort_by_key(|c| (distance(c.at, caster.pos), c.id));
        let mut group = vec![candidate(caster)];
        let mut placed = false;
        for row in rule.rows.iter().filter(|row| row.min > 0) {
            let Some(class) = db.key(&row.class) else { return false };
            let mut wanted = row.min;
            if !placed && caster.def == class {
                placed = true;
                wanted -= 1;
            }
            for _ in 0..wanted {
                let Some(n) = others.iter().position(|c| c.def == class) else { return false };
                group.push(others.remove(n));
            }
        }
        placed && self.begin_fusion(db, owner, rule, &group)
    }

    /// Pays for the fusion of `group` and sends the ships to their places.
    fn begin_fusion(&mut self, db: &ContentDb, owner: PlayerId, rule: Rule<'_>, group: &[Candidate]) -> bool {
        let weapon = rule.weapon.key;
        let mut members = self.places(db, rule, group);
        let leader = members[0].id;
        if rule.metal > Fixed::ZERO && !self.economy.spend(owner, METAL as u8, rule.metal) {
            // A computer player would ask again and again.
            if !self.ai_seats.contains(&owner) {
                self.events.push(SimEvent::StartRefused { by: leader, shortage: crate::production::afford::Shortfall::Resource(METAL) });
                self.events.push(SimEvent::FusionCancelled { owner, weapon });
            }
            return false;
        }
        for m in &members {
            let (Some(slot), Some(u)) = (m.slot, self.units.get(m.id).cloned()) else { continue };
            let Some(def) = db.unit(u.def) else { continue };
            let cooldown = self.specials.a2.cooling.binary_search_by_key(&(m.id, slot), |r| (r.0, r.1));
            self.charge_a2_special(db, &u, def, rule.weapon, slot, cooldown);
        }
        let frame = self.gathering_frame(rule, members[0]).expect("the leader is there");
        for (n, m) in members.iter_mut().enumerate() {
            m.sent = self.bound_federation_point(plus(frame.at, turned(rule.offset(m.place), frame.heading)));
            self.send_to_place(owner, m, n == 0);
        }
        self.specials.a2.federation.fusions.push(Fusion {
            owner,
            weapon,
            members,
            phase: Phase::Gather { until: self.clock.saturating_add(rule.gather) },
        });
        self.events.push(SimEvent::FusionStarted { leader, weapon });
        true
    }

    /// Who takes which place: round the ship nearest to the middle of the group, facing as the group does on
    /// average, each place in turn goes to the nearest ship of its type. STA64: where none is, to the nearest.
    fn places(&self, db: &ContentDb, rule: Rule<'_>, group: &[Candidate]) -> Vec<Member> {
        let count = Fixed::from_int(group.len() as i32);
        let middle = group.iter().fold(Vec3::ZERO, |sum, c| plus(sum, Vec3 { x: c.at.x / count, y: c.at.y / count, z: c.at.z / count }));
        let centre = group.iter().min_by_key(|c| (distance(c.at, middle), c.id)).expect("a group has ships").at;
        let facing = group.iter().filter_map(|c| self.units.get(c.id))
            .fold((Fixed::ZERO, Fixed::ZERO), |sum, u| (sum.0 + u.heading.0, sum.1 + u.heading.1));
        let heading = crate::world::unit_heading(facing);
        let mut left = group.to_vec();
        (0..group.len() as u8).map(|place| {
            let at = plus(centre, turned(rule.offset(place), heading));
            let wanted = if rule.saucer { ['C', 'B'].get(usize::from(place)).copied() } else { None };
            let other_type = |c: &Candidate| wanted.is_some() && crate::group::ship_type_char(Some(db), c.def) != wanted;
            let n = (0..left.len()).min_by_key(|&n| (other_type(&left[n]), distance(left[n].at, at), left[n].id)).expect("one ship a place");
            let id = left.remove(n).id;
            Member { id, slot: self.fusing_slot(db, id, rule.weapon.key), place, sent: at, goal: at, stopped: false }
        }).collect()
    }

    /// The formation round `leader` as it stands. The cube's leader goes to height zero first (read from the
    /// executable, static).
    fn gathering_frame(&self, rule: Rule<'_>, leader: Member) -> Option<Frame> {
        let u = self.units.get(leader.id)?;
        let at = if rule.saucer { u.pos } else { Vec3 { y: Fixed::ZERO, ..u.pos } };
        Some(Frame { at: minus(at, turned(rule.offset(leader.place), u.heading)), heading: u.heading })
    }

    fn send_to_place(&mut self, player: PlayerId, m: &mut Member, leads: bool) {
        let stays = leads && self.units.get(m.id).is_some_and(|u| u.pos.y == m.sent.y);
        let order = if stays { Order::Stop { units: vec![m.id] } } else { Order::move_to(vec![m.id], m.sent, false) };
        let taken = self.apply_command(&Command { player, seq: 0, kind: crate::command::CommandKind::Order(order.clone()) });
        if taken {
            // The fusion is not in the list while this runs, so this does not call it off.
            self.work_ends_after_order(player, &order);
        }
        m.stopped = !taken;
        m.goal = self.units.get(m.id).and_then(|u| u.target).unwrap_or(m.sent);
    }

    pub(super) fn step_fusions(&mut self, db: &ContentDb) {
        for mut fusion in std::mem::take(&mut self.specials.a2.federation.fusions) {
            match self.step_fusion(db, &mut fusion) {
                Step::Goes => self.specials.a2.federation.fusions.push(fusion),
                Step::CalledOff => self.call_off(db, fusion),
                Step::Done => {}
            }
        }
    }

    fn step_fusion(&mut self, db: &ContentDb, fusion: &mut Fusion) -> Step {
        let Some(rule) = db.weapon(fusion.weapon).and_then(|w| Rule::of(db, w)) else { return Step::CalledOff };
        fusion.members.retain(|m| self.units.get(m.id).is_some_and(|u| alive(u) && u.owner == fusion.owner));
        let classes: Vec<_> = fusion.members.iter().filter_map(|m| self.units.get(m.id)).map(|u| u.def).collect();
        if classes.is_empty() || !satisfied(db, rule.rows, classes.into_iter()) {
            return Step::CalledOff;
        }
        let second = Fixed::from_int(TICK_HZ as i32);
        match fusion.phase {
            Phase::Gather { until } => {
                if self.clock >= until {
                    return Step::CalledOff;
                }
                match self.all_in_place(fusion, rule) {
                    None => return Step::CalledOff,
                    Some(false) => return Step::Goes,
                    Some(true) => {}
                }
                let leader = self.units.get(fusion.members[0].id).expect("just seen");
                let at = minus(leader.pos, turned(rule.offset(fusion.members[0].place), leader.heading));
                let frame = Frame { at: self.bound_federation_point(at), heading: leader.heading };
                for m in &fusion.members {
                    self.halt_for_fusion(m.id);
                }
                // Half a turn at most, and a second to spare.
                fusion.phase = Phase::Turn { frame, until: self.clock + 5 * Tick::from(TICK_HZ) };
            }
            Phase::Turn { frame, until } => {
                let step = Fixed::from_int(TURN) / second;
                let mut turned = true;
                for m in &fusion.members {
                    turned &= self.units.get_mut(m.id).is_none_or(|u| turn_to(u, frame.heading, step));
                }
                if turned || self.clock >= until {
                    for &Member { id, slot, .. } in &fusion.members {
                        let mount = self.units.get(id).and_then(|u| db.unit(u.def)).zip(slot)
                            .and_then(|(def, slot)| weapon_at_with(db, def, slot, self.specials.assimilated(id)));
                        if let Some((mount, ..)) = mount {
                            self.events.push(SimEvent::Fired { shooter: id, weapon: fusion.weapon, hardpoint: mount as u8, target: Target::None });
                        }
                    }
                    let farthest = fusion.members.iter().filter_map(|m| Some(distance(self.units.get(m.id)?.pos, self.closed_place(rule, frame, *m))))
                        .max().unwrap_or(Fixed::ZERO);
                    let seconds = crate::combat::boarding::ticks(farthest / Fixed::from_int(CLOSING));
                    fusion.phase = Phase::Close { frame, until: self.clock + seconds + Tick::from(TICK_HZ) };
                }
            }
            Phase::Close { frame, until } => {
                let step = Fixed::from_int(CLOSING) / second;
                let mut there = true;
                for m in &fusion.members {
                    let to = self.closed_place(rule, frame, *m);
                    let Some(u) = self.units.get_mut(m.id) else { continue };
                    let way = distance(u.pos, to);
                    if way > step {
                        there = false;
                        u.pos = plus(u.pos, times(minus(to, u.pos), step / way));
                    } else {
                        u.pos = to;
                    }
                }
                if there || self.clock >= until {
                    self.build_fused(db, fusion, rule, frame);
                    return Step::Done;
                }
            }
        }
        Step::Goes
    }

    /// The place of `m` once the formation has closed in.
    fn closed_place(&self, rule: Rule<'_>, frame: Frame, m: Member) -> Vec3 {
        // The engine divides by `initialDistance` unasked.
        let share = if rule.initial > Fixed::ZERO { rule.final_distance / rule.initial } else { Fixed::ONE };
        self.bound_federation_point(plus(frame.at, turned(times(rule.offset(m.place), share), frame.heading)))
    }

    /// Whether the leader stands still and every other ship is in place. `None`: something else directs one of
    /// them now.
    fn all_in_place(&mut self, fusion: &mut Fusion, rule: Rule<'_>) -> Option<bool> {
        let frame = self.gathering_frame(rule, fusion.members[0])?;
        let mut all = true;
        for (n, m) in fusion.members.iter_mut().enumerate() {
            let u = self.units.get(m.id)?;
            if let Some(to) = u.target && to != m.goal {
                if self.has_own_job_beyond_a_move(m.id) {
                    return None;
                }
                m.goal = to;
            }
            if n == 0 {
                all &= u.speed <= Fixed::from_int(STANDING);
                continue;
            }
            let (at, rests) = (u.pos, u.target.is_none());
            let near = u.stats.too_close_to_turn.max(Fixed::from_int(IN_PLACE));
            let place = self.bound_federation_point(plus(frame.at, turned(rule.offset(m.place), frame.heading)));
            if !m.stopped && distance(place, m.sent) > Fixed::from_int(RESEND) {
                m.sent = place;
                self.send_to_place(fusion.owner, m, false);
                all = false;
                continue;
            }
            all &= !m.stopped && (distance(at, m.goal) <= near || rests && distance(at, m.sent) <= rule.initial.max(near));
        }
        Some(all)
    }

    fn halt_for_fusion(&mut self, id: EntityId) {
        self.set_target(id, None);
        self.movement.clear(id);
        self.approach_warp.end(id);
        if let Some(u) = self.units.get_mut(id) {
            (u.speed, u.omega, u.a1_flight) = (Fixed::ZERO, Fixed::ZERO, None);
        }
    }

    /// Ends a fusion before its ship is built: the metal comes back and every ship is free.
    pub(super) fn call_off(&mut self, db: &ContentDb, fusion: Fusion) {
        if let Some(rule) = db.weapon(fusion.weapon).and_then(|w| Rule::of(db, w)) && rule.metal > Fixed::ZERO {
            self.economy.credit_stock(Some(db), fusion.owner, METAL as u8, rule.metal);
        }
        for m in &fusion.members {
            if self.units.get(m.id).is_some_and(|u| u.target == Some(m.goal)) && !self.has_own_job_beyond_a_move(m.id) {
                self.set_target(m.id, None);
                self.movement.clear(m.id);
            }
        }
        self.events.push(SimEvent::FusionCancelled { owner: fusion.owner, weapon: fusion.weapon });
    }

    /// Any order that replaces what a ship does calls its fusion off for all; a stop only holds the ship back
    /// (read from the executable, static).
    pub(crate) fn fusions_after_order(&mut self, player: PlayerId, order: &Order) {
        if self.specials.a2.federation.fusions.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::GiftUnits { .. } | Order::GiftResource { .. } | Order::SetDiplomacy { .. } | Order::SetAlliedVictory(_)
            | Order::Formation { .. } | Order::Cloak { .. } | Order::Special { .. } | Order::SpecialPressed { .. }
            | Order::A1SpecialAttack { .. } | Order::Autonomy { .. } | Order::Alert { .. } | Order::AttackMode { .. }
            | Order::Rally { .. } | Order::Recrew { .. } | Order::TransportHero { .. } | Order::RecycleResources { .. }
            | Order::CancelBuild { .. } | Order::StopTransport { .. } => return,
            Order::Stop { units } | Order::StandDown { units } | Order::StopKeepingQueue { units } => {
                let sim_units = &self.units;
                for m in self.specials.a2.federation.fusions.iter_mut().flat_map(|f| &mut f.members) {
                    m.stopped |= units.contains(&m.id) && sim_units.get(m.id).is_some_and(|u| !player.is_player() || u.owner == player);
                }
                return;
            }
            Order::Move { units, .. } | Order::MoveWarp { units, .. } | Order::Attack { units, .. } | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. } | Order::Patrol { units, .. } | Order::SearchAndDestroy { units } | Order::Scout { units }
            | Order::AttackAny { units } | Order::AttackPoint { units, .. } | Order::TacticalAttackPoint { units, .. }
            | Order::Follow { units, .. } | Order::Guard { units, .. } | Order::Colonize { units, .. } | Order::Transport { units, .. }
            | Order::Decommission { units, .. } | Order::Trade { units, .. } | Order::Repair { units, .. }
            | Order::PriorityRepair { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } | Order::Refit { source: builder, .. } => std::slice::from_ref(builder),
        };
        let Some(db) = self.content.clone() else { return };
        let ordered = |id: &EntityId| self.units.get(*id).is_some_and(|u| !player.is_player() || u.owner == player);
        let units: Vec<_> = units.iter().copied().filter(ordered).collect();
        let over: Vec<_> = self.specials.a2.federation.fusions.extract_if(.., |f| units.iter().any(|&id| f.has(id))).collect();
        for fusion in over {
            self.call_off(&db, fusion);
        }
    }

    /// The fused ship, with what its ships had (read from the executable, static): their crews added up, as many as
    /// it holds; hull, shields, special energy and each system at the share they had together; the alert and
    /// autonomy most of them had; the weapons they assimilated, as many as its class takes. One that can
    /// separate again takes name, alert and autonomy from the ship that it separates into first.
    fn build_fused(&mut self, db: &ContentDb, fusion: &Fusion, rule: Rule<'_>, frame: Frame) {
        let old: Vec<Entity> = fusion.members.iter().filter_map(|m| self.units.get(m.id).cloned()).collect();
        let ids: Vec<_> = old.iter().map(|u| u.id).collect();
        let Some(def) = db.unit(rule.combined) else { return };
        let Some(id) = self.spawn_unqueued_def(rule.combined, fusion.owner, frame.at, frame.heading) else { return };
        let sum = |of: &dyn Fn(&Entity) -> Fixed| old.iter().fold(Fixed::ZERO, |sum, u| sum + of(u));
        let share = |now: Fixed, max: Fixed| if max > Fixed::ZERO { (now / max).clamp(Fixed::ZERO, Fixed::ONE) } else { Fixed::ONE };
        let class = |u: &Entity| db.unit(u.def);
        let max_energy = |u: &Entity| class(u).filter(|d| d.special_energy_max > Fixed::ZERO).map_or(Fixed::ZERO, |d| self.specials.max_energy(u.id, d));
        let energy = share(sum(&|u| self.specials.energy_of(u.id).unwrap_or_else(|| max_energy(u)).min(max_energy(u))), sum(&max_energy));
        let u = self.units.get_mut(id).expect("just built");
        u.hull[0] = u.hull[1] * share(sum(&|u| u.hull[0]), sum(&|u| u.hull[1]));
        for face in 0..if u.shields.directional { 4 } else { 1 } {
            u.shields.now[face] = u.shields.max * share(sum(&|u| u.shields.view()[face][0]), sum(&|u| u.shields.max));
        }
        if let Some(crew) = &mut u.crew {
            crew[0] = sum(&|u| u.crew.map_or(Fixed::ZERO, |c| c[0])).min(crew[1]);
        }
        if let Some(pool) = crate::specials::energy_def(def) {
            self.specials.set_energy(&self.units, db, id, pool.max * energy);
        }
        for n in 0..def.system_hit_points.len() {
            let points = |u: &Entity| class(u).map_or(Fixed::ZERO, |d| d.system_hit_points[n]);
            let lost = |u: &Entity| self.subsystems.get(u.id).map_or(Fixed::ZERO, |row| Fixed::from_bits(row.damage[n])).clamp(Fixed::ZERO, points(u));
            let left = share(sum(&|u| points(u) - lost(u)), sum(&points));
            let damage = def.system_hit_points[n] * (Fixed::ONE - left);
            if damage > Fixed::ZERO {
                self.subsystems.edit(id, |row| row.damage[n] = damage.to_bits());
                if left == Fixed::ZERO {
                    self.a2_script_system_down(id, n);
                }
            }
        }
        for &part in &ids {
            let taken: Vec<_> = self.specials.a2.effects.iter().filter(|e| e.target == part).filter_map(|e| match e.status {
                super::Status::Stock(stock::Status::Assimilated(key)) => Some((key, e.weapon)),
                _ => None,
            }).collect();
            for (key, by) in taken {
                if !crate::specials::with_assimilated(db, def, std::iter::empty()).any(|(_, _, w)| w.key == key) {
                    self.add_assimilated(db, id, key, by);
                }
            }
        }
        self.hand_on_stance(db, def, &ids, id);
        self.events.push(SimEvent::Transformed { old: ids.clone(), new: vec![id], how: LogOrigin::Fused });
        for part in ids {
            self.weapons.retarget_replacement_shots(db, &self.units, part, id);
            self.retire(part);
            self.events.push(SimEvent::Replaced { old: part, new: id, select: true });
        }
    }

    fn hand_on_stance(&mut self, db: &ContentDb, def: &UnitDef, old: &[EntityId], new: EntityId) {
        use crate::command::AlertState::{Green, Red, Yellow};
        let separates = crate::specials::with_assimilated(db, def, std::iter::empty())
            .any(|(_, _, w)| w.a2_special.is_some_and(|s| s.effect == A2Effect::GalaxySeparate));
        if separates {
            let first = super::galaxy_separation_product(db);
            let from = old.iter().copied().find(|&id| self.units.get(id).is_some_and(|u| Some(u.def) == first)).unwrap_or(old[0]);
            self.autonomy.copy_to(from, new);
            self.edit_alert(new, self.alert_of(from));
            let name = self.carried_craft_name(from).unwrap_or_default();
            self.set_craft_name(new, &name);
            return;
        }
        // The first with the most votes.
        let most = |votes: [usize; 3]| (0..3).rev().max_by_key(|&n| votes[n]).expect("three levels");
        let mut votes = [[0; 3]; 3];
        for &id in old {
            let [movement, special] = self.autonomy.levels(id);
            let alert = match self.alert_of(id) { Green => 0, Yellow => 1, Red => 2 };
            for (row, level) in votes.iter_mut().zip([usize::from(movement), usize::from(special), alert]) {
                row[level.min(2)] += 1;
            }
        }
        self.autonomy.give(new, [most(votes[0]) as u8, most(votes[1]) as u8]);
        self.edit_alert(new, [Green, Yellow, Red][most(votes[2])]);
    }
}

/// Turns `u` toward `heading`, and levels it, by at most `step` radians; true once it is there.
fn turn_to(u: &mut Entity, heading: (Fixed, Fixed), step: Fixed) -> bool {
    let (from, to) = (u.heading, heading);
    let left = crate::kinematics::atan2(from.0 * to.1 - from.1 * to.0, from.0 * to.0 + from.1 * to.1);
    u.heading = if left.abs() <= step { to } else { crate::kinematics::rotate_by(from, left.clamp(-step, step)) };
    let mut level = true;
    if let Some(attitude) = &mut u.attitude {
        attitude.pitch_rate = Fixed::ZERO;
        for angle in [&mut attitude.pitch, &mut attitude.roll] {
            *angle = if angle.abs() <= step { Fixed::ZERO } else { *angle - (*angle).clamp(-step, step) };
            level &= *angle == Fixed::ZERO;
        }
    }
    if level {
        u.attitude = None;
    }
    level && u.heading == to
}

#[cfg(test)]
#[path = "a2_fusion_tests.rs"]
mod tests;
