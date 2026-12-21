//! Armada I's planner stamps square footprints for stationary asteroid fields.
//!
//! The original also stamps the track of every belt's moving fields at
//! `ASTEROID_BELT_PATHING_COST`. STA64 leaves the track out (ADR 0011, "Routes are costed by
//! time"): a track costs no time where no field is, and the fields themselves are judged where
//! they are by steering ([`crate::avoid::moving`]), so the track would count them twice. A cost of
//! `IMPASSABLE_TERRAIN` is a declared wall, as on a nebula: the track is stamped blocked.

use sta_content::{PathingRules, Region, RegionKind, RegionShape};
use sta_core::{Fixed, Vec3};

use super::cell_cost;
use super::grid::{BLOCKED, Hazard};
use crate::Sim;
use crate::combat::ordnance_motion::{difference, length};
use crate::spatial::Solid;

fn stamp(centre: Vec3, half: Fixed, cost: u32) -> Hazard {
    let min = Vec3 { x: centre.x - half, z: centre.z - half, ..centre };
    let max = Vec3 { x: centre.x + half, z: centre.z + half, ..centre };
    Hazard { shape: Solid::Box { min, max }, cost }
}

impl Sim {
    pub(super) fn a1_asteroid_routing(&self) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic && !db.rules().legacy_a1_movement())
    }

    fn static_asteroid_fields(&self) -> impl Iterator<Item = &Region> {
        self.regions.iter().enumerate().filter_map(|(index, region)| {
            (region.kind == RegionKind::AsteroidField && !self.belts.attached(index)).then_some(region)
        })
    }

    /// Only source regions affecting the cached grid. Live belt centres do not move its stamps.
    pub(super) fn planner_regions(&self) -> impl Iterator<Item = &Region> {
        let a1_fields = self.a1_asteroid_routing().then(|| self.static_asteroid_fields());
        self.regions.iter().filter(|r| r.kind == RegionKind::Nebula).chain(a1_fields.into_iter().flatten())
    }

    pub(super) fn asteroid_hazards(&self, pathing: &PathingRules) -> Vec<Hazard> {
        let Some(db) = self.content.as_deref().filter(|_| self.a1_asteroid_routing()) else { return Vec::new() };
        let rules = db.rules().a1_asteroid_pathing();
        let half = rules.width / Fixed::from_int(2);
        let formation = db.rules().group_rules(db.profile()).formation_spacing;
        let shoulder_cost = cell_cost(pathing.default_cost.saturating_mul(3), pathing);
        let mut hazards = Vec::new();
        for region in self.static_asteroid_fields() {
            if let RegionShape::Sphere { centre, .. } = region.shape {
                hazards.push(stamp(centre, half + formation, shoulder_cost));
                hazards.push(stamp(centre, half, BLOCKED));
            }
        }
        // A declared wall: the whole track blocks, as the original stamps it.
        if cell_cost(rules.belt_cost, pathing) == BLOCKED {
            let step = Fixed::from_f64(f64::from(0.01f32));
            for path in &self.belts.paths {
                if path.points.is_empty() {
                    continue;
                }
                let end = Fixed::from_int(path.points.len().saturating_sub(1) as i32);
                let mut last = None;
                let mut t = Fixed::ZERO;
                loop {
                    let centre = path.at(t);
                    if last.is_none_or(|prev| length(difference(centre, prev)) > half) {
                        hazards.push(stamp(centre, half, BLOCKED));
                        last = Some(centre);
                    }
                    if t >= end {
                        break;
                    }
                    t = (t + step).min(end);
                }
            }
        }
        hazards
    }
}
