//! Construction (SIM-08): yards with build queues, and construction rigs that
//! deploy, weld a station and reveal it.
//!
//! - `Order::Build { builder, what, at }`:
//!   - A finished **station** (yard, starbase; [`EntityKind::Station`]) queues
//!     `what` (up to its resolved [`ContentDb::build_queue_limit`], including
//!     the active head; `at` is ignored). Each yard has its
//!     own queue and they run in parallel. The head item takes the def's
//!     `build.ticks`; a ship appears on the tick it finishes, at the yard's
//!     launch hardpoint facing out (`launch`, SIM-16; at the yard's centre
//!     when its def has none), then [`SimEvent::Built`] and `Spawned`; the
//!     next item starts
//!     in that same tick.
//!     A yard with a resolved `wormhole` opens that aperture after the build
//!     timer and releases the ship at its build hardpoint after opening.
//!   - A **craft** (construction rig) needs `at: Some(site)`. It steers there;
//!     near enough to where it stands beside the site (`rules::BuildReach`, per game) it deploys: the
//!     station entity appears at the site (`progress` 0,
//!     [`SimEvent::BuildStarted`]) and welds for `build.ticks`, `progress`
//!     rising each tick; on the last one `progress` becomes `None` (finished,
//!     revealed) and [`SimEvent::Built`] is emitted. The rig is held in place
//!     until the weld completes or is explicitly cancelled. Until then the station sees nothing, fires
//!     nothing, recharges nothing, can be neither attacked nor hurt and keeps no seat alive
//!     ([`Entity::is_unfinished`]).
//!   - Timing: an item queued (or a rig deployed) in the step of tick `t`
//!     starts in that step and completes in the step of tick `t + ticks`.
//! - Payment: with the builder's resolved `Features::pay_on_queue` the cost leaves the player's stock
//!   when the order is accepted (rejected if it cannot be paid); otherwise a
//!   queue item waits at the head until the stock covers it and pays as it
//!   starts, and a rig pays on deploy (dropping the deploy if it cannot).
//!   In the Armada II family the cost includes the built class's `crewCost`, taken from the team
//!   crew and given back on a refund ([`add_build_crew`]).
//! - Cancel: a `Stop` on a yard drops its whole queue, a non-queued `Move` or a
//!   `Stop` on a rig drops its pending deploy; whatever was paid is refunded in
//!   full (items that have started included). A yard or rig destroyed before
//!   its item or deploy completes refunds the same way. A weld in progress is
//!   not refundable. Stop cancels an active weld and removes its unfinished
//!   station, and so does the loss of the rig; Move is refused while welding, including queued movement.
//!   `CancelBuild` removes one station queue job and refunds its payment,
//!   leaving the builder and the other jobs alone.
//! - Accepted: any def the content db has, if the builder's `build.list` is
//!   empty or names it. Tech prerequisites
//!   are checked before this, in `Sim::apply` ([`crate::tech`], SIM-09).
//! - Officers ([`officers`], SIM-26): a build's `officerCost` is reserved when
//!   it is paid (queued under `pay_on_queue`, started otherwise) and counted
//!   in the player's officer census with the live actors. Over the player's
//!   limit an order is refused (`pay_on_queue`), or its head waits unstarted.
//!   Cancel and loss of the builder release it.
//! - A mining station finished by a rig whose def names `freighterName` gets that unit
//!   free, at its dock node ([`free_unit`]).
//! - Not yet: cooperative multi-yard builds on one item,
//!   `Features::construction_rigs` gating.
//! - A rig's site must pass [`site::check_site`] (inside the map, clear of other
//!   objects) or the order is rejected. A station of class `p_mining` (SIM-62)
//!   instead snaps to a planet's orbit slot, or the order is rejected: [`orbit`].
//! - Persistent state is [`Production`]; the snapshot (`to_rec`/`from_rec`)
//!   must include it. It is in the digest once any exists.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sta_content::{ContentDb, Profile};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Vec3};

use self::rules::{BuildCrewRules, BuildReach, CrewCharge, DefaultRallyRules, LaunchRules, PriceTest};
use crate::command::{BuildQueueId, TeamOp};
use crate::economy::Economy;
use crate::event::SimEvent;
use crate::world::{Entities, Entity, EntityKind, Fnv, Table};

pub mod afford;
pub mod squadrons;
mod free_unit;
#[cfg(test)]
mod afford_tests;
mod launch;
pub(crate) mod memory;
pub(crate) mod rules;
pub(crate) mod officers;
pub mod orbit;
pub(crate) mod research;
pub(crate) mod officer_upgrades;
pub mod rally;
mod script;
pub mod site;
pub mod view;
mod transfer;

/// Legacy five-job fallback, retained for downstream source compatibility.
/// Station admission uses the builder's resolved content rule instead.
#[deprecated(note = "Use ContentDb::build_queue_limit for the producer's resolved capacity")]
pub const QUEUE_MAX: usize = 5;

/// How close a craft can count on coming to a point, from its own movement data and the movement `model`
/// it flies by. A craft that is not facing its target slows to
/// [`MIN_ALIGN`](crate::MIN_ALIGN) of cruise and turns at the rate that speed allows, so one
/// that keeps missing a point settles into an orbit of radius `speed / omega` at that speed.
/// Reach is that orbit plus a quarter as a margin and the kinematics' own arrival distance: a
/// nimble craft must nearly arrive, a sluggish one stops further out, and none can circle
/// its point for ever. The turn rate at that speed follows the model's own rule: the native
/// model blends `turnOmegaFractionAtRest` toward the full rate with speed (STA64's own); the
/// Armada II engine's smooth model and Armada I's keep the full rate at or below impulse speed
/// (the smooth rule `f + (1 - f) max(1, s)`: read from the executable, static). The orbit and
/// its margin are STA64's own: the Armada II family begins a building at a set distance instead
/// (`rules::BuildReach`). Pure movement data
/// (`impulseSpeed`, `turnOmega`, `turnOmegaFractionAtRest`), so it holds for any game or mod.
pub fn deploy_reach(stats: &crate::MoveStats, model: crate::kinematics::Model) -> Fixed {
    let a = Fixed::from_f64(crate::MIN_ALIGN);
    let omega = match model {
        crate::kinematics::Model::Native => stats.turn_omega * (stats.turn_at_rest + (Fixed::ONE - stats.turn_at_rest) * a),
        crate::kinematics::Model::Smooth | crate::kinematics::Model::A1 => stats.turn_omega,
    };
    let orbit = if omega > Fixed::ZERO {
        stats.max_speed * a / omega
    } else {
        Fixed::ZERO
    };
    orbit + orbit / Fixed::from_int(4) + crate::arrive_distance()
}

/// How close a craft flying at `speed` must come to a point beside a solid for it to count as
/// arrived there: [`deploy_reach`], or where its own movement `model` stops it. The smooth model
/// (SIM-15) and Armada I's end an order within `tooCloseToTurn` of its point once the craft is slow
/// enough; one that had to come nearer would stand there for good. A faster craft is still braking
/// and flies on, so that it ends no farther from its point than in open space.
pub(crate) fn arrival_reach(stats: &crate::MoveStats, model: crate::kinematics::Model, speed: Fixed) -> Fixed {
    let reach = deploy_reach(stats, model);
    match model.arrival_speed(stats) {
        Some(slow) if speed < slow => reach.max(stats.too_close_to_turn),
        _ => reach,
    }
}

/// Gap kept between a rig and the footprint of the structure it builds, units.
pub const STAND_GAP: i32 = 10;

/// How far from a site's centre its rig parks: the structure's footprint, the
/// rig's own body and a small gap (SIM-21).
pub fn stand_ring(db: &ContentDb, units: &Entities, what: ContentKey, rig: EntityId) -> Fixed {
    let body = |def: ContentKey| db.unit(def).map_or(Fixed::ZERO, |d| d.radius * Fixed::from_int(3) / Fixed::from_int(4));
    let rig_body = units.get(rig).map_or(Fixed::ZERO, |r| body(r.def));
    site::footprint(db, what).max(body(what)) + rig_body + Fixed::from_int(STAND_GAP)
}

/// How near a builder that does not come nearer begins all the same. A rig: [`deploy_reach`], or where the models
/// that end a move within `tooCloseToTurn` of its point stop it. A craft that turns into its station: the latter,
/// for it is put on its site; Native's flight can circle a point farther out, so there both count.
fn steered_reach(db: &ContentDb, r: &Entity, evolves: bool) -> Fixed {
    use crate::kinematics::Model;
    let stopped = r.stats.too_close_to_turn + crate::arrive_distance();
    let model = Model::for_content(db);
    match model {
        Model::Native if evolves => deploy_reach(&r.stats, model).max(stopped),
        _ if evolves => stopped,
        Model::Smooth | Model::A1 => deploy_reach(&r.stats, model).max(stopped),
        Model::Native => deploy_reach(&r.stats, model),
    }
}

/// The speed up to which a builder within its `tooCloseToTurn` begins (Armada II family; read from the executable,
/// static). The original counts the climb in it, STA64 the speed along the nose.
const NEARLY_STOPPED: i32 = 2;

/// Whether `builder` is near enough to begin `d`.
fn within_build_reach(db: &ContentDb, units: &Entities, builder: EntityId, d: &Deploy) -> bool {
    let Some((r, def)) = units.get(builder).and_then(|r| Some((r, db.unit(r.def)?))) else { return false };
    let evolves = def.is_evolver();
    // The rig stops beside the structure's footprint (SIM-21).
    let ring = if evolves { Fixed::ZERO } else { stand_ring(db, units, d.def, builder) };
    let (dx, dy, dz) = (d.at.x - r.pos.x, d.at.y - r.pos.y, d.at.z - r.pos.z);
    let flat = (dx * dx + dz * dz).sqrt();
    let as_steered = || flat <= ring + steered_reach(db, r, evolves);
    match BuildReach::of(db.profile()) {
        BuildReach::Steered => as_steered(),
        BuildReach::Fixed(reach) => {
            // To the place beside the site, with the height, unlike the place itself (read from the executable, static).
            // From inside, too: the original begins at once from anywhere nearer the site when the site is clear, the
            // rig itself included. Where the footprint sets the ring, a rig clear of it stands within `STAND_GAP` of its
            // place; where the product's body sets it, such a rig may fly out a little first.
            let left = ((flat - ring) * (flat - ring) + dy * dy).sqrt();
            left <= reach.of_builder(def)
                || r.speed <= Fixed::from_int(NEARLY_STOPPED) && left <= r.stats.too_close_to_turn
                // STA64's own, so that no builder stands for good: one that comes no nearer begins from where it is.
                // Its steering has ended its way (at any speed, for the planner ends the order of one that still rolls
                // out: `Sim::end_orders_out_of_reach`, after this step), or it stands still. One that can set off has
                // speed by now, for the units have moved in this tick.
                || (r.target.is_none() || r.speed == Fixed::ZERO) && as_steered()
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Item {
    id: BuildQueueId,
    def: ContentKey,
    owner: PlayerId,
    /// Ticks built so far; only counts once `started`.
    done: u64,
    started: bool,
    paid: bool,
    /// The build time in ticks, taken when the job starts ([`job_ticks`]); `None` before.
    ticks: Option<u64>,
}

/// Whether the player may not take a build of `def` out of a queue: its class sets
/// `allowBuildQueuePop` off (Fleet Operations; the hooks ask the class of the queued item, not of
/// its builder; read from the hooks, static).
fn locked(db: &ContentDb, def: ContentKey) -> bool {
    db.unit(def).is_some_and(|def| def.fleet_policy.lock_queue)
}

/// Equal by the saved state: the build time a job took is worked out again from its item and
/// the match's modifier on load, so it is a cache and not compared.
impl PartialEq for Item {
    fn eq(&self, other: &Item) -> bool {
        let Item { id, def, owner, done, started, paid, ticks: _ } = *self;
        (id, def, owner, done, started, paid) == (other.id, other.def, other.owner, other.done, other.started, other.paid)
    }
}

impl Eq for Item {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Deploy {
    def: ContentKey,
    owner: PlayerId,
    at: Vec3,
    paid: bool,
    turns: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Weld {
    builder: EntityId,
    done: u64,
    ticks: u64,
}

/// Build queues, pending rig deploys and stations being welded.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Production {
    /// Per-builder destinations (SIM-17), independent of a build queue.
    rallies: rally::Rallies,
    /// By yard.
    queues: Table<Vec<Item>>,
    /// A job id is never reused, even after the queue becomes empty.
    last_job_id: u64,
    squads: BTreeMap<u64, squadrons::Squad>,
    /// By rig.
    deploys: Table<Deploy>,
    /// By the station being welded.
    welds: Table<Weld>,
    research: Table<research::Attachment>,
    officer_upgrades: Table<u32>,
    /// The match's build-time modifier, where it counts and is not the default
    /// (`GameOptions::build_time_percent`): set at the start, never changed. `None` builds in
    /// the items' own times.
    setup_build_time: Option<BuildTimeSetup>,
    /// The computer seats' build-time handicaps ([`crate::ai_handicap`]): set at the start, never
    /// changed.
    ai_build_time: crate::ai_handicap::TimeRows,
    /// What producers keep of builds that are over, for mission scripts.
    memory: memory::Memory,
    /// The default rally point each yard or trading station took, with the owner it took it under.
    kept_rallies: BTreeMap<EntityId, (PlayerId, Vec3)>,
}

/// The match's build-time modifier: the percent as it counts for the content, and the factor
/// it sets for the content's profile, worked out once.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BuildTimeSetup {
    percent: u16,
    factor: Option<f32>,
}

#[derive(Default)]
pub(crate) struct Completions {
    pub replaced_builders: Vec<(EntityId, EntityId)>,
    pub free_units: Vec<(EntityId, EntityId)>,
    pub gate_rallies: Vec<(EntityId, Vec3)>,
    pub launches: Vec<(EntityId, EntityId, Vec3)>,
    pub replaced_pods: Vec<EntityId>,
    /// `(station, rig)` for each station a construction rig started welding this tick.
    pub weld_starts: Vec<(EntityId, EntityId)>,
    /// Stations whose weld finished this tick.
    pub welds_done: Vec<EntityId>,
}

/// `(def, owner, done, started, paid, job id)`.
pub type ItemRec = (u32, u8, u64, bool, bool, u64);

/// Plain form of [`Production`] for snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionRec {
    /// `(builder, original owner, point or entity destination)` in id order.
    pub rallies: rally::RallyRec,
    /// `(yard, [(def, owner, done, started, paid, job id)])`.
    pub queues: Vec<(u32, Vec<ItemRec>)>,
    /// `(rig, def, owner, [x, y, z] bits, paid)`.
    pub deploys: Vec<(u32, u32, u8, [i64; 3], bool)>,
    /// `(station, builder, done, ticks)`.
    pub welds: Vec<(u32, u32, u64, u64)>,
    /// Last assigned queue job id. Zero before the first admission.
    pub last_job_id: u64,
}

fn finished(e: &Entity) -> bool {
    e.progress.is_none_or(|p| p >= Fixed::ONE)
}

/// `priorityBuild` (Fleet Operations hooks and Native; the content loader reads it nowhere else):
/// with two or more jobs queued, the hooks take out every job behind the one in progress (the
/// head too when it has not started), push the new job and push the others back in their order
/// (read from the hooks, static). A queue with fewer jobs takes it at the back as usual. Under the
/// hooks `queue_build` lets a full queue take the job and drops its last one; Native refuses it.
fn insert_priority(queue: &mut Vec<Item>, item: Item) {
    if queue.len() < 2 {
        queue.push(item);
        return;
    }
    let at = usize::from(queue[0].started);
    queue.insert(at, item);
}

/// Resolved, non-null `pushBuildItem0..9` in authored slot order. Gaps and
/// unresolved class names are skipped; repeated class names remain repeated.
fn push_build_defs(db: &ContentDb, units: &Entities, id: EntityId) -> Vec<ContentKey> {
    let Some(yard) = units.get(id) else { return Vec::new() };
    let Some(def) = db.unit(yard.def) else { return Vec::new() };
    if !finished(yard) || !EntityKind::producer_def(def) {
        return Vec::new();
    }
    def.stats.push_build_items
        .iter()
        .filter_map(|name| db.key(name).filter(|&key| db.unit(key).is_some()))
        .collect()
}

impl crate::Sim {
    /// Enqueue an already finished producer's ODF push-build items once.
    /// Call on creation or replacement, never on routine per-tick updates.
    pub(crate) fn push_build_items(&mut self, id: EntityId) -> usize {
        let Some(db) = self.content.clone() else { return 0 };
        let defs = push_build_defs(&db, &self.units, id);
        defs.into_iter().filter(|&what| {
            let Some(resolved) = self.collective_product(&db, id, what) else { return false };
            self.production.push_build_item(&db, &self.units, &mut self.economy, id, resolved)
        }).count()
    }
}

/// The build time of `def` in ticks, at least one, for a builder of `owner` in a match whose
/// build-time factors are `times` ([`Production::build_times`]): every producer, queue, weld and
/// script reads it here or through [`job_ticks`].
pub(crate) fn ticks_of(db: &ContentDb, def: ContentKey, times: &BuildTimes, owner: PlayerId) -> u64 {
    db.unit(def).map_or(1, |d| d.build.ticks_for(times.ai(owner), times.setup))
}

/// A match's build-time factors: the game-setup build-time modifier, where it scales anything,
/// and the computer seats' build-time handicaps ([`crate::ai_handicap`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct BuildTimes {
    pub(crate) setup: Option<f32>,
    ai: crate::ai_handicap::TimeRows,
}

impl BuildTimes {
    /// The build-time handicap of `owner`'s team, if it has one.
    pub(crate) fn ai(&self, owner: PlayerId) -> Option<f64> {
        crate::ai_handicap::time_factor(&self.ai, owner)
    }
}

/// The build ticks one sim tick adds to a job: one, or with Roots' build boost ([`crate::Specials::build_boost`])
/// the factor's magnitude, spread over ticks so that a run of boosted ticks adds the factor times its length, give or
/// take one tick (STA64's tick rounding of the engine's scaled time step). `clock` is the tick being stepped.
fn build_steps(boost: Option<Fixed>, clock: sta_core::Tick) -> u64 {
    let Some(factor) = boost.filter(|f| *f > Fixed::ZERO) else { return 1 };
    let at = |tick: u64| (i128::from(factor.to_bits()) * i128::from(tick) / i128::from(Fixed::ONE.to_bits())) as u64;
    at(clock.saturating_add(1)).saturating_sub(at(clock))
}

/// A queued job's build time in ticks: the time it took when it started, else its item's.
fn job_ticks(db: &ContentDb, job: &Item, times: &BuildTimes) -> u64 {
    job.ticks.unwrap_or_else(|| ticks_of(db, job.def, times, job.owner))
}

/// Whether `p` can pay for `def`: every resource cost, and the build's team crew.
///
/// The Armada II family (every engine and hook, read from the executables and hooks, static)
/// starts a build only when the built class's whole `crewCost` is at most the team's crew, so a
/// team whose crew a destroyed-unit charge drove below zero starts nothing, not even a build
/// without crew. A seat with no crew pool (content that sets none) is not tested. Armada I tests
/// only its officer quarters' crew ([`officer_upgrades::crew_cost`]); Native none.
fn can_pay(eco: &Economy, db: &ContentDb, p: PlayerId, def: ContentKey) -> bool {
    let Some(d) = db.unit(def) else { return false };
    let crew_ok = BuildCrewRules::of(db.profile()).charge.admits(d, eco.uses_crew(p), eco.crew_of(p));
    afford::first_short(PriceTest::of_build(db.profile()), &eco.build_funds(p), &eco.build_cost(p, &d.build.cost)).is_none() && crew_ok
}

/// Take the whole cost of `def` from `p`, or nothing.
fn pay(eco: &mut Economy, db: &ContentDb, units: &Entities, p: PlayerId, def: ContentKey) -> bool {
    let Some(d) = db.unit(def) else { return false };
    if !can_pay(eco, db, p, def) {
        return false;
    }
    let stock = eco.build_funds(p);
    for (i, c) in eco.build_cost(p, &d.build.cost).into_iter().enumerate() {
        if c > Fixed::ZERO {
            let ok = eco.spend(p, i as u8, self::rules::taken(stock[i], c));
            debug_assert!(ok);
        }
    }
    let charge = BuildCrewRules::of(db.profile()).charge;
    let crew = charge.of_build(d, eco.uses_crew(p));
    match charge {
        CrewCharge::WholeCrewCost => add_build_crew(eco, db, units, p, Fixed::from_bits(crew.to_bits().saturating_neg()), TeamOp::CrewAddA2),
        CrewCharge::OfficerQuartersOnly => {
            let paid = eco.withdraw_crew(p, crew);
            debug_assert_eq!(paid, crew);
        }
    }
    true
}

impl Production {
    /// What `p` lacks first to start building `def`, in the engines' test order
    /// ([`afford::start_shortfall`]).
    pub(crate) fn start_shortfall(&self, units: &Entities, db: &ContentDb, eco: &Economy, p: PlayerId, def: ContentKey) -> Option<afford::Shortfall> {
        let d = db.unit(def)?;
        afford::start_shortfall(
            PriceTest::of_build(db.profile()),
            &eco.build_funds(p),
            &eco.build_cost(p, &d.build.cost),
            !self.officers_admit(units, db, eco, p, def),
            afford::crew_short(db, d, eco.uses_crew(p), eco.crew_of(p)),
        )
    }
}

/// Why a build order was refused: what the team lacked first when it could not be paid, `None` for any other reason.
pub(crate) type Refusal = Option<afford::Shortfall>;

/// Whether an order that is paid as it is given (`Features::pay_on_queue`) and refused for want of it says so
/// ([`crate::SimEvent::StartRefused`]): Fleet Operations 4 and Roots, whose hooks charge at the order and say the line of
/// the first lack there (read from the hooks, static). The other games charge at the start.
pub(crate) fn says_unpaid_order(profile: sta_content::Profile) -> bool {
    use sta_content::Profile;
    match profile {
        Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::Native => false,
    }
}

/// A player's stop of a rig that builds: what the unfinished station `what` cost its owner comes back in full, as for any
/// other running build that is cancelled. A rig that is destroyed or captured gives nothing back.
pub(crate) fn refund_stopped_site(eco: &mut Economy, db: &ContentDb, units: &Entities, owner: PlayerId, what: ContentKey) {
    match db.profile() {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => refund(eco, db, units, owner, what), // read from the executable, static
        Profile::Sta1Classic => {} // not read
        Profile::Native => {} // ours
    }
}

fn refund(eco: &mut Economy, db: &ContentDb, units: &Entities, p: PlayerId, def: ContentKey) {
    let Some(d) = db.unit(def) else { return };
    for (i, c) in eco.build_cost(p, &d.build.cost).into_iter().enumerate() {
        if c > Fixed::ZERO {
            eco.refund_material(db, p, i, c);
        }
    }
    let rules = BuildCrewRules::of(db.profile());
    let crew = rules.charge.of_build(d, eco.uses_crew(p));
    match rules.refund.op() {
        Some(op) => add_build_crew(eco, db, units, p, crew, op),
        None => officer_upgrades::credit_crew(eco, p, crew),
    }
}

/// The game's own team crew add (`op`) for a build's crew: the start of an Armada II family build takes it, a cancel
/// gives it back in both games (read from the executables and hooks, static). The add clamps to the team's crew
/// capacity and has no floor; the Armada II family drops a positive add while the crew is above the capacity (see
/// [`crate::team_pool::crew_pool_after`]). Content without crew rules has no capacity to clamp to.
fn add_build_crew(eco: &mut Economy, db: &ContentDb, units: &Entities, p: PlayerId, x: Fixed, op: TeamOp) {
    if x != Fixed::ZERO {
        let capacity = eco.crew_capacity(units, db, p);
        apply_build_crew(eco, p, x, capacity, op);
    }
}

/// [`add_build_crew`] with the capacity worked out beforehand.
fn apply_build_crew(eco: &mut Economy, p: PlayerId, x: Fixed, capacity: Option<Fixed>, op: TeamOp) {
    let Some(pool) = eco.crew_of(p) else { return };
    let to = match capacity {
        Some(capacity) => crate::team_pool::crew_pool_after(op, pool, x, capacity).expect("a crew op"),
        None => Fixed::from_bits(pool.to_bits().saturating_add(x.to_bits())),
    };
    let limit = eco.officer_base(p);
    eco.set_personnel(p, Some(crate::economy::seat::bound(to)), limit);
}

impl Production {
    /// Admit one ODF push-build item through the yard's ordinary queue rules.
    /// The callback's items need not appear in the player's build list.
    fn push_build_item(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        eco: &mut Economy,
        yard: EntityId,
        what: ContentKey,
    ) -> bool {
        let Some(y) = units.get(yard) else { return false };
        let Some(bd) = db.unit(y.def) else { return false };
        let Some(product) = db.unit(what) else { return false; };
        if !finished(y) || !EntityKind::producer_def(bd) || !self.admits_officer_upgrade(y, bd, product) {
            return false;
        }
        if self.research_block(db, units, yard, bd, product, false).is_some() {
            return false;
        }
        self.queue_build(db, units, eco, y, bd, what).is_ok()
    }

    fn queue_build(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        eco: &mut Economy,
        builder: &Entity,
        builder_def: &sta_content::UnitDef,
        what: ContentKey,
    ) -> Result<(), Refusal> {
        if db.unit(what).is_some_and(|d| d.squadron.is_some()) {
            let (total, own) = self.queues.iter().flat_map(|(_, jobs)| jobs)
                .filter(|job| db.unit(job.def).is_some_and(|u| u.squadron.is_some()))
                .fold((0, 0), |(total, own), job| (total + 1, own + usize::from(job.owner == builder.owner)));
            if !matches!(builder_def.class.0.as_str(), "shipyard" | "starbase") || !builder.owner.is_player()
                || self.squads.len() + total >= 4096
                || self.squads.values().filter(|s| s.owner() == builder.owner).count() + own >= 256 {
                return Err(None);
            }
        }
        let limit = db.build_queue_limit(builder_def) as usize;
        let queued = self.queues.get(builder.id).map_or(0, Vec::len);
        let Some(id) = self.last_job_id.checked_add(1) else { return Err(None); };
        let priority = db.unit(what).is_some_and(|product| product.fleet_policy.priority_build);
        // `priorityBuild` under the Fleet Operations hooks: with two or more jobs queued the hook
        // takes the jobs behind the one in progress out, queues the new one and queues them again
        // through the engine's capped push, so a full queue takes the new job and loses its last
        // one (read from the hooks and the executable, static). The stock games do not read the key (static);
        // Native refuses it like any job.
        let priority_bumps_last = match db.profile() {
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
            Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => false,
        };
        let bumps = priority && queued >= 2 && priority_bumps_last;
        if queued >= limit && !bumps {
            return Err(None);
        }
        let owner = builder.owner;
        let paid = db.unit_features(builder_def).pay_on_queue;
        if paid && !(self.officers_admit(units, db, eco, owner, what) && pay(eco, db, units, owner, what)) {
            return Err(self.start_shortfall(units, db, eco, owner, what));
        }
        self.last_job_id = id;
        let item = Item { id: BuildQueueId(id), def: what, owner, done: 0, started: false, paid, ticks: None };
        match self.queues.get_mut(builder.id) {
            Some(q) if priority => {
                insert_priority(q, item);
                if q.len() > limit {
                    // The lost job was never charged in the original (a job pays as it starts);
                    // a job paid on queueing is given its cost back.
                    let lost = q.pop().expect("the queue is over its limit");
                    if lost.paid {
                        refund(eco, db, units, lost.owner, lost.def);
                    }
                }
            }
            Some(q) => q.push(item),
            None => { self.queues.insert(builder.id, vec![item]); }
        }
        Ok(())
    }

    /// Sets the match's build-time modifier, at the start or from a snapshot: `percent` as it
    /// counts for the content (`GameOptions::build_time_counted`), its factor worked out once
    /// for `db`'s profile. Jobs restored already started take their build time here.
    pub(crate) fn set_build_time(&mut self, db: Option<&ContentDb>, percent: u16) {
        self.setup_build_time = (percent != sta_content::build_time::DEFAULT_PERCENT).then(|| BuildTimeSetup {
            percent,
            factor: db.and_then(|db| sta_content::build_time::modifier(db.profile(), percent)),
        });
        let times = self.build_times();
        if let Some(db) = db {
            for (_, queue) in self.queues.iter_mut() {
                for job in queue.iter_mut().filter(|job| job.started && job.ticks.is_none()) {
                    job.ticks = Some(ticks_of(db, job.def, &times, job.owner));
                }
            }
        }
    }

    /// Sets the computer seats' build-time handicaps ([`crate::ai_handicap::rows`]), at the start
    /// or from a snapshot, before [`Production::set_build_time`] works out restored jobs' times.
    pub(crate) fn set_ai_build_time(&mut self, rows: crate::ai_handicap::TimeRows) {
        self.ai_build_time = rows;
    }

    /// The computer seats' build-time handicap rows, for a snapshot.
    pub(crate) fn ai_build_time_rows(&self) -> &crate::ai_handicap::TimeRows {
        &self.ai_build_time
    }

    /// The match's build-time factors, for every build time the producers take.
    pub(crate) fn build_times(&self) -> BuildTimes {
        BuildTimes { setup: self.build_time_factor(), ai: self.ai_build_time.clone() }
    }

    /// The match's build-time modifier in percent, as it counts for the content.
    pub(crate) fn build_time_percent(&self) -> u16 {
        self.setup_build_time.map_or(sta_content::build_time::DEFAULT_PERCENT, |setup| setup.percent)
    }

    /// The factor the match's build-time modifier sets, or `None` where it scales nothing.
    pub(crate) fn build_time_factor(&self) -> Option<f32> {
        self.setup_build_time.and_then(|setup| setup.factor)
    }

    /// The match's build-time modifier, only where it is not the default, so matches without it
    /// digest as before.
    pub(crate) fn hash_build_time(&self, h: &mut Fnv) {
        if let Some(setup) = self.setup_build_time {
            h.str("build-time");
            h.u64(u64::from(setup.percent));
        }
        crate::ai_handicap::hash(&self.ai_build_time, "ai-build-time", h);
    }

    /// What producers keep of builds that are over; nothing before the first.
    pub(crate) fn hash_memory(&self, h: &mut Fnv) {
        self.memory.hash_into(h);
    }

    pub(crate) fn memory_rec(&self) -> memory::MemoryRec {
        self.memory.rec()
    }

    pub(crate) fn restore_memory(&mut self, rec: memory::MemoryRec, units: &Entities) -> Option<()> {
        self.memory = memory::Memory::from_rec(rec, units)?;
        Some(())
    }

    /// `id` left the match: no producer remembers it, nor it a build.
    pub(crate) fn forget_memory(&mut self, id: EntityId) {
        self.memory.forget(id);
    }

    pub(crate) fn has_digest_state(&self) -> bool {
        self.last_job_id != 0 || !self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.squads.is_empty() && self.queues.is_empty() && self.deploys.is_empty() && self.welds.is_empty()
            && self.rallies.is_empty() && self.research.is_empty()
            && self.officer_upgrades.is_empty()
    }

    pub(crate) fn order_rally(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        player: PlayerId,
        builders: &[EntityId],
        at: crate::command::Target,
    ) -> bool {
        self.rallies.order(db, units, player, builders, at)
    }

    pub(crate) fn remove_rally_entity(&mut self, id: EntityId) {
        self.rallies.remove_entity(id);
    }

    pub(crate) fn replace_rally_entity(&mut self, old: EntityId, new: &Entity, db: &ContentDb) {
        self.rallies.replace_entity(old, new, db);
    }

    /// Roots `transferStats`: when both objects are yards the new one takes the source's rally
    /// point (read from the hook, static). A yard is a unit of class label `shipyard` or
    /// `starbase`, the two classes the engine builds as shipyards; trading and research
    /// stations, mining stations, rigs and craft are not yards, even with a build list (read
    /// from the executable, static).
    pub(crate) fn copy_rally(&mut self, old: &Entity, new: &Entity, db: &ContentDb) {
        let yard = |u: &Entity| db.unit(u.def).is_some_and(|d| matches!(d.class.0.as_str(), "shipyard" | "starbase"));
        if yard(old) && yard(new) {
            self.rallies.copy_builder(old.id, new, db);
        }
    }

    /// The rally `id` holds, if any (tests).
    #[cfg(test)]
    pub(crate) fn rally_for_test(&self, id: EntityId) -> Option<crate::command::Target> {
        self.rallies.target_for_test(id)
    }

    pub(crate) fn repair_rally(
        &self, db: &ContentDb, units: &Entities, yard: EntityId, bounds: Option<(Vec3, Vec3)>,
    ) -> Option<Vec3> {
        let station = units.get(yard)?;
        self.rallies.destination(yard, station.owner, units).or_else(|| {
            let def = db.unit(station.def).filter(|_| DefaultRallyRules::of(db.profile()).repaired_ship)?;
            if let Some(at) = self.kept_rally(db, station) {
                return Some(at);
            }
            let out = launch::place(def, station.pos, station.heading);
            launch::default_rally(def, station.pos, out.heading, bounds)
        })
    }

    /// The default rally point `yard` took when it was placed, or when it last changed hands. A
    /// yard without `alwaysRecomputeRallyPoint` keeps it wherever it moves or turns (read from the
    /// executable, static); `None` for one with the key and for one that has none yet.
    fn kept_rally(&self, db: &ContentDb, yard: &Entity) -> Option<Vec3> {
        db.unit(yard.def).filter(|def| !def.always_recompute_rally)?;
        self.kept_rallies.get(&yard.id).filter(|kept| kept.0 == yard.owner).map(|kept| kept.1)
    }

    /// What a yard's default rally point would be taken as now.
    fn fresh_rally(db: &ContentDb, yard: &Entity, bounds: Option<(Vec3, Vec3)>) -> Option<Vec3> {
        db.unit(yard.def).filter(|def| !def.always_recompute_rally)?;
        Self::unset_rally(db, yard, bounds)
    }

    /// Every finished yard or trading station without a kept rally point of its owner's takes one.
    pub(crate) fn keep_rallies(&mut self, db: &ContentDb, units: &Entities, bounds: Option<(Vec3, Vec3)>) {
        self.kept_rallies.retain(|id, _| units.contains(*id));
        for yard in units.iter().filter(|u| u.kind == EntityKind::Station) {
            if self.kept_rallies.get(&yard.id).is_none_or(|kept| kept.0 != yard.owner)
                && let Some(at) = Self::fresh_rally(db, yard, bounds)
            {
                self.kept_rallies.insert(yard.id, (yard.owner, at));
            }
        }
    }

    /// The kept rally points a yard would no longer take now, ascending id: those a move or a turn
    /// left behind.
    pub(crate) fn moved_rallies(&self, db: &ContentDb, units: &Entities, bounds: Option<(Vec3, Vec3)>) -> Vec<(EntityId, PlayerId, Vec3)> {
        self.kept_rallies
            .iter()
            .filter(|(id, kept)| units.get(**id).is_some_and(|u| u.owner == kept.0 && Self::fresh_rally(db, u, bounds).is_some_and(|at| at != kept.1)))
            .map(|(&id, &(owner, at))| (id, owner, at))
            .collect()
    }

    pub(crate) fn kept_rally_rows(&self) -> Vec<(EntityId, PlayerId, Vec3)> {
        self.kept_rallies.iter().map(|(&id, &(owner, at))| (id, owner, at)).collect()
    }

    pub(crate) fn restore_kept_rallies(&mut self, rows: Vec<(EntityId, PlayerId, Vec3)>) {
        self.kept_rallies = rows.into_iter().map(|(id, owner, at)| (id, (owner, at))).collect();
    }

    /// A yard whose class sets `alwaysRecomputeRallyPoint` works its rally point out again at each
    /// use, a new or a repaired ship leaving it, so one that was set is gone from then on (read
    /// from the executable, static). Call before the rally is read.
    pub(crate) fn recompute_rally(&mut self, db: &ContentDb, units: &Entities, yard: EntityId) {
        if units.get(yard).and_then(|u| db.unit(u.def)).is_some_and(|def| def.always_recompute_rally) {
            self.rallies.remove_builder(yard);
        }
    }

    /// Where a yard or trading station sends its craft while no rally point is set on it: what a
    /// mission script reads there. `None` for a class or a game without that rule.
    fn unset_rally(db: &ContentDb, station: &Entity, bounds: Option<(Vec3, Vec3)>) -> Option<Vec3> {
        let def = db.unit(station.def).filter(|_| finished(station))?;
        let rules = DefaultRallyRules::of(db.profile());
        let heading = match def.class.0.as_str() {
            "shipyard" | "buildyard" | "starbase" if rules.new_ship => launch::place(def, station.pos, station.heading).heading,
            "trading_station" if rules.loaded_cargo_ship => crate::economy::dock::Berth::of(db, station).heading,
            _ => return None,
        };
        launch::default_rally(def, station.pos, heading, bounds)
    }

    pub(crate) fn trade_rally(
        &self, db: &ContentDb, units: &Entities, station: &Entity,
        berth_heading: (Fixed, Fixed), bounds: Option<(Vec3, Vec3)>,
    ) -> Option<Vec3> {
        self.rallies.destination(station.id, station.owner, units).or_else(|| self.kept_rally(db, station)).or_else(|| {
            let heading = DefaultRallyRules::of(db.profile()).loaded_cargo_ship.then_some(berth_heading)?;
            launch::default_rally(db.unit(station.def)?, station.pos, heading, bounds)
        })
    }

    pub(crate) fn clear_builder_rally(&mut self, id: EntityId) {
        self.rallies.remove_builder(id);
    }

    /// Whether anything is queued at `yard`, the job in progress included.
    pub(crate) fn has_queue(&self, yard: EntityId) -> bool {
        self.queues.get(yard).is_some_and(|q| !q.is_empty())
    }

    /// Items queued at `yard`, in order, as `(def, ticks done)`.
    pub fn queue(&self, yard: EntityId) -> Vec<(ContentKey, u64)> {
        self.queues
            .get(yard)
            .map(|q| q.iter().map(|i| (i.def, i.done)).collect())
            .unwrap_or_default()
    }

    /// XML tech capacities and fleet caps use every accepted job at prepaid builders and
    /// only the active work at builders that charge on start.
    pub(crate) fn constructions<'a>(
        &'a self, db: &'a ContentDb, units: &'a Entities,
    ) -> impl Iterator<Item = (PlayerId, ContentKey)> + 'a {
        let queues = self.queues.iter().filter_map(move |(yard, jobs)| {
            let builder = db.unit(units.get(yard)?.def)?;
            Some((jobs, db.unit_features(builder).pay_on_queue))
        }).flat_map(|(jobs, prepaid)| {
            jobs.iter().filter(move |item| prepaid || item.started).map(|item| (item.owner, item.def))
        });
        let welds = self.welds.iter().filter_map(move |(site, _)| {
            let unit = units.get(site)?;
            Some((unit.owner, unit.def))
        });
        let members = self.queues.iter().flat_map(|(_, jobs)| jobs.iter()).filter(|job| job.paid)
            .filter_map(move |job| Some((job.owner, db.unit(job.def)?.squadron.as_ref()?)))
            .flat_map(move |(owner, squad)| squad.members().filter_map(move |name| Some((owner, db.key(name)?))));
        queues.chain(welds).chain(members).chain(self.unlaunched(db))
    }

    /// The site of the station `rig` is to begin.
    pub(crate) fn pending_site(&self, rig: EntityId) -> Option<Vec3> {
        self.deploys.get(rig).map(|d| d.at)
    }

    /// Whether `rig` has a deploy pending.
    pub fn is_deploying(&self, rig: EntityId) -> bool {
        self.deploys.get(rig).is_some()
    }

    /// Where `id` is on its way to turn into a station.
    pub(crate) fn evolution_site(&self, db: &ContentDb, units: &Entities, id: EntityId) -> Option<Vec3> {
        let deploy = self.deploys.get(id)?;
        db.unit(units.get(id)?.def).is_some_and(sta_content::UnitDef::is_evolver).then_some(deploy.at)
    }

    /// Derived from the existing persisted weld records: no separate lock state.
    pub fn is_welding(&self, rig: EntityId) -> bool {
        self.welds.iter().any(|(_, weld)| weld.builder == rig)
    }

    pub(crate) fn welding_builders(&self) -> Vec<EntityId> {
        let mut ids: Vec<_> = self.welds.iter().map(|(_, weld)| weld.builder).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Whether the craft `id` is turning into what it builds: it is at work, not idle.
    pub(crate) fn is_turning(&self, db: &ContentDb, units: &Entities, id: EntityId) -> bool {
        self.queues.get(id).and_then(|queue| queue.first()).is_some_and(|job| job.started)
            && units.get(id).and_then(|u| db.unit(u.def)).is_some_and(sta_content::UnitDef::is_evolver)
    }

    pub(crate) fn stationary_evolvers(&self, db: &ContentDb, units: &Entities) -> impl Iterator<Item = EntityId> {
        self.queues.iter().filter_map(|(id, queue)| {
            let head = queue.first().filter(|job| job.started)?;
            site::evolves_in_place(db, units.get(id)?.def, head.def).then_some(id)
        })
    }

    /// Everything that holds ground against a new site or an open spot: the units and the sites of rigs on their way,
    /// but the ones `skipped`, evolving units, `regions` and the `retained` footprints.
    pub(crate) fn site_obstacles<'r>(
        &self, db: &ContentDb, units: &Entities, skipped: impl Fn(EntityId) -> bool,
        regions: impl Iterator<Item = &'r sta_content::Region>, retained: &[site::Bounds], depth: sta_content::MapDepth,
    ) -> Vec<site::Obstacle> {
        let standing = units
            .iter()
            .filter(|u| !skipped(u.id) && u.kind != EntityKind::Projectile)
            .filter_map(|u| site::obstacle(db, u.def, u.pos, u.heading, depth));
        let reserved = self.deploys.iter().filter(|(id, _)| !skipped(*id)).map(|(id, d)| {
            let heading = site::cardinal_heading(d.turns);
            let builder = units.get(id).map_or(ContentKey::NONE, |unit| unit.def);
            site::reserved_by(db, builder, d.def, d.at, heading, depth)
        });
        let cocoons = self.stationary_evolvers(db, units).filter_map(|id| {
            let (unit, job) = (units.get(id)?, self.queues.get(id)?.first()?);
            site::evolving_obstacle(db, unit.def, job.def, unit.pos)
        });
        standing
            .chain(reserved)
            .chain(cocoons)
            .chain(regions.filter_map(|region| site::region_obstacle(db, region)))
            .chain(retained.iter().copied().map(site::Obstacle::from))
            .collect()
    }

    /// Builders flying to a build site or building there, ascending
    /// (SIM-36: stock construction ships hold fire meanwhile).
    pub(crate) fn builders_at_work(&self) -> Vec<EntityId> {
        let mut ids = self.welding_builders();
        ids.extend(self.deploys.iter().map(|(id, _)| id));
        ids.sort();
        ids.dedup();
        ids
    }

    /// Take the unfinished stations of the rigs in `ids`, or in `ids` themselves, off the building list, without a
    /// refund ([`refund_stopped_site`]). The caller removes these unfinished actors through ordinary despawn.
    /// Returns `(site, builder)` per cancelled weld.
    pub(crate) fn cancel_welds(&mut self, ids: &[EntityId]) -> Vec<(EntityId, EntityId)> {
        let sites: Vec<_> = self.welds.iter()
            .filter(|(site, weld)| ids.contains(site) || ids.contains(&weld.builder))
            .map(|(site, weld)| (site, weld.builder)).collect();
        for &(site, builder) in &sites {
            if let Some(weld) = self.welds.remove(site) {
                self.memory.stopped(builder, weld.ticks.saturating_sub(weld.done));
            }
        }
        sites
    }

    /// `Order::Build`; `Err` when rejected, with what the team lacked if that was the payment. `suits`: the [`site::suits`] answer for the site.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn order_build(
        &mut self,
        db: &ContentDb,
        units: &mut Entities,
        eco: &mut Economy,
        player: PlayerId,
        builder: EntityId,
        requested: ContentKey,
        what: ContentKey,
        at: Option<Vec3>,
        turns: u8,
        bounds: Option<&(Vec3, Vec3)>,
        regions: &[sta_content::Region],
        retained: &[site::Bounds],
        depth: sta_content::MapDepth,
        suits: bool,
    ) -> Result<(), Refusal> {
        let Some(b) = units.get(builder) else {
            return Err(None);
        };
        if (player.is_player() && b.owner != player) || !finished(b) || self.is_welding(builder) {
            return Err(None);
        }
        let (kind, owner, bdef) = (b.kind, b.owner, b.def);
        let (Some(bd), Some(product)) = (db.unit(bdef), db.unit(what)) else {
            return Err(None);
        };
        if product.squadron.is_some() && !matches!(bd.class.0.as_str(), "shipyard" | "starbase") { return Err(None); }
        if bd.research_build.is_empty() && (bd.build.has_submenus || !bd.build.list.is_empty())
            && !bd.build.list.iter().any(|r| r.key == requested)
        {
            return Err(None);
        }
        if !self.admits_officer_upgrade(b, bd, product)
            || self.research_block(db, units, builder, bd, product, true).is_some()
        {
            return Err(None);
        }
        if turns > 3 || (turns != 0 && !site::can_rotate(db, bdef, what)) {
            return Err(None);
        }
        let evolves = bd.is_evolver();
        if evolves && (bd.build.list.is_empty() || self.queues.get(builder).is_some() || self.is_deploying(builder)) {
            return Err(None);
        }
        let kind = if EntityKind::producer_def(bd) || (evolves && !EntityKind::build_requires_site(bd, product)) {
            EntityKind::Station
        } else {
            kind
        };
        let pay_now = db.unit_features(bd).pay_on_queue;
        match kind {
            EntityKind::Station => self.queue_build(db, units, eco, b, bd, what),
            EntityKind::Craft => {
                let Some(at) = at else { return Err(None) };
                // The same rule the placement ghost shows (see [`site`], [`orbit`]).
                // An orbital station replaces the site rule with the orbit's:
                // the sim snaps the cursor point to the planet's slot.
                let mut outward = None;
                let at = if db.unit(what).is_some_and(orbit::is_orbital) {
                    let (planets, mut orbiters) = orbit::from_entities(db, units);
                    orbiters.extend(
                        self.deploys
                            .iter()
                            .filter(|(id, d)| {
                                *id != builder && db.unit(d.def).is_some_and(orbit::is_orbital)
                            })
                            .map(|(_, d)| d.at),
                    );
                    orbiters.extend(self.stationary_evolvers(db, units).filter_map(|id| {
                        let job = self.queues.get(id)?.first()?;
                        orbit::is_orbital(db.unit(job.def)?).then_some(units.get(id)?.pos)
                    }));
                    match orbit::snap(&planets, &orbiters, at) {
                        Ok(slot) => {
                            outward = Some(slot.heading);
                            slot.at
                        }
                        Err(_) => return Err(None),
                    }
                } else {
                    site::aligned(db, what, at)
                };
                // The orbit asks for nothing but a free slot: no object, region or map edge refuses it.
                if outward.is_none() && !suits {
                    return Err(None);
                }
                if outward.is_none()
                    && site::check_candidate(
                        bounds,
                        site::candidate(db, what, at, site::cardinal_heading(turns), depth).for_builder(db, bdef, at),
                        self.site_obstacles(db, units, |id| id == builder, regions.iter(), retained, depth),
                    )
                    .is_err()
                {
                    return Err(None);
                }
                // Invalid geometry leaves an existing reservation untouched.
                self.drop_deploy(db, units, eco, builder);
                if pay_now
                    && !(self.officers_admit(units, db, eco, owner, what)
                        && pay(eco, db, units, owner, what))
                {
                    return Err(self.start_shortfall(units, db, eco, owner, what));
                }
                self.deploys.insert(
                    builder,
                    Deploy {
                        def: what,
                        owner,
                        at,
                        paid: pay_now,
                        turns,
                    },
                );
                // The rig parks beside the site, not on it: the structure
                // goes up at `at` and the rig stops at its edge.
                let ring = if evolves { Fixed::ZERO } else { stand_ring(db, units, what, builder) };
                if let Some(r) = units.get_mut(builder) {
                    let (mut dx, mut dz) = (r.pos.x - at.x, r.pos.z - at.z);
                    let mut d = (dx * dx + dz * dz).sqrt();
                    // An orbital station's rig waits outside the orbit, on the planet's far side
                    // from the centre, never inside the planet.
                    if let Some(h) = outward {
                        (dx, dz, d) = (h.0, h.1, Fixed::ONE);
                    }
                    if d == Fixed::ZERO {
                        (dx, dz, d) = (-r.heading.0, -r.heading.1, Fixed::ONE);
                    }
                    r.target = Some(Vec3 { x: at.x + dx / d * ring, y: at.y, z: at.z + dz / d * ring });
                }
                Ok(())
            }
            _ => Err(None),
        }
    }

    /// Drop the station `rig` has not begun, refunding what was paid.
    pub(crate) fn drop_deploy(&mut self, db: &ContentDb, units: &Entities, eco: &mut Economy, rig: EntityId) {
        if let Some(d) = self.deploys.remove(rig)
            && d.paid
        {
            refund(eco, db, units, d.owner, d.def);
        }
    }

    fn drop_queue(&mut self, db: &ContentDb, units: &Entities, eco: &mut Economy, yard: EntityId) {
        self.drop_queue_except(db, units, eco, yard, |_| false);
    }

    /// Drop the yard's jobs, refunding what was paid, but those of the classes `stays` names,
    /// which keep their order.
    fn drop_queue_except(&mut self, db: &ContentDb, units: &Entities, eco: &mut Economy, yard: EntityId, stays: impl Fn(ContentKey) -> bool) {
        let (kept, dropped): (Vec<Item>, Vec<Item>) = self.queues.remove(yard).unwrap_or_default().into_iter().partition(|i| stays(i.def));
        for i in dropped {
            self.memory.dropped(yard, &i);
            if i.paid {
                refund(eco, db, units, i.owner, i.def);
            }
        }
        if !kept.is_empty() {
            self.queues.insert(yard, kept);
        }
    }

    /// Remove just the selected job. Armada II's producer removes either
    /// the active build or a waiting list entry (static executable evidence).
    /// Its paid active build credits the class costs and discharges officers.
    /// For preload and other profiles, refunding exactly the paid jobs is
    /// STA64's interim rule and matches its existing queue-wide cancellation.
    /// The normal production step admits and starts the next job in this tick. `None` when
    /// refused (also for a class with `allowBuildQueuePop` off, see [`locked`]), else the removed job's class and whether it had started (the player's queue delete cancels the
    /// running build only when it deletes that job, which the caller announces as
    /// [`SimEvent::BuildCancelled`]; read from the executable, static).
    pub(crate) fn cancel_build(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        eco: &mut Economy,
        builder: &Entity,
        slot: u32,
        job: BuildQueueId,
    ) -> Option<(ContentKey, bool)> {
        if self.queues.get(builder.id)?.get(slot as usize).is_some_and(|item| locked(db, item.def)) {
            return None;
        }
        self.remove_build(db, units, eco, builder, slot, job)
    }

    /// [`Self::cancel_build`] whatever the job's class says of a cancel: a mission script's removal.
    fn remove_build(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        eco: &mut Economy,
        builder: &Entity,
        slot: u32,
        job: BuildQueueId,
    ) -> Option<(ContentKey, bool)> {
        let queue = self.queues.get_mut(builder.id)?;
        let slot = slot as usize;
        if !queue.get(slot).is_some_and(|item| item.id == job && item.owner == builder.owner) {
            return None;
        }
        let item = queue.remove(slot);
        if queue.is_empty() {
            self.queues.remove(builder.id);
        }
        self.cancel_squad_ticket(item.id);
        self.memory.dropped(builder.id, &item);
        if item.paid {
            refund(eco, db, units, item.owner, item.def);
        }
        Some((item.def, item.started))
    }

    /// `Stop` or a non-queued `Move`: drop the queues and deploys of the
    /// player's `ids`, refunding what was paid. A pending rig deploy leaves
    /// the rig's movement to the caller. Returns the running builds it
    /// dropped, `(builder, what)`.
    pub(crate) fn cancel(
        &mut self,
        db: &ContentDb,
        units: &Entities,
        eco: &mut Economy,
        player: PlayerId,
        ids: &[EntityId],
    ) -> Vec<(EntityId, ContentKey)> {
        let mut running = Vec::new();
        for &id in ids {
            if units
                .get(id)
                .is_some_and(|u| !player.is_player() || u.owner == player)
            {
                // Builds whose class refuses a cancel stay; scripts drop them all.
                let stays = |def: ContentKey| player.is_player() && locked(db, def);
                if let Some(head) = self.queues.get(id).and_then(|q| q.first()).filter(|job| job.started && !stays(job.def)) {
                    running.push((id, head.def));
                }
                self.drop_queue_except(db, units, eco, id, stays);
                // A rig's station not yet begun is no queue entry: it goes whatever its class says
                // (the hooks ask the build in work and the queue only; read from the hooks, static).
                self.drop_deploy(db, units, eco, id);
            }
        }
        running
    }

    /// One tick: finish welds and queue heads, then start queue heads and
    /// deploy rigs that have arrived. Ascending ids throughout.
    #[allow(clippy::too_many_arguments)] // the production inputs are separate tick seams
    pub(crate) fn step(
        &mut self,
        units: &mut Entities,
        db: &ContentDb,
        eco: &mut Economy,
        events: &mut Vec<SimEvent>,
        confinement: &mut crate::boundary::state::Confinement,
        bounds: Option<(sta_core::Vec3, sta_core::Vec3)>,
        tech: crate::tech::BuildContext<'_>,
        ranks: &crate::ranks::RankProgress,
        paused: impl Fn(EntityId) -> bool,
        repeat_active: impl Fn(EntityId) -> bool,
        boost: impl Fn(EntityId) -> Option<Fixed>,
        clock: sta_core::Tick,
        repairs: &crate::repair::Repairs,
        combat_band: Option<(Fixed, Fixed)>,
    ) -> Completions {
        let mut completed = Completions::default();
        if self.is_empty() {
            return completed;
        }
        self.rallies.prune(units);
        let queue_class = |production: &Production, units: &Entities, yard, owner, what| {
            if tech.seat_race(owner).and_then(|race| db.collective_xp_modifier(race)).is_none() {
                return Some(what);
            }
            ranks.queue_class(db, owner, what, |key| crate::tech::head_allowed(db, units, production, tech, yard, key))
        };
        let mut newly_finished = Vec::new();
        let welds: Vec<EntityId> = self.welds.iter().map(|(id, _)| id).collect();
        for id in welds {
            if !units.contains(id) {
                self.welds.remove(id);
                continue;
            }
            let w = self.welds.get_mut(id).expect("listed");
            if paused(w.builder) { continue; }
            w.done = w.done.saturating_add(build_steps(boost(w.builder), clock));
            let (done, ticks, builder) = (w.done, w.ticks, w.builder);
            let Some(s) = units.get_mut(id) else { continue };
            if done >= ticks {
                s.progress = None;
                confinement.initialize(s);
                let (owner, mobile) = (s.owner, s.orderable());
                self.welds.remove(id);
                if mobile {
                    let target = self.rallies.destination(builder, owner, units).map(|p| clamp_combat_y(combat_band, p));
                    units.get_mut(id).expect("completed weld").target = target;
                }
                self.memory.built(builder, id);
                events.push(SimEvent::Built { builder, id });
                completed.welds_done.push(id);
                if let Some(free) = free_unit::spawn(units, db, eco, id, confinement, events) {
                    completed.free_units.push((id, free));
                }
                newly_finished.push(id);
            } else {
                s.progress = Some(Fixed::from_int(done as i32) / Fixed::from_int(ticks as i32));
            }
        }

        self.update_squad_visits(db, units, eco, repairs, tech);
        let yards: Vec<EntityId> = self.queues.iter().map(|(id, _)| id).collect();
        let times = self.build_times();
        let (launch_rules, default_rally) = (LaunchRules::of(db.profile()), DefaultRallyRules::of(db.profile()));
        for yard in yards {
            if paused(yard) { continue; }
            let Some(y) = units.get(yard) else {
                self.drop_queue(db, units, eco, yard);
                self.memory.forget(yard);
                continue;
            };
            let (pos, heading, yard_def) = (y.pos, y.heading, y.def);
            let builder = db.unit(yard_def);
            let evolves = builder.is_some_and(sta_content::UnitDef::is_evolver);
            let single_use = builder.is_some_and(|def| db.is_single_use_yard(def));
            let portal = builder.and_then(|d| db.launch_wormhole(d));
            // An unpaid job at the head is tested again before it starts, and may repeat (FO4 and Roots read from
            // the hooks, static; no evidence for the others, Native ours).
            let retests_unpaid_head = match db.profile() {
                Profile::FleetOps4 | Profile::Fo4 => true,
                Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::Native => false,
            };
            let deferred = retests_unpaid_head
                && !db.rules().legacy_fo_queues()
                && builder.is_some_and(|d| !db.unit_features(d).pay_on_queue);
            let q = self.queues.get_mut(yard).expect("listed");
            if let Some(head) = q.first_mut()
                && head.started
            {
                head.done = head.done.saturating_add(build_steps(boost(yard), clock));
                let delay = portal.map_or(0, sta_content::UnitDef::wormhole_open_ticks);
                if head.done >= job_ticks(db, head, &times).saturating_add(delay) {
                    // Static hook evidence (#1681). Capacity includes the completing head.
                    let repeat = deferred && !evolves && !single_use && repeat_active(yard)
                        && builder.is_some_and(|d| q.len() < db.build_queue_limit(d) as usize);
                    let Item { id: job_id, def, owner, .. } = q.remove(0);
                    let product = db.unit(def);
                    if let Some(upgrade) = product.filter(|d| d.a1_officer_upgrade_gain.is_some()) {
                        if !builder.is_some_and(|base| self.finish_officer_upgrade(y, base, upgrade)) {
                            refund(eco, db, units, owner, def);
                        }
                    } else if let Some(d) = product.filter(|d| d.squadron.is_some()) {
                        self.start_squad(job_id, d, owner, yard);
                        if repeat && let Some(job) = self.last_job_id.checked_add(1) {
                            self.last_job_id = job;
                            self.queues.get_mut(yard).expect("listed").push(Item {
                                id: BuildQueueId(job), def, owner, done: 0, started: false, paid: false, ticks: None,
                            });
                        }
                    } else if let Some(d) = product {
                        let mut attachment = None;
                        // External research pods finish directly in an attachment slot.
                        let out = match builder {
                            Some(b) if research::external_pod(db, b, d) => {
                                let Some(pod) = self.completed_slot(db, units, yard, b, d) else {
                                    refund(eco, db, units, owner, def);
                                    if self.queues.get(yard).is_some_and(Vec::is_empty) {
                                        self.queues.remove(yard);
                                    }
                                    continue;
                                };
                                let (pos, heading, _) = research::pose(y, b, pod.slot).expect("usable slot");
                                if let Some(old) = pod.replacing {
                                    self.research.remove(old);
                                    completed.replaced_pods.push(old);
                                }
                                attachment = Some(research::Attachment { station: yard, slot: pod.slot });
                                launch::Launch { pos, heading, exit: None }
                            }
                            Some(b) if portal.is_some() => launch::through_wormhole(b, pos, heading),
                            Some(b) if !evolves => launch::from_yard(db, b, d.class_radius(), pos, heading),
                            _ => launch::Launch { pos, heading, exit: None },
                        };
                        let mut unit = Entity::from_def(d, db.features(), owner, out.pos, out.heading);
                        let mut follow = None;
                        if attachment.is_some() {
                            unit.stats.max_speed = Fixed::ZERO;
                        }
                        if unit.orderable() && !evolves {
                            self.recompute_rally(db, units, yard);
                            let rally = self.rallies.destination(yard, owner, units).or_else(|| {
                                builder.filter(|_| default_rally.new_ship).and_then(|b| {
                                    // The yard's kept point, else the one it would take now.
                                    self.kept_rallies.get(&yard).filter(|kept| !b.always_recompute_rally && units.get(yard).is_some_and(|y| y.owner == kept.0))
                                        .map(|kept| kept.1)
                                        .or_else(|| launch::default_rally(b, pos, out.heading, bounds))
                                })
                            }).map(|p| clamp_combat_y(combat_band, p));
                            let exit = out.exit.map(|p| clamp_combat_y(combat_band, p));
                            if let Some(exit) = exit.filter(|_| portal.is_some()) {
                                unit.target = Some(exit);
                                follow = rally.filter(|&rally| rally != exit);
                            } else {
                                unit.target = rally.or(exit);
                            }
                        }
                        let guide = launch_rules.guided_out && portal.is_none()
                            && !single_use && y.kind == EntityKind::Station && unit.kind == EntityKind::Craft
                            && unit.orderable() && builder.and_then(|b| b.launch.as_ref()).is_some_and(|p| p.node.is_some());
                        let id = units.spawn(unit);
                        if guide && let Some(exit) = out.exit {
                            completed.launches.push((id, yard, exit));
                        }
                        if let Some(link) = attachment {
                            self.research.insert(id, link);
                        }
                        if let Some(rally) = follow {
                            completed.gate_rallies.push((id, rally));
                        }
                        confinement.initialize(units.get_mut(id).expect("spawned"));
                        self.squad_rebuilt(job_id, id, owner);
                        self.memory.built(yard, id);
                        events.push(SimEvent::Built { builder: yard, id });
                        events.push(SimEvent::Spawned { id });
                        newly_finished.push(id);
                        if repeat && let Some(def) = queue_class(self, units, yard, owner, def)
                            && let Some(job) = self.last_job_id.checked_add(1) {
                            self.last_job_id = job;
                            self.queues.get_mut(yard).expect("listed").push(Item {
                                id: BuildQueueId(job), def, owner, done: 0, started: false, paid: false, ticks: None,
                            });
                        }
                        if evolves || single_use {
                            completed.replaced_builders.push((yard, id));
                        }
                        if single_use {
                            self.drop_queue(db, units, eco, yard);
                            continue;
                        }
                    }
                }
            }
            // Repeat and manual entries are ordinary unpaid jobs. Discard failed tech
            // before charging. A shortage instead holds the head and blocks the tail.
            if deferred {
                while let Some(h) = self.queues.get(yard).and_then(|q| q.first())
                    && !h.started && !h.paid
                    && !crate::tech::head_allowed(db, units, self, tech, yard, h.def)
                {
                    self.queues.get_mut(yard).expect("listed").remove(0);
                }
            }
            // SIM-26: a waiting head starts only once its officers fit.
            let admitted = match self.queues.get(yard).and_then(|q| q.first()) {
                Some(h) if !h.started && !h.paid => self.officers_admit(units, db, eco, h.owner, h.def),
                _ => true,
            };
            let q = self.queues.get_mut(yard).expect("listed");
            if let Some(head) = q.first_mut()
                && !head.started
                && admitted
                && (head.paid || pay(eco, db, units, head.owner, head.def))
            {
                head.paid = true;
                head.started = true;
                head.done = 0;
                head.ticks = Some(ticks_of(db, head.def, &times, head.owner));
                self.memory.started(yard);
                events.push(SimEvent::BuildStarted {
                    builder: yard,
                    what: head.def,
                });
            }
            if q.is_empty() {
                self.queues.remove(yard);
            }
        }

        self.launch_squads(db, units, repairs, confinement, &mut completed, events, &mut newly_finished, &paused);

        // A welded or yard-built producer first receives its push-build items
        // when construction completes. The spawn path handles initial actors.
        for id in newly_finished {
            self.grant_provided_research(db, units, events, confinement, id, tech.ai_seats);
            for what in push_build_defs(db, units, id) {
                let owner = units.get(id).expect("finished producer").owner;
                if let Some(resolved) = queue_class(self, units, id, owner, what) {
                    self.push_build_item(db, units, eco, id, resolved);
                }
            }
        }

        let rigs: Vec<EntityId> = self.deploys.iter().map(|(id, _)| id).collect();
        for rig in rigs {
            let d = *self.deploys.get(rig).expect("listed");
            let Some(r) = units.get(rig) else {
                self.drop_deploy(db, units, eco, rig);
                continue;
            };
            let evolves = db.unit(r.def).is_some_and(sta_content::UnitDef::is_evolver);
            if !within_build_reach(db, units, rig, &d) {
                continue;
            }
            let next_job = self.last_job_id.checked_add(1).map(BuildQueueId);
            if evolves && next_job.is_none() {
                self.drop_deploy(db, units, eco, rig);
                continue;
            }
            self.deploys.remove(rig);
            if !d.paid && !(self.officers_admit(units, db, eco, d.owner, d.def) && pay(eco, db, units, d.owner, d.def)) {
                // The rig's start fails through the producer's build start, which says the first lack
                // and drops the job (read from the executable, static).
                if let Some(shortage) = self.start_shortfall(units, db, eco, d.owner, d.def) {
                    events.push(SimEvent::StartRefused { by: rig, shortage });
                }
                continue;
            }
            let Some(def) = db.unit(d.def) else { continue };
            if let Some(r) = units.get_mut(rig) {
                r.target = None;
                if evolves {
                    r.pos = d.at;
                    r.speed = Fixed::ZERO;
                }
            }
            if let Some(id) = next_job.filter(|_| evolves) {
                // Starting the build turns the embryo at the site into a
                // cocoon (read from the executable, static). The product is constructed only when the build finishes.
                self.last_job_id = id.0;
                self.memory.started(rig);
                self.queues.insert(rig, vec![Item { id, def: d.def, owner: d.owner, done: 0, started: true, paid: true, ticks: Some(ticks_of(db, d.def, &self.build_times(), d.owner)) }]);
                events.push(SimEvent::BuildStarted { builder: rig, what: d.def });
                continue;
            }
            // An orbital station faces along its planet's outward radial.
            let heading = if orbit::is_orbital(def) {
                let (planets, _) = orbit::from_entities(db, units);
                orbit::owner(&planets, d.at).map_or((Fixed::ZERO, Fixed::ONE), |p| orbit::slot(&p, d.at).heading)
            } else {
                site::cardinal_heading(d.turns)
            };
            let mut s = Entity::from_def(def, db.features(), d.owner, d.at, heading);
            s.progress = Some(Fixed::ZERO);
            let id = units.spawn(s);
            confinement.initialize(units.get_mut(id).expect("spawned"));
            self.memory.started(rig);
            self.welds.insert(
                id,
                Weld {
                    builder: rig,
                    done: 0,
                    ticks: ticks_of(db, d.def, &self.build_times(), d.owner),
                },
            );
            events.push(SimEvent::BuildStarted {
                builder: rig,
                what: d.def,
            });
            events.push(SimEvent::Spawned { id });
            completed.weld_starts.push((id, rig));
        }
        completed
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.squads.is_empty() {
            h.u64(0x53515541);
            h.bytes(&postcard::to_allocvec(&self.squads).expect("squadron records serialize"));
        }
        h.u64(self.queues.len() as u64);
        for (id, q) in self.queues.iter() {
            h.u64(id.0 as u64);
            h.u64(q.len() as u64);
            for i in q {
                h.u64(i.def.0 as u64);
                h.u64(i.owner.0 as u64);
                h.u64(i.done);
                h.u64(i.started as u64 | (i.paid as u64) << 1);
                h.u64(i.id.0);
            }
        }
        h.u64(self.deploys.len() as u64);
        for (id, d) in self.deploys.iter() {
            h.u64(id.0 as u64);
            h.u64(d.def.0 as u64);
            h.u64(d.owner.0 as u64);
            for f in [d.at.x, d.at.y, d.at.z] {
                h.fixed(f);
            }
            h.u64(d.paid as u64);
        }
        h.u64(self.welds.len() as u64);
        for (id, w) in self.welds.iter() {
            h.u64(id.0 as u64);
            h.u64(w.builder.0 as u64);
            h.u64(w.done);
            h.u64(w.ticks);
        }
        let rotations = self.rotation_rows();
        if !rotations.is_empty() {
            h.u64(rotations.len() as u64);
            for (builder, turns) in rotations {
                h.u64(u64::from(builder.0));
                h.u64(u64::from(turns));
            }
        }
        self.rallies.hash_into(h);
        if !self.research.is_empty() {
            h.u64(self.research.iter().count() as u64);
            for (id, link) in self.research.iter() {
                h.u64(u64::from(id.0));
                h.u64(u64::from(link.station.0));
                h.u64(link.slot as u64);
            }
        }
        self.hash_officer_upgrades(h);
        if self.last_job_id != 0 {
            h.u64(self.last_job_id);
        }
    }

    pub(crate) fn to_rec(&self) -> ProductionRec {
        let Production {
            rallies,
            queues,
            last_job_id,
            deploys,
            welds,
            // Records of their own.
            squads: _,
            research: _,
            officer_upgrades: _,
            setup_build_time: _,
            ai_build_time: _,
            memory: _,
            kept_rallies: _,
        } = self;
        ProductionRec {
            rallies: rallies.to_rec(),
            last_job_id: *last_job_id,
            queues: queues
                .iter()
                .map(|(id, q)| {
                    (
                        id.0,
                        q.iter()
                            .map(|&Item { id, def, owner, done, started, paid, ticks: _ /* `set_build_time` */ }| {
                                (def.0, owner.0, done, started, paid, id.0)
                            })
                            .collect(),
                    )
                })
                .collect(),
            deploys: deploys
                .iter()
                .map(|(id, &Deploy { def, owner, at, paid, turns: _ /* `rotation_rows` */ })| {
                    (id.0, def.0, owner.0, [at.x.to_bits(), at.y.to_bits(), at.z.to_bits()], paid)
                })
                .collect(),
            welds: welds
                .iter()
                .map(|(id, &Weld { builder, done, ticks })| (id.0, builder.0, done, ticks))
                .collect(),
        }
    }

    pub(crate) fn rotation_rows(&self) -> Vec<(EntityId, u8)> {
        self.deploys.iter().filter(|(_, job)| job.turns != 0)
            .map(|(builder, job)| (builder, job.turns)).collect()
    }

    pub(crate) fn restore_rotations(&mut self, rows: Vec<(EntityId, u8)>, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        let mut previous = None;
        for (id, turns) in rows {
            let job = self.deploys.get_mut(id)?;
            let builder = units.get(id)?;
            if previous.is_some_and(|prev| prev >= id) || !(1..=3).contains(&turns)
                || !site::can_rotate(db?, builder.def, job.def)
            {
                return None;
            }
            job.turns = turns;
            previous = Some(id);
        }
        Some(())
    }

    pub(crate) fn from_rec(r: &ProductionRec) -> Option<Production> {
        let mut p = Production {
            rallies: rally::Rallies::from_rec(&r.rallies)?,
            last_job_id: r.last_job_id,
            ..Production::default()
        };
        let mut job_ids = std::collections::BTreeSet::new();
        for (id, q) in &r.queues {
            let mut items = Vec::with_capacity(q.len());
            for &(def, owner, done, started, paid, job) in q {
                if job == 0 || job > r.last_job_id || !job_ids.insert(job) {
                    return None;
                }
                items.push(Item {
                    id: BuildQueueId(job),
                    def: ContentKey(def),
                    owner: PlayerId(owner),
                    done,
                    started,
                    paid,
                    ticks: None,
                });
            }
            p.queues.insert(EntityId(*id), items);
        }
        for &(id, def, owner, at, paid) in &r.deploys {
            let at = Vec3 {
                x: Fixed::from_bits(at[0]),
                y: Fixed::from_bits(at[1]),
                z: Fixed::from_bits(at[2]),
            };
            p.deploys.insert(
                EntityId(id),
                Deploy {
                    def: ContentKey(def),
                    owner: PlayerId(owner),
                    at,
                    paid,
                    turns: 0,
                },
            );
        }
        for &(id, builder, done, ticks) in &r.welds {
            p.welds.insert(
                EntityId(id),
                Weld {
                    builder: EntityId(builder),
                    done,
                    ticks,
                },
            );
        }
        Some(p)
    }
}

/// Clamp a newly built unit's exit or rally height to the Armada II family combat height band (#2258).
fn clamp_combat_y(band: Option<(Fixed, Fixed)>, mut p: Vec3) -> Vec3 {
    if let Some((floor, ceiling)) = band {
        p.y = p.y.clamp(floor, ceiling);
    }
    p
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod rules_tests;

#[cfg(test)]
mod charge_tests;

#[cfg(test)]
mod queue_limit_tests;

#[cfg(test)]
mod push_build_tests;
#[cfg(test)]
mod build_time_tests;
#[cfg(test)]
mod build_boost_tests;
#[cfg(test)]
mod provided_tests;

#[cfg(test)]
mod start_charge_tests;

#[cfg(test)]
mod officer_tests;

#[cfg(test)]
mod orbit_tests;
#[cfg(test)]
mod evolution_site_tests;
#[cfg(test)]
mod site_out_of_reach_tests;
#[cfg(test)]
mod build_reach_tests;
