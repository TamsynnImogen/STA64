//! The skirmish AI (AI-02): a computer player that mines, builds from the tech
//! tree and its AIP, defends its base and sends attack waves.
//!
//! It is an ordinary [`Controller`]: it reads a [`WorldView`] and the events
//! of the last tick, and answers with the same orders a player gives. It is
//! registered as [`SKIRMISH`] (`"skirmish"`).
//!
//! # What it knows
//!
//! - Units: its own (all of `WorldView::units` it owns, hidden helpers
//!   included), and of the others only what `WorldView::visible_to(seat)`
//!   shows. Enemy ships and stations are seen when a sensor of its team
//!   reaches them, and not before.
//! - The map: start positions and where resource objects are placed. That is
//!   static data every player has in front of them in the lobby and on the
//!   minimap, so it comes in through [`SkirmishConfig`] rather than the view.
//!   Mining nodes are neutral entities, so a node's id is learned only when
//!   one of its units has seen it; until then a miner is sent to the place
//!   the map puts it.
//! - Its own build queues. The view does not show them, so the controller
//!   keeps its own account from the orders it sent, `Built` and `Rejected`.
//!
//! # What it does, every [`PERIOD`] ticks for the default preset
//!
//! 1. **Economy.** Keeps [`Params::miners`] freighters mining the node that
//!    suits its stock, building them first.
//! 2. **Build order.** For each finished yard, picks from what the tech tree
//!    (or, with none, the yard's build list) allows: miners, then the AIP's
//!    `the_build_list` rows in order, then warships, the strongest it can
//!    pay for. Construction rigs deploy the stations the AIP asks for; without
//!    build rows, they can also supply a direct miner or armed-fleet prerequisite.
//! 3. **Defence.** [`Params::defence`] warships stay at the base; enemies
//!    near a station bring them and the waiting reinforcements out.
//! 4. **Attack waves.** When enough warships wait at the rally point (within
//!    `RALLY_GATHERED` of it; ships still on their way do not count) they go
//!    out together as a wave, to the nearest visible enemy, else to the enemy starts
//!    in turn. The ceiling on a wave grows by one with each wave up to the
//!    AIP's maximum, and each wave's size is drawn from the seeded stream
//!    between the AIP's minimum and that ceiling (the first is the minimum).
//!
//! In the Armada II family profiles on a map with bounds, the engines' strategic planner
//! replaces 3 and 4: a strategic map ([`strategic_map`]), goals the seat's ships are paired with
//! ([`goals`]), and fleets and strike forces that carry the goals out ([`fleets`]). Such a seat
//! keeps no home guard and sends no waves. Armada I and Native keep the waves.
//!
//! # Special forces
//!
//! A craft with the special-forces flag (`Edit::SpecialForces`, the mission scripts'
//! `SetSpecialForcesFlag`) is left alone: it is not in any wave, garrison or build
//! count, and it gets no automatic point-defence toggle. The engine also gives such a
//! craft no idle jobs, distress response or auto-repair. In the Armada II family the
//! controller has the sim flag the craft it hands a job outside the planner
//! (`CommandKind::Reserve`): drawn scouts (`a2_support`), strike-force ships (`fleets`)
//! and the craft of an all-out attack that sees no enemy (`posture`). The first two still
//! count in the build totals. The engine also flags a craft for its repair trip and
//! clears the flag at the yard's exit. Here such a craft carries a mark of its own instead
//! (`sta_sim`'s `Repairs::trip_marked`): no goal takes it, it does not leave for repair a
//! second time, and it stays in the build totals, as the engine keeps it there. The flag's
//! other effects (no distress answer, no idle jobs) hold only while it is on the trip.
//!
//! # Determinism
//!
//! Everything it computes is [`Fixed`] or integer. All collections are
//! ordered (`BTreeMap`, sorted `Vec`), the view arrives in ascending id, and
//! its random choices (the fleet mix, the wave size, and the planner's scout, strike-force,
//! height and position draws) draw from a splitmix64 stream seeded from the game seed and the
//! seat. The same views and events give the same commands.
//!
//! # Using it
//!
//! `PlayerSetup { control: Control::Ai("skirmish".into()), .. }`, then build
//! the controller for that seat with
//! [`Registry::create_for_seat`](crate::Registry::create_for_seat). A game
//! mode that wants an AIP calls [`SkirmishController::new`] with
//! [`SkirmishConfig::with_aip`] instead.
//! [`SKIRMISH_EASY`] plans every 30 ticks, keeps two miners and one defender,
//! and waits for six ships before its first attack (wave cap eight).
//! [`SKIRMISH_HARD`] plans every five ticks, keeps four miners and attacks
//! with three ships initially. Its defence and wave cap keep the defaults.

mod a2_support;
mod base_sites;
mod params;
mod rules;
mod station_sites;
pub mod fleets;
pub mod goals;
pub mod plan;
pub mod posture;
pub mod strategic_map;
mod pd;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use sta_content::techtree::TeamRequirement;
use sta_content::{Aip, Availability, ContentDb, Owned, Profile, TechState, Unmet, WeaponKind};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick, Vec3};
use sta_sim::SimEvent;
use sta_sim::command::{Command, CommandKind, Order, ResourcePlan, ScoutPlan};
use sta_sim::setup::{Controller, ControllerState, GameSetup};
use sta_sim::view::{PlayerView, Relation, UnitFlags, UnitView, WorldView};
use sta_sim::world::EntityKind;

use rules::Planner;
use strategic_map::AI_STEP_TICKS;

pub use params::{Params, SupportGoals};
pub use a1_goals::ArmyGoals;

/// Registry name of the skirmish AI.
pub const SKIRMISH: &str = "skirmish";
/// Easier built-in skirmish preset: a computer seat of the easy level
/// (`sta_sim::ai_handicap`).
pub const SKIRMISH_EASY: &str = sta_sim::ai_handicap::SKIRMISH_EASY;
/// Harder built-in skirmish preset: a computer seat of the hard level.
pub const SKIRMISH_HARD: &str = sta_sim::ai_handicap::SKIRMISH_HARD;

/// Ticks between plans (half a second). Events are read every call.
pub const PERIOD: Tick = 15;
/// Orders in flight a yard may hold: one building and one waiting.
const MAX_QUEUED: usize = 2;
/// Enemies this close to home or a station are a threat.
const DEFEND_RADIUS: i32 = 1800;
/// Resources a miner is assumed to carry, for balancing nodes.
const MINER_LOAD: i32 = 150;
/// Most miners on one node (Armada I and Native; the Armada II family's freighters choose).
const MINERS_PER_NODE: usize = 4;
/// Build-list entries the resource plan covers: the current one and the two after it (read
/// from the executables, static).
const PLAN_WINDOW: usize = 3;
/// Ticks after which an unanswered rig order is forgotten, unless the rig is still on its way.
const RIG_TIMEOUT: Tick = 2700;
/// Ticks after which a sent order is no longer waiting for a rejection.
const SENT_KEEP: Tick = 300;
/// Distance from the base at which the garrison, then the rally point, sit.
const GUARD_DISTANCE: i32 = 400;
const RALLY_DISTANCE: i32 = 900;
/// A spare warship counts toward the next wave only once it is within this of
/// the rally point, so a wave leaves together instead of one ship per yard
/// (#1634; STA64's own value, not measured against the original).
const RALLY_GATHERED: i32 = 800;
/// A wave is within this of a goal when it has reached it.
const GOAL_REACHED: i32 = 600;
/// Engage range when a ship has no real weapon to measure.
const FALLBACK_RANGE: i32 = 300;

/// The splitmix64 output function: a full-avalanche mix of one word.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The next draw of a splitmix64 stream.
fn draw(rng: &mut u64) -> u64 {
    *rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mix(*rng)
}

/// Everything a skirmish controller needs besides the view. The sim hands a
/// [`Controller`] no seat, content or map, so they come in here.
#[derive(Debug, Clone)]
pub struct SkirmishConfig {
    pub player: PlayerId,
    /// The seat's race, as the tech tree asks it (`unitedfederation`, ...).
    pub race: String,
    pub content: Arc<ContentDb>,
    /// The seat's start position.
    pub home: Vec3,
    /// Start positions of the seats on other teams, where waves look first.
    pub enemy_starts: Vec<Vec3>,
    /// Where the map places resource objects.
    pub nodes: Vec<Vec3>,
    /// Map geometry for construction-site selection.
    pub map: Option<Arc<sta_content::MapDef>>,
    pub seed: u64,
    pub params: Params,
}

impl SkirmishConfig {
    /// The config for `player` in `setup`: its race, start, the enemies'
    /// starts and the map's resource objects. Slot `i` of the map belongs to
    /// the `i`-th seat by id. `None` when the seat is not in the setup.
    pub fn from_setup(setup: &GameSetup, player: PlayerId) -> Option<SkirmishConfig> {
        let mut seats: Vec<_> = setup.players.iter().collect();
        seats.sort_by_key(|p| p.id);
        let index = seats.iter().position(|p| p.id == player)?;
        let me = seats[index];
        let start = |slot: usize| setup.map.starts.iter().find(|s| usize::from(s.slot) == slot).map(|s| s.pos);
        let home = start(index).or_else(|| setup.map.starts.get(index).map(|s| s.pos)).unwrap_or(Vec3::ZERO);
        let enemy_starts = seats
            .iter()
            .enumerate()
            .filter(|(_, p)| p.team != me.team)
            .filter_map(|(i, _)| start(i))
            .collect();
        let db = &setup.content;
        let nodes = setup
            .map
            .objects
            .iter()
            .filter(|o| {
                db.key(&o.odf)
                    .and_then(|k| db.unit(k))
                    .is_some_and(|d| EntityKind::mineable_def(d) && !d.fleet_policy.ignore_interface)
            })
            .map(|o| o.pos)
            .collect();
        Some(SkirmishConfig {
            player,
            race: me.race.clone(),
            content: Arc::clone(&setup.content),
            home,
            enemy_starts,
            nodes,
            map: Some(Arc::clone(&setup.map)),
            seed: setup.seed,
            params: Params::with_plan(plan::Plan::new(setup.content.base_plan())),
        })
    }

    /// Tuned by an AIP (CON-14), laid over the content's base plan; see [`Params::from_aip_over`].
    pub fn with_aip(mut self, aip: &Aip) -> SkirmishConfig {
        self.params = Params::from_aip_over(self.params.plan.restarted(), aip);
        self
    }

    fn for_instant_action(setup: &GameSetup, player: PlayerId) -> Option<Self> {
        let mut cfg = Self::from_setup(setup, player)?;
        if setup.content.profile().is_armada2() {
            // The Armada II family's skirmish start: the base plan, the exploration personality,
            // then the race's Instant Action list (read from the executable, static; `posture`).
            cfg.params = SkirmishController::setup_params(&cfg, setup.content.instant_action_aip(&cfg.race));
        } else if let Some(plan) = setup.content.instant_action_aip(&cfg.race) {
            // The race plan is laid over the base plan (Armada II family; read from the
            // executable, static); see `Params` for which values follow the overlay yet.
            let mut params = Params::from_aip_over(cfg.params.plan.clone(), plan);
            if setup.content.profile() == sta_content::Profile::Sta1Classic {
                // In Armada I min_resource_force is the defence assigned to moon sites.
                params.miners = cfg.params.miners;
            }
            cfg.params = params;
        }
        Some(cfg)
    }
}

/// What a unit is to the AI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A station that builds ships or other units.
    Yard,
    /// A craft that changes into its queued product, or travels to the new starbase's site.
    Evolver,
    /// A construction rig: builds stations where told.
    Rig,
    Miner,
    Warship,
    /// A station that builds nothing (turrets, sensors).
    Fort,
    Other,
}

/// Whether a craft of class `d` takes an attack order.
fn takes_attacks(db: &ContentDb, d: &sta_content::UnitDef) -> bool {
    sta_sim::combat::weapons::can_attack(db, d) && !d.combat_orders_refused
}

fn role_of(db: &ContentDb, key: ContentKey) -> Role {
    let Some(d) = db.unit(key) else { return Role::Other };
    if d.is_evolver() && !d.build.list.is_empty() { return Role::Evolver; }
    match EntityKind::of_def(d) {
        EntityKind::Station if d.build.list.is_empty() => Role::Fort,
        EntityKind::Station => Role::Yard,
        EntityKind::Craft if d.class.0 == "constructionrig" => Role::Rig,
        EntityKind::Craft if d.mines() => Role::Miner,
        // The original AI's build list passes over a class with `canAttack = 0`, and the simulation refuses an attack
        // order to one without the COMBAT type bit.
        EntityKind::Craft if takes_attacks(db, d) && d.stats.can_attack != Some(false) => Role::Warship,
        _ => Role::Other,
    }
}

/// The role an own unit plays for the planner (AI-05): as [`role_of`], except that the Roots
/// engine (`Fo4`) leaves a warship that is no AI agent ([`roots_no_ai_agent`]) out of fleets and
/// strategic goals (no wave, garrison or goal role). A non-agent only loses squad membership
/// (and an escort goal STA64 does not model in the Armada II family); building, mining and
/// production come from the unit list, so other kinds keep their role. Every other profile
/// ignores `collisionRadius` here (no original reads it for the AI).
fn fleet_role(db: &ContentDb, key: ContentKey) -> Role {
    let role = role_of(db, key);
    let gated = db.profile() == sta_content::Profile::Fo4 && db.unit(key).is_some_and(roots_no_ai_agent);
    if role == Role::Warship && gated { Role::Other } else { role }
}

/// Roots engine AI agent gate (read from the executable, static): an object the computer
/// player's team would take becomes an AI agent only when the lowest byte of its radius, as a
/// single-precision float, is non-zero; a positive `collisionRadius` is that radius. So any
/// positive value whose float has a zero low byte (whole numbers, halves and quarters, among
/// others) excludes it. Without a positive value the engine tests the model's own radius;
/// STA64 does not model that case (its radius is not the engine's to the bit).
fn roots_no_ai_agent(def: &sta_content::UnitDef) -> bool {
    // `to_f32` converts the fixed-point bits with one correctly rounded IEEE cast: the same on every
    // platform, so the AI's choice (which feeds commands) stays in lockstep.
    def.stats.collision_radius.is_some_and(|r| r > Fixed::ZERO && r.to_f32().to_bits() & 0xff == 0)
}

/// The station the craft `id` of class `def` is turning into where it stands.
fn turning_into(db: &ContentDb, view: &WorldView, id: EntityId, def: ContentKey) -> Option<ContentKey> {
    let what = *view.producer(id).filter(|row| row.building.is_some())?.queue.first()?;
    sta_sim::production::site::evolves_in_place(db, def, what).then_some(what)
}

fn is_station(db: &ContentDb, key: ContentKey) -> bool {
    db.unit(key).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station)
}

/// Whether the computer player builds a craft class the way it builds stations, by a builder that
/// places it, instead of queueing it at a producer. The Armada II family engines' AI build step
/// (read from the executable, static; Roots keeps the routine) tests `shipIsBuiltByEvolution` first:
/// with it, `shipIsBuiltByShips` is ignored and the class is ordered from a producer as usual;
/// without it, `shipIsBuiltByShips` sends the class down the station path. Player builds read
/// neither key. Armada I has neither.
fn ai_builds_like_station(db: &ContentDb, key: ContentKey) -> bool {
    db.profile() != Profile::Sta1Classic
        && db.unit(key).is_some_and(|u| u.stats.built_by_evolution != Some(true) && u.stats.built_by_ships == Some(true))
}

fn cost_sum(db: &ContentDb, key: ContentKey) -> Fixed {
    db.unit(key).map_or(Fixed::ZERO, |d| d.build.cost.iter().fold(Fixed::ZERO, |a, &c| a + c))
}

/// A fleet craft must have a resolved weapon that can actually hurt a target.
fn armed_craft(db: &ContentDb, key: ContentKey) -> bool {
    role_of(db, key) == Role::Warship && db.unit(key).is_some_and(|u| {
        u.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).any(|w| {
            sta_sim::combat::weapons::attacks_units(w)
                && w.resource.is_none()
                && w.damage > Fixed::ZERO
                && w.range > Fixed::ZERO
        })
    })
}

fn produces_armed_craft(db: &ContentDb, state: &impl TechState, producer: ContentKey) -> bool {
    let Some(unit) = db.unit(producer) else { return false };
    match db.tech_tree() {
        Some(tree) => tree.build_options(db, &unit.odf, state, true).iter().any(|option| {
            option.availability.is_available() && armed_craft(db, option.def.key)
        }),
        None => unit.build.list.iter().any(|option| armed_craft(db, option.key)),
    }
}

/// How close a ship must get to use its guns: three quarters of its shortest
/// real weapon range, so every mount reaches.
fn engage_range(db: &ContentDb, key: ContentKey) -> Fixed {
    let shortest = db
        .unit(key)
        .into_iter()
        .flat_map(|d| d.hardpoints.iter())
        .filter_map(|h| db.weapon(h.weapon.key))
        .filter(|w| w.kind != WeaponKind::PointDefence && w.range > Fixed::ZERO)
        .map(|w| w.range)
        .min();
    shortest.map_or(Fixed::from_int(FALLBACK_RANGE), |r| r * Fixed::from_f64(0.75))
}

fn dist(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// The point `d` from `from` toward `to` (`from` itself when they coincide).
fn toward(from: Vec3, to: Vec3, d: Fixed) -> Vec3 {
    let len = dist(from, to);
    if len == Fixed::ZERO {
        return from;
    }
    Vec3 { x: from.x + (to.x - from.x) / len * d, y: from.y, z: from.z + (to.z - from.z) / len * d }
}

fn finished(u: &UnitView) -> bool {
    u.progress.is_none_or(|p| p >= Fixed::ONE)
}

/// Orders a unit may already be following, to avoid sending the same again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum OrderKey {
    Move(i64, i64),
    Attack(EntityId),
    Mine(EntityId),
    Escort(EntityId),
    Scout,
    /// Attack whatever the sensors show.
    AttackAny,
    SearchAndDestroy,
}

/// An order sent and not yet known to have been accepted.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Sent {
    tick: Tick,
    units: Vec<EntityId>,
    /// The yard or rig of a build order.
    builder: Option<EntityId>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Wave {
    members: BTreeSet<EntityId>,
    /// Index into the enemy starts of the place to look next.
    goal: usize,
}

#[derive(Debug, Clone, Copy)]
struct Own {
    id: EntityId,
    def: ContentKey,
    pos: Vec3,
    role: Role,
    finished: bool,
    welding: bool,
}

/// A technology can be unlocked for the player even when this particular
/// lab has no socket left. Use only the owned producer's published row.
/// Count queued pods and attached yards. Only yards can repeat in separate sockets.
/// Replacement upgrades may reuse a socket, so leave those to production.
fn has_pod_space(db: &ContentDb, view: &WorldView, yard: &Own, product: ContentKey) -> bool {
    let Some(station) = db.unit(yard.def).filter(|u| !u.research_slots.is_empty()) else { return true };
    let ordinary = |key| db.unit(key).is_some_and(|d| {
        d.class.0 == "pod" && !d.research_station_upgrade && d.system_upgrade.is_none()
    });
    let needs_socket = |key| ordinary(key) || (station.hosts_yards(db.profile())
        && db.unit(key).is_some_and(|d| d.class.0 == "shipyard"));
    if !needs_socket(product) { return true; }
    let capacity = station.research_slots.iter().filter(|s| s.pose.is_some()).count();
    let Some(row) = view.producer(yard.id) else { return capacity > 0 };
    if row.pods.len() >= capacity || (ordinary(product) && (row.queue.contains(&product)
        || row.pods.iter().any(|&id| view.unit(id).is_some_and(|u| u.def == product))))
    {
        return false;
    }
    row.pods.len() + row.queue.iter().filter(|&&key| needs_socket(key)).count() < capacity
}

#[derive(Clone)]
struct PlanningTech<'a> {
    own: Owned,
    db: &'a ContentDb,
    view: &'a WorldView,
    player: PlayerId,
}

impl PlanningTech<'_> {
    fn with(mut self, odf: &str, count: u32) -> Self {
        self.own = self.own.with(odf, count);
        self
    }
}

impl TechState for PlanningTech<'_> {
    fn count(&self, odf: &str) -> u32 { self.own.count(odf) }

    fn construction_count(&self, odf: &str) -> u32 {
        self.db.key(odf).map_or(0, |key| self.view.construction_count(self.player, key))
    }

    fn race(&self) -> &str { self.own.race() }

    fn has_ally(&self, race: &str) -> bool {
        self.has_other_team(&TeamRequirement { ally: true, race: Some(race.into()), objects: Vec::new() })
    }

    fn has_other_team(&self, requirement: &TeamRequirement) -> bool {
        sta_sim::tech::other_team_in_view(self.db, self.view, self.player, requirement)
    }
}

#[derive(Debug, Clone, Copy)]
struct Foe {
    id: EntityId,
    pos: Vec3,
    armed: bool,
    base: bool,
    intrinsic_value: Fixed,
    strength: Fixed,
}

/// What the planner holds back from the seat's means: stock per resource, team crew and officers.
struct Reserve {
    stock: Vec<Fixed>,
    crew: Fixed,
    officers: Fixed,
}

/// The skirmish AI of one seat.
#[derive(Debug)]
pub struct SkirmishController {
    cfg: SkirmishConfig,
    instant_action: bool,
    period: Tick,
    /// Where the strategy cycle started on the game clock ([`Self::reset_strategy_cycle`]).
    strategy_epoch: Tick,
    last_strategy_clock: Option<Tick>,
    rng: u64,
    seq: u32,
    /// Orders sent, by seq, until a rejection could no longer come.
    sent: BTreeMap<u32, Sent>,
    /// Build orders queued per yard, oldest first: `(seq, def)`.
    queued: BTreeMap<EntityId, Vec<(u32, ContentKey)>>,
    /// Rigs on their way to a site, with the def and when they were sent.
    rig_jobs: BTreeMap<EntityId, (ContentKey, Tick, Vec3)>,
    /// Ring points tried for a station (the games without bases).
    sites_used: usize,
    /// What each unit is doing, as far as this controller ordered it.
    orders: BTreeMap<EntityId, OrderKey>,
    /// Mining nodes seen: position and resource id.
    nodes: BTreeMap<EntityId, (Vec3, u8)>,
    /// The definition of each node seen, so a freighter is sent to any node that gives a resource
    /// it can carry, not only one whose own resource it carries (saved from state version 3).
    node_defs: BTreeMap<EntityId, ContentKey>,
    /// Which node each miner works.
    mining: BTreeMap<EntityId, EntityId>,
    waves: Vec<Wave>,
    wave_size: usize,
    /// Size of the wave that goes next: drawn from the seeded generator
    /// between the AIP's minimum and the current ceiling.
    next_wave: usize,
    /// Last attack on each unit, with its attacker, as point defence counts them (AI-04).
    pd_attacked: BTreeMap<EntityId, (Tick, EntityId)>,
    /// Units whose point defence is on, from `PointDefenceChanged`.
    pd_on: BTreeSet<EntityId>,
    distress: Option<distress::Distress>,
    /// Armada II family idle scouts: whether each own `scout` craft drew the scout job.
    scout_draws: BTreeMap<EntityId, bool>,
    /// The last resource plan sent (saved from state version 5).
    plan_sent: Option<ResourcePlan>,
    /// The last scouting plan sent (saved from state version 11).
    scout_plan_sent: Option<ScoutPlan>,
    /// Where the resource plan's cursor may stand (saved from state version 6).
    plan_cursor: PlanCursor,
    /// Armada II family: whether the sim was last told that the seat's plan skips the
    /// tech test; `None` before the first report, which the sim takes as no (saved
    /// from state version 12).
    tech_skip_sent: Option<bool>,
    /// Armada II family: the bases the seat has founded (saved from state version 16).
    base_sites: base_sites::BaseSites,
    /// The enemy stations the seat's team has seen at some time, for the all-out attack (`posture`; saved from state
    /// version 15).
    seen_stations: BTreeSet<EntityId>,
    /// Armada II family: the seat's strategic map (saved from state version 7).
    strategic: Option<strategic_map::StrategicMap>,
    /// Armada II family: the seat's goals, squads and pairings (saved from state version 8).
    goals: Option<goals::Goals>,
    /// Armada II family: the seat's fleets and strike forces (saved from state version 9).
    fleets: Option<fleets::Fleets>,
    /// The seat's difficulty (skirmish presets; a mission's seats are normal).
    difficulty: posture::Difficulty,
    /// Armada II family skirmish: the plan files loaded as the match goes, the stance and the
    /// all-out attacks (saved from state version 10).
    posture: posture::Posture,
    /// The tuning as the setup made it, before any posture load: a restored posture's loads are
    /// laid over it again.
    setup_params: Params,
    /// A station's distress call forces the team's map and planning pass on the next AI step
    /// (saved from state version 10).
    forced_pass: bool,
    /// When each own unit last fired: a unit that fired within the distress window has a target
    /// (saved from state version 10).
    engaged: BTreeMap<EntityId, Tick>,
}

/// Economy plans a resource plan's cursor may sit on one row it could build, with no unit of it
/// added, before it moves past that row (about two minutes at the default period).
const PLAN_STALL_PLANS: u32 = 240;

/// The resource plan's cursor beyond what the counts say. STA64's planner may never finish a row
/// the AIP lists (a count above its own targets, a lost unit it does not replace); the engine's
/// cursor is the AIP planner's own and moves on. A row the cursor has sat on for
/// [`PLAN_STALL_PLANS`] economy plans in which the team could build it (unlocked and paid for)
/// without a unit of it added is passed for good (interim, an STA64 rule; the engine's cursor
/// advance was not read). Plans spent waiting for the tree or the cost do not count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PlanCursor {
    /// Rows before this one are passed over.
    floor: usize,
    /// The row it sits on, the count built of it, and for how many plans.
    at: usize,
    built: usize,
    plans: u32,
}

impl PlanCursor {
    /// One plan at `cursor` with `built` of its unit; it counts only when the team could build
    /// the row now (`ready`). True when that row has just been passed for good (the floor moved).
    fn stalled(&mut self, cursor: usize, built: usize, rows: usize, ready: bool) -> bool {
        if cursor >= rows || (cursor, built) != (self.at, self.built) {
            *self = PlanCursor { floor: self.floor, at: cursor, built, plans: u32::from(ready) };
            return false;
        }
        if !ready {
            return false;
        }
        self.plans += 1;
        if self.plans < PLAN_STALL_PLANS {
            return false;
        }
        *self = PlanCursor { floor: cursor + 1, at: usize::MAX, built: 0, plans: 0 };
        true
    }
}

impl SkirmishController {
    pub fn new(cfg: SkirmishConfig) -> SkirmishController {
        Self::with_period(cfg, PERIOD)
    }

    fn with_period(cfg: SkirmishConfig, period: Tick) -> SkirmishController {
        // splitmix64 wants a nonzero-ish start; mix the seat in.
        // Both are mixed first: XORing the raw values would make one seat's
        // stream another seed's stream shifted by a draw.
        let rng = mix(cfg.seed) ^ mix(u64::from(cfg.player.0) + 1);
        let wave_size = cfg.params.min_attack.max(1);
        let strategic = Self::new_strategic_map(&cfg);
        let goals = strategic.as_ref().map(goals::Goals::new);
        let fleets = goals.as_ref().map(|_| fleets::Fleets::default());
        let setup_params = cfg.params.clone();
        SkirmishController {
            cfg,
            instant_action: false,
            period,
            strategy_epoch: 0,
            last_strategy_clock: None,
            rng,
            seq: 0,
            sent: BTreeMap::new(),
            queued: BTreeMap::new(),
            rig_jobs: BTreeMap::new(),
            sites_used: 0,
            orders: BTreeMap::new(),
            nodes: BTreeMap::new(),
            node_defs: BTreeMap::new(),
            mining: BTreeMap::new(),
            waves: Vec::new(),
            wave_size,
            next_wave: wave_size,
            pd_attacked: BTreeMap::new(),
            pd_on: BTreeSet::new(),
            distress: None,
            scout_draws: BTreeMap::new(),
            plan_sent: None,
            scout_plan_sent: None,
            plan_cursor: PlanCursor::default(),
            tech_skip_sent: None,
            base_sites: Default::default(),
            seen_stations: BTreeSet::new(),
            strategic,
            goals,
            fleets,
            difficulty: posture::Difficulty::Normal,
            posture: posture::Posture::default(),
            setup_params,
            forced_pass: false,
            engaged: BTreeMap::new(),
        }
    }

    /// Replace the tuning while the controller keeps its state (AI-06: a mission
    /// loading an AIP). The wave ceiling is kept inside the new range.
    pub fn set_params(&mut self, mut params: Params) {
        params.max_attack = params.max_attack.max(params.min_attack);
        self.cfg.params = params.clone();
        self.setup_params = params;
        let (lo, hi) = (self.cfg.params.min_attack.max(1), self.cfg.params.max_attack.max(1));
        self.wave_size = self.wave_size.clamp(lo, hi);
        self.next_wave = self.next_wave.clamp(lo, self.wave_size);
    }

    fn a1_strategy_period(&self) -> Option<Tick> {
        self.cfg.params.strategy_period.filter(|&period| {
            period > 0 && Planner::of(self.cfg.content.profile()) == Planner::ArmadaOne
        })
    }

    fn a1_strategy_due(&self, clock: Tick) -> bool {
        let Some((period, elapsed)) = self.a1_strategy_period().zip(clock.checked_sub(self.strategy_epoch)) else {
            return false;
        };
        // The native cycle staggers by one-based team number (Armada I executable, static).
        let team = u64::from(self.cfg.player.0) + 1;
        self.last_strategy_clock != Some(clock) && (elapsed % 1_000_000) % period == team
    }

    /// A script restarts the strategy cycle at `clock`. Whether the seat's planner keeps such a
    /// cycle; else its next plan is simply due now.
    pub(crate) fn reset_strategy_cycle(&mut self, clock: Tick) -> bool {
        match Planner::of(self.cfg.content.profile()) {
            Planner::ArmadaOne => {
                self.strategy_epoch = clock;
                self.last_strategy_clock = None;
                self.a1_strategy_period().is_some()
            }
            // The next AI step is the cycle's step 0. The engines ran this step's planner before the script, so a pass
            // that falls due on it goes by the old count ([`Self::strategy_clock`] is asked first).
            Planner::Strategic => {
                self.strategy_epoch = (clock / AI_STEP_TICKS + 1) * AI_STEP_TICKS;
                true
            }
            Planner::Plain => false,
        }
    }

    /// Whether all teams share one strategy cycle, which a script restarts for all of them at once.
    pub(crate) fn shares_the_strategy_cycle(&self) -> bool {
        Planner::of(self.cfg.content.profile()) == Planner::Strategic
    }

    /// Whether an order a mission script gives a ship stands against the seat's own of the same tick.
    pub(crate) fn a_scripts_order_stands(&self) -> bool {
        rules::a_scripts_order_stands(self.cfg.content.profile())
    }

    /// The Armada II family's clock of the planner's slots (map, goals, matching): the game clock since the cycle
    /// last started.
    fn strategy_clock(&self, clock: Tick) -> Tick {
        clock.saturating_sub(self.strategy_epoch)
    }

    /// Number this controller's commands from `base` (clear of another sender
    /// for the same player).
    pub fn set_seq_base(&mut self, base: u32) {
        self.seq = base;
    }

    /// The tuning in force.
    pub fn params(&self) -> &Params {
        &self.cfg.params
    }

    /// For [`Registry::register_seat`](crate::Registry::register_seat).
    pub(crate) fn for_seat(setup: &GameSetup, player: PlayerId) -> Box<dyn Controller> {
        match SkirmishConfig::for_instant_action(setup, player) {
            Some(cfg) => Self::instant_action(cfg, PERIOD, posture::Difficulty::Normal),
            // A seat that is not in the setup has nothing to play.
            None => Box::new(crate::IdleController),
        }
    }

    /// Presets change only planner timing and the existing economy and fleet targets.
    pub(crate) fn easy_for_seat(setup: &GameSetup, player: PlayerId) -> Box<dyn Controller> {
        match SkirmishConfig::for_instant_action(setup, player) {
            Some(mut cfg) => {
                cfg.params.miners = 2;
                cfg.params.defence = 1;
                cfg.params.min_attack = 6;
                cfg.params.max_attack = 8;
                Self::instant_action(cfg, 30, posture::Difficulty::Easy)
            }
            None => Box::new(crate::IdleController),
        }
    }

    pub(crate) fn hard_for_seat(setup: &GameSetup, player: PlayerId) -> Box<dyn Controller> {
        match SkirmishConfig::for_instant_action(setup, player) {
            Some(mut cfg) => {
                cfg.params.miners = 4;
                cfg.params.min_attack = 3;
                Self::instant_action(cfg, 5, posture::Difficulty::Hard)
            }
            None => Box::new(crate::IdleController),
        }
    }

    /// The computer player that plays on for a seat whose player left a network match: the
    /// ordinary skirmish computer ([`SKIRMISH`]) for `player`, numbering its commands from
    /// `seq_base`, which the caller puts past every command the seat's player sent (the lockstep
    /// router refuses a number it has seen). It starts from whatever the seat holds when it
    /// first thinks. A seat that is not in the setup gets the idle controller.
    pub fn taking_over(setup: &GameSetup, player: PlayerId, seq_base: u32) -> Box<dyn Controller> {
        match SkirmishConfig::for_instant_action(setup, player) {
            Some(cfg) => {
                let mut controller = Self::skirmish_seat(cfg, PERIOD, posture::Difficulty::Normal);
                controller.set_seq_base(seq_base);
                Box::new(controller)
            }
            None => Box::new(crate::IdleController),
        }
    }

    fn instant_action(cfg: SkirmishConfig, period: Tick, difficulty: posture::Difficulty) -> Box<dyn Controller> {
        Box::new(Self::skirmish_seat(cfg, period, difficulty))
    }

    /// A skirmish seat's controller of `difficulty`.
    fn skirmish_seat(cfg: SkirmishConfig, period: Tick, difficulty: posture::Difficulty) -> SkirmishController {
        let mut controller = Self::with_period(cfg, period);
        controller.instant_action = true;
        controller.difficulty = difficulty;
        controller.enable_skirmish_distress();
        controller
    }

    fn next_u64(&mut self) -> u64 {
        draw(&mut self.rng)
    }

    /// Learn from the last tick's events (every call, whatever the period).
    fn absorb(&mut self, tick: Tick, events: &[SimEvent]) {
        let me = self.cfg.player;
        for e in events {
            match e {
                // The sim ended a move order it could not serve (the stuck-order
                // watch: no nearer for a long while): forget it, so the next plan
                // sends the order again. `OrderBlocked` alone is a hold that keeps
                // the order, so it is not this. Only this seat's craft have a memo.
                SimEvent::OrderAbandoned { id } => {
                    self.orders.remove(id);
                    // A builder's station went with the order. The search for its next site has moved on from the
                    // point it was sent to.
                    self.rig_jobs.remove(id);
                }
                SimEvent::SiteOutOfReach { builder, site, from } if self.rig_jobs.contains_key(builder) => {
                    self.base_sites.shut_in(*site, *from);
                }
                SimEvent::Rejected { player, seq } if *player == me => {
                    if let Some(s) = self.sent.remove(seq) {
                        for u in &s.units {
                            self.orders.remove(u);
                            self.mining.remove(u);
                        }
                        if let Some(b) = s.builder {
                            self.rig_jobs.remove(&b);
                            if let Some(q) = self.queued.get_mut(&b) {
                                q.retain(|(s, _)| s != seq);
                            }
                        }
                    }
                }
                // A mission script took a job out of the queue: it is no longer under way.
                SimEvent::ScriptDequeued { builder, what } => {
                    if let Some(q) = self.queued.get_mut(builder)
                        && let Some(at) = q.iter().rposition(|(_, def)| def == what)
                    {
                        q.remove(at);
                    }
                }
                SimEvent::Built { builder, .. } => {
                    if let Some(q) = self.queued.get_mut(builder).filter(|q| !q.is_empty()) {
                        q.remove(0);
                    }
                    self.rig_jobs.remove(builder);
                }
                // Drop the pending-job count once deployment starts; the view's
                // BUILDING flag keeps the rig unavailable while it welds, its producer
                // row a craft that turns into the station.
                SimEvent::BuildStarted { builder, .. } => {
                    self.rig_jobs.remove(builder);
                }
                _ => {}
            }
        }
        self.sent.retain(|_, s| tick.saturating_sub(s.tick) < SENT_KEEP);
    }

    /// Forget the jobs of the builders that are gone (`own`: this seat's units) and those nothing came of. A builder
    /// under way keeps its job however long the way is: a new order might send it elsewhere halfway.
    fn forget_rig_jobs(&mut self, view: &WorldView, own: &BTreeSet<EntityId>) {
        self.rig_jobs.retain(|id, (_, since, _)| {
            own.contains(id) && (view.tick.saturating_sub(*since) < RIG_TIMEOUT || view.attrs.under_way.binary_search(id).is_ok())
        });
    }

    fn issue(&mut self, tick: Tick, out: &mut Vec<Command>, units: Vec<EntityId>, order: Order, key: Option<OrderKey>, builder: Option<EntityId>) -> u32 {
        let seq = self.seq;
        self.seq += 1;
        if let Some(k) = key {
            for &u in &units {
                self.orders.insert(u, k);
            }
        }
        self.sent.insert(seq, Sent { tick, units, builder });
        out.push(Command { player: self.cfg.player, seq, kind: CommandKind::Order(order) });
        seq
    }

    /// Send `unit` somewhere, unless it already has that order.
    fn go(&mut self, tick: Tick, out: &mut Vec<Command>, unit: EntityId, to: Vec3) {
        let key = OrderKey::Move(to.x.to_bits(), to.z.to_bits());
        if self.orders.get(&unit) != Some(&key) {
            self.issue(tick, out, vec![unit], Order::Move { units: vec![unit], to, queue: false, mode: None }, Some(key), None);
        }
    }

    /// Bring `unit` to bear on a target: close in until its guns reach, then
    /// attack.
    fn engage(&mut self, tick: Tick, out: &mut Vec<Command>, unit: &Own, target: &Foe) {
        let range = engage_range(&self.cfg.content, unit.def);
        if dist(unit.pos, target.pos) <= range {
            let key = OrderKey::Attack(target.id);
            if self.orders.get(&unit.id) != Some(&key) {
                let o = Order::Attack { units: vec![unit.id], target: target.id };
                self.issue(tick, out, vec![unit.id], o, Some(key), None);
            }
        } else {
            self.go(tick, out, unit.id, toward(target.pos, unit.pos, range * Fixed::from_f64(0.6)));
        }
    }

    fn plan(&mut self, view: &WorldView, me: &PlayerView, out: &mut Vec<Command>, economy_due: bool) {
        let db = Arc::clone(&self.cfg.content);
        let seat = self.cfg.player;
        let mut own: Vec<Own> = Vec::new();
        // Flagged own craft and buildings: (class, finished). They count as tech-tree
        // prerequisites but not toward build totals or any planning list.
        let mut flagged: Vec<(ContentKey, bool)> = Vec::new();
        let mut foes: Vec<Foe> = Vec::new();
        // Its own units from `units`: the view leaves `hidden = 1` objects out of
        // every visible set, but a seat's hidden pods (Roots' `fed_effectsS`, FO's
        // research pods) still count as tech-tree prerequisites, as in the sim.
        let mine = view.units.iter().filter(|u| u.owner == seat);
        let others = view.visible_to(seat).into_iter().filter(|u| u.owner != seat);
        for u in mine.chain(others) {
            if u.flags.contains(UnitFlags::DYING) {
                continue;
            }
            if u.owner == seat {
                // Special forces (LUA-28; read from the executable, static): the strategic AI
                // does not use a flagged craft (no goal, wave, defence or build-total role,
                // so it builds replacements) and gives it no automatic jobs. Only the player
                // or the script orders it. It still counts for tech-tree prerequisites (the
                // rule names build totals only). Drawn scouts and strike-force ships stay in the
                // totals ([`Self::reserved_ship_counts`]).
                if view.is_special_forces(u.id) && !self.reserved_ship_counts(u.id) {
                    flagged.push((u.def, finished(u)));
                    continue;
                }
                own.push(Own {
                    id: u.id,
                    def: u.def,
                    pos: u.pos,
                    role: fleet_role(&db, u.def),
                    finished: finished(u),
                    welding: u.flags.contains(UnitFlags::BUILDING),
                });
            } else if me.relations.iter().any(|&(p, r)| p == u.owner && r == Relation::Enemy) {
                // A station under construction takes no attack order.
                if !finished(u) {
                    continue;
                }
                // AI-05: an enemy derelict (crew below one of a crew maximum) is no target: the AI
                // does not shoot derelicts apart (WORKPLAN row, Roots changelog; not measured).
                if u.crew.is_some_and(|[now, max]| now < Fixed::ONE && max > Fixed::ZERO) {
                    continue;
                }
                // Interim: an enemy that shows this seat's or an ally's colours is no target, as the
                // seat's ships pass over it by themselves. Whose owner Armada I asks is not read.
                let shown = view.perceived_owner(u.id).unwrap_or(u.owner);
                if shown == seat || me.relations.contains(&(shown, Relation::Ally)) {
                    continue;
                }
                let Some(def) = db.unit(u.def) else { continue };
                let role = role_of(&db, u.def);
                let kind = EntityKind::of_def(def);
                if role != Role::Other || kind == EntityKind::Station
                    || (Planner::of(db.profile()) == Planner::ArmadaOne && kind == EntityKind::Craft)
                {
                    foes.push(Foe {
                        id: u.id, pos: u.pos, armed: role == Role::Warship, base: def.is_starbase,
                        intrinsic_value: def.stats.intrinsic_value.unwrap_or(Fixed::from_f64(0.5)),
                        strength: a1_goals::combat_strength(def, u.hull[1]),
                    });
                }
            } else if view.player(u.owner).is_none() {
                // Neutral: a mining node, once somebody's sensors reach it.
                if let Some(d) = db.unit(u.def).filter(|d| EntityKind::mineable_def(d) && !d.fleet_policy.ignore_interface) {
                    let res = sta_content::resources::def_node_slot(d) as u8;
                    self.nodes.insert(u.id, (u.pos, res));
                    self.node_defs.insert(u.id, u.def);
                }
            }
        }
        let ids: BTreeSet<EntityId> = own.iter().map(|o| o.id).collect();
        let repairing: BTreeSet<EntityId> = own.iter().filter(|o| view.is_retreating(o.id) || view.refitting_into(o.id).is_some()).map(|o| o.id).collect();
        self.orders.retain(|id, _| ids.contains(id) && !repairing.contains(id));
        let known = &self.nodes;
        // A no-node Mine order (Armada II family) stays while the freighter lives.
        self.mining.retain(|id, node| ids.contains(id) && (*node == EntityId::NONE || known.contains_key(node)));
        self.queued.retain(|id, _| ids.contains(id));
        self.forget_rig_jobs(view, &ids);
        self.scout_draws.retain(|id, _| ids.contains(id));
        self.waves.iter_mut().for_each(|w| w.members.retain(|m| ids.contains(m) && !repairing.contains(m)));
        self.waves.retain(|w| !w.members.is_empty());

        let stations: Vec<Vec3> = own.iter().filter(|o| matches!(o.role, Role::Yard | Role::Fort)).map(|o| o.pos).collect();
        let home = if stations.is_empty() {
            self.cfg.home
        } else {
            let n = Fixed::from_int(stations.len() as i32);
            let sum = stations.iter().fold(Vec3::ZERO, |a, p| Vec3 { x: a.x + p.x, y: a.y + p.y, z: a.z + p.z });
            Vec3 { x: sum.x / n, y: sum.y / n, z: sum.z / n }
        };

        // Scouts and craft queued for repair still count toward the build totals; no other job takes them.
        let not_repairing: Vec<Own> = own.iter().filter(|unit| !repairing.contains(&unit.id)).copied().collect();
        let scouts = self.idle_scouts(view, &not_repairing, out);
        let mut active: Vec<Own> = not_repairing.into_iter().filter(|unit| !scouts.contains(&unit.id)).collect();
        if economy_due {
            // A craft that is turning into a station carries no BUILDING flag. For this plan it counts as at its job, so
            // it gets no further order and the coming station counts.
            let turning: Vec<_> = own.iter().filter(|o| o.role == Role::Evolver).filter_map(|o| {
                Some((o.id, (turning_into(&db, view, o.id, o.def)?, view.tick, o.pos)))
            }).collect();
            self.rig_jobs.extend(turning.iter().copied());
            self.economy(view, me, &own, &flagged, out);
            for (id, _) in turning {
                self.rig_jobs.remove(&id);
            }
            active.retain(|u| !out.iter().any(|c| matches!(c.kind, CommandKind::Order(Order::Refit { source, .. }) if source == u.id)));
            self.mine(view.tick, me, &active, home, out);
        }
        let period = self.a1_strategy_period();
        // A seat with the Armada II family planner sends no waves and keeps no home guard: its
        // fleets give every warship order (`fleets`).
        if self.goals.is_none() && (period.is_none() || self.a1_strategy_due(view.clock)) {
            self.military(view.tick, &active, &foes, &stations, home, out);
            self.last_strategy_clock = period.map(|_| view.clock);
        }
    }

    /// Orders for the builders: yards queue units, rigs deploy stations.
    fn economy(&mut self, view: &WorldView, me: &PlayerView, own: &[Own], flagged: &[(ContentKey, bool)], out: &mut Vec<Command>) {
        let tick = view.tick;
        let db = Arc::clone(&self.cfg.content);
        let rows = self.cfg.params.build_list.clone();
        let mut total: BTreeMap<ContentKey, usize> = BTreeMap::new();
        let mut state = Owned::new(&self.cfg.race);
        let mut done: BTreeMap<ContentKey, u32> = BTreeMap::new();
        for o in own {
            *total.entry(view.refitting_into(o.id).unwrap_or(o.def)).or_default() += 1;
            if o.finished {
                *done.entry(o.def).or_default() += 1;
            }
        }
        for &(k, finished) in flagged {
            if finished {
                *done.entry(k).or_default() += 1;
            }
        }
        for (&k, &n) in &done {
            if let Some(name) = db.name(k) {
                state = state.with(name, n);
            }
        }
        let state = PlanningTech { own: state, db: &db, view, player: self.cfg.player };
        for q in self.queued.values() {
            for &(_, k) in q {
                *total.entry(k).or_default() += 1;
            }
        }
        for &(k, _, _) in self.rig_jobs.values() {
            *total.entry(k).or_default() += 1;
        }
        let count_role = |total: &BTreeMap<ContentKey, usize>, role: Role| -> usize {
            total.iter().filter(|(k, _)| role_of(&db, **k) == role).map(|(_, n)| *n).sum()
        };

        // What is held back: each resource, the team crew and the officers. The Armada II family's builds take
        // the built class's `crewCost` from the team crew with the other costs, and start only when
        // the crew covers it, even a cost of 0 (read from the executables and hooks, static). A race
        // whose builds take no crew counts 0.
        let seat = self.cfg.player;
        let uses_crew = view.uses_crew(seat);
        let crew_cost = |d: &sta_content::UnitDef| db.profile().is_armada2().then_some(if uses_crew { d.crew } else { Fixed::ZERO });
        let mut reserve = Reserve { stock: vec![Fixed::ZERO; me.resources.len().max(4)], crew: Fixed::ZERO, officers: Fixed::ZERO };
        let add = |reserve: &mut Reserve, d: &sta_content::UnitDef| {
            for (i, &c) in view.build_cost(seat, &d.build.cost).iter().enumerate() {
                if i >= reserve.stock.len() {
                    reserve.stock.resize(i + 1, Fixed::ZERO);
                }
                reserve.stock[i] = reserve.stock[i] + c;
            }
            if let Some(crew) = crew_cost(d) {
                reserve.crew = reserve.crew + crew;
            }
            reserve.officers = reserve.officers + d.build.officers.max(Fixed::ZERO);
        };
        // Unless the game charges on queueing, what waits behind a yard's head
        // item is not paid for yet: keep that money out of reach.
        if !db.features().pay_on_queue {
            for q in self.queued.values() {
                for &(_, k) in q.iter().skip(1) {
                    if let Some(d) = db.unit(k) {
                        add(&mut reserve, d);
                    }
                }
            }
        }
        // The planner counts officers like a resource: what needs more than are free waits (read from the
        // executable, static, for the Armada II family; in the other games because the sim refuses it as well).
        // What needs none is never held up, as in the sim. `[0, 0]` is a match without a limit or one with a limit of 0;
        // the seat's own row tells them apart.
        let [officers_used, officer_limit] = me.officers;
        let officers_limited = me.officers != [Fixed::ZERO; 2]
            || view.attrs.seats.iter().any(|row| row.player == seat && row.officer_limit.is_some());
        let officers_free = |d: &sta_content::UnitDef, reserve: &Reserve| {
            d.build.officers <= Fixed::ZERO || !officers_limited || d.build.officers <= officer_limit - officers_used - reserve.officers
        };
        // With a limit of 0 what needs officers can never be paid for: the planner passes it over rather than wait for
        // good (STA64's own).
        let officers_never = |d: &sta_content::UnitDef| officers_limited && officer_limit <= Fixed::ZERO && d.build.officers > Fixed::ZERO;
        // A price above what the side's store can hold is never paid either: the planner passes the class over rather
        // than wait for it or hold money back for it (STA64's own; docs/DIFFERENCES.md).
        let store_never = |d: &sta_content::UnitDef| {
            view.build_cost(seat, &d.build.cost).iter().enumerate()
                .any(|(slot, &cost)| cost > Fixed::ZERO && view.store_cap(&db, seat, slot).is_some_and(|cap| cost > cap))
        };
        let affordable = |def: ContentKey, reserve: &Reserve| -> bool {
            db.unit(def).is_some_and(|d| {
                // The seat's handicapped cost, as the original's AI reads its needs (read from the
                // executables, static).
                view.build_cost(seat, &d.build.cost).iter().enumerate().all(|(i, &c)| {
                    c <= Fixed::ZERO
                        || me.resources.get(i).copied().unwrap_or(Fixed::ZERO) - reserve.stock.get(i).copied().unwrap_or(Fixed::ZERO) >= c
                }) && crew_cost(d).is_none_or(|crew| me.crew.is_none_or(|have| crew <= have - reserve.crew)) && officers_free(d, reserve)
            })
        };
        let spend = |def: ContentKey, reserve: &mut Reserve| {
            if let Some(d) = db.unit(def) {
                add(reserve, d);
            }
        };
        let skips_tech = self.plan_skips_tech();
        let listed: BTreeSet<ContentKey> = rows.iter().filter_map(|row| db.key(&sta_content::techtree::stem(&row.unit))).collect();
        let buildable = |builder: ContentKey| -> Vec<ContentKey> {
            let Some(u) = db.unit(builder) else { return Vec::new() };
            u.build.list.iter()
                .filter(|d| d.key != ContentKey::NONE)
                .filter(|d| !db.unit(d.key).is_some_and(officers_never))
                .filter(|d| !db.unit(d.key).is_some_and(store_never))
                .filter(|d| db.tech_tree().is_none_or(|tree| tree.allows_ai_build(&db, &d.odf, &u.odf, &state, skips_tech && listed.contains(&d.key))))
                .map(|d| d.key)
                .collect()
        };
        let needs_site = |builder, product| {
            db.unit(builder).zip(db.unit(product))
                .is_some_and(|(b, p)| EntityKind::build_requires_site(b, p))
        };
        // Roots counts promoted and replacement units with equal positive tags toward the same
        // AIP build goal. The tech tree and ordinary role totals above still use the actual ODF.
        let variant_tag = |key: ContentKey| {
            db.unit(key)
                .filter(|_| db.profile() == Profile::Fo4)
                .and_then(|unit| unit.stats.distance_below_grid)
                .filter(|tag| *tag > Fixed::ZERO)
        };
        let list_count = |total: &BTreeMap<ContentKey, usize>, key| {
            if let Some(tag) = variant_tag(key) {
                total.iter().filter(|(key, _)| variant_tag(**key) == Some(tag)).map(|(_, n)| n).sum()
            } else {
                total.get(&key).copied().unwrap_or(0)
            }
        };
        let mut list_limits = BTreeMap::new();
        let mut variant_limits = BTreeMap::<Fixed, usize>::new();
        for r in &rows {
            let Some(key) = db.key(&sta_content::techtree::stem(&r.unit)) else { continue };
            let limit = match r.max.filter(|&m| m > 0) {
                Some(m) => m as usize,
                None => ((r.count.to_bits() >> 32).max(1)) as usize,
            };
            list_limits.entry(key).or_insert(limit);
            if let Some(tag) = variant_tag(key) {
                variant_limits.entry(tag).and_modify(|n| *n = (*n).max(limit)).or_insert(limit);
            }
        }
        // What one row asks for: `m_buildMAX` caps what a row ever orders, below zero not at all; here it only caps the
        // number.
        let row_asks = |row: &sta_content::BuildItem| {
            let count = (row.count.to_bits() >> 32).max(0);
            row.max.filter(|&max| max >= 0).map_or(count, |max| count.min(max)) as usize
        };
        // Freighters. Where they come from the build list ([`rules::lists_its_freighters`]) a row asks for its number on
        // top of the rows of the same class before it, and `min_resource_force` is no count of them. STA64's own on top,
        // so that no list can stop a seat for good: a seat without a freighter builds one before anything else, and
        // passes the rows over with [`params::MINERS_MAX`] of them or with nothing left on the map to mine. It then takes
        // that first freighter only when it can pay, without waiting for it.
        let from_list = !rows.is_empty() && rules::lists_its_freighters(db.profile());
        let to_mine = view.mission_cargo.nodes.iter().any(|(_, left)| left.iter().any(|&left| left != Fixed::ZERO))
            || view.mission_objects.nodes.iter().any(|node| node.infinite);
        let waits_for_miners = !from_list || to_mine;
        let keep_miners = if from_list { self.cfg.params.miners.min(1) } else { self.cfg.params.miners };
        let most_miners = if from_list && to_mine { params::MINERS_MAX } else { 0 };
        let mut asked: BTreeMap<ContentKey, usize> = BTreeMap::new();
        // Each row's class and how many of it there may be once the row is done.
        let row_limits: Vec<Option<(ContentKey, usize)>> = rows.iter().map(|row| {
            let key = db.key(&sta_content::techtree::stem(&row.unit))?;
            if from_list && role_of(&db, key) == Role::Miner {
                let asked = asked.entry(key).or_default();
                *asked = asked.saturating_add(row_asks(row));
                return Some((key, *asked));
            }
            Some((key, *list_limits.get(&key)?))
        }).collect();
        // Whether a row still asks for one more, with `total` built or on the way.
        let unmet = |total: &BTreeMap<ContentKey, usize>, row: usize| {
            row_limits[row].filter(|&(key, limit)| {
                (role_of(&db, key) != Role::Miner || count_role(total, Role::Miner) < most_miners) && list_count(total, key) < limit
            }).map(|(key, _)| key)
        };
        // The first row still open that a yard with these `options` can queue.
        let next_row = |total: &BTreeMap<ContentKey, usize>, options: &[ContentKey]| {
            (0..rows.len()).filter_map(|row| unmet(total, row)).find(|key| options.contains(key))
        };
        if db.profile().is_armada2() {
            // A row the team's tree withholds or does not list can never be finished, unless the plan skips
            // the tech test: the cursor passes it, or it would hold the window for good.
            // The same for a row that needs officers in a match that allows none.
            let ruled_out = |key: ContentKey| !skips_tech && db.tech_tree().zip(db.unit(key)).is_some_and(|(tree, unit)| {
                matches!(tree.availability(&unit.odf, &state), Availability::Withheld | Availability::NotListed)
            });
            let never = |key: ContentKey| ruled_out(key) || db.unit(key).is_some_and(officers_never) || db.unit(key).is_some_and(store_never);
            let built = |key| list_count(&total, key);
            let open = |row: usize| unmet(&total, row).is_some_and(|key| !never(key));
            // The engine reads the seat's handicapped costs here too (read from the executable, static).
            let cost = |cost: &[Fixed]| view.build_cost(seat, cost);
            let (mut plan, cursor) = Self::resource_plan(&db, &rows, &self.cfg.params, self.plan_cursor.floor, open, cost);
            let at = rows.get(cursor).and_then(|row| db.key(&sta_content::techtree::stem(&row.unit)));
            let progress = at.map_or(0, built);
            // Only a row the team could build now counts towards passing it: one it waits on
            // (locked, or saving for its cost) keeps asking for what it needs.
            let ready = at.is_some_and(|key| affordable(key, &reserve)
                && (skips_tech || db.tech_tree().zip(db.unit(key)).is_none_or(|(tree, unit)| tree.availability(&unit.odf, &state).is_available())));
            if self.plan_cursor.stalled(cursor, progress, rows.len(), ready) {
                (plan, _) = Self::resource_plan(&db, &rows, &self.cfg.params, self.plan_cursor.floor, open, cost);
            }
            self.send_plan(out, plan);
        }

        // Without an AIP, a yard's miner may be locked behind a station the
        // rig can build. Use the tech tree's missing prerequisite rather than
        // guessing a station by name or spending on an unrelated build.
        let can_make_miners = own.iter().any(|o| {
            o.role == Role::Yard && o.finished && buildable(o.def).iter().any(|&k| role_of(&db, k) == Role::Miner)
        });
        let mut miner_prereqs = BTreeSet::new();
        if rows.is_empty() && count_role(&total, Role::Miner) < self.cfg.params.miners && !can_make_miners
            && let Some(tree) = db.tech_tree()
        {
            for yard in own.iter().filter(|o| o.role == Role::Yard && o.finished) {
                let Some(name) = db.name(yard.def) else { continue };
                for option in tree.build_options(&db, name, &state, true) {
                    if role_of(&db, option.def.key) != Role::Miner { continue; }
                    if let Availability::Locked { unmet, .. } = option.availability {
                        for missing in unmet {
                            if let Unmet::Missing(name) = missing
                                && let Some(key) = db.key(&name).filter(|&k| is_station(&db, k))
                            {
                                miner_prereqs.insert(key);
                            }
                        }
                    }
                }
            }
        }

        // Short of miners, save for an available miner or a station an idle
        // rig can build to unlock one. Keep the budget while that rig's
        // deploy is in flight or its station is unfinished, until the newly
        // available miner can be built.
        // A locked second-level prerequisite, or no usable rig, must not
        // freeze normal yard production.
        // With the freighters from the build list, save as long for the first one, and for the next few while a yard's
        // next row is one: the warships beyond the list would spend what it costs, plan after plan.
        let miners_now = count_role(&total, Role::Miner);
        let saving_for_row = from_list && miners_now < self.cfg.params.miners && own.iter().any(|o| {
            o.role == Role::Yard && o.finished
                && next_row(&total, &buildable(o.def)).is_some_and(|key| role_of(&db, key) == Role::Miner)
        });
        let saving = saving_for_row || (waits_for_miners && miners_now < keep_miners
            && (can_make_miners
                || self.rig_jobs.values().any(|(k, _, _)| miner_prereqs.contains(k))
                || own.iter().any(|o| !o.finished && miner_prereqs.contains(&o.def))
                || own.iter().any(|o| {
                    o.role == Role::Rig && o.finished && buildable(o.def).iter().any(|k| miner_prereqs.contains(k) && total.get(k).copied().unwrap_or(0) == 0)
                })));

        // A Classic starbase can build a freighter without accepting its
        // cargo. With no authored build list, fund one usable drop-off before
        // yards spend the opening stock. Count pending jobs and unfinished
        // stations too. A locked or unplaceable receiver must not stall play.
        let receives_dilithium = |key| db.unit(key).is_some_and(|d| {
            d.receives_freight_in(db.profile())
                && d.freight_transfer.is_none_or(|rates| rates[sta_content::resources::DILITHIUM] > Fixed::ZERO)
        });
        if db.profile() == Profile::Sta1Classic && rows.is_empty()
            && (!self.nodes.is_empty() || !self.cfg.nodes.is_empty())
            && !total.keys().copied().any(receives_dilithium)
            && own.iter().any(|o| o.role == Role::Miner && o.finished
                && db.unit(o.def).is_some_and(|d| d.can_mine_resource(sta_content::resources::DILITHIUM)))
        {
            for r in own.iter().filter(|o| o.role == Role::Rig && o.finished && !o.welding) {
                if self.rig_jobs.contains_key(&r.id) || self.queued.contains_key(&r.id) { continue; }
                let Some(what) = buildable(r.def).into_iter()
                    .filter(|&k| needs_site(r.def, k) && receives_dilithium(k) && affordable(k, &reserve))
                    .min_by_key(|&k| (cost_sum(&db, k), k)) else { continue };
                let Some(at) = self.take_construction_site(view, r.id, what) else { continue };
                spend(what, &mut reserve);
                *total.entry(what).or_default() += 1;
                self.deploy_station(tick, out, r.id, what, at);
                break;
            }
        }

        // A seat without a freighter that waits for the price of one keeps that price from its other yards and its
        // construction ships: they would spend it on the list, row after row, and the freighter would never come
        // (STA64's own, as the first freighter is). Only while a finished yard can build that freighter now: a side
        // whose yard is gone, unfinished or not allowed the freighter spends freely, on its base too.
        if from_list && waits_for_miners && miners_now == 0 {
            let first = own.iter().filter(|o| o.role == Role::Yard && o.finished)
                .flat_map(|o| buildable(o.def))
                .filter(|&k| role_of(&db, k) == Role::Miner)
                .min_by_key(|&k| (!listed.contains(&k), cost_sum(&db, k), k));
            if let Some(first) = first.filter(|&k| !affordable(k, &reserve)) {
                spend(first, &mut reserve);
            }
        }

        // Yards, ascending id.
        for y in own.iter().filter(|o| matches!(o.role, Role::Yard | Role::Evolver) && o.finished) {
            if y.role == Role::Evolver
                && (self.queued.contains_key(&y.id) || self.rig_jobs.contains_key(&y.id) || y.welding)
            {
                continue;
            }
            if self.queued.get(&y.id).map_or(0, Vec::len) >= MAX_QUEUED {
                continue;
            }
            let opts: Vec<_> = buildable(y.def).into_iter()
                .filter(|&k| !needs_site(y.def, k) && !ai_builds_like_station(&db, k) && has_pod_space(&db, view, y, k))
                .collect();
            let miners = count_role(&total, Role::Miner);
            let armies = count_role(&total, Role::Warship);
            let mut want: Option<ContentKey> = None;
            if miners < keep_miners {
                want = opts.iter().copied().filter(|&k| role_of(&db, k) == Role::Miner)
                    .filter(|&k| waits_for_miners || affordable(k, &reserve))
                    .min_by_key(|&k| (from_list && !listed.contains(&k), cost_sum(&db, k), k));
            }
            if want.is_none() {
                // The AIP's rows that this producer can queue, in order.
                want = next_row(&total, &opts);
            }
            if want.is_none() && !saving && armies < params::ARMY_CAP {
                let mut ships: Vec<ContentKey> = opts.iter().copied()
                    .filter(|&k| role_of(&db, k) == Role::Warship)
                    // The fallback must not immediately rebuild a promoted ship whose family met the AIP goal.
                    .filter(|&k| variant_tag(k).and_then(|tag| variant_limits.get(&tag))
                        .is_none_or(|&lim| list_count(&total, k) < lim))
                    .collect();
                // Strongest (dearest) first; the cheapest when nothing is affordable, to save.
                ships.sort_by_key(|&k| (std::cmp::Reverse(cost_sum(&db, k)), k));
                let pay: Vec<ContentKey> = ships.iter().copied().filter(|&k| affordable(k, &reserve)).collect();
                want = match pay.len() {
                    0 => ships.last().copied(),
                    // One time in four, anything affordable: a varied fleet.
                    n if n > 1 && self.next_u64().is_multiple_of(4) => Some(pay[(self.next_u64() % n as u64) as usize]),
                    _ => pay.first().copied(),
                };
            }
            let Some(what) = want.filter(|&k| affordable(k, &reserve)) else { continue };
            spend(what, &mut reserve);
            *total.entry(what).or_default() += 1;
            let seq = self.issue(tick, out, Vec::new(), Order::Build { builder: y.id, what, at: None }, None, Some(y.id));
            self.queued.entry(y.id).or_default().push((seq, what));
        }

        // An authored build-list row still waiting after ordinary production may be supplied by
        // one of the seat's ships at its refit yard. Never convert a ship speculatively.
        let refit_yards: Vec<_> = own.iter().filter(|o| from_list && o.finished)
            .filter_map(|o| db.unit(o.def)).filter(|d| d.has_refit_bay() && db.build_queue_limit(d) > 0).collect();
        if !refit_yards.is_empty() {
            for ship in own.iter().filter(|o| o.finished && !o.welding && !view.is_retreating(o.id) && view.refitting_into(o.id).is_none()) {
                let Some(d) = db.unit(ship.def).filter(|d| !d.refit_items.is_empty()) else { continue };
                let options: Vec<_> = d.refit_items.iter()
                    .filter(|i| db.tech_tree().is_none_or(|t| refit_yards.iter().any(|yard|
                        t.allows_ai_build(&db, &i.odf, &yard.odf, &state, skips_tech))))
                    .map(|i| i.key).collect();
                let Some(what) = next_row(&total, &options).filter(|&k| affordable(k, &reserve)) else { continue };
                spend(what, &mut reserve);
                *total.entry(what).or_default() += 1;
                self.issue(tick, out, vec![ship.id], Order::Refit { source: ship.id, what }, None, None);
            }
        }

        // Rigs deploy the stations the AIP lists, a missing miner prerequisite,
        // or (after mining starts) a producer that can make an armed craft.
        let idle_rigs: Vec<&Own> = own
            .iter()
            .filter(|o| matches!(o.role, Role::Rig | Role::Evolver) && o.finished && !o.welding
                && !self.rig_jobs.contains_key(&o.id) && !self.queued.contains_key(&o.id))
            .collect();
        // Orbit slots of planets, nearest to a rig first; each is used once. A rig on its way holds its slot, as in the
        // match.
        let (planets, mut taken) = sta_sim::production::orbit::from_view(&db, view);
        taken.extend(self.rig_jobs.values().filter(|(def, ..)| db.unit(*def).is_some_and(sta_sim::production::orbit::is_orbital)).map(|&(_, _, at)| at));
        let orbit_site = |taken: &[Vec3], from: Vec3| -> Option<Vec3> {
            let mut order: Vec<_> = planets.iter().collect();
            order.sort_by_key(|p| {
                let (dx, dz) = (p.pos.x - from.x, p.pos.z - from.z);
                (dx.abs() + dz.abs(), p.id)
            });
            order.into_iter().find_map(|p| sta_sim::production::orbit::snap(&planets, taken, p.pos).ok()).map(|slot| slot.at)
        };
        let bases = rules::BaseRules::of(db.profile());
        // For each row the station, how many there may be once the row is done, and its base. Where stations have bases
        // a row asks for its number on top of the rows of the same station before it (read from the executable, static).
        let mut asked: BTreeMap<ContentKey, usize> = BTreeMap::new();
        let site_rows: Vec<(ContentKey, usize, usize)> = rows.iter().filter_map(|row| {
            let key = db.key(&sta_content::techtree::stem(&row.unit))?;
            let limit = if bases.is_some() {
                let asked = asked.entry(key).or_default();
                *asked = asked.saturating_add(row_asks(row));
                *asked
            } else {
                *list_limits.get(&key)?
            };
            Some((key, limit, row.base.and_then(|base| usize::try_from(base).ok()).unwrap_or(0)))
        }).collect();
        // A station that may stand only near certain objects waits until one stands (`beneficialBuildForce`), and the rows
        // after it go on: STA64's own, as for an orbital station without a free orbit.
        let beneficial: Vec<_> = sta_sim::production::site::beneficial_objects(view, self.cfg.player).collect();
        let has_a_place = |k| sta_sim::production::site::Beneficial::forced(&db, k)
            .is_none_or(|rule| rule.has_a_place(beneficial.iter().copied()));
        for r in idle_rigs {
            let opts: Vec<_> = buildable(r.def).into_iter().filter(|&k| needs_site(r.def, k) && has_a_place(k)).collect();
            let row = site_rows
                .iter()
                .find(|&&(k, limit, _)| {
                    opts.contains(&k)
                        && (is_station(&db, k) || ai_builds_like_station(&db, k))
                        && list_count(&total, k) < limit
                        // An orbital station needs a free planet orbit (SIM-62).
                        && (!db.unit(k).is_some_and(sta_sim::production::orbit::is_orbital) || orbit_site(&taken, r.pos).is_some())
                });
            let want = row.map(|&(k, ..)| k)
                .or_else(|| {
                    if count_role(&total, Role::Miner) >= self.cfg.params.miners { return None; }
                    miner_prereqs.iter().copied()
                        .filter(|k| opts.contains(k) && total.get(k).copied().unwrap_or(0) == 0)
                        .filter(|&k| affordable(k, &reserve))
                        .filter(|&k| !db.unit(k).is_some_and(sta_sim::production::orbit::is_orbital) || orbit_site(&taken, r.pos).is_some())
                        .min_by_key(|&k| (cost_sum(&db, k), k))
                })
                .or_else(|| {
                    if !rows.is_empty()
                        || count_role(&total, Role::Miner) < self.cfg.params.miners
                        || (self.cfg.params.miners > 0 && !own.iter().any(|o| o.role == Role::Miner && o.finished))
                    {
                        return None;
                    }
                    // Include unfinished and in-flight producers as though complete,
                    // so another rig does not order the same missing step.
                    let existing = own.iter().filter(|o| is_station(&db, o.def)).map(|o| (o.def, o.finished))
                        .chain(self.rig_jobs.values().map(|(key, _, _)| (*key, false)));
                    if existing.into_iter().any(|(key, finished)| {
                        let future = if finished { state.clone() } else {
                            let Some(name) = db.name(key) else { return false };
                            state.clone().with(name, 1)
                        };
                        produces_armed_craft(&db, &future, key)
                    }) {
                        return None;
                    }
                    opts.iter().copied()
                        .filter(|&k| is_station(&db, k) && total.get(&k).copied().unwrap_or(0) == 0)
                        .filter(|&k| affordable(k, &reserve))
                        .filter(|&k| !db.unit(k).is_some_and(sta_sim::production::orbit::is_orbital) || orbit_site(&taken, r.pos).is_some())
                        .filter(|&k| db.name(k).is_some_and(|name| produces_armed_craft(&db, &state.clone().with(name, 1), k)))
                        .min_by_key(|&k| (cost_sum(&db, k), k))
                });
            let Some(what) = want.filter(|&k| affordable(k, &reserve)) else { continue };
            if let Some(bases) = bases {
                // A station no row asks for is for base 0.
                self.choose_base(bases, view, own, r, what, row.map_or(0, |&(.., number)| number));
            }
            let at = if db.unit(what).is_some_and(sta_sim::production::orbit::is_orbital) {
                let at = orbit_site(&taken, r.pos).expect("checked above");
                taken.push(at);
                self.end_site_search();
                Some(at)
            } else if bases.is_some() {
                self.take_base_site(view, r.id, what)
            } else {
                self.take_construction_site(view, r.id, what)
            };
            self.report_base(out);
            let Some(at) = at else { continue };
            spend(what, &mut reserve);
            *total.entry(what).or_default() += 1;
            self.deploy_station(tick, out, r.id, what, at);
        }
    }

    fn deploy_station(&mut self, tick: Tick, out: &mut Vec<Command>, builder: EntityId, what: ContentKey, at: Vec3) {
        self.issue(tick, out, vec![builder], Order::Build { builder, what, at: Some(at) }, None, Some(builder));
        self.rig_jobs.insert(builder, (what, tick, at));
    }

    /// [`Self::construction_site`] on the rings round the start, and note the point as used.
    fn take_construction_site(&mut self, view: &WorldView, builder: EntityId, what: ContentKey) -> Option<Vec3> {
        let (n, at) = self.construction_site(view, builder, what, self.cfg.home, &Default::default())?;
        self.sites_used = n + 1;
        Some(at)
    }

    /// The first point where the station `what` may stand, with its number in the search: on the grid round `centre`
    /// but for the points that sit out, or on STA64's rings round the start.
    fn construction_site(&self, view: &WorldView, builder: EntityId, what: ContentKey, centre: Vec3, resting: &station_sites::StationSites)
        -> Option<(usize, Vec3)> {
        use sta_sim::production::site;

        let db = &self.cfg.content;
        // Leave the ring cursor in place if everything is blocked so moving units can clear a site.
        let grid = station_sites::SiteSearch::of(db.profile()) == station_sites::SiteSearch::Grid;
        let points = grid.then(station_sites::cells).into_iter().flatten().enumerate()
            .filter(|&(n, _)| !resting.rests(n))
            .map(|(n, cell)| (n, station_sites::point(centre, cell)))
            .chain((self.sites_used..self.sites_used.saturating_add(60)).filter(|_| !grid).map(|n| (n, self.site(n))));
        let Some(map) = self.cfg.map.as_ref().filter(|_| {
            db.profile().is_original_game()
        }) else {
            return points.map(|(n, at)| (n, site::aligned(db, what, at))).next();
        };
        let visible = view.visibility.iter().find(|(player, _)| *player == self.cfg.player);
        let known = || view.units.iter()
            .filter(|unit| unit.id != builder)
            .filter(|unit| unit.owner == self.cfg.player || view.player(unit.owner).is_none()
                || view.visibility.is_empty() || visible.is_some_and(|(_, ids)| ids.binary_search(&unit.id).is_ok()));
        let depth = view.attrs.map_depth;
        // The AI issues plain Build orders, which place the station facing forward.
        let obstacles: Vec<_> = known()
            .filter_map(|unit| site::obstacle(db, unit.def, unit.pos, unit.heading, depth))
            .chain(self.rig_jobs.iter().filter(|(id, _)| {
                view.unit(**id).is_none_or(|unit| turning_into(db, view, unit.id, unit.def).is_none())
            }).map(|(id, &(def, _, at))| {
                let rig = view.unit(*id).map_or(ContentKey::NONE, |unit| unit.def);
                site::reserved_by(db, rig, def, at, site::FORWARD, depth)
            }))
            // A craft that is turning into a station keeps the room of that station, by the placement check's own rule and
            // not as a job above. For another player's craft in sight this reads its build queue, but the check refuses
            // such a site to everyone, so it is no extra knowledge.
            .chain(known().filter_map(|unit| {
                site::evolving_obstacle(db, unit.def, turning_into(db, view, unit.id, unit.def)?, unit.pos)
            }))
            .chain(map.regions.iter().enumerate().filter_map(|(i, region)| {
                let removed = view.region_rows.binary_search_by_key(&(i as u32), |(id, _)| *id)
                    .is_ok_and(|row| view.region_rows[row].1.removed);
                if removed { None } else { site::region_obstacle(db, region) }
            }))
            .chain(view.retained_footprints.iter().copied().map(site::Obstacle::from))
            .collect();
        let builder_def = view.unit(builder).map_or(ContentKey::NONE, |rig| rig.def);
        let forced = site::Beneficial::forced(db, what)
            .map(|rule| (rule, site::beneficial_objects(view, self.cfg.player).collect::<Vec<_>>()));
        let at_site = |at| site::candidate(db, what, at, site::FORWARD, depth).for_builder(db, builder_def, at);
        let mut candidates = points.filter_map(|(n, at)| {
            // A `footprintAligned` station is tested and reserved at the snapped point, as the hooks test it.
            let at = site::aligned(db, what, at);
            site::check_candidate(Some(&map.bounds), at_site(at), obstacles.iter().copied())
                .is_ok().then_some((n, at))
        }).filter(|&(_, at)| forced.as_ref().is_none_or(|(rule, objects)| rule.good(at, objects.iter().copied())));
        let first = candidates.next()?;
        let Some(rig) = view.unit(builder).filter(|_| db.profile().is_fleet_ops4_family()) else {
            return Some(first);
        };
        let radius = db.unit(rig.def).map_or(Fixed::ZERO, |def| def.radius);
        // Give the rig a straight way in when it can build without crossing
        // an existing station. A base surrounded by stations still gets a legal site.
        let clear = |at| !known().any(|unit| {
            db.unit(unit.def).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Station
                && site::station_blocks_approach(rig.pos, at, unit.pos, def.radius, radius))
        });
        Some(if clear(first.1) { first } else { candidates.find(|&(_, at)| clear(at)).unwrap_or(first) })
    }

    /// The `n`th building site around the start: a hexagon, then wider rings.
    fn site(&self, n: usize) -> Vec3 {
        const DIRS: [(f64, f64); 6] = [(1.0, 0.0), (0.5, 0.866), (-0.5, 0.866), (-1.0, 0.0), (-0.5, -0.866), (0.5, -0.866)];
        let (dx, dz) = DIRS[n % 6];
        let r = Fixed::from_int(500 + 300 * (n / 6) as i32);
        let h = self.cfg.home;
        Vec3 { x: h.x + Fixed::from_f64(dx) * r, y: h.y, z: h.z + Fixed::from_f64(dz) * r }
    }

    /// What the build plan asks of each resource, for the team's resource priority (the Armada
    /// II family engines read it at every freighter's node pick, from the AIP's build list: the
    /// entry it works on and the two after it, `count x cost` summed, read from the executables,
    /// static; `cost` turns a class's authored cost into what the seat pays). STA64's planner has
    /// no cursor of its own: the entry it works on is the first `open` row, one it has not yet
    /// built enough of and can still build, the closest equivalent (interim).
    /// Returns the plan and the row it works on; rows before `floor` are passed over
    /// ([`PlanCursor`]).
    fn resource_plan(db: &ContentDb, rows: &[sta_content::BuildItem], params: &Params, floor: usize, open: impl Fn(usize) -> bool,
        cost: impl Fn(&[Fixed]) -> Vec<Fixed>) -> (ResourcePlan, usize) {
        use sta_content::resources::{DILITHIUM, LATINUM, METAL};
        let key = |row: &sta_content::BuildItem| db.key(&sta_content::techtree::stem(&row.unit));
        let cursor = (floor..rows.len()).find(|&row| open(row)).unwrap_or(rows.len());
        let mut sums = [0i128; 3];
        for row in rows.iter().skip(cursor).take(PLAN_WINDOW) {
            let Some(unit) = key(row).and_then(|k| db.unit(k)) else { continue };
            // The engine converts the count to a whole number first (toward zero).
            let count = i128::from(row.count.to_bits() / (1 << 32)).max(0);
            let costs = cost(&unit.build.cost);
            for (slot, res) in [DILITHIUM, LATINUM, METAL].into_iter().enumerate() {
                let cost = costs.get(res).copied().unwrap_or(Fixed::ZERO).max(Fixed::ZERO);
                sums[slot] += count * i128::from(cost.to_bits());
            }
        }
        let costs = sums.map(|bits| Fixed::from_bits(bits.min(i128::from(i64::MAX)) as i64));
        (ResourcePlan { costs, tendencies: params.resource_tendencies }, cursor)
    }

    /// Send the plan when it differs from the last one sent.
    fn send_plan(&mut self, out: &mut Vec<Command>, plan: ResourcePlan) {
        if self.plan_sent == Some(plan) {
            return;
        }
        self.plan_sent = Some(plan);
        let seq = self.seq;
        self.seq += 1;
        out.push(Command { player: self.cfg.player, seq, kind: CommandKind::ResourcePlan(plan) });
    }

    /// Whether the seat's current plan skips the tech test: it sets `checkTechnologyAvailable` to 0 or
    /// leaves it out (the plan starts from the base plan and every load lays its keys over it).
    fn plan_skips_tech(&self) -> bool {
        rules::plan_can_skip_the_tech_test(self.cfg.content.profile())
            && self.cfg.params.plan.values().check_technology_available == 0
    }

    /// Tell the sim whether the seat's current plan skips the tech test, when that changed: the sim's
    /// build test asks it, and in Fleet Operations 4.0 the replacement admission too, only while the
    /// team is a computer player (`computer`). Read from the hook and the executable, static. A step
    /// reports before it builds.
    pub(crate) fn report_plan_tech(&mut self, computer: bool, out: &mut Vec<Command>) {
        let skips = computer && self.plan_skips_tech();
        if self.tech_skip_sent.unwrap_or(false) == skips {
            return;
        }
        self.tech_skip_sent = Some(skips);
        let seq = self.seq;
        self.seq += 1;
        out.push(Command { player: self.cfg.player, seq, kind: CommandKind::PlanSkipsTech(skips) });
    }

    /// Miners go to nodes; until a node has been seen they go where the map
    /// puts one. In the Armada II family they are told to mine without a node, as the
    /// engines' computer player does: each freighter then picks by the team's resource
    /// priority (`sta_sim`'s node choice), which [`Self::resource_plan`] feeds.
    fn mine(&mut self, tick: Tick, me: &PlayerView, own: &[Own], home: Vec3, out: &mut Vec<Command>) {
        let stock = |res: u8| me.resources.get(res as usize).copied().unwrap_or(Fixed::ZERO);
        let freighters_choose = self.cfg.content.profile().is_armada2();
        for m in own.iter().filter(|o| o.role == Role::Miner && o.finished) {
            if self.mining.contains_key(&m.id) {
                continue;
            }
            if freighters_choose {
                let node = EntityId::NONE;
                self.mining.insert(m.id, node);
                self.issue(tick, out, vec![m.id], Order::Mine { units: vec![m.id], node }, Some(OrderKey::Mine(node)), None);
                continue;
            }
            if self.nodes.is_empty() {
                let spot = self.cfg.nodes.iter().copied().min_by_key(|&p| (dist(home, p), p.x, p.z));
                if let Some(p) = spot {
                    self.go(tick, out, m.id, p);
                }
                continue;
            }
            let load = |node: EntityId| self.mining.values().filter(|&&n| n == node).count();
            let res_load = |res: u8| {
                let on_res = self.mining.values().filter(|n| self.nodes.get(n).is_some_and(|x| x.1 == res)).count();
                stock(res) + Fixed::from_int(MINER_LOAD * on_res as i32)
            };
            let Some(def) = self.cfg.content.unit(m.def) else { continue };
            let best = self
                .nodes
                .iter()
                .filter(|(id, _)| load(**id) < MINERS_PER_NODE)
                .filter(|(id, (_, res))| match self.node_defs.get(id).and_then(|k| self.cfg.content.unit(*k)) {
                    Some(node) => def.can_mine_node(node),
                    None => def.can_mine_resource(usize::from(*res)),
                })
                .min_by_key(|(id, v)| (res_load(v.1), dist(home, v.0), **id))
                .map(|(&id, _)| id);
            if let Some(node) = best {
                self.mining.insert(m.id, node);
                self.issue(tick, out, vec![m.id], Order::Mine { units: vec![m.id], node }, Some(OrderKey::Mine(node)), None);
            }
        }
    }

    /// After a wave goes: the ceiling grows by one, and the next wave's size
    /// is drawn between the AIP's minimum and the new ceiling.
    fn raise_ceiling_and_draw(&mut self) {
        self.wave_size = (self.wave_size + 1).min(self.cfg.params.max_attack);
        let (lo, hi) = (self.cfg.params.min_attack.max(1), self.wave_size.max(1));
        self.next_wave = lo + (self.next_u64() % (hi.saturating_sub(lo) + 1) as u64) as usize;
    }

    /// Defence and attack waves.
    fn military(&mut self, tick: Tick, own: &[Own], foes: &[Foe], stations: &[Vec3], home: Vec3, out: &mut Vec<Command>) {
        let a1 = Planner::of(self.cfg.content.profile()) == Planner::ArmadaOne;
        let a1_rules = self.cfg.params.army_goals;
        let geography = self.cfg.map.as_ref().filter(|_| a1).map_or_else(a1_goals::Geography::default, |map| {
            let bases = own.iter().filter(|unit| unit.finished && self.cfg.content.unit(unit.def).is_some_and(|def| def.is_starbase))
                .map(|unit| unit.pos);
            a1_goals::Geography::new(map.bounds, bases, foes)
        });
        let attack_goals = a1.then(|| a1_goals::attacks(foes, &self.cfg.nodes, &geography, a1_rules));
        let wave_limit = attack_goals.as_ref().map_or(usize::MAX, |goals| {
            if a1_rules.attack_enabled() { goals.len().max(1) } else { 0 }
        });
        self.waves.truncate(wave_limit);
        let ships: Vec<Own> = own.iter().filter(|o| o.role == Role::Warship && (!a1 || o.finished)).copied().collect();
        let in_wave: BTreeSet<EntityId> = self.waves.iter().flat_map(|w| w.members.iter().copied()).collect();
        let free: Vec<Own> = ships.iter().filter(|s| !in_wave.contains(&s.id)).copied().collect();
        let keep = if a1 && a1_rules.defence_limit == 0 { 0 } else { self.cfg.params.defence.min(free.len()) };
        let (guard, spare) = free.split_at(keep);

        // Which way is the enemy: the nearest of its starts.
        let starts = self.cfg.enemy_starts.clone();
        let nearest = starts.iter().copied().min_by_key(|&p| (dist(home, p), p.x, p.z));
        let (guard_at, rally_at) = match nearest {
            Some(p) => (toward(home, p, Fixed::from_int(GUARD_DISTANCE)), toward(home, p, Fixed::from_int(RALLY_DISTANCE))),
            None => (home, home),
        };

        let radius = Fixed::from_int(DEFEND_RADIUS);
        let defence = if a1 {
            let stations: Vec<_> = own.iter().filter(|o| o.finished && is_station(&self.cfg.content, o.def))
                .map(|station| station.pos).collect();
            a1_goals::defend(&stations, foes, radius, &geography, a1_rules)
        } else {
            Vec::new()
        };
        let threatened = |f: &&Foe| {
            if a1 {
                defence.iter().any(|&station| dist(f.pos, station) <= radius)
            } else {
                dist(f.pos, home) <= radius || stations.iter().any(|&station| dist(f.pos, station) <= radius)
            }
        };
        let threats: Vec<&Foe> = foes.iter().filter(threatened).collect();
        if threats.is_empty() && let Some(goals) = &attack_goals && !goals.is_empty() {
            let keep = if a1_rules.defence_limit == 0 { 0 } else { self.cfg.params.defence.min(ships.len()) };
            let (guard, spare) = ships.split_at(keep);
            for g in guard {
                self.go(tick, out, g.id, guard_at);
            }
            let support = self.assign_a1_support(tick, own, foes, spare, &geography, out);
            let mut available: Vec<_> = spare.iter().copied().filter(|ship| !support.contains(&ship.id)).collect();
            self.waves.clear();
            for (index, goal) in goals.iter().enumerate() {
                let force = goal.take_force(&mut available, &self.cfg.content, self.cfg.params.min_attack,
                    a1_rules.distance_match_modifier);
                if force.is_empty() {
                    continue;
                }
                for ship in &force {
                    self.engage(tick, out, ship, &goal.target(ship.pos));
                }
                let members = force.iter().map(|ship| ship.id).collect();
                self.waves.push(Wave { members, goal: index });
            }
            for ship in available {
                self.go(tick, out, ship.id, rally_at);
            }
            return;
        }
        if threats.is_empty() {
            for g in guard {
                self.go(tick, out, g.id, guard_at);
            }
            let support = self.assign_a1_support(tick, own, foes, spare, &geography, out);
            let spare = spare.iter().filter(|ship| !support.contains(&ship.id));
            for s in spare.clone() {
                self.go(tick, out, s.id, rally_at);
            }
            let size = self.next_wave.min(self.cfg.params.max_attack).max(1);
            // Only ships that have reached the rally point count: one just out of a far
            // yard would otherwise join the wave from where it stands and reach the
            // enemy alone, long after the others.
            let gathered = Fixed::from_int(RALLY_GATHERED);
            let ready: Vec<&Own> = spare.filter(|s| dist(s.pos, rally_at) <= gathered).collect();
            if self.waves.len() < wave_limit && ready.len() >= size
                && (!starts.is_empty() || attack_goals.as_ref().is_some_and(|goals| !goals.is_empty()))
            {
                let members: BTreeSet<EntityId> = ready.into_iter().take(size).map(|s| s.id).collect();
                self.waves.push(Wave { members, goal: 0 });
                // The ceiling grows by one a wave up to the AIP's
                // `max_attack_force`; each wave is anything from the AIP's
                // `min_attack_force` up to it, so seeded games differ.
                self.raise_ceiling_and_draw();
            }
        } else {
            for s in guard.iter().chain(spare) {
                if let Some(t) = threats.iter().min_by_key(|f| (dist(s.pos, f.pos), f.id)) {
                    let t = **t;
                    self.engage(tick, out, s, &t);
                }
            }
        }

        let mut waves = std::mem::take(&mut self.waves);
        for (index, w) in waves.iter_mut().enumerate() {
            let crew: Vec<Own> = ships.iter().filter(|s| w.members.contains(&s.id)).copied().collect();
            let n = Fixed::from_int(crew.len().max(1) as i32);
            let sum = crew.iter().fold((Fixed::ZERO, Fixed::ZERO), |a, s| (a.0 + s.pos.x, a.1 + s.pos.z));
            let centre = Vec3 { x: sum.0 / n, y: Fixed::ZERO, z: sum.1 / n };
            let target = if let Some(goals) = &attack_goals {
                goals.get(w.goal).or_else(|| goals.get(index)).map(|goal| goal.target(centre))
            } else {
                foes.iter().min_by_key(|f| (!f.armed, dist(centre, f.pos), f.id)).copied()
            };
            match target {
                Some(t) => crew.iter().for_each(|s| self.engage(tick, out, s, &t)),
                None => {
                    if !starts.is_empty() {
                        let goal = starts[w.goal % starts.len()];
                        if dist(centre, goal) <= Fixed::from_int(GOAL_REACHED) {
                            w.goal += 1;
                        }
                        crew.iter().for_each(|s| self.go(tick, out, s.id, goal));
                    }
                }
            }
        }
        self.waves = waves;
    }
}

mod save;
mod a1_goals;
mod a1_support;

/// What a [`SkirmishController`] does on a call (LUA-20: a mission script can switch a seat's
/// strategic AI off and ask for a prompt replan).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Think {
    /// Plan and defend on the controller's preset period (what [`Controller::think`] does).
    Full,
    /// As [`Think::Full`], and plan this tick even if it is not a period tick.
    FullNow,
    /// Only the unit-level part (point defence) on the period tick; no economy, build order,
    /// defence or waves. Events are still read.
    UnitsOnly,
}

impl SkirmishController {
    /// [`Controller::think`] with the mode a mission script chose for the seat.
    pub fn think_as(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>, mode: Think) {
        self.note_attacks(view, events);
        self.absorb(view.tick, events);
        // The engines choose the skirmish plans before any team's pass of the step.
        self.posture_step(view, out);
        self.report_plan_tech(true, out);
        self.observe_planner(view, events, out);
        self.observe_fleets(view, events, out);
        if mode != Think::UnitsOnly {
            let (planned, made) = self.run_goals(view);
            if planned {
                self.strike_pass(view);
            }
            self.carry_out(view, &made, out);
        }
        // The engines run every fleet each AI step, whether the team's strategy runs or not.
        self.run_fleets(view, out);
        self.end_ai_step(view.clock);
        self.idle_colony_ships(view, out);
        let Some(me) = view.player(self.cfg.player) else { return };
        let regular = view.tick.is_multiple_of(self.period) || mode == Think::FullNow;
        let strategy = mode != Think::UnitsOnly && self.a1_strategy_due(view.clock);
        if me.eliminated || !(regular || strategy) {
            return;
        }
        if mode != Think::UnitsOnly {
            self.plan(view, me, out, regular);
        }
        if regular {
            self.recycle_resources(view, me, out);
            self.point_defence(view, out);
        }
    }
}

mod distress;
#[cfg(test)]
mod handicap_tests;
#[cfg(test)]
mod build_list_tests;
#[cfg(test)]
mod a2_support_tests;
#[cfg(test)]
mod special_forces_tests;
#[cfg(test)]
mod derelict_tests;
#[cfg(test)]
mod wormhole_perception_tests;
#[cfg(test)]
mod tests;
