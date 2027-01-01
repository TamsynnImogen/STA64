//! Goals between solids that stand too close together for the craft (STA64's own rule).
//!
//! [`Sim::steer_around`] takes a craft sent into a solid to the solid's edge. Where that edge lies in another
//! solid, as in a gap between a field and a station, there is no room for the craft: it flew to and fro before the
//! gap until the stuck-order watch ended its order. Such a craft is sent to the nearest place clear of all solids
//! instead, and its order ends there.
//!
//! Only for a craft on a move, plain or at warp, to a goal that stays put ([`Sim::on_plain_or_warp_move`], [`Watchdog::settled`]): a
//! formation follower's place or a circling freighter's point changes every tick, and its clear place could change
//! sides from one tick to the next. Not for a craft bound for a wormhole gate or a repair yard: it has to get there.
//!
//! The place is found once a tick, before craft come to rest and before routing, so that all of them go by the same
//! one. It depends on nothing but the goal, the craft's size, the solids and the map, so it stays the same while the
//! craft flies, and is looked for again only when one of these changes; a goal the Armada II rule moves off a stopped
//! object ([`super::goal`]) can do so every tick. The last answers are therefore no state of the game: a loaded one
//! finds the same places again.
//!
//! [`Watchdog::settled`]: crate::watchdog::Watchdog::settled

use sta_core::{EntityId, Fixed, Vec3};

use super::{MARGIN, Obstacle, out_of_solids};
use crate::Sim;
use crate::spatial::{Shape, push_from_shape};

/// How far apart, in units, the points lie that [`nearest_clear`] tries.
const STEP: i32 = 25;
/// How many of those steps it goes out from the goal at most.
const RINGS: i32 = 40;

/// A craft's goal without room for it, and the place it is taken to instead: `None` where the search found none.
#[derive(Debug, Clone)]
pub(crate) struct ClearGoal {
    id: EntityId,
    place: Option<Vec3>,
    asked: Asked,
}

/// All that a place depends on.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    goal: Vec3,
    body: Fixed,
    /// The solids and black holes within reach of the search.
    solids: Vec<Shape>,
    /// The map's bounds, and those of the volume the craft is confined to.
    limits: [Option<(Vec3, Vec3)>; 2],
}

/// Where the craft `id`, sent to `goal`, is taken instead, if that has no room for it.
pub(crate) fn clear_goal_of(goals: &[ClearGoal], id: EntityId, goal: Vec3) -> Option<Vec3> {
    goals.binary_search_by_key(&id, |g| g.id).ok().map(|i| &goals[i]).filter(|g| g.asked.goal == goal).and_then(|g| g.place)
}

/// Whether all `solids` leave a craft at `at` its `room`, but for a unit: a place pushed to an edge can lie a hair
/// inside it.
fn clear_of<'a>(mut solids: impl Iterator<Item = &'a Obstacle>, at: Vec3, room: Fixed) -> bool {
    let room = room - Fixed::ONE;
    solids.all(|o| !o.near(at, room) || push_from_shape(at, room, &o.shape()) == (Fixed::ZERO, Fixed::ZERO))
}

/// How near its goal a solid counts for the search of a craft of `body`.
fn search_reach(body: Fixed) -> Fixed {
    body + Fixed::from_int(MARGIN + STEP * RINGS)
}

/// The solids that count for the search, if a craft of `body` has no room at the edge it would be taken to from
/// `goal`, because that lies in another solid. An edge that has room for the body alone will do: a margin off the one
/// solid, it is that near to the next in a gap just as wide as the planner asks for ([`super::clearance_margin`] on
/// both sides).
fn solids_without_room<'a>(solids: impl Iterator<Item = &'a Obstacle> + Clone, goal: Vec3, body: Fixed) -> Option<Vec<Shape>> {
    let edge = out_of_solids(solids.clone(), goal, body);
    if edge == goal || clear_of(solids.clone(), edge, body) {
        return None;
    }
    Some(solids.filter(|o| o.near(goal, search_reach(body))).map(Obstacle::shape).collect())
}

/// The place nearest to the goal that is `on_map` and leaves the craft the steering margin to all solids, among
/// points [`STEP`] apart and at most [`RINGS`] of them away in X and Z.
fn nearest_clear(asked: &Asked, on_map: impl Fn(Vec3) -> bool) -> Option<Vec3> {
    let (goal, solids) = (asked.goal, &asked.solids);
    let room = asked.body + Fixed::from_int(MARGIN) - Fixed::ONE;
    let covers = |s: &Shape, at: Vec3| push_from_shape(at, room, s) != (Fixed::ZERO, Fixed::ZERO);
    // The solid that covered the last point most likely covers the next one too.
    let mut last = 0;
    let mut free = |at: Vec3| {
        if solids.get(last).is_some_and(|s| covers(s, at)) {
            return false;
        }
        let by = solids.iter().position(|s| covers(s, at));
        last = by.unwrap_or(last);
        by.is_none()
    };
    let mut best: Option<(i32, Vec3)> = None;
    for ring in 1..=RINGS {
        // Every point of this square ring and of those beyond is at least so far away.
        if best.is_some_and(|(d, _)| d <= ring * ring) {
            break;
        }
        for i in -ring..=ring {
            for (x, z) in [(i, -ring), (i, ring), (-ring, i), (ring, i)] {
                let d = x * x + z * z;
                let at = Vec3 { x: goal.x + Fixed::from_int(x * STEP), z: goal.z + Fixed::from_int(z * STEP), ..goal };
                if best.is_none_or(|(least, _)| d < least) && on_map(at) && free(at) {
                    best = Some((d, at));
                }
            }
        }
    }
    best.map(|(_, at)| at)
}

impl Sim {
    /// The goals without room for their craft this tick, ascending by craft (module notes). `obstacles` are the
    /// tick's collision solids.
    pub(crate) fn find_clear_goals(&self, obstacles: &[Obstacle]) -> Vec<ClearGoal> {
        let known = &self.nav.clear_goals;
        let gates = self.paired_gates();
        // The planner keeps craft out of black holes: no place lies in one.
        let holes: Vec<Obstacle> = self.black_hole_navigation().collect();
        let mut out = Vec::new();
        for u in self.units.iter() {
            let Some(goal) = u.target.filter(|&t| self.watchdog.settled(u.id, t, self.clock)) else { continue };
            let follows = self.groups.of_entity(u.id).is_some_and(|g| g.leader != u.id && g.mode == crate::command::MoveMode::Formation);
            if u.kind != crate::world::EntityKind::Craft || !u.mobile() || follows || !self.on_plain_or_warp_move(u) {
                continue;
            }
            if self.repairs.yard_of(u.id).is_some() || self.bound_for_gate(&gates, u, goal) {
                continue;
            }
            let dock = self.economy.collision_dock_of(u.id);
            let body = self.body_radius(u.def);
            let Some(mut solids) = solids_without_room(obstacles.iter().filter(|o| o.bars_goals_of(u.id, dock)), goal, body) else { continue };
            solids.extend(holes.iter().filter(|o| o.near(goal, search_reach(body))).map(Obstacle::shape));
            let volume = self.confinement.active_volume(u);
            let asked = Asked { goal, body, solids, limits: [self.bounds, volume.as_ref().map(|v| v.comparison_limits())] };
            let place = match known.binary_search_by_key(&u.id, |g| g.id).ok().map(|i| &known[i]).filter(|g| g.asked == asked) {
                Some(same) => same.place,
                None => nearest_clear(&asked, |at| crate::boundary::keep_on_map(at, self.bounds, body) == at && volume.as_ref().is_none_or(|v| !v.check(at, false).outside)),
            };
            out.push(ClearGoal { id: u.id, place, asked });
        }
        out
    }
}

#[cfg(test)]
mod tests;
