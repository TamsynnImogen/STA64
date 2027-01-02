//! Move-goal displacement off stopped objects (Armada II family, `avoidanceClass`).
//!
//! Every tick, before routing, a craft on a move at impulse or warp whose goal lies strictly inside a
//! stopped craft, station or planet near it has its goal turned toward the edge of that
//! obstacle, keeping the distance it has to travel. The new goal replaces the order's goal,
//! so the rule works again from it on the next tick and the goal leaves the obstacle over a
//! few ticks. Read from the executable, static, the same in stock Armada II, Fleet
//! Operations 3.x, Evolution and Roots:
//!
//! - the obstacle is within [`SEARCH_HALF`] of the **mover** in X and Z (not of the goal);
//! - it is alive, not the mover, a craft, station or planet whose class has a non-zero
//!   `avoidanceClass` ([`sta_content::UnitDef::displaces_goals`]); moons, black holes,
//!   fields and nebulae never displace a goal;
//! - it is stopped: speed at most [`STOPPED_SPEED`];
//! - it is not in the mover's movement group (the original skips the mover's own fleet,
//!   ADR 0011 G1), so a group never displaces its own slots (G5, G8);
//! - the goal is strictly within the sum of the two full bounding radii, in 3-D.
//!
//! The first such obstacle counts. A mover whose class is `is_starbase`, and every
//! station mover, skips the rule. So does a craft bound for a wormhole gate: the original steers it
//! to the gate its order holds and never asks the rule (read from the executable, static, the same
//! in the hooked games), so a goal on a paired gate stays where it is however many craft stand
//! there or are passing through. STA64 keeps its own push of goals out of solids
//! (planets, stations) after it (G11).
//!
//! STA64 choices: the first obstacle is the lowest id (the engine's order is its range
//! tree's); a goal exactly at the obstacle's centre is left as it is (undefined in the
//! original). A goal on the line through the mover and the obstacle's centre comes out
//! unchanged by the formula, as in the original. Such a move is a craft with a target
//! and none of the jobs that aim it themselves (attack, scripted order, mining, mining a
//! ship, trade, docking, colonizing, repair, construction, wormhole transit): the original
//! applies the rule to its move and idle command only. A warp move counts as a move here; whether it
//! does in the original was not read.
//!
//! Formation followers (ADR 0011 G5) take the original's follow branch instead, on the slot
//! point they steer at ([`follower_slot`]; read from the executable, static, the
//! same in every Armada II family game): the obstacle search is the same, round the
//! follower. While the leader is on its way the slot point is displaced once, each tick
//! afresh (the slot point is recomputed from the leader every tick, so nothing persists).
//! While the leader is idle (the original's stop command: arrived, no order;
//! [`Sim::leader_idle`]) the follower is held instead: it gets no new steering that tick and
//! keeps the target it last had. A follower flying its own solo point (STA64's G6 stuck
//! recovery, not in the original) takes the plain-move rule on that point instead.
//!
//! **A taken goal** ([`Sim::rest_at_taken_goals`]; STA64's own, not measured): moving the goal
//! does not always free it. One exactly at the obstacle's centre stays there, and in a crowd it is
//! moved off one craft into the next. The mover then pressed against the parked craft at full power
//! until the stuck-order watch ended its order. So a craft on a move order whose goal a parked craft
//! stands on (its own group's too) has arrived when it touches that craft, or another parked one
//! within [`TAKEN_REACH`] of its own radii of the goal, and has made no real headway for
//! [`TAKEN_WAIT`]. Touching is measured as craft are held apart: by the full radii, in 3-D. The wait
//! lets a group's craft reach places that overlap a little. Where the goal lies between solids without
//! room for the craft, the place it is taken to instead counts as the goal ([`super::clear_goal`]). Not for a formation follower: its group
//! would send it on again the next tick, and the watch would start over each time. Once its leader has
//! arrived the watch takes a follower steering at its place out of the group, and then the rule holds
//! for it too; one on a way of its own (G6) keeps its order until the watch ends it.
//!
//! A guard keeping station beside its ward ([`guard_station`]) takes the same follow branch
//! on its station point, the ward standing in for the leader (read from the executable,
//! static; `crate::orders::guard`).

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::world::EntityKind;

/// Half-size in X and Z of the box round the mover searched for obstacles, units (read from
/// the executable, static).
const SEARCH_HALF: i32 = 500;

/// An obstacle at or below this speed, units per second, counts as stopped (read from the
/// executable, static).
const STOPPED_SPEED: i32 = 5;

/// How near its goal a craft must be to rest against a parked craft beside the one on the goal: this
/// many of its full radii, three of its lengths.
const TAKEN_REACH: i32 = 6;

/// Ticks without progress (the stuck-order watch's) before a craft rests there: 5 s.
const TAKEN_WAIT: u64 = 5 * crate::TICK_HZ as u64;

fn length(x: Fixed, y: Fixed, z: Fixed) -> Fixed {
    (x * x + y * y + z * z).sqrt()
}

/// An object that may displace a goal this tick.
pub(crate) struct GoalObstacle {
    id: EntityId,
    at: Vec3,
    radius: Fixed,
    group: Option<crate::group::GroupId>,
}

/// The first obstacle (lowest id) whose sphere, grown by the mover's `radius`, holds `goal`
/// strictly inside, within [`SEARCH_HALF`] of the mover at `pos` and not in its `group`:
/// its centre and the displacement radius (the two full radii).
fn first_hit(
    obstacles: &[GoalObstacle],
    mover: EntityId,
    pos: Vec3,
    radius: Fixed,
    group: Option<crate::group::GroupId>,
    goal: Vec3,
) -> Option<(Vec3, Fixed)> {
    let half = Fixed::from_int(SEARCH_HALF);
    obstacles
        .iter()
        .find(|o| {
            let (at, reach) = (o.at, radius + o.radius);
            o.id != mover
                && reach > Fixed::ZERO
                && (at.x - pos.x).abs() <= half
                && (at.z - pos.z).abs() <= half
                // Per-axis test first: squares overflow far out.
                && (goal.x - at.x).abs() < reach
                && (goal.y - at.y).abs() < reach
                && (goal.z - at.z).abs() < reach
                && length(goal.x - at.x, goal.y - at.y, goal.z - at.z) < reach
                && (group.is_none() || o.group != group)
        })
        .map(|o| (o.at, radius + o.radius))
}

/// One application of the rule: `goal`, inside the sphere of `radius` round `centre`, turned
/// toward the sphere's edge as seen from `mover`, at the same distance from `mover`. `None`:
/// unchanged (goal at the centre, or no direction to the edge point).
pub(crate) fn displaced(mover: Vec3, centre: Vec3, radius: Fixed, goal: Vec3) -> Option<Vec3> {
    let (gx, gy, gz) = (goal.x - centre.x, goal.y - centre.y, goal.z - centre.z);
    let off = length(gx, gy, gz);
    if off == Fixed::ZERO {
        return None;
    }
    let edge = Vec3 {
        x: centre.x + gx * radius / off,
        y: centre.y + gy * radius / off,
        z: centre.z + gz * radius / off,
    };
    let (ex, ey, ez) = (edge.x - mover.x, edge.y - mover.y, edge.z - mover.z);
    let to_edge = length(ex, ey, ez);
    if to_edge == Fixed::ZERO {
        return None;
    }
    let travel = length(goal.x - mover.x, goal.y - mover.y, goal.z - mover.z);
    let out = Vec3 {
        x: mover.x + ex * travel / to_edge,
        y: mover.y + ey * travel / to_edge,
        z: mover.z + ez * travel / to_edge,
    };
    (out != goal).then_some(out)
}

impl Sim {
    /// Whether `u` flies a target no other system aims for it (see the module notes).
    pub(crate) fn on_plain_move(&self, u: &crate::world::Entity) -> bool {
        u.target.is_some() && !self.has_own_job(u.id)
    }

    /// As [`Sim::on_plain_move`], on a warp move as well: whether the rules for a goal without room or a taken one
    /// hold for `u`. That they hold at warp is STA64's own (else the craft pushes until the watch ends its order).
    pub(crate) fn on_plain_or_warp_move(&self, u: &crate::world::Entity) -> bool {
        u.target.is_some() && !self.has_own_job_beyond_a_move(u.id)
    }

    /// Whether `id` is on a job that aims it itself (attack, scripted order, mining, a
    /// freighter's approach to mine a ship, trade, docking, colonizing, repair, construction,
    /// wormhole transit, a fighter's circles round its carrier) rather than on a plain move or idle.
    pub(crate) fn has_own_job(&self, id: EntityId) -> bool {
        self.scripted.job(id).is_some() || self.has_job_beside_orders(id)
    }

    /// As [`Sim::has_own_job`], but a warp move counts as a move: its craft flies to a point like one on a
    /// plain move.
    pub(crate) fn has_own_job_beyond_a_move(&self, id: EntityId) -> bool {
        self.scripted.job(id).is_some_and(|job| !matches!(job, crate::orders::Job::Warp)) || self.has_job_beside_orders(id)
    }

    /// The jobs of [`Sim::has_own_job`] that are no scripted order.
    fn has_job_beside_orders(&self, id: EntityId) -> bool {
        self.weapons.attack_of(id).is_some()
            || self.production.is_deploying(id)
            || self.production.is_welding(id)
            || self.economy.is_mining(id)
            || self.economy.ship_attack(id).is_some()
            || self.economy.trading(id)
            || self.economy.collision_dock_of(id).is_some()
            || self.colonies.process(id).is_some()
            // From the order on, not only on the guided last leg: the yard must not push its own dock away.
            || self.repairs.yard_of(id).is_some() && self.content.as_deref().is_some_and(|db| crate::repair::rules::YardRules::of(db.profile()).goal_stays_put)
            || self.repairs.guided(id)
            || self.specials.fusion_guides(id)
            || self.wormhole_transit.in_transit(id)
            || self.circled_carrier(id).is_some()
    }

    /// Whether a formation leader is on the original's stop command for the follow branch:
    /// no target left and no job of its own (arrived, holds no order).
    pub(crate) fn leader_idle(&self, id: EntityId) -> bool {
        self.units.get(id).is_some_and(|u| u.target.is_none()) && !self.has_own_job(id)
    }

    /// The objects that may displace a goal this tick: stopped, alive craft, stations and
    /// planets whose class has a non-zero `avoidanceClass` (module notes).
    pub(crate) fn goal_obstacles(&self, db: &sta_content::ContentDb) -> Vec<GoalObstacle> {
        let stopped = Fixed::from_int(STOPPED_SPEED);
        let dying = |u: &crate::world::Entity| u.flags.contains(crate::view::UnitFlags::DYING);
        self.units
            .iter()
            .filter(|o| !dying(o) && o.speed <= stopped)
            .filter_map(|o| {
                let d = db.unit(o.def)?;
                let kind = match o.kind {
                    EntityKind::Craft | EntityKind::Station => true,
                    // The Planet class only: background planets (class default 0) never count.
                    EntityKind::Resource => d.class.0 == "planet",
                    _ => false,
                };
                (kind && d.displaces_goals()).then(|| GoalObstacle {
                    id: o.id,
                    at: o.pos,
                    radius: d.radius,
                    group: self.groups.of_entity(o.id).map(|g| g.id),
                })
            })
            .collect()
    }

    /// The content, where the rules of this module hold: the Armada II family.
    fn goal_rule_content(&self) -> Option<std::sync::Arc<sta_content::ContentDb>> {
        self.content.clone().filter(|db| db.profile().is_armada2())
    }

    /// The obstacles the follow branch tests formation followers against this tick: `None`
    /// outside the Armada II family or when nothing can displace a goal.
    pub(crate) fn follower_obstacles(&self) -> Option<(std::sync::Arc<sta_content::ContentDb>, Vec<GoalObstacle>)> {
        let db = self.goal_rule_content()?;
        let obstacles = self.goal_obstacles(&db);
        (!obstacles.is_empty()).then_some((db, obstacles))
    }

    /// End the moves, at impulse or warp, of craft that are as near as they get to a goal a parked craft stands on
    /// (module notes). Armada II family only.
    pub(crate) fn rest_at_taken_goals(&mut self) {
        let Some(db) = self.goal_rule_content() else { return };
        let stopped = Fixed::from_int(STOPPED_SPEED);
        let craft = |u: &crate::world::Entity| u.kind == EntityKind::Craft && !u.flags.contains(crate::view::UnitFlags::DYING);
        // As `separate_units`: these hold nobody off.
        let apart = |u: &crate::world::Entity| {
            !self.wormhole_transit.in_transit(u.id) && !self.warp_ins.contains(u.id) && db.unit(u.def).is_some_and(|d| !d.skip_craft_separation)
        };
        let parked: Vec<(Vec3, Fixed)> = self
            .units
            .iter()
            .filter(|u| craft(u) && u.target.is_none() && u.speed <= stopped && apart(u))
            .map(|u| (u.pos, self.full_radius(u.def)))
            .collect();
        if parked.is_empty() {
            return;
        }
        let within = |a: Vec3, b: Vec3, reach: Fixed| {
            let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
            // Per-axis test first: squares overflow far out.
            x.abs() < reach && y.abs() < reach && z.abs() < reach && length(x, y, z) < reach
        };
        let gates = self.paired_gates();
        let arrived: Vec<EntityId> = self
            .units
            .iter()
            .filter(|u| {
                let Some(goal) = u.target.filter(|_| craft(u) && !u.mobile_station) else { return false };
                let radius = self.full_radius(u.def);
                if self.watchdog.idle(u.id, goal, self.clock) < TAKEN_WAIT || radius <= Fixed::ZERO {
                    return false;
                }
                // Where the goal has no room for the craft, it and the craft before it go to a place that has.
                let goal = super::clear_goal::clear_goal_of(&self.nav.clear_goals, u.id, goal).unwrap_or(goal);
                // A tenth over the radii: craft held apart rest a little off each other.
                let touches = |&(at, r): &(Vec3, Fixed)| within(u.pos, at, (radius + r) * Fixed::from_int(11) / Fixed::from_int(10));
                let on_goal = |&(at, r): &(Vec3, Fixed)| within(goal, at, radius + r);
                let near = within(u.pos, goal, radius * Fixed::from_int(TAKEN_REACH));
                parked.iter().any(|p| on_goal(p) && (near || touches(p)))
                    && parked.iter().any(touches)
                    && self.on_plain_or_warp_move(u)
                    && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                    // The group sends a follower on again (module notes).
                    && self.groups.of_entity(u.id).is_none_or(|g| g.leader == u.id || g.mode != crate::command::MoveMode::Formation)
                    && !self.bound_for_gate(&gates, u, goal)
            })
            .map(|u| u.id)
            .collect();
        for id in arrived {
            self.set_target(id, None);
        }
    }

    /// Displace the move goals of craft whose goal lies inside a stopped obstacle (module
    /// notes). Armada II family only.
    pub(crate) fn displace_move_goals(&mut self) {
        let Some(db) = self.goal_rule_content() else { return };
        let dying = |u: &crate::world::Entity| u.flags.contains(crate::view::UnitFlags::DYING);
        let obstacles = self.goal_obstacles(&db);
        if obstacles.is_empty() {
            return;
        }
        let gates = self.paired_gates();
        let mut moved = Vec::new();
        for u in self.units.iter() {
            if u.kind != EntityKind::Craft || u.mobile_station || dying(u) || !self.on_plain_or_warp_move(u) {
                continue;
            }
            let Some(d) = db.unit(u.def) else { continue };
            if d.is_starbase {
                continue;
            }
            let Some(goal) = u.target else { continue };
            // Pushed off its gate a craft would stop beside it.
            if self.bound_for_gate(&gates, u, goal) {
                continue;
            }
            let group = self.groups.of_entity(u.id);
            // Formation followers steering at their slot take the follow branch on it instead
            // (module notes); one flying its own solo point (STA64's G6) takes this rule.
            if group.is_some_and(|g| {
                g.leader != u.id
                    && g.mode == crate::command::MoveMode::Formation
                    && g.member(u.id).is_none_or(|m| m.state.solo_target.is_none())
            }) {
                continue;
            }
            let group = group.map(|g| g.id);
            if let Some((at, reach)) = first_hit(&obstacles, u.id, u.pos, d.radius, group, goal)
                && let Some(to) = displaced(u.pos, at, reach, goal)
            {
                moved.push((u.id, goal, to));
            }
        }
        for (id, from, to) in moved {
            self.groups.move_file_point(id, from, to);
            // A solo follower's point is set again from its plan every tick: keep the result there.
            self.groups.move_solo_target(id, to);
            self.set_target(id, Some(to));
            self.watchdog.goal_displaced(id, from, to);
        }
    }
}

/// Whether an obstacle that is none of `except` stands so near `at` that a craft of `radius` has no room there.
pub(crate) fn stands_on(obstacles: &[GoalObstacle], at: Vec3, radius: Fixed, except: impl Fn(EntityId) -> bool) -> bool {
    obstacles.iter().any(|o| {
        let reach = radius + o.radius;
        !except(o.id)
            && (at.x - o.at.x).abs() < reach
            && (at.z - o.at.z).abs() < reach
            && length(at.x - o.at.x, Fixed::ZERO, at.z - o.at.z) < reach
    })
}

/// The follow branch for a formation follower `u` of `group` whose slot point is `slot`
/// (module notes): the point to steer at, or `None` to hold it (it keeps its current target
/// and gets no new steering this tick). `leader_idle`: the leader has no order left.
pub(crate) fn follower_slot(
    db: &sta_content::ContentDb,
    obstacles: &[GoalObstacle],
    u: &crate::world::Entity,
    group: crate::group::GroupId,
    slot: Vec3,
    leader_idle: bool,
) -> Option<Vec3> {
    follow_branch(db, obstacles, u, Some(group), slot, leader_idle)
}

/// The same follow branch for a guard keeping station on its ward (`crate::orders::guard`):
/// the original's guard runs its station point through the routine formation followers use
/// (read from the executable, static). `station`: the station point; `ward_idle`: the ward
/// has no order left (the hold case). `None`: hold, the guard keeps its current target.
pub(crate) fn guard_station(
    db: &sta_content::ContentDb,
    obstacles: &[GoalObstacle],
    u: &crate::world::Entity,
    group: Option<crate::group::GroupId>,
    station: Vec3,
    ward_idle: bool,
) -> Option<Vec3> {
    follow_branch(db, obstacles, u, group, station, ward_idle)
}

fn follow_branch(
    db: &sta_content::ContentDb,
    obstacles: &[GoalObstacle],
    u: &crate::world::Entity,
    group: Option<crate::group::GroupId>,
    point: Vec3,
    followed_idle: bool,
) -> Option<Vec3> {
    let Some(d) = db.unit(u.def) else { return Some(point) };
    if u.kind != EntityKind::Craft || u.mobile_station || d.is_starbase {
        return Some(point);
    }
    match first_hit(obstacles, u.id, u.pos, d.radius, group, point) {
        None => Some(point),
        Some(_) if followed_idle => None,
        Some((centre, reach)) => Some(displaced(u.pos, centre, reach, point).unwrap_or(point)),
    }
}
