//! Yard repair at runtime (SIM-40): `Order::Repair`, the yard queues and the
//! service of the ship at the head of each queue.
//!
//! What differs between the games is in [`super::rules`]. The rest, with
//! grades (**S** read from the Armada II executable, static; **D** read from
//! data; **ours** STA64's own choice; nothing here is measured on a running
//! game):
//!
//! - *Yards (D, S).* A finished, live station whose ODF says
//!   `repairFacility = 1`, of the ship's owner or, by game, of a
//!   team mate or ally ([`super::rules::YardAccess`]).
//! - *Ships (D).* A live craft that can move, owned by the ordering player
//!   (any for scripts), whose ODF does not say `canShipyardRepair = 0`, and
//!   that needs repair (below).
//! - *Which yard (S).* The order's yard when it is eligible, else, by
//!   game, the nearest or the one with the shortest travel and queue
//!   ([`super::rules::YardChoice`]).
//! - *Needs repair (S).* Hull below maximum, shields below maximum, a damaged
//!   system, or at least 0.1 crew missing that the team pool can give.
//! - *Queue (S, ours).* Ships approach the yard's repair hardpoint in queue
//!   order and receive service once aligned. Without a berth, by game or for
//!   want of geometry, the ship is served near the yard
//!   ([`super::rules::Berth`]).
//! - *Service per second (S).* Crew: `BASE_CREW_PER_SEC` (`yard_crew_per_sec`)
//!   from the team pool, up to the missing crew. Shields: 50 x the unit's
//!   `shieldRate`. Each damaged system: 100 / its modified repair time per
//!   point (`super::seconds_per_hit_point`)
//!   (`super::a2_modified_system_time` with the race's `repairStrength`,
//!   `repairYellow`, `repairRed`, `crewYellowStatus`, `crewRedStatus`; the
//!   engine's defaults 1, 2, 4, 0.5, 0.25 when the race leaves them out, S).
//!   Hull: 100 x `healthRate`, which defaults to 0.2 x `shieldRate` (S);
//!   Armada I's one pool by `shieldRate` ([`super::rules::HullRepair`]).
//! - *A system with no `<system>RepairTime`*: by game whole at once or at the
//!   engine's built-in time per point ([`super::rules::SystemRules`]).
//! - *End.* A docked ship clears the yard before taking its rally order.
//!   Any other order, Stop, the yard's loss or a change of owner of either
//!   ends it; nothing is refunded (there is no cost).

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ};

use super::{RepairTimeFactors, YardCandidate};
use super::dock::{DockFrame, DockMotion};
use super::rules::{DownedShieldRules, HullRepair, ShieldRepair, TimedShieldEffect, YardOwner, YardRules, a_repair_ends_special_forces};
use crate::Sim;
use crate::avoid::{has_reached_station, surface_gap};
use crate::combat::casualty::A1_HEALTH_ZERO;
use crate::combat::damage::a1_health;
use crate::spatial::Solid;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind, Fnv};

/// Surface distance at which the head of a queue is serviced (ours).
pub const DOCK_REACH: Fixed = Fixed::from_bits(30 << 32);
/// Seconds of shield regeneration (and, in the Armada II family, of the `shieldDelay` countdown) one second of yard or
/// repair-beam repair runs (read from the executables, static).
pub const SHIELD_REPAIR_PACE: Fixed = Fixed::from_bits(50 << 32);
/// Surface distance at which a waiting ship holds (ours).
pub const WAIT_REACH: Fixed = Fixed::from_bits(150 << 32);
/// Roots (the Fo4 profile) lets a ship enter the queue 50 further out than stock
/// (WORKPLAN SIM-40, from the Roots changelog; not measured): both reaches grow by it.
pub const ROOTS_EXTRA_REACH: Fixed = Fixed::from_bits(50 << 32);

/// The dock and wait reaches of `db`'s profile.
pub fn reaches(db: &ContentDb) -> (Fixed, Fixed) {
    let extra = YardRules::of(db.profile()).extra_reach;
    (DOCK_REACH + extra, WAIT_REACH + extra)
}

/// How far a computer's ship must have come from where it gave a yard up to try it again (ours): as wide as the
/// obstacle a second route is planned round ([`crate::watchdog`]).
const ELSEWHERE: Fixed = Fixed::from_bits(400 << 32);
/// How long a computer's ship leaves a yard out that it did not get to (ours): two minutes, two spans of the watch.
const TRY_AGAIN: u64 = 120 * TICK_HZ as u64;

/// How near a ship comes to a point of the dock approach to have reached it.
fn entry_reach(u: &Entity) -> Fixed {
    crate::kinematics::arrive_distance().max(u.stats.too_close_to_turn) + Fixed::from_int(5)
}

/// 0.1 crew: less missing than this does not count (S).
pub(crate) const CREW_SLACK: Fixed = Fixed::from_bits(429_496_730);

/// The yard queues: `(yard, ships in arrival order)`, ascending yard; and the repair ships'
/// beams (SIM-41): `(repair ship, target, unflagged)`, ascending ship; `unflagged`:
/// the order came from the repair ship's own search, which gives it without the flag a player's
/// order carries, so where the rules say so the ship does not close in for it at medium movement
/// autonomy (`repair::ship`). The player hears of the end of an ordered one only (`watchdog`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repairs {
    queues: Vec<(EntityId, Vec<EntityId>)>,
    pub(super) beams: Vec<(EntityId, EntityId, bool)>,
    motions: Vec<(EntityId, EntityId, DockMotion)>,
    priority: Vec<EntityId>,
    /// The yards a computer's ship did not get to, with where and when that was, ascending by ship and yard
    /// ([`Sim::end_repair_trip`]). Saved, and in the digest beside the lines once any exists
    /// ([`Repairs::hash_unreached`]): a row decides for two minutes which yard the ship goes to and whether it
    /// retreats at all, long after the positions it was made from.
    unreached: Vec<Unreached>,
    /// The ships that carry the mark of a repair trip a computer player's retreat rule sent them on, ascending
    /// ([`Repairs::trip_marked`]).
    trip_marks: Vec<EntityId>,
}

/// A row of [`Repairs::unreached`]: the ship, the yard, the ship's place and the tick.
pub(crate) type Unreached = (EntityId, EntityId, crate::Vec3, u64);

/// Snapshot rows for guided approaches, service and departures, sorted by ship.
pub(crate) type DockMotionsRec = Vec<(EntityId, EntityId, DockMotion)>;

/// The snapshot form of [`Repairs`] (format 37; version 2 adds the beams).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairsRec {
    pub version: u8,
    pub queues: Vec<(EntityId, Vec<EntityId>)>,
    pub beams: Vec<(EntityId, EntityId, bool)>,
}

impl Repairs {
    pub fn is_empty(&self) -> bool {
        self.queues.is_empty() && self.beams.is_empty() && self.motions.is_empty()
    }

    /// The ship repair ship `ship` is repairing (SIM-41).
    pub fn beam_of(&self, ship: EntityId) -> Option<EntityId> {
        self.beams.iter().find(|(s, _, _)| *s == ship).map(|(_, t, _)| *t)
    }

    /// Whether `ship` repairs a target it picked itself, not one it was ordered to.
    pub(crate) fn beams_by_itself(&self, ship: EntityId) -> bool {
        self.beams.iter().any(|&(s, _, unflagged)| s == ship && unflagged)
    }

    /// `unflagged`: the ship picked the target itself, so the order lacks the flag a player's carries.
    pub(crate) fn set_beam(&mut self, ship: EntityId, target: EntityId, unflagged: bool) {
        self.end(ship);
        match self.beams.binary_search_by_key(&ship, |(s, _, _)| *s) {
            Ok(i) => self.beams[i] = (ship, target, unflagged),
            Err(i) => self.beams.insert(i, (ship, target, unflagged)),
        }
    }

    /// The yard `ship` is queued at.
    pub fn yard_of(&self, ship: EntityId) -> Option<EntityId> {
        self.queues.iter().find(|(_, q)| q.contains(&ship)).map(|(y, _)| *y)
    }

    /// The ships queued at `yard`, head first.
    pub fn queue(&self, yard: EntityId) -> &[EntityId] {
        self.queues.iter().find(|(y, _)| *y == yard).map_or(&[], |(_, q)| q.as_slice())
    }

    fn len_at(&self, yard: EntityId) -> u32 {
        self.queue(yard).len() as u32
    }

    fn motion(&self, ship: EntityId) -> Option<DockMotion> {
        self.motions.binary_search_by_key(&ship, |row| row.0).ok().map(|i| self.motions[i].2)
    }

    fn set_motion(&mut self, ship: EntityId, yard: EntityId, motion: DockMotion) {
        let row = (ship, yard, motion);
        match self.motions.binary_search_by_key(&ship, |row| row.0) {
            Ok(i) => self.motions[i] = row,
            Err(i) => self.motions.insert(i, row),
        }
    }

    pub(crate) fn launch(&mut self, ship: EntityId, yard: EntityId, exit: crate::Vec3) {
        self.set_motion(ship, yard, DockMotion::Launching { exit });
    }

    pub(crate) fn guided(&self, ship: EntityId) -> bool {
        self.motion(ship).is_some()
    }

    /// Whether a repaired ship is on its way out of `yard`: nobody docks meanwhile.
    fn is_left(&self, yard: EntityId) -> bool {
        self.motions.iter().any(|&(_, dock, motion)| dock == yard && motion == DockMotion::Leaving)
    }

    pub(crate) fn docked_yards(&self) -> Vec<EntityId> {
        let mut yards: Vec<_> = self.motions.iter()
            .filter_map(|&(_, yard, motion)| (motion == DockMotion::Docked).then_some(yard)).collect();
        yards.sort_unstable();
        yards
    }

    /// Yards a craft they built is still leaving through their build output, ascending id
    /// ([`crate::view::WorldView::launching_yards`]).
    pub(crate) fn launching_yards(&self) -> Vec<EntityId> {
        let mut yards: Vec<_> = self.motions.iter()
            .filter_map(|&(_, yard, motion)| matches!(motion, DockMotion::Launching { .. }).then_some(yard)).collect();
        yards.sort_unstable();
        yards.dedup();
        yards
    }

    /// Ships in a yard's repair line within the profile's waiting reach of the yard, or on a guided approach,
    /// the dock or the way out of it, ascending id ([`crate::view::WorldView::dock_queued`]).
    pub(crate) fn queued_ships(&self, db: &ContentDb, units: &crate::world::Entities) -> Vec<EntityId> {
        let (_, wait_reach) = reaches(db);
        let mut ships: Vec<_> = self.motions.iter().map(|&(ship, _, _)| ship).collect();
        for (yard, line) in &self.queues {
            let Some(y) = units.get(*yard) else { continue };
            ships.extend(line.iter().copied().filter(|&ship| {
                units.get(ship).is_some_and(|u| has_reached_station(db, u, y, wait_reach))
            }));
        }
        ships.retain(|&ship| units.get(ship).is_some());
        ships.sort_unstable();
        ships.dedup();
        ships
    }

    pub(crate) fn dock_motions(&self) -> &DockMotionsRec { &self.motions }

    pub(crate) fn restore_dock_motions(&mut self, rows: DockMotionsRec, units: &crate::world::Entities) -> bool {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) || rows.iter().any(|&(ship, yard, motion)| {
            ship == yard || units.get(ship).is_none_or(|u| u.kind != EntityKind::Craft)
                || units.get(yard).is_none_or(|u| u.kind != EntityKind::Station)
                || self.beam_of(ship).is_some()
                || match motion {
                    DockMotion::Leaving | DockMotion::Launching { .. } => self.yard_of(ship).is_some(),
                    DockMotion::Docked => self.queue(yard).first() != Some(&ship),
                    DockMotion::Aligning { t, .. } => self.queue(yard).first() != Some(&ship)
                        || t < Fixed::ZERO || t >= Fixed::ONE,
                }
        }) {
            return false;
        }
        self.motions = rows;
        true
    }

    pub(crate) fn has_priority(&self) -> bool {
        !self.priority.is_empty()
    }

    pub(crate) fn is_priority(&self, ship: EntityId) -> bool {
        self.priority.binary_search(&ship).is_ok()
    }

    fn prioritize(&mut self, ship: EntityId) {
        if let Err(at) = self.priority.binary_search(&ship) {
            self.priority.insert(at, ship);
        }
    }

    pub(crate) fn priority_rows(&self) -> &[EntityId] {
        &self.priority
    }

    pub(crate) fn restore_priority(&mut self, rows: Vec<EntityId>) -> bool {
        if !rows.windows(2).all(|w| w[0] < w[1])
            || rows.iter().any(|&id| self.yard_of(id).is_none())
        {
            return false;
        }
        self.priority = rows;
        true
    }

    /// Whether `ship` carries the mark of a repair trip: a computer player's ship that left for a yard by itself where
    /// the game marks it (`RetreatRules::marks_the_trip`). The mark outlasts the trip when an order
    /// called the ship off its way; these end it:
    /// - the ship leaves a yard after a repair, changes sides, or a script clears its special-forces flag, which the
    ///   engine's mark is (read from the executables, static);
    /// - the trip ends without an order: the yard is lost or no longer takes the ship, the ship needs no repair any
    ///   more, or the stuck-order watch ended the trip (STA64's own: the originals were not read for these);
    /// - the ship is ordered to a yard (STA64's own: a computer player gives that order to a marked ship whose fleet
    ///   has ended, where the originals leave it standing; an accepted difference).
    pub fn trip_marked(&self, ship: EntityId) -> bool {
        self.trip_marks.binary_search(&ship).is_ok()
    }

    pub(crate) fn mark_trip(&mut self, ship: EntityId) {
        if let Err(at) = self.trip_marks.binary_search(&ship) {
            self.trip_marks.insert(at, ship);
        }
    }

    pub(crate) fn unmark_trip(&mut self, ship: EntityId) {
        if let Ok(at) = self.trip_marks.binary_search(&ship) {
            self.trip_marks.remove(at);
        }
    }

    pub(crate) fn trip_mark_rows(&self) -> &[EntityId] {
        &self.trip_marks
    }

    pub(crate) fn restore_trip_marks(&mut self, rows: Vec<EntityId>, units: &crate::world::Entities) -> bool {
        if !rows.windows(2).all(|w| w[0] < w[1]) || rows.iter().any(|&ship| units.get(ship).is_none_or(|u| u.kind != EntityKind::Craft)) {
            return false;
        }
        self.trip_marks = rows;
        true
    }

    /// The marks into the digest; nothing without one, so worlds without them hash as before.
    pub(crate) fn hash_trip_marks(&self, h: &mut Fnv) {
        if self.trip_marks.is_empty() {
            return;
        }
        h.str("repair-trip-marks-v1");
        h.u64(self.trip_marks.len() as u64);
        for ship in &self.trip_marks {
            h.u64(u64::from(ship.0));
        }
    }

    /// Take `ship` out of any queue.
    pub(crate) fn end(&mut self, ship: EntityId) {
        for (_, q) in &mut self.queues {
            q.retain(|s| *s != ship);
        }
        self.queues.retain(|(_, q)| !q.is_empty());
        self.beams.retain(|(s, _, _)| *s != ship);
        self.motions.retain(|(s, _, _)| *s != ship);
        if let Ok(at) = self.priority.binary_search(&ship) {
            self.priority.remove(at);
        }
    }

    /// An entity left the world: as a ship or as a yard.
    pub(crate) fn remove_entity(&mut self, id: EntityId) {
        if let Some((_, queue)) = self.queues.iter().find(|(y, _)| *y == id) {
            self.priority.retain(|ship| !queue.contains(ship));
            // The trips to a yard that is gone are over, and their marks with them.
            self.trip_marks.retain(|ship| !queue.contains(ship));
        }
        self.trip_marks.retain(|&ship| ship != id);
        self.queues.retain(|(y, _)| *y != id);
        self.motions.retain(|(_, y, _)| *y != id);
        self.unreached.retain(|&(ship, yard, ..)| ship != id && yard != id);
        self.end(id);
    }

    pub(crate) fn unreached_rows(&self) -> &[Unreached] {
        &self.unreached
    }

    pub(crate) fn restore_unreached(&mut self, rows: Vec<Unreached>, units: &crate::world::Entities) -> bool {
        let key = |r: &Unreached| (r.0, r.1);
        if !rows.windows(2).all(|w| key(&w[0]) < key(&w[1])) || rows.iter().any(|&(ship, yard, ..)| {
            units.get(ship).is_none_or(|u| u.kind != EntityKind::Craft) || !units.contains(yard)
        }) {
            return false;
        }
        self.unreached = rows;
        true
    }

    /// The yards given up, for the digest; nothing while there are none, so other worlds hash as before.
    pub(crate) fn hash_unreached(&self, h: &mut Fnv) {
        if self.unreached.is_empty() {
            return;
        }
        h.str("unreached-yards-v1");
        h.u64(self.unreached.len() as u64);
        for &(ship, yard, at, since) in &self.unreached {
            h.u64(u64::from(ship.0));
            h.u64(u64::from(yard.0));
            for part in [at.x, at.y, at.z] {
                h.fixed(part);
            }
            h.u64(since);
        }
    }

    fn push(&mut self, yard: EntityId, ship: EntityId) {
        self.end(ship);
        match self.queues.binary_search_by_key(&yard, |(y, _)| *y) {
            Ok(i) => self.queues[i].1.push(ship),
            Err(i) => self.queues.insert(i, (yard, vec![ship])),
        }
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("repairs-v1");
        if self.has_priority() {
            h.str("priority-repair");
            h.u64(self.priority.len() as u64);
            for ship in &self.priority {
                h.u64(u64::from(ship.0));
            }
        }
        h.u64(self.queues.len() as u64);
        for (y, q) in &self.queues {
            h.u64(u64::from(y.0));
            h.u64(q.len() as u64);
            for s in q {
                h.u64(u64::from(s.0));
            }
        }
        // Only when there are any, so worlds without repair ships hash as before.
        if !self.beams.is_empty() {
            h.str("repair-beams-v1");
            h.u64(self.beams.len() as u64);
            for (s, t, unflagged) in &self.beams {
                h.u64(u64::from(s.0));
                h.u64(u64::from(t.0));
                h.u64(u64::from(*unflagged));
            }
        }
        if !self.motions.is_empty() {
            h.str("repair-dock-motions-v1");
            h.u64(self.motions.len() as u64);
            for &(ship, yard, motion) in &self.motions {
                h.u64(u64::from(ship.0));
                h.u64(u64::from(yard.0));
                match motion {
                    DockMotion::Aligning { start, heading, t } => {
                        h.u64(0);
                        for value in [start.x, start.y, start.z, heading.0, heading.1, t] { h.fixed(value); }
                    }
                    DockMotion::Docked => h.u64(1),
                    DockMotion::Leaving => h.u64(2),
                    DockMotion::Launching { exit } => {
                        h.u64(3);
                        for value in [exit.x, exit.y, exit.z] { h.fixed(value); }
                    }
                }
            }
        }
    }

    pub(crate) fn to_rec(&self) -> RepairsRec {
        let Repairs { queues, beams, motions: _ /* `dock_motions` */, priority: _ /* `priority_rows` */, unreached: _ /* `unreached_rows` */, trip_marks: _ /* `trip_mark_rows` */ } = self;
        RepairsRec { version: 2, queues: queues.clone(), beams: beams.clone() }
    }

    /// Ascending yards, no empty queue, no ship twice, every id in the world; beams by
    /// ascending repair ship, none on itself or also queued at a yard.
    pub(crate) fn from_rec(rec: RepairsRec, exists: impl Fn(EntityId) -> bool) -> Option<Repairs> {
        if rec.version != 2 || !rec.queues.windows(2).all(|w| w[0].0 < w[1].0) || !rec.beams.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        if rec.beams.iter().any(|(s, t, _)| s == t || !exists(*s) || !exists(*t) || rec.queues.iter().any(|(_, q)| q.contains(s))) {
            return None;
        }
        let mut seen: Vec<EntityId> = Vec::new();
        for (y, q) in &rec.queues {
            if q.is_empty() || !exists(*y) || q.iter().any(|s| !exists(*s) || s == y) {
                return None;
            }
            seen.extend(q.iter().copied());
        }
        let n = seen.len();
        seen.sort();
        seen.dedup();
        (seen.len() == n).then_some(Repairs { queues: rec.queues, beams: rec.beams, motions: Vec::new(), priority: Vec::new(), unreached: Vec::new(), trip_marks: Vec::new() })
    }
}

pub(super) fn alive(e: &Entity) -> bool {
    e.hull[0] > Fixed::ZERO && !e.flags.contains(UnitFlags::DYING)
}

/// Saturating `a x b` for non-negative quantities.
fn mul(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(((i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// `per_second / TICK_HZ`: one tick's share.
fn per_tick(per_second: Fixed) -> Fixed {
    Fixed::from_bits(per_second.to_bits() / i64::from(TICK_HZ))
}

impl Sim {
    /// The yard queues (SIM-40).
    pub fn repairs(&self) -> &Repairs {
        &self.repairs
    }

    fn repair_team(&self, a: PlayerId, b: PlayerId) -> bool {
        let team_of = |p: PlayerId| self.players.iter().find(|(q, _)| *q == p).map(|(_, t)| *t);
        a == b || team_of(a).is_some() && team_of(a) == team_of(b)
    }

    /// A yard `ship` (owned by `owner`) may repair at.
    pub(super) fn repair_yard_ok(&self, db: &ContentDb, yard: EntityId, owner: PlayerId) -> bool {
        self.units.get(yard).is_some_and(|y| {
            let Some(def) = db.unit(y.def) else { return false };
            y.kind == EntityKind::Station
                && alive(y)
                && y.progress.is_none_or(|p| p >= Fixed::ONE)
                && def.is_repair_facility(db.profile())
                && YardRules::of(db.profile()).access.allows(YardOwner {
                    own: y.owner == owner,
                    team_mate: self.repair_team(y.owner, owner),
                    confirmed_ally: self.diplomacy().confirmed_ally(owner, y.owner),
                    upgrade_opens: self.fleet_ops4.ally_yards.contains(&yard)
                        || (def.repair.allied_upgrade.is_some() && self.ai_seats.contains(&y.owner)),
                })
        })
    }

    /// Whether the unit needs anything a yard gives (S).
    pub(super) fn needs_repair(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(u) = self.units.get(id) else { return false };
        if db.unit(u.def).is_none() {
            return false;
        }
        if u.hull[0] < u.hull[1] {
            return true;
        }
        let pools = if u.shields.directional { 4 } else { 1 };
        let rules = DownedShieldRules::of(db.profile());
        let effect = self.specials.shields_held(id, self.clock);
        // Stock Armada II's timed effect empties the pool, which STA64 leaves as it is until the effect ends (S).
        let emptied = rules.timed_effect == TimedShieldEffect::LeavesNoRecord && effect;
        let recorded = self.nebula_shields.recorded(id).is_some() || rules.timed_effect == TimedShieldEffect::Records && effect;
        let asked = u.shields.max > Fixed::ZERO && !(rules.record_hides_the_damage && recorded);
        if asked && (emptied || u.shields.now[..pools].iter().zip(u.shields.caps()).any(|(s, max)| *s < max)) {
            return true;
        }
        let row = self.subsystems.get(id).unwrap_or_default();
        if (0..5).any(|n| self.system_needs_repair(id, n, row.damage[n])) {
            return true;
        }
        u.crew.is_some_and(|[now, max]| {
            let missing = max - now;
            missing >= CREW_SLACK && self.economy.crew_of(u.owner).is_some_and(|pool| pool.min(missing) >= CREW_SLACK)
        })
    }

    /// The yard a craft with no named one goes to, of those `open` to it. A yard that is being recycled is not
    /// chosen: it would be gone before the ship is done (STA64's own rule; not measured). A player may still name it.
    fn choose_yard(&self, db: &ContentDb, u: &Entity, open: impl Fn(EntityId) -> bool) -> Option<EntityId> {
        let candidates: Vec<YardCandidate> = self
            .units
            .iter()
            .filter(|y| self.repair_yard_ok(db, y.id, u.owner) && self.recycles.job_of(y.id).is_none() && open(y.id))
            .map(|y| YardCandidate {
                id: y.id,
                surface_distance: surface_gap(db, u, y),
                queued: self.repairs.len_at(y.id),
            })
            .collect();
        YardRules::of(db.profile()).choice.pick(&candidates, u.stats.max_speed)
    }

    /// The yard the computer's craft `id` retreats to: the one [`Sim::apply_repair`] would choose, but for those it
    /// did not get to from here ([`Sim::end_repair_trip`]).
    pub(super) fn retreat_yard(&self, db: &ContentDb, id: EntityId) -> Option<EntityId> {
        let u = self.units.get(id)?;
        if db.unit(u.def)?.repair.can_shipyard_repair == Some(false) || !self.needs_repair(db, id) {
            return None;
        }
        self.choose_yard(db, u, |yard| !self.repairs.unreached.iter().any(|&(s, y, ..)| s == id && y == yard))
    }

    /// Whether `ship`, in a yard's line, has nowhere to go for now: it is on the dock motion, it is the first while the
    /// yard takes nobody in (a ship is still leaving, or the yard itself is held), or it is behind the first and about
    /// as near to its place as the line lets it be. The ships take up room there, most of all where the map's edge puts
    /// several places on one point. The first in line and every ship still on its way are on a move like any other: the
    /// stuck-order watch ([`crate::watchdog`]) sees to them.
    pub(crate) fn waits_at_yard(&self, ship: EntityId) -> bool {
        if self.repairs.guided(ship) {
            return true;
        }
        let (Some(yard), Some(u), Some(db)) = (self.repairs.yard_of(ship), self.units.get(ship), self.content.as_deref()) else { return false };
        let line = self.repairs.queue(yard);
        if line.first() == Some(&ship) {
            return self.repairs.is_left(yard) || self.specials.update_skipped(db.profile(), yard, self.clock);
        }
        let Some(place) = u.target else { return true };
        let ships = line.iter().filter_map(|&id| self.units.get(id));
        let reach = ships.fold(entry_reach(u), |reach, other| reach + self.full_radius(other.def));
        crate::group::dist_sq_xz(u.pos, place) <= u128::from(reach.to_bits().unsigned_abs()).pow(2)
    }

    /// Whether `ship` is in a yard's line, but not the first.
    pub(crate) fn behind_in_line(&self, ship: EntityId) -> bool {
        self.repairs.yard_of(ship).is_some_and(|yard| self.repairs.queue(yard).first() != Some(&ship))
    }

    /// The stuck-order watch ended the order of `ship`: a repair trip leaves the yard's line, which would set its goal
    /// again. A computer's ship would come back at once, being as damaged as before, so it leaves this yard out until
    /// it is somewhere else or some time has passed ([`Sim::forget_unreached_yards`]). An order that names the ship is tried again.
    pub(crate) fn end_repair_trip(&mut self, ship: EntityId) {
        let Some(yard) = self.repairs.yard_of(ship) else { return };
        self.repairs.end(ship);
        self.repairs.unmark_trip(ship);
        let Some(u) = self.units.get(ship).filter(|u| self.a2_computer_seat(u.owner)) else { return };
        let row = (ship, yard, u.pos, self.clock);
        match self.repairs.unreached.binary_search_by_key(&(ship, yard), |r| (r.0, r.1)) {
            Ok(i) => self.repairs.unreached[i] = row,
            Err(i) => self.repairs.unreached.insert(i, row),
        }
    }

    /// Yards a ship did not get to are open to it again once it is [`ELSEWHERE`] from where it stood, and after
    /// [`TRY_AGAIN`]: what closed the way may have gone.
    pub(super) fn forget_unreached_yards(&mut self) {
        let (units, clock) = (&self.units, self.clock);
        self.repairs.unreached.retain(|&(ship, _, at, since)| {
            clock.saturating_sub(since) < TRY_AGAIN && units.get(ship).is_some_and(|u| crate::group::dist_sq_xz(u.pos, at) <= u128::from(ELSEWHERE.to_bits().unsigned_abs()).pow(2))
        });
    }

    /// Whether `u` is a craft a yard takes in: it can get there, its class may be repaired there and it needs repair.
    fn yard_takes(&self, db: &ContentDb, u: &Entity) -> bool {
        u.kind == EntityKind::Craft
            && alive(u)
            && u.mobile()
            && db.unit(u.def).is_some_and(|def| def.repair.can_shipyard_repair != Some(false))
            && (self.needs_repair(db, u.id) || self.production.depleted(db, u.id).is_some())
    }

    /// The craft an order to a yard would be taken for, ascending id ([`crate::view::WorldView::yard_takes`]).
    pub(crate) fn yard_takes_rows(&self) -> Vec<EntityId> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        self.units.iter().filter(|u| self.yard_takes(db, u)).map(|u| u.id).collect()
    }

    /// `Order::Repair`: queue each eligible ship at the given yard, else the
    /// best one. False when no ship was queued.
    pub(crate) fn apply_repair(&mut self, player: PlayerId, units: &[EntityId], yard: Option<EntityId>, priority: bool) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let mut ids = units.to_vec();
        ids.sort();
        ids.dedup();
        // An order to a yard ends the mark of an earlier trip ([`Repairs::trip_marked`]).
        for &id in &ids {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                self.repairs.unmark_trip(id);
            }
        }
        // SIM-41: a repair ship told to repair a ship that is not a yard for it beams it.
        let beamed = yard.filter(|_| !priority).map_or_else(Vec::new, |t| self.assign_beams(&db, player, &ids, t));
        // Armada II family: a repair ship under another controller takes the order and does nothing.
        let ignored = yard.filter(|_| !priority).is_some_and(|t| self.ignored_beam_orders(&db, player, &ids, t));
        ids.retain(|id| !beamed.contains(id));
        if ids.is_empty() && !beamed.is_empty() {
            return true;
        }
        let mut taken = Vec::new();
        let mut kept = false;
        let rules = YardRules::of(db.profile());
        for id in ids {
            let Some(u) = self.units.get(id) else { continue };
            if (player.is_player() && u.owner != player) || !self.yard_takes(&db, u) {
                continue;
            }
            // A second order to a ship already queued, at the named yard or at any when none is named.
            if (rules.second_order_keeps_place || priority) && let Some(at) = self.repairs.yard_of(id) && yard.is_none_or(|y| y == at) {
                if priority { self.repairs.prioritize(id); }
                kept = true;
                continue;
            }
            let needs_health = self.needs_repair(&db, id);
            let compatible = |y| needs_health || self.production.squad_yard(&db, &self.units, id, y);
            let chosen = match yard {
                Some(y) => (self.repair_yard_ok(&db, y, u.owner) && compatible(y)).then_some(y),
                None => self.choose_yard(&db, u, compatible),
            };
            let Some(y) = chosen else { continue };
            self.repairs.push(y, id);
            self.production.squad_arrival(&db, &self.units, id, y);
            if priority { self.repairs.prioritize(id); }
            taken.push(id);
        }
        if taken.is_empty() {
            return kept || ignored || !beamed.is_empty();
        }
        // Like every order that replaces what a unit is doing.
        self.weapons.stop_attack(&self.units, player, &taken);
        self.economy.cancel(self.content.as_deref(), &self.units, player, &taken);
        self.production.cancel(&db, &self.units, &mut self.economy, player, &taken);
        self.clear_scripted(player, &taken);
        // Also when no order sent it (a computer seat's retreat): a group must not follow its leader to the yard.
        self.leave_groups(&taken);
        for &id in &taken {
            // Only for those the yard takes: a ship of the order that needs no repair goes on with its work.
            self.recycles.end(id);
            self.colonies.end_process(id, false);
            self.watchdog.remove(id);
            self.movement.clear_waypoints(id);
            let to = self.repairs.yard_of(id).and_then(|y| self.units.get(y)).map(|y| y.pos);
            self.set_target(id, to);
        }
        true
    }

    /// What other orders do to a ship in a repair queue: they take it out.
    pub(crate) fn repairs_after_order(&mut self, player: PlayerId, order: &crate::command::Order) {
        use crate::command::Order;
        let units: &[EntityId] = match order {
            Order::Repair { .. } | Order::PriorityRepair { .. } => return,
            Order::Stop { units }
            | Order::StandDown { units }
            | Order::StopKeepingQueue { units }
            | Order::Move { units, .. }
            | Order::MoveWarp { units, .. }
            | Order::Attack { units, .. }
            | Order::TacticalAttack { units, .. }
            | Order::Mine { units, .. }
            | Order::Patrol { units, .. }
            | Order::SearchAndDestroy { units }
            | Order::Scout { units }
            | Order::AttackAny { units }
            | Order::AttackPoint { units, .. }
            | Order::TacticalAttackPoint { units, .. }
            | Order::Follow { units, .. }
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. }
            | Order::Transport { units, .. }
            | Order::Decommission { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        for &id in units {
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                if !matches!(order, Order::Stop { .. } | Order::StandDown { .. } | Order::StopKeepingQueue { .. }) {
                    self.production.end_squad_visits(&[id]);
                }
                self.leave_yard_line(id);
            }
        }
    }

    /// A new order takes `id` out of its yard's line, unless it is on its way out of the yard already: it steers to
    /// the new target only after clearing the hull, or collision resolution could eject it from inside the builder.
    pub(crate) fn leave_yard_line(&mut self, id: EntityId) {
        if !matches!(self.repairs.motion(id), Some(DockMotion::Launching { .. } | DockMotion::Leaving)) {
            self.repairs.end(id);
        }
    }

    /// The repair parts of the mission rows ([`Sim::producer_rows`]): each yard's line, head
    /// first, and the ship it is repairing; each repair ship's target. The ship being repaired is
    /// the one docked at the yard's repair berth (the engine sets it when the ship docks, read
    /// from the executable, static), or, where STA64 has no berth geometry, the head of the line
    /// within the dock reach.
    pub(crate) fn fill_repair_rows(&self, db: &ContentDb, rows: &mut std::collections::BTreeMap<EntityId, crate::view::ProducerRow>) {
        use crate::view::ProducerRow;
        for (yard, line) in &self.repairs.queues {
            let Some(y) = self.units.get(*yard) else { continue };
            let line: Vec<_> = line.iter().copied().filter(|&s| self.units.contains(s)).collect();
            if line.is_empty() {
                continue;
            }
            let repairing = line.first().copied().filter(|&head| self.at_berth(db, y, head));
            let row = ProducerRow::entry(rows, *yard);
            row.repairing = repairing;
            row.repair_line = line;
        }
        for &(ship, target, _) in &self.repairs.beams {
            if self.units.contains(ship) && self.units.contains(target) {
                ProducerRow::entry(rows, ship).repair_target = Some(target);
            }
        }
    }

    /// Whether `head`, first in the repair line of `yard`, is where the yard repairs it.
    fn at_berth(&self, db: &ContentDb, yard: &Entity, head: EntityId) -> bool {
        match self.repairs.motion(head) {
            Some(motion) => motion == DockMotion::Docked,
            None => self.units.get(head).is_some_and(|u| {
                let framed = db.unit(u.def).zip(db.unit(yard.def)).is_some_and(|(craft, bay)| DockFrame::new(db.profile(), yard, bay, craft, Fixed::ZERO).is_some());
                !framed && has_reached_station(db, u, yard, reaches(db).0)
            }),
        }
    }

    /// The craft and stations a yard or a repair ship's beam repairs now, ascending.
    pub(super) fn craft_served(&self, db: &ContentDb) -> Vec<EntityId> {
        let mut served: Vec<EntityId> = self.service_scales(db).map(|(id, _)| id).collect();
        served.sort_unstable();
        served
    }

    /// Each yard and beam at work on a craft now, with its repair scale (1 at a yard, the repair ship's
    /// `repairRate` for a beam).
    pub(super) fn service_scales<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = (EntityId, Fixed)> + 'a {
        let in_yard = self.repairs.queues.iter().filter_map(move |(yard, line)| {
            let yard = self.units.get(*yard)?;
            line.iter().copied().find(|&ship| self.units.contains(ship)).filter(|&head| self.at_berth(db, yard, head))
        });
        in_yard.map(|id| (id, Fixed::ONE)).chain(self.beamed(db))
    }

    /// One tick of every yard queue (after combat, so a hit this tick counts).
    pub(crate) fn step_repairs(&mut self) {
        if self.repairs.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let (dock_reach, wait_reach) = reaches(&db);
        self.step_beams(&db);
        let queues = self.repairs.queues.clone();
        let fields = self.still_fields();
        self.step_repair_departures(&db, &fields);
        for (yard, ships) in queues {
            if self.specials.update_skipped(db.profile(), yard, self.clock) {
                continue;
            }
            // Drop what is no longer valid: a dead yard, a ship gone, moved to another owner,
            // or (after its own repair) no longer in need.
            let mut head = !self.repairs.is_left(yard);
            let mut waiting = if head { Fixed::ZERO } else { Fixed::from_int(50) };
            for ship in ships {
                let owner = self.units.get(ship).map(|u| u.owner);
                let motion = self.repairs.motion(ship);
                // A crewless craft cannot approach the yard. A craft already
                // inside can still receive crew from the yard.
                let stranded = motion != Some(DockMotion::Docked) && self.is_derelict(ship) == Some(true);
                let valid = !stranded && owner.is_some_and(|o| self.repair_yard_ok(&db, yard, o))
                    && self.units.get(ship).is_some_and(|u| alive(u) && u.kind == EntityKind::Craft);
                let visiting = self.production.squad_needs_berth(ship, yard);
                let arrived = visiting && valid && head && self.units.get(yard).is_some_and(|y| self.at_berth(&db, y, ship));
                if arrived { self.production.squad_serviced(ship, yard); }
                if !valid || !self.needs_repair(&db, ship) && (!visiting || arrived) {
                    // The ship the yard just finished is the docked head of its queue.
                    if valid && head && YardRules::of(db.profile()).refills_special_energy {
                        self.specials.set_energy(&self.units, &db, ship, Fixed::from_int(i32::MAX));
                    }
                    self.repairs.end(ship);
                    // The trip is over without an order: the ship is free to leave for a yard again. One that is
                    // docked leaves the yard after its repair, which ends the mark in every case.
                    self.repairs.unmark_trip(ship);
                    self.set_target(ship, None);
                    if valid && motion == Some(DockMotion::Docked) {
                        self.repairs.set_motion(ship, yard, DockMotion::Leaving);
                        head = false;
                        waiting = Fixed::from_int(50);
                    }
                    continue;
                }
                let (Some(u), Some(y)) = (self.units.get(ship), self.units.get(yard)) else { continue };
                if let (Some(craft), Some(bay)) = (db.unit(u.def), db.unit(y.def))
                    && let Some(frame) = dock_frame(&db, y, bay, craft, waiting)
                {
                    waiting = waiting + (craft.class_radius() * Fixed::from_int(2)).max(Fixed::from_int(25));
                    if head {
                        self.step_repair_approach(&db, ship, yard, frame, motion, &fields);
                        head = false;
                    } else {
                        self.set_target(ship, Some(self.repair_entry(frame.entry, craft, &fields)));
                    }
                    continue;
                }
                let (docks, waits) = (has_reached_station(&db, u, y, dock_reach), has_reached_station(&db, u, y, wait_reach));
                let ypos = y.pos;
                if head {
                    head = false;
                    if docks {
                        self.set_target(ship, None);
                        self.service(&db, ship);
                    } else {
                        self.set_target(ship, Some(ypos));
                    }
                } else if waits {
                    self.set_target(ship, None);
                } else {
                    self.set_target(ship, Some(ypos));
                }
            }
        }
    }

    fn repair_entry(&self, point: crate::Vec3, craft: &sta_content::UnitDef, fields: &[Solid]) -> crate::Vec3 {
        let mut point = crate::regions::entry_beside(fields.iter(), point, craft);
        if let Some((low, high)) = self.bounds {
            point.x = point.x.clamp(low.x, high.x);
            point.z = point.z.clamp(low.z, high.z);
        }
        point
    }

    fn step_repair_approach(&mut self, db: &ContentDb, ship: EntityId, yard: EntityId, frame: DockFrame, motion: Option<DockMotion>, fields: &[Solid]) {
        // A paused ship does not follow the approach; the yard goes on working on a docked one.
        if motion != Some(DockMotion::Docked) && self.specials.update_skipped(db.profile(), ship, self.clock) {
            return;
        }
        let Some(craft) = self.units.get(ship).and_then(|u| db.unit(u.def)) else { return };
        let entry = self.repair_entry(frame.entry, craft, fields);
        let u = self.units.get_mut(ship).expect("valid repair ship");
        match motion {
            Some(DockMotion::Docked) => {
                u.pos = frame.point;
                u.heading = frame.heading;
                self.service(db, ship);
            }
            Some(DockMotion::Aligning { start, heading, t }) => {
                let t = frame.approach(u, start, heading, t);
                let next = if t >= Fixed::ONE {
                    u.speed = Fixed::ZERO;
                    u.omega = Fixed::ZERO;
                    u.pos = frame.point;
                    u.heading = frame.heading;
                    DockMotion::Docked
                } else {
                    DockMotion::Aligning { start, heading, t }
                };
                self.repairs.set_motion(ship, yard, next);
            }
            _ => {
                let reach = entry_reach(u);
                if crate::group::dist_sq_xz(u.pos, entry) <= u128::from(reach.to_bits().unsigned_abs()).pow(2) {
                    u.target = None;
                    self.repairs.set_motion(ship, yard, DockMotion::Aligning { start: u.pos, heading: u.heading, t: Fixed::ZERO });
                } else {
                    u.target = Some(entry);
                }
            }
        }
    }

    fn step_repair_departures(&mut self, db: &ContentDb, fields: &[Solid]) {
        let leaving: Vec<_> = self.repairs.motions.iter().filter_map(|&(ship, yard, motion)| {
            match motion {
                DockMotion::Leaving => Some((ship, yard, None)),
                DockMotion::Launching { exit } => Some((ship, yard, Some(exit))),
                _ => None,
            }
        }).collect();
        let held_up = |sim: &Sim, ship: EntityId| sim.units.get(ship)
            .is_some_and(|u| crate::regions::hold_up(fields.iter(), u.pos, sim.body_radius(u.def)));
        for (ship, yard, launch) in leaving {
            if self.specials.update_skipped(db.profile(), ship, self.clock) {
                continue;
            }
            if let Some(exit) = launch {
                if let Some(u) = self.units.get_mut(ship).filter(|u| alive(u)) {
                    if !u.mobile() { continue; }
                    let out = super::dock::launch_step(u, exit);
                    if !out && !held_up(self, ship) { continue; }
                    let u = self.units.get_mut(ship).expect("the ship leaving");
                    if u.target == Some(exit) { u.target = None; }
                }
                self.repairs.end(ship);
                continue;
            }
            let frame = self.units.get(ship).zip(self.units.get(yard)).and_then(|(u, y)| {
                if !alive(u) || !self.repair_yard_ok(db, yard, u.owner) { return None; }
                dock_frame(db, y, db.unit(y.def)?, db.unit(u.def)?, Fixed::ZERO)
            });
            if let Some(frame) = &frame {
                let u = self.units.get_mut(ship).expect("valid repair ship");
                let out = frame.depart(u);
                if !out && !held_up(self, ship) { continue; }
                let u = self.units.get_mut(ship).expect("valid repair ship");
                // The berth drove the departure. Resume free flight along that
                // axis with a fresh control frame, clearing the approach vector
                // held by craft that can move independently of their facing.
                crate::kinematics::borg::carry(u, u.heading);
                crate::kinematics::borg::hold_facing(u);
            }
            self.repairs.end(ship);
            if a_repair_ends_special_forces(db.profile()) {
                self.switches.edit(ship, |s| s.special_forces = false);
            }
            if frame.is_some() {
                self.production.recompute_rally(db, &self.units, yard);
            }
            let rally = frame.and_then(|_| self.production.repair_rally(db, &self.units, yard, self.bounds));
            // An order given while it was leaving goes before the yard's rally point.
            if self.units.get(ship).is_some_and(|u| u.target.is_none()) {
                self.set_target(ship, rally);
            }
        }
    }

    /// One tick of the yard's work on a docked ship (S).
    pub(super) fn service(&mut self, db: &ContentDb, id: EntityId) {
        let Some(u) = self.units.get(id) else { return };
        if db.unit(u.def).is_none() {
            return;
        }
        let owner = u.owner;
        // Crew from the team pool.
        if let Some([now, max]) = u.crew
            && max - now >= CREW_SLACK
        {
            let want = per_tick(db.rules().cfg.yard_crew_per_sec()).min(max - now);
            if want > Fixed::ZERO {
                let got = self.economy.withdraw_crew(owner, want);
                if let Some(u) = self.units.get_mut(id) {
                    u.crew = Some([(now + got).min(max), max]);
                }
            }
        }
        self.repair_systems(db, id, Fixed::ONE);
        let one_pool = self.units.get(id).is_some_and(|u| db.unit(u.def).is_some_and(|def| a1_health(u, def, db)));
        match YardRules::of(db.profile()).hull {
            HullRepair::PoolByShieldRate { pace } if one_pool => self.regenerate_pool_at_yard(db, id, pace),
            HullRepair::PoolByShieldRate { .. } | HullRepair::HealthRate => self.repair_hull(db, id, Fixed::ONE),
        }
        self.restore_shields(db, id, Fixed::ONE);
    }

    /// [`HullRepair::PoolByShieldRate`]: one tick of the yard's work on the craft's one pool.
    /// Whether the craft regenerates on its own in the same tick, as it does here, was not read.
    fn regenerate_pool_at_yard(&mut self, db: &ContentDb, id: EntityId, pace: i32) {
        // A nebula or a cloak that holds the pool gives it back itself.
        if self.nebula_shields.pool_held(id) || self.is_derelict(id) == Some(true) {
            return;
        }
        let tick = self.clock;
        let Some(u) = self.units.get_mut(id) else { return };
        let Some(def) = db.unit(u.def) else { return };
        let mut ticks = pace;
        if u.hull[0] == A1_HEALTH_ZERO {
            let wait = self.zero_shield_holds.until(id, 0).saturating_sub(tick);
            if wait > pace as u64 {
                self.zero_shield_holds.set(id, 0, tick + wait - pace as u64);
                return;
            }
            self.zero_shield_holds.clear_pool(id, 0);
            ticks -= wait as i32;
        }
        let gain = mul(def.shields.recharge, Fixed::from_int(ticks));
        u.hull[0] = if u.hull[1] - u.hull[0] <= gain { u.hull[1] } else { u.hull[0] + gain };
    }

    /// Shields at [`SHIELD_REPAIR_PACE`] times the unit's own recharge rate, times `scale` (S), under
    /// [`ShieldRepair::AfterShieldDelay`] with what the craft's `shieldDelay` countdown leaves
    /// of it ([`Sim::dock_shield_countdown`]).
    pub(super) fn restore_shields(&mut self, db: &ContentDb, id: EntityId, scale: Fixed) {
        let Some(u) = self.units.get(id) else { return };
        let Some(def) = db.unit(u.def) else { return };
        let shield_rate = def.shields.recharge * Fixed::from_int(TICK_HZ as i32);
        let below = u.shields.now.iter().zip(u.shields.caps()).take(if u.shields.directional { 4 } else { 1 }).any(|(now, max)| *now < max);
        let full = mul(SHIELD_REPAIR_PACE, scale);
        let ticks = match YardRules::of(db.profile()).shields {
            ShieldRepair::AtOnce => full,
            ShieldRepair::AfterShieldDelay if below && def.shields.recharge > Fixed::ZERO => self.dock_shield_countdown(id, full),
            ShieldRepair::AfterShieldDelay => return,
        };
        let Some(u) = self.units.get_mut(id) else { return };
        if u.shields.max > Fixed::ZERO && ticks > Fixed::ZERO {
            let gain = if ticks == full { mul(mul(per_tick(shield_rate), SHIELD_REPAIR_PACE), scale) } else { mul(per_tick(shield_rate), ticks) };
            let pools = if u.shields.directional { 4 } else { 1 };
            let caps = u.shields.caps();
            for (pool, cap) in u.shields.now[..pools].iter_mut().zip(caps) {
                *pool = (*pool + gain).min(cap);
            }
        }
    }

    /// The race's repair-time factors for unit `id` (the engine's defaults 1, 2, 4, 0.5, 0.25
    /// where the race leaves a key out, S) and its crew share now (1 without crew capacity).
    pub(super) fn repair_factors(&self, db: &ContentDb, id: EntityId) -> (RepairTimeFactors, Fixed) {
        let r = db.rules().race_repair_of(self.unit_race(id).unwrap_or("")).unwrap_or_default();
        let factors = RepairTimeFactors {
            strength: r.strength.unwrap_or(Fixed::ONE),
            yellow: r.yellow.unwrap_or(Fixed::from_int(2)),
            red: r.red.unwrap_or(Fixed::from_int(4)),
            crew_yellow_status: r.crew_yellow_status.unwrap_or(Fixed::from_bits(1 << 31)),
            crew_red_status: r.crew_red_status.unwrap_or(Fixed::from_bits(1 << 30)),
        };
        let crew_fraction = self.units.get(id).and_then(|u| u.crew).filter(|c| c[1] > Fixed::ZERO).map_or(Fixed::ONE, |[n, m]| Fixed::from_bits(((i128::from(n.to_bits()) << 32) / i128::from(m.to_bits())).clamp(0, i128::from(i64::MAX)) as i64));
        (factors, crew_fraction)
    }

    /// The part of a yard's work a repair ship's beam also does (SIM-41): systems at 100 points
    /// per second by their modified repair time, hull at 100 times `healthRate`, both times
    /// `scale` (1 at a yard, the repair ship's `repairRate` for a beam; read from the
    /// executable, static).
    pub(crate) fn repair_systems_and_hull(&mut self, db: &ContentDb, id: EntityId, scale: Fixed) {
        self.repair_systems(db, id, scale);
        self.repair_hull(db, id, scale);
    }

    /// The systems of `id` a yard or a repair ship mends (bit `n`).
    pub(super) fn service_mends(&self, db: &ContentDb, id: EntityId) -> u8 {
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return 0 };
        let row = self.subsystems.get(id).unwrap_or_default();
        (0..5usize)
            .filter(|&n| def.system_hit_points[n] > Fixed::ZERO && self.unmended(id, n, &row) && !self.permanently_disabled(id, n) && !self.repair_waits(db, id, n))
            .fold(0u8, |bits, n| bits | 1 << n)
    }

    /// Systems, by their modified repair time.
    fn repair_systems(&mut self, db: &ContentDb, id: EntityId, scale: Fixed) {
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return };
        // The timed hyper effect divides each system's modified time, as in passive repair.
        let hyper = self.hyper_repair_factor(db, id);
        let (factors, crew_fraction) = self.repair_factors(db, id);
        let budget = mul(per_tick(Fixed::from_int(100)), scale);
        let mends = self.service_mends(db, id);
        for n in (0..5usize).filter(|&n| mends & (1 << n) != 0) {
            let per_point = super::passive::modified_seconds_per_point(def, n, db.profile(), factors, crew_fraction, true, hyper);
            let healed = super::passive::points_mended(budget, per_point);
            self.yard_repair_system(id, n, healed);
        }
    }

    /// Hull, at 100 times `healthRate`.
    fn repair_hull(&mut self, db: &ContentDb, id: EntityId, scale: Fixed) {
        let Some(def) = self.units.get(id).and_then(|u| db.unit(u.def)) else { return };
        let shield_rate = def.shields.recharge * Fixed::from_int(TICK_HZ as i32);
        let health_rate = def.stats.health_rate.unwrap_or_else(|| mul(shield_rate, crate::combat::damage::DEFAULT_HEALTH_RATE_SHARE));
        // The timed hyper effect scales the hull by its reciprocal (whether the original speeds it up is not traced).
        let hull_scale = self.hyper_repair_factor(db, id).map_or(scale, |repair| mul(scale, Fixed::ONE / repair));
        let Some(u) = self.units.get_mut(id) else { return };
        if health_rate > Fixed::ZERO {
            let gain = mul(mul(per_tick(health_rate), Fixed::from_int(100)), hull_scale);
            u.hull[0] = (u.hull[0] + gain).min(u.hull[1]);
        }
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod rows_tests;

/// The yard's dock frame ([`DockFrame::new`]) for a ship `waiting` behind the head: the head's
/// entry and exit clear of the yard's collision shape for this craft ([`DockFrame::clear_of`]),
/// then the ship's place `waiting` further back from that entry, so the queue keeps its spacing
/// however far the entry stepped.
pub(super) fn dock_frame(db: &ContentDb, yard: &crate::world::Entity, bay: &sta_content::UnitDef, craft: &sta_content::UnitDef, waiting: Fixed) -> Option<DockFrame> {
    let head = DockFrame::new(db.profile(), yard, bay, craft, Fixed::ZERO)?;
    Some(head.clear_of_station(db, yard, craft).behind(waiting))
}
