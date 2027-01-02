//! The Armada II family computer player's fleets and strike forces (the fourth part of the
//! strategic planner): they turn the goals the scheduler carries out ([`super::goals`]) into
//! orders. Every rule here is read from the executable (stock Armada II), static, unless a line
//! says otherwise; the Fleet Operations hooks (3.x, 4) change no fleet routine but who defends (`send_defenders`) (no patch site,
//! static) and Roots changes a few constants and the explore order, as noted where they apply,
//! and takes a colony ship out of its fleet when it accepts a colonize order.
//!
//! In a seat that keeps a strategic planner (the Armada II family profiles on a map with bounds),
//! the fleets replace the attack waves and the home defence of [`super::SkirmishController`]:
//! every warship order of the planner comes from here. Armada I and Native keep the waves.
//!
//! # Carrying out a goal
//!
//! Each time the scheduler carries out a goal, its ships form a **new** fleet, leaving any fleet
//! they were in (an emptied fleet goes on the next step): attack-base goals make a siege fleet,
//! attack goals an attack fleet, defend and resource goals a defend fleet, explore goals an
//! explore fleet. The fleet's destination is the goal's cell centre at a height drawn between a
//! quarter and three quarters of the map's height (one draw from the controller's stream), kept
//! on the map. An escort goal makes no fleet: its ships leave their fleets and fly to where the
//! escorted craft is each time the goal is carried out. The ships carry the goal's kind until the
//! scheduler next releases them (the distress answer reads it).
//!
//! Every fleet flies in formation: siege fleets in the engine's formation 1, the others in 2 (the content's
//! formation file of that number; without one, 2 is the built-in X and 1 the ships' own). The engines also form
//! some fleets up where they stand, on arrival or when a ship joins an idle strike force; STA64 has no order for
//! that and gives none.
//!
//! # The fleets, every AI step
//!
//! Every fleet drops the ships that are lost or no longer the seat's, then runs its stages:
//!
//! - **attack**: waits where it stands ([`ATTACK_RALLY_WAIT`]), moves to the destination, and
//!   once one ship is within [`ATTACK_CLOSE_DISTANCE`] of it while fewer than a quarter are
//!   beyond [`ATTACK_MAX_DISTANCE`], every ship attacks what it finds; the attack ends
//!   [`ATTACK_WAIT`] after it began once no ship has been hit for [`ATTACK_HIT_WINDOW`], and the
//!   fleet stands idle.
//! - **defend**: moves to the destination and waits there until every ship is within
//!   [`DEFEND_MAX_RALLY_DISTANCE`] or [`DEFEND_MAX_RALLY_TIME`] has passed; then every ship
//!   attacks what it finds, and the fleet defends the friendly stations within
//!   [`DEFENSIVE_RADIUS`] of the destination for good. Every [`DEFEND_WAIT`] without a hit on its
//!   ships for [`DEFEND_HIT_WINDOW`] it moves to a random point within that radius (without
//!   warp). Whenever a protected unit has been hit within that window, the fleet's ships attack
//!   its last attacker (stations first, then its artillery, fleet-defence, non-combat, scout and
//!   combat ships).
//! - **explore**: moves to the destination, waits until every ship is within
//!   [`EXPLORE_MAX_RALLY_DISTANCE`] or [`EXPLORE_MAX_RALLY_TIME`] has passed, waits
//!   [`EXPLORE_WAIT`] more, then sends every ship scouting (Roots: searching and destroying),
//!   again whenever a ship has dropped that order. A ship of the fleet whose move the game
//!   abandons counts an exploration failure at the destination.
//! - **siege**: rallies [`SIEGE_RALLY_DISTANCE`] out from the destination toward its first ship,
//!   until every ship has arrived there or the rally time has passed (Roots: a shorter time
//!   and a closer arrival); then lists the
//!   enemy stations in a square of [`SIEGE_RALLY_DISTANCE`] plus [`SIEGE_TURRET_BUFFER`] around the
//!   rally point, nearest first (again every recheck time; Roots much more often), and takes
//!   them out one at a time
//!   with its artillery, else its combat ships, sending a spotter toward a target its team does
//!   not see; with no station left it moves to the destination and goes on taking out what the
//!   list finds there. Its combat ships answer hits on the fleet within [`SIEGE_HIT_WINDOW`]. A
//!   siege fleet with neither artillery nor combat ships rallies again.
//!
//! A ship's place in a fleet comes from the first letter of its class's `shipType`: `A`
//! artillery; `B`, `C`, `D` or `X` combat; `F` fleet defence; `S` scout; anything else repair
//! (a repair ship) or non-combat. Attack orders go only to ships that can attack.
//!
//! A fleet's orders also go to its ships that are on their way to repair, and take them off it; only the defenders'
//! order leaves them out, under the hooks. Such a ship keeps the mark of its trip and stays in its fleet: it does not
//! leave for repair again and no goal takes it. Once its fleet has ended, STA64 sends it to a yard and frees it
//! ([`give_back`]; the engines leave it standing).
//!
//! # Strike forces (outside missions)
//!
//! When a craft of a skirmish seat is first finished it draws once whether it joins the strike
//! forces: below the plan's `fleetAIRatio` it does, unless it is a patrolling scout, a station or
//! no warship (the draw is taken for every craft). It joins the newest strike force of the seat
//! with room (at most [`STRIKE_FORCE_SIZE`] ships), else a new one; a member is special forces
//! to the planner (no goal takes it). On each planning pass the seat walks its first
//! [`STRIKE_TOP_GOALS`] kept goals for attack and attack-base goals: from the first, every strike
//! force that is idle, or was sent at a priority below four fifths of this goal's, is sent there
//! (an attack fleet's stages), until the forces sent are stronger than the goal's needed force;
//! then the next attack goal takes the forces that follow. A strike force is idle again once its
//! attack has ended.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Controller as UnitController, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};
use sta_sim::SimEvent;
use sta_sim::attrs::RepairJob;
use sta_sim::command::{AlertState, Command, MoveMode, Order};
use sta_sim::view::{Relation, UnitFlags, WorldView};
use sta_sim::world::EntityKind;

use super::goals::{Execution, product};
use super::plan::GoalKind;
use super::rules::{Tuning, has_the_hooks_planner_changes};
use super::strategic_map::{AI_STEP_TICKS, ROOT_CLASS_VALUE};
use super::{OrderKey, SkirmishController};

/// Seconds of game time as clock ticks.
const fn secs(s: u64) -> Tick {
    s * TICK_HZ as Tick
}

/// An attack fleet waits this long where it stands before it moves (an engine constant; read from
/// the executable, static).
pub const ATTACK_RALLY_WAIT: Tick = secs(4);
/// Roots does not wait (read from the Roots executable, static).
const ROOTS_ATTACK_RALLY_WAIT: Tick = 0;
/// An attack ends no sooner than this after it began (an engine constant; read from the
/// executable, static).
pub const ATTACK_WAIT: Tick = secs(7);
/// ... and only once no ship of the fleet has been hit for this long (an engine constant; read
/// from the executable, static).
pub const ATTACK_HIT_WINDOW: Tick = secs(20);
/// A ship beyond this from the destination counts against the move-in (an engine constant; read
/// from the executable, static).
pub const ATTACK_MAX_DISTANCE: i32 = 700;
/// The move-in succeeds once a ship is within this of the destination (an engine constant; read
/// from the executable, static).
pub const ATTACK_CLOSE_DISTANCE: i32 = 300;
/// The move-in fails while this share of the ships, or more, is beyond [`ATTACK_MAX_DISTANCE`]:
/// a quarter (an engine constant; read from the executable, static).
const ATTACK_FAILURE_SHARE: (i64, i64) = (1, 4);
/// A defend fleet waits at most this long for its ships (an engine constant; read from the
/// executable, static).
pub const DEFEND_MAX_RALLY_TIME: Tick = secs(15);
/// A defend fleet moves within its region this often (an engine constant; read from the
/// executable, static).
pub const DEFEND_WAIT: Tick = secs(20);
/// A defend fleet's ships count as under attack this long after a hit (an engine constant; read
/// from the executable, static).
pub const DEFEND_HIT_WINDOW: Tick = secs(6);
/// A defend fleet's ship within this of the destination has arrived (an engine constant; read
/// from the executable, static).
pub const DEFEND_MAX_RALLY_DISTANCE: i32 = 1000;
/// Half the side of the square a defend fleet protects stations in, and the radius it moves in
/// (an engine constant; read from the executable, static).
pub const DEFENSIVE_RADIUS: i32 = 750;
/// A defend fleet lists the stations to protect again this often (an engine constant; read from
/// the executable, static).
const DEFEND_STATIONS_RECHECK: Tick = secs(10);
/// An explore fleet waits at most this long for its ships (an engine constant; read from the
/// executable, static).
pub const EXPLORE_MAX_RALLY_TIME: Tick = secs(60);
/// ... and then this long before it scouts (an engine constant; read from the executable,
/// static).
pub const EXPLORE_WAIT: Tick = secs(4);
/// An explore fleet's ship within this of the destination has arrived (an engine constant; read
/// from the executable, static).
pub const EXPLORE_MAX_RALLY_DISTANCE: i32 = 250;
/// A siege fleet rallies this far out from its destination (an engine constant; read from the
/// executable, static).
pub const SIEGE_RALLY_DISTANCE: i32 = 1400;
/// A siege fleet waits at most this long at the rally point (an engine constant; read from the
/// executable, static).
const SIEGE_MAX_RALLY_TIME: Tick = secs(60);
/// Roots: shorter (read from the Roots executable, static).
const ROOTS_SIEGE_MAX_RALLY_TIME: Tick = secs(15);
/// A siege fleet's ship within this of the rally point has arrived (an engine constant; read from
/// the executable, static).
const SIEGE_MAX_RALLY_DISTANCE: i32 = 1000;
/// Roots: closer (read from the Roots executable, static).
const ROOTS_SIEGE_MAX_RALLY_DISTANCE: i32 = 800;
/// Added to the rally distance for the square the stations to take out are listed in (an engine
/// constant; read from the executable, static).
pub const SIEGE_TURRET_BUFFER: i32 = 400;
/// A siege fleet lists the stations again this often (an engine constant; read from the
/// executable, static).
const SIEGE_RECHECK: Tick = secs(30);
/// Roots: much more often (read from the Roots executable, static).
const ROOTS_SIEGE_RECHECK: Tick = secs(2);
/// A spotter stops this far inside its sensor range of the target (an engine constant; read from
/// the executable, static).
const SIEGE_SPOTTING_BUFFER: i32 = 50;
/// A siege fleet's ships count as under attack this long after a hit (an engine constant; read
/// from the executable, static).
pub const SIEGE_HIT_WINDOW: Tick = secs(3);
/// No new defenders go after the same victim's attacker within this (an engine constant; read
/// from the executable, static).
const DEFENDERS_GUARD: Tick = secs(5);
/// Most ships in a strike force (an engine constant; read from the executable, static).
pub const STRIKE_FORCE_SIZE: usize = 16;
/// The kept goals a planning pass offers the strike forces (an engine constant; read from the
/// executable, static).
pub const STRIKE_TOP_GOALS: usize = 20;
/// A committed strike force is sent again to a goal whose priority, times this, is above the
/// priority it was sent at: four fifths (an engine constant; read from the executable, static).
const STRIKE_RETASK: (i64, i64) = (4, 5);
/// Tries at a random direction before the defend fleet takes the destination itself (STA64's
/// bound on its rejection draw).
const DIRECTION_TRIES: usize = 8;

/// What a fleet is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FleetKind {
    /// Attack goals and strike forces.
    Attack,
    /// Defend and resource goals.
    Defend,
    Explore,
    /// Attack-base goals.
    Siege,
}

impl FleetKind {
    /// The engine's number of the formation the fleet flies in (read from the executable, static).
    fn formation(self) -> i32 {
        match self {
            FleetKind::Siege => 1,
            FleetKind::Attack | FleetKind::Defend | FleetKind::Explore => 2,
        }
    }

    /// The fleet a carried-out goal of `kind` makes; none for escort goals.
    pub fn for_goal(kind: GoalKind) -> Option<FleetKind> {
        match kind {
            GoalKind::AttackBase => Some(FleetKind::Siege),
            GoalKind::Attack => Some(FleetKind::Attack),
            GoalKind::Defend | GoalKind::Resource => Some(FleetKind::Defend),
            GoalKind::Explore => Some(FleetKind::Explore),
            GoalKind::Escort => None,
        }
    }
}

/// A fleet's stage. Each kind uses its own few.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Idle,
    Rally,
    /// Attack: on the way to the destination.
    MoveIn,
    /// Attack: fighting. Siege: at the destination, taking out what is left.
    Attack,
    /// Defend: holding the region. Siege: about to rally again.
    Defense,
    /// Explore: waiting before it scouts.
    Wait,
    Scout,
    /// Siege: taking out the stations near the rally point.
    Breach,
}

/// A strike force's part of a fleet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strike {
    /// Sent to a goal (or a call for help) and not idle since.
    pub committed: bool,
    /// The priority of the goal it was sent to; `None` below every positive priority (the engines'
    /// smallest positive number).
    pub priority: Option<i32>,
}

/// One fleet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fleet {
    pub id: u32,
    pub kind: FleetKind,
    /// In the order they joined.
    pub ships: Vec<EntityId>,
    /// Where it is going, once set.
    pub dest: Option<Vec3>,
    pub stage: Stage,
    /// When the stage's wait began.
    since: Tick,
    rally: Vec3,
    /// Defend: when it last moved within its region.
    moved: Tick,
    /// Defend: the stations it protects; siege: the stations to take out, nearest first.
    listed: Vec<EntityId>,
    /// When `listed` was last made.
    listed_at: Tick,
    /// Siege: the index of the station being taken out, and whether its attack orders went.
    next_target: usize,
    ordered: bool,
    /// Siege: the ship spotting and its target.
    spotter: Option<(EntityId, EntityId)>,
    /// The last protected unit defenders were sent for, and when.
    defended: Option<(EntityId, Tick)>,
    pub strike: Option<Strike>,
}

impl Fleet {
    fn new(id: u32, kind: FleetKind, strike: bool) -> Fleet {
        Fleet {
            id, kind, ships: Vec::new(), dest: None, stage: Stage::Idle, since: 0, rally: Vec3::ZERO, moved: 0,
            listed: Vec::new(), listed_at: 0, next_target: 0, ordered: false, spotter: None, defended: None,
            strike: strike.then_some(Strike { committed: false, priority: None }),
        }
    }

    /// Back to idle with no destination (the attack stage machine's entry to its first stage).
    fn stand_down(&mut self) {
        self.stage = Stage::Idle;
        self.dest = None;
    }
}

/// Where a ship stands in its fleet, from the first letter of its class's `shipType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    Artillery,
    Combat,
    FleetDefense,
    Scout,
    Repair,
    NonCombat,
}

/// `def`'s bucket: `A` artillery; `B`, `C`, `D`, `X` combat; `F` fleet defence; `S` scout; any
/// other letter (or none) repair for a repair ship, else non-combat.
pub fn bucket(def: &UnitDef) -> Bucket {
    let letter = def.stats.ship_type.as_deref().and_then(|s| s.chars().next()).map(|c| c.to_ascii_uppercase());
    match letter {
        Some('A') => Bucket::Artillery,
        Some('B' | 'C' | 'D' | 'X') => Bucket::Combat,
        Some('F') => Bucket::FleetDefense,
        Some('S') => Bucket::Scout,
        _ if def.controller == Some(UnitController::RepairShip) => Bucket::Repair,
        _ => Bucket::NonCombat,
    }
}

/// The seat's fleets, strike forces and what they remember of hits.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Fleets {
    /// In creation order.
    fleets: Vec<Fleet>,
    next_id: u32,
    /// The last enemy hit on each unit: when (game clock) and by whom.
    hits: BTreeMap<EntityId, (Tick, EntityId)>,
    /// Strike force members: special forces to the planner. They keep counting in the build totals
    /// (read from the executable, static), also once an all-out attack took them from their force.
    strike_members: BTreeSet<EntityId>,
    /// Own units that appeared as the seat's and have not been finished yet.
    unborn: BTreeSet<EntityId>,
    /// Every unit up to this id has been noted.
    newest: EntityId,
}

impl Fleets {
    pub fn fleets(&self) -> &[Fleet] {
        &self.fleets
    }

    /// The fleet `ship` is in.
    pub fn fleet_of(&self, ship: EntityId) -> Option<&Fleet> {
        self.fleets.iter().find(|f| f.ships.contains(&ship))
    }

    /// Whether `ship` belongs to a strike force (special forces to the planner).
    pub fn in_strike_force(&self, ship: EntityId) -> bool {
        self.strike_members.contains(&ship)
    }

    /// Tests: a new idle strike force of `ships`; its index.
    #[cfg(test)]
    pub(super) fn found_strike_force(&mut self, ships: &[EntityId]) -> usize {
        self.strike_members.extend(ships.iter().copied());
        self.found(FleetKind::Attack, ships, true)
    }

    /// Every strike force that has no task heads for `to`: it starts its attack stages there and
    /// counts as sent at the lowest priority, so the next strike-force pass may send it to any
    /// attack goal (a distress call; read from the executable, static).
    pub(super) fn answer_call(&mut self, to: Vec3) {
        for f in self.fleets.iter_mut().filter(|f| f.strike.is_some_and(|s| !s.committed)) {
            f.stand_down();
            f.dest = Some(to);
            f.strike = Some(Strike { committed: true, priority: None });
        }
    }

    /// `ship` leaves every fleet.
    pub(super) fn leave(&mut self, ship: EntityId) {
        for f in &mut self.fleets {
            f.ships.retain(|&s| s != ship);
        }
    }

    /// A new fleet with `ships` (which leave their fleets); its index.
    fn found(&mut self, kind: FleetKind, ships: &[EntityId], strike: bool) -> usize {
        for &s in ships {
            self.leave(s);
        }
        let mut fleet = Fleet::new(self.next_id, kind, strike);
        self.next_id = self.next_id.wrapping_add(1);
        fleet.ships.extend_from_slice(ships);
        self.fleets.push(fleet);
        self.fleets.len() - 1
    }

    /// Note the hits of the last tick, which `view` closes, and forget those older than any window
    /// reads. Only a registered hit by an enemy of the unit's owner counts ([`SimEvent::enemy_hit`]).
    fn note_hits(&mut self, db: &ContentDb, view: &WorldView, events: &[SimEvent]) {
        let clock = view.clock;
        for (target, by) in events.iter().filter_map(|e| e.enemy_hit(Some(db), |target, by| enemies(view, target, by))) {
            self.hits.insert(target, (clock, by));
        }
        self.hits.retain(|_, (t, _)| clock.saturating_sub(*t) < ATTACK_HIT_WINDOW);
    }

    /// Whether `unit` was hit within `window` before `clock`.
    fn under_attack(&self, unit: EntityId, clock: Tick, window: Tick) -> bool {
        self.hits.get(&unit).is_some_and(|&(t, _)| clock.saturating_sub(t) < window)
    }
}

/// Whether `by`'s owner is an enemy of `target`'s; `None` when one of them is gone.
pub(super) fn enemies(view: &WorldView, target: EntityId, by: EntityId) -> Option<bool> {
    let (t, a) = view.unit(target).zip(view.unit(by))?;
    Some(view.player(t.owner).is_some_and(|p| p.relations.contains(&(a.owner, Relation::Enemy))))
}

/// An order a fleet gives.
struct Act {
    units: Vec<EntityId>,
    order: Order,
    key: Option<OrderKey>,
}

/// What a fleet reads in a step, and the orders it gives.
struct Step<'a> {
    view: &'a WorldView,
    db: &'a ContentDb,
    seat: PlayerId,
    relations: &'a [(PlayerId, Relation)],
    clock: Tick,
    /// The map's bounds, with the height band moves are held in.
    bounds: (Vec3, Vec3),
    orders: &'a BTreeMap<EntityId, OrderKey>,
    tuning: Tuning,
    rng: &'a mut u64,
    acts: Vec<Act>,
}

impl Step<'_> {
    fn def(&self, id: EntityId) -> Option<&UnitDef> {
        self.view.unit(id).and_then(|u| self.db.unit(u.def))
    }

    fn pos(&self, id: EntityId) -> Option<Vec3> {
        self.view.unit(id).map(|u| u.pos)
    }

    /// Present, not dying.
    fn live(&self, id: EntityId) -> bool {
        self.view.refitting_into(id).is_none() && self.view.unit(id).is_some_and(|u| !u.flags.contains(UnitFlags::DYING))
    }

    fn enemy(&self, owner: PlayerId) -> bool {
        owner != self.seat && self.relations.iter().any(|&(p, r)| p == owner && r == Relation::Enemy)
    }

    fn friendly(&self, owner: PlayerId) -> bool {
        owner == self.seat || self.relations.iter().any(|&(p, r)| p == owner && r == Relation::Ally)
    }

    /// The ships of `ships` that take an attack order: armed and finished (the engines' craft
    /// refuses an attack it cannot carry out).
    fn armed(&self, ships: impl IntoIterator<Item = EntityId>) -> Vec<EntityId> {
        ships.into_iter().filter(|&s| {
            self.view.unit(s).is_some_and(|u| {
                super::finished(u) && self.db.unit(u.def).is_some_and(|d| sta_sim::combat::weapons::can_attack(self.db, d))
            })
        }).collect()
    }

    fn ships_in(&self, fleet: &Fleet, b: Bucket) -> Vec<EntityId> {
        fleet.ships.iter().copied().filter(|&s| self.def(s).is_some_and(|d| bucket(d) == b)).collect()
    }

    /// Queue `order` for `units`. A ship on its way to repair gets it like the others, and the order takes it off its
    /// way: the engines give a fleet's orders to every ship the fleet lists and ask for no repair trip (read from the
    /// executables and hooks, static, by two readers; stock Armada II, Fleet Operations 3 and 4, Roots). Only the
    /// defenders' order leaves such ships out, under the hooks ([`send_defenders`]).
    fn act(&mut self, units: Vec<EntityId>, order: Order, key: Option<OrderKey>) {
        if units.is_empty() {
            return;
        }
        self.acts.push(Act { units, order, key });
    }

    /// The fleet's ships go to `to` in the formation of its kind, at warp where far (`warp`), else by an ordinary
    /// move.
    fn send(&mut self, fleet: &Fleet, to: Vec3, warp: bool) {
        let units = fleet.ships.clone();
        if units.len() > 1 && let Some(kind) = sta_sim::group::engine_formation_kind(self.db, fleet.kind.formation()) {
            self.act(units.clone(), Order::Formation { units: units.clone(), kind }, None);
        }
        let key = Some(OrderKey::Move(to.x.to_bits(), to.z.to_bits()));
        let order = if warp {
            Order::MoveWarp { units: units.clone(), to, queue: false, mode: Some(MoveMode::Formation) }
        } else {
            Order::Move { units: units.clone(), to, queue: false, mode: Some(MoveMode::Formation) }
        };
        self.act(units, order, key);
    }

    /// Every ship of the fleet that can attacks whatever it finds.
    fn free_attack(&mut self, fleet: &Fleet) {
        let units = self.armed(fleet.ships.iter().copied());
        self.act(units.clone(), Order::AttackAny { units }, Some(OrderKey::AttackAny));
    }

    fn attack(&mut self, units: Vec<EntityId>, target: EntityId) {
        let units = self.armed(units);
        self.act(units.clone(), Order::Attack { units, target }, Some(OrderKey::Attack(target)));
    }

    /// A fraction in [0, 1) from the controller's stream.
    fn fraction(&mut self) -> Fixed {
        fraction(super::draw(self.rng))
    }

    /// `p` moved onto the map and into the height band moves are held in.
    fn on_map(&self, p: Vec3) -> Vec3 {
        on_map(self.bounds, p)
    }
}

/// A fraction in [0, 1) from one draw.
fn fraction(x: u64) -> Fixed {
    Fixed::from_bits((x >> 32) as i64)
}

/// `p` inside `bounds` on every axis.
fn on_map((min, max): (Vec3, Vec3), p: Vec3) -> Vec3 {
    Vec3 { x: p.x.clamp(min.x, max.x), y: p.y.clamp(min.y, max.y), z: p.z.clamp(min.z, max.z) }
}

/// The squared distance from `a` to `b` in x, y and z, in squared fixed-point bits.
fn distance2(a: Vec3, b: Vec3) -> i128 {
    let d = |p: Fixed, q: Fixed| {
        let d = i128::from(p.to_bits()) - i128::from(q.to_bits());
        d * d
    };
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)
}

/// Whether `a` is farther than `r` from `b`.
fn beyond(a: Vec3, b: Vec3, r: i32) -> bool {
    let r = i128::from(Fixed::from_int(r).to_bits());
    distance2(a, b) > r * r
}

/// The point `d` from `from` toward `to`, in x, y and z (`from` when they coincide).
fn toward(from: Vec3, to: Vec3, d: Fixed) -> Vec3 {
    let length = distance2(from, to).unsigned_abs().isqrt() as i128;
    if length == 0 {
        return from;
    }
    let step = |a: Fixed, b: Fixed| {
        let delta = i128::from(b.to_bits()) - i128::from(a.to_bits());
        let moved = delta * i128::from(d.to_bits()) / length;
        Fixed::from_bits((i128::from(a.to_bits()) + moved).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
    };
    Vec3 { x: step(from.x, to.x), y: step(from.y, to.y), z: step(from.z, to.z) }
}

/// A unit's strength toward a fleet's power: its class's `attackPower` times its maximum hull.
fn power(def: &UnitDef) -> Fixed {
    product(def.attack_power.unwrap_or(ROOT_CLASS_VALUE), def.hull)
}

// --- the stage machines ---

fn attack_fleet(fleet: &mut Fleet, fleets: &Fleets, s: &mut Step) {
    let wait = if s.tuning == Tuning::Roots { ROOTS_ATTACK_RALLY_WAIT } else { ATTACK_RALLY_WAIT };
    match fleet.stage {
        Stage::Idle => {
            if fleet.dest.is_some() {
                fleet.stage = Stage::Rally;
                fleet.since = s.clock;
            }
        }
        Stage::Rally => {
            if s.clock.saturating_sub(fleet.since) >= wait {
                fleet.stage = Stage::MoveIn;
                if let Some(dest) = fleet.dest {
                    s.send(fleet, dest, true);
                }
            }
        }
        Stage::MoveIn => {
            if fleet.dest.is_some_and(|dest| moved_in(fleet, dest, s)) {
                fleet.stage = Stage::Attack;
                fleet.since = s.clock;
                s.free_attack(fleet);
            }
        }
        _ => {
            if fleet.ships.iter().any(|&ship| s.live(ship) && fleets.under_attack(ship, s.clock, ATTACK_HIT_WINDOW)) {
                return;
            }
            if s.clock.saturating_sub(fleet.since) > ATTACK_WAIT {
                fleet.stand_down();
            }
        }
    }
}

/// One ship within [`ATTACK_CLOSE_DISTANCE`] of `dest` before a quarter of the fleet is found
/// beyond [`ATTACK_MAX_DISTANCE`] (ships in fleet order).
fn moved_in(fleet: &Fleet, dest: Vec3, s: &Step) -> bool {
    let n = fleet.ships.len() as i64;
    let close_r = i128::from(Fixed::from_int(ATTACK_CLOSE_DISTANCE).to_bits());
    let (mut fails, mut close) = (0i64, false);
    for &ship in &fleet.ships {
        let Some(pos) = s.pos(ship).filter(|_| s.live(ship)) else { continue };
        if beyond(pos, dest, ATTACK_MAX_DISTANCE) {
            fails += 1;
            if fails * ATTACK_FAILURE_SHARE.1 >= n * ATTACK_FAILURE_SHARE.0 {
                return false;
            }
        } else if distance2(pos, dest) < close_r * close_r {
            close = true;
        }
    }
    close
}

/// Whether every live ship of the fleet is within `r` of `at`.
fn gathered(fleet: &Fleet, at: Vec3, r: i32, s: &Step) -> bool {
    fleet.ships.iter().all(|&ship| s.pos(ship).filter(|_| s.live(ship)).is_none_or(|pos| !beyond(pos, at, r)))
}

fn defend_fleet(fleet: &mut Fleet, fleets: &Fleets, s: &mut Step) {
    let Some(dest) = fleet.dest else { return };
    match fleet.stage {
        Stage::Idle => {
            fleet.stage = Stage::Rally;
            fleet.rally = dest;
            s.send(fleet, dest, true);
            fleet.since = s.clock;
        }
        Stage::Rally => {
            if !gathered(fleet, fleet.rally, DEFEND_MAX_RALLY_DISTANCE, s)
                && s.clock.saturating_sub(fleet.since) < DEFEND_MAX_RALLY_TIME
            {
                return;
            }
            fleet.stage = Stage::Defense;
            list_stations(fleet, dest, s, true);
            fleet.moved = s.clock;
            s.free_attack(fleet);
        }
        _ => {
            list_stations(fleet, dest, s, false);
            let hit = fleet.ships.iter().any(|&ship| s.live(ship) && fleets.under_attack(ship, s.clock, DEFEND_HIT_WINDOW));
            if s.clock.saturating_sub(fleet.moved) > DEFEND_WAIT && !hit {
                let point = random_point(dest, s);
                let to = s.on_map(point);
                s.send(fleet, to, false);
                fleet.moved = s.clock;
            }
            let protect = [
                fleet.listed.clone(), s.ships_in(fleet, Bucket::Artillery), s.ships_in(fleet, Bucket::FleetDefense),
                s.ships_in(fleet, Bucket::NonCombat), s.ships_in(fleet, Bucket::Scout), s.ships_in(fleet, Bucket::Combat),
            ];
            let defenders = fleet.ships.clone();
            defend(fleet, fleets, &defenders, &protect, DEFEND_HIT_WINDOW, s);
        }
    }
}

/// A point within [`DEFENSIVE_RADIUS`] of `centre`: a random direction, then a random distance
/// (the engines draw the direction first). How the engines draw a direction was not read; STA64
/// draws one uniformly (interim).
fn random_point(centre: Vec3, s: &mut Step) -> Vec3 {
    let mut direction = None;
    for _ in 0..DIRECTION_TRIES {
        let mut c = || s.fraction() * Fixed::from_int(2) - Fixed::ONE;
        let v = Vec3 { x: c(), y: c(), z: c() };
        let d2 = distance2(v, Vec3::ZERO);
        let one = i128::from(Fixed::ONE.to_bits());
        if d2 > 0 && d2 <= one * one {
            direction = Some(v);
            break;
        }
    }
    let r = s.fraction() * Fixed::from_int(DEFENSIVE_RADIUS);
    match direction {
        Some(v) => toward(centre, Vec3 { x: centre.x + v.x, y: centre.y + v.y, z: centre.z + v.z }, r),
        None => centre,
    }
}

/// The friendly stations (own or allied starbase classes) in the square of [`DEFENSIVE_RADIUS`]
/// around `dest`, every [`DEFEND_STATIONS_RECHECK`] or when `force`d.
fn list_stations(fleet: &mut Fleet, dest: Vec3, s: &Step, force: bool) {
    if !force && s.clock.saturating_sub(fleet.listed_at) < DEFEND_STATIONS_RECHECK {
        return;
    }
    let r = Fixed::from_int(DEFENSIVE_RADIUS);
    fleet.listed = s.view.units.iter().filter(|u| {
        !u.flags.contains(UnitFlags::DYING)
            && s.friendly(u.owner)
            && s.db.unit(u.def).is_some_and(|d| d.is_starbase)
            && (u.pos.x - dest.x).abs() <= r
            && (u.pos.z - dest.z).abs() <= r
    }).map(|u| u.id).collect();
    fleet.listed_at = s.clock;
}

/// Send `defenders` after the attacker of the first unit of the `protect` lists (in order) that
/// was hit within `window`; true once one list has sent them.
fn defend(fleet: &mut Fleet, fleets: &Fleets, defenders: &[EntityId], protect: &[Vec<EntityId>], window: Tick, s: &mut Step) {
    for list in protect {
        for &victim in list {
            if s.live(victim) && fleets.under_attack(victim, s.clock, window) && send_defenders(fleet, fleets, defenders, victim, s) {
                return;
            }
        }
    }
}

/// Send `defenders` after `victim`'s last attacker: a live craft that is no starbase and shows an
/// enemy owner (read from the executable, static).
/// Within [`DEFENDERS_GUARD`] of sending them for the same victim nothing new goes (but the victim
/// counts as answered).
fn send_defenders(fleet: &mut Fleet, fleets: &Fleets, defenders: &[EntityId], victim: EntityId, s: &mut Step) -> bool {
    let Some(&(_, attacker)) = fleets.hits.get(&victim) else { return false };
    let Some(a) = s.view.unit(attacker).filter(|a| !a.flags.contains(UnitFlags::DYING)) else { return false };
    let Some(def) = s.db.unit(a.def) else { return false };
    if EntityKind::of_def(def) != EntityKind::Craft || def.is_starbase {
        return false;
    }
    if fleet.defended.is_some_and(|(v, t)| v == victim && s.clock.saturating_sub(t) < DEFENDERS_GUARD) {
        return true;
    }
    fleet.defended = Some((victim, s.clock));
    if !s.enemy(s.view.perceived_owner(attacker).unwrap_or(a.owner)) {
        return true;
    }
    let hooks = has_the_hooks_planner_changes(s.db.profile());
    let units: Vec<EntityId> = defenders.iter().copied().filter(|&d| {
        s.view.unit(d).is_some_and(|u| {
            !u.flags.contains(UnitFlags::DYING)
                // One repairing another craft stays at it.
                && !s.view.attrs.order_rows.iter().any(|r| r.unit == d && r.repair == RepairJob::RepairingOther)
                // Movement autonomy off keeps a craft out (the engines' test).
                && u.autonomy.is_none_or(|[movement, _]| movement != 0)
        })
            // The Fleet Operations hooks leave out craft on their way to repair.
            && !(hooks && s.view.is_retreating(d))
    }).collect();
    s.attack(units, attacker);
    true
}

fn explore_fleet(fleet: &mut Fleet, s: &mut Step) {
    let Some(dest) = fleet.dest else { return };
    match fleet.stage {
        Stage::Idle => {
            fleet.stage = Stage::Rally;
            fleet.rally = dest;
            s.send(fleet, dest, true);
            fleet.since = s.clock;
        }
        Stage::Rally => {
            if !gathered(fleet, fleet.rally, EXPLORE_MAX_RALLY_DISTANCE, s)
                && s.clock.saturating_sub(fleet.since) < EXPLORE_MAX_RALLY_TIME
            {
                return;
            }
            fleet.stage = Stage::Wait;
            fleet.since = s.clock;
        }
        Stage::Wait => {
            if s.clock.saturating_sub(fleet.since) > EXPLORE_WAIT {
                fleet.stage = Stage::Scout;
                let units = fleet.ships.clone();
                scout(units, s);
            }
        }
        _ => {
            let key = if s.tuning == Tuning::Roots { OrderKey::SearchAndDestroy } else { OrderKey::Scout };
            // Not to a ship on its way to repair, whose order the controller has forgotten: the engines send the
            // order again only to a ship that has stopped.
            let idle: Vec<EntityId> = fleet.ships.iter().copied()
                .filter(|&ship| s.orders.get(&ship) != Some(&key) && !s.view.is_retreating(ship)).collect();
            scout(idle, s);
        }
    }
}

/// Send `units` scouting; Roots: searching and destroying (read from the Roots executable,
/// static).
fn scout(units: Vec<EntityId>, s: &mut Step) {
    if s.tuning == Tuning::Roots {
        s.act(units.clone(), Order::SearchAndDestroy { units }, Some(OrderKey::SearchAndDestroy));
    } else {
        s.act(units.clone(), Order::Scout { units }, Some(OrderKey::Scout));
    }
}

fn siege_fleet(fleet: &mut Fleet, fleets: &Fleets, s: &mut Step) {
    let Some(dest) = fleet.dest else { return };
    let (max_time, max_distance) = if s.tuning == Tuning::Roots {
        (ROOTS_SIEGE_MAX_RALLY_TIME, ROOTS_SIEGE_MAX_RALLY_DISTANCE)
    } else {
        (SIEGE_MAX_RALLY_TIME, SIEGE_MAX_RALLY_DISTANCE)
    };
    match fleet.stage {
        Stage::Idle | Stage::Defense => rally_siege(fleet, dest, s),
        Stage::Rally => {
            if gathered(fleet, fleet.rally, max_distance, s) || s.clock.saturating_sub(fleet.since) >= max_time {
                fleet.stage = Stage::Breach;
                list_defences(fleet, s, true);
            }
        }
        Stage::Breach => {
            list_defences(fleet, s, false);
            if fleet.listed.is_empty() {
                fleet.stage = Stage::Attack;
                s.send(fleet, dest, true);
            }
            let artillery = s.ships_in(fleet, Bucket::Artillery);
            let combat = s.ships_in(fleet, Bucket::Combat);
            if !artillery.is_empty() {
                take_out_next(fleet, &artillery, s);
            } else if !combat.is_empty() {
                take_out_next(fleet, &combat, s);
            } else {
                fleet.stage = Stage::Defense;
            }
            siege_defend(fleet, fleets, s);
        }
        _ => {
            list_defences(fleet, s, false);
            if !fleet.listed.is_empty() {
                let artillery = s.ships_in(fleet, Bucket::Artillery);
                let list = if artillery.is_empty() { s.ships_in(fleet, Bucket::Combat) } else { artillery };
                if !list.is_empty() {
                    take_out_next(fleet, &list, s);
                }
            }
            siege_defend(fleet, fleets, s);
        }
    }
}

/// The rally point: [`SIEGE_RALLY_DISTANCE`] out from the destination toward the fleet's first
/// live ship.
fn rally_siege(fleet: &mut Fleet, dest: Vec3, s: &mut Step) {
    let first = fleet.ships.iter().copied().find(|&ship| s.live(ship)).and_then(|ship| s.pos(ship));
    fleet.rally = first.map_or(dest, |p| toward(dest, p, Fixed::from_int(SIEGE_RALLY_DISTANCE)));
    fleet.stage = Stage::Rally;
    s.send(fleet, fleet.rally, true);
    fleet.since = s.clock;
}

/// The enemy stations (starbase classes) in the square of the rally distance plus
/// [`SIEGE_TURRET_BUFFER`] around the rally point, nearest the rally point first, every recheck
/// time or when `force`d. The engines' two round tests compare a distance with a squared radius
/// and so pass everything the square holds (bug-compatible). They ask the station's real owner, so a
/// disguise does not spare it (read from the executable, static). One under construction takes no attack order.
fn list_defences(fleet: &mut Fleet, s: &mut Step, force: bool) {
    let recheck = if s.tuning == Tuning::Roots { ROOTS_SIEGE_RECHECK } else { SIEGE_RECHECK };
    if !force && s.clock.saturating_sub(fleet.listed_at) < recheck {
        return;
    }
    let r = Fixed::from_int(SIEGE_RALLY_DISTANCE + SIEGE_TURRET_BUFFER);
    let rally = fleet.rally;
    let mut found: Vec<(i128, EntityId)> = s.view.units.iter().filter(|u| {
        !u.flags.contains(UnitFlags::DYING)
            && super::finished(u)
            && s.enemy(u.owner)
            && s.db.unit(u.def).is_some_and(|d| d.is_starbase)
            && (u.pos.x - rally.x).abs() <= r
            && (u.pos.z - rally.z).abs() <= r
    }).map(|u| (distance2(rally, u.pos), u.id)).collect();
    found.sort_unstable();
    fleet.listed = found.into_iter().map(|(_, id)| id).collect();
    fleet.next_target = 0;
    release_spotter(fleet, s);
    fleet.ordered = false;
    fleet.listed_at = s.clock;
}

/// The fleet's spotter is one no longer. A ship that went to green alert for the role (one that cloaks, [`spot`])
/// goes back to red, the level a computer seat's ships have otherwise: at green it would not fire again for the rest
/// of the match (STA64's own rule: the seat sets no other level, so red is the one it had).
fn release_spotter(fleet: &mut Fleet, s: &mut Step) {
    let Some((ship, _)) = fleet.spotter.take() else { return };
    if s.live(ship) && s.def(ship).is_some_and(|d| sta_sim::specials::cloak_def(s.db, d).is_some()) {
        s.act(vec![ship], Order::Alert { units: vec![ship], level: AlertState::Red }, None);
    }
}

/// The next station of the list: skipped once dead, spotted when the team does not see it, and
/// attacked once by `ships` (not the spotter).
fn take_out_next(fleet: &mut Fleet, ships: &[EntityId], s: &mut Step) {
    if fleet.listed.is_empty() || ships.is_empty() {
        return;
    }
    if fleet.next_target >= fleet.listed.len() {
        list_defences(fleet, s, true);
        return;
    }
    let target = fleet.listed[fleet.next_target];
    if !s.live(target) {
        fleet.next_target += 1;
        release_spotter(fleet, s);
        fleet.ordered = false;
        return;
    }
    spot(fleet, target, s);
    if !fleet.ordered {
        let spotter = fleet.spotter.map(|(ship, _)| ship);
        let units: Vec<EntityId> = ships.iter().copied().filter(|&ship| s.live(ship) && Some(ship) != spotter).collect();
        s.attack(units, target);
        fleet.ordered = true;
    }
}

/// Send a spotter toward `target` when the team does not see the ground under its middle (read from the
/// executable, static), which artillery fires at; a large target can be seen before that: the first live ship of the
/// fleet's scouts, then its non-combat, combat, fleet-defence and artillery ships, to the point
/// its sensor range less [`SIEGE_SPOTTING_BUFFER`] short of the target. A spotter that can cloaks for it and goes to
/// green alert, until the role ends ([`release_spotter`]).
fn spot(fleet: &mut Fleet, target: EntityId, s: &mut Step) {
    if s.pos(target).is_some_and(|at| s.view.spot_in_sight(s.seat, at)) {
        return;
    }
    if fleet.spotter.is_some_and(|(ship, t)| t == target && s.live(ship) && fleet.ships.contains(&ship)) {
        return;
    }
    // A spotter for another target, or one that left the fleet, is one no longer.
    release_spotter(fleet, s);
    let order = [Bucket::Scout, Bucket::NonCombat, Bucket::Combat, Bucket::FleetDefense, Bucket::Artillery];
    let Some(ship) = order.iter().flat_map(|&b| s.ships_in(fleet, b)).find(|&ship| s.live(ship)) else { return };
    let (Some(from), Some(at)) = (s.pos(ship), s.pos(target)) else { return };
    let range = s.def(ship).map_or(Fixed::ZERO, |d| d.sensor) - Fixed::from_int(SIEGE_SPOTTING_BUFFER);
    let to = toward(at, from, range);
    fleet.spotter = Some((ship, target));
    if s.def(ship).is_some_and(|d| sta_sim::specials::cloak_def(s.db, d).is_some()) {
        s.act(vec![ship], Order::Cloak { units: vec![ship], on: true }, None);
        s.act(vec![ship], Order::Alert { units: vec![ship], level: AlertState::Green }, None);
    }
    s.act(vec![ship], Order::move_to(vec![ship], to, false), Some(OrderKey::Move(to.x.to_bits(), to.z.to_bits())));
}

/// A siege fleet's combat ships answer hits on its artillery, fleet-defence, non-combat, combat
/// and scout ships, in that order, within [`SIEGE_HIT_WINDOW`].
fn siege_defend(fleet: &mut Fleet, fleets: &Fleets, s: &mut Step) {
    let defenders = s.ships_in(fleet, Bucket::Combat);
    let protect = [
        s.ships_in(fleet, Bucket::Artillery), s.ships_in(fleet, Bucket::FleetDefense), s.ships_in(fleet, Bucket::NonCombat),
        defenders.clone(), s.ships_in(fleet, Bucket::Scout),
    ];
    defend(fleet, fleets, &defenders, &protect, SIEGE_HIT_WINDOW, s);
}

impl SkirmishController {
    fn step<'a>(&'a mut self, view: &'a WorldView) -> Option<(Step<'a>, &'a mut Fleets)> {
        let me = view.player(self.cfg.player)?;
        let fleets = self.fleets.as_mut()?;
        let map = self.cfg.map.as_ref()?;
        // The band of the match's map depth, as the simulation clamps to it (the view carries the depth the match counts).
        let (floor, ceiling) = self.cfg.content.rules().overview.combat_height_band(view.attrs.map_depth);
        let (mut min, mut max) = map.bounds;
        min.y = min.y.max(floor);
        max.y = max.y.min(ceiling).max(min.y);
        let seat = self.cfg.player;
        let step = Step {
            view,
            db: &self.cfg.content,
            seat,
            relations: &me.relations,
            clock: view.clock,
            bounds: (min, max),
            orders: &self.orders,
            tuning: Tuning::of(self.cfg.content.profile()),
            rng: &mut self.rng,
            acts: Vec::new(),
        };
        Some((step, fleets))
    }

    fn give(&mut self, tick: Tick, acts: Vec<Act>, out: &mut Vec<Command>) {
        for a in acts {
            self.issue(tick, out, a.units, a.order, a.key, None);
        }
    }

    /// The fleets' upkeep for the tick `view` closes, whatever the seat's strategy does: the hits
    /// of the last tick, exploration failures, and the strike-force draw of the seat's craft that
    /// are finished now (outside missions).
    pub(crate) fn observe_fleets(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        let seat = self.cfg.player;
        let Some(fleets) = self.fleets.as_mut() else { return };
        fleets.note_hits(&self.cfg.content, view, events);
        // Roots: a craft running the colony ship controller leaves its AI fleet when it takes a
        // colonize order, from whoever gave it. Stock and the Fleet Operations engines keep it in
        // the fleet (read from the executables, static). STA64 keeps a strike-force member's mark
        // (whether the engine's mark is more than the fleet was not read; interim).
        if Tuning::of(self.cfg.content.profile()) == Tuning::Roots {
            for e in events {
                let SimEvent::Ordered { units, kind: sta_sim::OrderedKind::Colonize, .. } = e else { continue };
                for &id in units {
                    let colony_ship = view.unit(id).and_then(|u| self.cfg.content.unit(u.def)).is_some_and(|d| d.controller == Some(UnitController::ColonyShip));
                    if colony_ship {
                        fleets.leave(id);
                    }
                }
            }
        }
        // A ship of an explore fleet whose move the game gave up on (no way there) counts a
        // failure at the fleet's destination: the engines count one where an explore-goal craft
        // finds no path. STA64's signal is its stuck-order watch (interim).
        for e in events {
            if let SimEvent::OrderAbandoned { id } = e
                && let Some(dest) = fleets.fleet_of(*id).filter(|f| f.kind == FleetKind::Explore && f.stage == Stage::Rally).and_then(|f| f.dest)
                && let Some(map) = self.strategic.as_mut()
            {
                map.add_exploration_failure(dest);
            }
        }
        let from = view.units.partition_point(|u| u.id <= fleets.newest);
        for u in &view.units[from..] {
            fleets.newest = u.id;
            if u.owner == seat {
                fleets.unborn.insert(u.id);
            }
        }
        let finished: Vec<EntityId> = fleets.unborn.iter().copied().filter(|&id| {
            view.unit(id).is_some_and(|u| u.owner == seat && super::finished(u))
        }).collect();
        fleets.unborn.retain(|&id| view.unit(id).is_some_and(|u| u.owner == seat && !super::finished(u)));
        for id in finished {
            self.first_finished(view, id, out);
        }
    }

    /// The draws a craft of a skirmish seat takes when it is first finished, in the engines'
    /// order: a scout-flagged craft's patrol draw, then every craft's strike-force draw.
    fn first_finished(&mut self, view: &WorldView, id: EntityId, out: &mut Vec<Command>) {
        if !self.instant_action {
            return;
        }
        let Some(u) = view.unit(id) else { return };
        let db = std::sync::Arc::clone(&self.cfg.content);
        let Some(def) = db.unit(u.def) else { return };
        let kind = EntityKind::of_def(def);
        if !matches!(kind, EntityKind::Craft | EntityKind::Station) {
            return;
        }
        if kind == EntityKind::Craft && def.raw.bool("scout") == Some(true) && !self.scout_draws.contains_key(&id) {
            let one_in = u64::from(self.cfg.params.scout_one_in.max(1));
            let drawn = self.next_u64().is_multiple_of(one_in);
            self.scout_draws.insert(id, drawn);
        }
        let ratio = self.cfg.params.plan.values().fleet_ai_ratio;
        let joins = fraction(self.next_u64()) < ratio
            && self.scout_draws.get(&id) != Some(&true)
            && !def.is_starbase
            && super::role_of(&db, u.def) == super::Role::Warship;
        if !joins {
            return;
        }
        let follow = self.join_strike_force(id);
        self.reserve(view, id, out);
        if let Some(to) = follow {
            let units = vec![id];
            let key = Some(OrderKey::Move(to.x.to_bits(), to.z.to_bits()));
            self.issue(view.tick, out, units.clone(), Order::MoveWarp { units, to, queue: false, mode: None }, key, None);
        }
    }

    /// `ship` joins the newest strike force with room, else a new one; a committed force's
    /// newcomer sets off after it.
    fn join_strike_force(&mut self, ship: EntityId) -> Option<Vec3> {
        let fleets = self.fleets.as_mut()?;
        let room = fleets.fleets.iter().rposition(|f| f.strike.is_some() && f.ships.len() < STRIKE_FORCE_SIZE);
        let follow = room.and_then(|i| {
            let f = &fleets.fleets[i];
            f.strike.filter(|s| s.committed).and(f.dest)
        });
        match room {
            Some(i) => {
                fleets.leave(ship);
                fleets.fleets[i].ships.push(ship);
            }
            None => {
                fleets.found(FleetKind::Attack, &[ship], true);
            }
        }
        fleets.strike_members.insert(ship);
        if let Some(goals) = self.goals.as_mut() {
            goals.untag(ship);
        }
        follow
    }

    /// Turn the goals carried out in this step into fleets (and escort orders).
    pub(super) fn carry_out(&mut self, view: &WorldView, executions: &[Execution], out: &mut Vec<Command>) {
        let tick = view.tick;
        let mut acts = Vec::new();
        {
            let Some((mut s, fleets)) = self.step(view) else { return };
            for e in executions {
                let Some(kind) = FleetKind::for_goal(e.kind) else {
                    for &ship in &e.ships {
                        fleets.leave(ship);
                    }
                    // A plain go-to on the escorted craft, not a guard order (read from the executable, static).
                    if let Some(to) = e.escorted.filter(|&w| s.live(w)).and_then(|w| s.pos(w)) {
                        let key = OrderKey::Move(to.x.to_bits(), to.z.to_bits());
                        let units: Vec<EntityId> = e.ships.iter().copied().filter(|ship| s.orders.get(ship) != Some(&key)).collect();
                        s.act(units.clone(), Order::move_to(units, to, false), Some(key));
                    }
                    continue;
                };
                let (min, max) = s.bounds;
                let height = max.y - min.y;
                let quarter = height / Fixed::from_int(4);
                let y = min.y + quarter + product(s.fraction(), height / Fixed::from_int(2));
                let dest = s.on_map(Vec3 { y, ..e.to });
                let i = fleets.found(kind, &e.ships, false);
                fleets.fleets[i].dest = Some(dest);
            }
            acts.append(&mut s.acts);
        }
        self.give(tick, acts, out);
    }

    /// The strike-force pass of a planning step: the kept goals' first attack and attack-base
    /// goals take the strike forces, in turn.
    pub(super) fn strike_pass(&mut self, view: &WorldView) {
        let (Some(goals), Some(fleets)) = (self.goals.as_ref(), self.fleets.as_mut()) else { return };
        let db = &self.cfg.content;
        let mut targets = goals.kept().take(STRIKE_TOP_GOALS).filter_map(|id| goals.goal(id))
            .filter(|g| matches!(g.kind, GoalKind::AttackBase | GoalKind::Attack))
            .map(|g| (g.pos, g.priority(), g.needed().defense));
        let Some(mut target) = targets.next() else { return };
        let power_of = |f: &Fleet| f.ships.iter().filter_map(|&s| view.unit(s)).filter_map(|u| db.unit(u.def))
            .fold(Fixed::ZERO, |a, d| a + power(d));
        let mut sent = Fixed::ZERO;
        for f in fleets.fleets.iter_mut() {
            let Some(strike) = f.strike else { continue };
            let (pos, raw, need) = target;
            if !strike.committed || below_retask(strike.priority, raw) {
                f.stand_down();
                f.dest = Some(pos);
                f.strike = Some(Strike { committed: true, priority: Some(raw) });
                sent = sent + power_of(f);
            }
            if sent > need {
                let Some(next) = targets.next() else { return };
                target = next;
                sent = Fixed::ZERO;
            }
        }
    }

    /// Every fleet's step (on each AI step, whatever the seat's strategy does).
    pub(super) fn run_fleets(&mut self, view: &WorldView, out: &mut Vec<Command>) {
        if !view.clock.is_multiple_of(AI_STEP_TICKS) {
            return;
        }
        let tick = view.tick;
        let mut acts = Vec::new();
        {
            let Some((mut s, fleets)) = self.step(view) else { return };
            fleets.fleets.retain(|f| !f.ships.is_empty());
            let mut list = std::mem::take(&mut fleets.fleets);
            for f in &mut list {
                let seat = s.seat;
                // A ship a mission flags special forces leaves its fleet: the script controls it
                // (STA64's rule; what the engines do with such a ship in a fleet was not
                // established, interim). A strike force's ships are special forces themselves, and
                // its steps do not ask for the flag (read from the executable, static).
                f.ships.retain(|&ship| {
                    s.view.unit(ship).is_some_and(|u| u.owner == seat && !u.flags.contains(UnitFlags::DYING))
                        && (!s.view.is_special_forces(ship) || fleets.strike_members.contains(&ship))
                });
                if let Some(strike) = f.strike.as_mut()
                    && f.stage == Stage::Idle
                    && f.dest.is_none()
                {
                    *strike = Strike { committed: false, priority: None };
                }
                match f.kind {
                    FleetKind::Attack => attack_fleet(f, fleets, &mut s),
                    FleetKind::Defend => defend_fleet(f, fleets, &mut s),
                    FleetKind::Explore => explore_fleet(f, &mut s),
                    FleetKind::Siege => siege_fleet(f, fleets, &mut s),
                }
            }
            list.append(&mut fleets.fleets);
            fleets.fleets = list;
            fleets.strike_members.retain(|&ship| s.view.unit(ship).is_some_and(|u| u.owner == s.seat));
            give_back(fleets, &mut s);
            acts.append(&mut s.acts);
        }
        self.give(tick, acts, out);
    }

    /// The seat's fleets, if it keeps a strategic planner.
    pub fn fleets(&self) -> Option<&Fleets> {
        self.fleets.as_ref()
    }
}

/// A ship that an order called off its repair trip keeps the trip's mark: it does not leave for repair again and no
/// goal takes it ([`WorldView::is_trip_marked`]). In the engines it stays so for the rest of the match once its fleet
/// gives no more orders. STA64's own, an accepted difference: such a ship with nothing to do, whose fleet has ended
/// ([`ended`]) or which is in no fleet, leaves the fleet and is ordered to a yard. The order ends the mark, whether or
/// not a yard takes the ship, so the goals take it again and it can leave for repair as before. A ship that is
/// special forces is left alone: a mission's script has it, or the seat took it out of its planner for good, and the
/// mark changes nothing for it while it is flagged (clearing the flag ends the mark).
fn give_back(fleets: &mut Fleets, s: &mut Step) {
    let back: Vec<EntityId> = s.view.trip_marked.iter().copied().filter(|&ship| {
        s.view.unit(ship).is_some_and(|u| u.owner == s.seat && !u.flags.contains(UnitFlags::DYING))
            && !s.view.is_retreating(ship)
            && !s.view.is_busy(ship)
            && !s.view.is_special_forces(ship)
            && !fleets.strike_members.contains(&ship)
            && fleets.fleet_of(ship).is_none_or(|fleet| ended(fleet, &*s))
    }).collect();
    for ship in back {
        fleets.leave(ship);
        s.acts.push(Act { units: vec![ship], order: Order::Repair { units: vec![ship], yard: None }, key: None });
    }
}

/// Whether `fleet` has ended for [`give_back`]: it is no strike force, and it stands idle with nowhere to go (an attack
/// fleet after its attack), or every live ship left in it carries the mark of a repair trip (the goals have taken its
/// other ships for new fleets and can take none of these).
fn ended(fleet: &Fleet, s: &Step) -> bool {
    fleet.strike.is_none()
        && (fleet.stage == Stage::Idle && fleet.dest.is_none()
            || fleet.ships.iter().all(|&ship| !s.live(ship) || s.view.is_trip_marked(ship)))
}

/// Whether a committed strike force sent at `priority` is sent again to a goal of priority `raw`:
/// when four fifths of `raw` is above it (`None` stands below every positive number).
fn below_retask(priority: Option<i32>, raw: i32) -> bool {
    let scaled = i64::from(raw) * STRIKE_RETASK.0;
    match priority {
        None => scaled > 0,
        Some(p) => i64::from(p) * STRIKE_RETASK.1 < scaled,
    }
}

#[cfg(test)]
#[path = "fleets_tests.rs"]
mod tests;
