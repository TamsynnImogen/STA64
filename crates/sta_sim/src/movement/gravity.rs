//! Armada I black-hole gravity and Armada II warp suppression (read from
//! the executables, static).
//! Both entry and cruise are checked at the current position. Gravity wells
//! are passable at impulse, so they do not become obstacles for path planning.

use sta_core::{Fixed, Vec3};

use crate::Sim;
use crate::view::UnitFlags;
use crate::world::EntityKind;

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
    pub(crate) fn step_black_holes(&mut self) -> Vec<sta_core::PlayerId> {
        let Some(db) = self.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic)
        else { return Vec::new() };
        let wells: Vec<_> = self.units.iter()
            .filter(|unit| unit.kind == EntityKind::Prop && !unit.flags.contains(UnitFlags::DYING))
            .filter_map(|unit| db.unit(unit.def)?.black_hole.map(|hole| (unit.pos, hole)))
            .collect();
        if wells.is_empty() {
            return Vec::new();
        }
        let mut captured = Vec::new();
        for craft in self.units.iter_mut().filter(|unit| unit.kind == EntityKind::Craft
            && !unit.is_unfinished() && !unit.flags.contains(UnitFlags::DYING) && unit.hull[0] > Fixed::ZERO)
        {
            for &(centre, hole) in &wells {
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
