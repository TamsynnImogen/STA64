//! Group move, the second move mode (SIM-79, ADR 0011 G4, G5; Armada II family).
//!
//! In `MoveMode::Group`, when the order is given the leader's route is captured
//! as a list of points; each follower's route is those points shifted by its
//! slot offset rotated into each leg's direction, stored in its waypoints so its
//! own planning only connects consecutive points. A shifted point on the way
//! (not the last) that lies in the area planned round a hazard nebula the
//! leader's point is not in is left out (#1543): the follower's own planning
//! (SIM-23) then takes it round that nebula, rather than aiming into, and flying
//! through, a nebula the leader's route passes beside. The last point, the
//! follower's slot at the destination, is left where it is, in a nebula or not.
//! A point on the way that would put the follower's body into a solid the leader's point is
//! clear of is left out the same way (ADR 0011 G5, the solids rule; `crate::group::solids`).
//!
//! Evidence: read from the executable, static, not measured (TOOL-26). Measured
//! on stock Armada I: an outer column passing beside a hazard nebula at most
//! grazes its edge, no follower plans a way of its own, and a destination slot
//! in a nebula is flown to and held. Leaving points on the way out is STA64's
//! own; it keeps followers from crossing a nebula where the stock group only
//! grazes it.

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::group::a1::is_a1_profile;
use crate::group::{Member, formation_move::is_formation_move_profile, rotate_offset, unit_vec_xz};

impl Sim {
    /// Capture the leader's route for a `MoveMode::Group` cluster and shift it
    /// into per-leg waypoints for every follower (ADR 0011 G5).
    ///
    /// Returns `(leader_target_only, follower_routes)` where the leader receives
    /// only `[leader_dest]` (its own planning stays dynamic per tick via SIM-23
    /// so newly built stations are planned round at once) and each follower
    /// receives `leader_route` shifted by its relative offset rotated into each
    /// leg's direction (or unrotated under Armada I, G8).
    pub(crate) fn group_move_routes(
        &mut self,
        members: &[Member],
        leader: EntityId,
        leader_dest: Vec3,
        cluster_dest: Vec3,
        has_offsets: bool,
    ) -> Vec<(EntityId, Vec<Vec3>)> {
        let is_a1 = is_a1_profile(self.content.as_deref());
        if !is_formation_move_profile(self.content.as_deref()) || members.len() < 2 {
            return members
                .iter()
                .map(|m| (m.entity, vec![cluster_dest]))
                .collect();
        }

        let leader_start = self.units.get(leader).map_or(cluster_dest, |u| u.pos);
        let max_body = members
            .iter()
            .filter_map(|m| self.units.get(m.entity))
            .map(|u| self.body_radius(u.def))
            .fold(Fixed::ZERO, Fixed::max);
        let wants_warp = self.scripted.is_warp(leader);
        // One route for the group: while any member is cloaked or engaging, it keeps out of the
        // nebulae that switch cloaks off (`Sim::routes_cloaked`).
        let cloaked = self.any_cloaked(members.iter().map(|m| m.entity));
        let leader_route = self.capture_leader_route(leader, leader_dest, max_body, wants_warp, cloaked);
        let leader_offset = members
            .iter()
            .find(|m| m.entity == leader)
            .map_or(Vec3::ZERO, |m| m.offset);

        let keep_out = self.formation_keep_out();
        let obstacles = self.obstacles();
        let lanes = crate::group::solids::Lanes::new(&obstacles);
        let mut out = Vec::with_capacity(members.len());
        for m in members {
            if m.entity == leader {
                out.push((m.entity, vec![leader_dest]));
                continue;
            }
            if !has_offsets {
                out.push((m.entity, leader_route.clone()));
                continue;
            }
            let rel = Vec3 {
                x: m.offset.x - leader_offset.x,
                y: m.offset.y - leader_offset.y,
                z: m.offset.z - leader_offset.z,
            };
            let mut follower_pts = Vec::with_capacity(leader_route.len());
            let mut prev = leader_start;
            let last = leader_route.len().saturating_sub(1);
            for (i, &pt) in leader_route.iter().enumerate() {
                let leg_dir = if is_a1 {
                    (Fixed::ZERO, Fixed::ONE)
                } else {
                    unit_vec_xz(pt.x - prev.x, pt.z - prev.z)
                        .unwrap_or((Fixed::ZERO, Fixed::ONE))
                };
                let rot = rotate_offset(rel, leg_dir);
                let shifted = Vec3 {
                    x: pt.x + rot.x,
                    y: pt.y + rot.y,
                    z: pt.z + rot.z,
                };
                // ADR 0011 G5, the solids rule: a point on the way into a solid is left out too.
                let into_solid = |p: Vec3| {
                    i != last && lanes.as_ref().zip(self.units.get(m.entity)).is_some_and(|(l, u)| l.keeps_out(self.economy.collision_dock_of(m.entity), m.entity, self.body_radius(u.def), p, pt))
                };
                if let Some(k) = &keep_out && i != last {
                    if !k.keeps_out(shifted, pt, cloaked) {
                        let hull = self.units.get(m.entity).map_or(Fixed::ZERO, |u| self.full_radius(u.def));
                        let point = k.clear_black_holes(shifted, pt, hull);
                        if !into_solid(point) {
                            follower_pts.push(point);
                        }
                    }
                } else if !into_solid(shifted) {
                    follower_pts.push(shifted);
                }
                prev = pt;
            }
            out.push((m.entity, follower_pts));
        }
        out
    }
}
