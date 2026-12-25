//! Armada I group movement rules (SIM-80, ADR 0011 G2, G3, G6, G7, G8).
//!
//! The formation is a square grid of `ceil(sqrt(n))` cells a side, `FORMATION_SPACING` apart and
//! aligned to the map axes; there are no formation kinds. Offsets are not rotated: that is
//! `FORMATIONS_RELATIVE_TO_SHIP = 0`, the stock value. What the value 1 does is not established,
//! so it is logged once and flown as 0. There is no group minimum speed, because the slowest
//! craft leads.
//!
//! Evidence: read from the executable, static; not measured (TOOL-27). No fallback for a follower
//! that cannot hold its slot was found (weak evidence), so the G6 stuck-follower fallback is
//! STA64's own.

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::command::MoveMode;
use crate::group::pace::PaceCap;
use crate::group::{Cluster, FollowerState, Group, Member, ceil_sqrt, dist_sq_xz};
use crate::world::Entities;

/// Whether `db` selects the Armada I classic profile.
pub(crate) fn is_a1_profile(db: Option<&ContentDb>) -> bool {
    db.is_some_and(|d| d.profile() == Profile::Sta1Classic)
}

pub(super) fn dist_sq_xyz(a: Vec3, b: Vec3) -> u128 {
    let dy = u128::from(a.y.to_bits().abs_diff(b.y.to_bits()));
    dist_sq_xz(a, b).saturating_add(dy * dy)
}

/// Armada I places the first cluster at the click. Later clusters advance to
/// the right of the mean bearing by the previous cluster's grid width.
pub(super) fn cluster_destinations(sim: &Sim, clusters: &[Cluster], ids: &[EntityId], to: Vec3, spacing: Fixed) -> Vec<Vec3> {
    let mut next = Vec3 { y: flight_middle(sim), ..to };
    let mean = ids.iter().filter_map(|&id| sim.unit(id))
        .map(|u| crate::kinematics::atan2(to.z - u.pos.z, to.x - u.pos.x))
        .fold(Fixed::ZERO, |sum, angle| sum + angle) / Fixed::from_int(ids.len() as i32);
    let (cos, sin) = crate::kinematics::rotate_by((Fixed::ONE, Fixed::ZERO), mean);
    clusters.iter().map(|cluster| {
        let here = next;
        let width = spacing * Fixed::from_int(ceil_sqrt(cluster.members.len()));
        next.x = next.x + sin * width;
        next.z = next.z - cos * width;
        here
    }).collect()
}

fn flight_middle(sim: &Sim) -> Fixed {
    let area = sim.content.as_deref().map_or_else(sta_content::A1CombatArea::default, |db| db.rules().a1_combat_area());
    (area.floor + area.ceiling) / Fixed::from_int(2)
}

/// Place the square grid at the group's minimum X and Z to pick the nearest
/// remaining craft in 3D. The clicked cell is `side / 2` along each axis
/// (read from the executable, static).
pub(super) fn assign_a1_slots(sim: &Sim, member_ids: &[EntityId], spacing: Fixed) -> (Vec<Member>, EntityId) {
    let n = member_ids.len();
    let side = ceil_sqrt(n).max(1) as usize;
    let middle = Fixed::from_int((side / 2) as i32);

    let mut remaining: Vec<(EntityId, Vec3)> = member_ids
        .iter()
        .map(|&id| (id, sim.unit(id).map_or(Vec3::ZERO, |u| u.pos)))
        .collect();
    let min_x = remaining.iter().map(|&(_, pos)| pos.x).min().unwrap_or_default();
    let min_z = remaining.iter().map(|&(_, pos)| pos.z).min().unwrap_or_default();
    let y = flight_middle(sim);

    let mut assigned = Vec::with_capacity(n);
    for idx in 0..n {
        let row = idx / side;
        let col = idx % side;
        let x = Fixed::from_int(col as i32);
        let z = Fixed::from_int((side - row - 1) as i32);
        let offset = Vec3 { x: (x - middle) * spacing, y: Fixed::ZERO, z: (z - middle) * spacing };
        let cell_world = Vec3 { x: min_x + x * spacing, y, z: min_z + z * spacing };
        let pick = remaining
            .iter()
            .enumerate()
            .min_by_key(|(_, (id, pos))| (dist_sq_xyz(*pos, cell_world), *id))
            .map(|(i, _)| i)
            .expect("remaining is non-empty");
        let (entity, _) = remaining.remove(pick);
        assigned.push(Member {
            entity,
            slot: idx as u16,
            rank: idx as i32,
            offset,
            state: FollowerState::default(),
        });
    }

    let leader = choose_leader(&assigned, &sim.units, sim.content.as_deref())
        .expect("cluster has at least one member");
    assigned.sort_by_key(|m| m.entity);
    (assigned, leader)
}

/// The lowest class warp speed leads. Transient speed changes leave this
/// ordering intact (read from the executable, static).
fn choose_leader(members: &[Member], units: &Entities, db: Option<&ContentDb>) -> Option<EntityId> {
    members.iter().min_by_key(|m| {
        let speed = units.get(m.entity)
            .and_then(|u| db.and_then(|db| db.unit(u.def)))
            .map_or(Fixed::ZERO, |d| d.movement.warp_speed);
        (speed, m.entity)
    }).map(|m| m.entity)
}

/// Re-elect a leader from the surviving members of an Armada I group.
pub(super) fn elect_a1_leader(g: &mut Group, units: &Entities, db: &ContentDb) {
    if let Some(best) = choose_leader(&g.members, units, Some(db)) {
        g.leader = best;
    }
    let leader = g.leader;
    if let Some(m) = g.members.iter_mut().find(|m| m.entity == leader) {
        m.state = FollowerState::default();
    }
}

impl Sim {
    /// Armada I pace caps (ADR 0011 G7):
    /// The leader's throttle authority is multiplied by `FORMATION_LEADER_SLOWDOWN`.
    /// A follower at least as close to its current aim point in XYZ as the leader
    /// is to its aim point takes the leader's current speed as a ceiling.
    pub(super) fn a1_group_pace_caps(&self, nebula_caps: &[(EntityId, (Fixed, Fixed))]) -> Vec<(EntityId, PaceCap)> {
        let slowdown = self.group_rules().leader_slowdown;
        let legacy = self.content.as_deref().is_some_and(|db| db.rules().legacy_a1_movement());
        let distance = if legacy { dist_sq_xz } else { dist_sq_xyz };
        let mut out = Vec::new();

        for g in &self.groups.groups {
            if g.mode != MoveMode::Formation || g.members.len() < 2 {
                continue;
            }
            let Some(leader_u) = self.units.get(g.leader) else {
                continue;
            };
            let leader_speed = if legacy {
                let impulse = leader_u.stats.max_speed * slowdown;
                out.push((g.leader, PaceCap::MaxSpeeds { impulse: Some(impulse), warp: None }));
                let nebula = nebula_caps.binary_search_by_key(&g.leader, |c| c.0).ok().map_or(impulse, |i| nebula_caps[i].1.0);
                leader_u.stats.max_speed.min(impulse).min(nebula)
            } else {
                out.push((g.leader, PaceCap::A1LeaderThrottle(slowdown)));
                leader_u.speed
            };

            let leader_dist = distance(leader_u.pos, leader_u.target.unwrap_or(leader_u.pos));
            for m in &g.members {
                if m.entity == g.leader || m.state.solo_target.is_some() {
                    continue;
                }
                let Some(u) = self.units.get(m.entity) else {
                    continue;
                };
                let follower_dist = distance(u.pos, u.target.unwrap_or(u.pos));
                if legacy && follower_dist < leader_dist {
                    out.push((m.entity, PaceCap::MaxSpeeds { impulse: Some(leader_speed), warp: None }));
                } else if !legacy && follower_dist <= leader_dist {
                    out.push((m.entity, PaceCap::A1FollowerSpeed(leader_speed)));
                }
            }
        }
        out.sort_by_key(|(id, _)| *id);
        out
    }
}
