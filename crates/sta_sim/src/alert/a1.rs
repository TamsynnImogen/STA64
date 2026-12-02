//! Armada I alert rules (`Sta1Classic`; read from the executable, static, and
//! measured on the original for #1473).
//!
//! - **Fire**: green fires only at the ordered target, red at any enemy in
//!   range, yellow also at an enemy whose own fire target is the unit
//!   ([`super::Opportunity::Attackers`], read by `weapons::pick`; stations
//!   alike). There is no time window. A cloaked unit at red fires like yellow.
//! - **Flee**: an idle green craft flees when it, or a friendly craft or station
//!   nearby (not while it is cloaked), was hit by an enemy within the last
//!   second. It moves next to its
//!   owner's nearest completed shipyard or starbase; without one it stays.
//! - **Alert order**: yellow and green cancel the current attack; red keeps it.
//! - Idle craft do not travel to help at any level (`idle_assist` is off).
//!
//! Not modelled: the original sends an AI seat's fleeing craft to a point its
//! AI chooses (read from the executable, static); here every seat uses the
//! shipyard rule.

use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use crate::Sim;
use crate::command::{AlertState, Order};
use crate::view::{Relation, UnitFlags};
use crate::world::{Entity, EntityKind};

#[cfg(test)]
#[path = "a1_tests.rs"]
mod tests;

/// A friend's hit counts within this far along each map axis...
const FLEE_REACH: i32 = 400;
/// ...widened by the largest unit radius and rounded out to cells of this size.
const FLEE_CELL: i32 = 200;

impl Sim {
    pub(crate) fn armada1(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic)
    }

    /// The alert order's own effect at yellow and green: the attack of `id` ends.
    pub(super) fn drop_attack_for_alert(&mut self, owner: PlayerId, id: EntityId) {
        self.alerts.clear_aim(id);
        if self.weapons.attack_of(id).is_none() {
            return;
        }
        self.weapons.stop_attack(&self.units, owner, &[id]);
        // The approach's course goes with the attack (SIM-36).
        if let Some(u) = self.units.get_mut(id).filter(|u| u.kind == EntityKind::Craft) {
            u.target = None;
        }
        self.approach_warp.end(id);
    }

    /// Send every idle green craft under threat to its shipyard.
    pub(crate) fn step_green_flee(&mut self) {
        if !self.armada1() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius);
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
        let threatened: Vec<&Entity> = self
            .units
            .iter()
            .filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && self.alerts.since_hit(u.id, self.tick).is_some_and(|age| age < u64::from(TICK_HZ))
            })
            .collect();
        if threatened.is_empty() {
            return;
        }
        let pad = self.units.iter().map(radius).max().unwrap_or(Fixed::ZERO);
        let reach = Fixed::from_int(FLEE_REACH) + pad;
        let cell = |v: Fixed| v.to_bits().div_euclid(Fixed::from_int(FLEE_CELL).to_bits());
        let near = |from: Fixed, at: Fixed| (cell(from - reach)..=cell(from + reach)).contains(&cell(at));
        let mut moves: Vec<(PlayerId, EntityId, Vec3)> = Vec::new();
        for u in self.units.iter() {
            let idle = u.kind == EntityKind::Craft
                && self.alerts.state(u.id) == AlertState::Green
                && dip.is_seat(u.owner)
                && !u.flags.contains(UnitFlags::DYING)
                && u.target.is_none()
                && self.weapons.attack_of(u.id).is_none()
                && self.scripted.job(u.id).is_none()
                && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                && !self.production.is_deploying(u.id)
                && !self.production.is_welding(u.id)
                && !self.economy.is_mining(u.id);
            let hit = idle
                && threatened.iter().any(|f| {
                    f.id == u.id
                        || !u.flags.contains(UnitFlags::CLOAKED)
                            && dip.is_seat(f.owner)
                            && (f.owner == u.owner || dip.view(u.owner, f.owner) == Relation::Ally)
                            && near(u.pos.x, f.pos.x)
                            && near(u.pos.z, f.pos.z)
                });
            if !hit {
                continue;
            }
            let distance = |y: &Entity| crate::combat::weapons::flat(u.pos, y.pos).1;
            let yard = self
                .units
                .iter()
                .filter(|y| {
                    y.owner == u.owner
                        && y.kind == EntityKind::Station
                        && !y.is_unfinished()
                        && !y.flags.contains(UnitFlags::DYING)
                        && db.unit(y.def).is_some_and(|d| matches!(d.class.0.as_str(), "shipyard" | "starbase"))
                })
                .min_by_key(|y| distance(y));
            let Some(yard) = yard else { continue };
            // Beside the yard, on the craft's side of it: 1.2 times both radii out.
            let ((dx, dz), _) = crate::combat::weapons::flat(yard.pos, u.pos);
            let out = (radius(yard) + radius(u)) * Fixed::from_int(6) / Fixed::from_int(5);
            moves.push((u.owner, u.id, Vec3 { x: yard.pos.x + dx * out, y: u.pos.y, z: yard.pos.z + dz * out }));
        }
        for (owner, id, to) in moves {
            self.apply_movement(owner, &Order::Move { units: vec![id], to, queue: false, mode: None });
        }
    }
}
