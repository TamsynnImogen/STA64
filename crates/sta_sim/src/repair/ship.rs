//! Repair ships (SIM-41, first slice). Evidence grades as in [`super::service`]: **S** read
//! from the executable, static; **D** read from data; **ours** STA64's own choice.
//!
//! - *Who (D, S).* A unit whose class label is `repairship` (stock `classLabel = "RepairShip"`).
//! - *Order (S).* The same repair order as a yard repair (`Order::Repair` with a target): given
//!   to a repair ship and naming a ship that is not a yard it could dock at, the repair ship
//!   repairs that ship. The target must be a live ship, by game also a finished station
//!   (`repairs_stations` in [`RepairShipRules`]), not the repair ship itself, of an allied player
//!   (confirmed allies, the own player included), and need repair: hull or a system (not shields or
//!   crew, which the beam does not restore). A repair yard is a station like any other there: a
//!   repair ship ordered to a damaged one repairs it, and goes to a whole one for its own repair (ours).
//! - *Approach (S).* More than [`BEAM_APPROACH`] apart (surface to surface) the repair ship
//!   moves to [`BEAM_APPROACH`] off the target's surface on its own side; nearer, it holds.
//! - *Beam (S, D).* While the surface gap is under the range of its first weapon (stock
//!   `gRepairBeam`, `range = 200`), each tick it does a yard's systems and hull work times its
//!   `repairRate` (stock 0.25): [`Sim::repair_systems_and_hull`](crate::Sim).
//! - *Out of reach (ours).* Ships go round solids here. A station also counts as in range once the repair
//!   ship is as near as steering brings it ([`has_reached_station`]). A target at rest it gets no nearer to
//!   (the stuck-order watch, [`crate::watchdog`]) ends the order, and the search leaves that target out as an
//!   idle attacker does an enemy it could not get at.
//! - *End (S).* A target that no longer qualifies (repaired, dead, gone, no longer allied)
//!   ends the order and the repair ship stops. Any other order ends it too. Roots' test has no
//!   range check (read from the Roots hook, static): a target out of range is kept.
//! - *Which controller (S).* By game the class label is enough, or the unit must be under the
//!   repair ship controller (`needs_repair_controller` in [`RepairShipRules`]); a repair ship under
//!   another one accepts the order and goes on with what it was doing (Roots' only repair-ship
//!   class names the craft controller, so it repairs nothing; bench pending).
//!
//! - *On its own (S).* Every [`AUTO_REPAIR_SECS`] an idle repair ship (no order, course, attack
//!   or beam) takes the first damaged allied ship within its scan range (`rangeScan`), its own
//!   player's before an ally's (lowest id first: ours), and goes to it. It does so at
//!   high movement autonomy, by game at medium too, and by game only under the repair ship
//!   controller (#2400). The search gives its order without the flag a player's order carries; where a
//!   game searches at medium movement autonomy, the ship there never closes in for an
//!   unflagged order: it beams while the target is in range and otherwise waits, keeping the
//!   target until it no longer qualifies. A player's order (and STA64 treats every
//!   `Order::Repair` so) closes in as above.

//! - *Shields (S).* A repair ship with `repairsShields = 1` (the three FO hooks; Armada I and
//!   stock Armada II do not read the key) also restores shields, at a yard's shield rate times
//!   its `repairRate`, and counts low shields as damage.
//! - *Permissions (S, FO hooks).* A cloaked repair ship beams nothing; a target whose class has
//!   `canRepairshipRepair = 0` is never beamed, by order or on its own.
//!
//! Not done (SIM-41's later slices): `alliedRepairUpgrade`, the `fedrepairteam`
//! / `esconverter` auto-fire gates, the beam's own effect on screen. Not measured: rate and range
//! against the original (WORKPLAN's paired scene).

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use super::rules::RepairShipRules;
use super::service::alive;
use crate::Sim;
use crate::avoid::{has_reached_station, object_centre, surface_gap};
use crate::controller::IdleRoutine;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind};

/// Seconds between an idle repair ship's looks for work (S).
pub const AUTO_REPAIR_SECS: u32 = 4;

/// Surface gap a repair ship closes to before it holds (S).
pub const BEAM_APPROACH: Fixed = Fixed::from_bits(50 << 32);

/// The range of the beam of a repair ship's class (its first weapon), `None` for any other class.
pub(crate) fn beam_range(db: &ContentDb, def: &sta_content::UnitDef) -> Option<Fixed> {
    (def.class.0 == "repairship").then(|| def.hardpoints.first().and_then(|hp| db.weapon(hp.weapon.key)).map_or(Fixed::ZERO, |w| w.range))
}

impl Sim {
    /// A live repair ship and its `repairRate` and beam range.
    fn repair_ship(&self, db: &ContentDb, id: EntityId) -> Option<(Fixed, Fixed)> {
        let u = self.units.get(id).filter(|u| alive(u) && u.kind == EntityKind::Craft)?;
        let def = db.unit(u.def)?;
        let range = beam_range(db, def)?;
        let absent = RepairShipRules::of(db.profile()).absent_rate;
        Some((def.repair.repair_rate.unwrap_or(absent), range))
    }

    /// Whether the repair ship's beam also restores shields (`repairsShields = 1`).
    fn beam_shields(&self, db: &ContentDb, ship: EntityId) -> bool {
        self.units.get(ship).and_then(|u| db.unit(u.def)).is_some_and(|d| d.repair.repairs_shields == Some(true))
    }

    /// Hull or a system short, or shields when the beam restores them (what the beam restores).
    pub(super) fn beam_needed(&self, db: &ContentDb, id: EntityId, shields: bool) -> bool {
        let Some(u) = self.units.get(id) else { return false };
        let Some(def) = db.unit(u.def) else { return false };
        let row = self.subsystems.get(id).unwrap_or_default();
        let pools = if u.shields.directional { 4 } else { 1 };
        u.hull[0] < u.hull[1]
            || (0..5).any(|n| def.system_hit_points[n] > Fixed::ZERO && self.system_needs_repair(id, n, row.damage[n]))
            || (shields && u.shields.max > Fixed::ZERO && u.shields.now[..pools].iter().zip(u.shields.caps()).any(|(s, max)| *s < max))
    }

    /// Whether `target` is of a kind repair ships work on.
    fn beam_kind(&self, db: &ContentDb, target: EntityId) -> bool {
        self.units.get(target).is_some_and(|t| match t.kind {
            EntityKind::Craft => true,
            // STA64's construction drives an unfinished station's hull.
            EntityKind::Station => RepairShipRules::of(db.profile()).repairs_stations && !t.is_unfinished(),
            _ => false,
        })
    }

    /// Whether `ship` may beam `target` now.
    fn beam_target_ok(&self, db: &ContentDb, ship: EntityId, target: EntityId) -> bool {
        let (Some(s), Some(t)) = (self.units.get(ship), self.units.get(target)) else { return false };
        ship != target
            && (RepairShipRules::of(db.profile()).beams_while_cloaked || !s.flags.contains(UnitFlags::CLOAKED))
            && self.beam_kind(db, target)
            // FO hooks: a target class with `canRepairshipRepair = 0` is never beamed (S; the
            // loader reads the key only where a game does).
            && db.unit(t.def).is_none_or(|d| d.repair.can_repairship_repair != Some(false))
            && alive(t)
            && crate::relations::Diplomacy::new(&self.players, &self.relations).confirmed_ally(s.owner, t.owner)
            && self.beam_needed(db, target, self.beam_shields(db, ship))
    }

    /// `Order::Repair` naming `target`: the repair ships among `units` that may beam it (and, where they
    /// repair no stations, for which it is not a yard) take it as their beam target. Returns them.
    pub(super) fn assign_beams(&mut self, db: &ContentDb, player: PlayerId, units: &[EntityId], target: EntityId) -> Vec<EntityId> {
        let mut taken = Vec::new();
        let yards_too = RepairShipRules::of(db.profile()).repairs_stations;
        for &id in units {
            let Some(owner) = self.units.get(id).map(|u| u.owner) else { continue };
            if (player.is_player() && owner != player) || self.repair_ship(db, id).is_none() || (!yards_too && self.repair_yard_ok(db, target, owner)) || !self.carries_out_repair_order(db, id) || !self.beam_target_ok(db, id, target) {
                continue;
            }
            self.repairs.set_beam(id, target, false);
            taken.push(id);
        }
        if !taken.is_empty() {
            // Like every order that replaces what a unit is doing.
            self.weapons.stop_attack(&self.units, player, &taken);
            self.economy.cancel(self.content.as_deref(), &self.units, player, &taken);
            self.production.cancel(db, &self.units, &mut self.economy, player, &taken);
            self.clear_scripted(player, &taken);
        }
        taken
    }

    /// Whether the repair ship `id` acts on a repair order (see the module docs).
    fn carries_out_repair_order(&self, db: &ContentDb, id: EntityId) -> bool {
        let routine = self.units.get(id).and_then(|u| db.unit(u.def)).map(|def| crate::controller::idle_routine(db, def));
        !RepairShipRules::of(db.profile()).needs_repair_controller || routine == Some(IdleRoutine::Repair)
    }

    /// `Order::Repair` naming `target`, which is not a yard for them: the repair ships among `units`
    /// that take the order and do nothing with it (under a controller that still takes orders but
    /// does not repair; see the module docs). The order counts as accepted
    /// for them; what they were doing goes on.
    pub(super) fn ignored_beam_orders(&self, db: &ContentDb, player: PlayerId, units: &[EntityId], target: EntityId) -> bool {
        units.iter().any(|&id| {
            self.units.get(id).is_some_and(|u| !player.is_player() || u.owner == player)
                && self.repair_ship(db, id).is_some()
                && !self.carries_out_repair_order(db, id)
                && self.units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|def| !crate::controller::refuses_orders(db, def))
                && self.beam_kind(db, target)
                && self.units.get(id).is_some_and(|u| !self.repair_yard_ok(db, target, u.owner))
        })
    }

    /// Idle repair ships look for work on their own (see the module docs).
    pub(crate) fn auto_repair(&mut self) {
        if !self.clock.is_multiple_of(u64::from(AUTO_REPAIR_SECS * sta_core::TICK_HZ)) {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let rules = RepairShipRules::of(db.profile());
        let searches_in_place = rules.searches_in_place_at_medium_autonomy;
        let ships: Vec<EntityId> = self.units.iter().map(|u| u.id).collect();
        for ship in ships {
            let Some((rate, _)) = self.repair_ship(&db, ship) else { continue };
            let Some(u) = self.units.get(ship) else { continue };
            let Some(def) = db.unit(u.def) else { continue };
            let [movement, special] = self.autonomy.levels(ship);
            let routine = crate::controller::idle_routine(&db, def);
            let on_duty = if rules.needs_repair_controller {
                routine == IdleRoutine::Repair && special > 0
            } else {
                routine == IdleRoutine::Craft
            };
            if !on_duty || !(movement >= 2 || movement == 1 && searches_in_place) {
                continue;
            }
            let idle = rate > Fixed::ZERO
                && self.repairs.beam_of(ship).is_none()
                && self.repairs.yard_of(ship).is_none()
                && self.scripted.job(ship).is_none()
                && u.target.is_none()
                && self.weapons.attack_of(ship).is_none()
                && self.movement.course(ship).is_none_or(|c| c.waypoints.is_empty());
            if !idle {
                continue;
            }
            let owner = u.owner;
            let reach = db.unit(u.def).map_or(Fixed::ZERO, |d| d.sensor);
            let mut best: Option<(bool, EntityId)> = None;
            for t in self.units.iter() {
                if !self.beam_target_ok(&db, ship, t.id) || self.watchdog.given_up(ship, t.id) {
                    continue;
                }
                if surface_gap(&db, u, t) >= reach {
                    continue;
                }
                let own = t.owner == owner;
                if best.is_none_or(|(b_own, _)| own && !b_own) {
                    best = Some((own, t.id));
                }
            }
            if let Some((_, target)) = best {
                self.repairs.set_beam(ship, target, true);
            }
        }
    }

    /// [`crate::command::Edit::RepairTarget`]: one update's beam work from the live repair ship
    /// `ship` on the live craft `target`, or station where repair ships work on those. The engine's one-shot repair pointer, which a script can
    /// write directly, skips the order's checks: no range, alliance or need test (read from the
    /// executable, static). The order and its target are left as they are.
    pub(crate) fn script_repair_pulse(&mut self, ship: EntityId, target: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let Some((rate, _)) = self.repair_ship(&db, ship) else { return false };
        if !self.units.get(target).is_some_and(alive) || !self.beam_kind(&db, target) {
            return false;
        }
        self.repair_systems_and_hull(&db, target, rate);
        if self.beam_shields(&db, ship) {
            self.restore_shields(&db, target, rate);
        }
        true
    }

    /// What the repair ships' beams are at work on now.
    pub(super) fn beamed(&self, db: &ContentDb) -> impl Iterator<Item = EntityId> {
        self.repairs.beams.iter().filter_map(move |&(ship, target, _)| {
            let (rate, range) = self.repair_ship(db, ship)?;
            let (s, t) = (self.units.get(ship)?, self.units.get(target)?);
            let works = rate > Fixed::ZERO && self.beam_target_ok(db, ship, target) && !self.specials.update_skipped(db.profile(), ship, self.clock);
            let (gap, at_edge) = beam_gap(db, s, t, range);
            (works && (gap < range || at_edge)).then_some(target)
        })
    }

    /// One tick of every repair ship's beam.
    pub(super) fn step_beams(&mut self, db: &ContentDb) {
        for (ship, target, unflagged) in self.repairs.beams.clone() {
            let rs = self.repair_ship(db, ship);
            if rs.is_none() || !self.beam_target_ok(db, ship, target) {
                self.repairs.end(ship);
                if rs.is_some() {
                    self.set_target(ship, None);
                }
                continue;
            }
            if self.specials.update_skipped(db.profile(), ship, self.clock) {
                continue;
            }
            let (rate, range) = rs.unwrap_or_default();
            let (Some(s), Some(t)) = (self.units.get(ship), self.units.get(target)) else { continue };
            let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
            let (sr, tr) = (radius(s), radius(t));
            let (gap, at_edge) = beam_gap(db, s, t, range);
            let in_reach = gap < range || at_edge;
            // The target is kept out of range (read from the Roots executable and hook, static).
            let waits = unflagged
                && RepairShipRules::of(db.profile()).searches_in_place_at_medium_autonomy
                && self.autonomy.levels(ship)[0] == 1;
            // One in a fight moves without a goal.
            let rests = t.target.is_none() && t.speed <= Fixed::ONE;
            let closes_in = (!in_reach && !waits && rests).then_some(target);
            // Where it waits it may have been closing in when its autonomy was lowered.
            let to = (gap > BEAM_APPROACH && !waits && !at_edge).then(|| {
                let centre = object_centre(db, s);
                let to = approach_point(object_centre(db, t), centre, sr + tr + BEAM_APPROACH);
                // Steering brings the craft's model origin to its goal.
                Vec3 { x: to.x + s.pos.x - centre.x, y: t.pos.y, z: to.z + s.pos.z - centre.z }
            });
            self.set_target(ship, to);
            self.watchdog.note_closing(ship, closes_in, self.clock);
            if in_reach {
                // It works from here, whether or not it gets any nearer.
                self.watchdog.excuse(ship, self.clock);
            }
            if in_reach && rate > Fixed::ZERO {
                self.repair_systems_and_hull(db, target, rate);
                if self.beam_shields(db, ship) {
                    self.restore_shields(db, target, rate);
                }
            }
        }
    }
}

/// The gap between a repair ship and its target, and whether the target is a station it is as near to as steering
/// brings it (its beam, of `range`, then reaches).
fn beam_gap(db: &ContentDb, ship: &Entity, target: &Entity, range: Fixed) -> (Fixed, bool) {
    let gap = surface_gap(db, ship, target);
    (gap, gap >= range && range > Fixed::ZERO && target.kind == EntityKind::Station && has_reached_station(db, ship, target, range))
}

/// The point `reach` from `target` towards `from` on the plane (straight ahead of the target
/// when they coincide).
fn approach_point(target: Vec3, from: Vec3, reach: Fixed) -> Vec3 {
    let (dx, dz) = (from.x - target.x, from.z - target.z);
    let sq = ((i128::from(dx.to_bits()) * i128::from(dx.to_bits()) + i128::from(dz.to_bits()) * i128::from(dz.to_bits())) >> 32).min(i128::from(i64::MAX)) as i64;
    let d = Fixed::from_bits(sq).sqrt();
    if d <= Fixed::ZERO {
        return Vec3 { x: target.x, y: target.y, z: target.z + reach };
    }
    Vec3 { x: target.x + dx * reach / d, y: target.y, z: target.z + dz * reach / d }
}
