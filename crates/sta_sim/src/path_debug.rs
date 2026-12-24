//! A read-only picture of how path planning, steering and the stuck-order watch see chosen craft,
//! for the client's F11 path debug overlay.
//!
//! [`Sim::path_debug`] works on a scratch copy of the sim: it runs the tick's own planning and
//! steering passes there ([`Sim::route_orders`], the moving-field judge, `steer_around`) on the
//! state now and reads the result, then drops the copy. The running sim is never written, so the
//! overlay changes no state, digest, snapshot or replay. Nothing here is stored.
//!
//! What the picture leaves out: attack approach speed caps and warp wishes (the approach is not
//! re-run), and the passes before routing that move a goal (goal displacement, formation solo
//! targets). Formation followers that file behind their leader are not shown yet.

use sta_core::{EntityId, Fixed, Vec3};

use crate::spatial::{Shape, Solid};
use crate::{Sim, TICK_HZ};

/// What the overlay draws.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PathDebug {
    /// The craft asked about that exist, in the order asked.
    pub units: Vec<UnitPath>,
    /// The planner's obstacles, when asked for.
    pub map: Option<PlannerMap>,
}

/// One craft's way to its order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnitPath {
    pub id: EntityId,
    pub pos: Vec3,
    /// The order's own target (none: no move order).
    pub order: Option<Vec3>,
    /// Queued legs after it.
    pub queued: Vec<Vec3>,
    /// The planned route's turn points, ending at the order's target; empty while the straight leg
    /// is clear (or for a formation follower, whose leader plans).
    pub route: Vec<Vec3>,
    /// Where the route planner aims the craft this tick (none: it stops).
    pub planner_aim: Option<Vec3>,
    /// Where steering aims it after the moving fields and the solids (none: it brakes or stops).
    pub steering_aim: Option<Vec3>,
    /// The moving asteroid field judge (none: no moving fields, or no target).
    pub moving: Option<MovingNote>,
    /// The stuck-order watch (none: not watched).
    pub watch: Option<WatchNote>,
    /// Its formation leader, for a follower in a formation move.
    pub leader: Option<EntityId>,
}

/// The moving-field judge's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovingDecision {
    /// No moving field on the way.
    Clear,
    /// Round a field, at [`MovingNote::pass`].
    Pass,
    /// Brake and let the field go by.
    Wait,
}

/// The moving-field judge for one craft.
#[derive(Debug, Clone, PartialEq)]
pub struct MovingNote {
    pub decision: MovingDecision,
    /// The side it goes round: +1 anticlockwise, -1 clockwise.
    pub side: i8,
    /// The way past's aim point; for a wait, the best way past it turned down.
    pub pass: Option<Vec3>,
    /// Whether waiting would be safe where it is.
    pub may_wait: bool,
    /// The fields judged (near enough to matter).
    pub fields: Vec<FieldNote>,
}

/// A moving field as the judge weighs it for one craft.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldNote {
    pub centre: Vec3,
    pub radius: Fixed,
    /// The ring a way round goes along: radius, the craft's body and the steering margin.
    pub ring: Fixed,
    /// Units per second in X and Z.
    pub velocity: (Fixed, Fixed),
    /// Seconds until the straight course meets it (none: it does not).
    pub met: Option<Fixed>,
    /// Seconds until the craft gets there: `met`, else the closest approach.
    pub at: Fixed,
    /// Where the field will be then.
    pub ghost: Vec3,
    /// The tangent points of the ring round it now, from the craft, on either side.
    pub tangents: Vec<Vec3>,
}

/// The stuck-order watch on one craft's order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WatchNote {
    /// Seconds since the last progress (or excuse, or replan).
    pub stalled: Fixed,
    /// Seconds without progress before the route is planned again.
    pub replan_after: Fixed,
    /// Seconds without progress after the replan before the order ends (the replan restarts the
    /// count).
    pub give_up_after: Fixed,
    /// Whether it replanned already.
    pub replanned: bool,
    /// The replan's keep-out: centre and radius.
    pub keep_out: Option<(Vec3, Fixed)>,
}

/// What the planner plans round now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlannerMap {
    /// Station collision outlines, footprint boxes, static solids.
    pub solids: Vec<Shape>,
    /// Nebulae and other costed areas.
    pub hazards: Vec<PlannerHazard>,
    /// The cell cost of open space.
    pub default_cost: u32,
    /// Moving asteroid fields: centre, radius, velocity (units per second in X and Z).
    pub moving: Vec<(Vec3, Fixed, (Fixed, Fixed))>,
}

/// A costed area of the planner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlannerHazard {
    pub shape: Solid,
    /// The cost of a cell inside.
    pub cost: u32,
    /// Impassable.
    pub blocked: bool,
}

impl Sim {
    /// The path debug picture for `ids` (and the planner's obstacles when `map`), worked out on a
    /// scratch copy: `self` is not changed (see the module docs).
    pub fn path_debug(&self, ids: &[EntityId], map: bool) -> PathDebug {
        if ids.is_empty() && !map {
            return PathDebug::default();
        }
        let mut s = self.clone();
        let mut units: Vec<UnitPath> = ids
            .iter()
            .filter_map(|&id| {
                let u = self.units.get(id)?;
                let queued = self.movement.course(id).map(|c| c.waypoints.clone()).unwrap_or_default();
                let leader = self.groups.of_entity(id).filter(|g| g.mode == crate::command::MoveMode::Formation && g.leader != id).map(|g| g.leader);
                Some(UnitPath { id, pos: u.pos, order: u.target, queued, leader, watch: self.watch_note(id), ..UnitPath::default() })
            })
            .collect();
        let present: Vec<EntityId> = units.iter().map(|u| u.id).collect();
        for u in &mut units {
            u.route = s.debug_route(u.id);
        }
        let planner_map = map.then(|| s.debug_planner_map(&present));
        // The map layer alone needs none of the per-craft passes.
        if units.is_empty() {
            return PathDebug { units, map: planner_map };
        }
        // The tick's speed caps, as `advance` gathers them.
        let inside = s.nebula_contents();
        let inside = s.nebula_effects_skip_phased(inside);
        let mut caps = s.nebula_speed_caps(&inside);
        if let Some(db) = s.content.clone() {
            s.economy.merge_latinum_speed_caps(&db, &s.units, &mut caps);
        }
        let wells = s.gravity_wells();
        let routed = s.route_orders(&wells, &[]);
        for u in &mut units {
            u.planner_aim = s.units.get(u.id).and_then(|e| e.target);
        }
        for (id, note) in s.moving_notes(&present, &caps) {
            if let Some(u) = units.iter_mut().find(|u| u.id == id) {
                u.moving = Some(note);
            }
        }
        let obstacles = s.obstacles();
        let _ = s.steer_around(&obstacles, &routed, &caps, &[]);
        for u in &mut units {
            u.steering_aim = s.units.get(u.id).and_then(|e| e.target);
        }
        PathDebug { units, map: planner_map }
    }

    fn watch_note(&self, id: EntityId) -> Option<WatchNote> {
        let r = self.watchdog.row(id)?;
        let seconds = |ticks: u64| Fixed::from_int(i32::try_from(ticks).unwrap_or(i32::MAX)) / Fixed::from_int(TICK_HZ as i32);
        Some(WatchNote {
            stalled: seconds(self.clock.saturating_sub(r.since)),
            replan_after: seconds(crate::watchdog::REPLAN),
            give_up_after: seconds(crate::watchdog::GIVE_UP),
            replanned: r.replanned > 0,
            keep_out: (r.keep_out_radius > Fixed::ZERO).then_some((r.keep_out, r.keep_out_radius)),
        })
    }
}

#[cfg(test)]
#[path = "path_debug_tests.rs"]
mod tests;
