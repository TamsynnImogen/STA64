//! Armada I alert rules (`Sta1Classic`; read from the executable, static, and
//! measured on the original for #1473).
//!
//! - **Fire**: green fires only at the ordered target, red at any enemy in
//!   range, yellow also at an enemy whose own fire target is the unit
//!   ([`super::Opportunity::Attackers`], read by `weapons::pick`; stations
//!   alike). There is no time window. A cloaked unit at red fires like yellow.
//! - **Flee**: an idle green craft flees when it, or a friendly craft or station
//!   nearby (not while it is cloaked), was hit by an enemy within the last
//!   second. Nearby is a square of [`FLEE_REACH`] widened by the largest unit
//!   radius, rounded out to [`FLEE_CELL`] cells counted from the map's corner.
//!   It moves next to its owner's nearest completed shipyard or starbase;
//!   without one it stays. An AI seat's craft takes the map's first refuge
//!   nebula instead when that is closer, or there is no yard.
//! - **Alert order**: yellow and green cancel the current attack; red keeps it.
//! - Idle craft do not travel to help at any level (`idle_assist` is off).
//!
//! Not modelled: the original also offers an AI seat's craft its AI's base
//! point when closer still. STA64's AI keeps no such point.

use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use crate::Sim;
use crate::command::{AlertState, Order};
use crate::view::{Relation, UnitFlags};
use crate::world::{Entity, EntityKind};

#[cfg(test)]
#[path = "a1_tests.rs"]
mod tests;

/// A friend's hit counts within this far along each map axis.
const FLEE_REACH: i32 = 400;
/// The cells that reach is rounded out to.
const FLEE_CELL: i32 = 200;
/// The nebula an AI seat's craft flees into: a lookup name by which the original selects
/// it (read from the executable, static; measured on the original).
const AI_REFUGE_NEBULA: &str = "mnebula4";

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
        let corner = self.bounds.map_or(Vec3::ZERO, |b| b.0);
        let near = |from: Fixed, at: Fixed, corner: Fixed| {
            let cell = |v: Fixed| (v - corner).to_bits().div_euclid(Fixed::from_int(FLEE_CELL).to_bits());
            (cell(from - reach)..=cell(from + reach)).contains(&cell(at))
        };
        // A nebula a mission removed has left the original's nebula list (read from the executable, static).
        let refuge = self.regions.iter().enumerate().filter(|(i, _)| !self.region_states.is_removed(*i as u32)).find_map(|(_, r)| match r.shape {
            sta_content::RegionShape::Sphere { centre, .. } if r.odf.eq_ignore_ascii_case(AI_REFUGE_NEBULA) => Some(centre),
            _ => None,
        });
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
                            && near(u.pos.x, f.pos.x, corner.x)
                            && near(u.pos.z, f.pos.z, corner.z)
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
            // Beside the yard, on the craft's side of it: 1.2 times both radii out.
            let beside = yard.map(|yard| {
                let ((dx, dz), _) = crate::combat::weapons::flat(yard.pos, u.pos);
                let out = (radius(yard) + radius(u)) * Fixed::from_int(6) / Fixed::from_int(5);
                Vec3 { x: yard.pos.x + dx * out, y: u.pos.y, z: yard.pos.z + dz * out }
            });
            let nebula = refuge.filter(|&n| {
                self.ai_seats.contains(&u.owner)
                    && beside.is_none_or(|b| crate::combat::weapons::flat(u.pos, n).1 < crate::combat::weapons::flat(u.pos, b).1)
            });
            if let Some(to) = nebula.or(beside) {
                moves.push((u.owner, u.id, to));
            }
        }
        for (owner, id, to) in moves {
            self.apply_movement(owner, &Order::Move { units: vec![id], to, queue: false, mode: None });
        }
    }
}
