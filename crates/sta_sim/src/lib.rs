//! Deterministic lockstep simulation core.
//!
//! Rules for everything in this crate:
//! - No floats in simulation state. Positions, velocities and resources use
//!   [`Fixed`] so x86-64, ARM64 and Apple Silicon produce identical results.
//!   Floats only enter when loading data (`Fixed::from_f64` of parsed ODF values,
//!   which are correctly rounded everywhere) and leave only for rendering.
//! - No hash-map iteration order, wall-clock time, or thread scheduling may
//!   influence state. Entity iteration is by ascending id.
//! - All randomness comes from the seeded [`Rng`].
//! - No platform maths functions (`sin`, `atan2`, ...): steering uses dot and
//!   cross products, small-angle polynomials and the exact integer square root.
//! - Each tick ends with a [`Sim::digest`] that peers compare to detect desyncs.
//!
//! Space is the maps' own: Direct3D left-handed, +Y up. Units move in their
//! heading in the XZ plane and climb or sink toward a target height.
//!
//! The seams (docs/WORKPLAN.md) live in [`command`] (S2), [`view`] and
//! [`source`] (S3), [`event`] (S4) and [`setup`] (S7); [`fake`] has the
//! stand-ins other lanes build against. [`Sim`] is a [`WorldSource`] over
//! the entity model in [`world`], filled from the map by [`spawn`], with
//! today's movement.

pub mod ai_handicap;
mod ai_team;
mod base_sites;
pub mod autonomy;
pub mod appearance;
pub mod boundary;
pub mod combat;
pub mod colony;
pub mod command;
pub mod context;
pub mod controller;
#[cfg(test)]
mod controller_tests;
pub mod craft_names;
pub mod craft_systems;
pub mod script_draw;
pub mod digest;
pub mod economy;
mod ferengi;
pub mod event;
mod explosion_object;
#[cfg(test)]
mod explosion_object_tests;
pub mod fingerprint;
pub mod fake;
pub mod group;
pub mod kinematics;
pub mod movement;
mod ownership;
pub mod speed_override;
pub mod warp_override;
pub mod alert;
#[cfg(test)]
mod craft_names_tests;
#[cfg(test)]
mod craft_names_handover_tests;
#[cfg(test)]
mod alert_tests;
pub mod mission_objects;
pub mod script_fields;
pub mod mission_switches;
pub mod match_switches;
mod script_pause;
#[cfg(test)]
mod mission_switches_tests;
#[cfg(test)]
mod game_speed_tests;
#[cfg(test)]
mod below_grid_tests;
#[cfg(test)]
mod warp_override_tests;
#[cfg(test)]
mod warp_in_tests;
#[cfg(test)]
mod speed_override_tests;
mod perception;
pub mod relations;
#[cfg(test)]
mod perception_tests;
#[cfg(test)]
mod unit_status_tests;
pub mod present;
pub mod production;
mod avoid;
mod nav;
mod nebula;
mod belts;
mod mine_array;
mod regions;
pub use regions::RegionState;
mod watchdog;
pub mod orders;
pub mod path_debug;
#[cfg(test)]
#[path = "orders/tests.rs"]
mod orders_tests;
pub mod script_reads;
pub mod switches;
mod system_holds;
pub mod replay;
pub mod repair;
pub mod recrew;
#[cfg(test)]
mod recrew_tests;
pub mod save;
pub mod setup;
pub mod snapshot;
pub mod sensors;
pub mod ship_upgrades;
pub mod source;
mod inspector_edit;
pub mod specials;
pub mod spatial;
pub mod spawn;
pub mod start;
mod start_effects;
mod replacement;
mod ship_log;
mod warp_in;
mod ranks;
mod fleet_ops4;
pub mod attrs;
pub mod team_pool;
#[cfg(test)]
mod rerace_tests;
#[cfg(test)]
mod special_forces_tests;
#[cfg(test)]
mod cheat_grant_tests;
pub use start_effects::unsupported as unsupported_start_lifecycle;
pub mod tech;
pub mod threat_peak;
pub mod victory;
pub use victory::a1_hero_flags;
pub mod view;
pub mod world;
mod wormholes;

/// The fixed-point type and its module, now in `sta_core`; re-exported so
/// `sta_sim::Fixed` and `sta_sim::fixed::Fixed` keep working.
pub use sta_core::fixed;
pub use sta_core::{ContentKey, EntityId, Fixed, PlayerId, SEAM_REV, TICK_HZ, TeamId, Tick, Vec3};
/// Movement limits now live with the rest of a unit's definition.
pub use sta_content::MoveStats;

/// The identity of this build's simulation rules: a digest of the sources of `sta_core`,
/// `sta_content` and `sta_sim` without their test code (taken by `build.rs`, the same on every
/// platform for the same sources). Until the first alpha the replay and snapshot format numbers are
/// frozen, and a file in that format carries the fingerprint of the build that wrote it: a build with
/// another fingerprint refuses it as made by a different development build, unless a developer
/// forces it ([`fingerprint::allow_other_build`]). It is not part of [`Sim::digest`].
pub const SIM_FINGERPRINT: u64 = include!(concat!(env!("OUT_DIR"), "/sim_fingerprint.rs"));

pub use event::{MinerPhase, OrderedKind, Removal, SimEvent};
pub use source::WorldSource;
pub use view::{EffectBarKind, EffectBarRow, TickOutput, UnitView, WorldView};

use std::sync::Arc;

use sta_content::{ContentDb, Region, StartPos};
use view::PlayerView;
use world::{Entities, Entity, EntityKind, Fnv, Table};

pub(crate) use kinematics::{MIN_ALIGN, arrive_distance};

/// The entity, under the name movement and `sta64::units` know it by.
pub type Unit = Entity;

/// xorshift64* — small, fast and identical everywhere.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// BZN stores each placement label in a 40-byte field.
fn valid_map_light_label(label: &str) -> bool {
    !label.is_empty() && label.chars().count() <= 40 && !label.contains('\0')
}

/// The simulation state.
#[derive(Debug, Clone)]
pub struct Sim {
    /// Steps taken: commands, replays and the view are keyed on it.
    pub tick: u64,
    /// The game clock: the ticks the world has been simulated. Every timed rule (cooldowns, timed
    /// effects, hit stamps) reads it. It equals `tick` except that it stands still while a script
    /// has the world paused (`script_pause`).
    pub(crate) clock: u64,
    pub rng: Rng,
    /// Every entity, ascending id (the name is the legacy one).
    pub units: Entities,
    /// The labels of the entities that have one: the map's, a script's, or else the class `label`
    /// every constructed object takes (missions find them by it).
    pub labels: Table<String>,
    /// The names the craft carry from their class's `possibleCraftNames`, drawn from `rng` (in
    /// the digest and the snapshot once any exists).
    pub(crate) craft_names: craft_names::CraftNames,
    /// Seats from the game setup, ascending id; in the digest.
    players: Vec<(PlayerId, TeamId)>,
    /// The seats whose setup said `Control::Ai` or `Control::RemoteAi`,
    /// ascending (SIM-09: the tech gate applies a cap file's AI exemption to them; passive economy and start helpers read it too).
    /// Session state, identical on every peer; in the digest once any
    /// exists. Which machine runs the AI is not state and is not kept here.
    ai_seats: Vec<PlayerId>,
    /// The computer seats (AI or idle) whose current AI plan skips the tech test for their builds and, in
    /// Fleet Operations 4.0, for replacements, ascending: each seat's computer player reports it
    /// ([`command::CommandKind::PlanSkipsTech`]) whenever it changes (`tech`, `replacement`). Saved; in the
    /// digest once any exists.
    plan_skips_tech: Vec<PlayerId>,
    /// The level of each computer seat, ascending ([`ai_handicap::levels_of`]): the chance its craft cloak by
    /// (`specials::computer_cloak`). Saved. Fixed by the setup, which every peer and replay shares, so leaving it
    /// out of the digest hides no desync.
    ai_levels: ai_handicap::Levels,
    /// The base site each computer player last worked at (`warpIn`), as its planner reports it
    /// ([`command::CommandKind::BaseSite`]). Saved; in the digest once any exists.
    base_sites: base_sites::BaseSites,
    /// Whether the command being applied is a mission script's order (a `ScriptOrder`, or an
    /// order of no seat). Set and cleared around each command; not state.
    script_order: bool,
    /// True while a converted Mine attack casts its special: a neutral target passes, as the
    /// engine's generic fire test passes it (`economy::ships`). Not part of the state.
    mine_cast: bool,
    /// The seats whose setup said `Control::Idle`, ascending: nobody sends their
    /// commands, so like the AI seats they are computer seats ([`Sim::computer_seat`])
    /// for the computer seats' idle rules (`alert::a1`, `alert::a2`, Roots' marker
    /// freighter). Session state like `ai_seats`; in the digest under Armada I once
    /// any exists (snapshot format 65; fixed by the setup, see `hash_idle_seats`).
    idle_seats: Vec<PlayerId>,
    /// Whether the match is a scripted mission (its map names a mission script). The Armada II
    /// family pursuit (`alert::a2`) takes idle seats as computer seats only then, where they stand
    /// in for the mission's own computer sides. Fixed by the setup; not hashed (like `idle_seats`
    /// outside Armada I).
    scripted_mission: bool,
    /// The AI-team flags a mission script wrote, ascending by seat ([`ai_team`]): they override
    /// the setup's kind for the computer seats' idle rules. Saved; in the digest once any exists.
    ai_team: Vec<(PlayerId, ai_team::AiTeamFlag)>,
    /// What spawns resolve against; `None` for a sim made with [`Sim::new`].
    content: Option<Arc<ContentDb>>,
    /// A1 match rule for using dogfight movement in combat.
    directors_cut: bool,
    /// Active and completed Director’s Cut maneuvers for the current attack.
    a1_maneuvers: movement::directors_cut::Maneuvers,
    /// The match option "warp allowed" is off for this match (#1102): set at the start from
    /// `GameOptions::allow_warp` under the profile it counts for, never changed afterwards.
    match_warp_off: bool,
    /// The match options "Ferengi", "automatic special weapons" and "all nodes seen" (`match_switches`).
    match_switches: match_switches::MatchSwitches,
    /// The match's map depth, which picks the Armada II family combat height band
    /// (`GameOptions::map_depth`): set at the start under the profile it counts for, never
    /// changed afterwards. Not in the digest: the replay and save carry the option.
    map_depth: sta_content::MapDepth,
    /// The map's start positions and regions, kept for the systems that use
    /// them. Fixed by the setup, so not in the digest, except the centres of the
    /// Armada I asteroid fields that move along a belt (`belts`, #1482).
    starts: Vec<StartPos>,
    /// The entity made of each of the map's objects at the start ([`Sim::map_objects`]). Only the
    /// loader reads it: neither in the digest nor in the snapshot.
    map_objects: Vec<Option<EntityId>>,
    regions: Vec<Region>,
    /// The map's playable volume, for build sites; fixed by the setup, so
    /// not in the digest. `None` for a sim made without a map.
    bounds: Option<(Vec3, Vec3)>,
    /// Profile-backed immutable volumes and the saved mutable actor flags.
    confinement: boundary::state::Confinement,
    /// Canonical perceived-owner overrides; absent means real owner.
    perception: Table<PlayerId>,
    /// Events since the last step (spawns between ticks), emitted with it.
    events: Vec<SimEvent>,
    /// Weapon state (SIM-04); in the digest once any exists.
    weapons: combat::weapons::Weapons,
    /// Queued waypoints and formations (SIM-02).
    movement: movement::Movement,
    ship_upgrades: ship_upgrades::Applied,
    /// Stock, nodes and freighters (SIM-07); in the digest once any exists.
    economy: economy::Economy,
    /// Yard queues and rig deploys (SIM-08); in the digest once any exists.
    production: production::Production,
    /// What decides the match: who is out, the map's victory mode, carried flags (SIM-13).
    objectives: victory::Objectives,
    /// Scenery state keyed by BZN light label. Unscripted lights start enabled.
    disabled_map_lights: std::collections::BTreeSet<String>,
    /// Special energy and cloaks (SIM-14); in the digest once any exists.
    specials: specials::Specials,
    automatic_specials: specials::automatic::Teams,
    /// Each team's peak threat, for the temporal location score (`threat_peak`). Saved; in the
    /// digest once any exists.
    threat_peaks: threat_peak::Peaks,
    /// The spots at their base computer craft without a yard retreat to (`repair::retreat_spots`). Saved; in the digest
    /// once any exists.
    retreat_spots: repair::retreat_spots::RetreatSpots,
    black_hole_drift: movement::gravity::BlackHoleDrift,
    /// Craft autonomy levels that were set (SIM-38); in the digest once any exists.
    autonomy: autonomy::Autonomy,
    attack_modes: world::Table<command::AttackMode>,
    /// The Armada II family's fly-by runs (`movement::approach::FlyByRun`), ascending id; in the
    /// digest and the snapshot once any exists.
    flyby_runs: world::Table<movement::approach::FlyByRun>,
    ferengi: ferengi::Ferengi,
    /// Crafts in warp on an attack approach (SIM-36); in the digest once any is.
    approach_warp: movement::approach::Warp,
    /// Recent hits and shots for assists (SIM-36); in the digest once any is.
    engagement: combat::targeting::Engagement,
    /// The per-team invalid-as-target marks (`forceInvalidateTarget`); in the digest once any exists.
    invalid_targets: combat::invalid_target::InvalidTargets,
    /// The units hostile to every other class (`replacementEnemyOfAll`); in the digest once any is.
    enemy_of_all: relations::EnemyOfAll,
    /// The crafts whose last commanded special was `beneficial`; in the digest once any is.
    last_special_beneficial: orders::a1_special_attack::LastSpecialBeneficial,
    /// Alert levels, last enemy hits and ally attack counters (LUA-32); in the digest once any exists.
    alerts: alert::Alerts,
    /// Pending start-helper lifecycle steps (SIM-28); in the digest once any exist.
    start_effects: start_effects::StartEffects,
    replacements: replacement::Replacements,
    /// Replacement results warping in from off the map (`warpIn`); in the digest once any exists.
    warp_ins: warp_in::WarpIns,
    ranks: ranks::RankProgress,
    fleet_ops4: fleet_ops4::State,
    /// Move orders that make no progress (stuck detector): in snapshots, not in the digest.
    watchdog: watchdog::Watchdog,
    /// Path planner grids and fields (SIM-23): a memo, not in the digest.
    nav: nav::Cache,
    /// Subsystem switches and damage set by missions (SIM-55); in the digest
    /// once any exists.
    subsystems: combat::damage::Subsystems,
    /// Stock A2 shield pools held at zero after damage; saved and hashed while active.
    zero_shield_holds: combat::damage::ZeroShieldHolds,
    /// Mission-set unit names and races and seat races (SIM-54); in the digest once any exists.
    attrs: attrs::Attrs,
    /// Scripted orders (SIM-56); in the digest once any exists.
    scripted: orders::Scripted,
    /// The cells explored by each Armada I team.
    a1_exploration: orders::a1_scout::Exploration,
    /// The computer players' scouting plans (`CommandKind::ScoutPlan`).
    scout_plans: orders::a2_scout::ScoutPlans,
    /// Per-craft switches set by missions (SIM-58); in the digest once any exists.
    switches: switches::SwitchTable,
    /// Mission-set relations between seats (SIM-63); in the digest once any exists.
    relations: relations::Relations,
    /// Units whose team just changed (SIM-29): `activateOnTeamChange` weapons
    /// engage on the next weapon pass. A change by the tick's commands is drained by the
    /// same tick, a capture by boarding by the next one (`snapshot::NextTickRec`).
    team_changes: Vec<EntityId>,
    /// Pending permanent owner changes. Drained in command order before
    /// simulation and after boarding, never persisted across tick boundaries.
    owner_changes: Vec<EntityId>,
    /// Cosmetic owning-seat faction labels, recorded from resolved setup.
    appearance_factions: Vec<(PlayerId, String)>,
    // (Also the setup race of each seat: the base of `Sim::seat_race`, which picks the officer cap
    // and latinum rules; fixed by the setup, so peers agree.)
    /// Planet population and colony ship orders (SIM-30); in the digest once any exists.
    colonies: colony::Colonies,
    /// Transporter orders, parties in flight and shield holds (SIM-46); in the digest once any exists.
    transports: combat::boarding::Transports,
    /// Station recovery activation and damage holds (SIM-70), saved and hashed.
    recrew: recrew::Recrews,
    /// Yard repair queues (SIM-40); in the digest and the snapshot once any exists.
    repairs: repair::Repairs,
    /// Units being decommissioned (SIM-45); in the digest once any exists.
    recycles: economy::recycle::Recycles,
    /// Shields a nebula, a stock cloak or a transporter's pulse took and that come back (SIM-75 slice 2); in the digest once any exists.
    nebula_shields: nebula::NebulaShields,
    /// Mission-wide switches (LUA-41), saved; hashed only when not the default.
    mission_switches: mission_switches::MissionSwitches,
    /// The session's game-speed setting (`CommandKind::GameSpeed`), written by a mission script
    /// and by the player's speed control alike, the last writer winning; `None` until one does,
    /// when the session runs at the profile's default setting. Lockstep state: the replay and
    /// the snapshot keep it, so every peer and a restored game run at the same speed.
    game_speed_setting: Option<u16>,
    /// A script has the world paused (`script_pause`); saved, and in the digest while it is.
    script_paused: bool,
    /// Orders given while paused, applied in turn on the first step after the pause; saved and hashed.
    held_orders: Vec<command::Command>,
    /// Movement groups (SIM-76, ADR 0011 G1-G4); saved, and in the digest once any has been created.
    groups: group::Groups,
    /// Units in their dying phase (#1100, `dying_phase`); saved, and in the digest once any is.
    dying: combat::dying::Dying,
    /// The teams of effect objects whose shots, effects or victims outlive them; saved, and in the digest once any is.
    gone_objects: combat::effect_objects::GoneObjects,
    /// The craft flying out over the stations that wall them in (`avoid::over_stations`). Saved; in the digest once any does.
    over_stations: avoid::over_stations::OverStations,
    /// The shockwaves of death explosions and each unit's last attacker (`combat::death_rings`); saved, and in the
    /// digest once either exists.
    death_rings: combat::death_rings::DeathRings,
    /// Armada I wormhole links (#1480); saved, and in the digest once any gate exists.
    wormhole_links: wormholes::links::WormholeLinks,
    /// Nebulae a mission moved or removed (#1485); saved, and in the digest once any is.
    region_states: regions::state::RegionStates,
    /// Armada I gate animations and craft going through gates (#1481).
    wormhole_transit: wormholes::transit::Transits,
    /// Armada I asteroid fields that move along a belt path (#1482); saved, and in the digest once any is.
    belts: belts::Belts,
    /// Armada II family mine arrays (`mine_array`); saved, and in the digest once any exists.
    mine_arrays: mine_array::MineArrays,
    /// Engine fields missions wrote (`mission_objects`); saved, and in the digest once any is written.
    script_objects: mission_objects::ScriptObjects,
    /// The craft-system fields missions wrote (#2028 S1).
    craft_systems: craft_systems::CraftSystems,
    /// The draw scales and seat colours missions wrote (#2028 H1).
    script_draw: script_draw::ScriptDraw,
    /// The race each planet last lived under (`colony::last_race`); saved, and in the digest once a planet has one.
    last_races: colony::last_race::LastRaces,
    /// Fields mission scripts wrote that nothing else holds (`script_fields`); saved, and in the digest once any is written.
    script_fields: script_fields::ScriptFields,
}

impl Sim {
    pub(crate) fn build_context(&self) -> tech::BuildContext<'_> {
        tech::BuildContext {
            diplomacy: self.diplomacy(),
            attrs: &self.attrs,
            factions: &self.appearance_factions,
            victory: self.objectives.seats(),
            ai_seats: &self.ai_seats,
            plan_skips_tech: &self.plan_skips_tech,
        }
    }

    pub fn new(seed: u64) -> Self {
        Sim {
            tick: 0,
            clock: 0,
            rng: Rng::new(seed),
            units: Entities::new(),
            labels: Table::new(),
            craft_names: Default::default(),
            players: Vec::new(),
            ai_seats: Vec::new(),
            plan_skips_tech: Vec::new(),
            ai_levels: Vec::new(),
            base_sites: Default::default(),
            script_order: false,
            mine_cast: false,
            idle_seats: Vec::new(),
            scripted_mission: false,
            ai_team: Vec::new(),
            content: None,
            directors_cut: false,
            a1_maneuvers: Default::default(),
            match_warp_off: false,
            match_switches: Default::default(),
            map_depth: sta_content::MapDepth::Normal,
            starts: Vec::new(),
            map_objects: Vec::new(),
            regions: Vec::new(),
            bounds: None,
            confinement: Default::default(),
            perception: Table::new(),
            events: Vec::new(),
            weapons: Default::default(),
            movement: movement::Movement::default(),
            ship_upgrades: Default::default(),
            economy: Default::default(),
            production: Default::default(),
            objectives: Default::default(),
            disabled_map_lights: Default::default(),
            specials: Default::default(),
            automatic_specials: Default::default(),
            threat_peaks: Default::default(),
            retreat_spots: Default::default(),
            black_hole_drift: Default::default(),
            autonomy: Default::default(),
            attack_modes: Default::default(),
            flyby_runs: Default::default(),
            ferengi: Default::default(),
            approach_warp: Default::default(),
            engagement: Default::default(),
            invalid_targets: Default::default(),
            enemy_of_all: Default::default(),
            last_special_beneficial: Default::default(),
            alerts: Default::default(),
            start_effects: Default::default(),
            replacements: Default::default(),
            warp_ins: Default::default(),
            ranks: Default::default(),
            fleet_ops4: Default::default(),
            watchdog: Default::default(),
            nav: Default::default(),
            subsystems: Default::default(),
            zero_shield_holds: Default::default(),
            attrs: Default::default(),
            scripted: Default::default(),
            a1_exploration: Default::default(),
            scout_plans: Default::default(),
            switches: Default::default(),
            relations: Default::default(),
            team_changes: Vec::new(),
            owner_changes: Vec::new(),
            appearance_factions: Vec::new(),
            colonies: Default::default(),
            transports: Default::default(),
            recrew: Default::default(),
            repairs: Default::default(),
            recycles: Default::default(),
            nebula_shields: Default::default(),
            mission_switches: Default::default(),
            game_speed_setting: None,
            script_paused: false,
            held_orders: Vec::new(),
            groups: Default::default(),
            dying: Default::default(),
            gone_objects: Default::default(),
            over_stations: Default::default(),
            death_rings: Default::default(),
            wormhole_links: Default::default(),
            region_states: Default::default(),
            wormhole_transit: Default::default(),
            belts: Default::default(),
            mine_arrays: Default::default(),
            script_objects: Default::default(),
            last_races: Default::default(),
            script_fields: Default::default(),
            craft_systems: Default::default(),
            script_draw: Default::default(),
        }
    }

    /// Add a craft with no definition facing `heading` (x, z; normalised
    /// here). Content-made entities come from [`Sim::spawn_def`].
    pub fn spawn(&mut self, player: u8, pos: Vec3, heading: (Fixed, Fixed), stats: MoveStats) -> EntityId {
        let id = self.units.spawn(Entity::new(EntityKind::Craft, ContentKey::NONE, PlayerId(player), pos, heading, stats));
        self.events.push(SimEvent::Spawned { id });
        id
    }

    /// What an order that replaces a unit's work ends besides what its own code ends: colonising, a transport, a
    /// yard trip, a recycling, its place in a group and what it carried to a gate. [`Sim::apply`] runs these for the
    /// order of a command; an order a command gives inside itself needs them as much.
    pub(crate) fn work_ends_after_order(&mut self, player: PlayerId, order: &command::Order) {
        self.colonies_after_order(player, order);
        self.transports_after_order(player, order);
        self.repairs_after_order(player, order);
        self.recycles_after_order(player, order);
        self.groups_after_order(player, order);
        self.fusions_after_order(player, order);
        self.bio_pulses_after_order(player, order);
        self.wormholes_after_order(player, order);
    }

    /// An order a command gives inside itself (the stop before a held special, the attack that follows a special
    /// that fired): applied, and when taken followed by [`Sim::work_ends_after_order`]. Before, such an order left a
    /// craft in its yard's line or at its recycling, which then fought the new order for the craft.
    pub(crate) fn apply_inner_order(&mut self, player: PlayerId, seq: u32, order: command::Order) -> bool {
        let taken = self.apply_command(&command::Command { player, seq, kind: command::CommandKind::Order(order.clone()) });
        if taken {
            self.work_ends_after_order(player, &order);
        }
        taken
    }

    pub fn unit(&self, id: EntityId) -> Option<&Unit> {
        self.units.get(id)
    }

    /// Actual actor state; unavailable is distinct from a disabled flag.
    pub fn force_onto_map(&self, id: EntityId) -> Option<bool> {
        self.confinement.flag(self.units.get(id)?)
    }

    fn unit_mut(&mut self, id: EntityId) -> Option<&mut Unit> {
        self.units.get_mut(id)
    }

    fn set_target(&mut self, unit: EntityId, to: Option<Vec3>) {
        if let Some(u) = self.unit_mut(unit) {
            u.target = to;
        }
    }

    /// Apply one seam command, or say it was rejected. Today moves, stops
    /// and the spawn and kill edits exist; everything else is rejected until
    /// its package lands.
    fn apply(&mut self, c: &command::Command) -> bool {
        // A script's order in a seat's name applies as the seat's own; only the fleet report
        // below tells it apart.
        let plain;
        let (c, by_script) = match &c.kind {
            command::CommandKind::ScriptOrder(o) => {
                plain = command::Command { player: c.player, seq: c.seq, kind: command::CommandKind::Order(o.clone()) };
                (&plain, true)
            }
            _ => (c, false),
        };
        // A go command toward an object is a script's. Toward one that stands still it is a move from here on.
        let to_still_object;
        let (c, object) = match &c.kind {
            command::CommandKind::Order(command::Order::Follow { units, target, warp }) => {
                if !by_script && c.player.is_player() {
                    return false;
                }
                match self.go_to_object(units, *target, *warp) {
                    orders::Go::Nowhere => return false,
                    orders::Go::Follow => (c, None),
                    orders::Go::Move(order) => {
                        to_still_object = command::Command { player: c.player, seq: c.seq, kind: command::CommandKind::Order(order) };
                        (&to_still_object, Some((units, *target)))
                    }
                }
            }
            _ => (c, None),
        };
        // A dying unit takes no orders (#1100): they apply to the others it was given to.
        let living;
        let c = match &c.kind {
            command::CommandKind::Order(o) => match self.order_for_the_living(o, by_script || !c.player.is_player()) {
                combat::dying::Living::All => c,
                combat::dying::Living::None => return false,
                combat::dying::Living::Some(o) => {
                    living = command::Command { player: c.player, seq: c.seq, kind: command::CommandKind::Order(o) };
                    &living
                }
            },
            _ => c,
        };
        self.script_order = by_script || !c.player.is_player();
        let ok = self.apply_command(c);
        self.script_order = false;
        if ok && let command::CommandKind::Order(o) = &c.kind {
            // Dispatch cancellation only for the actors that actually took Stand Down.
            let filtered;
            let o = if let command::Order::StandDown { units } = o {
                let units = units.iter().copied().filter(|&id| {
                    matches!(self.scripted.job(id), Some(orders::Job::StandDown))
                }).collect();
                filtered = command::Order::StandDown { units };
                &filtered
            } else {
                o
            };
            // The same list, without the reports, is in `work_ends_after_order`.
            self.colonies_after_order(c.player, o);
            self.transports_after_order(c.player, o);
            self.repairs_after_order(c.player, o);
            self.recycles_after_order(c.player, o);
            self.groups_after_order(c.player, o);
            self.fusions_after_order(c.player, o);
            self.bio_pulses_after_order(c.player, o);
            self.computer_cloaks_after_order(o);
            self.wormholes_after_order(c.player, o);
            self.report_fleet_order(c, o, by_script);
            if let Some((units, object)) = object {
                self.remember_object_of_move(units, object);
            }
        }
        ok
    }

    fn apply_command(&mut self, c: &command::Command) -> bool {
        use command::{CommandKind, Order};
        if self.is_eliminated(c.player)
            || self.ai_seats.contains(&c.player) && c.kind.order().is_some()
                && self.specials.command_jammed(c.player, self.clock)
        {
            return false;
        }
        let order = match &c.kind {
            CommandKind::Order(o) | CommandKind::ScriptOrder(o) => o,
            CommandKind::MissionText { text } => {
                if !c.player.is_player()
                    || !self.players.iter().any(|(id, _)| *id == c.player)
                    || text.len() > command::MAX_MISSION_TEXT_BYTES
                {
                    return false;
                }
                self.events.push(SimEvent::MissionText {
                    player: c.player,
                    seq: c.seq,
                    text: text.clone(),
                });
                return true;
            }
            CommandKind::MissionReply(reply) => {
                if !c.player.is_player() || !self.players.iter().any(|(player, _)| *player == c.player) {
                    return false;
                }
                self.events.push(SimEvent::MissionReply { player: c.player, seq: c.seq, reply: *reply });
                return true;
            }
            CommandKind::GameSpeed(setting) => {
                // One session setting that the mission script and the player's own speed control
                // both write, the last writer winning: in the engines both store the same
                // session field (read from the executable, static). Who may send it in a network
                // game is the lockstep layer's rule (the host); the loader ignores a setting
                // below one (read from its source, static).
                let writer = c.player == PlayerId::SCRIPT || c.player == PlayerId::BENCH || c.player.is_player();
                if !writer || *setting < 1 {
                    return false;
                }
                self.game_speed_setting = Some(*setting);
                return true;
            }
            CommandKind::ScoutPlan(plan) => {
                // Only a computer player's scouts roam by a plan (`orders::a2_scout`).
                return self.ai_seats.contains(&c.player) && self.scout_plans.set(c.player, *plan);
            }
            CommandKind::ResourcePlan(plan) => {
                // Only a computer player's freighters rank resources by a plan (`economy::ai_priority`).
                return self.ai_seats.contains(&c.player) && self.economy.set_resource_plan(c.player, *plan);
            }
            CommandKind::PlanSkipsTech(skips) => {
                // Only a computer player's plan bypasses the tech test (`tech`, `replacement`):
                // a skirmish AI seat or a seat no human drives (a scripted mission's own computer
                // seats are idle seats here). A human seat is refused.
                return self.setup_computer_seat(c.player) && self.set_plan_skips_tech(c.player, *skips);
            }
            CommandKind::BaseSite(at) => return self.set_base_site(c.player, *at),
            // Only a computer player reports its map pass (`threat_peak`).
            CommandKind::MapPass => return self.report_map_pass(c.player),
            // Only a computer player keeps craft from its planner (`switches`).
            CommandKind::Reserve(id) => return self.reserve_craft(c.player, *id),
            // Only a computer player blows its own craft up like this (`spawn`).
            CommandKind::Scuttle(id) => return self.scuttle_craft(c.player, *id),
            // A player left for good: the seat is a computer's from here on (`ai_team`).
            CommandKind::ComputerTakesOver => return self.computer_takes_over(c.player),
            CommandKind::Edit(e) => {
                return match self.economy.apply_edit(c.player, e) {
                    Some(ok) => ok,
                    None => self.apply_edit(c.player, e),
                };
            }
        };
        match order {
            Order::Refit { source, what } => self.order_refit(c.player, *source, *what),
            Order::GiftUnits { units, to } => self.gift_units(c.player, *to, units),
            Order::GiftResource { to, slot, amount } => self.gift_resource(c.player, *to, *slot, *amount),
            Order::SetDiplomacy { to, relation } => self.set_diplomacy(c.player, *to, *relation),
            Order::SetAlliedVictory(allow) => self.set_allied_victory(c.player, *allow),
            Order::TransportHero { source, destination } => self.transport_a1_hero_flag(c.player, *source, *destination),
            Order::Move { units, to, queue, mode } => {
                let unlocked: Vec<_> = units.iter().copied()
                    .filter(|id| !self.production.is_welding(*id)).collect();
                if unlocked.is_empty() { return false; }
                if *queue {
                    self.replace_job_for_queued_move(c.player, &unlocked);
                } else {
                    self.clear_scripted(c.player, &unlocked);
                    // A move replaces an attack (SIM-36: the approach would
                    // otherwise steer the craft back to its target).
                    self.weapons.stop_attack(&self.units, c.player, &unlocked);
                    self.alerts.clear_aims(&self.units, c.player, &unlocked);
                    self.economy.cancel_keeping_node(self.content.as_deref(), &self.units, c.player, &unlocked);
                    if let Some(db) = self.content.clone() {
                        let cancel: Vec<_> = unlocked.iter().copied()
                            .filter(|&id| !self.units.get(id).is_some_and(|u| u.mobile_station))
                            .collect();
                        self.production.cancel(&db, &self.units, &mut self.economy, c.player, &cancel);
                    }
                }
                let taken = self.apply_movement(c.player, &Order::Move { units: unlocked.clone(), to: *to, queue: *queue, mode: *mode });
                if taken {
                    self.auto_warp_moves(c.player, &unlocked);
                }
                taken
            }
            Order::Formation { .. } => self.apply_movement(c.player, order),
            Order::Mine { units, node } => {
                let Some(db) = self.content.clone() else { return false };
                let unlocked: Vec<_> = units.iter().copied()
                    .filter(|id| !self.production.is_welding(*id)).collect();
                if c.player.is_player() && self.unit(*node).and_then(|u| db.unit(u.def))
                    .is_some_and(|def| def.fleet_policy.ignore_interface)
                {
                    return false;
                }
                // Aimed at a transfer station: the freighters remember it (`economy::remembered`),
                // an enemy's too, before any ships-weapon attack is considered (the engine tests
                // for a transfer station first; read from the executables, static).
                // Any Mine order ends a converted Mine attack (`economy::ships`), a drop-off one too.
                let owned: Vec<EntityId> = unlocked.iter().copied()
                    .filter(|&id| self.units.get(id).is_some_and(|u| !c.player.is_player() || u.owner == c.player)).collect();
                self.economy.end_ship_attacks(&owned);
                let drop_off = self.units.get(*node).is_some_and(|s| economy::is_drop_off_target(&db, s));
                let (unlocked, attacked) = if drop_off { (unlocked, false) } else { self.mine_ships(&db, c, &unlocked, *node) };
                // A script's Mine on any other live object that is no node, where no ships-weapon
                // attack took it: the Armada II family sets the Mine command and keeps the
                // freighter's node and remembered station (read from the executables, static;
                // `Economy::order_mine_keeping`). A player's order there is refused, as before, for a
                // freighter without a weapon for ships (one with it took the attack above; one
                // whose named weapon is not mounted was dropped there and does nothing).
                let no_node = self.script_order && db.profile().is_armada2()
                    && self.units.get(*node).is_some_and(|t| t.kind != world::EntityKind::Resource
                        || !db.unit(t.def).is_none_or(world::EntityKind::mineable_def));
                let takers = if drop_off {
                    self.economy.order_mine_station(&db, &self.units, c.player, &unlocked, *node, &self.computer_seats())
                } else if no_node {
                    self.economy.order_mine_keeping(&db, &self.units, c.player, &unlocked)
                } else {
                    self.economy.order_mine(&db, &self.units, c.player, &unlocked, *node)
                };
                self.clear_scripted(c.player, &takers);
                attacked || !takers.is_empty()
            }
            Order::Stop { units } | Order::StandDown { units } | Order::StopKeepingQueue { units } => {
                let stand_down = matches!(order, Order::StandDown { .. });
                let keeps_queue = matches!(order, Order::StopKeepingQueue { .. });
                if stand_down && !self.content.as_deref().is_some_and(|db| db.features().a1_compat) {
                    return false;
                }
                // Stop controls activities as well as movement. Select eligible
                // actors before cleanup, including stations that cannot move.
                let mut eligible: Vec<_> = units.iter().copied().filter(|&id| {
                    self.unit(id).is_some_and(|u| {
                        (matches!(u.kind, world::EntityKind::Craft | world::EntityKind::Station)
                            || self.content.as_deref().and_then(|db| db.unit(u.def))
                                .is_some_and(world::EntityKind::producer_def))
                            && (!stand_down || u.orderable())
                            && (!c.player.is_player() || u.owner == c.player)
                    })
                }).collect();
                eligible.sort();
                eligible.dedup();
                if eligible.is_empty() { return false; }
                for &id in &eligible {
                    self.recrew.cancel(id, self.clock);
                }
                self.clear_scripted(c.player, &eligible);
                self.weapons.stop_attack(&self.units, c.player, &eligible);
                self.alerts.clear_aims(&self.units, c.player, &eligible);
                if !stand_down {
                    // A stop while mining forgets the remembered station (`economy::remembered`).
                    self.economy.forget_on_stop(&eligible);
                }
                self.economy.cancel(self.content.as_deref(), &self.units, c.player, &eligible);
                // A stop cancels the producer's running build, a rig's weld included, which the
                // producer announces (read from the executable, static). A stand-down reaches here in
                // Armada I only, which has no cancel line.
                let mut running = Vec::new();
                if keeps_queue {
                    for &id in &eligible { self.production.cancel_source_refit(id); }
                } else {
                    if let Some(db) = self.content.clone() {
                        running = self.production.cancel(&db, &self.units, &mut self.economy, c.player, &eligible);
                    }
                    for (site, builder) in self.production.cancel_welds(&eligible) {
                        if let Some((owner, what)) = self.units.get(site).map(|u| (u.owner, u.def)) {
                            running.push((builder, what));
                            if let Some(db) = &self.content {
                                production::refund_stopped_site(&mut self.economy, db, &self.units, owner, what);
                            }
                        }
                        self.despawn_removed(site);
                    }
                }
                if !stand_down {
                    self.events.extend(running.into_iter().map(|(builder, what)| SimEvent::BuildCancelled { builder, what }));
                }
                if stand_down {
                    for &id in &eligible {
                        self.scripted.stand_down(id);
                    }
                }
                // Immobile actors have no course to stop; their accepted
                // cleanup must not be reported as a rejected movement order.
                self.apply_movement(c.player, &Order::Stop { units: eligible });
                true
            }
            Order::Build { builder, what, .. } | Order::BuildFacing { builder, what, .. } => {
                let (at, turns) = match order {
                    Order::Build { at, .. } => (*at, 0),
                    Order::BuildFacing { at, turns, .. } if (1..=3).contains(turns) => (Some(*at), *turns),
                    _ => return false,
                };
                let Some(db) = self.content.clone() else { return false };
                if self.specials.is_gemini(*builder) || !tech::build_allowed(&db, self, *builder, *what) {
                    return false;
                }
                let Some(resolved) = self.collective_product(&db, *builder, *what) else { return false };
                // A nebula a mission removed no longer blocks a site (STA64's choice; not measured).
                let regions: Vec<Region> = self.regions.iter().enumerate().filter(|(i, _)| !self.region_states.is_removed(*i as u32)).map(|(_, r)| r.clone()).collect();
                let suits = at.is_none_or(|at| self.site_suits(&db, *builder, resolved, at));
                let asked = self.production.order_build(&db, &mut self.units, &mut self.economy, c.player, *builder, *what, resolved, at, turns, self.bounds.as_ref(), &regions, &self.fleet_ops4.rules.retained_footprints, self.map_depth, suits);
                if let Err(Some(shortage)) = asked
                    && production::says_unpaid_order(db.profile())
                {
                    self.events.push(SimEvent::StartRefused { by: *builder, shortage });
                }
                let ok = asked.is_ok();
                if ok {
                    self.clear_scripted(c.player, &[*builder]);
                    // As after a move order: the same site again starts the watch anew.
                    self.watchdog.remove(*builder);
                }
                if ok && self.production.is_deploying(*builder) {
                    // A craft sent to build drops its attack (SIM-36: the
                    // approach would otherwise steer it off its site).
                    self.weapons.stop_attack(&self.units, c.player, &[*builder]);
                }
                ok
            }
            Order::Attack { units, target } | Order::TacticalAttack { units, target } => {
                let Some(db) = self.content.clone() else { return false };
                // A craft without the COMBAT type bit refuses the order (Armada II family).
                let combat = self.with_combat_bit(&db, units);
                let units = &combat;
                if units.is_empty() {
                    return false;
                }
                let tactical = matches!(order, Order::TacticalAttack { .. })
                    && db.profile() == sta_content::Profile::Sta1Classic;
                let mut ok = self.weapons.order_attack(&db, &self.units, c.player, units, *target);
                // A craft without a regular weapon takes the order through its `missileDetonator`.
                let detonators: Vec<EntityId> = units.iter().copied().filter(|&id| {
                    !combat::weapons::takes_attack(&db, &self.units, c.player, id, *target)
                        && orders::missile_detonator::takes_attack(&db, &self.units, c.player, id, *target)
                }).collect();
                if !detonators.is_empty() && self.units.get(*target).is_some_and(combat::weapons::attackable) {
                    for &id in &detonators {
                        self.weapons.set_attack(id, *target);
                    }
                    ok = true;
                }
                if ok {
                    let takers: Vec<EntityId> = units.iter().copied().filter(|&id| combat::weapons::takes_attack(&db, &self.units, c.player, id, *target)
                        || detonators.contains(&id)).collect();
                    self.clear_scripted(c.player, &takers);
                    for &id in &takers {
                        self.a1_maneuvers.remove(id);
                    }
                    if tactical {
                        self.scripted.tactical_attack(&takers);
                    }
                    self.count_ally_attacks(&takers, *target);
                }
                // The attack replaces queued legs, mining and a pending build
                // site of the crafts that took it (SIM-36); the approach sets
                // the course.
                let took: Vec<EntityId> = units.iter().copied()
                    .filter(|&id| self.weapons.attack_of(id) == Some(*target) && self.unit(id).is_some_and(|u| u.orderable()))
                    .collect();
                // The new order clears each taker's team mark on its target (`combat::invalid_target`).
                self.clear_invalid_mark_on_order(&took, *target);
                for &id in &took {
                    self.movement.clear_waypoints(id);
                }
                if !took.is_empty() {
                    self.economy.cancel_keeping_node(self.content.as_deref(), &self.units, c.player, &took);
                    self.production.cancel(&db, &self.units, &mut self.economy, c.player, &took);
                }
                ok
            }
            Order::Cloak { units, on } => {
                let Some(db) = self.content.clone() else { return false };
                let eligible: Vec<_> = units.iter().copied().filter(|&id| {
                    !*on || self.cloak_researched(&db, id, None)
                }).collect();
                self.specials.order_cloak(&db, &self.units, c.player, &eligible, *on)
            }
            Order::Special { units, slot, target } => {
                let Some(db) = self.content.clone() else { return false };
                // The ships of a fusing weapon act together.
                if let Some(taken) = self.order_fusion(&db, c.player, units, *slot, *target) {
                    return taken;
                }
                let mut legacy = Vec::new();
                let mut accepted = false;
                let mut held = Vec::new();
                let cease_fire = self.fleet_cease_fire();
                let mut seen = std::collections::BTreeSet::new();
                // A bio pulse is one order to the whole selection (`specials::a2::bio_pulse`).
                let pulsing = self.at_bio_pulse_order(&db, units, *slot);
                if !pulsing.is_empty() && !(cease_fire && pulsing.iter().all(|&id| !self.ordered_special(&db, id, *slot)
                    .is_some_and(|(_, _, weapon)| weapon.fleet_policy.override_cease_fire)))
                {
                    let research = c.player.is_player() || specials::rules::a_commanded_special_asks_research(db.profile());
                    accepted |= self.order_bio_pulse(&db, c.player, &pulsing, *slot, *target, research);
                }
                for &id in units.iter().filter(|&&id| seen.insert(id) && !pulsing.contains(&id)) {
                    // A new special order ends a converted Mine attack (`economy::ships`).
                    if self.units.get(id).is_some_and(|u| !c.player.is_player() || u.owner == c.player) {
                        self.economy.end_ship_attacks(&[id]);
                    }
                    // `special_order_approach`: a new special order replaces one still closing in.
                    if db.features().special_order_approach && self.units.get(id).is_some_and(|u| !c.player.is_player() || u.owner == c.player) {
                        // Without a target it leaves an attack in its place (`orders::special_press`).
                        if *target == command::Target::None {
                            accepted |= self.drop_waiting_special(c.player, id);
                        } else if !c.player.is_player() && self.scripted.a1_special_pending(id) {
                            // A script's command replaces the craft's, taken or not: it does not fly on to the old target.
                            self.set_target(id, None);
                        }
                        self.scripted.drop_special_attack(id);
                    }
                    // A special order on an object to a `missileDetonator` craft becomes that weapon's
                    // order, as an attack order does (`orders::missile_detonator`).
                    if let command::Target::Entity(t) = *target && orders::missile_detonator::converts_special_order(&db, &self.units, c.player, id, t) {
                        accepted |= self.take_detonator_order(&db, c.player, id, t);
                        continue;
                    }
                    if cease_fire && !self.ordered_special(&db, id, *slot)
                        .is_some_and(|(_, _, weapon)| weapon.fleet_policy.override_cease_fire)
                    {
                        // Nothing fires. A press without a target still counts as one; an attack with a
                        // special turns into a stop while the cease-fire is on (executable, static).
                        accepted |= if *target == command::Target::None {
                            self.press_special(&db, c.player, id, *slot, false)
                        } else {
                            self.stop_special_under_cease_fire(&db, c, id, *slot, *target)
                        };
                        continue;
                    }
                    // A button resource weapon: the press switches it (Fleet Operations hooks).
                    if let Some(index) = self.units.get(id)
                        .filter(|u| (!c.player.is_player() || u.owner == c.player) && u.hull[0] > Fixed::ZERO && !u.is_unfinished())
                        .and_then(|u| db.unit(u.def))
                        .and_then(|def| specials::specials_indexed(&db, def).nth(usize::from(*slot)))
                        .and_then(|(index, kind, _)| (kind == specials::SpecialKind::Resource).then_some(index))
                    {
                        accepted |= self.toggle_resource_weapon(&db, id, index, *slot);
                        accepted |= *target == command::Target::None && self.press_special(&db, c.player, id, *slot, false);
                        continue;
                    }
                    // The engine stores the targeted order, and with it the special's `beneficial`,
                    // before it tries the cast (`LastSpecialBeneficial`).
                    if self.units.get(id).is_some_and(|u| !c.player.is_player() || u.owner == c.player) {
                        self.latch_commanded_special(&db, c.player, id, *slot, *target);
                    }
                    // A toggled special switched off in reach fires no shot ([`Sim::a2_toggle_refire`]).
                    // Out of reach the order is held whether or not the switch-off took or the
                    // special is ready: the order path asks neither (executable, static). Nor is it asked for
                    // research: the button takes a press on a weapon that is on without asking (static).
                    let refire = self.a2_toggle_refire(&db, id, *slot, *target);
                    let switch_off = refire && self.a2_special_in_reach(&db, id, *slot, *target);
                    // A script's order is a commanded special: it is not asked for research.
                    let cast = if c.player.is_player() {
                        self.pressed_a2_special(&db, c.player, id, *slot, *target)
                            .or_else(|| self.order_a1_special(&db, c.player, id, *slot, *target))
                    } else {
                        self.commanded_a2_special(&db, c.player, id, *slot, *target)
                            .or_else(|| self.commanded_a1_special(&db, c.player, id, *slot, *target))
                    };
                    match cast {
                        Some(true) if switch_off => {
                            accepted = true;
                            if let command::Target::Entity(t) = *target {
                                self.clear_invalid_mark_on_order(&[id], t);
                            }
                            if !self.mine_cast {
                                self.after_toggle_switch_off(&db, (c.player, c.seq), id, *slot, *target);
                            }
                        }
                        Some(true) => {
                            accepted = true;
                            // The new order clears the caster's team mark on its target before the
                            // cast may set it again (`combat::invalid_target`).
                            if let command::Target::Entity(t) = *target {
                                self.clear_invalid_mark_on_order(&[id], t);
                            }
                            // A converted Mine attack runs its own follow-up (`economy::ships`).
                            if !self.mine_cast {
                                self.after_commanded_special(&db, (c.player, c.seq), id, *slot, *target, false);
                            }
                        }
                        // `special_order_approach`: out of reach, the order is kept and the craft
                        // closes in. It replaces the craft's orders; without `warpEnable` it also
                        // ends the warp (a stop), with it the warp is left alone.
                        Some(false) if !self.mine_cast && (self.a2_special_wants_approach(&db, c.player, id, *slot, *target)
                            || refire && self.a2_special_hold_valid(&db, c.player, id, *slot, *target)
                            || *target != command::Target::None && self.take_unready_a2_special(&db, c.player, id, *slot, *target)) => {
                            // A station has no warp to end, and keeps what it builds, as under an attack order.
                            if self.special_warp_enabled(&db, id, *slot) || self.units.get(id).is_some_and(|u| u.kind == world::EntityKind::Station) {
                                self.clear_orders_keeping_warp(c.player, id);
                                // It replaces the unit's work like an order that is no stop.
                                self.work_ends_after_order(c.player, &Order::AttackAny { units: vec![id] });
                            } else {
                                self.apply_inner_order(c.player, c.seq, Order::Stop { units: vec![id] });
                            }
                            self.hold_a2_special(&db, id, *slot, *target);
                            held.push(id);
                            if let command::Target::Entity(t) = *target {
                                self.clear_invalid_mark_on_order(&[id], t);
                            }
                            accepted = true;
                        }
                        // A special without a target that cannot fire now: tried once, nothing waits.
                        Some(false) if !self.mine_cast && *target == command::Target::None => {
                            accepted |= self.take_unready_a2_special(&db, c.player, id, *slot, *target)
                                || self.press_special(&db, c.player, id, *slot, false);
                        }
                        Some(false) => {}
                        None if self.cloak_researched(&db, id, Some(*slot)) => legacy.push(id),
                        None => {}
                    }
                }
                // The held order replaced the move of every caster, so they leave their group together.
                self.leave_groups(&held);
                if legacy.is_empty() {
                    return accepted;
                }
                let mut toggled = false;
                let mut refused = Vec::new();
                for &id in &legacy {
                    let took = self.weapons.order_special(self.clock, &db, &self.units, &mut self.specials, &mut self.rng, &mut self.events, c.player, &[id], *slot);
                    if took {
                        self.after_commanded_special(&db, (c.player, c.seq), id, *slot, *target, false);
                    } else {
                        refused.push(id);
                    }
                    toggled |= took;
                }
                accepted |= self.order_replacements(&db, c.player, &legacy, *slot, *target) || toggled;
                // The press reaches those whose weapon did not take it too (a replacement's new craft
                // took its orders over already).
                if *target == command::Target::None {
                    for id in refused {
                        accepted |= self.press_special(&db, c.player, id, *slot, false);
                    }
                }
                accepted
            }
            Order::SpecialPressed { units, slot } => self.apply_special_pressed(c.player, units, *slot),
            Order::A1SpecialAttack { caster, slot, target } => {
                self.order_a1_special_attack(c.player, *caster, *slot, *target)
            }
            Order::Autonomy { units, kind, level } => {
                self.autonomy_may_change(*kind) && self.autonomy.order(&self.units, c.player, units, *kind, *level)
            }
            Order::Patrol { .. }
            | Order::SearchAndDestroy { .. }
            | Order::Scout { .. }
            | Order::AttackAny { .. }
            | Order::AttackPoint { .. }
            | Order::TacticalAttackPoint { .. }
            | Order::MoveWarp { .. }
            | Order::Guard { .. }
            | Order::Follow { .. } => self.apply_scripted(c.player, order),
            Order::Colonize { units, planet } => self.apply_colonize(c.player, units, *planet),
            Order::Transport { units, target, attack } => {
                // A transport attack is refused from a craft without the COMBAT type bit too.
                let combat;
                let units = match self.content.clone() {
                    Some(db) if *attack => {
                        combat = self.with_combat_bit(&db, units);
                        &combat
                    }
                    _ => units,
                };
                !units.is_empty() && self.apply_transport(c.player, units, *target, *attack)
            }
            Order::StopTransport { units } => self.apply_stop_transport(c.player, units),
            Order::Rally { builders, at } => {
                let Some(db) = self.content.as_deref() else { return false };
                self.production.order_rally(db, &self.units, c.player, builders, *at)
            }
            Order::Repair { units, yard } => self.apply_repair(c.player, units, *yard, false),
            Order::PriorityRepair { units, yard } => self.apply_repair(c.player, units, *yard, true),
            Order::AttackMode { units, mode } => self.order_attack_mode(c.player, units, *mode),
            Order::RecycleResources { units, from } => self.recycle_resources(c.player, units, *from),
            Order::Decommission { units, yard } => self.apply_decommission(c.player, units, *yard),
            Order::Recrew { units, on } => self.order_recrew(c.player, units, *on),
            Order::Alert { units, level } => self.order_alert(c.player, units, *level),
            Order::Trade { units, action } => self.order_trade(c.player, units, *action),
            Order::CancelBuild { builder, slot, job } => {
                let Some(db) = self.content.as_deref() else { return false; };
                let Some(builder) = self.units.get(*builder).filter(|unit|
                    c.player.is_player() && unit.owner == c.player && !unit.flags.contains(view::UnitFlags::DYING)
                ) else { return false; };
                let Some((what, started)) = self.production.cancel_build(db, &self.units, &mut self.economy, builder, *slot, *job)
                else { return false; };
                if started {
                    self.events.push(SimEvent::BuildCancelled { builder: builder.id, what });
                }
                true
            }
        }
    }

    /// Move every unit one tick and close the tick with its view.
    fn advance(&mut self) -> TickOutput {
        // #1100: units whose dying phase ends on this tick leave first, before anything moves
        // or fires; their owners are checked for elimination with this tick's losses.
        let died = self.remove_dead();
        if self.content.is_none() {
            self.team_changes.clear();
        }
        if let Some(db) = self.content.clone() {
            self.step_a1_timers(&db);
        }
        self.step_replacement_holds();
        self.step_warp_ins();
        self.step_start_effects();
        self.refresh_ship_upgrades();
        self.hold_welding_builders();
        self.constrain_targets();
        self.step_files();
        self.watch_orders();
        // SIM-75: who is in which nebula, from the positions at the tick's start. Before the target
        // picks, which leave out what a nebula hides, and before the warp decisions: a cap that
        // leaves no room above impulse blocks warp (#1102).
        let nebulae = self.nebula_contents();
        let hidden = if nebulae.is_empty() { Vec::new() } else { self.nebula_hidden(&nebulae) };
        self.weapons.set_hidden(hidden.clone());
        // Before the assist: a freighter sent back to mining is no longer idle.
        self.resume_mining_when_idle();
        // The computer seats' red-alert pursuit comes before the assist in the idle routine.
        self.step_computer_pursuit();
        self.assist_idle();
        self.own_picks_leave_marked_enemies();
        self.step_green_flee();
        self.step_ai_retreat();
        self.step_scripted();
        self.stations_leave_derelicts();
        self.step_fighters();
        self.step_ferengi();
        let gravity_wells = self.gravity_wells();
        let nebulae = self.nebula_effects_skip_phased(nebulae);
        self.hold_nebula_systems(&nebulae);
        let mut speed_caps = if nebulae.is_empty() { Vec::new() } else { self.nebula_speed_caps(&nebulae) };
        // Armada II family freighters carrying latinum (`speedFractionCarryingLatinum`).
        if let Some(db) = self.content.as_deref() {
            self.economy.merge_latinum_speed_caps(db, &self.units, &mut speed_caps);
        }
        // A craft a cap holds still waits; the stuck-order watch counts the tick as progress.
        self.excuse_capped(&speed_caps);
        // #1483: before the approach, so a new attack order steers this tick.
        self.step_computer_engage(&hidden);
        // The enemies that replace attack orders' targets after a beneficial special, for the
        // approach and the weapons of this tick.
        let picks = match self.content.clone() {
            Some(db) => self.beneficial_picks(&db),
            None => Vec::new(),
        };
        self.weapons.set_beneficial_picks(picks);
        let mut plans = self.steer_attackers(&gravity_wells, &speed_caps);
        // Armada II family guards turning toward their enemy (`orders::guard`).
        plans.extend(self.guard_face_plans());
        // Fleet Operations fighters circling their carrier.
        plans.extend(self.fighter_plans());
        // Idle craft turning to the enemy they hold in their own pick (`movement::idle_facing`).
        plans.extend(self.idle_face_plans());
        plans.sort_by_key(|p| p.0);
        // Before routing and avoidance replace targets with detours.
        let gate_pairs = self.gate_pairs();
        self.follow_into_wormholes(&gate_pairs);
        let gate_goers = self.wormhole_goers(&gate_pairs);
        self.apply_formation_solo_targets();
        // Before routing: the displaced goal replaces the order's own (Armada II family).
        self.displace_move_goals();
        // The collision solids of this tick: resting, routing and steering change targets, not solids.
        let obstacles = self.obstacles();
        // Before resting, so that the first tick after a load works with the same places.
        self.nav.clear_goals = self.find_clear_goals(&obstacles);
        self.rest_at_taken_goals();
        let mut routed = self.route_orders(&gravity_wells, &plans);
        let followers = self.update_and_steer_formation_followers(&gravity_wells, &routed, &obstacles);
        routed.extend(followers);
        let held = self.steer_around(&obstacles, &routed, &speed_caps, &plans);
        self.brake_for_attack_detours(&mut plans);
        // Warp eligibility follows the aim this tick will actually use, including
        // temporary navigation and avoidance targets.
        let mut warps = self.steer_warp_moves(&gravity_wells, &speed_caps, &routed, &held);
        warps.extend(self.attack_point_plans());
        if !warps.is_empty() {
            plans.extend(warps);
            plans.sort_by_key(|p| p.0);
        }
        self.step_kinematics(&plans, &speed_caps, &held, &obstacles);
        // ADR 0011 G5: the followers filing behind their leader were read by the pace caps.
        self.nav.end_formation_trail();
        self.step_mine_arrays();
        self.drift_dying();
        self.restore_targets(held);
        self.restore_targets(routed);
        self.step_wormholes(&gate_goers, &gate_pairs);
        let fallen_into_wells = self.step_black_holes();
        self.separate_units();
        // #1482: the moving asteroid fields take their places before they push units out.
        self.belts.step(&mut self.regions);
        self.push_out_of_fields();
        if let Some(db) = self.content.clone() {
            let held = self.held_by_beams();
            production::orbit::step(&db, &mut self.units, &held);
            let race_modifiers: Vec<_> = self.players.iter().map(|p| (p.0, db.rules().race_mining_rate_modifier(self.seat_race(p.0).unwrap_or("")))).collect();
            self.economy.orbital_income(&db, &self.units, self.clock, &race_modifiers);
            self.step_shield_returns(&db);
            self.transports.expire(self.clock);
            let shields_off = if nebulae.is_empty() { Vec::new() } else { self.nebula_shields_enter(&db, &nebulae) };
            self.start_initial_cloaks(&db);
            combat::damage::recharge(&mut self.units, &db, &self.switches, &self.subsystems, &mut self.transports, &mut self.zero_shield_holds, self.clock, &self.specials, &self.nebula_shields);
            let nebula_holds = if nebulae.is_empty() { nebula::Holds::default() } else { self.nebula_systems(&db, &nebulae) };
            let mut shields_off = shields_off;
            shields_off.extend(self.a1_cloak_pools(&db));
            shields_off.sort_unstable();
            shields_off.dedup();
            self.a1_shield_returns(&db, &shields_off);
            self.a2_cloak_shields(&db);
            self.fleet_cloak_shields(&db);
            self.activate_team_change_weapons(&db);
            let cloak_from = self.events.len();
            let cloak_enhanced = self.specials.cloak_enhanced(&db, &self.units, self.clock, self.diplomacy());
            self.step_computer_cloaks(&db, &cloak_enhanced);
            self.decloak_attackers(&db, &cloak_enhanced);
            self.time_recloaks(&db);
            let unresearched = self.unresearched_cloaks(&db);
            self.specials.step(&mut self.units, &db, &self.subsystems, &mut self.events, &cloak_enhanced, &unresearched, self.clock);
            self.toggle_off_for_cloak(&db, cloak_from);
            self.forget_hits_of_cloakers(cloak_from);
            self.raise_alert_of_cloakers(cloak_from);
            let from = self.events.len();
            // The engine clears the invalid-target marks here, after its command processing and
            // before its ordnance update (`combat::invalid_target`).
            self.begin_invalid_marks(&db, &hidden);
            self.specials.set_ordnance_pass(self.warp_ins.ids());
            let mut lost = self.step_a2_specials(&db, &hidden);
            self.step_placed_storms(&db);
            self.step_death_rings(&db);
            lost.extend(died);
            lost.extend(fallen_into_wells);
            self.step_a1_ordnance(&db);
            self.step_missile_detonators(&db);
            self.step_threat_peaks(&db);
            self.step_automatic_specials(&db, &hidden, &nebula_holds.held);
            let mut held = if db.features().builder_hold_fire { self.production.builders_at_work() } else { Vec::new() };
            held.extend(self.scripted.holding_fire());
            // The missile controller's ram fires no regular weapon but a regular detonator
            // (`orders::missile_detonator`).
            let (missiles, sole) = self.missile_controller_fire(&db);
            held.extend(missiles);
            self.weapons.fire_only(sole);
            self.weapons.set_attack_points(self.scripted.attack_points());
            held.extend(self.beam_colony_orders(&db));
            if self.a2_gate_transit() {
                held.extend(self.wormhole_transit.transits.keys().copied());
            }
            held.extend(nebula_holds.held.iter().copied());
            held.extend(self.step_transport_attacks(&db));
            self.weapons.hold_fire(held);
            self.weapons.quiet_idle_fire(self.fighters_holding_idle_fire(&db));
            self.weapons.set_unordered(if combat::rules::an_attack_outlives_its_target(db.profile()) { self.scripted.attacking_without_a_target() } else { Vec::new() });
            let guard_fire = self.guard_fire_targets();
            self.weapons.set_guard_fire(guard_fire);
            let special_fire = self.special_fire_targets(&db);
            self.weapons.set_special_fire(special_fire);
            let crew_delay = self.crew_weapon_delays(&db);
            self.weapons.set_crew_delay(crew_delay);
            self.weapons.set_invalid_marks(self.invalid_targets.rows());
            let cease_fire = self.fleet_cease_fire();
            // The probes fired on earlier ticks fly on or go before this tick's launchers fire.
            self.specials.step_probes(&db, &self.units, self.clock);
            self.step_ordnance_effects(&db);
            let mut impact_rules = self.weapons.step_with_perception(self.clock, &self.units, &db, relations::Diplomacy::new(&self.players, &self.relations).with_unlike(&self.enemy_of_all), &self.appearance_factions, &self.perception, &mut self.specials, &self.nebula_shields, &self.subsystems, &mut self.rng, &self.switches, &mut self.alerts, &mut self.events, &mut self.nav.sight, combat::targeting::Derelicts::of(&self.subsystems, &self.attrs, &self.ai_seats, &self.idle_seats), cease_fire, self.bounds);
            self.seed_first_waits(&db);
            self.hold_weapon_waits(db.profile());
            for shot in self.weapons.take_landings() {
                self.land_ordnance_effect(&db, shot.weapon, shot.shooter, shot.landing);
            }
            let blast_hits = std::mem::take(&mut self.specials.a2.blast_hits);
            if !blast_hits.is_empty() {
                impact_rules.extend(blast_hits.into_iter().map(|(index, law, credit, at)| (index, combat::damage::ImpactRule::Blast(law, credit, at))));
                impact_rules.sort_by_key(|row| row.0);
            }
            self.reflect_special_hits(&db, from, &impact_rules);
            self.record_engagement(from);
            self.record_enemy_hits(from);
            self.record_last_attackers(from);
            self.follow_regular_detonator_shots(&db, from);
            self.finish_invalid_marks(&db, from);
            // An attack whose target is gone leaves no course behind (SIM-36).
            for id in self.weapons.take_ended() {
                if self.attack_goes_on(id) {
                    self.scripted.attack_on_without_a_target(id);
                }
                if let Some(u) = self.units.get_mut(id).filter(|u| u.kind == EntityKind::Craft) {
                    u.target = None;
                }
                self.approach_warp.end(id);
            }
            // Pause station recovery for incoming positive hits, including
            // casualty hits whose final hull-damage event may become zero.
            self.recrew.note_hits(&self.units, &db, &self.events[from..], self.clock);
            // Armada I ends an attack when its target loses its last crew to a hit.
            // A new attack can still be ordered against a unit that was already derelict.
            let mut crewed_targets = Vec::new();
            if db.profile() == sta_content::Profile::Sta1Classic {
                crewed_targets.extend(self.events[from..].iter().filter_map(|event| match event {
                    SimEvent::Hit { target, .. }
                        if !self.subsystems.get(*target).is_some_and(|row| row.derelict) => Some(*target),
                    _ => None,
                }));
                crewed_targets.sort_unstable();
                crewed_targets.dedup();
            }
            let hits_on_dying = self.hits_on_dying(&db, from);
            let upgrades = ship_upgrades::ShipUpgrades::collect(&db, &self.units);
            let mut casualties = combat::casualty::Ctx { upgrades: &upgrades, subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, holds: Some(crate::system_holds::SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }) };
            let mut killed = combat::damage::apply(&mut self.units, &db, &mut self.events, from, &mut casualties, &mut self.zero_shield_holds, self.clock, &self.specials, &impact_rules);
            for target in crewed_targets {
                if self.subsystems.get(target).is_some_and(|row| row.derelict) {
                    self.a1_drop_attacks_on(target);
                }
            }
            self.apply_uni_ordnance(&db, from);
            self.land_hit_effects(&db, from);
            self.nebula_voices(&db, &nebulae);
            if !nebulae.is_empty() {
                killed.extend(self.nebula_damage(&db, &nebulae));
            }
            // A nebula whose timer ran out goes at the end of its update: its effects of this update
            // (taken from the grid before anything moves) have applied (read from the executables, static).
            self.step_nebula_lifetimes();
            // #1100: hits on units already dying shorten their phase; this tick's kills start
            // theirs under `dying_phase` and are removed when it ends, the others now.
            self.shorten_dying(&hits_on_dying);
            self.credit_last_attackers(&mut killed);
            let killed = self.start_dying(&db, killed);
            // Pulses and arrivals after the hits, before the latch upkeep (SIM-46).
            self.step_transports();
            self.step_recrew();
            self.auto_repair();
            self.step_repairs();
            self.step_passive_repair(&db);
            self.step_recycles();
            let mut casualties = combat::casualty::Ctx { upgrades: &upgrades, subsystems: &mut self.subsystems, rng: &mut self.rng, switches: &self.switches, colonies: &mut self.colonies, holds: Some(crate::system_holds::SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }) };
            combat::casualty::step(&mut self.units, &db, &mut casualties);
            let mut life_support_off = nebula_holds.life_support_off;
            life_support_off.extend(self.specials.a2_disabled_units().filter(|&id| {
                self.specials.a2_held(id, command::Subsystem::LifeSupport, self.clock)
            }));
            life_support_off.sort_unstable();
            life_support_off.dedup();
            combat::casualty::nebula_life_support(&mut self.units, &db, &mut casualties, &life_support_off);
            for (id, by) in killed {
                if let Some(unit) = self.units.get(id).filter(|u| {
                    !db.profile().has_fo_hook() || victory::Victory::counts_as_asset(Some(&db), u)
                }) {
                    lost.push(unit.owner);
                    lost.extend(self.specials.temporarily_controlled_by(unit, self.clock));
                }
                self.despawn(id, by);
            }
            self.specials.react(&mut self.units, &db, &mut self.events, from);
            self.time_recloaks(&db);
            self.resolve_owner_changes();
            self.step_rank_promotions(&db);
            self.drop_weapons_gone_down(&db);
            self.eliminate_lost_seats(lost);
        }
        self.step_colonies();
        self.step_last_races();
        let colony_crew = self.content.as_deref().map(|db| self.colony_crew_income(db)).unwrap_or_default();
        if let Some(db) = self.content.clone() {
            self.step_ship_attacks(&db);
        }
        if let Some(content) = self.content.clone() {
            let db = &content;
            let computer_seats = self.computer_seats();
            let mut paused = self.specials.skipped_updates(db.profile(), self.clock);
            // A craft in a gate's queue flies the gate's spline and does no work.
            paused.extend(self.wormhole_transit.craft());
            paused.sort_unstable();
            let (closed, solids) = (self.stations_closed_to_freight(), self.obstacles());
            let world = economy::ChoiceWorld {
                computer_seats: &computer_seats,
                diplomacy: relations::Diplomacy::new(&self.players, &self.relations),
                subsystems: &self.subsystems,
                bounds: self.bounds,
                paused: &paused,
                closed: &closed,
                solids: &solids,
            };
            self.economy.step(&mut self.units, db, &self.attrs, self.clock, &self.confinement, world, &mut self.rng, &mut self.events);
            self.economy.step_trade(&mut self.units, economy::trade::TradeRules(db, &self.attrs),
                economy::trade::TradeStep { tick: self.clock, bounds: self.bounds, ferengi: &self.ferengi, production: &self.production, paused: &paused }, &mut self.rng);
            self.freight_through_gates();
            self.step_resource_weapons(db);
            self.economy.step_crew(&self.units, db, &self.attrs, self.clock, &colony_crew);
            let from = self.events.len();
            self.production.update_research_poses(db, &mut self.units);
            let tech = tech::BuildContext {
                diplomacy: relations::Diplomacy::new(&self.players, &self.relations),
                attrs: &self.attrs,
                factions: &self.appearance_factions,
                victory: self.objectives.seats(),
                ai_seats: &self.ai_seats,
                plan_skips_tech: &self.plan_skips_tech,
            };
            let combat_band = self.combat_band();
            let completed = self.production.step(
                &mut self.units, db, &mut self.economy, &mut self.events, &mut self.confinement, self.bounds, tech, &self.ranks,
                |id| self.specials.stasis(id, self.clock) || self.dying.contains(id),
                |id| self.specials.repeat_build_active(db, id),
                |id| self.specials.build_boost(db, id, self.clock),
                self.clock,
                combat_band,
            );
            for old in completed.replaced_pods {
                self.retire(old);
            }
            self.inherit_builder_races(from, &completed.weld_starts, &completed.welds_done);
            self.inherit_station_races(&completed.free_units);
            self.grant_officer_cap_bonuses(from);
            if let Some(db) = self.content.clone() { self.fleet_built(&db, from); }
            let built: Vec<EntityId> = self.events[from..].iter().filter_map(|e| match e { SimEvent::Spawned { id } => Some(*id), _ => None }).collect();
            for id in built {
                if let (Some(db), Some(unit)) = (self.content.as_deref(), self.units.get(id)) {
                    self.ferengi.register(db, unit);
                }
                self.absent_systems_off(id);
                self.default_autonomy(id);
                self.default_alert(id);
                self.register_fleet_cloak(id);
                self.register_fleet_perception(id);
                self.take_class_label(id);
                // A station is made when its weld ends (`Entity::is_unfinished`), its weapons with it.
                if self.units.get(id).is_some_and(|unit| !unit.is_unfinished()) {
                    self.register_lifecycle(id);
                }
            }
            for &id in &completed.welds_done {
                self.register_lifecycle(id);
            }
            // Apply producer settings after the class defaults.
            self.inherit_builder_ai(from, completed.free_units);
            self.cloak_built_units(from);
            for (unit, yard, exit) in completed.launches {
                self.repairs.launch(unit, yard, exit);
            }
            for (unit, rally) in completed.gate_rallies {
                self.movement.set_waypoints(unit, vec![rally]);
            }
            for (source, product) in completed.refit_products {
                self.autonomy.copy_to(source, product);
                let name = self.handed_on_craft_name(source).unwrap_or_default();
                self.set_craft_name(product, &name);
                self.weapons.retarget_replacement_shots(db, &self.units, source, product);
                self.retire(source);
                self.events.push(SimEvent::Replaced { old: source, new: product, select: true });
            }
            for (builder, product) in completed.replaced_builders {
                self.autonomy.copy_to(builder, product);
                // An evolver names what it turns into, but for Roots, whose engine leaves that out
                // (read from the executables, static).
                if db.profile() != sta_content::Profile::Fo4
                    && self.units.get(builder).and_then(|unit| db.unit(unit.def)).is_some_and(sta_content::UnitDef::is_evolver)
                {
                    let name = self.carried_craft_name(builder).unwrap_or_default();
                    self.set_craft_name(product, &name);
                }
                if self.units.get(product).is_some_and(|unit| unit.kind == world::EntityKind::Craft) {
                    self.weapons.retarget_replacement_shots(db, &self.units, builder, product);
                }
                if self.units.get(builder).and_then(|unit| db.unit(unit.def)).is_some_and(sta_content::UnitDef::is_evolver) {
                    self.events.push(SimEvent::Transformed { old: vec![builder], new: vec![product], how: sta_content::def::LogOrigin::Evolved });
                }
                self.finish_replaced_builder(builder);
                self.events.push(SimEvent::Replaced { old: builder, new: product, select: true });
            }
        }
        self.end_orders_out_of_reach();
        self.hold_welding_builders();
        self.advance_courses();
        self.prune_groups();
        self.constrain_targets();
        self.refresh_ship_upgrades();
        self.step_match_flags();
        self.step_defended_planets();
        // After every rule of the tick that takes a seat out, so that a stranded ally is not among the
        // winners for a tick.
        self.check_stranded_seats();
        self.check_collect_latinum();
        self.check_planet_majority();
        self.check_assault();
        self.end_tick()
    }

    /// Counts the tick and hands out its view and events.
    fn end_tick(&mut self) -> TickOutput {
        self.end_attacks_on_lost_crews();
        // Script-written fields of units that are dying or gone go with them.
        self.script_objects.retain_live(&self.units);
        self.script_draw.retain_live(&self.units);
        self.settle_script_fields();
        self.forget_effect_objects();
        self.free_protected_engines();
        self.assign_craft_names();
        self.check_armada_one_victory();
        self.tick += 1;
        if !self.script_paused {
            self.clock += 1;
        }
        // The view's sight, from the memo where nothing the sensor pass reads has changed since
        // the weapons step of this tick (#1017).
        let sight = sensors::compute_memo(&mut self.nav.sight, &self.units, self.content.as_deref(), relations::Diplomacy::new(&self.players, &self.relations), &self.specials, &self.subsystems, self.clock, self.bounds);
        // The Armada II family's freighters pick only nodes their team has seen (`economy::node_choice`).
        if self.content.as_deref().is_some_and(economy::picks_in_step) {
            self.economy.record_seen(&sight.own, &self.units);
            if self.match_switches.all_nodes_seen {
                self.economy.mark_all_seen(&self.units, &self.players);
            }
        }
        let map = self.nav.sight.sight_map();
        TickOutput { view: Arc::new(self.build_view_with(sight, map)), events: std::mem::take(&mut self.events) }
    }

    /// Live actors plus the officers reserved by admitted, unfinished builds
    /// (SIM-26, [`production::officers`]).
    fn officer_census(&self, player: PlayerId) -> Fixed {
        let Some(db) = self.content.as_deref() else { return Fixed::ZERO };
        let census = self.production.officer_census(&self.units, db, player);
        Fixed::from_bits(census.to_bits().saturating_add(self.economy.officer_adjust(player).to_bits()))
    }

    fn officer_limit(&self, player: PlayerId) -> Option<Fixed> {
        match self.content.as_deref() {
            Some(db) => self.production.officer_limit(&self.units, db, &self.economy, player),
            None => self.economy.officer_limit(player),
        }
    }

    /// Production presentation at the current tick, derived from saved state.
    pub fn production_view(&self) -> Vec<production::view::ProductionView> {
        self.content.as_deref().map_or_else(Vec::new, |db| self.production.view(db, &self.units))
    }

    /// Read-only amounts left in the resource nodes (UI-48).
    pub fn node_view(&self) -> Vec<economy::view::NodeView> {
        self.content.as_deref().map_or_else(Vec::new, |db| self.economy.node_view(db, &self.units))
    }

    /// The weapons that wait before their next shot, for the pictures on a selected ship's card.
    pub fn weapon_waits(&self) -> Vec<combat::weapons::WeaponWait> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let mut rows = self.weapons.wait_rows(self.clock, db, &self.units);
        // A special keeps its waits after the first one with the specials, a replacement weapon with the replacements.
        for wait in self.special_waits(db) {
            if !rows.iter().any(|row| (row.unit, row.mount) == (wait.unit, wait.mount)) {
                rows.push(wait);
            }
        }
        rows
    }

    /// Read-only cargo and hold capacity for live mining craft.
    pub fn cargo_view(&self) -> Vec<economy::view::CargoView> {
        self.content.as_deref().map_or_else(Vec::new, |db| self.economy.cargo_view(db, &self.units))
    }

    fn build_view(&self) -> WorldView {
        let (sight, map) = sensors::compute_with_map(&self.units, self.content.as_deref(), self.diplomacy(), &self.specials, &self.subsystems, self.clock, self.bounds);
        self.build_view_with(sight, map)
    }

    /// The view of the present state, given what each seat sees and the discs it sees the ground
    /// through (the sensor pass on this state).
    fn build_view_with(&self, sight: sensors::Passes, map: sensors::SightMap) -> WorldView {
        let sensors::Passes { shared: mut visibility, own: mut scanned } = sight;
        // `hidden = 1` objects (start pods, faction objects, map markers) stay in
        // `units` for scripts, but no player sees or picks them (`EntityKind::hidden`).
        // Only the view changes: state and digest do not.
        let mut hidden: Vec<EntityId> = Vec::new();
        let docked = self.economy.docked_stations(&self.units);
        let repair_docks = self.repairs.docked_yards();
        let units = self.units.iter().map(|entity| {
            let mut view = entity.view();
            if self.wormhole_transit.is_stuffed(entity.id)
                || self.content.as_deref().and_then(|db| db.unit(entity.def)).is_some_and(EntityKind::hidden)
            {
                hidden.push(entity.id);
                view.flags = view.flags.with(view::UnitFlags::SELECTABLE, false);
            }
            // #1100: a dying unit is deselected and cannot be picked (measured, once).
            if self.dying.contains(entity.id) {
                view.flags = view.flags.with(view::UnitFlags::SELECTABLE, false);
            }
            view.flags = view.flags.with(view::UnitFlags::BUILDING, self.production.is_welding(entity.id));
            view.flags = view.flags.with(view::UnitFlags::DOCKED, docked.contains(&entity.id) || repair_docks.binary_search(&entity.id).is_ok());
            if self.specials.shields_held(entity.id, self.clock) {
                for pool in &mut view.shields { pool[0] = Fixed::ZERO; }
            }
            if self.specials.engines_held(entity.id, self.clock) {
                view.flags = view.flags | view::UnitFlags::ENGINES_OFF;
            }
            if self.specials.a2_held(entity.id, command::Subsystem::Weapons, self.clock) {
                view.flags = view.flags | view::UnitFlags::WEAPONS_OFF;
            }
            if matches!(entity.kind, EntityKind::Craft | EntityKind::Station) {
                // #2400: without a controller the engine answers high movement and the lowest
                // special-weapon autonomy (read from the executable, static; `controller`).
                view.autonomy = Some(if self.without_controller(entity.id) { [2, 0] } else { self.autonomy.levels(entity.id) });
            }
            view.energy = self.specials.energy_of(entity.id).and_then(|now| {
                self.content.as_deref()
                    .and_then(|db| db.unit(entity.def))
                    .and_then(|def| self.specials.pool(entity.id, def))
                    .map(|def| [now, def.max])
            });
            view
        }).collect();
        let players: Vec<PlayerView> = self
            .players
            .iter()
            .map(|&(id, team)| PlayerView {
                id,
                team,
                resources: self.economy.stock_of(id),
                officers: self.officer_limit(id).map_or([Fixed::ZERO; 2], |limit| [self.officer_census(id), limit]),
                crew: self.economy.crew_of(id),
                eliminated: self.is_eliminated(id),
                relations: self
                    .players
                    .iter()
                    .filter(|o| o.0 != id)
                    .map(|&(o, _)| (o, self.diplomacy().view(id, o)))
                    .collect(),
            })
            .collect();
        if !hidden.is_empty() {
            // Both lists ascend by id.
            for (_, seen) in visibility.iter_mut().chain(&mut scanned) {
                seen.retain(|id| hidden.binary_search(id).is_err());
            }
        }
        let perceived_owners = self.perception.iter().map(|(id, &owner)| (id, owner)).collect();
        let real_owners = self.specials.real_owners(&self.units);
        let mut dock_queued: Vec<EntityId> = self.economy.queued_at_berths(&self.units).collect();
        if let Some(db) = self.content.as_deref() {
            dock_queued.extend(self.repairs.queued_ships(db, &self.units));
        }
        dock_queued.sort_unstable();
        dock_queued.dedup();
        let active_point_defence = self.content.as_deref().map_or_else(Vec::new, |db| self.weapons.active_point_defence(db, &self.units));
        let (wormhole_gates, transit_rows) = self.wormhole_view();
        let sensor_range_overrides = self.units.iter().filter_map(|u| {
            sensors::range_override(u, self.content.as_deref(), &self.subsystems, &self.specials, self.clock)
                .map(|range| (u.id, range))
        }).collect();
        let ammunition = self.content.as_deref().map_or_else(view::AmmunitionView::default, |db| self.weapons.ammunition.view(&self.units, db));
        let mut construction_counts = std::collections::BTreeMap::new();
        // A text tree has no limits of its own, but a unit's `fleetCapFile` counts builds in progress there as well.
        if let Some(db) = self.content.as_deref().filter(|db| db.tech_tree().is_some()) {
            for key in self.production.constructions(db, &self.units) {
                *construction_counts.entry(key).or_insert(0) += 1;
            }
        }
        let construction_counts = construction_counts.into_iter().collect();
        let aura_rows = self.content.as_deref().map(|db| {
            self.specials.aura_rows(db, &self.units, self.clock, self.diplomacy())
        }).unwrap_or_default();
        let effect_bar_rows = self.content.as_deref().map(|db| self.specials.effect_bar_rows(db, self.clock)).unwrap_or_default();
        let ai_retreating = self.flying_to_retreat_spots();
        let mut view = WorldView { armada_one_victory: self.objectives.seats().armada_one, mission_cargo: self.mission_cargo_view(), mission_objects: self.mission_objects_view(), construction_counts, ammunition, allied_repair_yards: self.fleet_ops4.ally_yards.iter().copied().collect(), ai_seats: self.ai_seats.clone(), cost_rules: self.economy.cost_rule_rows(players.iter().map(|p| p.id)), ai_retreating, trip_marked: self.repairs.trip_mark_rows().to_vec(), launching_yards: self.repairs.launching_yards(), recycled_at_yard: self.recycles.started_at_yard(), yard_takes: self.yard_takes_rows(), tick: self.tick, clock: self.clock, digest: self.digest(), units, players, collect_latinum: self.objectives.collect_latinum().cloned(), match_flags: self.objectives.match_flag_view(), a1_hero_flags: self.a1_hero_flags_view(), planet_majority: self.objectives.planet_majority().cloned(), defended_planets: self.objectives.defended_planets().to_vec(), assault: self.objectives.assault().cloned(), trade_display: self.economy.trade_display(), disabled_map_lights: self.disabled_map_lights.iter().cloned().collect(), visibility, scanned, sight: Some(map), sensor_range_overrides, perceived_owners, real_owners, dock_queued, retained_footprints: self.fleet_ops4.rules.retained_footprints.clone(), cease_fire_until: self.fleet_ops4.rules.cease_fire_until, refit_log: self.fleet_ops4.rules.refit_log.values().copied().collect(), gone_objects: self.gone_objects.rows(), appearance: self.appearance_view(), colonies: self.colony_views(), attrs: crate::attrs::AttrsView { names: self.switches.names(), seats: self.seat_views(), impulse: self.impulse_overrides(), warp: self.warp_overrides(), alerts: self.alerts.levels(), enemy_hit: self.alerts.hits(), ally_attacks: self.alerts.ally_rows().to_vec(), special_forces: self.switches.special_forces(), mission_switches: self.mission_switches, game_speed: self.game_speed_setting, match_warp_off: self.match_warp_off, map_depth: self.map_depth, build_time_factor: self.production.build_time_factor(), move_modes: self.groups.move_mode_rows(), attack_modes: self.attack_modes.iter().map(|(id, mode)| (id, *mode)).collect(), priority_repairs: self.repairs.priority_rows().to_vec(), a1_order_modes: self.a1_order_modes(), held_systems: self.held_system_rows(), mending_systems: self.mending_system_rows(), service_pace: self.service_pace_rows(), group_targets: self.groups.target_rows(&self.units, crate::group::a1::is_a1_profile(self.content.as_deref())), latinum_traded: self.economy.latinum_traded_rows(), order_rows: self.order_rows(), under_way: self.under_way(), ..self.attrs.view() }, active_point_defence, effect_bar_rows, recrewing: self.recrew.active_ids(), a1_specials: self.specials.effect_view(self.clock, &self.units, self.content.as_deref(), &self.subsystems), warp_rows: self.warp_rows(), craft_names: self.craft_names.rows(), cloak_rows: self.specials.cloak_rows(self.content.as_deref(), &self.units), beam_rows: self.weapons.beam_rows(), shot_rows: self.shot_rows(), region_rows: self.region_states.rows().collect(), transport_rows: self.transports.pairs().collect(), wormhole_gates, transit_rows, field_centres: self.belts.centres(&self.regions), aura_rows, producer_rows: self.producer_rows(), script_reads: self.script_reads_view(), target_tests: self.target_tests_view(), refits: self.production.refit_destinations() };
        if let Some(db) = self.content.as_deref() {
            view.a1_specials.cloak_enhanced = self.specials.cloak_enhanced(db, &self.units, self.clock, self.diplomacy());
        }
        self.to_view_time(&mut view);
        view
    }

    /// FNV-1a over all simulation state, for desync detection. The content
    /// hash goes in first, so tick 0's digest already tells peers with
    /// different content apart (S5), and every later one carries it.
    pub fn digest(&self) -> u64 {
        self.digest_with_content_hash(self.content.as_ref().map_or(0, |c| c.hash()))
    }

    /// [`Sim::digest`] with `content_hash` in place of the content's: lets
    /// tests compare state against goldens recorded under an older content
    /// hash scheme (CON-35 changed every content hash, not the state).
    pub(crate) fn digest_with_content_hash(&self, content_hash: u64) -> u64 {
        self.digest_with_cloak_tables(content_hash, self.hash_fleet_cloak())
    }

    // Every supported journal older than format 40 predates the name draw.
    fn hash_fleet_cloak(&self) -> bool {
        !self
            .content
            .as_ref()
            .is_some_and(|db| db.rules().pre_name_journal())
    }

    fn digest_with_cloak_tables(&self, content_hash: u64, include_fleet_cloak: bool) -> u64 {
        let mut h = Fnv::new();
        h.u64(self.tick);
        h.u64(self.rng.0);
        h.u64(content_hash);
        h.u64(self.players.len() as u64);
        for &(p, t) in &self.players {
            h.u64(p.0 as u64);
            h.u64(t.0 as u64);
        }
        if !self.ai_seats.is_empty() {
            h.str("ai_seats");
            h.u64(self.ai_seats.len() as u64);
            for p in &self.ai_seats {
                h.u64(p.0 as u64);
            }
        }
        self.hash_idle_seats(&mut h);
        self.hash_plan_skips_tech(&mut h);
        self.base_sites.hash_into(&mut h);
        self.hash_ai_team(&mut h);
        self.units.hash_into(&mut h);
        self.movement.hash_into(&mut h);
        self.groups.hash_into(&mut h);
        self.hash_directors_cut(&mut h);
        self.hash_match_warp(&mut h);
        self.hash_match_switches(&mut h);
        self.hash_map_depth(&mut h);
        if !self.approach_warp.is_empty() {
            self.approach_warp.hash_into(&mut h);
        }
        if !self.engagement.is_empty() {
            self.engagement.hash_into(&mut h);
        }
        if !self.invalid_targets.is_empty() {
            self.invalid_targets.hash_into(&mut h);
        }
        if !self.enemy_of_all.is_empty() {
            self.enemy_of_all.hash_into(&mut h);
        }
        if !self.last_special_beneficial.is_empty() {
            self.last_special_beneficial.hash_into(&mut h);
        }
        h.u64(self.labels.len() as u64);
        for (id, label) in self.labels.iter() {
            h.u64(id.0 as u64);
            h.str(label);
        }
        if !self.craft_names.is_empty() {
            self.craft_names.hash_into(&mut h);
        }
        if !self.weapons.is_empty() {
            self.weapons.hash_into(&mut h);
        }
        if !self.economy.is_empty() {
            self.economy.hash_into(&mut h);
        }
        if self.production.has_digest_state() {
            self.production.hash_into(&mut h);
        }
        self.production.hash_build_time(&mut h);
        self.production.hash_memory(&mut h);
        self.objectives.hash_into(&mut h);
        if !self.disabled_map_lights.is_empty() {
            h.str("disabled-map-lights");
            h.u64(self.disabled_map_lights.len() as u64);
            for label in &self.disabled_map_lights {
                h.str(label);
            }
        }
        self.objectives.hash_planet_majority(&mut h);
        if !self.specials.is_empty() {
            self.specials.hash_into(&mut h, include_fleet_cloak);
        }
        self.automatic_specials.hash_into(&mut h);
        self.threat_peaks.hash_into(&mut h);
        self.retreat_spots.hash_into(&mut h);
        self.over_stations.hash_into(&mut h);
        self.death_rings.hash_into(&mut h);
        self.confinement.hash_into(&mut h);
        if !self.autonomy.is_empty() {
            self.autonomy.hash_into(&mut h);
        }
        self.hash_attack_modes(&mut h);
        self.ferengi.hash_into(&mut h);
        if !self.perception.is_empty() {
            h.str("perceived-team-v1");
            h.u64(self.perception.len() as u64);
            for (id, owner) in self.perception.iter() {
                h.u64(id.0 as u64);
                h.u64(owner.0 as u64);
            }
        }
        if !self.start_effects.is_empty() {
            self.start_effects.hash_into(&mut h);
        }
        if !self.replacements.is_empty() {
            self.replacements.hash_into(&mut h);
        }
        if !self.warp_ins.is_empty() {
            self.warp_ins.hash_into(&mut h);
        }
        self.ranks.hash_into(&mut h);
        self.fleet_ops4.hash_into(&mut h);
        self.black_hole_drift.hash_into(&mut h);
        if !self.subsystems.is_empty() {
            self.subsystems.hash_into(&mut h);
        }
        if !self.zero_shield_holds.is_empty() {
            self.zero_shield_holds.hash_into(&mut h);
        }
        // #1100: the dying phases (nothing is hashed without any).
        if !self.dying.is_empty() {
            self.dying.hash_into(&mut h);
        }
        if !self.gone_objects.is_empty() {
            self.gone_objects.hash_into(&mut h);
        }
        if !self.scripted.is_empty() {
            self.scripted.hash_into(&mut h);
        }
        self.a1_exploration.hash_into(&mut h);
        self.scout_plans.hash_into(&mut h);
        if !self.switches.is_empty() {
            self.switches.hash_into(&mut h);
        }
        if !self.relations.is_empty() {
            self.relations.hash_into(&mut h);
        }
        if !self.attrs.is_empty() {
            self.attrs.hash_into(&mut h);
        }
        // SIM-30: population and colonizing orders (nothing is hashed without colony state).
        if !self.colonies.is_empty() {
            self.colonies.hash_into(&mut h);
        }
        // LUA-31: scripted warp speeds (nothing is hashed without an override).
        self.hash_warp_overrides(&mut h);
        // LUA-41: the mission switches (nothing is hashed at the default).
        self.mission_switches.hash_into(&mut h);
        self.hash_script_pause(&mut h);
        // SIM-46: transporter orders, parties in flight, shield holds (nothing is hashed without them).
        if !self.transports.is_empty() {
            self.transports.hash_into(&mut h);
        }
        self.nebula_shields.hash_into(&mut h);
        // LUA-32: alert levels, enemy hits (while a level exists) and ally attack counters.
        self.alerts.hash_into(&mut h);
        let crew_count = self.units.iter().filter(|unit| unit.crew.is_some()).count();
        if crew_count != 0 {
            h.str("unit-crew-v1");
            h.u64(crew_count as u64);
            for unit in self.units.iter() {
                if let Some([now, max]) = unit.crew {
                    h.u64(unit.id.0 as u64);
                    h.fixed(now);
                    h.fixed(max);
                }
            }
        }
        // #1482: Armada I asteroid belts (nothing is hashed on a map without one).
        self.belts.hash_into(&mut h, &self.regions);
        // #2004: Armada II family mine arrays (nothing is hashed without one).
        self.mine_arrays.hash_into(&mut h);
        // #2028: engine fields missions wrote (nothing is hashed before one is).
        self.script_objects.hash_into(&mut h);
        self.craft_systems.hash_into(&mut h);
        self.script_draw.hash_into(&mut h);
        self.last_races.hash_into(&mut h);
        self.hash_script_fields(&mut h);
        // The script's game-speed setting (nothing is hashed before a script sets one).
        if let Some(setting) = self.game_speed_setting {
            h.str("script-game-speed-v1");
            h.u64(u64::from(setting));
        }
        // What the section digests held and this one did not: peers compare this digest each turn, so two games that
        // differed in a yard's line, a recycling, a recrewing, a gate's link or a moved nebula alone ran on unnoticed
        // until a hull or a position followed. Each hashes nothing while it is empty.
        if !self.recrew.is_empty() {
            self.recrew.hash_into(&mut h);
        }
        if !self.repairs.is_empty() {
            self.repairs.hash_into(&mut h);
        }
        self.repairs.hash_unreached(&mut h);
        self.watchdog.hash_picks(&mut h);
        self.repairs.hash_trip_marks(&mut h);
        self.recycles.hash_into(&mut h);
        self.wormhole_links.hash_into(&mut h);
        self.region_states.hash_into(&mut h);
        self.wormhole_transit.hash_into(&mut h);
        h.0
    }
}

impl WorldSource for Sim {
    fn supports_placement_edits(&self) -> bool {
        self.content.is_some()
    }

    fn edit_placement(&mut self, edit: source::PlacementEdit) -> Option<EntityId> {
        use source::PlacementEdit;

        let id = match edit {
            PlacementEdit::Place { def, owner, at } => {
                let defn = self.content.as_ref()?.unit(def)?;
                if !source::editable_placement(defn) {
                    return None;
                }
                let id = self.spawn_unqueued_def(def, owner, at, (Fixed::ZERO, Fixed::ONE))?;
                self.refresh_ship_upgrades();
                // Map placements enter at rest with no construction callback or spawn effect.
                self.events.retain(|event| !matches!(event, SimEvent::Spawned { id: spawned } if *spawned == id));
                id
            }
            PlacementEdit::Transform { id, at, quarter_turns } => {
                let unit = self.units.get_mut(id)?;
                if !self.content.as_ref()?.unit(unit.def).is_some_and(source::editable_placement)
                    || unit.progress.is_some()
                    || unit.flags.contains(view::UnitFlags::DYING)
                    || unit.flags.contains(view::UnitFlags::DOCKED)
                {
                    return None;
                }
                unit.pos = at;
                let (x, z) = unit.heading;
                unit.heading = match quarter_turns.rem_euclid(4) {
                    1 => (z, -x),
                    2 => (-x, -z),
                    3 => (-z, x),
                    _ => (x, z),
                };
                unit.target = None;
                unit.speed = Fixed::ZERO;
                unit.omega = Fixed::ZERO;
                self.movement.clear(id);
                self.leave_group(id);
                id
            }
            PlacementEdit::Inspect(inspection) => {
                return self.inspect_placement(*inspection);
            }
            PlacementEdit::Remove(id) => {
                let unit = self.units.get(id)?;
                if !self.content.as_ref()?.unit(unit.def).is_some_and(source::editable_placement)
                    || unit.progress.is_some()
                    || unit.flags.contains(view::UnitFlags::DYING)
                    || unit.flags.contains(view::UnitFlags::DOCKED)
                    || !self.retire(id)
                {
                    return None;
                }
                id
            }
        };
        self.refresh_ship_upgrades();
        Some(id)
    }

    /// Applies `commands` sorted by `(player, seq)` (sorted again here, so a
    /// caller's order cannot matter), then advances. Rejected commands come
    /// out as [`SimEvent::Rejected`], in batch order.
    fn step(&mut self, commands: &[command::Command]) -> TickOutput {
        // #2028 S1: systems a script took offline come back first, before this step's commands.
        self.step_craft_systems();
        // Before the orders: a cloak order may start a recloak wait the crew factor scales.
        let crew_delay = self.content.clone().map(|db| self.crew_weapon_delays(&db)).unwrap_or_default();
        self.specials.set_crew_delay(crew_delay);
        let enhanced = self.content.clone().map(|db| self.specials.cloak_enhanced(&db, &self.units, self.clock, self.diplomacy()));
        self.specials.set_enhanced_for_orders(enhanced.unwrap_or_default());
        let mut batch: Vec<&command::Command> = commands.iter().collect();
        batch.sort_by_key(|c| c.sort_key());
        let mut captured = Vec::new();
        for c in batch {
            if self.script_paused && c.kind.order().is_some() {
                // Orders wait out a script pause (`script_pause`).
                self.held_orders.push(c.clone());
                continue;
            }
            let previous = match (&c.kind, c.kind.order()) {
                (_, Some(command::Order::GiftUnits { units, .. }))
                    if units.iter().any(|&id| self.units.get(id).is_some_and(|u| {
                        u.owner == c.player && victory::Victory::counts_as_asset(self.content.as_deref(), u)
                    })) => Some((c.player, None)),
                (command::CommandKind::Edit(command::Edit::Team(id, to)), _) => self.units.get(*id)
                    .filter(|u| u.owner != *to && self.players.iter().any(|(p, _)| *p == u.owner)
                        && victory::Victory::counts_as_asset(self.content.as_deref(), u))
                    .map(|u| (u.owner, None)),
                (command::CommandKind::Edit(command::Edit::Kill(id)), _) if self.objectives.assault().is_some() =>
                    self.units.get(*id).filter(|u| victory::Victory::counts_as_asset(self.content.as_deref(), u))
                        .map(|u| (u.owner, Some(*id))),
                (command::CommandKind::Edit(command::Edit::Hull(id, hull)), _)
                    if *hull <= Fixed::ZERO && self.content.as_ref().is_some_and(|db| db.profile().has_fo_hook()) =>
                    self.units.get(*id).filter(|u| victory::Victory::counts_as_asset(self.content.as_deref(), u))
                        .map(|u| (u.owner, Some(*id))),
                _ => None,
            };
            if !self.apply(c) {
                self.events.push(SimEvent::Rejected { player: c.player, seq: c.seq });
            } else if let Some((owner, killed)) = previous
                && killed.is_none_or(|id| !self.units.contains(id))
            {
                captured.push(owner);
            }
            // A later order of the batch on the same unit stands.
            self.end_attacks_on_lost_crews();
        }
        if !self.script_paused {
            for c in std::mem::take(&mut self.held_orders) {
                if !self.apply(&c) {
                    self.events.push(SimEvent::Rejected { player: c.player, seq: c.seq });
                }
                self.end_attacks_on_lost_crews();
            }
        }
        self.resolve_owner_changes();
        // Resolve only after the complete ordered batch: another transfer in
        // this batch can restore an asset. No transient candidate is persisted.
        self.eliminate_lost_seats(captured);
        if self.script_paused {
            // The weapons pass that reads this list is not run, and the list is not kept for the end
            // of the pause: a team change in a pause does not switch on `activateOnTeamChange`
            // weapons (TODO.md).
            self.team_changes.clear();
            return self.end_tick();
        }
        self.advance()
    }

    fn view(&self) -> Arc<WorldView> {
        Arc::new(self.build_view())
    }

    fn snapshot(&self) -> Option<Vec<u8>> {
        Some(Sim::snapshot(self))
    }

    fn production_view(&self) -> Vec<production::view::ProductionView> {
        Sim::production_view(self)
    }

    fn cargo_view(&self) -> Vec<economy::view::CargoView> {
        Sim::cargo_view(self)
    }

    fn node_view(&self) -> Vec<economy::view::NodeView> {
        Sim::node_view(self)
    }

    fn recycle_view(&self) -> Vec<economy::recycle::RecycleView> {
        Sim::recycle_view(self)
    }

    fn system_view(&self) -> Vec<combat::damage::SystemView> {
        Sim::system_view(self)
    }

    fn weapon_waits(&self) -> Vec<combat::weapons::WeaponWait> {
        Sim::weapon_waits(self)
    }

    fn path_debug(&self, ids: &[EntityId], map: bool) -> Option<path_debug::PathDebug> {
        Some(Sim::path_debug(self, ids, map))
    }

    fn movement_plan(&self, id: EntityId) -> Option<(Option<Vec3>, &[Vec3])> {
        let target = self.units.get(id)?.target;
        let legs = self
            .movement
            .course(id)
            .map_or(&[][..], |course| course.waypoints.as_slice());
        Some((target, legs))
    }

    fn impulse_caps(&self) -> Vec<(EntityId, Fixed)> {
        self.units.iter().filter(|unit| unit.kind == world::EntityKind::Craft)
            .map(|unit| (unit.id, unit.stats.max_speed)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3 {
            x: Fixed::from_int(x),
            y: Fixed::from_int(y),
            z: Fixed::from_int(z),
        }
    }

    fn stats() -> MoveStats {
        MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2)
    }

    /// A single order from `player` to one of its units.
    fn go(player: u8, id: EntityId, to: Vec3) -> command::Command {
        order(player, 0, command::Order::Move { units: vec![id], to, queue: false, mode: None })
    }

    fn halt(player: u8, id: EntityId) -> command::Command {
        order(player, 0, command::Order::Stop { units: vec![id] })
    }

    fn run() -> u64 {
        run_sim().digest()
    }

    fn run_sim() -> Sim {
        let mut sim = Sim::new(1);
        let a = sim.spawn(0, v(0, 0, 0), (Fixed::ZERO, Fixed::ONE), stats());
        let b = sim.spawn(1, v(1000, 0, 0), (-Fixed::ONE, Fixed::ZERO), stats());
        for t in 0..600 {
            let cmds = match t {
                0 => vec![go(0, a, v(500, 30, -300))],
                10 => vec![go(1, b, v(0, 0, 900))],
                200 => vec![halt(0, a)],
                _ => vec![],
            };
            sim.step(&cmds);
            sim.rng.next_u64();
        }
        sim
    }

    /// The digest before the entity model: the fields movement had, hashed
    /// the old way.
    fn movement_digest(sim: &Sim) -> u64 {
        let mut h = Fnv::new();
        h.u64(sim.tick);
        h.u64(sim.rng.0);
        for u in &sim.units {
            h.u64(u.id.0 as u64);
            h.u64(u.owner.0 as u64);
            for f in [u.pos.x, u.pos.y, u.pos.z, u.heading.0, u.heading.1, u.speed, u.omega] {
                h.fixed(f);
            }
            match u.target {
                Some(t) => {
                    h.u64(1);
                    for f in [t.x, t.y, t.z] {
                        h.fixed(f);
                    }
                }
                None => h.u64(0),
            }
        }
        h.0
    }

    #[test]
    fn replay_is_deterministic() {
        assert_eq!(run(), run());
    }

    /// The exact digest pins the arithmetic: any platform or compiler change
    /// that alters a single bit of the simulation fails here (CI runs it on
    /// x86-64, ARM64 Linux, Windows and Apple Silicon).
    ///
    /// The entity model (SIM-01) added kind, definition, stats, hull,
    /// shields, flags, players and the next id to the digest, so its value
    /// moved from `0xa4c0_7121_6986_d7dc`; the motion did not, which the old
    /// formula over the same run still shows.
    #[test]
    fn digest_is_pinned() {
        assert_eq!(run(), 0x2e54_3b95_7f83_da45);
        assert_eq!(movement_digest(&run_sim()), 0xa4c0_7121_6986_d7dc);
    }

    #[test]
    fn unit_turns_around_and_arrives() {
        let mut sim = Sim::new(1);
        // Facing +Z, target behind at -Z and off to the side.
        let a = sim.spawn(0, v(0, 0, 0), (Fixed::ZERO, Fixed::ONE), stats());
        sim.step(&[go(0, a, v(300, 50, -800))]);
        let mut arrived = None;
        for t in 0..30 * 60 {
            sim.step(&[]);
            if sim.unit(a).unwrap().target.is_none() {
                arrived = Some(t);
                break;
            }
        }
        let u = sim.unit(a).unwrap();
        assert!(arrived.is_some(), "never arrived: {:?}", u.pos.to_f32());
        assert_eq!(u.pos, v(300, 50, -800));
        assert_eq!(u.speed, Fixed::ZERO);
        // Heading stays unit length.
        let l = (u.heading.0 * u.heading.0 + u.heading.1 * u.heading.1).to_f32();
        assert!((l - 1.0).abs() < 1e-6, "{l}");
    }

    /// Once a unit has turned onto its course it must not weave across it
    /// (the earlier proportional controller crossed it 806 times).
    #[test]
    fn no_weaving_on_course() {
        let mut sim = Sim::new(1);
        let a = sim.spawn(0, v(0, 0, 0), (Fixed::ONE, Fixed::ZERO), stats());
        sim.step(&[go(0, a, v(0, 0, 4000))]);
        let mut crossings = 0;
        let mut worst = 0.0f32;
        let mut last: Option<bool> = None;
        for _ in 0..30 * 40 {
            sim.step(&[]);
            let u = sim.unit(a).unwrap();
            let Some(t) = u.target else { break };
            let (dx, dz) = (t.x - u.pos.x, t.z - u.pos.z);
            let d = (dx * dx + dz * dz).sqrt();
            // Course error as the sine of the angle; ignore below a milliradian.
            let side = (u.heading.0 * dz - u.heading.1 * dx) / d;
            if side.abs() < Fixed::from_f64(1e-3) {
                continue;
            }
            let s = side > Fixed::ZERO;
            if last.is_some_and(|l| l != s) {
                crossings += 1;
                worst = worst.max(side.abs().to_f32());
            }
            last = Some(s);
        }
        // Settling after the turn may cross the (moving) course line once or
        // twice by a fraction of a degree; weaving means many or large swings.
        assert!(crossings <= 2, "weaved across the course {crossings} times");
        assert!(worst < 0.01, "overshoot of {worst} rad");
        assert!(sim.unit(a).unwrap().target.is_none(), "did not arrive");
    }

    #[test]
    #[allow(clippy::disallowed_methods)] // platform trig as the reference only
    fn small_rotation_matches_trig() {
        let h = kinematics::rotate((Fixed::ONE, Fixed::ZERO), Fixed::from_f64(0.05));
        assert!((h.0.to_f32() - 0.05f32.cos()).abs() < 1e-6);
        assert!((h.1.to_f32() - 0.05f32.sin()).abs() < 1e-6);
    }

    fn order(player: u8, seq: u32, o: command::Order) -> command::Command {
        command::Command { player: PlayerId(player), seq, kind: command::CommandKind::Order(o) }
    }

    /// The pinned run again, through the seam: same digest as setting targets directly.
    #[test]
    fn world_source_matches_direct_targets() {
        let mut sim = Sim::new(1);
        let a = sim.spawn(0, v(0, 0, 0), (Fixed::ZERO, Fixed::ONE), stats());
        let b = sim.spawn(1, v(1000, 0, 0), (-Fixed::ONE, Fixed::ZERO), stats());
        let first = WorldSource::step(&mut sim, &[]);
        assert_eq!(first.events, [SimEvent::Spawned { id: a }, SimEvent::Spawned { id: b }]);
        for t in 1..600 {
            let cmds = match t {
                1 => vec![order(0, 0, command::Order::Move { units: vec![a], to: v(500, 30, -300), queue: false, mode: None })],
                10 => vec![order(1, 0, command::Order::Move { units: vec![b], to: v(0, 0, 900), queue: false, mode: None })],
                200 => vec![order(0, 1, command::Order::Stop { units: vec![a] })],
                _ => vec![],
            };
            let out = WorldSource::step(&mut sim, &cmds);
            assert_eq!(out.view.tick, sim.tick);
            assert_eq!(out.view.digest, sim.digest());
            sim.rng.next_u64();
        }
        // The same run with targets set directly, no commands.
        let mut old = Sim::new(1);
        old.spawn(0, v(0, 0, 0), (Fixed::ZERO, Fixed::ONE), stats());
        old.spawn(1, v(1000, 0, 0), (-Fixed::ONE, Fixed::ZERO), stats());
        old.advance();
        for t in 1..600 {
            match t {
                1 => old.set_target(a, Some(v(500, 30, -300))),
                10 => old.set_target(b, Some(v(0, 0, 900))),
                200 => old.set_target(a, None),
                _ => {}
            }
            old.advance();
            old.rng.next_u64();
        }
        assert_eq!(sim.digest(), old.digest());
        assert_eq!(sim.view().units.len(), 2);
    }

    #[test]
    fn foreign_and_unknown_commands_are_rejected() {
        let mut sim = Sim::new(1);
        let a = sim.spawn(0, v(0, 0, 0), (Fixed::ZERO, Fixed::ONE), stats());
        sim.step(&[]);
        let cmds = [
            // Player 1 may not order player 0's unit.
            order(1, 0, command::Order::Move { units: vec![a], to: v(100, 0, 0), queue: false, mode: None }),
            // Not implemented yet.
            order(0, 0, command::Order::Cloak { units: vec![a], on: true }),
            // The bench may order anything.
            order(255, 0, command::Order::Move { units: vec![a], to: v(100, 0, 0), queue: false, mode: None }),
        ];
        let out = WorldSource::step(&mut sim, &cmds);
        let rejected = [SimEvent::Rejected { player: PlayerId(0), seq: 0 }, SimEvent::Rejected { player: PlayerId(1), seq: 0 }];
        // The accepted one-unit move is reported for mission fleets (B1b).
        let ordered = SimEvent::Ordered { units: vec![a], player: PlayerId(255), seq: 0, kind: OrderedKind::Move, by_script: false };
        assert_eq!(out.events.iter().filter(|e| **e != ordered).cloned().collect::<Vec<_>>(), rejected);
        assert!(out.events.contains(&ordered));
        assert_eq!(sim.unit(a).unwrap().target, Some(v(100, 0, 0)));
    }

    #[test]
    fn recrew_is_rejected_without_changing_the_existing_order() {
        let mut sim = Sim::new(1);
        let a = sim.spawn(0, v(0, 0, 0), (Fixed::ZERO, Fixed::ONE), stats());
        let destination = v(100, 0, 0);
        sim.step(&[order(0, 0, command::Order::Move { units: vec![a], to: destination, queue: false, mode: None })]);
        for (seq, on) in [(1, None), (2, Some(true)), (3, Some(false))] {
            let mut baseline = sim.clone();
            baseline.step(&[]);
            let out = sim.step(&[order(0, seq, command::Order::Recrew { units: vec![a], on })]);
            assert!(out.events.contains(&SimEvent::Rejected { player: PlayerId(0), seq }));
            assert_eq!(sim.unit(a).unwrap().target, Some(destination));
            assert_eq!(sim.digest(), baseline.digest());
        }
    }
}
