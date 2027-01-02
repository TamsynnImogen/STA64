//! Commands: the only input to the simulation (S2).
//!
//! - A tick applies its batch sorted by `(player, seq)`. Invalid commands
//!   (dead unit, wrong owner, not yet implemented) are ignored
//!   deterministically and produce [`SimEvent::Rejected`](crate::SimEvent).
//! - [`Edit`] is accepted only from [`PlayerId::BENCH`] (bench builds) and
//!   [`PlayerId::SCRIPT`] (missions). Edits are in the command log and the
//!   digest, so edited runs replay.
//! - Evolution: new variants and new fields with defaults within a
//!   milestone. The wire encoding (`postcard`) is versioned by `SEAM_REV`.

use serde::{Deserialize, Serialize};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, Tick, Vec3};

/// One player's (or script's, or the bench's) instruction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub player: PlayerId,
    /// Per player, increasing; orders a player's commands within a tick.
    pub seq: u32,
    pub kind: CommandKind,
}

impl Command {
    /// The order commands apply in within a tick.
    pub fn sort_key(&self) -> (PlayerId, u32) {
        (self.player, self.seq)
    }
}

/// Player orders and mission text; edits only scripts and the bench.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CommandKind {
    Order(Order),
    Edit(Edit),
    /// Text submitted by a configured, noneliminated player seat for mission
    /// hooks. Raises `SimEvent::MissionText` without changing physical state.
    /// UTF-8, at most [`MAX_MISSION_TEXT_BYTES`] bytes; empty text is allowed.
    /// Appended to preserve existing postcard command tags.
    MissionText { text: String },
    /// The local mission player's presentation response.
    MissionReply(crate::present::MissionReply),
    /// An order a mission script gives in a player seat's name (the seat's craft obey it as
    /// the seat's own). Applied exactly as [`CommandKind::Order`]; only
    /// [`SimEvent::Ordered`](crate::SimEvent::Ordered) tells it apart (`by_script`), so a mission
    /// host can tell its own orders from the seat's player's, who numbers commands for the same
    /// seat with a counter of its own. Only the host sends it. Appended to preserve existing
    /// postcard command tags.
    ScriptOrder(Order),
    /// A computer player's build plan for its freighters' node choice
    /// (`economy::node_choice`): only a seat a computer player runs may send it. Appended tag 5.
    ResourcePlan(ResourcePlan),
    /// The session's game-speed setting (`Game.gameSpeed = n` from a mission script, or the
    /// player's own speed control; n at least one): the speed is the setting times the profile's
    /// `GAMESPEED_SCALING`, relative to real time. Script and player write the one setting and
    /// the last writer wins; the engines keep it raw and unclamped (read from the executable,
    /// static). [`PlayerId::SCRIPT`](sta_core::PlayerId::SCRIPT) or a player seat sends it; in a
    /// network game only the host (`sta_net` authorizes). Appended tag 6.
    GameSpeed(u16),
    /// A computer player's scouting plan outside missions (`orders::a2_scout`): only a seat a
    /// computer player runs may send it, and only the host sends it. Appended tag 7.
    ScoutPlan(ScoutPlan),
    /// Whether a computer player's current AI plan skips the tech test for its builds (`tech`) and, in Fleet
    /// Operations 4.0, for replacements (`replacement`): sent by the seat's computer player whenever
    /// that changes (a plan the seat loads, a skirmish stance, a mission switching the computer
    /// player off), so every peer holds the same value. Only a seat a computer player runs may
    /// send it; in a network game only the host (`sta_net` authorizes). Appended tag 8.
    PlanSkipsTech(bool),
    /// The base site a computer player's station building now works at, for the Fleet Operations
    /// `warpIn` (`base_sites`; the height is not used): sent by the seat's computer player whenever
    /// that changes, so every peer holds the same value. Only a seat a computer player runs may
    /// send it; in a network game only the host (`sta_net` authorizes). Appended tag 9.
    BaseSite(Vec3),
    /// A computer player's pass over its strategic map falls due now, by its current plan's period or
    /// forced by a station's distress call: the sim takes the team's threat peak on it
    /// (`threat_peak`), so every peer holds the same one. Only a seat a computer player runs may
    /// send it; in a network game only the host (`sta_net` authorizes). Appended tag 10.
    MapPass,
    /// A computer player takes one of its craft out of its planner, as the engines do with a craft
    /// of an all-out attack that sees no enemy, one that joins a strike force and one drawn to
    /// scout: the craft gets the special-forces flag ([`Edit::SpecialForces`]) until its owner
    /// changes. Its planner sends it in the Armada II family (read from the executable, static). Only a computer player's own
    /// craft; in a network game only the host may send it (`sta_net` authorizes). Appended tag 11.
    Reserve(EntityId),
    /// A computer player blows up one of its craft that cannot join its all-out attack, as the engines do (stock
    /// Armada II and Fleet Operations; read from the executable, static). Only a computer player's own craft; in a
    /// network game only the host may send it (`sta_net` authorizes). Appended tag 12.
    Scuttle(EntityId),
    /// A computer player takes over the seat of a player who left a network match for good
    /// (nobody is eliminated for leaving; decided 2026-12-24, STA64's own rule in every game).
    /// From this command on the seat is a computer seat in every rule that asks
    /// (`Sim::computer_takes_over`), so the switch happens at the same tick on every peer, and
    /// it is in snapshots and replays. Sent in the seat's name; refused for a seat that is a
    /// computer's or idle already. In a network game only the host may send it, with the drop
    /// of that seat and never for its own (`sta_net` authorizes). Appended tag 13.
    ComputerTakesOver,
}

/// How a computer player's craft on the scout order pick their points outside missions, in the
/// Armada II family: at its point, or stalled, such a craft takes a random point of the map at
/// the plan's `scoutRandomlyRatio` chance per step, and otherwise stays (read from the
/// executables, static). A seat that never sends one keeps the unexplored-ground search the
/// player's and the missions' scouts use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ScoutPlan {
    /// The chance per step, 0 (never) to 1 (every step).
    pub roam: Fixed,
}

/// What a computer player's build plan asks of each resource, for its freighters' node
/// choice: the Armada II family engines rank resources by the AI's next build-list entries and
/// its AIP's resource tendencies, alongside the team's stock, which the sim reads itself (read
/// from the executables, static). Slots in the order dilithium, latinum, metal; the engine
/// ranks no other resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ResourcePlan {
    /// Summed `count x cost` of the build-list entries the plan works on next.
    pub costs: [Fixed; 3],
    /// The AIP's `resource_dilithium_tendency`, `resource_latinum_tendency` and
    /// `resource_metal_tendency`.
    pub tendencies: [Fixed; 3],
}

impl CommandKind {
    /// The order this command gives, whether the seat's own or a script's in its name.
    pub fn order(&self) -> Option<&Order> {
        match self {
            CommandKind::Order(o) | CommandKind::ScriptOrder(o) => Some(o),
            _ => None,
        }
    }
}

/// Maximum UTF-8 byte length of a single mission-text command.
pub const MAX_MISSION_TEXT_BYTES: usize = 4096;

/// What a weapon, special or event aims at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Target {
    None,
    Entity(EntityId),
    Point(Vec3),
}

/// What a player's input makes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Order {
    /// `queue`: append a waypoint instead of replacing the course (Shift).
    /// `mode`: the move mode of ADR 0011 G4 (SIM-76); `None` takes the content's
    /// default (see [`MoveMode::resolve`]). Carried and stored only: no movement
    /// rule reads it yet. Build with [`Order::move_to`] so a later field does not
    /// break the caller.
    Move { units: Vec<EntityId>, to: Vec3, queue: bool, mode: Option<MoveMode> },
    Stop { units: Vec<EntityId> },
    Attack { units: Vec<EntityId>, target: EntityId },
    /// `at`: where to place a station; `None` for a ship from a yard.
    Build { builder: EntityId, what: ContentKey, at: Option<Vec3> },
    Formation { units: Vec<EntityId>, kind: u8 },
    Special { units: Vec<EntityId>, slot: u8, target: Target },
    Cloak { units: Vec<EntityId>, on: bool },
    /// A null node requests automatic target selection for each freighter.
    Mine { units: Vec<EntityId>, node: EntityId },
    /// Set a builder's destination for newly produced mobile units. `None`
    /// clears it; entity positions are resolved when a unit is produced.
    /// Appended: existing postcard Order tags must keep their values.
    Rally { builders: Vec<EntityId>, at: Target },
    /// Set the movement or special-weapon autonomy of craft (SIM-38).
    /// Appended: existing postcard Order tags keep their values (`Rally` is
    /// 8, this is 9).
    Autonomy { units: Vec<EntityId>, kind: AutonomyKind, level: AutonomyLevel },
    /// Mission `Patrol(unit, path)` (SIM-56): fly the points in order, from the
    /// first, and from the last back to the first, until another order. Fewer
    /// than two points is a plain move. Appended tag 10.
    Patrol { units: Vec<EntityId>, points: Vec<Vec3> },
    /// Mission `SearchAndDestroy` (SIM-56): fight the best enemy the craft's
    /// sensors show, roam the map when there is none; never ends. Tag 11.
    SearchAndDestroy { units: Vec<EntityId> },
    /// Mission `Scout` (SIM-56): wander near the starting point to unexplored
    /// ground without firing; never ends. Tag 12.
    Scout { units: Vec<EntityId> },
    /// Mission `AI_Attack(unit)` (SIM-56): attack what the sensors show and
    /// stop when nothing is left. Tag 13.
    AttackAny { units: Vec<EntityId> },
    /// Mission `AI_Attack(unit, point)` (SIM-56): fly to weapon range of the
    /// point firing nothing on the way, then stop. Tag 14.
    AttackPoint { units: Vec<EntityId>, at: Vec3 },
    /// Mission `Goto(.., warp = true)` (SIM-56): a move that asks for warp when
    /// the goal is far. `queue` and `mode` as [`Order::Move`] (a queued one has no group, so no mode). Tag 15.
    MoveWarp { units: Vec<EntityId>, to: Vec3, queue: bool, mode: Option<MoveMode> },
    /// Request yard repair (SIM-40). `Some(yard)` names a facility selected
    /// by the caller; `None` asks the repair runtime to choose a facility.
    /// The runtime owns eligibility, selection and repeat-order policy.
    /// Rejected without changing orders until that runtime is integrated.
    /// Appended tag 16 preserves every preceding Order tag and payload.
    Repair { units: Vec<EntityId>, yard: Option<EntityId> },
    /// Colonize a planet with pod colony ships (SIM-30; mission `Colonize`
    /// needs the ship's special-forces flag): see [`crate::colony`]. Tag 17.
    Colonize { units: Vec<EntityId>, planet: EntityId },
    /// The transporter (SIM-46 P1): each unit beams crew to `target` (a friendly
    /// transfer, a derelict re-crew or capture, or a boarding of an enemy whose
    /// shields are down): see [`crate::combat::boarding`]. `attack` (approach and
    /// fire, then beam: assault ships, Roots) is refused until SIM-46 P3. Tag 18.
    Transport { units: Vec<EntityId>, target: EntityId, attack: bool },
    /// Request station crew recovery from the player's crew pool (SIM-70).
    /// `None` toggles the current state; `Some(on)` sets it explicitly.
    /// Recovery consumes the owning player's live crew pool; see [`crate::recrew`].
    /// Appended tag 19 preserves every preceding Order tag and payload.
    Recrew { units: Vec<EntityId>, on: Option<bool> },
    /// Guard a ward (LUA-39; mission `SetCommandWhat*VO` with GUARD, 23): each
    /// craft keeps station beside `ward`, fights what attacks it and stops when
    /// it is gone: see [`crate::orders`]. A ward that is no live craft, or is
    /// the unit itself, is refused. Tag 20.
    Guard { units: Vec<EntityId>, ward: EntityId },
    /// Decommission (SIM-45): each unit is recycled in place or at a yard and returns part of
    /// its cost and its crew: see [`crate::economy::recycle`]. `Some(yard)` names the yard; `None`
    /// lets the sim choose. Appended tag 21 preserves every preceding Order tag and payload.
    Decommission { units: Vec<EntityId>, yard: Option<EntityId> },
    /// Change the combat alert of owned ships and stations.
    Alert { units: Vec<EntityId>, level: AlertState },
    /// Set a cargo ship's route, load a transfer, or exchange resources at
    /// a trading station. Appended tag 23 preserves the existing orders.
    Trade { units: Vec<EntityId>, action: TradeAction },
    /// Cancel the job currently at this zero-based queue slot, including the head.
    /// The job identity must still match when applied. Appended Order tag 24.
    CancelBuild { builder: EntityId, slot: u32, job: BuildQueueId },
    /// The transporter button pressed while transporting (#1551): the carriers' transport
    /// ends and nothing else about them changes (Armada I: measured). Appended last.
    StopTransport { units: Vec<EntityId> },
    /// Enter a yard repair queue and defer further orders until service ends.
    PriorityRepair { units: Vec<EntityId>, yard: Option<EntityId> },
    /// Fly this pattern when attacking; a ship that has it already drops it.
    AttackMode { units: Vec<EntityId>, mode: AttackMode },
    /// Exchange a batch of metal for dilithium, or vice versa, at a recycler.
    RecycleResources { units: Vec<EntityId>, from: TradeResource },
    /// Armada I: stop current activity and hold fire until given another task. Appended tag 29.
    StandDown { units: Vec<EntityId> },
    /// Communications gift. Each legal selected unit is transferred once.
    GiftUnits { units: Vec<EntityId>, to: PlayerId },
    /// Communications gift. Slots 0–3 are stock and 4 is crew.
    GiftResource { to: PlayerId, slot: u8, amount: Fixed },
    /// Armada I AI attack: approach the point, then engage nearby enemies.
    TacticalAttackPoint { units: Vec<EntityId>, at: Vec3 },
    /// Armada I AI attack on an entity, using the tactical weapon range.
    TacticalAttack { units: Vec<EntityId>, target: EntityId },
    /// Armada I communications: change the issuing seat's view of another seat.
    SetDiplomacy { to: PlayerId, relation: crate::view::Relation },
    /// Armada I communications: allow the issuing seat to share an allied win.
    SetAlliedVictory(bool),
    /// Transfer a named Armada I mission flag between live units.
    TransportHero { source: EntityId, destination: EntityId },
    /// Armada I mission process that pursues a target until its special can fire.
    A1SpecialAttack { caster: EntityId, slot: u8, target: Target },
    /// Place a station with one to three clockwise quarter turns about model up.
    BuildFacing { builder: EntityId, what: ContentKey, at: Vec3, turns: u8 },
    /// The press of a special's button reached these craft too but leaves their weapon in `slot`
    /// as it is (Armada II family): see [`crate::orders`]' `special_press`. Appended tag 39.
    SpecialPressed { units: Vec<EntityId>, slot: u8 },
    /// [`Self::Stop`] for producers that keep their builds: weapons, tasks and course end as with a stop, the build in
    /// work and the queue stay. The palette's stop command of the Armada II family gives it with a
    /// [`Self::CancelBuild`] of the item in work, where a stop would drop the whole queue. Appended tag 40.
    StopKeepingQueue { units: Vec<EntityId> },
    /// A mission script's go command toward an object: to where the object is at any time, at a station until the craft
    /// is there, behind a ship until another order or the ship's loss; see [`crate::orders`]' `follow`. `warp`: as
    /// [`Self::MoveWarp`]. Refused from a player. Appended tag 41.
    Follow { units: Vec<EntityId>, target: EntityId, warp: bool },
    /// A2FORefitYards: fly to the nearest eligible yard and purchase this replacement.
    Refit { source: EntityId, what: ContentKey },
}

/// A manually selected Armada II combat flight pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttackMode {
    FlyBy,
    Circle,
    Cloverleaf,
}

impl AttackMode {
    pub fn from_native(param: i32) -> Option<Self> {
        match param {
            1 => Some(Self::FlyBy),
            10 => Some(Self::Circle),
            11 => Some(Self::Cloverleaf),
            _ => None,
        }
    }
}

impl Order {
    /// A plain move with the content's default move mode. New code builds moves
    /// through this (or sets the mode with [`Order::with_move_mode`]) so that a
    /// field added to `Move` later changes one place.
    pub fn move_to(units: Vec<EntityId>, to: Vec3, queue: bool) -> Order {
        Order::Move { units, to, queue, mode: None }
    }

    /// This order with an explicit move mode; any order but `Move` is returned unchanged.
    pub fn with_move_mode(self, mode: MoveMode) -> Order {
        match self {
            Order::Move { units, to, queue, .. } => Order::Move { units, to, queue, mode: Some(mode) },
            other => other,
        }
    }
}

/// How a group of craft ordered to move travels (ADR 0011 G4; the originals
/// offer both to the player; evidence: read from the executable, static, not
/// measured, TOOL-26). Appended to `Order::Move` by SIM-76; no rule reads it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum MoveMode {
    /// Followers hold their slot relative to the leader for the whole trip.
    Formation,
    /// Followers fly the leader's route shifted by their slot offset, each at its own speed.
    Group,
}

impl MoveMode {
    /// The mode an order takes: its own, else the content's default
    /// (`cfgDEFAULT_TO_FORMATION_MOVE`, `DEFAULT_TO_FORMATION_MOVE` in Armada I,
    /// resolved per profile by `sta_content::GroupRules`; read from data).
    pub fn resolve(order_mode: Option<MoveMode>, rules: &sta_content::GroupRules) -> MoveMode {
        order_mode.unwrap_or(if rules.default_to_formation_move { MoveMode::Formation } else { MoveMode::Group })
    }
}

/// A production job's identity, stable until it is removed or completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildQueueId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeAction {
    Source(EntityId),
    Destination(EntityId),
    Load(TradeResource),
    Buy(TradeResource),
    Sell(TradeResource),
    /// Set the appropriate endpoint from a right-click.
    Auto(EntityId),
    /// Start loading a resource at a specific station (Armada II command 37).
    LoadAt { station: EntityId, resource: TradeResource },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeResource {
    Crew,
    Dilithium,
    Latinum,
    Metal,
}

impl TradeResource {
    /// The resource index in stock Armada II command ODFs.
    pub fn from_native(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Crew),
            2 => Some(Self::Dilithium),
            3 => Some(Self::Latinum),
            4 => Some(Self::Metal),
            _ => None,
        }
    }

    /// The whole number a trade command's button shows for this resource (Armada II family, read from the
    /// executable, static): the exchange rate of dilithium or metal as a percentage, the inverse rate when the
    /// command buys, zero for any other resource. The rate is the station exchange's own (latinum paid out
    /// per unit sold), so the label and the trade agree. INTERIM: the engine reads the user team's exchange
    /// rate; STA64's exchange has one fixed rate for every team, so the label shows that one (not measured).
    pub fn exchange_rate_percent(self, buy: bool) -> i64 {
        if !matches!(self, Self::Dilithium | Self::Metal) {
            return 0;
        }
        let rate = f64::from(crate::economy::trade::SALE_PRICE.to_f32()) / f64::from(crate::economy::trade::LOT.to_f32());
        let shown = if buy { 1.0 / rate } else { rate };
        (shown * 100.0 + 0.5).floor() as i64
    }

    pub fn stock_slot(self) -> Option<u8> {
        match self {
            Self::Crew => None,
            Self::Dilithium => Some(0),
            Self::Latinum => Some(1),
            Self::Metal => Some(2),
        }
    }
}

/// Which autonomy an [`Order::Autonomy`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AutonomyKind {
    Movement,
    SpecialWeapon,
}

/// An autonomy level as the originals have it: 0, 1, 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AutonomyLevel {
    Low,
    Medium,
    High,
}

/// Direct changes to the world: the bench's edits (docs/TESTBENCH.md,
/// "Commands") and missions' world changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Edit {
    Spawn { odf: ContentKey, player: PlayerId, pos: Vec3, heading: (Fixed, Fixed) },
    Kill(EntityId),
    Damage(EntityId, Fixed),
    Heal(EntityId),
    Immortal(EntityId, bool),
    /// Set absolute special energy on a live unit with a defined pool,
    /// clamped to 0..max. Normal regeneration/cloak drain follows that tick.
    /// Requires SCRIPT/BENCH privileges; missing/dead/no-pool targets reject.
    SetEnergy(EntityId, Fixed),
    /// Grant a technology to a player.
    Tech(PlayerId, ContentKey),
    /// Set a player's stock of a resource (by resource id).
    Cargo(PlayerId, u8, Fixed),
    /// Engines on or off.
    Engines(EntityId, bool),
    /// Weapons on or off.
    Weapons(EntityId, bool),
    /// Change an entity's owner.
    Team(EntityId, PlayerId),
    /// Reseed the sim's random sequence.
    Seed(u64),
    /// Something to show or play that changes nothing in the world, except that
    /// the end of a cineractive (`Cineractive { on: false, .. }`) resets every
    /// craft's impulse speed to its definition (LUA-27): the sim
    /// raises [`SimEvent::Present`](crate::event::SimEvent::Present) with it
    /// that tick (see [`crate::present`]).
    Present(crate::present::Presentation),
    /// A subsystem on or off (mission `Disable*` calls). `Engines` and
    /// `Weapons` act like [`Edit::Engines`] / [`Edit::Weapons`]; `Shields` stops
    /// their recharge until enabled again; the shields left stay up, except in the Native profile,
    /// which drops them. `LifeSupport` and `Sensors`
    /// switches are recorded (SIM-55; combat consequences remain incomplete).
    Subsystem(EntityId, Subsystem, bool),
    /// Alert state (mission `SetRedAlert` and friends). Rejected until a
    /// package models alert states.
    Alert(EntityId, AlertState),
    /// Set a craft's impulse speed (`SetImpulseSpeed`), `None` restores the
    /// definition's (`ResetImpulseSpeed`); see `speed_override`. Rejected for
    /// anything but a live craft.
    MaxSpeed(EntityId, Option<Fixed>),
    /// Whether other units may target it (`AllowAsTarget`). Rejected until
    /// targeting applies it.
    Targetable(EntityId, bool),
    /// Whether its owner may decommission it (`SetCanBeDecommissioned`).
    /// Rejected until decommissioning exists.
    Decommissionable(EntityId, bool),
    /// A mission spawn with an opaque caller-owned correlation token. Only
    /// SCRIPT may issue this edit. Success emits ordinary `Spawned` and
    /// `ScriptSpawned { request, id }`; failure uses `Rejected { player, seq }`.
    /// Consumers allocate unique tokens and correlate their command sequence;
    /// the sim does not reserve IDs or deduplicate request tokens.
    /// Appended to preserve every existing postcard Edit tag.
    SpawnRequest { request: u64, odf: ContentKey, player: PlayerId, pos: Vec3, heading: (Fixed, Fixed) },
    /// Set absolute hull at application time without changing shields.
    /// Not below 0, and held at the maximum, but a script's write to a craft or station of the Armada II
    /// family has no upper limit. A unit that cannot die keeps a tenth of its maximum on a script's
    /// write in that family, one point otherwise (`combat/rules.rs`). Zero destroys a mortal target normally. Requires a
    /// live target and SCRIPT/BENCH privileges; ordinary players are rejected.
    /// Appended to preserve every existing postcard Edit tag.
    Hull(EntityId, Fixed),
    /// Only changes the saved flag; projection occurs on position updates.
    /// Requires a live represented actor with usable bounds and SCRIPT/BENCH.
    /// Appended tag 20 preserves every previous payload and tag.
    ForceOntoMap { id: EntityId, enabled: bool },
    /// Global target identity, independent of ownership. SCRIPT/BENCH only.
    /// Appended tag 21 preserves all older edit tags.
    PerceivedTeam(EntityId, PlayerId),
    /// Mission `SetShieldPercent` / `Entity.shields` (SIM-55): every shield
    /// pool of a live craft or station to this fraction of its maximum,
    /// clamped to 0..1. SCRIPT/BENCH only. Appended tag 22.
    ShieldPercent(EntityId, Fixed),
    /// Mission `SetMaxShields` (SIM-55): the maximum, and every pool with it,
    /// to this value (negative reads as 0). SCRIPT/BENCH only. Appended tag 23.
    MaxShields(EntityId, Fixed),
    /// Mission `Damage<Subsystem>` (SIM-55): add this many points of damage to
    /// one subsystem, clamped to 0..its hit points (negative repairs). Rejected
    /// for a unit whose ODF has no hit points for it. SCRIPT/BENCH only.
    /// Appended tag 24.
    SubsystemDamage(EntityId, Subsystem, Fixed),
    /// Mission `Player.maxOfficers` (SIM-54): the player's officer limit,
    /// floored at 0 and capped at 1e9. Rejected for a seat with no initialized
    /// officer limit. SCRIPT/BENCH only. Appended tag 25.
    MaxOfficers(PlayerId, Fixed),
    /// Mission `SetCrew` / `Entity.crew` (SIM-54): a craft's or station's
    /// current crew, negative read as 0 and clamped to the unit's own current
    /// maximum crew (read from the executable, static; it is
    /// not clamped to the global `MAX_CREW`). Where the casualty model runs
    /// (the unit's features have `crew_loss_on_hit`) the derelict check of
    /// SIM-39 follows: crew under 1 latches the unit derelict and a later edit
    /// to 1 or more clears it by the next tick. Without that feature the edit
    /// never latches. Rejected for a unit with no crew pool.
    /// SCRIPT/BENCH only. Appended tag 26.
    UnitCrew(EntityId, Fixed),
    /// Mission `resources.crew` (SIM-54): the player's crew stock, floored at 0
    /// and capped at 1e9 (not clamped to the team capacity, which a stock may
    /// exceed). Rejected for a seat with no initialized stock. SCRIPT/BENCH
    /// only. Appended tag 27.
    TeamCrew(PlayerId, Fixed),
    /// Mission `SetPosition` (SIM-57): move a unit to this point at once with
    /// its speed zeroed; heading, turn rate, target and queued waypoints are
    /// kept. A unit whose ForceOntoMap flag is set is then confined by the map
    /// rule (the position update of `boundary`); there is no solid-contact
    /// recovery, as in the original. Rejected for a dying unit and for one under
    /// construction (STA64 policy, not measured). SCRIPT/BENCH only. Appended
    /// tag 28.
    Position(EntityId, Vec3),
    /// Mission `PointAt` / Roots `Entity.forward =` (SIM-57): face this
    /// direction at once (x, z of a horizontal direction; the sim normalises
    /// it; a zero direction or a dying unit is rejected). Speed, turn rate and
    /// orders are kept. SCRIPT/BENCH only. Appended tag 29.
    Heading(EntityId, (Fixed, Fixed)),
    /// Mission `SetAngularVelocity` / Roots `Entity.omega =` (SIM-57): the
    /// yaw turn rate in radians per second, positive from +X toward +Z,
    /// clamped to +-[`MAX_SCRIPT_OMEGA`]. Stored only for a craft with its
    /// engines off, which then turns without decay; for any other live unit
    /// the edit is accepted and changes nothing (a craft under its own
    /// steering has the value overwritten within a tick in the original).
    /// A dying unit is rejected. SCRIPT/BENCH only. Appended tag 30.
    AngularVelocity(EntityId, Fixed),
    /// Mission `AllowAsTarget(object, team, allowed)` (SIM-58): seat `player`'s
    /// craft may (not) pick the unit on their own; explicit attack orders are
    /// unaffected. Beside [`Edit::Targetable`], which stays. SCRIPT/BENCH only.
    /// Appended tag 31.
    AllowAsTarget { id: EntityId, player: PlayerId, allowed: bool },
    /// Mission `CraftCanRepair` (SIM-58): false stops shield regeneration.
    /// Craft; stations too in the Armada II family. Appended tag 32.
    CraftCanRepair(EntityId, bool),
    /// Mission `ButItCanBeDerelicted` (SIM-58): a craft that cannot die may become derelict, and
    /// its engines take damage. Craft; stations too in the Armada II family. Appended tag 33.
    DerelictAllowed(EntityId, bool),
    /// Mission `CraftCanRecrew` (SIM-58): false keeps the craft from taking on crew.
    /// Craft only. Appended tag 34.
    CanRecrew(EntityId, bool),
    /// Mission `HideObject` (SIM-58): the hidden flag (drawing only in the
    /// original). Appended tag 35.
    Hidden(EntityId, bool),
    /// Mission `SetName` (SIM-58): a craft's display name, at most
    /// [`crate::switches::MAX_NAME_BYTES`] bytes; empty clears. Appended tag 36.
    Name(EntityId, String),
    /// Mission `SetSpecialForcesFlag` (SIM-58): the flag the original's script
    /// order gate, assist and AI planner read. Craft; stations too, but not in the Native profile. Appended tag 37.
    SpecialForces(EntityId, bool),
    /// Roots `Entity.maxHull =` (SIM-54): this unit's maximum hull. A negative
    /// value is accepted and ignored (the original keeps the old maximum);
    /// zero (kept as the least positive maximum, so the unit stays hittable) and large values are accepted, capped at 1e9. The
    /// current hull is not rescaled or clamped, so it may exceed the maximum
    /// (read from the executable, static). Dying units and non-units are
    /// rejected. SCRIPT/BENCH only. Appended tag 38.
    MaxHull(EntityId, Fixed),
    /// Roots `Entity.maxCrew =` (SIM-54): this unit's maximum crew, floored at
    /// 0 and capped at 1e9; the current crew is clamped down to it and never
    /// raised. Rejected for a unit with no crew pool. SCRIPT/BENCH only.
    /// Appended tag 39.
    MaxCrew(EntityId, Fixed),
    /// Roots `Entity.hullValue =` (SIM-54; A2 `SetCurrentHealth` and Roots `Entity.hull =` still send
    /// [`Edit::Hull`]): the unit's
    /// current hull in points, with no upper clamp (it may exceed the maximum).
    /// A unit that cannot die keeps a tenth of its maximum in the Armada II family and ignores a lower
    /// value elsewhere; zero or less leaves the least
    /// positive hull (the original does not destroy at 0, the next hit does).
    /// Rejected for a dying unit. SCRIPT/BENCH only. Appended tag 40.
    HullValue(EntityId, Fixed),
    /// Roots `Entity.maxShields =` (SIM-54): only the maximum, floored at 0 and
    /// capped at 1e9; the current shield pools are not touched (Roots writes
    /// the field raw; A2 `SetMaxShields` is [`Edit::MaxShields`], which sets
    /// both). SCRIPT/BENCH only. Appended tag 41.
    MaxShieldsKeep(EntityId, Fixed),
    /// A2 `SetRace` / Roots `Entity.race =` (SIM-54): this unit's race (the
    /// unit only; team, tech tree and AI are unchanged). The name must be a
    /// race some unit definition carries, matched case-insensitively and stored as the content spells it; anything
    /// else is rejected. SCRIPT/BENCH only. Appended tag 42.
    UnitRace(EntityId, String),
    /// Roots `Player.race =` (SIM-54): the seat's race, with the same name
    /// rule as [`Edit::UnitRace`]; rejected for a seat the sim does not have.
    /// The sim keeps and shows it; no rule reads it yet. SCRIPT/BENCH only.
    /// Appended tag 43.
    PlayerRace(PlayerId, String),
    /// A scripted edit of a team's pool (SIM-54), with the rule of the call that
    /// sent it: crew stock add or set (`AddCrew` / `SetTeamCrew` of A2 and A1,
    /// clamped to the team's crew capacity, no floor), the raw capacity write
    /// of Roots `Player.maxCrew`, and A1 `AddOfficers` / `SetOfficers`
    /// (clamped to the officer cap). Rejected for a seat the sim does not
    /// have, for a capacity-clamped edit when the content has no crew rules,
    /// and for an officer edit on a seat with no officer limit. SCRIPT/BENCH
    /// only. Appended tag 44.
    TeamPool(PlayerId, TeamOp, Fixed),
    /// Mission `SetRelation(a, b, r)` / Roots `Player:setRelation` (SIM-63):
    /// seat `from`'s own view of seat `to` becomes `relation` (directional:
    /// the reverse view is untouched). Both must be configured, distinct
    /// seats; anything else is rejected. Takes effect on the next tick: units
    /// stop or start engaging, shared vision follows mutual Ally. Setting the
    /// default (same team Ally, other team Enemy) removes the override. Wire
    /// bounds: seats are bytes and `Relation` has three variants (Ally,
    /// Neutral, Enemy); a variant index above 2 fails to decode. SCRIPT/BENCH
    /// only. Appended tag 45.
    SetRelation { from: PlayerId, to: PlayerId, relation: crate::view::Relation },
    /// Mission `SetPlanetCivPop` (SIM-30): a Producer planet's population in
    /// people, kept as given within +-1e9 (growth cuts a value above the
    /// planet's cap on the next tick; a value of 0 or less neutralizes an
    /// owned planet). Creates the planet's population row. Rejected for any
    /// other target (STA64 policy; the original has no type check).
    /// SCRIPT/BENCH only. Appended tag 46.
    PlanetPopulation(EntityId, Fixed),
    /// Armada I `SetWarpSpeed` / `ResetWarpSpeed` (LUA-31): a live craft's
    /// absolute warp speed in units per second, kept between 0 and
    /// [`crate::warp_override::MAX_WARP`]; `None` restores the definition's.
    /// Saved per unit. The end of a cineractive resets every craft's. Rejected
    /// for anything but a live craft. SCRIPT/BENCH only. Appended tag 47.
    WarpSpeed(EntityId, Option<Fixed>),
    /// A mission-wide switch (LUA-41): `AllowWarp`, `CollisionPrevention`,
    /// `PathPlanning` (writes the override of the cfg key) or
    /// `ObstacleAvoidance` (stored, no effect in Armada II). Global: no team,
    /// no unit. Always accepted. SCRIPT/BENCH only. Appended tag 48.
    MissionSwitch(MissionSwitch, bool),
    /// Armada I wormhole links (#1480): `LinkWormHoles`, `SetWormholeTeam`,
    /// `EnableWormholeTravel`. `Link` and `Team` require a live game gate. `Travel` is
    /// stored for any team under every profile, as the original writes the
    /// team's switch unchecked. SCRIPT/BENCH only. Appended tag 49.
    Wormhole(WormholeEdit),
    /// A nebula the map placed, moved or removed by a mission (#1485; rules in
    /// `regions::state`). Rejected for an index that is no nebula of the map
    /// and for a removed one. SCRIPT/BENCH only. Appended tag 50.
    Region(RegionEdit),
    /// A script's removal call (`RemoveObject`, `ReplaceObject`, `RemoveAllObjects`,
    /// `RemoveAllCraft`, `Entity.remove`; #1433): the unit leaves at once, as [`Edit::Kill`] does,
    /// but its `Destroyed` carries [`Removal::Removed`](crate::Removal::Removed), not an explosion
    /// (the original expires it; read from the executable, static). SCRIPT/BENCH only. Appended tag 51.
    Remove(EntityId),
    /// Armada I `PauseSimulation` (`true`) and `UnpauseSimulation`: the world stands still while
    /// the mission goes on (rules in `script_pause`). Always accepted. SCRIPT/BENCH only.
    /// Appended tag 52.
    ScriptPause(bool),
    /// Set the Fleet Operations cease-fire end on the game clock. SCRIPT/BENCH only.
    FleetCeaseFire(Tick),
    /// Armada I and II mission cleanup of all live objects except the directional light.
    RemoveAllObjects,
    /// Armada I and II mission cleanup of craft, with optional starbases. Armada II neutralizes producer planets.
    RemoveAllCraft { include_starbases: bool, owner: Option<PlayerId> },
    /// Fill a cargo ship to capacity at the direction of an Armada II mission.
    LoadTradeCargo(EntityId, TradeResource),
    /// An Armada I script hits a specific subsystem, or the critical location, through shields.
    A1Destroy { id: EntityId, system: Option<Subsystem> },
    /// Armada II's campaign cargo trade panel, cleared when no destination is supplied.
    ShowTradesTo(Option<PlayerId>),
    /// Replace a stock Armada I object and return the new ID via a script spawn receipt.
    A1ReplaceRequest { request: u64, old: EntityId, odf: ContentKey },
    /// Set whether a labelled stock Armada I map light contributes to lighting.
    A1MapLight { label: String, enabled: bool },
    /// Change when a stock team's craft may automatically fire specials.
    SpecialWeaponPolicy(PlayerId, SpecialWeaponPolicy),
    /// Create, restrict or move an Armada I mission flag.
    A1HeroFlag(crate::a1_hero_flags::Edit),
    /// A mission's immediate cloak: the unit's cloaking device goes straight to fully cloaked,
    /// with none of an engage's cost, timer, sound, voice or alert (rules in
    /// [`crate::specials`], `immediate_cloak`). Rejected for a unit without a cloaking device.
    /// SCRIPT/BENCH only. Appended tag 63.
    ImmediateCloak(EntityId),
    /// A mission's change to a producer's build queue (the Roots loader's `BuildQueue`), with the
    /// rules in [`crate::production`] (`script`). Rejected for an entity with nothing to change.
    /// SCRIPT/BENCH only. Appended tag 64.
    BuildQueue(EntityId, BuildQueueEdit),
    /// A mission's `buildFreighter` on a mining or trading station (the Roots loader): its free
    /// freighter, made at once ([`crate::production`], `script`); `ScriptSpawned` names it.
    /// Rejected for another class or one without a `freighterName` unit. SCRIPT only. Appended
    /// tag 65.
    BuildFreighter { request: u64, station: EntityId },
    /// A mission's write of a repair ship's `repairTarget` (the Roots loader): one update's beam
    /// work on that craft, without the order's checks ([`crate::repair`], `ship`). Rejected
    /// unless both are live and the first is a repair ship. SCRIPT/BENCH only. Appended tag 66.
    RepairTarget(EntityId, EntityId),
    /// The movement groups these craft are in move as a mission script fleet's (B1b): their
    /// followers leave warp each by its own distance to its own end point instead of being held
    /// to the leader's pace (Armada II's fleet move, read from the executable, static). Sent by
    /// the mission host right after a fleet's group move; groups a player makes keep ADR 0011
    /// G7. False when none of the craft is in a group. SCRIPT/BENCH only. Appended tag 67.
    ScriptFleet { units: Vec<EntityId> },
    /// A mission's write of a unit's maximum special energy (the Roots loader's `maxSpecialEnergy`,
    /// and its `specialEnergyValue` setter, which writes the maximum): kept within 0..1e9 and
    /// written raw; the refill and the energy edits clamp to it ([`crate::specials`]). Rejected
    /// for a unit with no special energy pool or one that is dying. SCRIPT/BENCH only. Appended
    /// tag 68.
    MaxSpecialEnergy(EntityId, Fixed),
    /// A mission's write of what is left of one resource in a resource node (the Roots loader's
    /// `resources`), by stock slot (dilithium 0, latinum 1, metal 2, biomatter 3), kept within
    /// 0..1e9 ([`crate::economy`]). Rejected for anything but a live resource node and a slot
    /// outside the stock. SCRIPT/BENCH only. Appended tag 69.
    NodeAmount(EntityId, u8, Fixed),
    /// A mission's write of a colony ship's order counter (the Roots loader's `Colony`), with the
    /// rules in [`crate::colony`]. Rejected for a ship with no colonize order. SCRIPT/BENCH only.
    /// Appended tag 70.
    ColonyShip(EntityId, ColonyCounter, Fixed),
    /// A mission's write of a mining freighter's hold (the Roots loader's `Freighter.amount` and
    /// `Freighter.resource`, written raw): the amount aboard (kept within 0..1e9) or the stock
    /// slot it counts as (dilithium 0 to biomatter 3), whatever the freighter's capacity
    /// ([`crate::economy`]). A freighter with no mining job gets an idle one holding it. Rejected
    /// for anything but a live mining freighter and a slot outside the stock. SCRIPT/BENCH only.
    /// Appended tag 71.
    FreighterHold(EntityId, FreighterHold),
    /// A mission's write of a resource node's "never depletes" flag (the Roots loader's
    /// `ResourceInterface.infinite`), in place of its data's `infinite` ([`crate::economy`]).
    /// Rejected for anything but a live resource node. SCRIPT/BENCH only. Appended tag 72.
    NodeInfinite(EntityId, bool),
    /// A mission's write of the seconds left of an ion storm's hold or a utritium ball's life
    /// (the Roots loader's `timeLeft`), as [`crate::specials`] keeps them. Rejected for anything
    /// but a live storm or ball a special weapon made, and for a storm that is already
    /// shrinking. SCRIPT/BENCH only. Appended tag 73.
    FieldTimeLeft(EntityId, Fixed),
    /// A mission's write of an orbital station's bearing round its planet, radians (the Roots
    /// loader's `PlanetMiningBase.orbitalOmega`): the station moves to that bearing on its
    /// orbit ([`crate::production`], `orbit`). Rejected for anything but a live orbital station
    /// on a planet's orbit. SCRIPT/BENCH only. Appended tag 74.
    OrbitBearing(EntityId, Fixed),
    /// A mission's write of an engine field of one object (the Roots loader's
    /// `Wormhole.name`, `PlanetMiningBase.numberOfHoldingBeams` and `Nebula.allowConstruction`),
    /// kept, saved and read back ([`crate::mission_objects`]). Rejected for a unit of another
    /// class and for anything gone or dying. SCRIPT/BENCH only. Appended tag 75.
    ScriptObject(EntityId, ScriptObjectWrite),
    /// `entity:replace(odf)` and the Armada II `ReplaceObject` on the Fleet Operations hook profiles
    /// (Fleet Operations 3.x, Evolution and Roots; read from the hooks and the executable, static):
    /// `odf` is built in `old`'s place, with its owner, its race and its label, and a replacement
    /// link from `old` ([`SimEvent::Replaced`] without selection, so every handle and hook of the
    /// old unit follows it); `old` goes silently. Nothing of its stats, group or orders carries
    /// over. The new id comes back in a [`SimEvent::ScriptSpawned`] receipt. Rejected on other
    /// profiles, for a dying or gone unit and an `odf` that is no unit. SCRIPT only. Appended
    /// tag 76.
    ///
    /// [`SimEvent::Replaced`]: crate::SimEvent::Replaced
    /// [`SimEvent::ScriptSpawned`]: crate::SimEvent::ScriptSpawned
    ScriptReplace { request: u64, old: EntityId, odf: ContentKey },
    /// A craft system's raw fields the Roots loader writes (`craft.systems.*`, read from the loader
    /// source and the executable, static): the online and permanent-disable flags and the
    /// system's maximum for this craft ([`crate::craft_systems`]). Rejected for anything but a
    /// live craft or station. SCRIPT/BENCH only. Appended tag 77.
    CraftSystem(EntityId, Subsystem, SystemField),
    /// `entity.scale = v` (the Roots loader; read from the loader source and the executable, static):
    /// the unit's draw scale, which only drawing reads ([`crate::script_draw`]). Rejected for anything
    /// gone or dying. SCRIPT/BENCH only. Appended tag 78.
    EntityScale(EntityId, [Fixed; 3]),
    /// `player.color = c` (the Roots loader; read from the loader source): the seat's team and minimap
    /// colour, unclamped, which clients draw its hulls, marks and minimap blips in
    /// ([`crate::script_draw`]). Rejected for a seat the match does not have. SCRIPT/BENCH only.
    /// Appended tag 79.
    SeatColour(PlayerId, [Fixed; 3]),
    /// `entity.invincible = b` (the Roots loader): the engine's per-object invincible flag, which
    /// blocks every damage and any hull decrease but not a destroy call
    /// ([`crate::specials::Specials::invincible`]); not `CraftCannotDie` ([`Edit::Immortal`]).
    /// Rejected for anything gone or dying. SCRIPT/BENCH only. Appended tag 80.
    Invincible(EntityId, bool),
    /// A mission script's write of a seat's AI-team flag ([`crate::ai_team`]): `SetIsAITeam`
    /// (`lobby` false; lasts only on a seat the setup gives no computer, or one a script made
    /// human) or the Roots loader's `Player.isAI = b` (`lobby` true; a computer seat of the setup
    /// only, its lobby kind follows). Rejected outside the Armada II family and for a seat the
    /// match does not have. SCRIPT/BENCH only. Appended tag 81.
    AiTeam { seat: PlayerId, ai: bool, lobby: bool },
    /// `entity:addWeapon(name)` (the Roots loader; read from the loader source and the executable,
    /// static): the craft carries the weapon class beside its own weapons from now on, up to its class's
    /// `maxExtraWeapons` ([`crate::specials`]). Rejected outside the Fleet Operations hook profiles, for
    /// anything gone or dying and for a key that is no weapon. SCRIPT/BENCH only. Appended tag 82.
    AddWeapon(EntityId, ContentKey),
    /// Mission `SetAngularVelocity`: the pitch, yaw and roll rate of a craft in radians per second
    /// (nose up, from +X toward +Z, right wing up), each clamped to +-[`MAX_SCRIPT_OMEGA`]. Stored
    /// only for a craft that is not under power (engines off, or a derelict), which then turns
    /// without decay ([`crate::kinematics::tumble`]); accepted and without effect for any other
    /// unit. SCRIPT/BENCH only. Appended tag 83.
    Spin(EntityId, [Fixed; 3]),
}

/// What an [`Edit::CraftSystem`] writes (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemField {
    /// Online (`active`): offline, it comes back on at the next step unless held
    /// ([`crate::craft_systems`]).
    Active(bool),
    /// `permanentDisable`: keeps an offline system off; alone it takes nothing offline.
    PermanentDisable(bool),
    /// `maxHitpoints`: the maximum the system's health and its return to service compare with,
    /// for this craft (whole points, raw).
    MaxHitpoints(i32),
}

/// What an [`Edit::ScriptObject`] writes (appended variants only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptObjectWrite {
    /// A wormhole's display name, bytes as the script gave them; the sim keeps what the engine's
    /// buffer keeps.
    GateName(Vec<u8>),
    /// An orbital station's holding beam count; later beams add to and leave it.
    HoldingBeams(i64),
    /// A nebula's building switch.
    AllowConstruction(bool),
    /// A resource node's crew, or its officers.
    NodeStaff { officers: bool, amount: Fixed },
}

/// Which counter an [`Edit::ColonyShip`] writes (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColonyCounter {
    /// The colonists still aboard (`colonists`).
    Colonists,
    /// The colonists aboard when the order began (`initialColonists`).
    InitialColonists,
    /// The planet's population when the order began (`initialPopulation`).
    InitialPopulation,
}

/// What an [`Edit::FreighterHold`] writes (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FreighterHold {
    /// The amount aboard.
    Amount(Fixed),
    /// The stock slot the hold counts as.
    Resource(u8),
}

/// What an [`Edit::BuildQueue`] does (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildQueueEdit {
    /// Append an item while the queue is under its cap: no other check of a player's order, and
    /// no charge before the item starts.
    Push(ContentKey),
    /// Take the first entry off the list, refunding nothing.
    Pop,
    /// Empty the list, refunding nothing.
    Clear,
    /// Cancel the entry at this 0-based index as the player's cancel does.
    Remove(u32),
    /// Finish the build in progress at the next tick.
    Complete,
}

/// Mission-controlled automatic special weapon rules, per seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialWeaponPolicy {
    Interval(Fixed),
    AllowMultiple(bool),
}

/// What an [`Edit::Region`] does to the map region it names by its index in
/// `MapDef::regions` (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionEdit {
    /// `RemoveObject`: drawing gone, effect withdrawn at its drawn position.
    Remove(u32),
    /// `SetPosition`: the drawing moves; the effect stays.
    Move(u32, Vec3),
}

/// What an [`Edit::Wormhole`] does (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WormholeEdit {
    /// `LinkWormHoles(a, b)`: `a` and `b` name each other.
    Link(EntityId, EntityId),
    /// `SetWormholeTeam(gate, team)`; `None` for -1 (any team).
    Team(EntityId, Option<PlayerId>),
    /// `EnableWormholeTravel(team, on)`.
    Travel(PlayerId, bool),
    /// Armada II `SetWormholeDeleteOnTransport(gate, on)`.
    DeleteOnTransport(EntityId, bool),
    /// Armada II `SetWormholeExpireOnClose(gate)`.
    ExpireOnClose(EntityId),
    /// Armada II `StuffIntoWormhole(gate, craft)`.
    Stuff(EntityId, EntityId),
}

/// Which switch an [`Edit::MissionSwitch`] sets (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionSwitch {
    AllowWarp,
    CollisionPrevention,
    ObstacleAvoidance,
    PathPlanning,
    FerengiTrade,
    FerengiSteal,
}

/// Which team-pool rule an [`Edit::TeamPool`] applies (appended variants only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TeamOp {
    /// A2 `AddCrew(team, x)`: over capacity a positive add is dropped and a
    /// negative one applied, otherwise the sum clamped to capacity.
    CrewAddA2,
    /// A2 `SetTeamCrew(team, v)`: `AddCrew(v - pool)`.
    CrewSetA2,
    /// A1 `AddCrew`: `min(pool + x, capacity)`.
    CrewAddA1,
    /// A1 `SetTeamCrew`: `min(v, capacity)`.
    CrewSetA1,
    /// Roots `Player.maxCrew = v`: the capacity becomes `v` (raw, unclamped);
    /// later capacity changes shift it by their delta.
    CapacityRaw,
    /// A1 `AddOfficers`: the officer count becomes `min(count + trunc(x), cap)`.
    OfficersAddA1,
    /// A1 `SetOfficers`: the officer count becomes `min(trunc(v), cap)`.
    OfficersSetA1,
    /// Add a nonnegative amount to resource stock when this command applies.
    ResourceAdd(u8),
    /// Armada I mission map's maximum dilithium for this team.
    DilithiumCapacityA1,
    /// Armada I `SetDilithium`: write the requested amount up to the team maximum.
    DilithiumSetA1,
    /// Armada I `AddDilithium`: apply a signed delta up to the team maximum.
    DilithiumAddA1,
}

/// The largest turn rate (radians per second) a script may set.
pub const MAX_SCRIPT_OMEGA: i32 = 100;

/// A unit system a mission can switch on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum Subsystem {
    Engines,
    Weapons,
    Shields,
    LifeSupport,
    Sensors,
}

/// Armada's alert states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum AlertState {
    Green,
    Yellow,
    Red,
}

/// Where commands wait between being issued and being applied. Local play
/// uses [`LocalRouter`]; lockstep (`sta_net`) holds a turn until every peer's
/// commands for it have arrived.
pub trait CommandRouter: Send {
    fn submit(&mut self, cmd: Command);
    /// The commands to apply on `tick`, sorted by `(player, seq)`; `None`
    /// when they are not all here yet and the sim must stall.
    fn take_ready(&mut self, tick: Tick) -> Option<Vec<Command>>;
}

/// Single player: everything submitted lands on the next tick; never stalls.
#[derive(Debug, Clone, Default)]
pub struct LocalRouter {
    pending: Vec<Command>,
}

impl LocalRouter {
    pub fn new() -> LocalRouter {
        LocalRouter::default()
    }
}

impl CommandRouter for LocalRouter {
    fn submit(&mut self, cmd: Command) {
        self.pending.push(cmd);
    }

    fn take_ready(&mut self, _tick: Tick) -> Option<Vec<Command>> {
        let mut batch = std::mem::take(&mut self.pending);
        // Stable: equal keys (a bug in the sender) keep submission order.
        batch.sort_by_key(Command::sort_key);
        Some(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trade_label_is_the_exchange_rate_of_dilithium_or_metal_and_zero_for_the_rest() {
        assert_eq!(TradeResource::Dilithium.exchange_rate_percent(false), 70);
        assert_eq!(TradeResource::Metal.exchange_rate_percent(false), 70);
        assert_eq!(TradeResource::Dilithium.exchange_rate_percent(true), 143);
        assert_eq!(TradeResource::Metal.exchange_rate_percent(true), 143);
        for other in [TradeResource::Crew, TradeResource::Latinum] {
            assert_eq!((other.exchange_rate_percent(false), other.exchange_rate_percent(true)), (0, 0));
        }
    }

    fn stop(player: u8, seq: u32) -> Command {
        Command { player: PlayerId(player), seq, kind: CommandKind::Order(Order::Stop { units: vec![EntityId(1)] }) }
    }

    #[test]
    fn local_router_delivers_next_tick_in_player_seq_order() {
        let mut r = LocalRouter::new();
        assert_eq!(r.take_ready(0), Some(vec![]));
        r.submit(stop(1, 0));
        r.submit(stop(0, 2));
        r.submit(stop(255, 0));
        r.submit(stop(0, 1));
        r.submit(stop(254, 7));
        let got: Vec<_> = r.take_ready(1).unwrap().iter().map(Command::sort_key).collect();
        let want = [(0, 1), (0, 2), (1, 0), (254, 7), (255, 0)].map(|(p, s)| (PlayerId(p), s));
        assert_eq!(got, want);
        // Delivered once: the next tick is empty.
        assert_eq!(r.take_ready(2), Some(vec![]));
    }

    #[test]
    fn commands_round_trip_through_postcard() {
        let c = Command {
            player: PlayerId(3),
            seq: 9,
            kind: CommandKind::Order(Order::Move { units: vec![EntityId(4), EntityId(5)], to: Vec3::from_f32([1.5, 0.0, -2.0]), queue: true, mode: None }),
        };
        let bytes = postcard::to_allocvec(&c).unwrap();
        assert_eq!(postcard::from_bytes::<Command>(&bytes).unwrap(), c);
    }

    #[test]
    fn hull_appends_a_tag_without_renumbering_existing_edits() {
        let id = EntityId(1);
        let odf = ContentKey(7);
        let player = PlayerId(0);
        let heading = (Fixed::ZERO, Fixed::ONE);
        let edits = [
            Edit::Spawn { odf, player, pos: Vec3::ZERO, heading },
            Edit::Kill(id),
            Edit::Damage(id, Fixed::ONE),
            Edit::Heal(id),
            Edit::Immortal(id, true),
            Edit::SetEnergy(id, Fixed::ONE),
            Edit::Tech(player, odf),
            Edit::Cargo(player, 0, Fixed::ONE),
            Edit::Engines(id, true),
            Edit::Weapons(id, true),
            Edit::Team(id, player),
            Edit::Seed(1),
            Edit::Present(crate::present::Presentation::Cineractive { on: false, skippable: false }),
            Edit::Subsystem(id, Subsystem::Engines, true),
            Edit::Alert(id, AlertState::Green),
            Edit::MaxSpeed(id, None),
            Edit::Targetable(id, true),
            Edit::Decommissionable(id, true),
            Edit::SpawnRequest { request: 1, odf, player, pos: Vec3::ZERO, heading },
        ];
        for (tag, edit) in edits.iter().enumerate() {
            let bytes = postcard::to_allocvec(edit).unwrap();
            assert_eq!(bytes[0], tag as u8, "legacy edit {edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), *edit);
        }
        assert_eq!(postcard::to_allocvec(&Edit::Hull(id, Fixed::ZERO)).unwrap(), [19, 1, 0]);
        for hull in [Fixed::from_bits(i64::MIN), Fixed::ZERO, Fixed::ONE, Fixed::from_bits(i64::MAX)] {
            let c = Command { player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Edit(Edit::Hull(id, hull)) };
            let bytes = postcard::to_allocvec(&c).unwrap();
            assert_eq!(postcard::from_bytes::<Command>(&bytes).unwrap(), c);
        }
    }

    #[test]
    fn shield_subsystem_and_personnel_edits_append_tags_22_to_27() {
        let id = EntityId(1);
        let edits = [
            (22, Edit::ShieldPercent(id, Fixed::ONE)),
            (23, Edit::MaxShields(id, Fixed::ONE)),
            (24, Edit::SubsystemDamage(id, Subsystem::Sensors, Fixed::ONE)),
            (25, Edit::MaxOfficers(PlayerId(0), Fixed::ONE)),
            (26, Edit::UnitCrew(id, Fixed::ONE)),
            (27, Edit::TeamCrew(PlayerId(0), Fixed::ONE)),
        ];
        for (tag, edit) in edits {
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], tag, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn placement_and_facing_edits_append_tags_28_to_30() {
        let id = EntityId(1);
        let edits = [
            (28, Edit::Position(id, Vec3::from_f32([1.0, 2.0, -3.0]))),
            (29, Edit::Heading(id, (Fixed::ONE, Fixed::ZERO))),
            (30, Edit::AngularVelocity(id, Fixed::ONE)),
        ];
        for (tag, edit) in edits {
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], tag, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn team_pool_edit_appends_tag_44() {
        for op in [TeamOp::CrewAddA2, TeamOp::CrewSetA2, TeamOp::CrewAddA1, TeamOp::CrewSetA1, TeamOp::CapacityRaw, TeamOp::OfficersAddA1, TeamOp::OfficersSetA1] {
            let edit = Edit::TeamPool(PlayerId(1), op, Fixed::ONE);
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], 44, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
        let op = TeamOp::ResourceAdd(2);
        assert_eq!(postcard::to_allocvec(&op).unwrap(), [7, 2]);
        assert_eq!(postcard::from_bytes::<TeamOp>(&[7, 2]).unwrap(), op);
        for (tag, op) in [(8, TeamOp::DilithiumCapacityA1), (9, TeamOp::DilithiumSetA1), (10, TeamOp::DilithiumAddA1)] {
            assert_eq!(postcard::to_allocvec(&op).unwrap(), [tag]);
            assert_eq!(postcard::from_bytes::<TeamOp>(&[tag]).unwrap(), op);
        }
    }

    #[test]
    fn set_relation_appends_tag_45_and_bounds_the_relation() {
        let e = Edit::SetRelation { from: PlayerId(1), to: PlayerId(2), relation: crate::view::Relation::Ally };
        let bytes = postcard::to_allocvec(&e).unwrap();
        assert_eq!(bytes, [45, 1, 2, 0]);
        assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), e);
        // Neutral and Enemy are 1 and 2; nothing above decodes.
        assert!(postcard::from_bytes::<Edit>(&[45, 1, 2, 3]).is_err());
        assert!(postcard::from_bytes::<Edit>(&[45, 1, 2]).is_err());
    }

    #[test]
    fn attribute_edits_append_tags_38_to_43() {
        let id = EntityId(1);
        let edits = [
            (38, Edit::MaxHull(id, Fixed::ONE)),
            (39, Edit::MaxCrew(id, Fixed::ONE)),
            (40, Edit::HullValue(id, Fixed::ONE)),
            (41, Edit::MaxShieldsKeep(id, Fixed::ONE)),
            (42, Edit::UnitRace(id, "x".into())),
            (43, Edit::PlayerRace(PlayerId(0), "x".into())),
        ];
        for (tag, edit) in edits {
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], tag, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn warp_speed_edit_appends_tag_47() {
        for to in [None, Some(Fixed::from_int(30))] {
            let edit = Edit::WarpSpeed(EntityId(1), to);
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], 47, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
        assert_eq!(postcard::to_allocvec(&Edit::WarpSpeed(EntityId(1), None)).unwrap(), [47, 1, 0]);
    }

    #[test]
    fn mission_switch_edit_appends_tag_48() {
        for (i, which) in [
            MissionSwitch::AllowWarp,
            MissionSwitch::CollisionPrevention,
            MissionSwitch::ObstacleAvoidance,
            MissionSwitch::PathPlanning,
            MissionSwitch::FerengiTrade,
            MissionSwitch::FerengiSteal,
        ].into_iter().enumerate() {
            let edit = Edit::MissionSwitch(which, true);
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes, [48, i as u8, 1], "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
        assert!(postcard::from_bytes::<Edit>(&[48, 6, 1]).is_err(), "unknown switch");
    }

    #[test]
    fn wormhole_edit_appends_tag_49() {
        let edits = [
            (Edit::Wormhole(WormholeEdit::Link(EntityId(1), EntityId(2))), vec![49, 0, 1, 2]),
            (Edit::Wormhole(WormholeEdit::Team(EntityId(1), None)), vec![49, 1, 1, 0]),
            (Edit::Wormhole(WormholeEdit::Team(EntityId(1), Some(PlayerId(2)))), vec![49, 1, 1, 1, 2]),
            (Edit::Wormhole(WormholeEdit::Travel(PlayerId(3), true)), vec![49, 2, 3, 1]),
            (Edit::Wormhole(WormholeEdit::DeleteOnTransport(EntityId(4), true)), vec![49, 3, 4, 1]),
            (Edit::Wormhole(WormholeEdit::ExpireOnClose(EntityId(4))), vec![49, 4, 4]),
            (Edit::Wormhole(WormholeEdit::Stuff(EntityId(4), EntityId(6))), vec![49, 5, 4, 6]),
        ];
        for (edit, bytes) in edits {
            assert_eq!(postcard::to_allocvec(&edit).unwrap(), bytes, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn region_edit_appends_tag_50() {
        let edits = [
            (Edit::Region(RegionEdit::Remove(3)), vec![50, 0, 3]),
            (Edit::Region(RegionEdit::Move(1, Vec3::ZERO)), vec![50, 1, 1, 0, 0, 0]),
        ];
        for (edit, bytes) in edits {
            assert_eq!(postcard::to_allocvec(&edit).unwrap(), bytes, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn station_script_edits_append_tags_65_and_66() {
        let edit = Edit::BuildFreighter { request: 2, station: EntityId(3) };
        assert_eq!(postcard::to_allocvec(&edit).unwrap(), [65, 2, 3]);
        let edit = Edit::RepairTarget(EntityId(3), EntityId(4));
        assert_eq!(postcard::to_allocvec(&edit).unwrap(), [66, 3, 4]);
        assert_eq!(postcard::from_bytes::<Edit>(&[66, 3, 4]).unwrap(), edit);
    }

    #[test]
    fn roots_economy_edits_append_tags_68_to_70() {
        let edits = [
            (Edit::MaxSpecialEnergy(EntityId(3), Fixed::ONE), 68),
            (Edit::NodeAmount(EntityId(3), 2, Fixed::ONE), 69),
            (Edit::ColonyShip(EntityId(3), ColonyCounter::InitialPopulation, Fixed::ONE), 70),
        ];
        for (edit, tag) in edits {
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], tag, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn build_queue_edit_appends_tag_64() {
        let edit = Edit::BuildQueue(EntityId(3), BuildQueueEdit::Remove(2));
        assert_eq!(postcard::to_allocvec(&edit).unwrap(), [64, 3, 3, 2]);
        assert_eq!(postcard::from_bytes::<Edit>(&[64, 3, 3, 2]).unwrap(), edit);
    }

    #[test]
    fn immediate_cloak_edit_appends_tag_63() {
        let edit = Edit::ImmediateCloak(EntityId(3));
        assert_eq!(postcard::to_allocvec(&edit).unwrap(), [63, 3]);
        assert_eq!(postcard::from_bytes::<Edit>(&[63, 3]).unwrap(), edit);
    }

    #[test]
    fn script_order_appends_command_tag_4() {
        let kind = CommandKind::ScriptOrder(Order::Stop { units: vec![EntityId(3)] });
        let bytes = postcard::to_allocvec(&kind).unwrap();
        assert_eq!(bytes[0], 4);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), kind);
        assert_eq!(kind.order(), Some(&Order::Stop { units: vec![EntityId(3)] }));
    }

    #[test]
    fn resource_plan_appends_command_tag_5() {
        let kind = CommandKind::ResourcePlan(ResourcePlan { costs: [Fixed::ONE; 3], tendencies: [Fixed::ZERO; 3] });
        let bytes = postcard::to_allocvec(&kind).unwrap();
        assert_eq!(bytes[0], 5);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), kind);
        assert_eq!(kind.order(), None);
    }

    #[test]
    fn scout_plan_appends_command_tag_7() {
        let kind = CommandKind::ScoutPlan(ScoutPlan { roam: Fixed::ONE });
        let bytes = postcard::to_allocvec(&kind).unwrap();
        assert_eq!(bytes[0], 7);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), kind);
        assert_eq!(kind.order(), None);
    }

    #[test]
    fn game_speed_appends_command_tag_6() {
        let kind = CommandKind::GameSpeed(9);
        let bytes = postcard::to_allocvec(&kind).unwrap();
        assert_eq!(bytes, [6, 9]);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), kind);
        assert_eq!(kind.order(), None);
    }

    #[test]
    fn plan_skips_tech_appends_command_tag_8() {
        let kind = CommandKind::PlanSkipsTech(true);
        let bytes = postcard::to_allocvec(&kind).unwrap();
        assert_eq!(bytes, [8, 1]);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), kind);
        assert_eq!(kind.order(), None);
    }

    #[test]
    fn base_site_appends_command_tag_9() {
        let kind = CommandKind::BaseSite(Vec3 { x: Fixed::ONE, y: Fixed::ZERO, z: -Fixed::ONE });
        let bytes = postcard::to_allocvec(&kind).unwrap();
        assert_eq!(bytes[0], 9);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), kind);
        assert_eq!(kind.order(), None);
    }

    #[test]
    fn map_pass_appends_command_tag_10() {
        assert_eq!(postcard::to_allocvec(&CommandKind::MapPass).unwrap(), [10]);
        assert_eq!(CommandKind::MapPass.order(), None);
    }

    #[test]
    fn reserve_appends_command_tag_11() {
        assert_eq!(postcard::to_allocvec(&CommandKind::Reserve(EntityId(3))).unwrap(), [11, 3]);
        assert_eq!(CommandKind::Reserve(EntityId(3)).order(), None);
    }

    #[test]
    fn scuttle_appends_command_tag_12() {
        assert_eq!(postcard::to_allocvec(&CommandKind::Scuttle(EntityId(3))).unwrap(), [12, 3]);
        assert_eq!(CommandKind::Scuttle(EntityId(3)).order(), None);
    }

    #[test]
    fn computer_takes_over_appends_command_tag_13() {
        let bytes = postcard::to_allocvec(&CommandKind::ComputerTakesOver).unwrap();
        assert_eq!(bytes, [13]);
        assert_eq!(postcard::from_bytes::<CommandKind>(&bytes).unwrap(), CommandKind::ComputerTakesOver);
        assert_eq!(CommandKind::ComputerTakesOver.order(), None);
    }

    #[test]
    fn roots_world_edits_append_tags_71_to_82() {
        let edits = [
            (Edit::FreighterHold(EntityId(3), FreighterHold::Amount(Fixed::ONE)), 71),
            (Edit::FreighterHold(EntityId(3), FreighterHold::Resource(2)), 71),
            (Edit::NodeInfinite(EntityId(3), false), 72),
            (Edit::FieldTimeLeft(EntityId(3), Fixed::ONE), 73),
            (Edit::OrbitBearing(EntityId(3), -Fixed::ONE), 74),
            (Edit::ScriptObject(EntityId(3), ScriptObjectWrite::GateName(b"Far".to_vec())), 75),
            (Edit::ScriptObject(EntityId(3), ScriptObjectWrite::HoldingBeams(-2)), 75),
            (Edit::ScriptObject(EntityId(3), ScriptObjectWrite::NodeStaff { officers: true, amount: Fixed::ONE }), 75),
            (Edit::ScriptReplace { request: 9, old: EntityId(3), odf: ContentKey(4) }, 76),
            (Edit::CraftSystem(EntityId(3), Subsystem::Sensors, SystemField::Active(false)), 77),
            (Edit::CraftSystem(EntityId(3), Subsystem::Engines, SystemField::PermanentDisable(true)), 77),
            (Edit::CraftSystem(EntityId(3), Subsystem::Weapons, SystemField::MaxHitpoints(-7)), 77),
            (Edit::EntityScale(EntityId(3), [Fixed::ONE, -Fixed::ONE, Fixed::ZERO]), 78),
            (Edit::SeatColour(PlayerId(2), [Fixed::from_int(2), Fixed::ZERO, -Fixed::ONE]), 79),
            (Edit::Invincible(EntityId(3), true), 80),
            (Edit::AiTeam { seat: PlayerId(2), ai: true, lobby: false }, 81),
            (Edit::AddWeapon(EntityId(3), ContentKey(4)), 82),
            (Edit::Spin(EntityId(3), [Fixed::ONE, -Fixed::ONE, Fixed::ZERO]), 83),
        ];
        for (edit, tag) in edits {
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], tag, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    /// Two branches appending an edit each must not both document the same tag (postcard
    /// numbers variants by position, so the one merged second really has the next tag).
    #[test]
    fn documented_edit_tags_are_unique() {
        // a Windows checkout may have CRLF line endings
        let src = include_str!("command.rs").replace("\r\n", "\n");
        let start = src.find("pub enum Edit {").unwrap();
        let body = &src[start..start + src[start..].find("\n}\n").unwrap()];
        let text = body.lines().map(|l| l.trim().trim_start_matches("///").trim()).collect::<Vec<_>>().join(" ");
        let mut tags: Vec<u32> = text
            .split("Appended tag ")
            .skip(1)
            .map(|rest| rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap())
            .collect();
        let n = tags.len();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), n, "an edit tag is documented twice");
        // The newest ones encode as documented.
        for (edit, tag) in [(Edit::ImmediateCloak(EntityId(3)), 63u8), (Edit::BuildQueue(EntityId(3), BuildQueueEdit::Pop), 64), (Edit::BuildFreighter { request: 1, station: EntityId(3) }, 65), (Edit::RepairTarget(EntityId(3), EntityId(4)), 66), (Edit::ScriptFleet { units: vec![EntityId(3)] }, 67), (Edit::MaxSpecialEnergy(EntityId(3), Fixed::ONE), 68), (Edit::NodeAmount(EntityId(3), 0, Fixed::ONE), 69), (Edit::ColonyShip(EntityId(3), ColonyCounter::Colonists, Fixed::ONE), 70), (Edit::FreighterHold(EntityId(3), FreighterHold::Resource(1)), 71), (Edit::NodeInfinite(EntityId(3), true), 72), (Edit::FieldTimeLeft(EntityId(3), Fixed::ONE), 73), (Edit::OrbitBearing(EntityId(3), Fixed::ONE), 74), (Edit::ScriptObject(EntityId(3), ScriptObjectWrite::AllowConstruction(true)), 75), (Edit::ScriptReplace { request: 1, old: EntityId(3), odf: ContentKey(4) }, 76), (Edit::CraftSystem(EntityId(3), Subsystem::Shields, SystemField::MaxHitpoints(5)), 77), (Edit::EntityScale(EntityId(3), [Fixed::ONE; 3]), 78), (Edit::SeatColour(PlayerId(0), [Fixed::ONE; 3]), 79), (Edit::Invincible(EntityId(3), false), 80), (Edit::AiTeam { seat: PlayerId(1), ai: false, lobby: true }, 81), (Edit::AddWeapon(EntityId(3), ContentKey(5)), 82)] {
            assert_eq!(postcard::to_allocvec(&edit).unwrap()[0], tag, "{edit:?}");
        }
    }

    #[test]
    fn script_fleet_edit_appends_tag_67() {
        let edit = Edit::ScriptFleet { units: vec![EntityId(3)] };
        assert_eq!(postcard::to_allocvec(&edit).unwrap(), [67, 1, 3]);
        assert_eq!(postcard::from_bytes::<Edit>(&[67, 1, 3]).unwrap(), edit);
    }

    #[test]
    fn remove_edit_appends_tag_51() {
        let edit = Edit::Remove(EntityId(3));
        assert_eq!(postcard::to_allocvec(&edit).unwrap(), [51, 3]);
        assert_eq!(postcard::from_bytes::<Edit>(&[51, 3]).unwrap(), edit);
        assert_eq!(postcard::to_allocvec(&Edit::Kill(EntityId(3))).unwrap(), [1, 3], "Kill keeps its tag");
    }

    #[test]
    fn bulk_removal_edits_keep_the_previous_wire_tags() {
        let edits = [
            (Edit::RemoveAllObjects, vec![54]),
            (Edit::RemoveAllCraft { include_starbases: true, owner: None }, vec![55, 1, 0]),
            (Edit::RemoveAllCraft { include_starbases: false, owner: Some(PlayerId(1)) }, vec![55, 0, 1, 1]),
        ];
        for (edit, bytes) in edits {
            assert_eq!(postcard::to_allocvec(&edit).unwrap(), bytes);
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
    }

    #[test]
    fn planet_population_edit_appends_tag_46() {
        let edit = Edit::PlanetPopulation(EntityId(1), Fixed::ONE);
        let bytes = postcard::to_allocvec(&edit).unwrap();
        assert_eq!(bytes[0], 46);
        assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
    }

    #[test]
    fn switch_edits_and_scripted_orders_append_tags() {
        let id = EntityId(1);
        let edits = [
            (31, Edit::AllowAsTarget { id, player: PlayerId(1), allowed: false }),
            (32, Edit::CraftCanRepair(id, false)),
            (33, Edit::DerelictAllowed(id, true)),
            (34, Edit::CanRecrew(id, true)),
            (35, Edit::Hidden(id, true)),
            (36, Edit::Name(id, "Voyager".into())),
            (37, Edit::SpecialForces(id, true)),
        ];
        for (tag, edit) in edits {
            let bytes = postcard::to_allocvec(&edit).unwrap();
            assert_eq!(bytes[0], tag, "{edit:?}");
            assert_eq!(postcard::from_bytes::<Edit>(&bytes).unwrap(), edit);
        }
        let u = vec![id];
        let at = Vec3::from_f32([1.0, 0.0, 2.0]);
        let orders = [
            (10, Order::Patrol { units: u.clone(), points: vec![at] }),
            (11, Order::SearchAndDestroy { units: u.clone() }),
            (12, Order::Scout { units: u.clone() }),
            (13, Order::AttackAny { units: u.clone() }),
            (14, Order::AttackPoint { units: u.clone(), at }),
            (15, Order::MoveWarp { units: u.clone(), to: at, queue: true, mode: None }),
            (17, Order::Colonize { units: u.clone(), planet: id }),
            (18, Order::Transport { units: u.clone(), target: id, attack: false }),
            (19, Order::Recrew { units: u.clone(), on: None }),
            (20, Order::Guard { units: u.clone(), ward: id }),
            (21, Order::Decommission { units: u.clone(), yard: Some(id) }),
            (22, Order::Alert { units: u.clone(), level: AlertState::Green }),
            (23, Order::Trade { units: u, action: TradeAction::Source(id) }),
            (24, Order::CancelBuild { builder: id, slot: 1, job: BuildQueueId(9) }),
            (25, Order::StopTransport { units: vec![id] }),
            (42, Order::Refit { source: id, what: ContentKey(7) }),
            (41, Order::Follow { units: vec![id], target: id, warp: true }),
        ];
        for (tag, o) in orders {
            let bytes = postcard::to_allocvec(&o).unwrap();
            assert_eq!(bytes[0], tag, "{o:?}");
            assert_eq!(postcard::from_bytes::<Order>(&bytes).unwrap(), o);
        }
    }

    #[test]
    fn appended_orders_keep_their_wire_tags() {
        let units = vec![EntityId(7)];
        for (tag, order) in [
            (26, Order::PriorityRepair { units: units.clone(), yard: None }),
            (27, Order::AttackMode { units: units.clone(), mode: AttackMode::Circle }),
            (28, Order::RecycleResources { units: units.clone(), from: TradeResource::Metal }),
            (29, Order::StandDown { units: units.clone() }),
            (32, Order::TacticalAttackPoint { units: units.clone(), at: Vec3::ZERO }),
            (33, Order::TacticalAttack { units, target: EntityId(8) }),
            (39, Order::SpecialPressed { units: vec![EntityId(7)], slot: 1 }),
            (40, Order::StopKeepingQueue { units: vec![EntityId(7)] }),
            (34, Order::SetDiplomacy { to: PlayerId(2), relation: crate::view::Relation::Neutral }),
        ] {
            let bytes = postcard::to_allocvec(&order).unwrap();
            assert_eq!(bytes[0], tag);
            assert_eq!(postcard::from_bytes::<Order>(&bytes).unwrap(), order);
        }
    }

    #[test]
    fn rally_appends_a_wire_tag_and_round_trips_all_target_kinds() {
        let mine = Order::Mine { units: vec![], node: EntityId(1) };
        assert_eq!(postcard::to_allocvec(&mine).unwrap(), [7, 0, 1]);
        let clear = Order::Rally { builders: vec![], at: Target::None };
        assert_eq!(postcard::to_allocvec(&clear).unwrap(), [8, 0, 0]);
        for at in [Target::None, Target::Entity(EntityId(42)), Target::Point(Vec3::from_f32([1.5, -2.0, 3.0]))] {
            let c = Command { player: PlayerId(0), seq: 9, kind: CommandKind::Order(Order::Rally { builders: vec![EntityId(3)], at }) };
            let bytes = postcard::to_allocvec(&c).unwrap();
            assert_eq!(postcard::from_bytes::<Command>(&bytes).unwrap(), c);
        }
    }

    #[test]
    fn recrew_toggle_and_explicit_states_round_trip_on_tag_19() {
        for on in [None, Some(true), Some(false)] {
            let order = Order::Recrew { units: vec![EntityId(4)], on };
            let bytes = postcard::to_allocvec(&order).unwrap();
            assert_eq!(bytes[0], 19);
            assert_eq!(postcard::from_bytes::<Order>(&bytes).unwrap(), order);
        }
    }
}
