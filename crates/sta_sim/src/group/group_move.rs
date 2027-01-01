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
//! clear of is left out the same way (ADR 0011 G5, the solids rule; `crate::group::solids`), and
//! a shifted leg that meets such a solid follows the leader's track past it, in file (not in
//! Armada I). On a warp move a shifted point on the way in a planet's field (`nav`, "Warp-suppression fields")
//! that the leader's point is clear of is left out too, and the follower flies the points of its shifted route
//! without leaving warp before each, as its leader flies its own (`Sim::steer_warp_moves`; STA64's own).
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
use crate::group::solids::{GroupRoutes, ShiftedLeg, Track};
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
    ) -> GroupRoutes {
        let is_a1 = is_a1_profile(self.content.as_deref());
        if !is_formation_move_profile(self.content.as_deref()) || members.len() < 2 {
            let routes = members
                .iter()
                .map(|m| (m.entity, vec![cluster_dest]))
                .collect();
            return GroupRoutes { routes, ..GroupRoutes::default() };
        }

        let leader_start = self.units.get(leader).map_or(cluster_dest, |u| u.pos);
        let max_body = members
            .iter()
            .filter_map(|m| self.units.get(m.entity))
            .map(|u| self.body_radius(u.def))
            .fold(Fixed::ZERO, Fixed::max);
        let wants_warp = self.scripted.is_warp(leader);
        // One route for the group: it keeps out of the nebulae that would end a member's cloak
        // or tow (`Sim::route_keeps`).
        let keeps = self.keeps_among(members.iter().map(|m| m.entity));
        // The group is recorded after its routes are made: its largest hull is taken here ([`Sim::warp_hull`]).
        let max_hull = members.iter().filter_map(|m| self.units.get(m.entity)).map(|u| self.class_radius(u.def)).fold(Fixed::ZERO, Fixed::max);
        let leader_route = self.capture_leader_route(leader, leader_dest, max_body, max_hull, wants_warp, keeps);
        let leader_offset = members
            .iter()
            .find(|m| m.entity == leader)
            .map_or(Vec3::ZERO, |m| m.offset);

        let keep_out = self.formation_keep_out();
        // On a warp move: the planets' fields as each member plans round them.
        let wells = if wants_warp { self.gravity_wells() } else { crate::movement::gravity::GravityWells::none() };
        let obstacles = self.obstacles();
        let lanes = crate::group::solids::Lanes::new(&obstacles);
        let most = |f: &dyn Fn(&crate::world::Entity) -> Fixed| members.iter().filter_map(|m| self.units.get(m.entity)).map(f).fold(Fixed::ZERO, Fixed::max);
        let (radius, lead) = (most(&|u| self.full_radius(u.def)), most(&|u| u.stats.path_lead).max(crate::kinematics::arrive_distance()));
        let mut files = Vec::new();
        // By index in `out`.
        let mut filed: Vec<Vec<Vec3>> = vec![Vec::new(); members.len()];
        let mut out: Vec<(EntityId, Vec<Vec3>)> = Vec::with_capacity(members.len());
        // Each follower with offsets: its index in `out`, its slot offset from the leader and its start.
        let mut followers: Vec<(usize, EntityId, Vec3, Vec3)> = Vec::new();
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
            let start = self.units.get(m.entity).map_or(leader_start, |u| u.pos);
            followers.push((out.len(), m.entity, rel, start));
            out.push((m.entity, Vec::with_capacity(leader_route.len())));
        }
        // By index in `out`: whether the last point so far is the shifted one behind a file.
        let mut left_file = vec![false; members.len()];
        let mut prev = leader_start;
        let last = leader_route.len().saturating_sub(1);
        for (i, &pt) in leader_route.iter().enumerate() {
            let leg_dir = if is_a1 {
                (Fixed::ZERO, Fixed::ONE)
            } else {
                unit_vec_xz(pt.x - prev.x, pt.z - prev.z)
                    .unwrap_or((Fixed::ZERO, Fixed::ONE))
            };
            // Each follower's point for this leg, unless it is left out.
            let mut legs: Vec<(usize, ShiftedLeg)> = Vec::new();
            for &(n, id, rel, start) in &followers {
                let rot = rotate_offset(rel, leg_dir);
                let shifted = Vec3 {
                    x: pt.x + rot.x,
                    y: pt.y + rot.y,
                    z: pt.z + rot.z,
                };
                let (body, dock, hull) = self.units.get(id).map_or((Fixed::ZERO, None, Fixed::ZERO), |u| (self.body_radius(u.def), self.economy.collision_dock_of(id), self.full_radius(u.def)));
                let point = match &keep_out {
                    Some(k) if i != last => {
                        if k.keeps_out(shifted, pt, keeps) {
                            continue;
                        }
                        k.clear_black_holes(shifted, pt, hull)
                    }
                    _ => shifted,
                };
                // A point on the way in a planet's field the leader's point is clear of is left out as well: the
                // follower on a warp move would fly into the field and leave warp there.
                if i != last && self.scripted.is_warp(id) && self.units.get(id).is_some_and(|u| self.warp_fields(u, max_hull, &wells).keeps_out(point, pt)) {
                    continue;
                }
                // ADR 0011 G5, the solids rule: a point on the way into a solid is left out too.
                if i != last && lanes.as_ref().is_some_and(|l| l.keeps_out(dock, id, body, point, pt)) {
                    continue;
                }
                let from = out[n].1.last().copied().unwrap_or(start);
                legs.push((n, ShiftedLeg { follower: id, dock, reach: body + crate::avoid::clearance_margin(), from, to: point, last: i == last }));
            }
            // ADR 0011 G5, the solids rule: past a solid the leader's track, in file. Armada I has none.
            if !is_a1 && let Some((lanes, track)) = lanes.as_ref().zip(Track::new(prev, pt, radius, lead, followers.len())) {
                let extents: Vec<Vec<(Fixed, Fixed)>> = legs.iter().map(|(_, leg)| lanes.in_the_way(leg, &track)).collect();
                let stretches = track.merge(extents.concat());
                if !stretches.is_empty() {
                    let dir = unit_vec_xz(pt.x - prev.x, pt.z - prev.z).unwrap_or(leg_dir);
                    // The places by slot, the foremost first, then the innermost, then the id, so
                    // craft do not cross on the way into the file.
                    let mut places: Vec<(Fixed, Fixed, usize)> = followers
                        .iter()
                        .map(|&(n, _, rel, _)| {
                            let rot = rotate_offset(rel, leg_dir);
                            (-(rot.x * dir.0 + rot.z * dir.1), (rot.x * dir.1 - rot.z * dir.0).abs(), n)
                        })
                        .collect();
                    places.sort_unstable();
                    for ((n, leg), own) in legs.iter_mut().zip(&extents) {
                        // From one file into the next the craft stays on the track: its shifted
                        // point between them is left out, as it may lie behind another solid.
                        if !own.is_empty() && left_file[*n] {
                            out[*n].1.pop();
                            leg.from = out[*n].1.last().copied().unwrap_or(leg.from);
                        }
                        let rank = places.iter().position(|p| p.2 == *n).unwrap_or(0);
                        for s in stretches.iter().filter(|s| own.iter().any(|e| e.0 >= s.0 && e.1 <= s.1)) {
                            let points = lanes.file_past(leg, &track, *s, rank);
                            filed[*n].extend_from_slice(&points);
                            out[*n].1.extend(points);
                        }
                    }
                    files.extend(stretches.into_iter().map(|s| track.stretch(s)));
                }
            }
            for (n, leg) in legs {
                left_file[n] = out[n].1.last().is_some_and(|p| filed[n].last() == Some(p));
                out[n].1.push(leg.to);
            }
            prev = pt;
        }
        let filed = out.iter().zip(filed).filter(|(_, points)| !points.is_empty()).map(|((id, _), points)| (*id, points)).collect();
        GroupRoutes { routes: out, files, filed }
    }

    /// The points on the way a group move stored for its members were laid when it was ordered. Once a member
    /// has something running that a nebula ends (`Sim::route_keeps`), those in such a nebula are left out, as
    /// they would have been then: a craft flies to a point inside a nebula. Its place at the destination stays,
    /// and so do the moves queued behind it.
    pub(crate) fn drop_points_that_end_something(&mut self) {
        let groups: Vec<(usize, crate::nav::Keeps)> = self.groups.groups.iter().enumerate()
            .filter(|(_, g)| g.mode == crate::command::MoveMode::Group)
            .map(|(i, g)| (i, self.keeps_among(g.members.iter().map(|m| m.entity))))
            .filter(|(_, keeps)| keeps.any())
            .collect();
        if groups.is_empty() {
            return;
        }
        let Some(keep_out) = self.formation_keep_out() else { return };
        let mut moved = Vec::new();
        for (i, keeps) in groups {
            let g = &self.groups.groups[i];
            for id in g.members.iter().map(|m| m.entity) {
                let Some(target) = self.units.get(id).filter(|u| self.on_plain_or_warp_move(u)).and_then(|u| u.target) else { continue };
                let Some(course) = self.movement.course(id) else { continue };
                let mut points: Vec<Vec3> = std::iter::once(target).chain(course.waypoints.iter().copied()).collect();
                let Some(k) = g.place_among(id, &points) else { continue };
                let (place, before) = (points[k], points.len());
                let mut n = 0;
                points.retain(|&p| {
                    n += 1;
                    n > k || !keep_out.ends_at(p, place, keeps)
                });
                if points.len() < before {
                    moved.push((id, target, points));
                }
            }
        }
        for (id, old, mut points) in moved {
            let target = points.remove(0);
            self.movement.set_waypoints(id, points);
            if target != old {
                self.set_target(id, Some(target));
                self.watchdog.carry_over(id, target);
            }
        }
    }
}
