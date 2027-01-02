//! The Armada II family computer player's goals and the scheduler that pairs its ships with them
//! (the third part of the strategic planner). Every rule here is read from the executable (stock
//! Armada II), static, unless a line says otherwise; the Fleet Operations hooks (3.x, 4) and
//! Roots change no goal or scheduler routine (no patch site, static), apart from Roots' agent
//! admission ([`super::roots_no_ai_agent`]).
//!
//! The goals produce paired ships and carried-out goals ([`Execution`]); the fleets
//! ([`super::fleets`]) turn those into orders. A ship carries the kind of the goal it was last
//! carried out for ([`Goals::tag`]) until the scheduler releases it.
//!
//! # Goals
//!
//! When the seat's controller is made, five goals are laid on each cell of the goal grid (the
//! strategic map settings' `goal_map_resolution`), cells in rows of increasing z, columns of
//! increasing x, and per cell in the order attack base, attack, defend, explore, resource
//! ([`CELL_KINDS`]). They are never removed. A goal's position is its cell's centre counted from
//! the map's *smallest* z, while the strategic map counts its rows from the *largest* z: where the
//! map's depth is not a whole number of goal cells, goals near the edges read a neighbouring map
//! cell, and the map cells along the smallest z have no goal of their own. The engines do so
//! (bug-compatible).
//!
//! Each own freighter, construction rig and cargo ship gets an escort goal when it appears; the
//! goal is removed once the craft is gone. Every other own craft or station whose class is not
//! a starbase becomes an agent: a squad of one ship. A unit that comes to the seat later (taken
//! over) is neither.
//!
//! # Priorities
//!
//! Each goal's raw priority ([`raw_priority`]) starts from the cell's distance to the nearest
//! enemy station times `distance_from_enemy_priority_modifier`, plus the distance to the nearest
//! own station times `distance_from_home_priority_modifier` (whole numbers), and adds per kind:
//!
//! - **attack base** (explored cells): the loss log times `avoid_danger_priority_modifier`, the
//!   enemy stations times `attack_enemy_base_priority`, the resources times `resource_priority`,
//!   *minus* the enemy craft times `attack_troops_priority`, the summed `intrinsicValue` times
//!   `intrinsic_value_bonus`;
//! - **attack** (explored cells without enemy stations): the loss log, resources and enemy craft
//!   terms (craft added), the spread threat times `threatModifier`, and the `intrinsicValue` term;
//! - **defend**: *minus* the loss log term, the own stations times `defend_priority`, the
//!   resources, enemy craft and threat terms;
//! - **explore** (cells to explore next): `exploration_priority` minus the cell's exploration
//!   failures times `explorationFailurePenalty`;
//! - **resource** (explored cells): the loss log, resources and enemy craft terms;
//! - **escort**: at the escorted craft's position now, `escort_priority`;
//!
//! and `perimeter_priority` when the cell's distance to the own stations is one. A goal that is
//! done (no enemy station, no enemy craft, no own station, nothing to explore, no resources, the
//! escorted craft gone), or whose cell the kind does not apply to, has no priority ([`BAD`]).
//!
//! # Needed force
//!
//! A goal is satisfied when its ships number at least the plan's `min_attack_force` (attack and
//! attack base), `min_defense_force`, `min_resource_force`, `min_escort_force` or
//! `min_exploration_force`, and, for attack, attack base, defend and resource goals, their summed
//! `attackPower` times maximum hull reaches the cell's spread threat times
//! `max_matching_force_ratio`. There is no ceiling.
//!
//! # The scheduler
//!
//! On the team's slot of every recompute period (the map pass's step, [`super::strategic_map::map_pass_due`])
//! and only while the seat's strategy runs:
//!
//! 1. squads lose lost ships and the empty ones go; new squads join and are paired with every
//!    goal kept last time;
//! 2. every goal's priority and needed force are worked out, and the goals sorted by priority,
//!    highest first, ties keeping the order they had (a stable sort; the first time, creation
//!    order);
//! 3. per goal kind, the first `MAX_EVAL_<kind>` goals that have a priority are kept (in kind
//!    class order: attack kinds, then defend, escort and resource, then explore); the rest drop
//!    their pairings and move to the back; a newly kept goal is paired with every squad;
//! 4. every ship is released, each pairing's value worked out again, and the pairings sorted by
//!    value, highest first (stable; a pairing made later stands before older ones of equal value).
//!
//! A pairing's value is the mean, cut to a whole number, over its squad's ships that may take a
//! goal, of the goal's priority plus the ships' distance to the goal (x, y and z summed) times
//! `distance_from_goal_match_modifier`, cut, plus one. A ship takes no goal while it is special
//! forces, an idle scout, on its way to repair, not finished, or an evolver (and stations never
//! do).
//!
//! On the five AI steps of each period starting at five times the team's number
//! ([`matching_due`]), the pairings are walked in order: a goal whose kind has carried out
//! `MAX_EXEC_<kind>` goals this period releases its ships and is passed over; otherwise every free
//! ship of the pairing's squad joins the goal (whole squads), and a goal that is now satisfied is
//! carried out (defend and escort goals with any ships). A carried-out goal that is done hands its
//! ships back as one new squad. After each walk the partly filled goal with the lowest priority
//! releases its ships.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, PlayerId, Tick, Vec3};
use sta_sim::view::{UnitFlags, WorldView};
use sta_sim::world::EntityKind;

use super::plan::{GoalKind, Plan, PlanValues};
use super::strategic_map::{AI_STEP_TICKS, ROOT_CLASS_VALUE, StrategicMap, map_pass_due};
use super::SkirmishController;

/// The priority of a goal no ship may take: the smallest 32-bit number (an engine constant; read
/// from the executable, static). A computed priority out of the 32-bit range comes out as it too,
/// as the engines' conversion gives it.
pub const BAD: i32 = i32::MIN;

/// The priority a partly filled goal must be below to be released after a matching walk (an
/// engine constant, the largest 32-bit number; read from the executable, static).
const MAX_PRIORITY: i32 = i32::MAX;

/// AI steps per team in the matching window: team `t` pairs ships on the steps of each period
/// from `t` times this on (an engine constant; read from the executable, static).
pub const MATCHING_STEPS: u64 = 5;

/// The goals laid on each goal cell, in the engines' creation order.
pub const CELL_KINDS: [GoalKind; 5] =
    [GoalKind::AttackBase, GoalKind::Attack, GoalKind::Defend, GoalKind::Explore, GoalKind::Resource];

/// The class list a kind's goals are sorted in: attack kinds, then defend, escort and resource,
/// then explore (the engines' goal classes, in their order).
fn class_of(kind: GoalKind) -> usize {
    match kind {
        GoalKind::AttackBase | GoalKind::Attack => 0,
        GoalKind::Defend | GoalKind::Escort | GoalKind::Resource => 1,
        GoalKind::Explore => 2,
    }
}

/// Defend and escort goals are carried out with whatever ships they have, again each time ships
/// join; the others wait until satisfied.
fn incremental(kind: GoalKind) -> bool {
    matches!(kind, GoalKind::Defend | GoalKind::Escort)
}

/// Whether team `player`'s ships are paired with goals on `clock`: on the first tick of each AI
/// step whose count, modulo the period, divided by [`MATCHING_STEPS`], is the team's number. A
/// period too short to reach the window never pairs (as in the engines).
pub fn matching_due(clock: Tick, period: i32, player: PlayerId) -> bool {
    let period = u64::from(period.unsigned_abs());
    period != 0
        && clock.is_multiple_of(AI_STEP_TICKS)
        && (clock / AI_STEP_TICKS) % period / MATCHING_STEPS == u64::from(player.0) + 1
}

/// A force: how many ships, and their summed `attackPower` times maximum hull and summed
/// `intrinsicValue`. (The engines' record has a fourth part, attack strength, that is zero on both
/// sides of every test.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strength {
    /// A 16-bit count in the engines.
    pub count: i16,
    pub defense: Fixed,
    pub value: Fixed,
}

impl Strength {
    /// Every part at least `needed`'s. The needed value is always zero, so a force whose summed
    /// `intrinsicValue` is negative never satisfies a goal (as in the engines).
    pub fn covers(&self, needed: &Strength) -> bool {
        self.count >= needed.count && self.defense >= needed.defense && self.value >= needed.value
    }

    fn add(&mut self, other: &Strength) {
        self.count = self.count.wrapping_add(other.count);
        self.defense = sum(self.defense, other.defense);
        self.value = sum(self.value, other.value);
    }

    fn take(&mut self, other: &Strength) {
        self.count = self.count.wrapping_sub(other.count);
        self.defense = sum(self.defense, -other.defense);
        self.value = sum(self.value, -other.value);
    }
}

fn sum(a: Fixed, b: Fixed) -> Fixed {
    let s = i128::from(a.to_bits()) + i128::from(b.to_bits());
    Fixed::from_bits(s.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

pub(super) fn product(a: Fixed, b: Fixed) -> Fixed {
    let p = (i128::from(a.to_bits()) * i128::from(b.to_bits())) >> 32;
    Fixed::from_bits(p.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

/// A sum of priority terms, in 32.32 bits wide enough for any term.
#[derive(Clone, Copy)]
struct Acc(i128);

impl Acc {
    fn whole(v: i32) -> Acc {
        Acc(i128::from(v) << 32)
    }

    /// A map value times a whole-number plan key.
    fn times(v: Fixed, k: i32) -> Acc {
        Acc(i128::from(v.to_bits()) * i128::from(k))
    }

    /// A map value times a fractional plan key.
    fn times_fixed(v: Fixed, k: Fixed) -> Acc {
        Acc((i128::from(v.to_bits()) * i128::from(k.to_bits())) >> 32)
    }

    fn plus(self, other: Acc) -> Acc {
        Acc(self.0.saturating_add(other.0))
    }

    fn minus(self, other: Acc) -> Acc {
        Acc(self.0.saturating_sub(other.0))
    }

    /// Cut toward zero to a 32-bit whole number; out of range is [`BAD`] (the engines'
    /// conversion).
    fn cut(self) -> i32 {
        i32::try_from(self.0 / (1 << 32)).unwrap_or(BAD)
    }
}

/// What the scheduler needs of a unit, from the view of the step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub pos: Vec3,
    /// Present and not dying.
    pub live: bool,
    /// The seat's own.
    pub ours: bool,
    /// May take a goal now: not special forces, an idle scout, on its way to repair, marked by a repair trip or
    /// unfinished. The class part ([`Agent::bids`]) is checked separately.
    pub free: bool,
}

/// The units of the step by id.
pub type Sight = BTreeMap<EntityId, Seen>;

/// One goal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub kind: GoalKind,
    /// The cell centre; an escort goal's craft's position when the goal was made.
    pub pos: Vec3,
    /// The craft an escort goal escorts.
    pub escorted: Option<EntityId>,
    /// The last priority worked out ([`BAD`] at first).
    raw: i32,
    needed: Strength,
    committed: Strength,
    /// Ships committed, in the order they joined.
    ships: Vec<EntityId>,
    /// Found done since the priority pass (the engines keep the answer until then).
    done: bool,
    /// Carried out this period.
    executed: bool,
    /// Released this period for its kind's execution limit.
    held_back: bool,
}

impl Goal {
    fn new(kind: GoalKind, pos: Vec3, escorted: Option<EntityId>) -> Goal {
        Goal {
            kind, pos, escorted, raw: BAD, needed: Strength::default(), committed: Strength::default(),
            ships: Vec::new(), done: false, executed: false, held_back: false,
        }
    }

    pub fn priority(&self) -> i32 {
        self.raw
    }

    pub fn needed(&self) -> Strength {
        self.needed
    }

    pub fn committed(&self) -> Strength {
        self.committed
    }

    /// The ships committed, in the order they joined.
    pub fn ships(&self) -> &[EntityId] {
        &self.ships
    }

    pub fn satisfied(&self) -> bool {
        self.committed.covers(&self.needed)
    }

    fn undercommitted(&self) -> bool {
        !self.satisfied() && !self.ships.is_empty()
    }
}

/// One ship the scheduler may assign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Agent {
    /// Committed to a goal.
    used: bool,
    /// Its class may take goals at all: a craft (not a station) that is not an evolver.
    bids: bool,
    strength: Strength,
}

/// Ships that bid together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Squad {
    id: u32,
    ships: Vec<EntityId>,
}

/// One ship's part of a pairing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Member {
    ship: EntityId,
    value: i32,
    committed: bool,
}

/// A squad paired with a goal (the engines' plan).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Pairing {
    /// Creation order: the order a goal's pairings are walked when it hands its ships back.
    serial: u32,
    squad: u32,
    goal: u32,
    value: i32,
    /// By value, highest first.
    members: Vec<Member>,
}

/// A goal carried out: the ships the fleets part will send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Execution {
    pub goal: u32,
    pub kind: GoalKind,
    /// The goal's position; an escort goal's ships go to [`Execution::escorted`] instead.
    pub to: Vec3,
    pub escorted: Option<EntityId>,
    /// The goal's ships still alive, in the order they joined.
    pub ships: Vec<EntityId>,
    pub clock: Tick,
}

/// The result of carrying out a goal.
#[derive(PartialEq, Eq)]
enum Outcome {
    /// Not satisfied (nothing happens), or carried out and not done.
    Going,
    /// Carried out and done: its ships form a new squad.
    Done,
}

/// What the scheduler reads during a step.
pub struct Ctx<'a> {
    pub map: &'a StrategicMap,
    pub plan: &'a Plan,
    pub sight: &'a Sight,
    pub clock: Tick,
}

impl Ctx<'_> {
    fn values(&self) -> &PlanValues {
        self.plan.values()
    }
}

/// `pos` moved inside the map's bounds in x and z.
fn on_map((min, max): (Vec3, Vec3), pos: Vec3) -> Vec3 {
    Vec3 { x: pos.x.clamp(min.x, max.x), y: pos.y, z: pos.z.clamp(min.z, max.z) }
}

/// The raw priority of a goal of `kind` at `at` (a cell centre, or an escorted craft's position),
/// [`BAD`] where the kind does not apply. Whether the goal is done is the caller's test.
pub fn raw_priority(kind: GoalKind, at: Vec3, map: &StrategicMap, plan: &PlanValues) -> i32 {
    let home = map.distance_to_own_empire(at);
    let base = map.distance_to_enemy_empire(at).wrapping_mul(plan.distance_from_enemy_priority_modifier)
        .wrapping_add(home.wrapping_mul(plan.distance_from_home_priority_modifier));
    let mut acc = Acc::whole(base);
    let danger = Acc::times(map.death_differential_at(at), plan.avoid_danger_priority_modifier);
    let resources = Acc::times(Fixed::from_int(map.resources_at(at)), plan.resource_priority);
    let troops = Acc::times(Fixed::from_int(map.enemy_craft_at(at)), plan.attack_troops_priority);
    let threat = Acc::times_fixed(map.threat_at(at), plan.threat_modifier);
    let worth = Acc::times(map.intrinsic_value_at(at), plan.intrinsic_value_bonus);
    match kind {
        GoalKind::AttackBase => {
            if !map.is_explored(at) {
                return BAD;
            }
            let bases = Acc::whole(map.enemy_stations_at(at).wrapping_mul(plan.attack_enemy_base_priority));
            acc = acc.plus(danger).plus(bases).plus(resources).minus(troops).plus(worth);
        }
        GoalKind::Attack => {
            if !map.is_explored(at) || map.enemy_stations_at(at) > 0 {
                return BAD;
            }
            acc = acc.plus(danger).plus(resources).plus(troops).plus(threat).plus(worth);
        }
        GoalKind::Defend => {
            let own = Acc::whole(map.own_stations_at(at).wrapping_mul(plan.defend_priority));
            acc = acc.minus(danger).plus(own).plus(resources).plus(troops).plus(threat);
        }
        GoalKind::Explore => {
            if !map.must_explore(at) {
                return BAD;
            }
            let failures = map.exploration_failures_at(at).wrapping_mul(plan.exploration_failure_penalty);
            acc = acc.plus(Acc::whole(plan.exploration_priority)).minus(Acc::whole(failures));
        }
        GoalKind::Resource => {
            if !map.is_explored(at) {
                return BAD;
            }
            acc = acc.plus(danger).plus(resources).plus(troops);
        }
        GoalKind::Escort => acc = acc.plus(Acc::whole(plan.escort_priority)),
    }
    if home == 1 {
        acc = acc.plus(Acc::whole(plan.perimeter_priority));
    }
    acc.cut()
}

/// A ship's value for a goal of priority `raw` at `goal_at` from `ship_at`: the priority plus the
/// x, y and z distances summed, times `modifier`, cut toward zero, plus one; [`BAD`] when out of
/// the 32-bit range (so a goal without priority is taken only with a distance term above -1, as
/// in the engines).
pub fn match_value(raw: i32, goal_at: Vec3, ship_at: Vec3, modifier: Fixed) -> i32 {
    let d = |a: Fixed, b: Fixed| (i128::from(a.to_bits()) - i128::from(b.to_bits())).abs();
    let distance = d(ship_at.x, goal_at.x) + d(ship_at.y, goal_at.y) + d(ship_at.z, goal_at.z);
    let term = distance.saturating_mul(i128::from(modifier.to_bits())) / (1i128 << 64);
    i32::try_from(i128::from(raw) + term + 1).unwrap_or(BAD)
}

/// One seat's goals, squads and pairings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goals {
    /// Rows, columns and width of the goal grid the cell goals were laid on.
    grid: (usize, usize, i32),
    /// By creation order.
    goals: BTreeMap<u32, Goal>,
    next_goal: u32,
    /// Made since the last priority pass, not in a class list yet.
    fresh_goals: Vec<u32>,
    /// Per class, `(priority, goal)` in sorted order.
    lists: [Vec<(i32, u32)>; 3],
    /// Per class, how many goals at the head of the list were kept.
    kept: [usize; 3],
    agents: BTreeMap<EntityId, Agent>,
    squads: Vec<Squad>,
    /// Made since the last squad pass, in order.
    fresh_squads: Vec<Squad>,
    next_squad: u32,
    /// By value after each sort; a new pairing goes to the front.
    pairings: VecDeque<Pairing>,
    next_pairing: u32,
    /// Ships committed, and ships in squads, as the engines count them.
    committed: i32,
    total: i32,
    /// Goals carried out this period, per kind.
    executed: [i32; 6],
    /// Every unit up to this id has been seen.
    newest: EntityId,
    /// Goals carried out this period.
    executions: Vec<Execution>,
    /// The kind of the goal each ship was last carried out for, until it is released.
    tags: BTreeMap<EntityId, GoalKind>,
}

impl Goals {
    /// The cell goals over `map`'s goal grid.
    pub fn new(map: &StrategicMap) -> Goals {
        let grid = map.goal_grid();
        let (min, max) = map.bounds();
        let half = Fixed::from_int(grid.resolution) / Fixed::from_int(2);
        let y = (min.y + max.y) / Fixed::from_int(2);
        let mut goals = Goals {
            grid: (grid.rows, grid.cols, grid.resolution),
            goals: BTreeMap::new(),
            next_goal: 0,
            fresh_goals: Vec::new(),
            lists: Default::default(),
            kept: [0; 3],
            agents: BTreeMap::new(),
            squads: Vec::new(),
            fresh_squads: Vec::new(),
            next_squad: 0,
            pairings: VecDeque::new(),
            next_pairing: 0,
            committed: 0,
            total: 0,
            executed: [0; 6],
            newest: EntityId::NONE,
            executions: Vec::new(),
            tags: BTreeMap::new(),
        };
        // Rows from the smallest z (the map's rows run from the largest: see the module notes).
        for row in 0..grid.rows {
            for col in 0..grid.cols {
                let step = |i: usize| Fixed::from_int(i32::try_from(i).unwrap_or(i32::MAX).saturating_mul(grid.resolution));
                let pos = Vec3 { x: min.x + step(col) + half, y, z: min.z + step(row) + half };
                for kind in CELL_KINDS {
                    goals.add_goal(Goal::new(kind, pos, None));
                }
            }
        }
        goals
    }

    /// Whether `other` was laid on the same goal grid (a restored record must be).
    pub fn same_grid(&self, other: &Goals) -> bool {
        self.grid == other.grid
    }

    fn add_goal(&mut self, goal: Goal) {
        let id = self.next_goal;
        self.next_goal += 1;
        self.goals.insert(id, goal);
        self.fresh_goals.push(id);
    }

    /// Every goal, by creation order.
    pub fn goals(&self) -> impl Iterator<Item = (u32, &Goal)> {
        self.goals.iter().map(|(&id, g)| (id, g))
    }

    pub fn goal(&self, id: u32) -> Option<&Goal> {
        self.goals.get(&id)
    }

    /// The kept goals of each class, in priority order.
    pub fn kept(&self) -> impl Iterator<Item = u32> + '_ {
        (0..3).flat_map(move |c| self.lists[c][..self.kept[c]].iter().map(|&(_, g)| g))
    }

    /// The squads, each a list of ships.
    pub fn squads(&self) -> impl Iterator<Item = &[EntityId]> {
        self.squads.iter().map(|q| q.ships.as_slice())
    }

    /// The pairings in walk order: `(goal, ships of the squad, value)`.
    pub fn pairings(&self) -> impl Iterator<Item = (u32, Vec<EntityId>, i32)> + '_ {
        self.pairings.iter().map(|p| (p.goal, p.members.iter().map(|m| m.ship).collect(), p.value))
    }

    /// Goals carried out since the last priority pass, in order.
    pub fn executions(&self) -> &[Execution] {
        &self.executions
    }

    /// The kind of the goal `ship` was carried out for, until the scheduler releases it (the
    /// engines' goal type on the craft, which their distress answer reads).
    pub fn tag(&self, ship: EntityId) -> Option<GoalKind> {
        self.tags.get(&ship).copied()
    }

    /// `ship` carries no goal kind (it joined a strike force, or an all-out attack took it).
    pub(super) fn untag(&mut self, ship: EntityId) {
        self.tags.remove(&ship);
    }

    /// Tests: `ship` carries `kind`, as when a goal of that kind was carried out with it.
    #[cfg(test)]
    pub(super) fn set_tag(&mut self, ship: EntityId, kind: GoalKind) {
        self.tags.insert(ship, kind);
    }

    /// Every unit up to this id has been noted.
    pub fn newest(&self) -> EntityId {
        self.newest
    }

    /// Note units that appeared since the last call, in ascending id: `(id, the seat's own,
    /// position, how it enters)`. Only units that are the seat's when they appear enter; a unit
    /// that comes to the seat later never does.
    pub fn note_units(&mut self, units: impl Iterator<Item = (EntityId, bool, Vec3, Option<Arrival>)>) {
        for (id, ours, pos, arrival) in units {
            if id <= self.newest {
                continue;
            }
            self.newest = id;
            let Some(arrival) = arrival.filter(|_| ours) else { continue };
            match arrival {
                Arrival::Escorted => self.add_goal(Goal::new(GoalKind::Escort, pos, Some(id))),
                Arrival::Agent { bids, strength } => {
                    self.agents.insert(id, Agent { used: false, bids, strength });
                    let squad = Squad { id: self.next_squad, ships: vec![id] };
                    self.next_squad += 1;
                    self.fresh_squads.push(squad);
                }
            }
        }
    }

    /// The team's planning pass: squad changes, priorities and pruning, then every ship released
    /// and the pairings sorted.
    pub fn plan(&mut self, cx: &Ctx) {
        self.squad_changes(cx);
        self.prioritise(cx);
        self.prune(cx);
        self.sort_pairings(cx);
    }

    // --- the engines' latched "done" test, and the per-goal numbers ---

    /// Whether goal `id` is done: answered from the map (or the escorted craft) until the next
    /// priority pass once it says so.
    fn done(&mut self, id: u32, cx: &Ctx) -> bool {
        let Some(g) = self.goals.get_mut(&id) else { return true };
        if g.done {
            return true;
        }
        let map = cx.map;
        let done = match g.kind {
            GoalKind::AttackBase => map.enemy_stations_at(g.pos) == 0,
            GoalKind::Attack => map.enemy_craft_at(g.pos) <= 0,
            GoalKind::Defend => map.own_stations_at(g.pos) == 0,
            GoalKind::Explore => !map.must_explore(g.pos),
            GoalKind::Resource => map.resources_at(g.pos) <= 0,
            GoalKind::Escort => !g.escorted.and_then(|e| cx.sight.get(&e)).is_some_and(|s| s.live),
        };
        g.done = done;
        done
    }

    /// Work out goal `id`'s raw priority and store it.
    fn priority(&mut self, id: u32, cx: &Ctx) -> i32 {
        let raw = if self.done(id, cx) {
            BAD
        } else {
            let g = &self.goals[&id];
            let at = match g.escorted {
                Some(e) => on_map(cx.map.bounds(), cx.sight.get(&e).map_or(Vec3::ZERO, |s| s.pos)),
                None => g.pos,
            };
            raw_priority(g.kind, at, cx.map, cx.values())
        };
        if let Some(g) = self.goals.get_mut(&id) {
            g.raw = raw;
        }
        raw
    }

    fn work_out_needed(&mut self, id: u32, cx: &Ctx) {
        let v = cx.values();
        let Some(g) = self.goals.get_mut(&id) else { return };
        let (count, threat) = match g.kind {
            GoalKind::AttackBase | GoalKind::Attack => (v.min_attack_force, true),
            GoalKind::Defend => (v.min_defense_force, true),
            GoalKind::Resource => (v.min_resource_force, true),
            GoalKind::Escort => (v.min_escort_force, false),
            GoalKind::Explore => (v.min_exploration_force, false),
        };
        // The engines store the count in 16 bits.
        g.needed.count = count as i16;
        if threat {
            g.needed.defense = product(cx.map.threat_at(g.pos), v.max_matching_force_ratio);
        }
    }

    // --- commitments ---

    /// Take `ship` off its goal and pairing.
    fn release(&mut self, pairing: usize, member: usize) {
        let p = &mut self.pairings[pairing];
        let m = &mut p.members[member];
        if !m.committed {
            return;
        }
        m.committed = false;
        let ship = m.ship;
        let goal = p.goal;
        self.tags.remove(&ship);
        if let Some(a) = self.agents.get_mut(&ship) {
            a.used = false;
            if let Some(g) = self.goals.get_mut(&goal) {
                g.committed.take(&a.strength);
                g.ships.retain(|&s| s != ship);
            }
        }
    }

    /// Release every committed ship of pairing `i`; how many.
    fn release_pairing(&mut self, i: usize) -> i32 {
        let mut n = 0;
        for m in 0..self.pairings[i].members.len() {
            if self.pairings[i].members[m].committed {
                self.release(i, m);
                n += 1;
            }
        }
        n
    }

    /// Release every ship of goal `goal`'s pairings; how many.
    fn release_goal(&mut self, goal: u32) -> i32 {
        let mut n = 0;
        for i in 0..self.pairings.len() {
            if self.pairings[i].goal == goal {
                n += self.release_pairing(i);
            }
        }
        n
    }

    /// Drop the pairings `drop` picks, releasing their ships first.
    fn drop_pairings(&mut self, drop: impl Fn(&Pairing) -> bool) {
        for i in 0..self.pairings.len() {
            if drop(&self.pairings[i]) {
                self.release_pairing(i);
            }
        }
        self.pairings.retain(|p| !drop(p));
    }

    /// Goal `goal`'s committed ships leave their squads and form one new squad, released.
    fn form_squad(&mut self, goal: u32) -> Squad {
        let mut ships = Vec::new();
        let mut order: Vec<(u32, usize)> =
            self.pairings.iter().enumerate().filter(|(_, p)| p.goal == goal).map(|(i, p)| (p.serial, i)).collect();
        order.sort_unstable();
        for (_, i) in order {
            let squad = self.pairings[i].squad;
            // Leaving the squad takes the ship out of this pairing too, so the members move up.
            let committed: Vec<EntityId> = self.pairings[i].members.iter().filter(|m| m.committed).map(|m| m.ship).collect();
            for ship in committed {
                if let Some(m) = self.pairings[i].members.iter().position(|m| m.ship == ship) {
                    self.release(i, m);
                }
                ships.push(ship);
                self.leave_squad(squad, ship);
            }
        }
        self.committed -= ships.len() as i32;
        let squad = Squad { id: self.next_squad, ships };
        self.next_squad += 1;
        squad
    }

    /// `ship` leaves squad `squad` and that squad's pairings.
    fn leave_squad(&mut self, squad: u32, ship: EntityId) {
        if let Some(q) = self.squads.iter_mut().find(|q| q.id == squad) {
            q.ships.retain(|&s| s != ship);
        }
        for p in self.pairings.iter_mut().filter(|p| p.squad == squad) {
            p.members.retain(|m| m.ship != ship);
        }
    }

    // --- pairings ---

    /// Work out pairing `i`'s value: each member's [`match_value`] (BAD for a ship that may not
    /// take a goal now), the members sorted by it, the mean of the valid ones.
    fn value_pairing(&mut self, i: usize, cx: &Ctx) {
        let goal = self.pairings[i].goal;
        let raw = self.priority(goal, cx);
        let at = self.goals.get(&goal).map_or(Vec3::ZERO, |g| g.pos);
        let modifier = cx.values().distance_from_goal_match_modifier;
        let (mut total, mut count) = (0i32, 0i32);
        let agents = &self.agents;
        let p = &mut self.pairings[i];
        for m in &mut p.members {
            let seen = cx.sight.get(&m.ship).filter(|s| s.live && s.free);
            m.value = match (seen, agents.get(&m.ship)) {
                (Some(s), Some(a)) if a.bids => match_value(raw, at, s.pos, modifier),
                _ => BAD,
            };
            if m.value > BAD {
                total = total.wrapping_add(m.value);
                count += 1;
            }
        }
        p.members.sort_by_key(|m| std::cmp::Reverse(m.value));
        p.value = if count == 0 { BAD } else { total / count };
    }

    fn add_pairing(&mut self, goal: u32, squad: usize, cx: &Ctx) {
        let q = &self.squads[squad];
        let members = q.ships.iter().map(|&ship| Member { ship, value: BAD, committed: false }).collect();
        let pairing = Pairing { serial: self.next_pairing, squad: q.id, goal, value: BAD, members };
        self.pairings.push_front(pairing);
        self.value_pairing(0, cx);
        if self.pairings[0].value == BAD {
            self.pairings.pop_front();
        } else {
            self.next_pairing += 1;
        }
    }

    fn pair_goal(&mut self, goal: u32, cx: &Ctx) {
        if self.done(goal, cx) {
            return;
        }
        for squad in 0..self.squads.len() {
            self.add_pairing(goal, squad, cx);
        }
    }

    fn pair_squad(&mut self, squad: usize, cx: &Ctx) {
        for class in 0..3 {
            for k in 0..self.kept[class] {
                let goal = self.lists[class][k].1;
                self.add_pairing(goal, squad, cx);
            }
        }
    }

    // --- the planning pass ---

    /// Squads lose ships that are lost, dying or no longer the seat's, and empty squads go with
    /// their pairings; new squads join and are paired with the kept goals.
    fn squad_changes(&mut self, cx: &Ctx) {
        self.total = 0;
        let mut squads = std::mem::take(&mut self.squads);
        for q in &mut squads {
            let lost: Vec<EntityId> =
                q.ships.iter().copied().filter(|s| !cx.sight.get(s).is_some_and(|s| s.live && s.ours)).collect();
            for ship in lost {
                // How the engines settle a lost ship's commitment before the next release was not
                // read; STA64 releases it here (interim).
                if self.agents.get(&ship).is_some_and(|a| a.used) {
                    self.committed -= 1;
                }
                for i in 0..self.pairings.len() {
                    if let Some(m) = self.pairings[i].members.iter().position(|m| m.ship == ship) {
                        self.release(i, m);
                    }
                }
                for p in self.pairings.iter_mut().filter(|p| p.squad == q.id) {
                    p.members.retain(|m| m.ship != ship);
                }
                self.agents.remove(&ship);
                q.ships.retain(|&s| s != ship);
            }
        }
        let gone: BTreeSet<u32> = squads.iter().filter(|q| q.ships.is_empty()).map(|q| q.id).collect();
        self.drop_pairings(|p| gone.contains(&p.squad));
        squads.retain(|q| !q.ships.is_empty());
        self.total = squads.iter().map(|q| q.ships.len() as i32).sum();
        self.squads = squads;
        for q in std::mem::take(&mut self.fresh_squads) {
            if q.ships.is_empty() {
                continue;
            }
            self.total += q.ships.len() as i32;
            self.squads.push(q);
            self.pair_squad(self.squads.len() - 1, cx);
        }
    }

    /// New goals join their class lists; done goals hand their ships back (an escort goal whose
    /// craft is gone is removed); every goal's priority and needed force are worked out; each list
    /// is sorted by priority, highest first, ties keeping their order.
    fn prioritise(&mut self, cx: &Ctx) {
        for id in std::mem::take(&mut self.fresh_goals) {
            let class = class_of(self.goals[&id].kind);
            self.lists[class].push((BAD, id));
        }
        let mut committed = 0;
        for class in 0..3 {
            let list = std::mem::take(&mut self.lists[class]);
            let mut sorted = Vec::with_capacity(list.len());
            for (_, id) in list {
                if self.done(id, cx) {
                    if !self.goals[&id].ships.is_empty() {
                        let squad = self.form_squad(id);
                        self.fresh_squads.push(squad);
                    }
                    if self.goals[&id].kind == GoalKind::Escort {
                        self.drop_pairings(|p| p.goal == id);
                        self.goals.remove(&id);
                        continue;
                    }
                }
                if let Some(g) = self.goals.get_mut(&id) {
                    g.done = false;
                }
                let priority = self.priority(id, cx);
                self.work_out_needed(id, cx);
                sorted.push((priority, id));
            }
            sorted.sort_by_key(|&(priority, _)| std::cmp::Reverse(priority));
            committed += sorted.iter().map(|(_, id)| self.goals[id].ships.len() as i32).sum::<i32>();
            self.lists[class] = sorted;
        }
        self.committed = committed;
    }

    /// Per kind, keep the first `MAX_EVAL_<kind>` goals that have a priority and are not done; a
    /// newly kept goal is paired with every squad. The others lose their pairings and move to the
    /// back of their list. The period's execution counts start again.
    fn prune(&mut self, cx: &Ctx) {
        let mut evaluated = [0usize; 6];
        self.executed = [0; 6];
        for class in 0..3 {
            let mut end: Option<u32> = None;
            let mut i = 0;
            while i < self.lists[class].len() {
                let id = self.lists[class][i].1;
                if end == Some(id) {
                    break;
                }
                let kind = self.goals[&id].kind;
                let keep = cx.plan.may_evaluate(kind, evaluated[kind.index()])
                    && self.goals[&id].raw != BAD
                    && !self.done(id, cx);
                if let Some(g) = self.goals.get_mut(&id) {
                    g.executed = false;
                    g.held_back = false;
                }
                if keep {
                    if !self.pairings.iter().any(|p| p.goal == id) {
                        self.pair_goal(id, cx);
                    }
                    evaluated[kind.index()] += 1;
                    i += 1;
                } else {
                    // Dropping a pairing releases its ships (not read; STA64's rule, so a ship
                    // is never held by a goal nobody walks).
                    self.drop_pairings(|p| p.goal == id);
                    if i + 1 < self.lists[class].len() {
                        let node = self.lists[class].remove(i);
                        self.lists[class].push(node);
                    } else {
                        i += 1;
                    }
                    end.get_or_insert(id);
                }
            }
            self.kept[class] = end.and_then(|e| self.lists[class].iter().position(|&(_, g)| g == e))
                .unwrap_or(self.lists[class].len());
        }
    }

    /// Release every ship, work out every pairing's value again and sort them by it, highest
    /// first, ties keeping their order. The period's executions start again.
    fn sort_pairings(&mut self, cx: &Ctx) {
        for i in 0..self.pairings.len() {
            let n = self.release_pairing(i);
            self.committed -= n;
            self.value_pairing(i, cx);
        }
        self.pairings.make_contiguous().sort_by_key(|p| std::cmp::Reverse(p.value));
        self.executions.clear();
    }

    // --- matching ---

    /// One matching walk (each step of the team's window).
    pub fn match_ships(&mut self, cx: &Ctx) {
        let mut finished: BTreeSet<u32> = BTreeSet::new();
        for i in 0..self.pairings.len() {
            if self.total <= self.committed {
                break;
            }
            let id = self.pairings[i].goal;
            if finished.contains(&id) {
                continue;
            }
            let (kind, executed, held_back) = {
                let g = &self.goals[&id];
                (g.kind, g.executed, g.held_back)
            };
            if !executed && !cx.plan.may_execute(kind, self.executed[kind.index()] as usize) {
                if !held_back {
                    let n = self.release_goal(id);
                    self.committed -= n;
                    if let Some(g) = self.goals.get_mut(&id) {
                        g.held_back = true;
                    }
                }
                continue;
            }
            let n = self.commit(i, cx);
            self.committed += n;
            if n < 1 {
                continue;
            }
            if self.execute(id, cx) == Outcome::Done {
                let squad = self.form_squad(id);
                self.fresh_squads.push(squad);
                finished.insert(id);
            }
            if !executed && self.goals[&id].executed {
                self.executed[kind.index()] += 1;
            }
        }
        // A done escort goal's pairings go (the goal itself at the next priority pass).
        for id in finished {
            if self.goals.get(&id).is_some_and(|g| g.kind == GoalKind::Escort) {
                self.drop_pairings(|p| p.goal == id);
            }
        }
        self.free_undercommitted();
    }

    /// Commit every free ship of pairing `i` that may take the goal (whole squads: it does not stop
    /// once the goal is satisfied); nothing when the goal is satisfied or done. How many.
    fn commit(&mut self, i: usize, cx: &Ctx) -> i32 {
        let id = self.pairings[i].goal;
        if self.goals[&id].satisfied() || self.done(id, cx) {
            return 0;
        }
        let mut n = 0;
        for m in 0..self.pairings[i].members.len() {
            let member = self.pairings[i].members[m];
            if member.value == BAD {
                continue;
            }
            let Some(agent) = self.agents.get_mut(&member.ship).filter(|a| !a.used) else { continue };
            agent.used = true;
            let strength = agent.strength;
            self.pairings[i].members[m].committed = true;
            if let Some(g) = self.goals.get_mut(&id) {
                g.committed.add(&strength);
                g.ships.push(member.ship);
            }
            n += 1;
        }
        n
    }

    /// Carry out goal `id` when it is satisfied, or any time for defend and escort goals.
    fn execute(&mut self, id: u32, cx: &Ctx) -> Outcome {
        let g = &self.goals[&id];
        if !(g.satisfied() || incremental(g.kind)) {
            return Outcome::Going;
        }
        let ships: Vec<EntityId> = g.ships.iter().copied().filter(|s| cx.sight.get(s).is_some_and(|s| s.live)).collect();
        let kind = g.kind;
        for &ship in &ships {
            self.tags.insert(ship, kind);
        }
        self.executions.push(Execution { goal: id, kind, to: g.pos, escorted: g.escorted, ships, clock: cx.clock });
        if let Some(g) = self.goals.get_mut(&id) {
            g.executed = true;
        }
        if self.done(id, cx) { Outcome::Done } else { Outcome::Going }
    }

    /// Release the kept goal with the lowest priority that has ships but is not satisfied (the
    /// first met on a tie), if any.
    fn free_undercommitted(&mut self) {
        let mut lowest: Option<(i32, u32)> = None;
        for class in 0..3 {
            for &(_, id) in &self.lists[class][..self.kept[class]] {
                let g = &self.goals[&id];
                if g.undercommitted() && g.raw < lowest.map_or(MAX_PRIORITY, |(raw, _)| raw) {
                    lowest = Some((g.raw, id));
                }
            }
        }
        if let Some((_, id)) = lowest {
            let n = self.release_goal(id);
            self.committed -= n;
        }
    }
}

/// How an own unit enters the scheduler when it appears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Arrival {
    /// A freighter, construction rig or cargo ship: an escort goal.
    Escorted,
    /// Another craft, or a station whose class is no starbase.
    Agent { bids: bool, strength: Strength },
}

/// How a unit of class `key` enters the scheduler when it appears as the seat's: freighters,
/// construction rigs and cargo ships get an escort goal; other craft, and stations whose class is
/// no starbase, become agents (a station never takes a goal, nor does an evolver). Roots admits
/// neither when the class's radius fails its agent test ([`super::roots_no_ai_agent`]).
fn arrival(db: &sta_content::ContentDb, key: sta_core::ContentKey) -> Option<Arrival> {
    let def = db.unit(key)?;
    let kind = EntityKind::of_def(def);
    if !matches!(kind, EntityKind::Craft | EntityKind::Station)
        || (db.profile() == sta_content::Profile::Fo4 && super::roots_no_ai_agent(def))
    {
        return None;
    }
    if kind == EntityKind::Craft && matches!(def.class.0.as_str(), "freighter" | "constructionrig" | "cargo_ship") {
        return Some(Arrival::Escorted);
    }
    if def.is_starbase {
        return None;
    }
    let attack_power = def.attack_power.unwrap_or(ROOT_CLASS_VALUE);
    let strength = Strength {
        count: 1,
        defense: product(attack_power, def.hull),
        value: def.stats.intrinsic_value.unwrap_or(ROOT_CLASS_VALUE),
    };
    Some(Arrival::Agent { bids: kind == EntityKind::Craft && !def.is_evolver(), strength })
}

impl SkirmishController {
    /// The planner's upkeep for the tick `view` closes, whatever the seat's strategy does: the
    /// strategic map's, and the agents and escort goals of the seat's new units.
    pub(crate) fn observe_planner(&mut self, view: &WorldView, events: &[sta_sim::SimEvent], out: &mut Vec<sta_sim::command::Command>) {
        self.observe_strategic_map(view, events, out);
        let Some(goals) = self.goals.as_mut() else { return };
        let (db, seat) = (&self.cfg.content, self.cfg.player);
        let from = view.units.partition_point(|u| u.id <= goals.newest());
        goals.note_units(view.units[from..].iter().map(|u| (u.id, u.owner == seat, u.pos, arrival(db, u.def))));
    }

    /// The units of this step as the scheduler reads them.
    fn sight(&self, view: &WorldView) -> Sight {
        let seat = self.cfg.player;
        view.units.iter().map(|u| {
            let ours = u.owner == seat;
            let free = ours
                && super::finished(u)
                && !view.is_special_forces(u.id)
                && !view.is_retreating(u.id)
                // Nor a ship that carries the mark of a repair trip, also once a fleet's order has called it off its
                // way: the engines' mark is their special-forces flag (read from the executables, static).
                && !view.is_trip_marked(u.id)
                && self.scout_draws.get(&u.id) != Some(&true)
                && !self.posture.sent_all_out(u.id)
                && !self.fleets.as_ref().is_some_and(|f| f.in_strike_force(u.id));
            (u.id, Seen { pos: u.pos, live: !u.flags.contains(UnitFlags::DYING), ours, free })
        }).collect()
    }

    /// The seat's planning pass on its team's slot and its matching walks in its window, while its
    /// strategy runs: whether it planned, and the goals carried out in this step.
    pub(super) fn run_goals(&mut self, view: &WorldView) -> (bool, Vec<Execution>) {
        let period = self.cfg.params.plan.values().recompute_strategy_period;
        let seat = self.cfg.player;
        // A station's distress call forces the whole pass, matching included, on the next AI step
        // (read from the executable, static).
        let forced = self.forced_now(view.clock);
        let planning = map_pass_due(self.strategy_clock(view.clock), period, seat) || forced;
        let matching = matching_due(self.strategy_clock(view.clock), period, seat) || forced;
        let mut made = Vec::new();
        if !(planning || matching) {
            return (false, made);
        }
        let Some(mut goals) = self.goals.take() else { return (false, made) };
        let mut planned = false;
        if let Some(map) = self.strategic.as_ref() {
            let sight = self.sight(view);
            let cx = Ctx { map, plan: &self.cfg.params.plan, sight: &sight, clock: view.clock };
            if planning {
                goals.plan(&cx);
                planned = true;
            }
            if matching {
                let before = goals.executions.len();
                goals.match_ships(&cx);
                made = goals.executions[before..].to_vec();
            }
        }
        self.goals = Some(goals);
        (planned, made)
    }

    /// The seat's goals, squads and pairings, if it keeps a strategic map.
    pub fn goals(&self) -> Option<&Goals> {
        self.goals.as_ref()
    }
}

#[cfg(test)]
#[path = "goals_tests.rs"]
mod tests;
