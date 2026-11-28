//! Formation move and the group's route (SIM-77, ADR 0011 G5, G6, G8, G10;
//! Armada II family).
//!
//! Evidence: read from the executable, static, not measured (TOOL-26); the
//! leader's grid-radius choice (largest body radius in the group) is STA64's.

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, TICK_HZ, Vec3};

use crate::Sim;
use crate::command::MoveMode;
use crate::group::{FollowerState, dist_sq_xz, rotate_offset};

/// Whether `db` uses the Armada II family formation-move rules (Armada I has
/// its own rules in SIM-80).
pub(crate) fn is_formation_move_profile(db: Option<&ContentDb>) -> bool {
    db.is_none_or(|d| d.profile() != Profile::Sta1Classic)
}

/// Exact horizontal XZ distance between `a` and `b`, overflow-free on large maps.
pub(crate) fn flat_dist_xz(a: Vec3, b: Vec3) -> Fixed {
    let bits = dist_sq_xz(a, b).isqrt().min(i64::MAX as u128) as i64;
    Fixed::from_bits(bits)
}

/// Whether `a` and `b` are within `r` (XZ), exact and overflow-free.
pub(crate) fn within_xz(a: Vec3, b: Vec3, r: Fixed) -> bool {
    if r < Fixed::ZERO {
        return false;
    }
    let rb = r.to_bits() as u128;
    dist_sq_xz(a, b) <= rb.saturating_mul(rb)
}

impl Sim {
    /// If `id` is the leader of an active `MoveMode::Formation` group under the
    /// Armada II family rules, return the largest body radius across its
    /// members so the leader plans on a grid every member can fly (ADR 0011 G5;
    /// STA64's grid choice).
    pub(crate) fn group_max_body_radius(&self, id: EntityId) -> Option<Fixed> {
        if !is_formation_move_profile(self.content.as_deref()) {
            return None;
        }
        let g = self.groups.of_entity(id)?;
        if g.mode != MoveMode::Formation || g.leader != id {
            return None;
        }
        Some(
            g.members
                .iter()
                .filter_map(|m| self.units.get(m.entity))
                .map(|u| self.body_radius(u.def))
                .fold(Fixed::ZERO, Fixed::max),
        )
    }

    /// True when `id` is a follower in an active `MoveMode::Formation` group
    /// currently steering directly at its slot point (not in G6 solo-plan
    /// mode), so `nav::route_orders` leaves planning to the leader (G5).
    pub(crate) fn is_formation_follower_following(&self, id: EntityId) -> bool {
        if !is_formation_move_profile(self.content.as_deref()) {
            return false;
        }
        let Some(g) = self.groups.of_entity(id) else {
            return false;
        };
        g.mode == MoveMode::Formation
            && g.leader != id
            && g.member(id).is_some_and(|m| m.state.solo_target.is_none())
    }

    /// Update G6 stuck-follower watches before `nav::route_orders` runs, and
    /// apply `solo_target` to any follower currently planning for itself.
    pub(crate) fn update_formation_watches(&mut self) {
        if self.groups.is_empty() || !is_formation_move_profile(self.content.as_deref()) {
            return;
        }
        let rules = self.group_rules();
        let far_limit = rules.stuck_far_seconds.saturating_mul(TICK_HZ).max(1);
        let near_limit = rules.stuck_near_seconds.saturating_mul(TICK_HZ).max(1);
        let arrive_floor = crate::kinematics::arrive_distance();

        for g in &mut self.groups.groups {
            if g.mode != MoveMode::Formation {
                continue;
            }
            let Some(leader) = self.units.get(g.leader) else {
                continue;
            };
            let leader_anchor = leader.target.unwrap_or(leader.pos);
            let leader_heading = leader.heading;
            let leader_offset = g.leader_member().offset;

            for m in &mut g.members {
                if m.entity == g.leader {
                    continue;
                }
                let Some(u) = self.units.get(m.entity) else {
                    continue;
                };
                let rel = Vec3 {
                    x: m.offset.x - leader_offset.x,
                    y: m.offset.y - leader_offset.y,
                    z: m.offset.z - leader_offset.z,
                };
                let rot = rotate_offset(rel, leader_heading);
                let slot_point = Vec3 {
                    x: leader_anchor.x + rot.x,
                    y: leader_anchor.y + rot.y,
                    z: leader_anchor.z + rot.z,
                };
                let dist = flat_dist_xz(u.pos, slot_point);
                let arrive = u.stats.too_close_to_turn.max(arrive_floor);

                if let Some(planned) = m.state.solo_target {
                    if dist <= rules.stuck_near_distance || flat_dist_xz(u.pos, planned) <= arrive {
                        m.state = FollowerState::default();
                    } else if flat_dist_xz(planned, slot_point) > rules.replan_distance {
                        m.state.solo_target = Some(slot_point);
                    }
                }

                if m.state.solo_target.is_none() {
                    if dist > rules.stuck_far_distance {
                        if m.state.far_ticks == 0 || m.state.far_dist - dist >= rules.stuck_far_progress {
                            m.state.far_ticks = 1;
                            m.state.far_dist = dist;
                        } else {
                            m.state.far_ticks = m.state.far_ticks.saturating_add(1);
                        }
                    } else {
                        m.state.far_ticks = 0;
                        m.state.far_dist = Fixed::ZERO;
                    }

                    if dist > rules.stuck_near_distance {
                        if m.state.near_ticks == 0 || dist < m.state.near_dist {
                            m.state.near_ticks = 1;
                            m.state.near_dist = dist;
                        } else {
                            m.state.near_ticks = m.state.near_ticks.saturating_add(1);
                        }
                    } else {
                        m.state.near_ticks = 0;
                        m.state.near_dist = Fixed::ZERO;
                    }

                    if m.state.far_ticks >= far_limit || m.state.near_ticks >= near_limit {
                        m.state = FollowerState {
                            solo_target: Some(slot_point),
                            ..FollowerState::default()
                        };
                    }
                }

                if let Some(solo) = m.state.solo_target
                    && let Some(u) = self.units.get_mut(m.entity)
                {
                    u.target = Some(solo);
                }
            }
        }
    }

    /// Steer every `MoveMode::Formation` follower (not in G6 solo-plan mode)
    /// toward the leader's aim point (or position when the leader has no move
    /// order) plus its slot offset rotated by the leader's heading (G5, G8).
    /// Runs after `nav::route_orders` and before `avoid::steer_around`.
    pub(crate) fn steer_formation_followers(&mut self) {
        if self.groups.is_empty() || !is_formation_move_profile(self.content.as_deref()) {
            return;
        }
        for g in &self.groups.groups {
            if g.mode != MoveMode::Formation {
                continue;
            }
            let Some(leader) = self.units.get(g.leader) else {
                continue;
            };
            let leader_anchor = leader.target.unwrap_or(leader.pos);
            let leader_heading = leader.heading;
            let leader_offset = g.leader_member().offset;

            for m in &g.members {
                if m.entity == g.leader || m.state.solo_target.is_some() {
                    continue;
                }
                let rel = Vec3 {
                    x: m.offset.x - leader_offset.x,
                    y: m.offset.y - leader_offset.y,
                    z: m.offset.z - leader_offset.z,
                };
                let rot = rotate_offset(rel, leader_heading);
                let slot_point = Vec3 {
                    x: leader_anchor.x + rot.x,
                    y: leader_anchor.y + rot.y,
                    z: leader_anchor.z + rot.z,
                };
                if let Some(u) = self.units.get_mut(m.entity) {
                    u.target = Some(slot_point);
                }
            }
        }
    }
}
