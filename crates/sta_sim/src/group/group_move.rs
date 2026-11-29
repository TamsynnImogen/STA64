//! Group move, the second move mode (SIM-79, ADR 0011 G4, G5; Armada II family).
//!
//! In `MoveMode::Group`, when the order is given the leader's route is captured
//! as a list of points; each follower's route is those points shifted by its
//! slot offset rotated into each leg's direction, stored in its waypoints so its
//! own planning only connects consecutive points.
//!
//! Evidence: read from the executable, static, not measured (TOOL-26).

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
        let leader_route = self.capture_leader_route(leader, leader_dest, max_body, wants_warp);
        let leader_offset = members
            .iter()
            .find(|m| m.entity == leader)
            .map_or(Vec3::ZERO, |m| m.offset);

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
            for &pt in &leader_route {
                let leg_dir = if is_a1 {
                    (Fixed::ZERO, Fixed::ONE)
                } else {
                    unit_vec_xz(pt.x - prev.x, pt.z - prev.z)
                        .unwrap_or((Fixed::ZERO, Fixed::ONE))
                };
                let rot = rotate_offset(rel, leg_dir);
                follower_pts.push(Vec3 {
                    x: pt.x + rot.x,
                    y: pt.y + rot.y,
                    z: pt.z + rot.z,
                });
                prev = pt;
            }
            out.push((m.entity, follower_pts));
        }
        out
    }
}
