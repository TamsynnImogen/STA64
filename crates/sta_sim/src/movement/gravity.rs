//! Stock black-hole gravity, event horizons and warp suppression (read from
//! the executables, static). Warp entry and cruise test the current position.

use sta_content::{ContentDb, Profile, def::BlackHoleDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use crate::Sim;
use crate::view::UnitFlags;
use crate::world::{Entities, EntityKind, Fnv, Table};

/// Extra velocity from an Armada II black hole, separate from propulsion.
/// The ordinary movement model stores only the speed along the craft's heading.
#[derive(Clone, Debug, Default)]
pub(crate) struct BlackHoleDrift(Table<Vec3>);

impl BlackHoleDrift {
    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(id);
    }

    pub(crate) fn to_rows(&self) -> Vec<(EntityId, Vec3)> {
        self.0.iter().map(|(id, velocity)| (id, *velocity)).collect()
    }

    pub(crate) fn from_rows(rows: Vec<(EntityId, Vec3)>, units: &Entities, db: Option<&ContentDb>) -> Option<Self> {
        if rows.is_empty() {
            return Some(Self::default());
        }
        db.filter(|db| db.profile() == Profile::Sta2Classic)?;
        if rows.iter().any(|(id, velocity)| {
            *velocity == Vec3::ZERO || units.get(*id).is_none_or(|unit| {
                !matches!(unit.kind, EntityKind::Craft | EntityKind::Station)
                    || magnitude(*velocity) > unit.stats.max_speed * Fixed::from_int(2)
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

pub(crate) struct GravityWells(Vec<(Vec3, Fixed)>, Vec<(Vec3, Fixed)>);

impl GravityWells {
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

impl Sim {
    /// Armada I black holes capture craft at their event radius and pull
    /// craft with inactive engines (static). Use positional drift for the
    /// native acceleration because the movement model stores heading and
    /// scalar speed rather than independent velocity.
    pub(crate) fn step_black_holes(&mut self) -> Vec<PlayerId> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        match db.profile() {
            Profile::Sta1Classic => {
                let wells: Vec<_> = self.black_holes(db).map(|(_, at, hole)| (at, hole)).collect();
                self.step_a1_black_holes(&wells)
            }
            Profile::Sta2Classic => {
                let wells: Vec<_> = self.black_holes(db).map(|(_, at, hole)| (at, hole)).collect();
                self.step_a2_black_holes(&wells)
            }
            _ => Vec::new(),
        }
    }

    fn black_holes<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = (EntityId, Vec3, BlackHoleDef)> + 'a {
        self.units.iter()
            .filter(|unit| unit.kind == EntityKind::Prop && !unit.flags.contains(UnitFlags::DYING))
            .filter_map(|unit| db.unit(unit.def)?.black_hole.map(|hole| (unit.id, unit.pos, hole)))
    }

    fn step_a1_black_holes(&mut self, wells: &[(Vec3, BlackHoleDef)]) -> Vec<PlayerId> {
        if wells.is_empty() {
            return Vec::new();
        }
        let mut captured = Vec::new();
        for craft in self.units.iter_mut().filter(|unit| unit.kind == EntityKind::Craft
            && !unit.is_unfinished() && !unit.flags.contains(UnitFlags::DYING) && unit.hull[0] > Fixed::ZERO)
        {
            for &(centre, hole) in wells {
                let dx = centre.x - craft.pos.x;
                let dy = centre.y - craft.pos.y;
                let dz = centre.z - craft.pos.z;
                let squared = [dx, dy, dz].into_iter()
                    .map(|v| u128::from(v.to_bits().unsigned_abs()).pow(2))
                    .fold(0, u128::saturating_add);
                if squared < u128::from(hole.event_radius.to_bits().unsigned_abs()).pow(2)
                    && !craft.flags.contains(UnitFlags::IMMORTAL)
                {
                    captured.push((craft.id, craft.owner));
                    break;
                }
                if squared == 0 || !craft.flags.contains(UnitFlags::ENGINES_OFF)
                    || squared > u128::from(hole.radius.to_bits().unsigned_abs()).pow(2)
                {
                    continue;
                }
                let distance = Fixed::from_bits(squared.isqrt() as i64);
                let ratio = i128::from((hole.radius / distance.max(Fixed::ONE)).to_bits());
                let falloff = (ratio * ratio) >> 32;
                let advance = ((falloff * i128::from(hole.force.to_bits())) >> 32)
                    / i128::from(sta_core::TICK_HZ);
                let share = Fixed::from_bits(advance.min(i128::from(distance.to_bits())) as i64) / distance;
                craft.pos.x = craft.pos.x + dx * share;
                craft.pos.y = craft.pos.y + dy * share;
                craft.pos.z = craft.pos.z + dz * share;
            }
        }
        captured.into_iter().filter_map(|(id, owner)| self.despawn(id, None).then_some(owner)).collect()
    }

    /// Armada II has a flat event horizon and a spherical inverse-square
    /// gravity field. Propulsion overrides the pull while engines work.
    fn step_a2_black_holes(&mut self, wells: &[(Vec3, BlackHoleDef)]) -> Vec<PlayerId> {
        if wells.is_empty() && self.black_hole_drift.0.is_empty() {
            return Vec::new();
        }
        let mut captures = Vec::new();
        let hz = Fixed::from_int(TICK_HZ as i32);
        let dt = Fixed::ONE / hz;
        let decay = Fixed::ONE - crate::kinematics::DRIFT_DECAY / hz;
        for unit in self.units.iter_mut().filter(|unit| matches!(unit.kind, EntityKind::Craft | EntityKind::Station)) {
            let id = unit.id;
            if self.wormhole_transit.is_stuffed(id) || self.wormhole_transit.in_transit(id) {
                self.black_hole_drift.remove(id);
                continue;
            }
            let derelict = self.subsystems.get(id).is_some_and(|row| row.derelict);
            let engines_out = unit.flags.contains(UnitFlags::ENGINES_OFF) || self.specials.engines_held(id, self.clock);
            let dying = unit.flags.contains(UnitFlags::DYING);
            let can_fall = !dying && !unit.flags.contains(UnitFlags::IMMORTAL);
            let coast = (engines_out || derelict || dying) && unit.stats.max_speed > Fixed::ZERO;
            let base = Vec3 { x: unit.heading.0 * unit.speed, y: Fixed::ZERO, z: unit.heading.1 * unit.speed };
            let mut extra = self.black_hole_drift.0.get(id).copied().unwrap_or_default();
            let mut captured = false;
            for &(centre, hole) in wells {
                let inward = delta(unit.pos, centre);
                if can_fall && hole.event_radius > Fixed::ZERO
                    && magnitude(Vec3 { y: Fixed::ZERO, ..inward }) <= hole.event_radius
                {
                    captures.push((id, unit.owner, centre));
                    captured = true;
                    break;
                }
                if !coast {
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
                extra = added(extra, scaled(direction, step));
            }
            if !coast || captured || extra == Vec3::ZERO {
                self.black_hole_drift.remove(id);
                continue;
            }
            let mut total = added(base, extra);
            let speed = magnitude(total);
            if speed > unit.stats.max_speed {
                total = scaled(total, unit.stats.max_speed / speed);
            }
            let induced = delta(base, total);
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

    /// Only the planner steers clear of the event horizon. The widened area
    /// in the stock planner is a safety margin around the native radius.
    pub(crate) fn black_hole_navigation(&self) -> impl Iterator<Item = crate::avoid::Obstacle> + '_ {
        self.content.as_deref().filter(|db| db.profile() == Profile::Sta2Classic)
            .into_iter().flat_map(|db| self.black_holes(db))
            .filter(|(_, _, hole)| hole.event_radius > Fixed::ZERO)
            .map(|(id, centre, hole)| crate::avoid::Obstacle {
                solid: crate::spatial::Solid::Sphere { centre, radius: hole.event_radius * Fixed::from_f64(1.5) },
                source: Some(id),
                station: false,
            })
    }

    /// Live fields, in entity order, sampled once before steering this tick.
    pub(crate) fn gravity_wells(&self) -> GravityWells {
        let Some(db) = self.content.as_deref().filter(|_| self.warp_allowed()) else {
            return GravityWells(Vec::new(), Vec::new());
        };
        let fields = db.rules().fields();
        if [fields.planet_dewarp_radius_multiplier, fields.black_hole_dewarp_radius_multiplier]
            .into_iter()
            .flatten()
            .all(|multiplier| multiplier <= Fixed::ZERO)
        {
            return GravityWells(Vec::new(), Vec::new());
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
