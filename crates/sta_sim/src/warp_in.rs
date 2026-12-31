//! Fleet Operations `warpIn`: a replacement result that warps in from off the map.
//!
//! Read from the 3.x, 4.0 and Roots hooks, static (stock Armada II, Armada I and Native have no
//! reader; Native keeps its own warp move from beside the source, `replacement`):
//!
//! - The activation skips the admission test (`replacement::admission_bypass`). One point off the
//!   map is picked per activation; each result craft starts there, its
//!   `replacement#Class#Position` offset turned with that start's facing, then moved by
//!   `replacementFindOpenSpot` when the weapon sets it. That search keeps its point inside the
//!   map edge (`replacement`'s open-spot search), so with the key the start is moved onto the map.
//! - It flies to the target object when that is an enemy of the source, else the weapon's point
//!   when it is not the zero vector, else the owner; plus the offset in world axes; then the
//!   open-spot search, always. The weapon's point is that of its last order at a point; an order at
//!   an object leaves it in place (`replacement`'s `Mount::last_point`). A computer owner with
//!   no point flies to its current base site at height zero when it has founded one
//!   (`crate::base_sites`).
//! - In flight it has no side (it belongs to the neutral owner and its real owner is kept here),
//!   no collision avoidance and ordnance passes through it
//!   ([`crate::specials::Specials::passes_ordnance`]). Its warp speed is `warpInSpeed`, unless that
//!   is [`KEEP_OWN_SPEED`]: the hooks write the craft's warp speed (not its impulse speed) and its
//!   wish to warp, so a value at or below its impulse speed flies it at impulse, as here.
//!   A script may still give it to a side: that stops it, as it stops any craft, so the wait
//!   starts where it is, and the side that called it in gets it back when it is admitted.
//! - Its order done, it waits [`ARRIVAL_HOLD`], then takes the admission test again: the 3.x
//!   fleet cap unless `replacementIgnoreFleetCap`, the 4.0 and Roots tech test (with its capacity
//!   requirements) unless `ignoreTechtree` or (4.0 only) the plan the computer owner held at the
//!   launch skips it; and its owner must
//!   still be in the game. Passing, it gets its side and its own warp speed back. Failing, it
//!   warps to another point off the map and is removed there without a death; while its warp
//!   ends on the map it picks another point.
//! - Without `replacementMaintainOrders` the source (not the result) is told to stop.
//!
//! A child in flight belongs to no side, so it frees its `concurrentChilds` slot as a child that
//! changed side does: the hooks count only children alive and on the owner's team.
//!
//! The point off the map is the original's pick: one of the four sides at random, a random whole
//! unit along it, [`OFF_MAP_WEST_EAST`] beyond the west and east edges and [`OFF_MAP_SOUTH_NORTH`]
//! beyond the south and north edges, at height zero and with the start's facing unturned (the
//! offsets of the results stay in world axes).
//!
//! The flights are saved in one record appended in the development format and are in the digest
//! once any exists.

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use crate::Sim;
use crate::command::Order;
use crate::world::{EntityKind, Fnv, NEUTRAL, Table};

/// The `warpInSpeed` that keeps the craft's own speed for the flight (read from the hooks, static).
pub(crate) const KEEP_OWN_SPEED: Fixed = Fixed::from_int(-1);

/// The wait between a result's arrival and its admission test: three seconds (read from the
/// hooks, static).
pub(crate) const ARRIVAL_HOLD: Tick = 3 * TICK_HZ as Tick;

/// How far beyond the west and east map edges a flight starts or ends, in world units (read from
/// the executable, static).
pub(crate) const OFF_MAP_WEST_EAST: i32 = 500;

/// How far beyond the south and north map edges a flight starts or ends, in world units (read
/// from the executable, static).
pub(crate) const OFF_MAP_SOUTH_NORTH: i32 = 400;

/// Where a flight is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Phase {
    /// Warping to its destination.
    Inbound,
    /// Arrived; the admission test runs on this tick.
    Holding { until: Tick },
    /// Failed the test; warping off the map.
    Leaving,
}

/// One result in flight. Its unit belongs to the neutral owner, or to the side a script gave it to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Flight {
    /// The side it gets back when admitted.
    pub(crate) owner: PlayerId,
    pub(crate) phase: Phase,
    /// Whether the arrival test runs: false under the game's bypass key, or (4.0) when the source's
    /// computer player held a plan that skips the tech test at the launch.
    pub(crate) tested: bool,
    /// Whether `warpInSpeed` replaced the craft's warp speed.
    pub(crate) speed_set: bool,
}

/// The results in flight, by unit.
#[derive(Debug, Clone, Default)]
pub(crate) struct WarpIns(Table<Flight>);

impl WarpIns {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.0.get(id).is_some()
    }

    #[cfg(test)]
    pub(crate) fn get(&self, id: EntityId) -> Option<Flight> {
        self.0.get(id).copied()
    }

    /// Whether a result of `player` is in flight.
    pub(crate) fn any_of(&self, player: PlayerId) -> bool {
        self.0.iter().any(|(_, flight)| flight.owner == player)
    }

    /// The units in flight, ascending id.
    pub(crate) fn ids(&self) -> Vec<EntityId> {
        self.0.iter().map(|(id, _)| id).collect()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(id);
    }

    /// The snapshot record, ascending id.
    pub(crate) fn rows(&self) -> Vec<(EntityId, Flight)> {
        let WarpIns(rows) = self;
        rows.iter().map(|(id, flight)| (id, *flight)).collect()
    }

    /// `None` for rows out of order or repeated, or for one `valid` refuses.
    pub(crate) fn from_rows(rows: Vec<(EntityId, Flight)>, valid: impl Fn(EntityId, &Flight) -> bool) -> Option<Self> {
        if !rows.iter().all(|(id, flight)| valid(*id, flight)) {
            return None;
        }
        Table::from_rows(rows).map(Self)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("warp_in");
        h.u64(self.0.len() as u64);
        for (id, flight) in self.0.iter() {
            h.u64(u64::from(id.0));
            h.u64(u64::from(flight.owner.0));
            match flight.phase {
                Phase::Inbound => h.u64(0),
                Phase::Holding { until } => { h.u64(1); h.u64(until); }
                Phase::Leaving => h.u64(2),
            }
            h.u64(u64::from(flight.tested) | u64::from(flight.speed_set) << 1);
        }
    }
}

impl Sim {
    /// One random point off the map as the original picks it (see the module docs), with the
    /// unturned heading; `None` without map bounds. Draws twice from the sim RNG: the side, then
    /// the place along it.
    pub(crate) fn off_map_pose(&mut self) -> Option<(Vec3, (Fixed, Fixed))> {
        let (low, high) = self.bounds?;
        let side = self.rng.next_u64() % 4;
        let along = self.rng.next_u64();
        // A whole number of units along the side; a side with no whole unit starts at its edge.
        let pick = |lo: Fixed, hi: Fixed| {
            let span = (hi - lo).to_bits() >> 32;
            if span <= 0 { lo } else { lo + Fixed::from_int((along % span as u64) as i32) }
        };
        let (west_east, south_north) = (Fixed::from_int(OFF_MAP_WEST_EAST), Fixed::from_int(OFF_MAP_SOUTH_NORTH));
        let y = Fixed::ZERO;
        let at = match side {
            0 => Vec3 { x: low.x - west_east, y, z: pick(low.z, high.z) },
            1 => Vec3 { x: pick(low.x, high.x), y, z: low.z - south_north },
            2 => Vec3 { x: high.x + west_east, y, z: pick(low.z, high.z) },
            _ => Vec3 { x: pick(low.x, high.x), y, z: high.z + south_north },
        };
        Some((at, (Fixed::ZERO, Fixed::ONE)))
    }

    /// Whether `p` lies outside the map's bounds in X or Z.
    fn off_the_map(&self, p: Vec3) -> bool {
        self.bounds.is_some_and(|(low, high)| p.x < low.x || p.x > high.x || p.z < low.z || p.z > high.z)
    }

    /// Starts the flight of the craft `new` to `to`: it leaves its owner's side, takes `speed` as
    /// its warp speed unless that is [`KEEP_OWN_SPEED`], and warps there. `tested`: whether it
    /// takes the admission test on arrival.
    pub(crate) fn begin_warp_in(&mut self, new: EntityId, to: Vec3, speed: Fixed, tested: bool) {
        let Some(unit) = self.units.get_mut(new).filter(|u| u.kind == EntityKind::Craft) else { return };
        let owner = unit.owner;
        unit.owner = NEUTRAL;
        self.settle_perceived_owner(new);
        let speed_set = speed != KEEP_OWN_SPEED;
        if speed_set {
            self.edit_warp_speed(new, Some(speed));
        }
        self.warp_ins.0.insert(new, Flight { owner, phase: Phase::Inbound, tested, speed_set });
        self.apply_scripted(PlayerId::SCRIPT, &Order::MoveWarp { units: vec![new], to, queue: false, mode: None });
    }

    /// Each tick, before the orders run: arrivals start their wait, waits that are over take the
    /// admission test, and a leaving craft off the map is removed.
    pub(crate) fn step_warp_ins(&mut self) {
        if self.warp_ins.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        for (id, flight) in self.warp_ins.rows() {
            let Some(unit) = self.units.get(id) else {
                self.warp_ins.remove(id);
                continue;
            };
            // The original waits for its warp command to change; STA64's order is done when the
            // craft has no warp job and no destination left.
            let flying = self.scripted.is_warp(id) || unit.target.is_some();
            match flight.phase {
                Phase::Inbound if !flying => {
                    let until = self.clock.saturating_add(ARRIVAL_HOLD);
                    self.warp_ins.0.insert(id, Flight { phase: Phase::Holding { until }, ..flight });
                }
                Phase::Holding { until } if self.clock >= until => {
                    if self.warp_in_admitted(&db, id, &flight) {
                        self.end_warp_in(id, flight);
                    } else {
                        self.leave_the_map(id, flight);
                    }
                }
                Phase::Leaving if self.off_the_map(unit.pos) => {
                    // Expired, not destroyed: no death, no `Destroyed`.
                    self.retire(id);
                }
                Phase::Leaving if !flying => self.leave_the_map(id, flight),
                _ => {}
            }
        }
    }

    /// The arrival test (see the module docs).
    fn warp_in_admitted(&self, db: &ContentDb, id: EntityId, flight: &Flight) -> bool {
        let owner = flight.owner;
        if !self.players.iter().any(|&(p, _)| p == owner) || self.victory.is_eliminated(owner) {
            return false;
        }
        if !flight.tested {
            return true;
        }
        let Some(unit) = self.units.get(id) else { return false };
        let builder: ContentKey = self.replacements.parent_of(id).unwrap_or(unit.def);
        let test = |ignore_tech, ignore_cap| crate::tech::replacement_allowed_for(db, self, owner, builder, Some(id), unit.def, ignore_tech, ignore_cap, false);
        if db.profile() == sta_content::Profile::Fo3 {
            // The 3.x hook has no tech test, only its fleet cap.
            test(true, false).1
        } else {
            // A computer owner's plan was asked at the launch (`tested`).
            let (tech, capacity) = test(false, false);
            tech && capacity
        }
    }

    /// Admitted: the craft takes its side back and its own warp speed. The original gives the side
    /// back with the routine a script's change of team uses, whichever side the craft has by then
    /// (read from the hooks, static).
    fn end_warp_in(&mut self, id: EntityId, flight: Flight) {
        if self.units.get(id).is_some_and(|unit| unit.owner != NEUTRAL) {
            self.transfer_owner(PlayerId::SCRIPT, id, flight.owner);
            // Left over from the flight without a side.
            if self.perception.get(id) == Some(&NEUTRAL) {
                self.perception.remove(id);
            }
        } else if let Some(unit) = self.units.get_mut(id) {
            unit.owner = flight.owner;
        }
        self.warp_ins.remove(id);
        self.settle_perceived_owner(id);
        self.register_fleet_perception(id);
        if flight.speed_set {
            self.edit_warp_speed(id, None);
        }
    }

    /// Refused: the craft warps to a new point off the map, still without a side. It may cross
    /// the map edge: its map confinement is off from here on.
    fn leave_the_map(&mut self, id: EntityId, flight: Flight) {
        self.warp_ins.0.insert(id, Flight { phase: Phase::Leaving, ..flight });
        let Some((to, _)) = self.off_map_pose() else {
            // No map edge to leave by.
            self.retire(id);
            return;
        };
        if let Some(unit) = self.units.get(id).cloned() {
            self.confinement.set(&unit, false);
        }
        self.apply_scripted(PlayerId::SCRIPT, &Order::MoveWarp { units: vec![id], to, queue: false, mode: None });
    }
}
