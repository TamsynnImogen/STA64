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
//! - Idle craft do not travel to help others at any level (`idle_assist` is off).
//! - **Computer seats engage** (#1483; read from the executable, static, and
//!   measured): an idle craft of a computer seat at red, not cloaked, not derelict, whose class
//!   `canAttack` (default 1) and that has a weapon that is not switched off
//!   (`WEAPONS_OFF`, as for the assist; a weapons-off nebula is no such switch,
//!   measured: the craft still answers from inside), takes an attack order on the
//!   nearest enemy it may fire at within its attack range minus [`ENGAGE_MARGIN`],
//!   edges apart (both radii taken off the centre distance). With none, when an
//!   enemy hit it within the last second and that attacker is alive, it takes an
//!   attack order on the attacker, which brings it out of a weapons-off nebula
//!   (measured). The special-forces flag does not stop it (measured); a human
//!   seat's craft takes no such order (measured). A computer seat is every seat
//!   no human drives: AI seats and idle ones (the original marks every
//!   non-player team of a mission so, even with its planner off; measured).
//!   The sim cannot tell an idle seat from one an outside agent drives (both
//!   are `Control::Idle`), so an agent-driven seat's idle craft engage too.
//!   **Interim:** the original flies to where the attacker was and fights what
//!   it finds there; here the order follows the attacker. The idle state's
//!   leash around its hold point and its dogfight manoeuvre are not modelled
//!   (read from the executable, static; not measured).
//!
//! Not modelled: the original also offers an AI seat's craft its AI's base
//! point when closer still. STA64's AI keeps no such point.

use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};
use sta_content::ContentDb;

use crate::Sim;
use crate::combat::targeting::Derelicts;
use crate::command::{AlertState, Order};
use crate::view::{Relation, UnitFlags};
use crate::world::{Entity, EntityKind, Fnv};

#[cfg(test)]
#[path = "a1_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "a1_engage_tests.rs"]
mod engage_tests;

/// A friend's hit counts within this far along each map axis.
const FLEE_REACH: i32 = 400;
/// The cells that reach is rounded out to.
const FLEE_CELL: i32 = 200;
/// How much short of its attack range a computer seat's idle craft looks for a
/// target, edge to edge (an engine constant, read from the executable, static).
const ENGAGE_MARGIN: i32 = 25;
/// The nebula an AI seat's craft flees into: a lookup name by which the original selects
/// it (read from the executable, static; measured on the original).
const AI_REFUGE_NEBULA: &str = "mnebula4";

impl Sim {
    pub(crate) fn armada1(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic)
    }

    /// Whether no human drives `seat`: an AI seat or an idle one.
    pub(crate) fn computer_seat(&self, seat: PlayerId) -> bool {
        self.ai_seats.contains(&seat) || self.idle_seats.contains(&seat)
    }

    /// The idle seats are read only by the Armada I idle rule: hashed under Armada I, once any exists.
    pub(crate) fn hash_idle_seats(&self, h: &mut Fnv) {
        if self.armada1() && !self.idle_seats.is_empty() {
            h.str("a1-idle-seats");
            h.u64(self.idle_seats.len() as u64);
            for p in &self.idle_seats {
                h.u64(p.0 as u64);
            }
        }
    }

    /// Whether the last attacker of each unit must be kept for [`Sim::step_computer_engage`].
    pub(crate) fn a1_keeps_attackers(&self) -> bool {
        self.armada1() && (!self.ai_seats.is_empty() || !self.idle_seats.is_empty())
    }

    /// Computer seats' idle craft at red take up the fight (see the module docs).
    /// `hidden`: the units inside a hiding nebula this tick, ascending.
    pub(crate) fn step_computer_engage(&mut self, hidden: &[EntityId]) {
        if !self.a1_keeps_attackers() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let ready: Vec<(EntityId, Fixed)> = self
            .units
            .iter()
            .filter(|u| {
                u.kind == EntityKind::Craft
                    && self.computer_seat(u.owner)
                    && self.alerts.state(u.id) == AlertState::Red
                    && !u.flags.contains(UnitFlags::CLOAKED)
                    && !u.flags.contains(UnitFlags::DYING)
                    && !u.flags.contains(UnitFlags::WEAPONS_OFF)
                    && !self.subsystems.get(u.id).is_some_and(|r| r.derelict)
                    && u.target.is_none()
                    && self.weapons.attack_of(u.id).is_none()
                    && self.scripted.job(u.id).is_none()
                    && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                    && !self.production.is_deploying(u.id)
                    && !self.production.is_welding(u.id)
                    && !self.economy.is_mining(u.id)
            })
            .filter_map(|u| {
                let def = db.unit(u.def).filter(|d| crate::movement::approach::class_may_attack(d))?;
                crate::movement::approach::attack_range(&db, def).map(|range| (u.id, range))
            })
            .collect();
        if ready.is_empty() {
            return;
        }
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
        let visibility = crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(&db), dip, &self.specials, &self.subsystems, self.clock);
        let derelicts = Derelicts::of(&db, &self.subsystems, &self.ai_seats, &self.idle_seats);
        let mut orders: Vec<(EntityId, EntityId)> = Vec::new();
        for (id, range) in ready {
            let Some(u) = self.units.get(id) else { continue };
            let seen = visibility.shared.iter().find(|(p, _)| *p == u.owner).map_or(&[][..], |(_, ids)| ids.as_slice());
            let screened = |t: &Entity| hidden.binary_search(&t.id).is_ok() && hidden.binary_search(&u.id).is_err();
            let reach = range - Fixed::from_int(ENGAGE_MARGIN);
            let near = self
                .units
                .iter()
                .filter(|t| crate::combat::targeting::candidate(&db, u, t, dip, &self.perception, Some(seen), Some(&self.switches), derelicts) && !screened(t))
                .filter_map(|t| {
                    let d = crate::combat::weapons::flat(u.pos, t.pos).1;
                    (d - radius(&db, u) - radius(&db, t) <= reach).then_some((d, t.id))
                })
                .min();
            let answer = || {
                let (_, by) = self.engagement.hit_of(u.id)?;
                self.units.get(by).filter(|t| crate::combat::targeting::candidate(&db, u, t, dip, &self.perception, None, None, derelicts)).map(|t| t.id)
            };
            if let Some(t) = near.map(|n| n.1).or_else(answer) {
                orders.push((u.id, t));
            }
        }
        for (u, t) in orders {
            self.weapons.set_attack(u, t);
        }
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

    /// Send every idle green craft under threat to its shipyard (or, for an AI seat, a closer
    /// refuge nebula: by ODF lookup name in Armada I, by `nebulaType = 4` in the Armada II family).
    pub(crate) fn step_green_flee(&mut self) {
        let Some(db) = self.content.clone() else { return };
        let a1 = db.profile() == sta_content::Profile::Sta1Classic;
        let a2 = db.profile().is_armada2();
        if !a1 && !a2 {
            return;
        }
        let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius);
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
        let threatened: Vec<&Entity> = self
            .units
            .iter()
            .filter(|u| {
                matches!(u.kind, EntityKind::Craft | EntityKind::Station)
                    && self.alerts.since_hit(u.id, self.clock).is_some_and(|age| age < u64::from(TICK_HZ))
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
        let a1_refuge = a1.then(|| {
            self.regions.iter().enumerate().filter(|(i, _)| !self.region_states.is_removed(*i as u32)).find_map(|(_, r)| match r.shape {
                sta_content::RegionShape::Sphere { centre, .. } if r.odf.eq_ignore_ascii_case(AI_REFUGE_NEBULA) => Some(centre),
                _ => None,
            })
        }).flatten();
        let a2_refuges: Vec<Vec3> = if a2 {
            self.regions
                .iter()
                .enumerate()
                .filter(|(i, r)| {
                    r.kind == sta_content::RegionKind::Nebula
                        && !self.region_states.is_removed(*i as u32)
                        && db.key(&r.odf).and_then(|k| db.unit(k)).and_then(|d| d.nebula_effects).is_some_and(|e| e.role() == sta_content::NebulaKind::Refuge)
                })
                .filter_map(|(_, r)| match r.shape {
                    sta_content::RegionShape::Sphere { centre, .. } => Some(centre),
                    _ => None,
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut moves: Vec<(PlayerId, EntityId, Vec3)> = Vec::new();
        for u in self.units.iter() {
            let idle = u.kind == EntityKind::Craft
                && self.alerts.state(u.id) == AlertState::Green
                && dip.is_seat(u.owner)
                && !u.flags.contains(UnitFlags::DYING)
                && !(a2 && self.switches.get(u.id).special_forces)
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
            let refuge = if a1 {
                a1_refuge
            } else {
                a2_refuges.iter().copied().min_by_key(|&c| crate::combat::weapons::flat(u.pos, c).1)
            };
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

fn radius(db: &ContentDb, e: &Entity) -> Fixed {
    db.unit(e.def).map_or(Fixed::ZERO, |d| d.radius)
}
