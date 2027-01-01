//! The planner's view for the client's path debug overlay ([`crate::path_debug`]).
//!
//! Called only on a scratch copy of the sim: the planner's memos (`nebula_plan`, the grid cache)
//! are filled on the copy, never on the running sim.

use sta_core::{EntityId, Vec3};

use super::{BLOCKED, cell_cost, ceil_units, plan_points, whole};
use crate::Sim;
use crate::path_debug::{PlannerHazard, PlannerMap};

impl Sim {
    /// The route `id` would plan now to its order's target, as `route_orders` plans it: the
    /// string-pulled turn points ending at the target, or empty where its straight leg is clear
    /// (or planning is off, or it has no target).
    pub(crate) fn debug_route(&mut self, id: EntityId) -> Vec<Vec3> {
        let rules = self.pathing_rules();
        if !self.mission_switches.path_planning.unwrap_or(rules.enabled) {
            return Vec::new();
        }
        let Some(u) = self.units.get(id).filter(|u| u.mobile()) else { return Vec::new() };
        let Some(t) = u.target else { return Vec::new() };
        // In a formation move only the leader plans (ADR 0011 G5).
        if self.is_formation_follower_following(id) {
            return Vec::new();
        }
        let nebulae = self.nebula_plan(&rules);
        let (obstacles, black_holes) = self.planner_obstacles(&rules, true);
        let wells = self.gravity_wells();
        let Some(u) = self.units.get(id) else { return Vec::new() };
        let routing = self.content.as_deref().map(|db| db.rules().warp_routing()).unwrap_or_default();
        let default_cost = cell_cost(rules.default_cost, &rules).max(1);
        let off_map = cell_cost(rules.off_map_cost, &rules);
        let resolution = ceil_units(rules.resolution).max(1);
        let body = whole(self.group_max_body_radius(id).unwrap_or_else(|| self.body_radius(u.def)));
        let wants_warp = self.scripted.is_warp(id) || self.approach_warp.contains(id);
        let mut fields = black_holes;
        if let Some((centre, radius)) = self.watchdog.keep_out(id) {
            fields.push(super::Hazard { shape: crate::spatial::Solid::Sphere { centre, radius }, cost: BLOCKED });
        }
        let costing = self.costing(u, t, wants_warp, false);
        // An attack's aim that stays put, and a goal the planner looks for no narrow way to (`Turn::Never`), may
        // show a way that is not flown: this tick's attack plans are not at hand here.
        let end = crate::avoid::clear_goal::clear_goal_of(&self.nav.clear_goals, id, t).unwrap_or(t);
        let Some((spec, goal)) = self.unit_nav_spec(u, end, self.watchdog.settled(id, t, self.clock), body, self.over_stations.contains(id), wants_warp, self.warp_hull(u), costing.speeds, self.routes_cloaked(id), &rules, &nebulae, &obstacles, &fields, &wells, &routing, default_cost, off_map, resolution) else {
            return Vec::new();
        };
        let p = u.pos;
        plan_points(&mut self.nav, spec, p, goal, t, costing)
    }

    /// What the planner plans round now: the solids (station outlines, footprint boxes, static
    /// fields), the hazards with their cell cost (nebulae, asteroid footprints, black holes that
    /// cost rather than block) and the open-space cost they compare with. When one of `ids` (the
    /// selected craft) is routed cloaked ([`Sim::routes_cloaked`]), the nebulae that switch cloaks
    /// off are shown at the danger cost it pays.
    pub(crate) fn debug_planner_map(&mut self, ids: &[EntityId]) -> PlannerMap {
        let rules = self.pathing_rules();
        let nebulae = self.nebula_plan(&rules);
        let (obstacles, black_holes) = self.planner_obstacles(&rules, true);
        let cloaked = ids.iter().any(|&id| self.routes_cloaked(id));
        let cloak_off: Vec<super::Hazard> = if cloaked { nebulae.cloak_off().iter().map(|n| n.hazard).collect() } else { Vec::new() };
        let hazard = |h: &super::Hazard| PlannerHazard { shape: h.shape, cost: h.cost, blocked: h.cost == BLOCKED };
        PlannerMap {
            solids: obstacles.iter().map(crate::avoid::Obstacle::shape).collect(),
            hazards: nebulae.hazards.iter().chain(&black_holes).chain(&cloak_off).map(hazard).collect(),
            default_cost: cell_cost(rules.default_cost, &rules).max(1),
            moving: self.moving_fields().into_iter().map(|f| (f.centre, f.radius, f.velocity)).collect(),
        }
    }
}
