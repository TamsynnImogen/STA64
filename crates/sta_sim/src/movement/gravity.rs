//! Stock black-hole gravity, event horizons and warp suppression (read from
//! the executables, static). Warp entry and cruise test the current position.

use sta_content::{ContentDb, Profile, def::BlackHoleDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use crate::{Sim, Unit};
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind, Fnv, Table};

/// Velocity outside the heading and scalar speed stored by ordinary movement.
/// Armada I carries that vector through coasting and black-hole acceleration.
#[derive(Clone, Debug, Default)]
pub(crate) struct BlackHoleDrift(Table<Vec3>);

impl BlackHoleDrift {
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(id);
    }

    pub(crate) fn velocity(&self, unit: &Unit) -> Vec3 {
        added(forward_velocity(unit), self.0.get(unit.id).copied().unwrap_or_default())
    }

    pub(crate) fn set_velocity(&mut self, unit: &mut Unit, velocity: Vec3) {
        unit.speed = magnitude(velocity);
        let extra = delta(forward_velocity(unit), velocity);
        if extra == Vec3::ZERO {
            self.remove(unit.id);
        } else {
            self.0.insert(unit.id, extra);
        }
    }

    /// Armada I's unpowered hovercraft lose two speed units per second above
    /// 0.1 speed. The position uses the velocity halfway through the step.
    /// Both rules were read from the executable.
    pub(crate) fn coast_a1(&mut self, unit: &mut Unit) {
        let velocity = self.velocity(unit);
        let speed = magnitude(velocity);
        let hz = Fixed::from_int(TICK_HZ as i32);
        let half_change = if speed >= Fixed::from_f64(0.1) {
            scaled(velocity, Fixed::ONE / hz / speed)
        } else {
            Vec3::ZERO
        };
        let midpoint = delta(half_change, velocity);
        unit.pos = added(unit.pos, scaled(midpoint, Fixed::ONE / hz));
        self.set_velocity(unit, delta(half_change, midpoint));
    }

    pub(crate) fn to_rows(&self) -> Vec<(EntityId, Vec3)> {
        let BlackHoleDrift(rows) = self;
        rows.iter().map(|(id, velocity)| (id, *velocity)).collect()
    }

    pub(crate) fn from_rows(rows: Vec<(EntityId, Vec3)>, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        if rows.is_empty() {
            return Some(Self::default());
        }
        let db = db.filter(|db| runs_black_holes(db.profile()))?;
        if rows.iter().any(|(id, velocity)| {
            *velocity == Vec3::ZERO || units.get(*id).is_none_or(|unit| {
                let mut speed = unit.stats.max_speed;
                if db.profile() == Profile::Sta1Classic {
                    // The stored vector is the difference between corrected velocity and
                    // propulsion. It can outlast the scripted speeds that produced it.
                    speed = speed.max(crate::warp_override::MAX_WARP)
                        .max(crate::speed_override::MAX_OVERRIDE).max(unit.speed);
                    if let Some(def) = db.unit(unit.def) {
                        speed = speed.max(def.movement.max_speed).max(def.movement.warp_speed);
                    }
                }
                let limit = Fixed::from_bits(speed.to_bits().saturating_mul(2));
                !matches!(unit.kind, EntityKind::Craft | EntityKind::Station) || magnitude(*velocity) > limit
            })
        }) {
            return None;
        }
        Table::from_rows(rows).map(Self)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.0.is_empty() {
            return;
        }
        h.str("black-hole-drift-v1");
        h.u64(self.0.len() as u64);
        for (id, velocity) in self.0.iter() {
            h.u64(u64::from(id.0));
            for axis in [velocity.x, velocity.y, velocity.z] {
                h.fixed(axis);
            }
        }
    }
}

fn forward_velocity(unit: &Unit) -> Vec3 {
    Vec3 { x: unit.heading.0 * unit.speed, y: Fixed::ZERO, z: unit.heading.1 * unit.speed }
}

fn magnitude(delta: Vec3) -> Fixed {
    let bits = [delta.x, delta.y, delta.z].into_iter()
        .map(|axis| u128::from(axis.to_bits().unsigned_abs()).pow(2))
        .fold(0, u128::saturating_add);
    Fixed::from_bits(i64::try_from(bits.isqrt()).unwrap_or(i64::MAX))
}

fn delta(from: Vec3, to: Vec3) -> Vec3 {
    let sub = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_sub(b.to_bits()));
    Vec3 { x: sub(to.x, from.x), y: sub(to.y, from.y), z: sub(to.z, from.z) }
}

fn added(a: Vec3, b: Vec3) -> Vec3 {
    let add = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_add(b.to_bits()));
    Vec3 { x: add(a.x, b.x), y: add(a.y, b.y), z: add(a.z, b.z) }
}

fn scaled(v: Vec3, factor: Fixed) -> Vec3 {
    Vec3 { x: v.x * factor, y: v.y * factor, z: v.z * factor }
}

fn safety_radius(event_radius: Fixed, safety: Fixed) -> Fixed {
    let radius = (i128::from(event_radius.to_bits()) * i128::from(safety.to_bits())) >> 32;
    Fixed::from_bits(radius.clamp(0, 1i128 << 62) as i64)
}

pub(crate) struct GravityWells(Vec<(Vec3, Fixed)>, Vec<(Vec3, Fixed)>);

impl GravityWells {
    /// No fields at all.
    pub(crate) fn none() -> GravityWells {
        GravityWells(Vec::new(), Vec::new())
    }

    /// The fields of planets among the wells, centre and radius, in entity order: what the warp
    /// planner routes round (#1148). The other wells only stop warp.
    pub(crate) fn planet_fields(&self) -> &[(Vec3, Fixed)] {
        &self.1
    }

    pub(crate) fn suppresses(&self, position: Vec3, hull_radius: Fixed) -> bool {
        self.0.iter().any(|&(centre, radius)| {
            // The native test is sphere overlap, including the ship's own radius.
            // Square raw 32.32 differences in wide integers so large wells or
            // extreme map coordinates cannot overflow ordinary Fixed products.
            let reach = (i128::from(radius.to_bits()) + i128::from(hull_radius.max(Fixed::ZERO).to_bits())) as u128;
            let distance_sq = [(position.x, centre.x), (position.y, centre.y), (position.z, centre.z)]
                .into_iter()
                .map(|(a, b)| (i128::from(a.to_bits()) - i128::from(b.to_bits())).unsigned_abs().pow(2))
                .fold(0, u128::saturating_add);
            distance_sq < reach.pow(2)
        })
    }
}

/// The games whose engines run black holes: Armada I and every Armada II engine (read from the
/// executables, static). Native has none.
fn runs_black_holes(profile: Profile) -> bool {
    profile.is_original_game()
}

impl Sim {
    pub(crate) fn step_black_holes(&mut self) -> Vec<PlayerId> {
        let Some(db) = self.content.clone().filter(|db| runs_black_holes(db.profile())) else {
            return Vec::new();
        };
        let wells: Vec<_> = self.black_holes(&db).map(|(_, at, hole)| (at, hole)).collect();
        self.step_stock_black_holes(&db, &wells)
    }

    fn black_holes<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = (EntityId, Vec3, BlackHoleDef)> + 'a {
        self.units.iter()
            .filter(|unit| unit.kind == EntityKind::Prop && !unit.flags.contains(UnitFlags::DYING))
            .filter_map(|unit| db.unit(unit.def)?.black_hole.map(|hole| (unit.id, unit.pos, hole)))
    }

    /// Both games capture through a horizontal horizon and apply three-dimensional
    /// acceleration when propulsion no longer controls the craft's velocity.
    fn step_stock_black_holes(&mut self, db: &ContentDb, wells: &[(Vec3, BlackHoleDef)]) -> Vec<PlayerId> {
        if wells.is_empty() && self.black_hole_drift.0.is_empty() {
            return Vec::new();
        }
        let mut captures = Vec::new();
        let armada_one = db.profile() == Profile::Sta1Classic;
        let safety = db.rules().a1_black_hole_pathing().safety;
        let hz = Fixed::from_int(TICK_HZ as i32);
        let dt = Fixed::ONE / hz;
        let decay = Fixed::ONE - crate::kinematics::DRIFT_DECAY / hz;
        for unit in self.units.iter_mut().filter(|unit| unit.kind == EntityKind::Craft
            || !armada_one && unit.kind == EntityKind::Station)
        {
            let id = unit.id;
            if self.wormhole_transit.is_stuffed(id) || self.wormhole_transit.in_transit(id) || self.specials.fusion_guides(id) {
                self.black_hole_drift.remove(id);
                continue;
            }
            let derelict = self.subsystems.get(id).is_some_and(|row| row.derelict);
            let engines_out = unit.flags.contains(UnitFlags::ENGINES_OFF) || self.specials.engines_held(id, self.clock);
            let dying = unit.flags.contains(UnitFlags::DYING);
            let unpowered_a1_craft = engines_out || unit.is_unfinished();
            let powered_a1_craft = armada_one && !unpowered_a1_craft && !derelict && !dying;
            // The original asks a craft that cannot die to be destroyed at every update inside the event
            // horizon and is refused each time; nothing else happens to it (Armada II family, read from the
            // executable, static). So it is never taken, and the pull below stays the one of any craft:
            // without engines it drifts to the centre and hangs there, with them it flies out as ordered.
            let can_fall = !dying && !unit.flags.contains(UnitFlags::IMMORTAL)
                && (!armada_one || !unit.is_unfinished() && unit.hull[0] > Fixed::ZERO);
            let pulled = unit.stats.max_speed > Fixed::ZERO && if armada_one {
                unpowered_a1_craft && !self.specials.stasis(id, self.clock)
            } else {
                engines_out || derelict || dying
            };
            // The Armada I black hole caps the corrected velocity at the craft's
            // live warp speed (read from the executable, static).
            let speed_limit = if armada_one && unit.stats.warp_speed > Fixed::ZERO {
                unit.stats.warp_speed
            } else {
                unit.stats.max_speed
            };
            let base = forward_velocity(unit);
            let mut extra = self.black_hole_drift.0.get(id).copied().unwrap_or_default();
            let original = added(base, extra);
            let mut velocity = original;
            let mut captured = false;
            for &(centre, hole) in wells {
                let inward = delta(unit.pos, centre);
                let planar = Vec3 { y: Fixed::ZERO, ..inward };
                let horizontal = magnitude(planar);
                // AreaEffectObject scans craft centres in XZ at the authored event radius.
                if can_fall && hole.event_radius > Fixed::ZERO && horizontal <= hole.event_radius {
                    captures.push((id, unit.owner, centre));
                    captured = true;
                    break;
                }
                if powered_a1_craft && hole.event_radius > Fixed::ZERO && horizontal > Fixed::ZERO {
                    // Powered craft are pushed horizontally to the wider shell
                    // without changing their throttle (Armada I executable, static).
                    let hull = db.unit(unit.def).map_or(Fixed::ZERO, |d| d.radius);
                    let radius = safety_radius(hole.event_radius, safety);
                    let shell = Fixed::from_bits(radius.to_bits().saturating_add(hull.to_bits()));
                    if horizontal < shell {
                        let direction = Vec3 { x: -planar.x / horizontal, y: Fixed::ZERO, z: -planar.z / horizontal };
                        unit.pos = added(unit.pos, scaled(direction, shell - horizontal));
                    }
                }
                if !pulled {
                    continue;
                }
                let distance = magnitude(inward);
                if distance <= Fixed::ZERO || distance > hole.radius {
                    continue;
                }
                let ratio = i128::from((hole.radius / distance.max(Fixed::ONE)).to_bits());
                let falloff = (ratio * ratio) >> 32;
                let acceleration = ((falloff * i128::from(hole.force.to_bits())) >> 32) / i128::from(TICK_HZ);
                let step = Fixed::from_bits(i64::try_from(acceleration).unwrap_or(i64::MAX));
                let direction = Vec3 { x: inward.x / distance, y: inward.y / distance, z: inward.z / distance };
                let increment = scaled(direction, step);
                if armada_one {
                    velocity = limited_speed(added(velocity, increment), speed_limit);
                } else {
                    extra = added(extra, increment);
                }
            }
            if captured {
                self.black_hole_drift.remove(id);
                continue;
            }
            if armada_one {
                if velocity != original {
                    self.black_hole_drift.set_velocity(unit, velocity);
                }
                continue;
            }
            if !pulled || extra == Vec3::ZERO {
                self.black_hole_drift.remove(id);
                continue;
            }
            let total = limited_speed(added(base, extra), speed_limit);
            let induced = delta(base, total);
            // The pull adds to a paused craft's velocity; it does not move before its own update runs again (read from
            // the executables, static).
            if self.specials.update_skipped(db.profile(), id, self.clock) {
                self.black_hole_drift.0.insert(id, induced);
                continue;
            }
            unit.pos = added(unit.pos, scaled(induced, dt));
            let next = scaled(induced, decay);
            if magnitude(next) < Fixed::from_f64(0.005) {
                self.black_hole_drift.remove(id);
            } else {
                self.black_hole_drift.0.insert(id, next);
            }
        }
        captures.into_iter().filter_map(|(id, owner, centre)| {
            self.despawn_into_black_hole(id, centre).then_some(owner)
        }).collect()
    }

    /// Route around the wider safety margin around the event horizon.
    pub(crate) fn black_hole_navigation(&self) -> impl Iterator<Item = crate::avoid::Obstacle> + '_ {
        self.content.as_deref().filter(|db| runs_black_holes(db.profile()))
            .into_iter().flat_map(|db| {
                let safety = if db.profile() == Profile::Sta1Classic {
                    db.rules().a1_black_hole_pathing().safety
                } else {
                    Fixed::from_f64(1.5)
                };
                self.black_holes(db).map(move |(id, centre, hole)| (id, centre, safety_radius(hole.event_radius, safety)))
            })
            .filter(|(_, _, radius)| *radius > Fixed::ZERO)
            .map(|(id, centre, radius)| {
                let hole = crate::spatial::Shape::Solid(crate::spatial::Solid::Sphere { centre, radius });
                crate::avoid::Obstacle::of(hole, Some(id), false)
            })
    }

    /// Live fields, in entity order, sampled once before steering this tick.
    pub(crate) fn gravity_wells(&self) -> GravityWells {
        let Some(db) = self.content.as_deref().filter(|_| self.warp_allowed()) else {
            return GravityWells::none();
        };
        let fields = db.rules().fields();
        if [fields.planet_dewarp_radius_multiplier, fields.black_hole_dewarp_radius_multiplier]
            .into_iter()
            .flatten()
            .all(|multiplier| multiplier <= Fixed::ZERO)
        {
            return GravityWells::none();
        }
        let (mut wells, mut planets) = (Vec::new(), Vec::new());
        for unit in self.units.iter().filter(|unit| matches!(unit.kind, EntityKind::Resource | EntityKind::Prop) && !unit.flags.contains(UnitFlags::DYING)) {
            let Some(def) = db.unit(unit.def) else { continue };
            let Some(radius) = db.rules().warp_suppression_radius(def).filter(|r| *r > Fixed::ZERO) else { continue };
            wells.push((unit.pos, radius));
            if db.rules().planet_warp_suppression_radius(def).is_some() {
                planets.push((unit.pos, radius));
            }
        }
        GravityWells(wells, planets)
    }
}

fn limited_speed(velocity: Vec3, limit: Fixed) -> Vec3 {
    let speed = magnitude(velocity);
    if speed > limit { scaled(velocity, limit / speed) } else { velocity }
}
