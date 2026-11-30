//! Armada I group movement rules (SIM-80, ADR 0011 G2, G3, G6, G7, G8).
//!
//! Evidence: read from the executable, static, partly inferred (which member
//! leads), not measured (TOOL-27); G6 stuck-follower fallback applies as
//! STA64's own.

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::command::MoveMode;
use crate::group::formation_move::flat_dist_xz;
use crate::group::{FollowerState, Group, Member, ceil_sqrt, dist_sq_xz};
use crate::world::Entities;

/// Whether `db` selects the Armada I classic profile.
pub(crate) fn is_a1_profile(db: Option<&ContentDb>) -> bool {
    db.is_some_and(|d| d.profile() == Profile::Sta1Classic)
}

/// Assign Armada I square-grid slots (`ceil(sqrt(n))` cells a side,
/// `FORMATION_SPACING` apart, aligned to the map axes, each cell to the
/// nearest remaining craft) and elect the slowest member as leader (G2, G3, G8).
pub(crate) fn assign_a1_slots(
    sim: &Sim,
    member_ids: &[EntityId],
    centroid: Vec3,
    spacing: Fixed,
) -> (Vec<Member>, EntityId) {
    let n = member_ids.len();
    let side = ceil_sqrt(n).max(1) as usize;
    let two = Fixed::from_int(2);
    let half_side = Fixed::from_int(side as i32 - 1) / two;

    let mut remaining: Vec<(EntityId, Vec3, Fixed)> = member_ids
        .iter()
        .map(|&id| {
            let (pos, spd) = sim
                .unit(id)
                .map_or((Vec3::ZERO, Fixed::ZERO), |u| (u.pos, u.stats.max_speed));
            (id, pos, spd)
        })
        .collect();

    let mut assigned = Vec::with_capacity(n);
    for idx in 0..n {
        let row = idx / side;
        let col = idx % side;
        let offset = Vec3 {
            x: (Fixed::from_int(col as i32) - half_side) * spacing,
            y: Fixed::ZERO,
            z: (half_side - Fixed::from_int(row as i32)) * spacing,
        };
        let cell_world = Vec3 {
            x: centroid.x + offset.x,
            y: centroid.y + offset.y,
            z: centroid.z + offset.z,
        };
        let pick = remaining
            .iter()
            .enumerate()
            .min_by_key(|(_, (id, pos, _))| (dist_sq_xz(*pos, cell_world), *id))
            .map(|(i, _)| i)
            .expect("remaining is non-empty");
        let (entity, _, _) = remaining.remove(pick);
        assigned.push(Member {
            entity,
            slot: idx as u16,
            rank: idx as i32,
            offset,
            state: FollowerState::default(),
        });
    }

    // G2 (Armada I, partly inferred): the slowest member leads (tie-break: EntityId).
    let leader = assigned
        .iter()
        .min_by_key(|m| {
            let spd = sim
                .unit(m.entity)
                .map_or(Fixed::ZERO, |u| u.stats.max_speed);
            (spd, m.entity)
        })
        .expect("cluster has at least one member")
        .entity;
    assigned.sort_by_key(|m| m.entity);
    (assigned, leader)
}

/// Re-elect the slowest remaining member as leader on leader loss under
/// Armada I (G2, G9).
pub(crate) fn elect_a1_leader(g: &mut Group, units: &Entities) {
    if let Some(best) = g.members.iter().min_by_key(|m| {
        let spd = units
            .get(m.entity)
            .map_or(Fixed::ZERO, |u| u.stats.max_speed);
        (spd, m.entity)
    }) {
        g.leader = best.entity;
    }
    let leader = g.leader;
    if let Some(m) = g.members.iter_mut().find(|m| m.entity == leader) {
        m.state = FollowerState::default();
    }
}

impl Sim {
    /// Armada I pace caps (ADR 0011 G7):
    /// - Leader's speed × `FORMATION_LEADER_SLOWDOWN` only while a follower is
    ///   in a formation move (`MoveMode::Formation` with > 1 member).
    /// - A follower nearer its target than the leader is to its aim point is
    ///   capped at the leader's speed; otherwise uncapped.
    /// - In `MoveMode::Group`, neither leader nor followers are capped.
    pub(crate) fn a1_group_pace_caps(
        &self,
        nebula_caps: &[(EntityId, (Fixed, Fixed))],
    ) -> Vec<(EntityId, crate::group::pace::PaceCap)> {
        if self.groups.is_empty() {
            return Vec::new();
        }
        let rules = self.group_rules();
        let slowdown = rules.leader_slowdown.max(Fixed::ZERO);
        let mut out = Vec::new();

        for g in &self.groups.groups {
            if g.mode != MoveMode::Formation || g.members.len() < 2 {
                continue;
            }
            let Some(leader_u) = self.units.get(g.leader) else {
                continue;
            };
            let leader_cap = (leader_u.stats.max_speed * slowdown).max(Fixed::ZERO);
            let leader_neb = nebula_caps
                .binary_search_by_key(&g.leader, |c| c.0)
                .ok()
                .map_or(Fixed::from_bits(i64::MAX), |i| nebula_caps[i].1.0);
            let leader_speed = leader_u.stats.max_speed.min(leader_neb).min(leader_cap);
            out.push((g.leader, crate::group::pace::PaceCap { impulse: Some(leader_cap), warp: None }));

            let leader_dist = flat_dist_xz(leader_u.pos, leader_u.target.unwrap_or(leader_u.pos));
            for m in &g.members {
                if m.entity == g.leader || m.state.solo_target.is_some() {
                    continue;
                }
                let Some(u) = self.units.get(m.entity) else {
                    continue;
                };
                let follower_dist = flat_dist_xz(u.pos, u.target.unwrap_or(u.pos));
                if follower_dist < leader_dist {
                    out.push((m.entity, crate::group::pace::PaceCap { impulse: Some(leader_speed), warp: None }));
                }
            }
        }
        out.sort_by_key(|(id, _)| *id);
        out
    }
}
