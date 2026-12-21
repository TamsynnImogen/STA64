//! Yard repair at runtime (SIM-40): `Order::Repair`, the yard queues and the
//! service of the ship at the head of each queue.
//!
//! Rules, with their grades (**S** read from the Armada II executable,
//! static; **D** read from data; **ours** STA64's own choice; nothing here is
//! measured on a running game):
//!
//! - *Yards (D, S).* A finished, live station whose ODF says
//!   `repairFacility = 1`, owned by: the ship's owner in Sta2Classic (stock
//!   takes its own team object's yards only, S); the owner or a confirmed ally
//!   in Armada I; the owner or a confirmed ally's yard opened by its
//!   `alliedRepairUpgrade` in the FO profiles (H; or an AI-owned ally yard
//!   whose class names one, without the upgrade built); the owner or a team mate in
//!   Native (ours).
//! - *Ships (D).* A live craft that can move, owned by the ordering player
//!   (any for scripts), whose ODF does not say `canShipyardRepair = 0`, and
//!   that needs repair (below).
//! - *Which yard (S).* The order's yard when it is eligible, else the lowest
//!   `surface distance / speed + 5 x queue length` (`super::select_repair_yard`);
//!   the FO hooks' replacement weighs the queue 2 (H; Armada I takes the nearest).
//! - *Needs repair (S).* Hull below maximum, shields below maximum, a damaged
//!   system, or at least 0.1 crew missing that the team pool can give.
//! - *Roots* (Fo4 profile): both reaches are [`ROOTS_EXTRA_REACH`] larger (changelog, not
//!   measured).
//! - *Queue (S, ours).* Armada II-family ships approach the yard's repair
//!   hardpoint in queue order and receive service once aligned. The legacy
//!   proximity path remains for other profiles or yards without geometry.
//! - *Service per second (S).* Crew: `BASE_CREW_PER_SEC` (`yard_crew_per_sec`)
//!   from the team pool, up to the missing crew. Shields: 50 x the unit's
//!   `shieldRate`. Each damaged system: 100 / its modified repair time per
//!   point (Armada I's key is the whole system's time, divided by its hit
//!   points: `super::seconds_per_hit_point`)
//!   (`super::a2_modified_system_time` with the race's `repairStrength`,
//!   `repairYellow`, `repairRed`, `crewYellowStatus`, `crewRedStatus`; the
//!   engine's defaults 1, 2, 4, 0.5, 0.25 when the race leaves them out, S).
//!   Hull: 100 x `healthRate`, which defaults to 0.2 x `shieldRate` (S).
//! - *A system with no `<system>RepairTime`*: the engine's built-in time per
//!   point (`super::passive::ABSENT_SECONDS_PER_POINT`, S) in the Armada II
//!   family, as passive repair; Armada I and Native restore it at once.
//! - *End.* A docked ship clears the yard before taking its rally order.
//!   Any other order, Stop, the yard's loss or a change of owner of either
//!   ends it; nothing is refunded (there is no cost).
//!
//! Roots refills the special energy of a ship whose
//! repair ends at the head of a queue, and a second repair order to a queued
//! ship keeps its place (priority repair; changelog, not measured).

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ};

use super::{FLEET_OPS_QUEUE_WEIGHT, RepairTimeFactors, STOCK_QUEUE_WEIGHT, YardCandidate, select_repair_yard};
use super::dock::{DockFrame, DockMotion};
use crate::Sim;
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
    let extra = if db.profile() == sta_content::Profile::Fo4 { ROOTS_EXTRA_REACH } else { Fixed::ZERO };
    (DOCK_REACH + extra, WAIT_REACH + extra)
}

/// 0.1 crew: less missing than this does not count (S).
const CREW_SLACK: Fixed = Fixed::from_bits(429_496_730);

/// The yard queues: `(yard, ships in arrival order)`, ascending yard; and the repair ships'
/// beams (SIM-41): `(repair ship, target, hold)`, ascending ship; `hold`: taken on its own
/// within range (Roots' medium autonomy), so the ship does not move for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repairs {
    queues: Vec<(EntityId, Vec<EntityId>)>,
    pub(super) beams: Vec<(EntityId, EntityId, bool)>,
    motions: Vec<(EntityId, EntityId, DockMotion)>,
    priority: Vec<EntityId>,
}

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

    pub(super) fn set_beam(&mut self, ship: EntityId, target: EntityId, hold: bool) {
        self.end(ship);
        match self.beams.binary_search_by_key(&ship, |(s, _, _)| *s) {
            Ok(i) => self.beams[i] = (ship, target, hold),
            Err(i) => self.beams.insert(i, (ship, target, hold)),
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
            let yr = db.unit(y.def).map_or(Fixed::ZERO, |d| d.radius);
            ships.extend(line.iter().copied().filter(|&ship| {
                units.get(ship).is_some_and(|u| surface(u, db.unit(u.def).map_or(Fixed::ZERO, |d| d.radius), y, yr) <= wait_reach)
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
        }
        self.queues.retain(|(y, _)| *y != id);
        self.motions.retain(|(_, y, _)| *y != id);
        self.end(id);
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
            for (s, t, hold) in &self.beams {
                h.u64(u64::from(s.0));
                h.u64(u64::from(t.0));
                h.u64(u64::from(*hold));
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
        RepairsRec { version: 2, queues: self.queues.clone(), beams: self.beams.clone() }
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
        (seen.len() == n).then_some(Repairs { queues: rec.queues, beams: rec.beams, motions: Vec::new(), priority: Vec::new() })
    }
}

pub(super) fn alive(e: &Entity) -> bool {
    e.hull[0] > Fixed::ZERO && !e.flags.contains(UnitFlags::DYING)
}

/// Saturating `a x b` for non-negative quantities.
fn mul(a: Fixed, b: Fixed) -> Fixed {
    Fixed::from_bits(((i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// Centre distance minus both radii, in 128-bit arithmetic.
pub(super) fn surface(a: &Entity, ra: Fixed, b: &Entity, rb: Fixed) -> Fixed {
    let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
    let (dx, dz) = (d(a.pos.x, b.pos.x), d(a.pos.z, b.pos.z));
    let sq = ((dx * dx + dz * dz) >> 32).min(i128::from(i64::MAX)) as i64;
    Fixed::from_bits(sq).sqrt() - ra - rb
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
            let diplomacy = crate::relations::Diplomacy::new(&self.players, &self.relations);
            let friendly = match db.profile() {
                sta_content::Profile::Sta1Classic => diplomacy.confirmed_ally(owner, y.owner),
                profile if profile.has_fo_hook() => y.owner == owner || diplomacy.confirmed_ally(owner, y.owner)
                    && (self.fleet_ops4.ally_yards.contains(&yard)
                        || (def.repair.allied_upgrade.is_some() && self.ai_seats.contains(&y.owner))),
                // Stock Armada II takes the ship's own team object's yards only (read from the
                // executable, static); a team-game ally's yard is not one.
                sta_content::Profile::Sta2Classic => y.owner == owner,
                _ => self.repair_team(y.owner, owner),
            };
            y.kind == EntityKind::Station
                && alive(y)
                && y.progress.is_none_or(|p| p >= Fixed::ONE)
                && friendly
                && def.is_repair_facility(db.profile())
        })
    }

    /// Whether the unit needs anything a yard gives (S).
    fn needs_repair(&self, db: &ContentDb, id: EntityId) -> bool {
        let Some(u) = self.units.get(id) else { return false };
        let Some(def) = db.unit(u.def) else { return false };
        if u.hull[0] < u.hull[1] {
            return true;
        }
        let pools = if u.shields.directional { 4 } else { 1 };
        if u.shields.max > Fixed::ZERO && u.shields.now[..pools].iter().zip(u.shields.caps()).any(|(s, max)| *s < max) {
            return true;
        }
        let row = self.subsystems.get(id).unwrap_or_default();
        if (0..5).any(|n| def.system_hit_points[n] > Fixed::ZERO && row.damage[n] > 0) {
            return true;
        }
        u.crew.is_some_and(|[now, max]| {
            let missing = max - now;
            missing >= CREW_SLACK && self.economy.crew_of(u.owner).is_some_and(|pool| pool.min(missing) >= CREW_SLACK)
        })
    }

    /// `Order::Repair`: queue each eligible ship at the given yard, else the
    /// best one. False when no ship was queued.
    pub(crate) fn apply_repair(&mut self, player: PlayerId, units: &[EntityId], yard: Option<EntityId>, priority: bool) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let mut ids = units.to_vec();
        ids.sort();
        ids.dedup();
        // SIM-41: a repair ship told to repair a ship that is not a yard for it beams it.
        let beamed = yard.filter(|_| !priority).map_or_else(Vec::new, |t| self.assign_beams(&db, player, &ids, t));
        ids.retain(|id| !beamed.contains(id));
        if ids.is_empty() && !beamed.is_empty() {
            return true;
        }
        let mut taken = Vec::new();
        let mut kept = false;
        let roots = db.profile() == sta_content::Profile::Fo4;
        for id in ids {
            let Some(u) = self.units.get(id) else { continue };
            let Some(def) = db.unit(u.def) else { continue };
            if u.kind != EntityKind::Craft
                || !alive(u)
                || !u.mobile()
                || (player.is_player() && u.owner != player)
                || def.repair.can_shipyard_repair == Some(false)
                || !self.needs_repair(&db, id)
            {
                continue;
            }
            // Roots' priority repair: a second order to a ship already queued (at the named yard,
            // or at any when none is named) keeps its yard and its place (changelog, not measured).
            if (roots || priority) && let Some(at) = self.repairs.yard_of(id) && yard.is_none_or(|y| y == at) {
                if priority { self.repairs.prioritize(id); }
                kept = true;
                continue;
            }
            let owner = u.owner;
            let chosen = match yard {
                Some(y) => self.repair_yard_ok(&db, y, owner).then_some(y),
                None => {
                    let speed = u.stats.max_speed;
                    let radius = def.radius;
                    let candidates: Vec<YardCandidate> = self
                        .units
                        .iter()
                        .filter(|y| self.repair_yard_ok(&db, y.id, owner))
                        .map(|y| YardCandidate {
                            id: y.id,
                            surface_distance: surface(u, radius, y, db.unit(y.def).map_or(Fixed::ZERO, |d| d.radius)),
                            queued: self.repairs.len_at(y.id),
                        })
                        .collect();
                    if db.profile() == sta_content::Profile::Sta1Classic {
                        candidates.into_iter().min_by_key(|candidate| (candidate.surface_distance, candidate.id)).map(|candidate| candidate.id)
                    } else {
                        let weight = if db.profile().has_fo_hook() { FLEET_OPS_QUEUE_WEIGHT } else { STOCK_QUEUE_WEIGHT };
                        select_repair_yard(&candidates, speed, weight)
                    }
                }
            };
            let Some(y) = chosen else { continue };
            self.repairs.push(y, id);
            if priority { self.repairs.prioritize(id); }
            taken.push(id);
        }
        if taken.is_empty() {
            return kept;
        }
        // Like every order that replaces what a unit is doing.
        self.weapons.stop_attack(&self.units, player, &taken);
        self.economy.cancel(self.content.as_deref(), &self.units, player, &taken);
        self.production.cancel(&db, &self.units, &mut self.economy, player, &taken);
        self.clear_scripted(player, &taken);
        for &id in &taken {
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
        if self.repairs.is_empty() {
            return;
        }
        let units: &[EntityId] = match order {
            Order::Repair { .. } | Order::PriorityRepair { .. } => return,
            Order::Stop { units }
            | Order::StandDown { units }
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
            | Order::Guard { units, .. }
            | Order::Colonize { units, .. }
            | Order::Transport { units, .. }
            | Order::Decommission { units, .. } => units,
            Order::Build { builder, .. } | Order::BuildFacing { builder, .. } => std::slice::from_ref(builder),
            _ => return,
        };
        for &id in units {
            // Steer to the new target only after clearing the hull. Otherwise
            // collision resolution can eject a ship from inside the builder.
            if matches!(self.repairs.motion(id), Some(DockMotion::Launching { .. } | DockMotion::Leaving)) {
                continue;
            }
            if self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player) {
                self.repairs.end(id);
            }
        }
    }

    /// The repair parts of the mission rows ([`Sim::producer_rows`]): each yard's line, head
    /// first, and the ship it is repairing; each repair ship's target. The ship being repaired is
    /// the one docked at the yard's repair berth (the engine sets it when the ship docks, read
    /// from the executable, static), or, where STA64 has no berth geometry, the head of the line
    /// within the dock reach.
    pub(crate) fn fill_repair_rows(&self, db: &ContentDb, rows: &mut std::collections::BTreeMap<EntityId, crate::view::ProducerRow>) {
        use crate::view::ProducerRow;
        let (dock_reach, _) = reaches(db);
        for (yard, line) in &self.repairs.queues {
            let Some(y) = self.units.get(*yard) else { continue };
            let line: Vec<_> = line.iter().copied().filter(|&s| self.units.contains(s)).collect();
            if line.is_empty() {
                continue;
            }
            let repairing = line.first().copied().filter(|&head| match self.repairs.motion(head) {
                Some(motion) => motion == DockMotion::Docked,
                None => self.units.get(head).is_some_and(|u| {
                    let framed = db.unit(u.def).zip(db.unit(y.def)).is_some_and(|(craft, bay)| DockFrame::new(db.profile(), y, bay, craft, Fixed::ZERO).is_some());
                    let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius);
                    !framed && surface(u, radius(u), y, radius(y)) <= dock_reach
                }),
            });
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

    /// One tick of every yard queue (after combat, so a hit this tick counts).
    pub(crate) fn step_repairs(&mut self) {
        if self.repairs.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let (dock_reach, wait_reach) = reaches(&db);
        self.step_beams(&db);
        let queues = self.repairs.queues.clone();
        self.step_repair_departures(&db);
        for (yard, ships) in queues {
            // Drop what is no longer valid: a dead yard, a ship gone, moved to another owner,
            // or (after its own repair) no longer in need.
            let mut head = !self.repairs.motions.iter().any(|&(_, dock, motion)| dock == yard && motion == DockMotion::Leaving);
            let mut waiting = if head { Fixed::ZERO } else { Fixed::from_int(50) };
            for ship in ships {
                let owner = self.units.get(ship).map(|u| u.owner);
                let motion = self.repairs.motion(ship);
                // A crewless craft cannot approach the yard. A craft already
                // inside can still receive crew from the yard.
                let stranded = motion != Some(DockMotion::Docked) && self.is_derelict(ship) == Some(true);
                let valid = !stranded && owner.is_some_and(|o| self.repair_yard_ok(&db, yard, o))
                    && self.units.get(ship).is_some_and(|u| alive(u) && u.kind == EntityKind::Craft);
                if !valid || !self.needs_repair(&db, ship) {
                    // Roots: the yard refills the special energy of the ship it just finished
                    // (the docked head of its queue; changelog, not measured).
                    if valid && head && db.profile() == sta_content::Profile::Fo4 {
                        self.specials.set_energy(&self.units, &db, ship, Fixed::from_int(i32::MAX));
                    }
                    self.repairs.end(ship);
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
                    waiting = waiting + (craft.radius * Fixed::from_int(2)).max(Fixed::from_int(25));
                    if head {
                        self.step_repair_approach(&db, ship, yard, frame, motion);
                        head = false;
                    } else {
                        self.set_target(ship, Some(self.repair_entry(frame.entry)));
                    }
                    continue;
                }
                let (ur, yr) = (db.unit(u.def).map_or(Fixed::ZERO, |d| d.radius), db.unit(y.def).map_or(Fixed::ZERO, |d| d.radius));
                let gap = surface(u, ur, y, yr);
                let ypos = y.pos;
                if head {
                    head = false;
                    if gap <= dock_reach {
                        self.set_target(ship, None);
                        self.service(&db, ship);
                    } else {
                        self.set_target(ship, Some(ypos));
                    }
                } else if gap <= wait_reach {
                    self.set_target(ship, None);
                } else {
                    self.set_target(ship, Some(ypos));
                }
            }
        }
    }

    fn repair_entry(&self, mut point: crate::Vec3) -> crate::Vec3 {
        if let Some((low, high)) = self.bounds {
            point.x = point.x.clamp(low.x, high.x);
            point.z = point.z.clamp(low.z, high.z);
        }
        point
    }

    fn step_repair_approach(&mut self, db: &ContentDb, ship: EntityId, yard: EntityId, frame: DockFrame, motion: Option<DockMotion>) {
        let entry = self.repair_entry(frame.entry);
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
                let reach = crate::kinematics::arrive_distance().max(u.stats.too_close_to_turn) + Fixed::from_int(5);
                if crate::group::dist_sq_xz(u.pos, entry) <= u128::from(reach.to_bits().unsigned_abs()).pow(2) {
                    u.target = None;
                    self.repairs.set_motion(ship, yard, DockMotion::Aligning { start: u.pos, heading: u.heading, t: Fixed::ZERO });
                } else {
                    u.target = Some(entry);
                }
            }
        }
    }

    fn step_repair_departures(&mut self, db: &ContentDb) {
        let leaving: Vec<_> = self.repairs.motions.iter().filter_map(|&(ship, yard, motion)| {
            match motion {
                DockMotion::Leaving => Some((ship, yard, None)),
                DockMotion::Launching { exit } => Some((ship, yard, Some(exit))),
                _ => None,
            }
        }).collect();
        for (ship, yard, launch) in leaving {
            if let Some(exit) = launch {
                if let Some(u) = self.units.get_mut(ship).filter(|u| alive(u)) {
                    if !u.mobile() || !super::dock::launch_step(u, exit) { continue; }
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
                if !frame.depart(u) { continue; }
                // The berth drove the departure. Resume free flight along that
                // axis with a fresh control frame, clearing the approach vector
                // held by craft that can move independently of their facing.
                crate::kinematics::borg::carry(u, u.heading);
                crate::kinematics::borg::hold_facing(u);
            }
            self.repairs.end(ship);
            let rally = frame.and_then(|_| self.production.repair_rally(db, &self.units, yard, self.bounds));
            self.set_target(ship, rally);
        }
    }

    /// One tick of the yard's work on a docked ship (S).
    fn service(&mut self, db: &ContentDb, id: EntityId) {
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
        self.repair_systems_and_hull(db, id, Fixed::ONE);
        self.restore_shields(db, id, Fixed::ONE);
    }

    /// Shields at [`SHIELD_REPAIR_PACE`] times the unit's own recharge rate, times `scale` (S). The Armada II family runs the craft's
    /// `shieldDelay` countdown at that pace first and regenerates only with what is left
    /// ([`Sim::dock_shield_countdown`]).
    pub(super) fn restore_shields(&mut self, db: &ContentDb, id: EntityId, scale: Fixed) {
        let Some(u) = self.units.get(id) else { return };
        let Some(def) = db.unit(u.def) else { return };
        let shield_rate = def.shields.recharge * Fixed::from_int(TICK_HZ as i32);
        let below = u.shields.now.iter().zip(u.shields.caps()).take(if u.shields.directional { 4 } else { 1 }).any(|(now, max)| *now < max);
        let full = mul(SHIELD_REPAIR_PACE, scale);
        let ticks = if !db.profile().is_armada2() {
            full
        } else if below && def.shields.recharge > Fixed::ZERO {
            self.dock_shield_countdown(db, id, full)
        } else {
            return;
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
        let Some(u) = self.units.get(id) else { return };
        let Some(def) = db.unit(u.def) else { return };
        let shield_rate = def.shields.recharge * Fixed::from_int(TICK_HZ as i32);
        let health_rate = def.stats.health_rate.unwrap_or_else(|| mul(shield_rate, crate::combat::damage::DEFAULT_HEALTH_RATE_SHARE));
        // The timed hyper effect divides each system's modified time, as in passive repair; the
        // hull is scaled by its reciprocal as before (whether the original speeds it up is not
        // traced).
        let hyper = self.hyper_repair_factor(db, id);
        let hull_scale = hyper.map_or(scale, |repair| mul(scale, Fixed::ONE / repair));
        // Systems, by their modified repair time.
        let (factors, crew_fraction) = self.repair_factors(db, id);
        let budget = mul(per_tick(Fixed::from_int(100)), scale);
        let row = self.subsystems.get(id).unwrap_or_default();
        for n in 0..5 {
            if def.system_hit_points[n] <= Fixed::ZERO || row.damage[n] <= 0 {
                continue;
            }
            let per_point = super::passive::modified_seconds_per_point(def, n, db.profile(), factors, crew_fraction, true, hyper);
            let healed = super::passive::points_mended(budget, per_point);
            self.yard_repair_system(id, n, healed);
        }
        let Some(u) = self.units.get_mut(id) else { return };
        // Hull, at 100 times `healthRate`.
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
    let reach = craft.radius * Fixed::from_int(3) / Fixed::from_int(4) + crate::avoid::clearance_margin();
    Some(head.clear_of(&crate::avoid::collision_shape(db, yard, bay), reach).behind(waiting))
}

impl Sim {
    /// A guided launch's exit moved forward along the new hull's heading until the hull, let go
    /// there, keeps clear of its builder's collision shape ([`super::dock::clear_along`]), and
    /// the hull's own target with it when that was the exit. The Armada II family's build queue
    /// is not pushed by stations (read from the executable, static); STA64 guides the hull
    /// through the builder's outline and lets it go beyond it. Armada II family only.
    pub(crate) fn launch_exit_clear_of_builder(&mut self, ship: EntityId, yard: EntityId, exit: crate::Vec3) -> crate::Vec3 {
        let (Some(db), Some(u), Some(y)) = (self.content.clone(), self.units.get(ship), self.units.get(yard)) else { return exit };
        let (Some(craft), Some(bay)) = (db.unit(u.def), db.unit(y.def)) else { return exit };
        // The build-queue rule this follows is the Armada II family's; Armada I keeps its exit.
        if !db.profile().is_armada2() {
            return exit;
        }
        let reach = craft.radius * Fixed::from_int(3) / Fixed::from_int(4) + crate::avoid::clearance_margin();
        let clear = super::dock::clear_along(exit, u.heading, &crate::avoid::collision_shape(&db, y, bay), reach);
        if let Some(u) = self.units.get_mut(ship).filter(|u| u.target == Some(exit)) {
            u.target = Some(clear);
        }
        clear
    }
}
