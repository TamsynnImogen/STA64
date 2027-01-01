//! A script's go command toward an object (`Order::Follow`, tag after the last one).
//!
//! Rule (Armada II GO with an object; read from the executable, static; the same code in the Fleet
//! Operations games): on every update the craft heads for where the object is now. It stops when the object is
//! gone or dying. At a station, or at anything that is no craft, it stops once the gap between the two bounding
//! spheres is below its `tooCloseToTurn`. Behind a ship it never stops by itself, and its command stays "go".
//! Neither a cloak, a new owner, a warp nor a wormhole ends it: the craft goes on to wherever the ship is. A
//! wormhole as the object is flown into, which ends the order on the far side. Where its team may travel through
//! wormholes, it takes a pair that makes the way shorter, as on the way to a point, and goes on from the far side
//! ([`Sim::gate_on_the_way`]). Armada I was not read: there, and under the Native profile, the command is a move to
//! where the object was ([`super::rules::goes_after_objects`]).
//!
//! - **Things that stand still** are flown to by an ordinary move ([`Sim::go_to_object`]), with everything that
//!   holds for one; [`Toward`] remembers the object, to go after it if it is moved and to stop at it or when it
//!   goes ([`Sim::step_toward`]).
//! - **Ships** are followed ([`Job::Follow`]). The original heads for the ship's own centre and leaves it to its
//!   obstacle avoidance to keep the two apart; STA64 gives every follower a place of its own beside the ship and
//!   keeps station there as a guard does ([`Sim::keep_station`]), so that several do not press on it or on each
//!   other. The places are STA64's own:
//!   - A place is an offset from the followed ship that does not turn with it: on the side the follower came
//!     from, or the next one free, in rings of eight ([`Sim::settle_follow_places`]).
//!   - Followers of followers count as one convoy with the ship at its head, and no two in it share a place.
//!     Who is nearer the head, then who is older, keeps the place.
//!   - Beside a ship at rest, a place has room between the solids that stop a craft, and outside black holes.
//!     Where no place has, the follower stays where it is once it is among them. One that the stuck-order watch
//!     stops there waits until the ship has moved on, so that it does not fly to and fro in a pocket.
//!   - Ships that follow each other in a circle have no head. Each only closes up to the one it follows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, Vec3};

use super::guard::{OFFSET_RADII, PLANNING_DISTANCE};
use super::Job;
use crate::avoid::{Obstacle, object_centre};
use crate::combat::ordnance_motion::{difference, direction, length};
use crate::command::Order;
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind};
use crate::spatial::push_from_shape;
use crate::Sim;

/// Two places of a convoy are at least the two radii times this apart, 1.125: less than
/// [`OFFSET_RADII`], so that a place beside a ship is clear of that ship.
const APART: Fixed = Fixed::from_bits(9 << 29);
/// How many rings of places are tried round a ship.
const RINGS: i32 = 4;

/// The object a move is made to, and where it was when the move was last aimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Toward {
    pub(crate) object: EntityId,
    pub(crate) at: Vec3,
}

/// The followers without a place of their own this tick.
#[derive(Default)]
pub(super) struct Unplaced {
    /// They follow in a circle, or somebody who does.
    circling: Vec<EntityId>,
    /// No place beside their ship has room.
    pub(super) crowded: Vec<EntityId>,
}

/// How a go command toward an object is carried out.
pub(crate) enum Go {
    Nowhere,
    /// The object is a ship: the order is a job of its own.
    Follow,
    /// The object stands still: this move.
    Move(Order),
}

/// Directions in thousandths (right, ahead), the one the follower came from first and then to both sides of it.
const DIRS: [(i32, i32); 8] = [(0, 1000), (707, 707), (-707, 707), (1000, 0), (-1000, 0), (707, -707), (-707, -707), (0, -1000)];

/// The places tried for a follower whose place was at `offset`, `step` apart from ring to ring.
fn places(offset: Vec3, step: Fixed) -> impl Iterator<Item = Vec3> {
    let flat = Vec3 { y: Fixed::ZERO, ..offset };
    let len = length(flat);
    let front = if len == Fixed::ZERO { (Fixed::ZERO, Fixed::ONE) } else { (flat.x / len, flat.z / len) };
    (1..=RINGS).flat_map(move |ring| DIRS.into_iter().map(move |(right, ahead)| {
        let reach = step * Fixed::from_int(ring) / Fixed::from_int(1000);
        let local = Vec3 { x: Fixed::from_int(right) * reach, y: Fixed::ZERO, z: Fixed::from_int(ahead) * reach };
        crate::group::rotate_offset(local, front)
    }))
}

impl Sim {
    /// The object a go command names, while it can be gone to.
    fn goal_object(&self, id: EntityId) -> Option<&Entity> {
        self.units.get(id).filter(|o| !o.flags.contains(UnitFlags::DYING)
            && (o.hull[0] > Fixed::ZERO || !matches!(o.kind, EntityKind::Craft | EntityKind::Station)))
    }

    /// How a go command of `units` toward `object` is carried out.
    pub(crate) fn go_to_object(&self, units: &[EntityId], object: EntityId, warp: bool) -> Go {
        let point = |to: Vec3| {
            let units = units.to_vec();
            Go::Move(if warp { Order::MoveWarp { units, to, queue: false, mode: None } } else { Order::Move { units, to, queue: false, mode: None } })
        };
        if !self.goes_after_objects() {
            return self.units.get(object).map_or(Go::Nowhere, |o| point(o.pos));
        }
        let Some(o) = self.goal_object(object) else { return Go::Nowhere };
        if units == [object] {
            // The craft is where it is sent.
            return Go::Move(Order::Stop { units: units.to_vec() });
        }
        if o.kind == EntityKind::Craft && !o.mobile_station {
            return Go::Follow;
        }
        point(o.pos)
    }

    fn goes_after_objects(&self) -> bool {
        self.content.as_deref().is_some_and(|db| super::rules::goes_after_objects(db.profile()))
    }

    /// Those of `units` that took the move [`Go::Move`] remember that it was made to `object`.
    pub(crate) fn remember_object_of_move(&mut self, units: &[EntityId], object: EntityId) {
        let Some(at) = self.units.get(object).map(|o| o.pos).filter(|_| self.goes_after_objects()) else { return };
        for &id in units {
            let flies = self.units.get(id).is_some_and(|u| u.target.is_some()) && self.on_move_alone(id);
            if flies {
                self.scripted.toward.insert(id, Toward { object, at });
            }
        }
    }

    /// Whether the scripted job and the course of `id` are those of a single ordinary or warp move.
    fn on_move_alone(&self, id: EntityId) -> bool {
        matches!(self.scripted.job(id), None | Some(Job::Warp)) && self.movement.course(id).is_none_or(|c| c.waypoints.is_empty())
    }

    /// The moves made to an object: aimed again when it was moved, ended at it and when it is gone.
    pub(super) fn step_toward(&mut self) {
        if self.scripted.toward.is_empty() {
            return;
        }
        let gates = self.paired_gates();
        let rows: Vec<(EntityId, Toward)> = self.scripted.toward.iter().map(|(id, t)| (id, *t)).collect();
        for (id, toward) in rows {
            // On its way through a gate: to this one, or through a pair on the way.
            if self.wormhole_transit.in_transit(id) || self.wormhole_transit.pending.contains_key(&id) {
                continue;
            }
            let Some(u) = self.units.get(id).filter(|u| u.target.is_some() && self.on_move_alone(id)) else {
                // Arrived, or the move was ended or made longer.
                self.scripted.toward.remove(id);
                continue;
            };
            let Some(o) = self.goal_object(toward.object) else {
                self.end_follow(id);
                continue;
            };
            let gate = self.is_gate_class(o.def) || self.bound_for_gate(&gates, u, o.pos);
            let gap = length(difference(u.pos, o.pos)) - self.class_radius(u.def) - self.class_radius(o.def);
            if !gate && gap < u.stats.too_close_to_turn {
                self.end_follow(id);
            } else if o.pos != toward.at {
                let at = o.pos;
                self.set_target(id, Some(self.clamp_move_goal(at)));
                self.scripted.toward.insert(id, Toward { at, ..toward });
            }
        }
    }

    /// The craft stops: its object is reached or gone.
    fn end_follow(&mut self, id: EntityId) {
        self.stop_order(id);
        self.leave_group(id);
    }

    /// The object `old` goes on as `new`: whoever goes to it or follows it does so too.
    pub(crate) fn replace_follow_goal(&mut self, old: EntityId, new: EntityId) {
        self.scripted.replace_goal(old, new);
        self.wormhole_transit.replace_goal(old, new);
    }

    /// The follower `id` goes on after `ship` from where it is, or stays when the ship is gone.
    pub(crate) fn follow_on(&mut self, id: EntityId, ship: EntityId) {
        self.set_target(id, None);
        if ship != id && self.goal_object(ship).is_some() {
            let offset = self.follow_offset(id, ship);
            self.scripted.rows.insert(id, Job::Follow { target: ship, offset, warp: false, rest: None });
        }
    }

    /// The stuck-order watch stops `id`: a follower near its ship waits until that has moved.
    pub(crate) fn rest_follower(&mut self, id: EntityId) {
        let Some(&Job::Follow { target, .. }) = self.scripted.job(id) else { return };
        let (Some(u), Some(w)) = (self.units.get(id), self.units.get(target)) else { return };
        let at = w.pos;
        if length(difference(u.pos, at)) <= Fixed::from_int(PLANNING_DISTANCE)
            && let Some(Job::Follow { rest, .. }) = self.scripted.rows.get_mut(id)
        {
            *rest = Some(at);
        }
    }

    /// `object` left the world: whoever went to it or followed it goes on with the one that takes its place, as a
    /// guard does ([`super::guard`]), or stops now, so that none is saved with an object that is gone.
    pub(crate) fn end_follows_of(&mut self, object: EntityId) {
        if self.scripted.is_empty() && self.wormhole_transit.is_empty() {
            return;
        }
        if let Some(next) = self.ward_successor(object) {
            self.replace_follow_goal(object, next);
            // A craft cannot follow itself.
            if matches!(self.scripted.job(next), Some(Job::Follow { target, .. }) if *target == next) {
                self.end_follow(next);
            }
            return;
        }
        for id in self.wormhole_transit.going_after(object) {
            let flies_there = self.wormhole_transit.pending.contains_key(&id);
            self.wormhole_transit.drop_post(id);
            if flies_there {
                self.end_follow(id);
            }
        }
        let toward = self.scripted.toward.iter().filter(|(_, t)| t.object == object).map(|(id, _)| id);
        let followers = self.scripted.rows.iter().filter(|(_, job)| matches!(job, Job::Follow { target, .. } if *target == object)).map(|(id, _)| id);
        for id in toward.chain(followers).collect::<Vec<_>>() {
            self.end_follow(id);
        }
    }

    /// How far from `ship`'s middle the first ring of places for `follower` is: as far as a guard's station.
    fn follow_step(&self, follower: &Entity, ship: &Entity) -> Fixed {
        (OFFSET_RADII * (self.class_radius(follower.def) + self.class_radius(ship.def))).max(self.group_rules().formation_spacing)
    }

    /// Where `id` has its place beside `ship` at first: on the side it comes from.
    pub(super) fn follow_offset(&self, id: EntityId, ship: EntityId) -> Vec3 {
        let (Some(u), Some(w)) = (self.units.get(id), self.units.get(ship)) else { return Vec3::ZERO };
        let side = Vec3 { x: u.pos.x - w.pos.x, y: Fixed::ZERO, z: u.pos.z - w.pos.z };
        places(side, self.follow_step(u, w)).next().unwrap_or(Vec3::ZERO)
    }

    /// Forget the rest of the followers whose ship has moved on. Returns the ones that still rest.
    fn resting_followers(&mut self) -> Vec<EntityId> {
        let rows: Vec<(EntityId, EntityId, Vec3)> = self.scripted.rows.iter().filter_map(|(id, job)| match job {
            Job::Follow { target, rest: Some(at), .. } => Some((id, *target, *at)),
            _ => None,
        }).collect();
        rows.into_iter().filter_map(|(id, ship, at)| {
            let (u, w) = (self.units.get(id)?, self.units.get(ship)?);
            if length(difference(w.pos, at)) <= self.follow_step(u, w) {
                return Some(id);
            }
            if let Some(Job::Follow { rest, .. }) = self.scripted.rows.get_mut(id) {
                *rest = None;
            }
            None
        }).collect()
    }

    /// The followers with the ship each goes after and its place there, ascending.
    fn followers(&self) -> Vec<(EntityId, EntityId, Vec3)> {
        self.scripted.rows.iter().filter_map(|(id, job)| match job {
            Job::Follow { target, offset, .. } => Some((id, *target, *offset)),
            _ => None,
        }).collect()
    }

    /// Give every follower whose place is taken the next free one (module docs).
    pub(super) fn settle_follow_places(&mut self, db: &ContentDb) -> Unplaced {
        let rows = self.followers();
        if rows.is_empty() {
            return Unplaced::default();
        }
        let resting = self.resting_followers();
        let ahead: BTreeMap<EntityId, EntityId> = rows.iter().map(|&(id, target, _)| (id, target)).collect();
        // How many ships there are from `id` to the head, and the head.
        let to_head = |id: EntityId| {
            let (mut at, mut steps) = (id, 0);
            while let Some(&next) = ahead.get(&at) {
                (at, steps) = (next, steps + 1);
                if steps > ahead.len() {
                    return None;
                }
            }
            Some((steps, at))
        };
        let mut unplaced = Unplaced::default();
        let mut order = Vec::new();
        for &(id, target, offset) in &rows {
            match to_head(id) {
                Some((steps, head)) => order.push((steps, id, head, target, offset)),
                None => unplaced.circling.push(id),
            }
        }
        order.sort_unstable_by_key(|row| (row.0, row.1));
        let obstacles = self.follower_obstacles().map(|(_, obstacles)| obstacles).unwrap_or_default();
        // What stops a craft, and the black holes the planner keeps it out of.
        let solids: Vec<Obstacle> = self.obstacles().into_iter().chain(self.black_hole_navigation()).collect();
        // Who of each convoy is or will be where, by head. Those that rest stay where they are.
        let mut convoys: BTreeMap<EntityId, Vec<(EntityId, Vec3, Fixed)>> = BTreeMap::new();
        for &(_, id, head, ..) in order.iter().filter(|row| resting.binary_search(&row.1).is_ok()) {
            let (Some(u), Some(h)) = (self.units.get(id), self.units.get(head)) else { continue };
            convoys.entry(head).or_insert_with(|| vec![(head, object_centre(db, h), self.class_radius(h.def))])
                .push((id, object_centre(db, u), self.class_radius(u.def)));
        }
        for (_, id, head, target, offset) in order {
            if resting.binary_search(&id).is_ok() {
                continue;
            }
            let (Some(u), Some(w)) = (self.units.get(id), self.goal_object(target)) else { continue };
            let Some(h) = self.units.get(head) else { continue };
            let convoy = convoys.entry(head).or_insert_with(|| vec![(head, object_centre(db, h), self.class_radius(h.def))]);
            let from = convoy.iter().find(|c| c.0 == target).map_or_else(|| object_centre(db, w), |c| c.1);
            let radius = self.class_radius(u.def);
            let place = |offset: Vec3| Vec3 { x: from.x + offset.x, y: from.y + offset.y, z: from.z + offset.z };
            let in_way = |at: Vec3| convoy.iter().any(|c| length(difference(c.1, at)) < (c.2 + radius) * APART);
            // A parked craft, a station or a planet counts only beside a ship at rest: the others pass by.
            let parked_at = |at: Vec3| self.leader_idle(head) && crate::avoid::goal::stands_on(&obstacles, at, radius, |o| o == id || ahead.contains_key(&o));
            // Likewise the solids, which a ship under way leaves behind.
            let room = self.body_radius(u.def) + Fixed::from_int(crate::avoid::MARGIN) - Fixed::ONE;
            let in_solid = |at: Vec3| h.target.is_none() && solids.iter().any(|o| {
                o.bars_goals_of(id, None) && o.near(at, room) && push_from_shape(at, room, &o.shape()) != (Fixed::ZERO, Fixed::ZERO)
            });
            let outside = |at: Vec3| self.bounds.is_some_and(|(lo, hi)| at.x < lo.x || at.x > hi.x || at.z < lo.z || at.z > hi.z);
            let free = |offset: &Vec3| {
                let at = place(*offset);
                !in_way(at) && !parked_at(at) && !in_solid(at) && !outside(at)
            };
            let step = self.follow_step(u, w);
            let found = if free(&offset) { Some(offset) } else { places(offset, step).find(free) };
            let chosen = found.unwrap_or(offset);
            let here = object_centre(db, u);
            let crowded = found.is_none() && length(difference(here, from)) <= step * Fixed::from_int(RINGS);
            if crowded {
                unplaced.crowded.push(id);
            }
            let at = if crowded { here } else { place(chosen) };
            convoy.push((id, at, radius));
            if chosen != offset && let Some(Job::Follow { offset, .. }) = self.scripted.rows.get_mut(id) {
                *offset = chosen;
            }
        }
        unplaced
    }

    /// One tick of a craft that follows the ship `target` (module docs).
    pub(super) fn step_follow(&mut self, id: EntityId, target: EntityId, unplaced: &Unplaced, db: &ContentDb) {
        let Some(w) = self.goal_object(target).cloned() else {
            self.end_follow(id);
            return;
        };
        let (Some(u), Some(&Job::Follow { offset, warp, rest, .. })) = (self.units.get(id).cloned(), self.scripted.job(id)) else { return };
        if self.wormhole_transit.in_transit(id) {
            return;
        }
        if rest.is_some() || unplaced.crowded.contains(&id) {
            self.set_target(id, None);
            return;
        }
        let (u_at, w_at) = (object_centre(db, &u), object_centre(db, &w));
        let slack = self.class_radius(u.def) + crate::kinematics::arrive_distance();
        if unplaced.circling.contains(&id) {
            let step = self.follow_step(&u, &w);
            let d = difference(u_at, w_at);
            let len = length(d);
            let point = (len > step + slack).then(|| {
                let dir = direction(d, len);
                Vec3 { x: w_at.x + dir.x * step, y: w_at.y + dir.y * step, z: w_at.z + dir.z * step }
            });
            self.set_target(id, point);
            return;
        }
        let place = Vec3 { x: w_at.x + offset.x, y: w_at.y + offset.y, z: w_at.z + offset.z };
        let off = length(difference(u_at, place));
        if off > Fixed::from_int(PLANNING_DISTANCE) {
            // A warp move is not routed through gates either.
            if !warp && let Some(gate) = self.gate_on_the_way(db, &u, w.pos) {
                self.follow_through(id, target, gate);
                return;
            }
            self.set_target(id, Some(self.clamp_move_goal(place)));
            return;
        }
        if warp {
            // The warp is asked for when the order is given, and is over once the craft is there.
            self.follow_at_impulse(id);
        }
        if u.target.is_some() || off > slack || self.on_plain_move(&w) {
            self.keep_station(&u, &w, offset, db);
        }
    }

    /// The follower `id` warps no more; false when it is none or did not.
    pub(super) fn follow_at_impulse(&mut self, id: EntityId) -> bool {
        match self.scripted.rows.get_mut(id) {
            Some(Job::Follow { warp, .. }) if *warp => {
                *warp = false;
                self.approach_warp.end(id);
                true
            }
            _ => false,
        }
    }
}
