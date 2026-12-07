//! Group pace rules (SIM-78, ADR 0011 G7; Armada II family).
//!
//! Evidence: read from the executable, static; `FORMATION_LEADER_SLOWDOWN` read
//! from data (CON-59); not measured (TOOL-26).

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::command::MoveMode;
use crate::group::a1::is_a1_profile;
use crate::group::formation_move::is_formation_move_profile;
use crate::group::rotate_offset;

/// Per-member cruise and warp speed caps computed by [`Sim::group_pace_caps`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaceCap {
    A1LeaderThrottle(Fixed),
    A1FollowerSpeed(Fixed),
    MaxSpeeds { impulse: Option<Fixed>, warp: Option<Fixed> },
}

impl Sim {
    fn is_group_member_warping(&self, u: &crate::Entity) -> bool {
        (self.warp_allowed() && self.scripted.is_warp(u.id) && u.stats.warp_speed > u.stats.max_speed)
            || self.approach_warp.contains(u.id)
    }

    /// Per-member cruise and warp speed caps `(EntityId, PaceCap)` for active
    /// movement groups under the Armada II family rules (ADR 0011 G7),
    /// ascending by `EntityId` (Armada I delegates to
    /// [`Sim::a1_group_pace_caps`]).
    ///
    /// - In both move modes, the leader is capped at
    ///   `group.min_cruise_speed * rules.leader_slowdown` (or
    ///   `group.min_warp_speed * rules.leader_slowdown` when warping).
    /// - Warp-capable members on a `MoveWarp` order are not impulse-capped so
    ///   they can all accelerate past `0.9 * max_speed` and enter warp
    ///   together.
    /// - In `MoveMode::Formation`, a follower behind its live slot is uncapped
    ///   and catches up at its own speed; one level with or ahead of its slot
    ///   (not in G6 solo-plan mode) is capped at `leader_speed * (0.8 * f + 0.2)`,
    ///   where `f` falls linearly from `1` at the slot to `0` one leader lead
    ///   (`path_lead.max(arrive_distance)`) ahead of it.
    /// - In `MoveMode::Group`, followers are not paced (inferred).
    pub(crate) fn group_pace_caps(
        &self,
        nebula_caps: &[(EntityId, (Fixed, Fixed))],
    ) -> Vec<(EntityId, PaceCap)> {
        if self.groups.is_empty() || !is_formation_move_profile(self.content.as_deref()) {
            return Vec::new();
        }
        if is_a1_profile(self.content.as_deref()) {
            return self.a1_group_pace_caps(nebula_caps);
        }
        let rules = self.group_rules();
        let slowdown = rules.leader_slowdown.max(Fixed::ZERO);
        let arrive_floor = crate::kinematics::arrive_distance();
        let scale_8 = Fixed::from_f64(0.8);
        let floor_2 = Fixed::from_f64(0.2);
        let mut out = Vec::new();

        for g in &self.groups.groups {
            let Some(leader_u) = self.units.get(g.leader) else {
                continue;
            };
            let group_cap = (g.min_cruise_speed * slowdown).max(Fixed::ZERO);
            let warp_group_cap = (g.min_warp_speed * slowdown).max(Fixed::ZERO);
            let leader_neb = nebula_caps
                .binary_search_by_key(&g.leader, |c| c.0)
                .ok()
                .map_or((Fixed::from_bits(i64::MAX), Fixed::from_bits(i64::MAX)), |i| nebula_caps[i].1);
            let leader_speed = leader_u.stats.max_speed.min(leader_neb.0).min(group_cap);
            let leader_warp_speed = leader_u.stats.warp_speed.min(leader_neb.1).min(warp_group_cap);
            let leader_warping = self.is_group_member_warping(leader_u);
            let leader_impulse = (!leader_warping).then_some(group_cap);
            let leader_warp = (leader_warping && g.min_warp_speed > Fixed::ZERO).then_some(warp_group_cap);
            if leader_impulse.is_some() || leader_warp.is_some() {
                out.push((g.leader, PaceCap::MaxSpeeds { impulse: leader_impulse, warp: leader_warp }));
            }

            if g.mode != MoveMode::Formation {
                continue;
            }
            let lead = leader_u.stats.path_lead.max(arrive_floor);
            let leader_offset = g.leader_member().offset;
            let fwd = leader_u.heading;

            for m in &g.members {
                if m.entity == g.leader || m.state.solo_target.is_some() {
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
                let rot = rotate_offset(rel, fwd);
                let slot_now = Vec3 {
                    x: leader_u.pos.x + rot.x,
                    y: leader_u.pos.y + rot.y,
                    z: leader_u.pos.z + rot.z,
                };
                let dx = u.pos.x - slot_now.x;
                let dz = u.pos.z - slot_now.z;
                let ahead = dx * fwd.0 + dz * fwd.1;
                if ahead >= Fixed::ZERO {
                    let f = (Fixed::ONE - ahead / lead).max(Fixed::ZERO).min(Fixed::ONE);
                    let factor = scale_8 * f + floor_2;
                    let warping = self.is_group_member_warping(u);
                    let impulse = (!warping).then(|| (leader_speed * factor).max(Fixed::ZERO));
                    let in_warp = self.approach_warp.phase(u.id) == Some(crate::movement::approach::IN_WARP);
                    let warp = (warping && in_warp && g.min_warp_speed > Fixed::ZERO).then(|| {
                        let vi = u.stats.max_speed;
                        if leader_warp_speed > vi {
                            vi + (leader_warp_speed - vi) * factor
                        } else {
                            (leader_warp_speed * factor).max(Fixed::ZERO)
                        }
                    });
                    if impulse.is_some() || warp.is_some() {
                        out.push((m.entity, PaceCap::MaxSpeeds { impulse, warp }));
                    }
                }
            }
        }
        out.sort_by_key(|(id, _)| *id);
        out
    }
}
