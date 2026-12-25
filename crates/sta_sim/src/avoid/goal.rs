//! Move-goal displacement off stopped objects (Armada II family, `avoidanceClass`).
//!
//! Every tick, before routing, a craft on a plain move whose goal lies strictly inside a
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
//! unchanged by the formula, as in the original. A "plain move" is a craft with a target
//! and none of the jobs that aim it themselves (attack, scripted order, mining, mining a
//! ship, trade, docking, colonizing, repair, construction, wormhole transit): the original
//! applies the rule to its move and idle command only.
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
pub(crate) const STOPPED_SPEED: i32 = 5;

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

    /// Whether `id` is on a job that aims it itself (attack, scripted order, mining, a
    /// freighter's approach to mine a ship, trade, docking, colonizing, repair, construction,
    /// wormhole transit) rather than on a plain move or idle.
    pub(crate) fn has_own_job(&self, id: EntityId) -> bool {
        self.scripted.job(id).is_some()
            || self.weapons.attack_of(id).is_some()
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
            || self.wormhole_transit.in_transit(id)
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

    /// The obstacles the follow branch tests formation followers against this tick: `None`
    /// outside the Armada II family or when nothing can displace a goal.
    pub(crate) fn follower_obstacles(&self) -> Option<(std::sync::Arc<sta_content::ContentDb>, Vec<GoalObstacle>)> {
        let db = self.content.clone().filter(|db| db.profile().is_armada2())?;
        let obstacles = self.goal_obstacles(&db);
        (!obstacles.is_empty()).then_some((db, obstacles))
    }

    /// Displace the move goals of craft whose goal lies inside a stopped obstacle (module
    /// notes). Armada II family only.
    pub(crate) fn displace_move_goals(&mut self) {
        let Some(db) = self.content.clone() else { return };
        if !db.profile().is_armada2() {
            return;
        }
        let dying = |u: &crate::world::Entity| u.flags.contains(crate::view::UnitFlags::DYING);
        let obstacles = self.goal_obstacles(&db);
        if obstacles.is_empty() {
            return;
        }
        let gates = self.paired_gates();
        let mut moved = Vec::new();
        for u in self.units.iter() {
            if u.kind != EntityKind::Craft || u.mobile_station || dying(u) || !self.on_plain_move(u) {
                continue;
            }
            let Some(d) = db.unit(u.def) else { continue };
            if d.is_starbase {
                continue;
            }
            let Some(goal) = u.target else { continue };
            // Pushed off its gate a craft would stop beside it.
            if crate::wormholes::enters_gate_at(&gates, goal, u.owner) {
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
