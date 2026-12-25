//! Formation move and the group's route (SIM-77, ADR 0011 G5, G6, G8, G10;
//! Armada II family).
//!
//! A follower steers at the leader's aim point plus its slot offset, or at the leader's position
//! plus the offset while the leader has no move order. The offset is rotated by the leader's
//! facing, taken each tick, so the slots turn rigidly with the leader and outer slots swing wide;
//! the final point is the leader's last waypoint plus the rotated offset. Armada I does not rotate
//! it (`crate::group::a1`). The Armada II family has a rule for a follower whose slot lies behind
//! it (it does not steer for the slot) that was read only in part and is not implemented.
//!
//! Evidence: read from the executable, static, not measured (TOOL-26); the
//! leader's grid-radius choice (largest body radius in the group) is STA64's,
//! as is keeping followers out of hazard nebulae (#1543): while the leader flies
//! a planner's aim point (on its way round something), a slot point in the area
//! planned round a hazard nebula that aim point is not in is the aim point
//! instead; and a follower whose leg to its slot point passes a hazard nebula
//! its slot is not in plans that leg. On the leader's last leg slots stay where
//! they are: a destination slot in a nebula is flown into, as stock Armada I's
//! group move does (measured; the formation move near a nebula is not). A follower whose slot
//! lane meets a solid the leader is clear of files in behind the leader instead (ADR 0011 G5, the solids rule; `crate::group::solids`).

use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, TICK_HZ, Vec3};

use crate::Sim;
use crate::command::MoveMode;
use crate::group::a1::is_a1_profile;
use crate::group::solids::{Lanes, Lead, Slot};
use crate::group::{FollowerState, dist_sq_xz, rotate_offset};

/// Whether `db` runs in-transit formation following (Armada II family,
/// Native, and Armada I under SIM-80 with G6 as STA64's own).
pub(crate) fn is_formation_move_profile(_db: Option<&ContentDb>) -> bool {
    true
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
    /// If `id` is the leader of an active group, in either move mode (in Armada I only in
    /// `MoveMode::Formation`: its group moves have no file, G5), under the
    /// Armada II family rules, return the largest body radius across its
    /// members so the leader plans on a grid every member can fly (ADR 0011 G5;
    /// STA64's grid choice).
    pub(crate) fn group_max_body_radius(&self, id: EntityId) -> Option<Fixed> {
        if !is_formation_move_profile(self.content.as_deref()) {
            return None;
        }
        let g = self.groups.of_entity(id)?;
        if g.leader != id || (g.mode != MoveMode::Formation && is_a1_profile(self.content.as_deref())) {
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

    /// Apply `solo_target` for followers already in G6 solo-plan mode before
    /// `nav::route_orders` runs, so the planner routes them to their held slot
    /// target while skipping followers still steering in formation.
    pub(crate) fn apply_formation_solo_targets(&mut self) {
        if self.groups.is_empty() || !is_formation_move_profile(self.content.as_deref()) {
            return;
        }
        for g in &self.groups.groups {
            if g.mode != MoveMode::Formation {
                continue;
            }
            for m in &g.members {
                if m.entity != g.leader
                    && let Some(solo) = m.state.solo_target
                    && let Some(u) = self.units.get_mut(m.entity)
                {
                    u.target = Some(solo);
                }
            }
        }
    }

    /// Update G6 stuck-follower watches against the leader's live slot point
    /// (after `nav::route_orders` has set the leader's aim point, or using the
    /// leader's position when idle) and steer every `MoveMode::Formation`
    /// follower. Runs after `nav::route_orders` and before `avoid::steer_around`.
    /// Returns the slot points the planner replaced with aim points this tick, to put back
    /// after kinematics (`wells`: this tick's warp-suppression fields; `routed`: the real
    /// targets `nav::route_orders` replaced this tick; `obstacles`: this tick's collision
    /// solids, for ADR 0011 G5's solids rule).
    pub(crate) fn update_and_steer_formation_followers(&mut self, wells: &crate::movement::gravity::GravityWells, routed: &[(EntityId, Vec3)], obstacles: &[crate::avoid::Obstacle]) -> Vec<(EntityId, Vec3)> {
        self.nav.formation_trail.clear();
        if self.groups.is_empty() || !is_formation_move_profile(self.content.as_deref()) {
            return Vec::new();
        }
        let keep_out = self.formation_keep_out();
        // ADR 0011 G5, the solids rule (`crate::group::solids`): only while a formation group's
        // leader has somewhere to go. Bodies and berths are looked up before the groups are
        // borrowed for writing.
        let moving = |g: &crate::group::Group| g.mode == MoveMode::Formation && self.units.get(g.leader).is_some_and(|u| u.target.is_some());
        let lanes = self.groups.groups.iter().any(moving).then(|| Lanes::new(obstacles)).flatten();
        let mut bodies: Vec<(EntityId, Fixed, Option<EntityId>)> = Vec::new();
        if lanes.is_some() {
            for g in self.groups.groups.iter().filter(|g| moving(g)) {
                for m in &g.members {
                    if let Some(u) = self.units.get(m.entity) {
                        bodies.push((m.entity, self.body_radius(u.def), self.economy.collision_dock_of(m.entity)));
                    }
                }
            }
            bodies.sort_unstable_by_key(|b| b.0);
        }
        let body_of = |id: EntityId| bodies.binary_search_by_key(&id, |b| b.0).map_or((Fixed::ZERO, None), |i| (bodies[i].1, bodies[i].2));
        let mut trail = Vec::new();
        // `avoidanceClass` follow branch (Armada II family; `crate::avoid::goal`).
        let goal_rule = self.follower_obstacles();
        let gates = if goal_rule.is_some() { self.paired_gates() } else { Vec::new() };
        let leaders_idle: Vec<bool> = self.groups.groups.iter().map(|g| self.leader_idle(g.leader)).collect();
        // A group routed cloaked keeps its slots out of the nebulae that switch cloaks off too.
        let cloaked: Vec<bool> = self.groups.groups.iter().map(|g| keep_out.is_some() && self.any_cloaked(g.members.iter().map(|m| m.entity))).collect();
        let mut steered = Vec::new();
        // The followers short of a slot that no longer moves, for the stuck-order watch.
        let mut waiting = Vec::new();
        let rules = self.group_rules();
        let content = self.content.as_deref();
        let is_a1 = is_a1_profile(content);
        let far_limit = rules.stuck_far_seconds.saturating_mul(TICK_HZ).max(1);
        let near_limit = rules.stuck_near_seconds.saturating_mul(TICK_HZ).max(1);
        let arrive_floor = crate::kinematics::arrive_distance();

        for ((g, &leader_idle), &cloaked) in self.groups.groups.iter_mut().zip(&leaders_idle).zip(&cloaked) {
            if g.mode != MoveMode::Formation {
                continue;
            }
            let Some(leader) = self.units.get(g.leader) else {
                continue;
            };
            let leader_anchor = leader.target.unwrap_or(leader.pos);
            let leader_heading = if is_a1 {
                (Fixed::ZERO, Fixed::ONE)
            } else {
                leader.heading
            };
            let leader_offset = g.leader_member().offset;
            let leader_routed = routed.iter().any(|(id, _)| *id == g.leader);
            let in_transit = keep_out.is_some() && leader_routed;
            let leader_moving = leader.target.is_some();
            let lead = Lead {
                id: g.leader,
                pos: leader.pos,
                exempt: match &lanes {
                    Some(lanes) if leader_moving => lanes.exempt(leader.pos, body_of(g.leader).1),
                    _ => Vec::new(),
                },
                anchor: leader_anchor,
                last_leg: !leader_routed,
            };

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
                let slot_point = if let Some(k) = &keep_out && in_transit {
                    let hull = content.and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.radius);
                    let point = if k.keeps_out(slot_point, leader_anchor, cloaked) { leader_anchor } else { slot_point };
                    k.clear_black_holes(point, leader_anchor, hull)
                } else {
                    slot_point
                };
                // ADR 0011 G5, the solids rule: file in behind the leader while the slot is blocked.
                let slot_point = match lanes.as_ref().filter(|_| leader_moving && m.state.solo_target.is_none()) {
                    Some(lanes) => {
                        let (body, dock) = body_of(m.entity);
                        let slot = Slot {
                            follower: m.entity,
                            pos: u.pos,
                            dock,
                            body,
                            lead: u.stats.path_lead.max(arrive_floor),
                            offset: rot,
                            point: slot_point,
                        };
                        match lanes.follow(&lead, &slot) {
                            Some((aim, t)) => {
                                trail.push(t);
                                aim
                            }
                            None => slot_point,
                        }
                    }
                    None => slot_point,
                };
                // The follow branch, for a follower steering at its slot (a solo follower's
                // point takes the plain-move rule in `crate::avoid::goal`).
                let slot_point = match &goal_rule {
                    // On a gate the follower is bound for that gate like its leader: the slot stays.
                    Some((db, obstacles)) if m.state.solo_target.is_none() && !crate::wormholes::enters_gate_at(&gates, slot_point, u.owner) => {
                        match crate::avoid::goal::follower_slot(db, obstacles, u, g.id, slot_point, leader_idle) {
                            Some(point) => point,
                            // Held: no new steering, the target it had stays.
                            None => {
                                waiting.push(m.entity);
                                continue;
                            }
                        }
                    }
                    _ => slot_point,
                };
                // A place beyond the map's limits is moved onto the map before the follower steers at it
                // (read from the executable, static, Armada II).
                let slot_point = self.confinement.active_volume(u).map_or(slot_point, |v| v.check(slot_point, true).position);
                let dist = flat_dist_xz(u.pos, slot_point);
                let arrive = u.stats.too_close_to_turn.max(arrive_floor);

                // INTERIM (STA64's own G6 return rule): rejoin formation
                // following once back within `stuck_near_distance` of the live
                // slot point or upon reaching the planned solo point.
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

                if m.state.solo_target.is_none()
                    && let Some(u) = self.units.get_mut(m.entity)
                {
                    u.target = Some(slot_point);
                    steered.push(m.entity);
                    if leader_idle {
                        waiting.push(m.entity);
                    }
                }
            }
        }
        if !waiting.is_empty() {
            self.watch_waiting_followers(&waiting, self.planner_cell());
        }
        trail.sort_unstable_by_key(|t| t.follower);
        let filing = !trail.is_empty();
        self.nav.formation_trail = trail;
        if keep_out.is_none() && !is_a1 && !filing {
            return Vec::new();
        }
        steered.sort_unstable();
        self.route_formation_followers(wells, &steered)
    }
}
