//! Unit voices: what a unit says when selected or ordered, and under-attack alerts (AUD-03).
//!
//! The rules are each original engine's (read from the executable, static), per profile:
//!
//! - **Topic per order** ([`topic_for_order`]): a move-type order says `eventMove`, stop
//!   `eventStop`, an attack `eventAttack` (nothing else when it is absent), repair `eventRepair`
//!   (with no own shipyard a fixed advisor line instead), transport `eventTransport` (ships only),
//!   the alerts `eventRedAlert`/`eventYellowAlert`/`eventGreenAlert` (absent: a fixed advisor
//!   line, except under Fleet Operations 3.x), build, mine, search and destroy, autonomy and
//!   colonize `eventAcknowledge`; decommission and recrew a fixed advisor line, never an ODF key. A special-weapon
//!   order, Armada II family: silent when the weapon's `speakOnAttack` is off, else `eventAttack` when its
//!   `attackSpeech` is on, else `eventAcknowledge`.
//! - **Slots** ([`slot`]): a key the profile's engine does not read is absent; a name the
//!   events table does not have (exact case) stands for its first, empty event: silence.
//! - **Fleet Operations combat variants** ([`fo_variant`], Fo3, FleetOps4, Fo4), from the unit's
//!   [`combat_situation`] as last assessed (every 2 s, or when a unit it tracks dies) and the time it was last attacked.
//! - **Builds**, Armada II family: the producer's advisor line as a build starts and as it ends
//!   ([`construction_line`], with the Fleet Operations `constructionVoice`), the local player's own only.
//! - **Separation**: a separating weapon's `eventFire`, said by the local player's craft as it separates.
//! - **Fusion**: a fusing weapon's `eventFire`, said by the local player's leader as the ships start to gather; the
//!   computer's `eventCancel` when it is called off, to every player of the owner's race.
//! - **Speaker**: only the local player's units; the first ordered (or selected) unit speaks
//!   and, when it has no line, nobody does: no fall-through to the next unit.
//! - **Armada I** suppresses the same captain topic said again within a second, globally.
//! - Timing is the events table's: `TriggerInterval`, `Voice` and `SoundPriority` act in
//!   [`super::EventGate`] for every line on [`Bus::Voice`], not here.
//!
//! - A [`SimEvent::CloakStarted`] on one of the local player's craft says its `eventCloakEngage` or
//!   `eventCloakDisengage` (#1739).
//! - A [`SimEvent::NebulaEntered`] or [`SimEvent::NebulaWarning`] on one of the local player's
//!   craft plays the computer's nebula line ([`ENTERING_DANGEROUS_NEBULA`],
//!   [`NEBULA_DEATH_IMMINENT`]), Armada II family only (#1740). The simulation says the warning on
//!   every tick its rule holds; [`super::EventGate`]'s `TriggerInterval` spaces it. The original's
//!   voice call plays an event that is not `Global` only when the craft's team is the local
//!   player's (read from the executable, static), and neither stock event is `Global`; a craft
//!   the warning's hit destroyed still counts as the player's.
//! - A [`SimEvent::SalvageTowStarted`] on one of the local player's derelicts plays the computer's
//!   scavenger line ([`SALVAGE_TOW`]).
//! - A [`SimEvent::Hit`] by a weapon whose ordnance names a `shotInfo` event triggers that event at the unit hit
//!   (#2020), in that unit's race: heard when the unit is the local player's, or the event is `Global`.
//! - A [`SimEvent::ReplacementSaid`] plays the replacement weapon's `replacementEvent` (Fleet Operations hooks),
//!   heard by the speaker's owner only, in the speaker's race.
//! - A sleeper agent, saboteur, hook cannon or repair weapon that fires (Fleet Operations hooks) has the local player's
//!   craft say the weapon's `eventFire` ([`hook_fire_line`]).
//! - Every computer line said at a unit is heard by that unit's owner, and by everybody when the events table marks it
//!   `Global` (read from the executable, static); a captain's line is its owner's alone.
//! - An [`OrderRefused`] transport says the computer's cannot-do line ([`UNABLE_TO_TRANSPORT`]), Armada II family.
//! - A [`SimEvent::PauseLanded`] plays the computer's warning of it ([`super::pause_warning`]).
//! - **Place**: an event is raised at the unit it is about (a pause: at the pause's place), so its `Marker` is drawn on
//!   the minimap there; the cannot-do answer is raised at nothing and has no mark. Its `Text` is shown either way
//!   ([`crate::sim_link::EventShown`]; read from the executables, static).
//! - A [`SimEvent::BuildCancelled`] says the producer's cancel lines ([`cancel_lines`]) and a
//!   [`SimEvent::StartRefused`] the line of the first lack ([`refusal_line`]), Armada II family. The head of a build
//!   queue that cannot be paid says the same line once per try ([`BuildTries`]), not while it waits.
//! - A [`SimEvent::Hit`] on a player's unit plays [`VoiceNames::planet_attack`] for a planet,
//!   [`VoiceNames::base_under_attack`] for a facility and [`VoiceNames::fleet_engaged`] for a ship, and in the Armada II
//!   family the last of them for the shooter too ([`attack_alerts`]), as often as their `TriggerInterval` allows.
//!
//! While a script's cineractive is on ([`crate::shared::run::CineractiveState`]) all of
//! these are dropped, not queued; scripted voice lines are unaffected.
//!
//! Race: [`sync_race`] passes on the race the local player chose ([`crate::shared::local_player::LocalRace`]),
//! else the race most of its units belong to ([`sta_content::dominant_race`]), when it changes.
//! It applies to every event-named sound, so advisor lines of AUD-02 and AUD-04 follow it too.

use std::collections::HashMap;

use bevy::prelude::*;
use bevy::time::Real;
use sta_content::{Profile, UnitDef, VoiceTopic};
use sta_sim::command::AlertState;
use sta_sim::event::SimEvent;
use sta_sim::production::afford::Shortfall;
use sta_sim::{EntityId, PlayerId};

use super::{Resolver, pause_warning, play_sounds};
use crate::app::GameSet;
use crate::shared::local_player::LocalPlayer;
use crate::sim_link::{Bus, ContentRes, OrderIssued, OrderKind, OrderRefused, PlaySound, Selection, SelectionChanged, SimLink, SimMsg, StopSounds};

/// Event names for alerts, which no ODF carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceNames {
    pub base_under_attack: String,
    pub fleet_engaged: String,
    pub planet_attack: String,
}

impl Default for VoiceNames {
    fn default() -> Self {
        Self { base_under_attack: "BaseUnderAttack".into(), fleet_engaged: "EnemyEngaged".into(), planet_attack: "PlanetAttack".into() }
    }
}

/// Settings of the voice layer.
#[derive(Resource, Debug, Clone, PartialEq, Default)]
pub struct VoiceConfig {
    pub names: VoiceNames,
}

// Fixed advisor event names the engines say where no ODF key applies (lookup names into the
// install's events table; read from the executable, static).
const COMPUTER_RED_ALERT: &str = "ComputerRedAlert";
const COMPUTER_YELLOW_ALERT: &str = "ComputerYellowAlert";
const COMPUTER_GREEN_ALERT: &str = "ComputerGreenAlert";
const CANNOT_REPAIR: &str = "CannotRepair";
const SHIP_DECOMMISSION: &str = "ShipDecommission";
const STATION_DECOMMISSION: &str = "StationDecommission";
// The computer's line for an order nobody can carry out (a lookup name into the install's events table; read from the
// executable, static).
const INVALID_ACTION: &str = "InvalidAction";
const STATION_RECREWING: &str = "StationRecrewing";
// The computer's line for a transport the clicked object refuses (a lookup name into the install's events table; read
// from the executable, static).
const UNABLE_TO_TRANSPORT: &str = "UnableToTransport";
// The computer's nebula lines (a lookup name into the install's events table; read from the
// executable, static): said on entering a dangerous nebula, and on low crew or shields in one.
const ENTERING_DANGEROUS_NEBULA: &str = "EnteringDangerousNebula";
const NEBULA_DEATH_IMMINENT: &str = "NebulaDeathImminent";
// The computer's line as a scavenger begins to tow a derelict away (a lookup name into the
// install's events table; read from the executable, static).
const SALVAGE_TOW: &str = "FerengiArrives";

// The fixed advisor lines a producer says as a build starts and as it ends (lookup names into the install's events
// table; read from the executable and the Fleet Operations hooks, static).
const SHIP_CONSTRUCTION_BEGIN: &str = "ShipConstructionBegin";
const SHIP_CONSTRUCTION_COMPLETE: &str = "ShipConstructionComplete";
const FACILITY_CONSTRUCTION_BEGIN: &str = "FacilityConstructionBegin";
const FACILITY_CONSTRUCTION_COMPLETE: &str = "FacilityConstructionComplete";
const RESEARCH_BEGIN: &str = "ResearchBegin";
const RESEARCH_COMPLETE: &str = "ResearchComplete";
const SHIP_UPGRADE_BEGIN: &str = "ShipUpgradeBegin";
const SHIP_UPGRADE_COMPLETE: &str = "ShipUpgradeComplete";
// Armada I's starbase upgrades have lines of their own (lookup names into the install's events table; read from the
// executable, static).
const UPGRADE_CONSTRUCTION_BEGIN: &str = "UpgradeConstructionBegin";
const UPGRADE_CONSTRUCTION_COMPLETE: &str = "UpgradeConstructionComplete";
// The cancel lines (lookup names into the install's events table; read from the executable and the Fleet Operations
// hooks, static).
const CONSTRUCTION_CANCELLED: &str = "ConstructionCancelled";
const RESEARCH_CANCELLED: &str = "ResearchCancelled";
const SHIP_UPGRADE_CANCELLED: &str = "ShipUpgradeCancelled";
// The advisor lines of a start the team cannot pay, one per lack (lookup names into the install's events table; read
// from the executable and the Fleet Operations hooks, static). A lack of officers says the team race's
// `insufficientOfficersEvent` instead.
const INSUFFICIENT_DILITHIUM: &str = "InsufficientDilithium";
const INSUFFICIENT_CREW: &str = "InsufficientCrew";
const INSUFFICIENT_LATINUM: &str = "InsufficientLatinum";
const INSUFFICIENT_METAL: &str = "InsufficientMetal";
const INSUFFICIENT_BIOMATTER: &str = "InsufficientBiomatter";
/// Roots, for a local player whose race calls biomatter by its other name: the event it says instead of the biomatter
/// one, wherever that would be said (lookup name; read from the executable, static).
const ALTERNATIVE_INSUFFICIENT_BIOMATTER: &str = "EnemyDetected";

/// Which end of a build an advisor line marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildPhase {
    Begin,
    Complete,
}

/// The advisor line a build's start or end says in the Armada II family (read from the executable, static): by the
/// producer's class, a shipyard (and a starbase, which is one) the ship lines, a construction rig the facility lines,
/// a research station the research lines, an evolver the upgrade lines. Under the Fleet Operations hooks the built
/// item's `constructionVoice` 1 to 4 picks the ship, facility, research or upgrade lines instead and 5 says nothing;
/// 0, absent and any other value keep the producer's (read from the hooks, static). INTERIM: a producer class not in
/// that list says the ship or facility line by the built item's kind.
pub fn construction_line(profile: Profile, producer: &str, item: &UnitDef, phase: BuildPhase) -> Option<&'static str> {
    #[derive(Clone, Copy)]
    enum Set {
        Ship,
        Facility,
        Research,
        Upgrade,
    }
    let chosen = match item.sounds.construction_voice.filter(|_| profile.has_fo_hook()) {
        Some(1) => Some(Set::Ship),
        Some(2) => Some(Set::Facility),
        Some(3) => Some(Set::Research),
        Some(4) => Some(Set::Upgrade),
        Some(5) => return None,
        _ => None,
    };
    let set = chosen.unwrap_or(match producer {
        "shipyard" | "starbase" => Set::Ship,
        "constructionrig" => Set::Facility,
        "research" => Set::Research,
        "evolver" => Set::Upgrade,
        _ if is_facility(item) => Set::Facility,
        _ => Set::Ship,
    });
    Some(match (set, phase) {
        (Set::Ship, BuildPhase::Begin) => SHIP_CONSTRUCTION_BEGIN,
        (Set::Ship, BuildPhase::Complete) => SHIP_CONSTRUCTION_COMPLETE,
        (Set::Facility, BuildPhase::Begin) => FACILITY_CONSTRUCTION_BEGIN,
        (Set::Facility, BuildPhase::Complete) => FACILITY_CONSTRUCTION_COMPLETE,
        (Set::Research, BuildPhase::Begin) => RESEARCH_BEGIN,
        (Set::Research, BuildPhase::Complete) => RESEARCH_COMPLETE,
        (Set::Upgrade, BuildPhase::Begin) => SHIP_UPGRADE_BEGIN,
        (Set::Upgrade, BuildPhase::Complete) => SHIP_UPGRADE_COMPLETE,
    })
}

/// Every advisor line a build's start or end says, in order. The Armada II family: [`construction_line`]. Armada I (read
/// from the executable, static): the ship lines for a shipyard and a starbase, the facility lines for a construction
/// rig, the research lines for a research station, no line for any other producer; a starbase's upgrade says the
/// upgrade's begin line and then the ship's, and the upgrade's complete line alone. Native: none here, it keeps the sound of
/// `super::sfx`.
pub fn build_lines(profile: Profile, producer: &str, item: &UnitDef, phase: BuildPhase) -> Vec<&'static str> {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => construction_line(profile, producer, item, phase).into_iter().collect(),
        Profile::Sta1Classic => {
            let upgrade = item.class.0 == "pod" || item.a1_officer_upgrade_gain.is_some();
            match (producer, phase) {
                ("starbase", BuildPhase::Begin) if upgrade => vec![UPGRADE_CONSTRUCTION_BEGIN, SHIP_CONSTRUCTION_BEGIN],
                ("starbase", BuildPhase::Complete) if upgrade => vec![UPGRADE_CONSTRUCTION_COMPLETE],
                ("shipyard" | "starbase", BuildPhase::Begin) => vec![SHIP_CONSTRUCTION_BEGIN],
                ("shipyard" | "starbase", BuildPhase::Complete) => vec![SHIP_CONSTRUCTION_COMPLETE],
                ("constructionrig", BuildPhase::Begin) => vec![FACILITY_CONSTRUCTION_BEGIN],
                ("constructionrig", BuildPhase::Complete) => vec![FACILITY_CONSTRUCTION_COMPLETE],
                ("research", BuildPhase::Begin) => vec![RESEARCH_BEGIN],
                ("research", BuildPhase::Complete) => vec![RESEARCH_COMPLETE],
                _ => Vec::new(),
            }
        }
        Profile::Native => Vec::new(),
    }
}

/// The advisor lines a cancelled running build says, in order (read from the executables and the
/// Fleet Operations hooks, static). Armada I: the construction-cancelled line, whatever was cancelled. Armada II family:
/// every producer says that line; a research station says its
/// own line first (the research line, or the upgrade line for a pod with `isShipUpgrade`), an evolver the upgrade line
/// first, so those say two. Under the hooks the cancelled item's `constructionVoice` picks the producer's line and
/// the research station's line (1 and 2 the construction line, 3 research, 4 upgrade, 5 none, other values the
/// line the producer would say); the evolver's own line is not rerouted.
pub fn cancel_lines(profile: Profile, producer: &str, item: &UnitDef) -> Vec<&'static str> {
    match profile {
        Profile::Sta1Classic => return vec![CONSTRUCTION_CANCELLED],
        Profile::Native => return Vec::new(),
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {}
    }
    let routed = |stock: &'static str| -> Option<&'static str> {
        match item.sounds.construction_voice.filter(|_| profile.has_fo_hook()) {
            Some(1 | 2) => Some(CONSTRUCTION_CANCELLED),
            Some(3) => Some(RESEARCH_CANCELLED),
            Some(4) => Some(SHIP_UPGRADE_CANCELLED),
            Some(5) => None,
            _ => Some(stock),
        }
    };
    let own = match producer {
        "research" => {
            let upgrade = item.class.0 == "pod" && item.raw.bool("isShipUpgrade").unwrap_or(false);
            routed(if upgrade { SHIP_UPGRADE_CANCELLED } else { RESEARCH_CANCELLED })
        }
        "evolver" => Some(SHIP_UPGRADE_CANCELLED),
        _ => None,
    };
    own.into_iter().chain(routed(CONSTRUCTION_CANCELLED)).collect()
}

/// The advisor line of a start refused for `shortage` ([`SimEvent::StartRefused`]; Armada II family, read from the
/// executable and the Fleet Operations hooks, static): `None` for officers, which say the team race's
/// `insufficientOfficersEvent`. Resource ids as the sim's: dilithium, latinum, metal, biomatter. `alternative`: the
/// local player's race calls biomatter by its other name ([`ContentDb::race_alternative_biomatter`]).
pub fn refusal_line(shortage: Shortfall, alternative: bool) -> Option<&'static str> {
    match shortage {
        Shortfall::Resource(0) => Some(INSUFFICIENT_DILITHIUM),
        Shortfall::Crew => Some(INSUFFICIENT_CREW),
        Shortfall::Resource(1) => Some(INSUFFICIENT_LATINUM),
        Shortfall::Resource(2) => Some(INSUFFICIENT_METAL),
        Shortfall::Resource(3) if alternative => Some(ALTERNATIVE_INSUFFICIENT_BIOMATTER),
        Shortfall::Resource(3) => Some(INSUFFICIENT_BIOMATTER),
        _ => None,
    }
}

/// The `attackPower` a class without the key counts in the combat situation: the craft class root's default (read
/// from the executable, static).
pub const ATTACK_POWER_DEFAULT: f32 = 0.5;

fn attack_power(def: &UnitDef) -> f32 {
    def.attack_power.map_or(ATTACK_POWER_DEFAULT, |p| p.to_f32())
}

/// How often a unit's combat situation is reassessed: when 2.0 s of game time have passed since its last assessment
/// (read from the executable, static: the stock combat assessment the Fleet Operations hooks read, the same in the
/// Roots engine).
pub const REASSESS_TICKS: sta_sim::Tick = 2 * sta_sim::TICK_HZ as sta_sim::Tick;

/// Below this maximum a craft's shield fraction reads 0 in the engine's shield query (read from the executable,
/// static; the same in every Armada II family engine).
const SHIELD_FRACTION_MIN_MAX: f32 = 0.01;

/// `u`'s current and maximum shields as the engine keeps them: one pool, or the facings' sum with directional shields.
fn shield_pool(db: &sta_content::ContentDb, def: &UnitDef, u: &sta_sim::UnitView) -> (f32, f32) {
    if db.unit_features(def).directional_shields {
        u.shields.iter().fold((0.0, 0.0), |(n, m), s| (n + s[0].to_f32(), m + s[1].to_f32()))
    } else {
        (u.shields[0][0].to_f32(), u.shields[0][1].to_f32())
    }
}

/// The race lookup name whose craft keep derelict enemies in the tracked slots of their combat situation (a fixed
/// name the engine compares exactly against the craft's race; read from the executable, static).
const DERELICT_EXEMPT_RACE: &str = "species8472";

/// The combat situation of `id` that the Fleet Operations variants read (read from the executable, static: the stock
/// combat assessment, kept by the hooks), with the units whose death reassesses it at once. Only a unit with at least
/// one weapon, regular or special, assesses one (the engine gives such a craft its weapon carrier); a unit with none
/// has none. It counts the other live units within a square on the map plane (not a circle) whose half-side is the
/// larger of the unit's scan range times its team's sensor upgrade and its longest regular weapon range (special
/// weapons do not count): the enemy ones, their summed `attackPower`, and the summed `attackPower` of the friendly
/// ones; neutral units do not count, nor does a unit that is fully phase cloaked ([`phase_cloaked`]) or decloaking,
/// unless the speaker sees cloaked units ([`sees_cloaks`]). It counts the units the local player's team sees. The
/// scan range is the one the sensors use now (a nebula's or a disabled sensor's override), as the fog's. The voice
/// state keeps it between assessments (`assess_combat`).
///
/// The units it tracks are the ones the engine's assessment keeps in its slots: the friendly unit with the lowest
/// shield fraction (Roots skips cloaking or cloaked ones and ones without shields there) and the one with the most
/// shields, and, among the enemies within the circle of that half-side that pass the engine's target tests, the best
/// target by the Fleet Operations hooks' score (`attackPower / (hull + shields)`), the nearest by surface distance and
/// the one with the most shields, twice: once over every such enemy, once over those not marked invalid as a target
/// for the unit's team ([`marked_invalid`]). The target tests pass over a derelict (unless the unit's order is a
/// search and destroy or its race is the exempt one), a unit a mission barred as a target for the unit's team, every
/// enemy when the unit's class may attack only planets, and a unit inside a nebula that hides its contents while
/// the unit is outside. Ties go to the first in STA64's unit order (the engine's to the first in its spatial-grid
/// walk, which follows the engine's own positions).
pub fn combat_situation(
    db: &sta_content::ContentDb,
    view: &sta_sim::WorldView,
    upgrades: &sta_sim::ship_upgrades::ShipUpgrades,
    me: PlayerId,
    id: EntityId,
) -> Option<(Combat, Vec<EntityId>)> {
    let unit = view.unit(id)?;
    let def = db.unit(unit.def)?;
    if !def.hardpoints.iter().any(|h| db.weapon(h.weapon.key).is_some()) {
        return None;
    }
    let roots = db.profile() == Profile::Fo4;
    let scan = match view.sensor_range_overrides.binary_search_by_key(&id, |row| row.0) {
        Ok(i) => view.sensor_range_overrides[i].1,
        Err(_) => def.sensor,
    };
    let scan = scan.to_f32() * upgrades.sensor_multiplier(unit.owner).to_f32();
    let reach = def
        .hardpoints
        .iter()
        .filter_map(|h| db.weapon(h.weapon.key))
        .filter(|w| sta_sim::combat::weapons::attacks_units(w))
        .map(|w| w.range.to_f32())
        .fold(scan, f32::max);
    let at = unit.pos.to_f32();
    let tests = &view.target_tests;
    let sees_cloaks = sees_cloaks(db, view, id);
    let race = view.attrs.races.iter().find(|r| r.0 == id).map_or(def.race.as_str(), |r| r.1.as_str());
    let keeps_derelicts = tests.is_searching(id) || race == DERELICT_EXEMPT_RACE;
    let only_planets = def.stats.can_only_attack_planets == Some(true);
    let outside_hiding = !tests.in_hiding_nebula(id);
    let mut c = Combat::default();
    // The tracked slots: (value, unit). A lower value wins `weakest_ally` and `nearest`, a higher one the others.
    let mut weakest_ally: Option<(f32, EntityId)> = None;
    let mut strongest_ally: Option<(f32, EntityId)> = None;
    // The enemy slots: best score, nearest, most shields; over every enemy that passes the target tests, and over
    // those of them not marked invalid as a target for the unit's team.
    let mut every: [Option<(f32, EntityId)>; 3] = [None; 3];
    let mut unmarked: [Option<(f32, EntityId)>; 3] = [None; 3];
    let higher = |slot: &mut Option<(f32, EntityId)>, v: f32, id| {
        // The engine starts these slots at -1 and takes a strictly higher value.
        if v > slot.map_or(-1.0, |s| s.0) {
            *slot = Some((v, id));
        }
    };
    let lower = |slot: &mut Option<(f32, EntityId)>, v: f32, id| {
        if slot.is_none_or(|s| v < s.0) {
            *slot = Some((v, id));
        }
    };
    for u in crate::engine::presentation::drawn_units(view, Some(me), false) {
        let Some(d) = db.unit(u.def) else { continue };
        let kind = sta_sim::world::EntityKind::of_def(d);
        let alive = u.hull[0] > sta_sim::Fixed::ZERO && !u.flags.contains(sta_sim::view::UnitFlags::DYING);
        let decloaking = view.cloak_of(u.id).is_some_and(|row| row.phase == sta_sim::view::CloakPhase::Disengaging);
        if u.id == id
            || !alive
            || (decloaking && !sees_cloaks)
            || phase_cloaked(db, view, u, d)
            || !matches!(kind, sta_sim::world::EntityKind::Craft | sta_sim::world::EntityKind::Station)
        {
            continue;
        }
        let p = u.pos.to_f32();
        if (p[0] - at[0]).abs() > reach || (p[2] - at[2]).abs() > reach {
            continue;
        }
        let power = attack_power(d);
        let (shields, max_shields) = shield_pool(db, d, u);
        if sta_sim::context::is_friend(view, unit.owner, u.owner) {
            c.friendly_power += power;
            let fraction = if max_shields < SHIELD_FRACTION_MIN_MAX { 0.0 } else { shields / max_shields };
            // The Roots engine's skip takes any cloak state that is not off (engaging or cloaked; a decloaking unit is
            // not counted at all).
            if !(roots && (view.cloak_of(u.id).is_some() || max_shields == 0.0)) {
                lower(&mut weakest_ally, fraction, u.id);
            }
            higher(&mut strongest_ally, shields, u.id);
        } else if u.owner.is_player() {
            c.enemies += 1;
            c.enemy_power += power;
            let dist = ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt();
            let passes = dist <= reach
                && (!tests.is_derelict(u.id) || keeps_derelicts)
                && !tests.barred_for(u.id, unit.owner)
                && !only_planets
                && !(outside_hiding && tests.in_hiding_nebula(u.id));
            if passes {
                let score = power / (u.hull[0].to_f32() + shields);
                let surface = dist - def.radius.to_f32() - d.radius.to_f32();
                let marked = marked_invalid(db, view, unit.owner, u, d);
                for slots in [Some(&mut every), (!marked).then_some(&mut unmarked)].into_iter().flatten() {
                    higher(&mut slots[0], score, u.id);
                    lower(&mut slots[1], surface, u.id);
                    higher(&mut slots[2], shields, u.id);
                }
            }
        }
    }
    let mut tracked: Vec<EntityId> =
        [weakest_ally, strongest_ally].into_iter().chain(every).chain(unmarked).flatten().map(|s| s.1).collect();
    tracked.sort_unstable();
    tracked.dedup();
    Some((c, tracked))
}

/// Whether the unit `id` counts decloaking units in its combat situation: the engine keeps a per-craft byte for it,
/// which only a cloak-detection special weapon of detection class 3 on the craft sets, every update, to whether its
/// team has that weapon's technology (read from the executable, static; the Fleet Operations hooks only read it).
/// STA64 takes the sensors' test for such a detector: a live, finished unit carrying the weapon, researched.
fn sees_cloaks(db: &sta_content::ContentDb, view: &sta_sim::WorldView, id: EntityId) -> bool {
    let Some(u) = view.unit(id) else { return false };
    let Some(def) = db.unit(u.def) else { return false };
    u.hull[0] > sta_sim::Fixed::ZERO
        && u.progress.is_none_or(|p| p >= sta_sim::Fixed::ONE)
        && def.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).any(|w| {
            w.a1_special.is_some_and(|s| s.kind == sta_content::A1SpecialKind::DetectCloak && s.detect_class == DETECT_CLASS_SEES)
                && sta_sim::specials::a1_weapon_researched(view, db, id, w)
        })
}

/// The detection class of a cloak-detection weapon that sets its craft's sight of cloaked units (read from the
/// executable, static).
const DETECT_CLASS_SEES: u32 = 3;

/// Whether `u` carries the "invalid as target" mark for team `team` (read from the executable and hooks, static): the
/// simulation's marks (an invalidating ordnance or commanded special), every team's under the Fleet Operations hooks
/// for a class with `invalidAsTarget`, and, while a unit transports to an enemy `u`, the transporting unit's team and
/// its confirmed allies'. The engine also marks the target of a computer seat's colony or commando pod, which the
/// Fleet Operations profiles' data does not carry.
fn marked_invalid(db: &sta_content::ContentDb, view: &sta_sim::WorldView, team: PlayerId, u: &sta_sim::UnitView, d: &UnitDef) -> bool {
    let friends = |a: PlayerId, b: PlayerId| sta_sim::context::is_friend(view, a, b) && sta_sim::context::is_friend(view, b, a);
    view.target_tests.marked_for(u.id, team)
        || (db.profile().has_fo_hook() && d.invalid_as_target)
        || view.transport_rows.iter().filter(|row| row.1 == u.id).any(|row| {
            view.unit(row.0).is_some_and(|carrier| {
                carrier.owner.is_player() && !sta_sim::context::is_friend(view, carrier.owner, u.owner) && friends(carrier.owner, team)
            })
        })
}

/// Whether `u` is fully phase cloaked: the combat assessment skips such a unit, friend or enemy, before it counts
/// anything (read from the executable and hooks, static: the object flag it tests is set while the engine's phase
/// cloaking device, or a Fleet Operations cloak with `phaseCloak`, holds the unit fully cloaked; the cloak's `phased`).
fn phase_cloaked(db: &sta_content::ContentDb, view: &sta_sim::WorldView, u: &sta_sim::UnitView, d: &UnitDef) -> bool {
    view.cloak_of(u.id).is_some_and(|row| row.phase == sta_sim::view::CloakPhase::Cloaked)
        && sta_sim::specials::cloak_def(db, d).is_some_and(|c| c.phased)
}

/// A unit's last combat assessment: when it was made (game clock), what it found and the units it tracks.
struct Assessment {
    at: sta_sim::Tick,
    combat: Combat,
    tracked: Vec<EntityId>,
}

/// What a unit says: one of its voice topics, or a fixed advisor line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Topic(VoiceTopic),
    Computer(&'static str),
}

/// What the order handler needs to know about the speaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Speaker {
    /// A station (the class's station flag): no transport line, the station decommission line.
    pub station: bool,
    /// The speaker's team has a shipyard (repair line, else the cannot-repair line).
    pub has_shipyard: bool,
    /// The voice keys of the weapon a special-weapon order uses; `None` when the slot has none.
    pub special: Option<SpecialVoice>,
}

/// A special weapon's order voice keys ([`sta_content::WeaponSounds`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialVoice {
    /// `speakOnAttack`: off, the order is silent.
    pub speak: bool,
    /// `attackSpeech`: on, the order says the attack line, else the acknowledge line.
    pub attack: bool,
    /// The order's activate flag is clear (a press of a lit button without Shift, which switches a running toggle weapon off):
    /// it says the acknowledge line whatever `attackSpeech` says ([`special_voice`]).
    pub deactivate: bool,
}

/// The voice keys of `id`'s special in `slot` for a special-weapon order given to `units`, `None` when the slot has
/// none. The order's activate flag is clear when it names no target, Shift is up (`activate` covers both) and the
/// special's button is lit or partly lit, that is when any of the ordered units has it on (a toggle, a running beam or projection, an aura or boost, a
/// switched resource weapon, a weapon that starts toggled on); a target click, a press with Shift and a press of an unlit
/// button set it (read from the executable, static; Armada II, Fleet Operations 3.x and 4, Roots). INTERIM: in a mixed selection each
/// unit's own special in `slot` counts; how the original lights one button over classes whose slots differ was not
/// compared.
pub fn special_voice(
    db: &sta_content::ContentDb,
    view: &sta_sim::WorldView,
    units: &[EntityId],
    id: EntityId,
    slot: u8,
    activate: bool,
) -> Option<SpecialVoice> {
    let weapon_of = |unit: EntityId| {
        view.unit(unit)
            .and_then(|u| db.unit(u.def))
            .and_then(|d| sta_sim::specials::specials_indexed_in_view(db, d, view, unit).nth(usize::from(slot)))
            .map(|(_, _, w)| w)
    };
    let w = weapon_of(id)?;
    let on = |unit: EntityId| {
        view.unit(unit).is_some_and(|u| u.owner == view.unit(id).map_or(u.owner, |me| me.owner))
            && (sta_sim::specials::a1_special_active(view, unit, slot) || weapon_of(unit).is_some_and(|w| w.starts_toggled_on))
    };
    let lit = !activate && units.iter().any(|&unit| on(unit));
    Some(SpecialVoice { speak: w.sounds.speak_on_attack, attack: w.sounds.attack_speech, deactivate: lit })
}

fn is_fleet_ops(profile: Profile) -> bool {
    profile.has_fo_hook()
}

/// The line an order says, by the original engine's order handler (read from the executable,
/// static). `None`: silent.
pub fn topic_for_order(profile: Profile, kind: OrderKind, who: Speaker) -> Option<Line> {
    let repair = || Some(if who.has_shipyard { Line::Topic(VoiceTopic::Repair) } else { Line::Computer(CANNOT_REPAIR) });
    Some(match kind {
        // Forming up is one of the move-type commands.
        OrderKind::Move | OrderKind::Formation => Line::Topic(VoiceTopic::Move),
        OrderKind::Stop => Line::Topic(VoiceTopic::Stop),
        OrderKind::Attack => Line::Topic(VoiceTopic::Attack),
        // The Armada II family's special-weapon order: the weapon's `speakOnAttack` off is silent, its
        // `attackSpeech` says eventAttack, else eventAcknowledge; an order that switches a toggle weapon off
        // (the order's activate flag clear, [`special_voice`]) says eventAcknowledge whatever `attackSpeech` is
        // (read from the executable, static; Armada II, Fleet Operations 3.x and 4, Roots).
        OrderKind::Special { .. } if profile.is_armada2() => match who.special {
            Some(s) if !s.speak => return None,
            Some(s) if s.attack && !s.deactivate => Line::Topic(VoiceTopic::Attack),
            _ => Line::Topic(VoiceTopic::Acknowledge),
        },
        // Armada I reads neither key; its special order is answered as the build-type orders (INTERIM:
        // not compared with its order handler).
        OrderKind::Build | OrderKind::Mine | OrderKind::Acknowledge | OrderKind::Special { .. } => Line::Topic(VoiceTopic::Acknowledge),
        OrderKind::Transport if who.station => return None,
        OrderKind::Transport => Line::Topic(VoiceTopic::Transport),
        OrderKind::Repair | OrderKind::RepairAt(_) => return repair(),
        // Roots disables the super-repair branch, so the order takes the plain repair path.
        OrderKind::PriorityRepair if profile == Profile::Fo4 => return repair(),
        OrderKind::PriorityRepair => Line::Topic(VoiceTopic::Acknowledge),
        OrderKind::Alert(AlertState::Red) => Line::Topic(VoiceTopic::RedAlert),
        OrderKind::Alert(AlertState::Yellow) => Line::Topic(VoiceTopic::YellowAlert),
        OrderKind::Alert(AlertState::Green) => Line::Topic(VoiceTopic::GreenAlert),
        OrderKind::Decommission => Line::Computer(if who.station { STATION_DECOMMISSION } else { SHIP_DECOMMISSION }),
        OrderKind::Recrew => Line::Computer(STATION_RECREWING),
        OrderKind::Refused => Line::Computer(INVALID_ACTION),
        // The engines say eventCloakEngage/Disengage when the cloak's state changes, not on the
        // order (see `SimEvent::CloakStarted` in `run_voices`).
        _ => return None,
    })
}

/// A voice slot as the engine reads it from the ODF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    /// The key is absent: the unit says nothing, and an alert falls back to its advisor line.
    Absent,
    /// The key names an event the table does not have (or, Fleet Operations 3.x, is absent):
    /// the table's first, empty event: silence, and no alert fallback.
    Silent,
    Event(String),
}

/// The slot of `topic` for `def` under `profile`. `known` says whether the events table has an
/// event of exactly that name.
pub fn slot(profile: Profile, def: &UnitDef, topic: VoiceTopic, known: &dyn Fn(&str) -> bool) -> Slot {
    let name = if topic.read_in(profile) { def.sounds.voice.get(topic) } else { None };
    match (topic.base(), name) {
        (_, Some(n)) if known(n) => Slot::Event(n.to_owned()),
        // A combat variant naming an unknown event says its stock topic's event.
        (Some(base), Some(_)) => slot(profile, def, base, known),
        (None, Some(_)) => Slot::Silent,
        // The 3.x hook reads an absent stock key as the empty first event, an absent variant as
        // its stock topic; the 4.x hooks and the plain engines leave both absent.
        (None, None) if profile == Profile::Fo3 => Slot::Silent,
        (Some(base), None) if profile == Profile::Fo3 => slot(profile, def, base, known),
        (_, None) => Slot::Absent,
    }
}

/// The combat situation around a unit, for the Fleet Operations variants.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Combat {
    pub enemies: u32,
    pub enemy_power: f32,
    pub friendly_power: f32,
    /// Seconds since the unit was last in combat.
    pub since_combat: Option<f64>,
}

/// The Fleet Operations hooks' choice of a combat variant (read from the executable, static;
/// the same in the 3.x and 4.x hooks): selecting with enemies around says the easy, normal or
/// hard combat line by the ratio of enemy power to friendly power plus the unit's
/// `attackPower` (below 0.6, above 1.5); without enemies within 60 s of combat, the after-combat
/// line; repairing with enemies around, the combat repair line; a move of more than 500 units
/// with enemies around, the flee line.
pub fn fo_variant(topic: VoiceTopic, c: &Combat, attack_power: f32, move_dist_sq: Option<f32>) -> VoiceTopic {
    match topic {
        VoiceTopic::Select if c.enemies > 0 => {
            let ratio = c.enemy_power / (c.friendly_power + attack_power);
            if ratio > 1.5 {
                VoiceTopic::SelectHardCombat
            } else if ratio < 0.6 {
                VoiceTopic::SelectEasyCombat
            } else {
                VoiceTopic::SelectCombat
            }
        }
        VoiceTopic::Select if c.since_combat.is_some_and(|s| s < 60.0) => VoiceTopic::SelectAfterCombat,
        VoiceTopic::Repair if c.enemies > 0 => VoiceTopic::RepairCombat,
        VoiceTopic::Move if c.enemies > 0 && move_dist_sq.is_some_and(|d| d > 250_000.0) => VoiceTopic::MoveFleeCombat,
        t => t,
    }
}

/// The event name a unit says for `line`, or `None` (silent).
pub fn say(profile: Profile, def: &UnitDef, line: Line, combat: &Combat, move_dist_sq: Option<f32>, known: &dyn Fn(&str) -> bool) -> Option<String> {
    let topic = match line {
        Line::Computer(name) => return Some(name.to_owned()),
        Line::Topic(t) if is_fleet_ops(profile) => fo_variant(t, combat, attack_power(def), move_dist_sq),
        Line::Topic(t) => t,
    };
    match slot(profile, def, topic, known) {
        Slot::Event(name) => Some(name),
        Slot::Silent => None,
        Slot::Absent => match topic {
            VoiceTopic::RedAlert => Some(COMPUTER_RED_ALERT.to_owned()),
            VoiceTopic::YellowAlert => Some(COMPUTER_YELLOW_ALERT.to_owned()),
            VoiceTopic::GreenAlert => Some(COMPUTER_GREEN_ALERT.to_owned()),
            _ => None,
        },
    }
}

/// Armada I's suppression of a captain topic said again within a second (read from the
/// executable, static; Armada II writes the same fields and never reads them).
#[derive(Debug, Default)]
pub struct SameTopic {
    last: Option<(VoiceTopic, f64)>,
}

impl SameTopic {
    pub const WINDOW: f64 = 0.999;

    /// Whether `topic` may be said at `now`; records it if so.
    pub fn admit(&mut self, now: f64, topic: VoiceTopic) -> bool {
        if self.last.is_some_and(|(t, at)| t == topic && now - at <= Self::WINDOW) {
            return false;
        }
        self.last = Some((topic, now));
        true
    }
}

#[derive(Resource, Default)]
struct VoiceState {
    same_topic: SameTopic,
    /// When each own unit last took part in a fight (hit or was hit), for the after-combat line.
    last_combat: HashMap<EntityId, f64>,
    /// The local player's race as [`sync_race`] last found it: the team race whose event a producer says.
    race: Option<String>,
    tries: BuildTries,
    /// The local player's armed units' combat situations, Fleet Operations only ([`assess_combat`]).
    situations: HashMap<EntityId, Assessment>,
}

/// Which producers have tried to start a build since the last look.
///
/// A yard tries the head of its queue when it comes to it after a build that ended, and again on every build order it is
/// given; a try that fails is heard. Between them it waits without a sound: it tests each update whether the head can be
/// paid now, and tries it only then (read from the executable, static; no hook replaces the test).
#[derive(Default)]
struct BuildTries {
    tick: Option<sta_sim::Tick>,
    /// The producers whose head waits, each with the newest build it has been given.
    waiting: HashMap<EntityId, u64>,
}

impl BuildTries {
    /// The producers that tried a head since the last call and left it waiting. The first look at a match, or at one
    /// loaded again, finds none.
    fn since(&mut self, tick: sta_sim::Tick, production: &[sta_sim::production::view::ProductionView]) -> Vec<EntityId> {
        let before = self.tick.replace(tick);
        if before == Some(tick) {
            return Vec::new();
        }
        let first = before.is_none_or(|before| tick < before);
        let known = std::mem::take(&mut self.waiting);
        let mut tried = Vec::new();
        for p in production.iter().filter(|p| p.jobs.first().is_some_and(waits)) {
            let newest = p.jobs.iter().filter_map(|job| job.queue_id).map(|id| id.0).max().unwrap_or(0);
            let known = known.get(&p.builder).copied();
            if !first && known.is_none_or(|known| newest > known) {
                tried.push(p.builder);
            }
            self.waiting.insert(p.builder, newest.max(known.unwrap_or(0)));
        }
        tried
    }
}

/// Whether a queue's head is neither started nor paid.
fn waits(job: &sta_sim::production::view::ProductionJobView) -> bool {
    job.queue_id.is_some() && !job.started && !job.paid
}

/// What the waiting build heads of `me`'s producers among `tried` lack (Armada II family), each lack once with the first
/// producer that has it, in the order of the producers: the first lack of a try
/// ([`sta_sim::production::afford::build_shortfall`]: dilithium, officers, crew, latinum, metal, biomatter; read from the
/// executable and the Fleet Operations hooks, static). Armada I: its start test was not read; Native is silent.
pub fn waiting_shortfalls(
    db: &sta_content::ContentDb,
    view: &sta_sim::WorldView,
    production: &[sta_sim::production::view::ProductionView],
    me: PlayerId,
    tried: &[EntityId],
) -> Vec<(EntityId, Shortfall)> {
    let mut lacks: Vec<(EntityId, Shortfall)> = Vec::new();
    if !super::rules::computer_names_refusals(db.profile()) {
        return lacks;
    }
    for p in production.iter().filter(|p| tried.contains(&p.builder) && view.unit(p.builder).is_some_and(|u| u.owner == me)) {
        if let Some(job) = p.jobs.first().filter(|job| waits(job))
            && let Some(lack) = sta_sim::production::afford::build_shortfall(db, view, me, job.def)
            && lacks.iter().all(|&(_, known)| known != lack)
        {
            lacks.push((p.builder, lack));
        }
    }
    lacks
}

/// Which hits are announced as an attack, and to whom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AttackAlerts {
    /// Whose hits the target's owner is told of.
    by: Attackers,
    /// The shooter's owner is told of every hit its ordnance lands.
    shooter_told: bool,
    /// A hit by a beneficial weapon tells nobody.
    beneficial_silent: bool,
    /// A planet has a line of its own; else it says the ship's.
    planet_line: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attackers {
    /// Anybody, the player's own ships included.
    Anybody,
    Enemies,
    /// Every other player.
    Others,
}

fn attack_alerts(profile: Profile) -> AttackAlerts {
    match profile {
        // Read from the executable, static: a hit is announced at its target and, by the ordnance, at its shooter;
        // neither asks for the relation of the two.
        Profile::Sta2Classic => AttackAlerts { by: Attackers::Anybody, shooter_told: true, beneficial_silent: false, planet_line: true },
        // The hooks add the test for a beneficial weapon to both (read from the hooks, static).
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => AttackAlerts { by: Attackers::Anybody, shooter_told: true, beneficial_silent: true, planet_line: true },
        // The target's side tests for an enemy (read from the executable, static); a shooter's line and one for planets
        // were not looked for.
        Profile::Sta1Classic => AttackAlerts { by: Attackers::Enemies, shooter_told: false, beneficial_silent: false, planet_line: false },
        // Ours.
        Profile::Native => AttackAlerts { by: Attackers::Others, shooter_told: false, beneficial_silent: false, planet_line: false },
    }
}

/// The captain's line of a Fleet Operations hook weapon that fires: the `eventFire` of a sleeper agent, a saboteur, a
/// repair weapon (once per activation, its costs paid) and the hooks' own cannon (once per cycle that finds a target;
/// read from the hooks, static). `None` for every other weapon and in the other games.
pub fn hook_fire_line(profile: Profile, w: &sta_content::WeaponDef) -> Option<&str> {
    use sta_content::def::FleetSpecialKind as Kind;
    let special = matches!(
        w.a2_special.as_ref().map(|s| &s.effect),
        Some(sta_content::A2Effect::FleetOps(ability)) if matches!(ability.kind, Kind::Sleeper { .. } | Kind::Sabotage { .. } | Kind::Repair)
    );
    w.sounds.event_fire.as_deref().filter(|_| super::rules::hook_weapons_speak(profile) && (special || w.launcher_in(&["cannonimp"])))
}

/// Adds the select / order / alert voices and the race hook.
pub struct VoicePlugin;

/// Asks for the voices of this frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct VoiceRun;

impl Plugin for VoicePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SimMsg>()
            .add_message::<OrderIssued>()
            .add_message::<OrderRefused>()
            .add_message::<SelectionChanged>()
            .add_message::<PlaySound>()
            .add_message::<StopSounds>()
            .init_resource::<VoiceConfig>()
            .init_resource::<VoiceState>()
            .init_resource::<Selection>()
            .add_systems(Update, (sync_race.in_set(crate::app::AudioStep::Race), assess_combat, run_voices.in_set(crate::app::AudioStep::Play).in_set(VoiceRun)).chain().in_set(GameSet::Audio).before(play_sounds));
    }
}

/// Tell the resolver the local player's race, when it changes.
fn sync_race(
    link: Option<Res<SimLink>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    chosen: Option<Res<crate::shared::local_player::LocalRace>>,
    mut resolver: ResMut<Resolver>,
    mut st: ResMut<VoiceState>,
    mut sent: Local<Option<Option<String>>>,
) {
    let (Some(link), Some(content), Some(me)) = (link, content, local.and_then(|l| l.0)) else { return };
    // The race the player chose (what the HUD and the music follow; `events.dat` tags its sounds
    // by the owning player's race, so a captured ship speaks the captor's). Without a chosen
    // race (the viewer, a bench scene), the race most of the player's units belong to, never
    // the first unit's: a skirmish start begins with shared helper units (`all_ai_pod`, race
    // `borg`) that are nobody's race.
    let race = chosen.map(|c| c.name.clone()).filter(|n| !n.trim().is_empty()).or_else(|| {
        sta_content::dominant_race(link.curr().units.iter().filter(|u| u.owner == me).filter_map(|u| content.0.unit(u.def)).map(|d| d.race.as_str())).map(str::to_owned)
    });
    if race.is_some() && sent.as_ref() != Some(&race) {
        resolver.0.set_race(race.as_deref());
        st.race.clone_from(&race);
        *sent = Some(race);
    }
}

/// Keep the local player's armed units' combat situations as the original engine does (Fo3, FleetOps4, Fo4; read from
/// the executable, static): a unit reassesses when [`REASSESS_TICKS`] of game time have passed since its last
/// assessment, or at once when a unit it tracks ([`combat_situation`]) has died; otherwise a line reads the last one.
/// A unit assesses from the first frame it has a weapon. Presentation only: nothing here reaches the simulation.
fn assess_combat(
    link: Option<Res<SimLink>>,
    scene: Option<Res<crate::frontend::scene::MenuScene>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    mut st: ResMut<VoiceState>,
) {
    let (Some(link), Some(content), None) = (link, content, scene) else {
        st.situations.clear();
        return;
    };
    let db = &content.0;
    if !is_fleet_ops(db.profile()) {
        st.situations.clear();
        return;
    }
    let me: PlayerId = local.and_then(|l| l.0).unwrap_or(link.player());
    let view = link.curr();
    let now = view.clock;
    let gone = |id: EntityId| view.unit(id).is_none_or(|u| u.hull[0] <= sta_sim::Fixed::ZERO || u.flags.contains(sta_sim::view::UnitFlags::DYING));
    st.situations.retain(|&id, _| view.unit(id).is_some_and(|u| u.owner == me));
    let mut upgrades = None;
    for u in view.units.iter().filter(|u| u.owner == me) {
        let due = st.situations.get(&u.id).is_none_or(|a| {
            now < a.at || now - a.at >= REASSESS_TICKS || a.tracked.iter().any(|&c| gone(c))
        });
        if !due {
            continue;
        }
        let upgrades = upgrades.get_or_insert_with(|| crate::render::fog::view_upgrades(db, view));
        match combat_situation(db, view, upgrades, me, u.id) {
            Some((combat, tracked)) => {
                st.situations.insert(u.id, Assessment { at: now, combat, tracked });
            }
            None => {
                st.situations.remove(&u.id);
            }
        }
    }
}

/// A station by its ODF class (`EntityKind`), not by a top speed of zero: a station can inherit a speed.
fn is_facility(def: &UnitDef) -> bool {
    sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Station
}

#[allow(clippy::too_many_arguments)]
fn run_voices(
    time: Option<Res<Time<Real>>>,
    link: Option<Res<SimLink>>,
    scene: Option<Res<crate::frontend::scene::MenuScene>>,
    content: Option<Res<ContentRes>>,
    local: Option<Res<LocalPlayer>>,
    cfg: Res<VoiceConfig>,
    (selection, resolver): (Res<Selection>, Res<Resolver>),
    mut selected: MessageReader<SelectionChanged>,
    (mut orders, mut refused): (MessageReader<OrderIssued>, MessageReader<OrderRefused>),
    mut sim: MessageReader<SimMsg>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    (script_sounds, movies): (Option<Res<crate::ui::presentation::ScriptSounds>>, Option<Res<crate::shared::movies::MoviesPlaying>>),
    mut was_cutscene: Local<bool>,
    mut st: ResMut<VoiceState>,
    mut out: MessageWriter<PlaySound>,
    mut stop: MessageWriter<StopSounds>,
) {
    let cutscene = crate::shared::run::cutscene_running(cine);
    // A line of ours still playing when the cutscene starts is cut. Only `Bus::Voice`'s static
    // sounds stop (alerts and acknowledgements): scripted lines are on `Bus::ScriptVoice` and a movie's
    // sound is a stream the mixer does not list, so neither is touched.
    if cutscene && !*was_cutscene {
        stop.write(StopSounds { bus: Bus::Voice });
    }
    *was_cutscene = cutscene;
    // Also dropped (not queued) while a script's message or music plays or a movie plays.
    let silenced = crate::ui::presentation::event_voices_silenced(cutscene, script_sounds.as_deref(), movies.as_deref());
    // The menu scene's ships are scenery: no unit speaks in the front end. Nor during a script's
    // cineractive: its alerts and acknowledgements clash with the narration, and what happens
    // meanwhile is dropped, not queued for afterwards (the script's own lines go through
    // `ui::presentation`, not here). The Armada II event audio queue drops (does not queue) a
    // request in those states, and while a script stream plays or a movie plays (read from the
    // executable, static; not measured on the running original).
    let (Some(link), Some(content), None, false) = (link, content, scene, silenced) else {
        selected.clear();
        orders.clear();
        refused.clear();
        sim.clear();
        return;
    };
    let st = &mut *st;
    let db = &content.0;
    let profile = db.profile();
    let now = time.map_or(0.0, |t| t.elapsed_secs_f64());
    let me: PlayerId = local.and_then(|l| l.0).unwrap_or(link.player());
    let view = link.curr();
    let def_of = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).and_then(|u| db.unit(u.def));
    let mine = |id: EntityId| view.unit(id).is_some_and(|u| u.owner == me);
    let known = |n: &str| resolver.0.event(n).is_some();
    let has_shipyard = || view.units.iter().any(|u| u.owner == me && db.unit(u.def).is_some_and(|d| d.class.0 == "shipyard"));
    let owned = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).is_some_and(|u| u.owner == me);
    // A computer's line said at a unit: its owner hears it, and everybody when the event is `Global` (read from the
    // executable, static).
    let global = |name: &str| resolver.0.event(name).is_some_and(|e| e.global);
    let heard = |id: EntityId, name: &str| owned(id) || global(name);
    // The race an event is said in that is raised at a unit without naming one: the unit's own (read from the
    // executable, static).
    let race_of = |id: EntityId| {
        let given = view.attrs.races.iter().find(|r| r.0 == id).map(|r| r.1.as_str());
        given.or_else(|| def_of(id).map(|d| d.race.as_str())).filter(|r| !r.trim().is_empty()).map(str::to_owned)
    };
    // Where an event raised at a unit is marked on the minimap: at the unit, in the last view for one that is gone.
    let place = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).map(|u| u.pos);
    let alerts = attack_alerts(profile);
    // Fights first, so a select in the same frame already knows the unit was in combat.
    let mut hits = Vec::new();
    // The hits announced at their target, and the shooters whose ordnance hit something.
    let mut alert_hits = Vec::new();
    let mut shooters = Vec::new();
    let mut hook_fires: Vec<(EntityId, sta_sim::ContentKey)> = Vec::new();
    let mut cloaks = Vec::new();
    let mut computer_lines = Vec::new();
    let mut builds = Vec::new();
    let mut separated = Vec::new();
    let mut shot_events = Vec::new();
    let mut replacement_lines = Vec::new();
    let mut cancels = Vec::new();
    let mut refusals = Vec::new();
    let mut pauses = Vec::new();
    let (mut fusions, mut fusions_off) = (Vec::new(), Vec::new());
    for SimMsg(ev) in sim.read() {
        match ev {
            SimEvent::BuildStarted { builder, what } => builds.push((*builder, Some(*what), BuildPhase::Begin)),
            SimEvent::Built { builder, id } => builds.push((*builder, view.unit(*id).map(|u| u.def), BuildPhase::Complete)),
            SimEvent::Replaced { old, new, .. } => separated.push((*old, *new)),
            SimEvent::NebulaEntered { id } => computer_lines.push((*id, ENTERING_DANGEROUS_NEBULA)),
            SimEvent::NebulaWarning { id } => computer_lines.push((*id, NEBULA_DEATH_IMMINENT)),
            SimEvent::SalvageTowStarted { id } => computer_lines.push((*id, SALVAGE_TOW)),
            SimEvent::Hit { target, by, weapon, .. } => {
                let registered = ev.registered_hit(Some(&**db)).is_some();
                if registered {
                    hits.push((*target, *by));
                }
                let gun = db.weapon(*weapon);
                let quiet = alerts.beneficial_silent && gun.is_some_and(|w| w.base.beneficial == Some(true));
                if registered && !quiet {
                    alert_hits.push((*target, *by));
                }
                // An explosion's ring and a repulsion wave name no weapon: they tell their target only.
                if alerts.shooter_told && !quiet && gun.is_some() && !shooters.contains(by) {
                    shooters.push(*by);
                }
                if let Some(name) = db.weapon(*weapon).and_then(|w| w.sounds.shot_info.clone()) {
                    shot_events.push((*target, name));
                }
            }
            SimEvent::Fired { shooter, weapon, .. }
                if !hook_fires.contains(&(*shooter, *weapon)) && db.weapon(*weapon).is_some_and(|w| hook_fire_line(profile, w).is_some()) =>
            {
                hook_fires.push((*shooter, *weapon));
            }
            SimEvent::CloakStarted { id, on, .. } => cloaks.push((*id, *on)),
            SimEvent::BuildCancelled { builder, what } => cancels.push((*builder, *what)),
            SimEvent::StartRefused { by, shortage } => refusals.push((*by, *shortage)),
            SimEvent::PauseLanded { owner, weapon, at } => pauses.push((*owner, *weapon, *at)),
            SimEvent::FusionStarted { leader, weapon } => fusions.push((*leader, *weapon)),
            SimEvent::FusionCancelled { owner, weapon } => fusions_off.push((*owner, *weapon)),
            SimEvent::ReplacementSaid { speaker, weapon } => {
                if let Some(name) = db.weapon(*weapon).and_then(|w| w.replace.as_ref()).and_then(|r| r.options.event.clone()) {
                    replacement_lines.push((*speaker, name));
                }
            }
            _ => {}
        }
    }
    // The after-combat line counts from the last hit an enemy's ordnance or explosion dealt the unit; firing does not
    // count, and cloaking forgets the fight (read from the executable, static).
    let enemy = |a: PlayerId, b: PlayerId| a.is_player() && b.is_player() && !sta_sim::context::is_friend(view, a, b);
    for &(target, by) in &hits {
        let owner_of = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).map(|u| u.owner);
        if mine(target) && owner_of(by).is_some_and(|o| enemy(o, me)) {
            st.last_combat.insert(target, now);
        }
    }
    for &(id, on) in &cloaks {
        if on {
            st.last_combat.remove(&id);
        }
    }
    let mut speak = |st: &mut VoiceState, id: EntityId, line: Line, move_dist_sq: Option<f32>| {
        let Some(def) = def_of(id) else { return };
        // Fleet Operations only: the situation of the last assessment, not a count made for this line.
        let situation = st.situations.get(&id).map_or_else(Combat::default, |a| a.combat);
        let combat = Combat { since_combat: st.last_combat.get(&id).map(|t| now - t), ..situation };
        let Some(name) = say(profile, def, line, &combat, move_dist_sq, &known) else { return };
        if let Line::Topic(t) = line
            && profile == Profile::Sta1Classic
            && !st.same_topic.admit(now, t)
        {
            return;
        }
        out.write(PlaySound { name, at: place(id), bus: Bus::Voice, source: None, impact: None, race: None });
    };

    if selected.read().count() > 0 {
        // Only the player's own units speak when selected, not an enemy structure being looked at.
        if let Some(id) = selection.0.iter().copied().find(|&id| mine(id)) {
            speak(st, id, Line::Topic(VoiceTopic::Select), None);
        }
    }
    for o in orders.read() {
        // The first of the ordered units speaks; if it has nothing to say, nobody does.
        let Some(&id) = o.units.iter().find(|&&id| mine(id)) else { continue };
        let special = match o.kind {
            OrderKind::Special { slot, activate } => special_voice(db, view, &o.units, id, slot, activate),
            _ => None,
        };
        let who = Speaker { station: def_of(id).is_some_and(is_facility), has_shipyard: has_shipyard(), special };
        // A tender assisting a friendly ship is giving service. A yard is
        // irrelevant to that acknowledgement. The sim still judges beam eligibility.
        // A tender's repair-other order says `eventRepairTargetShip`, or `eventRepairTargetStation` when the target
        // is a station (the class's station flag; read from the executable, static), a damaged repair yard too. A
        // whole yard it could dock at is for its own repairs instead.
        let assisting = match o.kind {
            OrderKind::RepairAt(target)
                if profile.is_armada2()
                    && target != id
                    && def_of(id).is_some_and(|d| d.class.0 == "repairship") =>
            {
                view.unit(target).filter(|u| {
                    sta_sim::context::is_friend(view, me, u.owner)
                        && u.hull[0] > sta_sim::Fixed::ZERO
                        && !u.flags.contains(sta_sim::view::UnitFlags::DYING)
                }).and_then(|u| db.unit(u.def)).and_then(|d| match sta_sim::world::EntityKind::of_def(d) {
                    sta_sim::world::EntityKind::Craft => Some(VoiceTopic::RepairTargetShip),
                    sta_sim::world::EntityKind::Station if sta_sim::context::looks_damaged(db, view, target) || !sta_sim::context::repair_yard_for(db, view, me, target) => {
                        Some(VoiceTopic::RepairTargetStation)
                    }
                    _ => None,
                })
            }
            _ => None,
        };
        let line = if let Some(topic) = assisting {
            Line::Topic(topic)
        } else if let Some(line) = topic_for_order(profile, o.kind, who) {
            line
        } else {
            continue;
        };
        let dist_sq = o.to.zip(view.unit(id).map(|u| u.pos)).map(|(to, at)| {
            let (a, b) = (to.to_f32(), at.to_f32());
            (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
        });
        speak(st, id, line, dist_sq);
    }
    // A cloak's state change: the craft says `eventCloakEngage` when an engage is accepted and
    // `eventCloakDisengage` when a disengage starts (read from the executable, static; gated on
    // the craft flag, and stations are craft objects, so a station with the key speaks too). Said for
    // the local player's own units, once per change.
    for (id, on) in cloaks {
        if mine(id) {
            speak(st, id, Line::Topic(if on { VoiceTopic::CloakEngage } else { VoiceTopic::CloakDisengage }), None);
        }
    }
    // A build's start and end ([`build_lines`]) and the cancel of a running one ([`cancel_lines`]), each said at the producer.
    for (builder, what, phase) in builds {
        let (Some(producer), Some(item)) = (def_of(builder), what.and_then(|k| db.unit(k))) else { continue };
        for name in build_lines(profile, &producer.class.0, item, phase) {
            if heard(builder, name) {
                speak(st, builder, Line::Computer(name), None);
            }
        }
    }
    for (builder, what) in cancels {
        let (Some(producer), Some(item)) = (def_of(builder), db.unit(what)) else { continue };
        for name in cancel_lines(profile, &producer.class.0, item) {
            if heard(builder, name) {
                speak(st, builder, Line::Computer(name), None);
            }
        }
    }
    // A craft the nebula's hit destroyed this tick is only in the previous view.
    for (id, name) in computer_lines {
        if heard(id, name) {
            speak(st, id, Line::Computer(name), None);
        }
    }
    // The computer's answer to a transport the clicked object refuses, whoever is selected (read from the executable,
    // static).
    if refused.read().any(|r| r.0 == OrderKind::Transport) && super::rules::computer_names_refusals(profile) && known(UNABLE_TO_TRANSPORT) {
        out.write(PlaySound { name: UNABLE_TO_TRANSPORT.to_owned(), at: None, bus: Bus::Voice, source: None, impact: None, race: None });
    }
    // A start the team could not pay, and each of the player's build heads that was tried in vain ([`BuildTries`],
    // [`waiting_shortfalls`]): the line of the first lack ([`refusal_line`]) or, for officers, the team race's
    // `insufficientOfficersEvent` (absent or unknown: silent; the local player's own only, whose race is known here).
    if profile.is_armada2() {
        let officers = st.race.as_deref().and_then(|race| db.race_officer_event(race)).filter(|n| known(n));
        let alternative = st.race.as_deref().is_some_and(|race| db.race_alternative_biomatter(race));
        let mut lacks: Vec<(EntityId, Shortfall)> = refusals;
        let tried = st.tries.since(view.tick, link.production());
        lacks.extend(waiting_shortfalls(db, view, link.production(), me, &tried));
        for (by, shortage) in lacks {
            let own = owned(by);
            let line = if shortage == Shortfall::Officers { officers.filter(|_| own) } else { refusal_line(shortage, alternative) };
            if let Some(name) = line.filter(|name| own || global(name)) {
                out.write(PlaySound { name: name.to_owned(), at: place(by), bus: Bus::Voice, source: None, impact: None, race: None });
            }
        }
    }
    // A separating weapon says its `eventFire` as the craft separates (read from the executable, static): the captain
    // line of the local player's own craft; a name the events table does not have is silent. Other replacements (a
    // rank promotion, an upgrade) say nothing here: only one that leaves the separation's first part.
    let separation = sta_sim::specials::galaxy_separation_product(db);
    for (old, new) in separated {
        let parted = separation.is_some_and(|k| view.unit(new).is_some_and(|u| u.def == k));
        if !parted || !owned(old) {
            continue;
        }
        let line = def_of(old).into_iter().flat_map(|d| sta_sim::specials::specials_of(db, d)).find_map(|(_, w)| {
            matches!(w.a2_special.as_ref().map(|s| &s.effect), Some(sta_content::A2Effect::GalaxySeparate)).then(|| w.sounds.event_fire.clone()).flatten()
        });
        if let Some(name) = line.filter(|n| known(n)) {
            out.write(PlaySound { name, at: place(old), bus: Bus::Voice, source: None, impact: None, race: None });
        }
    }
    // A fusing weapon says its `eventFire` as its ships start to gather: the captain line of the local player's own
    // leader. When the fusion is called off, the computer says its `eventCancel` to every player of that race (the
    // owner's seat is not asked; both read from the executable, static). Names the events table does not have are silent.
    for (leader, weapon) in fusions {
        let line = db.weapon(weapon).and_then(|w| w.sounds.event_fire.clone());
        if let Some(name) = line.filter(|n| owned(leader) && known(n)) {
            out.write(PlaySound { name, at: place(leader), bus: Bus::Voice, source: None, impact: None, race: None });
        }
    }
    let seat_race = |player| view.attrs.seats.iter().find(|s| s.player == player).and_then(|s| s.race.as_deref());
    let of_my_race = |owner| owner == me || seat_race(owner).zip(seat_race(me)).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
    for (owner, weapon) in fusions_off {
        let line = db.weapon(weapon).and_then(|w| w.sounds.event_cancel.clone());
        if let Some(name) = line.filter(|n| known(n) && of_my_race(owner)) {
            out.write(PlaySound { name, at: None, bus: Bus::Voice, source: None, impact: None, race: None });
        }
    }
    // A Fleet Operations hook weapon that fired ([`hook_fire_line`]): the captain's line of the player's own craft; a name
    // the events table does not have is silent.
    for (shooter, weapon) in hook_fires {
        let line = db.weapon(weapon).and_then(|w| hook_fire_line(profile, w));
        if let Some(name) = line.filter(|n| owned(shooter) && known(n)) {
            out.write(PlaySound { name: name.to_owned(), at: place(shooter), bus: Bus::Voice, source: None, impact: None, race: race_of(shooter) });
        }
    }
    // An ordnance's `shotInfo` entry, triggered at the unit it hit with no race argument, so in that unit's race (every
    // engine; read from the executables, static); a name the events table does not have is silent.
    for (target, name) in shot_events {
        if heard(target, &name) && known(&name) {
            out.write(PlaySound { name, at: place(target), bus: Bus::Voice, source: None, impact: None, race: race_of(target) });
        }
    }
    // A replacement weapon's `replacementEvent` (Fleet Operations hooks; read from the hooks, static): the
    // speaker's captain line. The captain-voice routine first tests that the speaker is the local player's, so
    // only its owner hears it, `Global` or not; a name the events table does not have is silent. It names no race, so the
    // speaker's own speaks.
    for (speaker, name) in replacement_lines {
        if owned(speaker) && known(&name) {
            out.write(PlaySound { name, at: place(speaker), bus: Bus::Voice, source: None, impact: None, race: race_of(speaker) });
        }
    }
    // The computer's warning of a pause, at the pause's place.
    for (by, weapon, at) in pauses {
        let Some(name) = pause_warning::event(profile, db.weapon(weapon)) else { continue };
        let heard = |info: super::EventInfo| pause_warning::reaches(profile, info.global, &resolver.0.event_show(name), view, me, by);
        if resolver.0.event(name).is_some_and(heard) {
            out.write(PlaySound { name: name.to_owned(), at: Some(at), bus: Bus::Voice, source: None, impact: None, race: None });
        }
    }
    // An attack ([`attack_alerts`]): announced at the unit hit by its kind, and at the shooter as a fight begun.
    let mut announce = |id: EntityId, name: &str| {
        if heard(id, name) {
            out.write(PlaySound { name: name.to_owned(), at: place(id), bus: Bus::Voice, source: None, impact: None, race: None });
        }
    };
    let owner_of = |id: EntityId| view.unit(id).or_else(|| link.prev().unit(id)).map(|u| u.owner);
    for (target, by) in alert_hits {
        let Some(owner) = owner_of(target).filter(|o| o.is_player()) else { continue };
        let told = match alerts.by {
            Attackers::Anybody => true,
            Attackers::Enemies => owner_of(by).is_some_and(|o| enemy(o, owner)),
            Attackers::Others => owner_of(by).is_some_and(|o| o != owner),
        };
        if told {
            let def = def_of(target);
            announce(target, if alerts.planet_line && def.is_some_and(|d| d.class.0 == "planet") {
                &cfg.names.planet_attack
            } else if def.is_some_and(is_facility) {
                &cfg.names.base_under_attack
            } else {
                &cfg.names.fleet_engaged
            });
        }
    }
    for by in shooters {
        if owner_of(by).is_some_and(|o| o.is_player()) {
            announce(by, &cfg.names.fleet_engaged);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AudioPlugin, Call, CallLog, EventInfo, Mixer, NullAudio, Sound, SoundResolver};
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use sta_content::ContentDb;
    use sta_sim::command::LocalRouter;
    use sta_sim::fake::ScriptedSource;

    /// Resolves every name; records the race it was given. Every name is an event except those
    /// starting with `Unknown`; the alerts have a 20 s interval, the rest none.
    struct Any(Arc<Mutex<Vec<Option<String>>>>);
    impl SoundResolver for Any {
        fn resolve(&mut self, name: &str) -> Option<Sound> {
            Some(Sound { name: name.to_owned(), sample_rate: 8000, frames: Arc::from(vec![[0.0, 0.0]]) })
        }
        fn set_race(&mut self, race: Option<&str>) {
            self.0.lock().unwrap().push(race.map(str::to_owned));
        }
        fn event(&self, name: &str) -> Option<EventInfo> {
            let id = name.bytes().fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
            let interval = if matches!(name, "BaseUnderAttack" | "EnemyEngaged") { 20.0 } else { 0.0 };
            (!name.starts_with("Unknown")).then_some(EventInfo { id, voice: true, priority: 1, interval, global: name.starts_with("Global") })
        }
    }

    fn known(n: &str) -> bool {
        !n.starts_with("Unknown")
    }

    fn voiced(name: &str, keys: &[(VoiceTopic, &str)]) -> UnitDef {
        let mut d = UnitDef::new(name, "craft");
        for (t, n) in keys {
            d.sounds.voice.set(*t, Some((*n).into()));
        }
        d
    }

    fn db(profile: Profile) -> ContentDb {
        db_with(profile, |_| {})
    }

    /// The test units, `tweak` applied to the cruiser; also a yard, a rig, a research station, a separating weapon
    /// (`sep`, on the `galaxy`) and the part a separation leaves, a plain beam (`phaser`, on no unit) and an item of
    /// each `constructionVoice` value 1 to 5 (`cv1` .. `cv5`).
    fn db_with(profile: Profile, tweak: impl Fn(&mut UnitDef)) -> ContentDb {
        let mut cruiser = voiced("cruiser", &[(VoiceTopic::Select, "CruiserSelect"), (VoiceTopic::Move, "CruiserMove"), (VoiceTopic::Acknowledge, "CruiserAck"), (VoiceTopic::CloakEngage, "CruiserCloak"), (VoiceTopic::CloakDisengage, "CruiserUncloak")]);
        cruiser.race = "federation".into();
        cruiser.movement = sta_content::MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        let mut warbird = voiced("warbird", &[(VoiceTopic::Select, "WarbirdSelect"), (VoiceTopic::Move, "WarbirdMove"), (VoiceTopic::Attack, "WarbirdAttack")]);
        warbird.race = "romulan".into();
        warbird.movement = cruiser.movement;
        let mut mute = UnitDef::new("mute", "craft");
        mute.movement = cruiser.movement;
        let mut base = UnitDef::new("base", "starbase");
        base.race = "federation".into();
        base.sounds.voice.set(VoiceTopic::CloakEngage, Some("BaseCloak".into()));
        // A shared helper unit of another race, as Roots' start loadouts open with.
        let mut pod = UnitDef::new("pod", "starbase");
        pod.race = "borg".into();
        let mut tender = UnitDef::new("tender", "repairship");
        tender
            .sounds
            .voice
            .set(VoiceTopic::RepairTargetShip, Some("HelpShip".into()));
        tender.sounds.voice.set(VoiceTopic::RepairTargetStation, Some("HelpStation".into()));
        tender.movement = cruiser.movement;
        tweak(&mut cruiser);
        let mut sep = sta_content::WeaponDef::new("sep", "separatingweapon", sta_content::WeaponKind::Beam);
        sep.a2_special = sep_special();
        sep.sounds.event_fire = Some("Separate".into());
        let mut galaxy = UnitDef::new("galaxy", "craft");
        galaxy.movement = cruiser.movement;
        galaxy.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("sep"), node: String::new(), arc: None });
        // The craft a separation leaves in the ship's place (a lookup name the engine uses), and a plain beam.
        let mut part = UnitDef::new("fsaucer", "craft");
        part.movement = cruiser.movement;
        let mut join = sta_content::WeaponDef::new("join", "fusingweapon", sta_content::WeaponKind::Beam);
        join.sounds.event_fire = Some("Separate".into());
        join.sounds.event_cancel = Some("MadeUpSwap".into());
        let phaser = sta_content::WeaponDef::new("phaser", "beam", sta_content::WeaponKind::Beam);
        let mut builder = ContentDb::builder().profile(profile).weapon(sep).weapon(join).weapon(phaser).unit(galaxy).unit(part);
        // Ordnance with a `shotInfo` event: an ordinary one, a `Global` one and one the events table does not have.
        for (name, event) in [("shot_plain", "ShotSpark"), ("shot_global", "GlobalSpark"), ("shot_unknown", "UnknownSpark")] {
            let mut shot = sta_content::WeaponDef::new(name, "photontorpedo", sta_content::WeaponKind::Projectile);
            shot.sounds.shot_info = Some(event.into());
            builder = builder.weapon(shot);
        }
        // A launcher of a pause that names the computer's event 8.
        let mut pause = sta_content::WeaponDef::new("pause", "areamissile", sta_content::WeaponKind::Projectile);
        pause.base.hit_chance_mode = 8;
        builder = builder.weapon(pause);
        // Replacement weapons with a `replacementEvent`: an ordinary one, a `Global` one and one the events table does not have.
        for (name, event) in [("swap_plain", "MadeUpSwap"), ("swap_global", "GlobalSwap"), ("swap_unknown", "UnknownSwap")] {
            let mut swap = sta_content::WeaponDef::new(name, "replaceweapon", sta_content::WeaponKind::Beam);
            let raw = sta_odf::resolve(name, &mut |_| Some(format!("classLabel = replaceweapon\nreplacement0Class0 = cruiser\nreplacementEvent = \"{event}\"\n"))).unwrap();
            swap.replace = sta_content::lifecycle::replace_def(&raw);
            builder = builder.weapon(swap);
        }
        // A shot whose hits its target does not register.
        let mut quiet = sta_content::WeaponDef::new("quiet_shot", "photontorpedo", sta_content::WeaponKind::Projectile);
        quiet.fleet_policy.suppress_retaliation = true;
        builder = builder.weapon(quiet);
        // A beneficial shot with no event of its own (a heal).
        let mut heal = sta_content::WeaponDef::new("heal_shot", "photontorpedo", sta_content::WeaponKind::Projectile);
        heal.base.beneficial = Some(true);
        builder = builder.weapon(heal);
        // A long-range special weapon (on no unit unless a test adds it) and a sensor upgrade pod (x1.5).
        let mut lance = sta_content::WeaponDef::new("lance", "lance", sta_content::WeaponKind::Beam);
        lance.range = sta_sim::Fixed::from_int(2000);
        lance.a2_special = sep_special();
        builder = builder.weapon(lance);
        // A cloak-detection special of the class that sees cloaked units, on no unit unless a test adds it.
        let mut grid = sta_content::WeaponDef::new("grid", "detectcloak", sta_content::WeaponKind::Beam);
        grid.a1_special = Some(sta_content::A1SpecialDef { detect_class: 3, ..sta_content::A1SpecialDef::new(sta_content::A1SpecialKind::DetectCloak) });
        builder = builder.weapon(grid);
        // An enemy craft whose class is invalid as a target (`invalidAsTarget`).
        let mut decoy = UnitDef::new("decoy", "craft");
        decoy.race = "romulan".into();
        decoy.invalid_as_target = true;
        builder = builder.unit(decoy);
        let mut sensor_pod = UnitDef::new("sensor_pod", "starbase");
        sensor_pod.system_upgrade = Some(sta_content::SystemUpgrade { system: sta_content::UpgradeSystem::Sensors, tier: 2, multiplier: sta_sim::Fixed::from_f64(1.5) });
        builder = builder.unit(sensor_pod);
        // A sleeper agent and the hooks' own cannon with an `eventFire`; a plain beam that names one too.
        let mut agent = sta_content::WeaponDef::new("agent", "sleeperagent", sta_content::WeaponKind::Beam);
        agent.a2_special = sep_special().map(|s| sta_content::A2SpecialDef {
            effect: sta_content::A2Effect::FleetOps(sta_content::def::FleetSpecial {
                kind: sta_content::def::FleetSpecialKind::Sleeper { award_xp: false }, cost: [sta_sim::Fixed::ZERO; 4], crew_cost: sta_sim::Fixed::ZERO,
            }),
            ..s
        });
        for mut w in [agent, sta_content::WeaponDef::new("cannon", "cannonimp", sta_content::WeaponKind::Projectile), sta_content::WeaponDef::new("plain", "phaser", sta_content::WeaponKind::Beam)] {
            w.sounds.event_fire = Some(format!("Fire{}", w.odf));
            builder = builder.weapon(w);
        }
        for (name, class) in [("yard", "shipyard"), ("rig", "constructionrig"), ("lab", "research"), ("world", "planet")] {
            builder = builder.unit(UnitDef::new(name, class));
        }
        for value in 1..=5 {
            let mut item = UnitDef::new(&format!("cv{value}"), "craft");
            item.sounds.construction_voice = Some(value);
            builder = builder.unit(item);
        }
        builder
            .unit(tender)
            .unit(cruiser)
            .unit(warbird)
            .unit(mute)
            .unit(base)
            .unit(pod)
            .build()
            .unwrap()
    }

    fn sep_special() -> Option<sta_content::A2SpecialDef> {
        Some(sta_content::A2SpecialDef {
            effect: sta_content::A2Effect::GalaxySeparate,
            target: sta_content::A2Target::Immediate,
            duration: 1,
            flight: 1,
            max_targets: 1,
            hit_condition: 0,
            projectile: false,
        })
    }

    const WORLD: &str = r#"{ units: [
        { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
        { id: 2, def: "warbird", owner: 0, rails: [{ at: 0, pos: { x: 10, y: 0, z: 0 } }] },
        { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
        { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
        { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
      ], events: [] }"#;

    struct Rig {
        app: App,
        log: CallLog,
        races: Arc<Mutex<Vec<Option<String>>>>,
    }

    fn rig(timeline: &str) -> Rig {
        rig_as(timeline, Profile::Sta2Classic)
    }

    fn rig_as(timeline: &str, profile: Profile) -> Rig {
        let db = db(profile);
        let source = ScriptedSource::from_json5(timeline, &db).unwrap();
        let (null, log) = NullAudio::new();
        let races = Arc::new(Mutex::new(Vec::new()));
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(0.1)))
            .configure_sets(Update, (GameSet::SimLink, GameSet::Audio).chain())
            .insert_non_send(Mixer::new(Box::new(null)))
            .add_plugins((crate::sim_link::SimLinkPlugin, AudioPlugin::default()))
            .insert_resource(Resolver(Box::new(Any(races.clone()))))
            .insert_resource(ContentRes(Arc::new(db)))
            .insert_resource(LocalPlayer(Some(PlayerId(0))))
            .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)));
        app.update();
        app.update();
        log.drain();
        Rig { app, log, races }
    }

    impl Rig {
        /// One frame; the voice names played in it.
        fn frame(&mut self) -> Vec<String> {
            self.app.update();
            self.log
                .drain()
                .into_iter()
                .filter_map(|c| match c {
                    // SfxPlugin is part of AudioPlugin: leave its positional sounds out.
                    Call::Play { name, bus: Bus::Voice, at } => {
                        assert_eq!(at, None, "voices are non-positional");
                        Some(name)
                    }
                    _ => None,
                })
                .collect()
        }

        fn order(&mut self, units: &[u32], kind: OrderKind) {
            self.app.world_mut().write_message(OrderIssued { units: units.iter().map(|&u| EntityId(u)).collect(), kind, to: None });
        }

        fn select(&mut self, units: &[u32]) {
            self.app.world_mut().resource_mut::<Selection>().0 = units.iter().map(|&u| EntityId(u)).collect();
            self.app.world_mut().write_message(SelectionChanged);
        }

        /// Frames until the game clock reaches `tick`, discarding the log.
        fn until(&mut self, tick: sta_sim::Tick) {
            while self.app.world().resource::<SimLink>().curr().clock < tick {
                self.frame();
            }
        }

        fn move_far(&mut self, unit: u32) {
            let to = Some(sta_sim::Vec3::from_f32([0.0, 0.0, 2000.0]));
            self.app.world_mut().write_message(OrderIssued { units: vec![EntityId(unit)], kind: OrderKind::Move, to });
        }

        /// Frames until `secs` have passed (0.1 s each), discarding the log.
        fn wait(&mut self, secs: f64) {
            for _ in 0..(secs / 0.1).ceil() as usize {
                self.frame();
            }
        }
    }

    const ALL_PROFILES: [Profile; 6] = [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    #[test]
    fn only_a_tender_assisting_a_friendly_unit_uses_its_target_voice() {
        // Scripted units default to zero hull. Keep one wreck for the negative case.
        let world = WORLD
            .replace("def: \"mute\"", "def: \"tender\"")
            .replace("rails:", "hull: 84, hull_now: 63, rails:")
            .replacen("hull_now: 63", "hull_now: 0", 1);
        for profile in Profile::ALL {
            for (speaker, target, assist) in [
                (3, 2, Some("HelpShip")),
                (3, 4, Some("HelpStation")), // a station (no repair yard): the station line
                (3, 1, None),  // zero hull
                (3, 3, None),  // self
                (3, 9, None),  // hostile
                (3, 42, None), // missing
                (2, 3, None),  // ordinary ship
            ] {
                let mut r = rig_as(&world, profile);
                r.order(&[speaker], OrderKind::RepairAt(EntityId(target)));
                let expected = match assist {
                    Some(line) if profile.is_armada2() => line,
                    _ => CANNOT_REPAIR,
                };
                assert_eq!(r.frame(), [expected], "{profile:?} {speaker} -> {target}");
            }
            // A damaged repair yard is repaired. A whole one is for the tender's own repair (`eventRepair`, which it
            // does not author).
            let yard = world.replace("def: \"base\"", "def: \"yard\"");
            for (yard, line) in [(yard.clone(), profile.is_armada2().then_some("HelpStation")), (yard.replace("hull_now: 63", "hull_now: 84"), None)] {
                let mut r = rig_as(&yard, profile);
                r.order(&[3], OrderKind::RepairAt(EntityId(4)));
                assert_eq!(r.frame(), Vec::from_iter(line.map(String::from)), "{profile:?}: tender -> own yard");
            }
        }
    }

    /// A waiting head says its first lack in the start's test order; Armada II family only.
    #[test]
    fn a_waiting_build_head_names_its_first_lack() {
        use sta_sim::production::view::{ProductionJobView, ProductionView};
        use sta_sim::view::PlayerView;
        let fx = |n: i32| sta_sim::Fixed::from_int(n);
        for profile in ALL_PROFILES {
            let db = db_with(profile, |d| {
                d.build.officers = fx(5);
                d.crew = fx(10);
                d.build.cost = vec![fx(100), fx(20), fx(50), fx(30)];
            });
            let item = db.key("cruiser").unwrap();
            let yard = |id: u32, owner: u8| {
                let mut u = sta_sim::world::Entity::new(
                    sta_sim::world::EntityKind::Station,
                    db.key("yard").unwrap(),
                    PlayerId(owner),
                    sta_sim::Vec3::ZERO,
                    (fx(0), fx(1)),
                    sta_content::MoveStats::default(),
                )
                .view();
                u.id = EntityId(id);
                u
            };
            let view = |owner: u8, resources: [i32; 4], officers: [i32; 2], crew: i32| sta_sim::WorldView {
                units: vec![yard(7, owner), yard(8, owner)],
                players: vec![PlayerView {
                    id: PlayerId(0),
                    team: sta_sim::TeamId(0),
                    resources: resources.map(fx).to_vec(),
                    officers: officers.map(fx),
                    eliminated: false,
                    relations: Vec::new(),
                    crew: Some(fx(crew)),
                }],
                ..Default::default()
            };
            let head = |builder: u32, started: bool, paid: bool| ProductionView {
                builder: EntityId(builder),
                jobs: vec![ProductionJobView { queue_id: Some(sta_sim::command::BuildQueueId(1)), def: item, progress: fx(0), paid, started }],
                site: None,
                portal: None,
                research: None,
                officer_upgrades: None,
            };
            let waits = |v: &sta_sim::WorldView, p: &[ProductionView]| waiting_shortfalls(&db, v, p, PlayerId(0), &[EntityId(7), EntityId(8)]);
            // Each stage gives the team what the one before lacked.
            for (resources, officers, crew, lack) in [
                ([99, 0, 0, 0], [3, 7], 0, Some(Shortfall::Resource(0))),
                ([100, 0, 0, 0], [3, 7], 0, Some(Shortfall::Officers)),
                ([100, 0, 0, 0], [2, 7], 9, Some(Shortfall::Crew)),
                ([100, 19, 0, 0], [2, 7], 10, Some(Shortfall::Resource(1))),
                ([100, 20, 49, 0], [2, 7], 10, Some(Shortfall::Resource(2))),
                ([100, 20, 50, 29], [2, 7], 10, Some(Shortfall::Resource(3))),
                ([100, 20, 50, 30], [2, 7], 10, None),
                // A limit of 0 is a seat without one.
                ([100, 20, 50, 30], [9, 0], 10, None),
            ] {
                let found = waits(&view(0, resources, officers, crew), &[head(7, false, false)]);
                assert_eq!(found, Vec::from_iter(lack.filter(|_| profile.is_armada2()).map(|lack| (EntityId(7), lack))), "{profile:?} {resources:?}");
            }
            let poor = |owner| view(owner, [0; 4], [2, 7], 10);
            // The price is the one the player pays.
            let mut half = view(0, [50, 10, 25, 15], [2, 7], 10);
            half.cost_rules = vec![sta_sim::view::CostRule {
                player: PlayerId(0),
                latinum_scale: sta_sim::Fixed::ONE,
                unused: vec![false; 4],
                factor: None,
                unit_cost: Some(0.5f32.to_bits()),
                crew_free: false,
            }];
            assert!(waits(&half, &[head(7, false, false)]).is_empty(), "{profile:?}");
            // Two yards short of the same thing ask for one line.
            assert_eq!(waits(&poor(0), &[head(7, false, false), head(8, false, false)]).len(), usize::from(profile.is_armada2()), "{profile:?}");
            // A started or prepaid head, or another player's yard.
            for (owner, started, paid) in [(0, true, true), (0, false, true), (1, false, false)] {
                assert!(waits(&poor(owner), &[head(7, started, paid)]).is_empty(), "{profile:?}: owner {owner}, started {started}, paid {paid}");
            }
        }
    }

    /// A yard whose head cannot be paid is heard once per try: when it comes to the head, and on each new order. It
    /// waits in silence, also once the head could be paid.
    #[test]
    fn a_waiting_head_is_tried_once_per_order_and_per_finished_build() {
        use sta_sim::command::BuildQueueId;
        use sta_sim::production::view::{ProductionJobView, ProductionView};
        let yard = |jobs: &[(u64, bool)]| {
            vec![ProductionView {
                builder: EntityId(7),
                jobs: jobs.iter().map(|&(id, started)| ProductionJobView {
                    queue_id: Some(BuildQueueId(id)), def: sta_sim::ContentKey::NONE, progress: sta_sim::Fixed::ZERO, paid: started, started,
                }).collect(),
                site: None,
                portal: None,
                research: None,
                officer_upgrades: None,
            }]
        };
        let mut tries = BuildTries::default();
        let mut tick = 0;
        let mut heard = |jobs: &[(u64, bool)], ticks: u64| {
            (0..ticks).map(|_| { tick += 1; tries.since(tick, &yard(jobs)).len() }).sum::<usize>()
        };
        // A loaded match whose head waits already.
        assert_eq!(heard(&[(1, false)], 1), 0);
        assert_eq!(heard(&[], 1), 0);
        // One order, waiting for a minute.
        assert_eq!(heard(&[(2, false)], 60 * sta_sim::TICK_HZ as u64), 1);
        // A second order, behind it.
        assert_eq!(heard(&[(2, false), (3, false)], 100), 1);
        // The waiting head is cancelled: the next one is not tried.
        assert_eq!(heard(&[(3, false)], 100), 0);
        // It is paid and built, with another behind it, which then waits.
        assert_eq!(heard(&[(3, true), (4, false)], 100), 1, "the order that was given");
        assert_eq!(heard(&[(4, false)], 100), 1);
    }

    #[test]
    fn order_topics_per_profile() {
        let ship = Speaker { station: false, has_shipyard: true, special: None };
        let t = |p, k, w| topic_for_order(p, k, w);
        for p in ALL_PROFILES {
            // A move says eventMove, never eventAcknowledge; forming up is a move.
            assert_eq!(t(p, OrderKind::Move, ship), Some(Line::Topic(VoiceTopic::Move)), "{p:?}");
            assert_eq!(t(p, OrderKind::Formation, ship), Some(Line::Topic(VoiceTopic::Move)));
            assert_eq!(t(p, OrderKind::Stop, ship), Some(Line::Topic(VoiceTopic::Stop)));
            assert_eq!(t(p, OrderKind::Attack, ship), Some(Line::Topic(VoiceTopic::Attack)));
            for k in [OrderKind::Build, OrderKind::Mine, OrderKind::Acknowledge] {
                assert_eq!(t(p, k, ship), Some(Line::Topic(VoiceTopic::Acknowledge)));
            }
            assert_eq!(t(p, OrderKind::Transport, ship), Some(Line::Topic(VoiceTopic::Transport)));
            assert_eq!(t(p, OrderKind::Transport, Speaker { station: true, ..ship }), None, "ships only");
            assert_eq!(t(p, OrderKind::Repair, ship), Some(Line::Topic(VoiceTopic::Repair)));
            assert_eq!(t(p, OrderKind::Repair, Speaker::default()), Some(Line::Computer(CANNOT_REPAIR)));
            assert_eq!(t(p, OrderKind::Alert(AlertState::Red), ship), Some(Line::Topic(VoiceTopic::RedAlert)));
            assert_eq!(t(p, OrderKind::Alert(AlertState::Green), ship), Some(Line::Topic(VoiceTopic::GreenAlert)));
            assert_eq!(t(p, OrderKind::Refused, ship), Some(Line::Computer(INVALID_ACTION)));
            assert_eq!(t(p, OrderKind::Decommission, ship), Some(Line::Computer(SHIP_DECOMMISSION)));
            assert_eq!(t(p, OrderKind::Decommission, Speaker { station: true, ..ship }), Some(Line::Computer(STATION_DECOMMISSION)));
        }
        // Roots sends the super-repair order down the repair path; the others acknowledge it.
        assert_eq!(t(Profile::Fo4, OrderKind::PriorityRepair, Speaker::default()), Some(Line::Computer(CANNOT_REPAIR)));
        assert_eq!(t(Profile::FleetOps4, OrderKind::PriorityRepair, ship), Some(Line::Topic(VoiceTopic::Acknowledge)));
    }

    #[test]
    fn a_colonize_order_says_the_acknowledge_line() {
        // The colony ship's colonize order is answered with eventAcknowledge in every profile, as the HUD and the
        // right-click send it.
        let order = sta_sim::command::Order::Colonize { units: vec![EntityId(1)], planet: EntityId(2) };
        assert_eq!(OrderKind::of(&order), Some(OrderKind::Acknowledge));
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(topic_for_order(p, OrderKind::Acknowledge, Speaker::default()), Some(Line::Topic(VoiceTopic::Acknowledge)), "{p:?}");
        }
        let mut r = rig("{ units: [{ id: 1, def: \"cruiser\", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] }], events: [] }");
        r.order(&[1], OrderKind::of(&order).unwrap());
        assert_eq!(r.frame(), ["CruiserAck"]);
    }

    #[test]
    fn a_special_order_follows_the_weapons_speak_on_attack_and_attack_speech() {
        let with = |speak, attack| Speaker { special: Some(SpecialVoice { speak, attack, deactivate: false }), ..Speaker::default() };
        let t = |p, w| topic_for_order(p, OrderKind::Special { slot: 0, activate: false }, w);
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(t(p, with(false, true)), None, "speakOnAttack off: silent ({p:?})");
            assert_eq!(t(p, with(true, true)), Some(Line::Topic(VoiceTopic::Attack)));
            assert_eq!(t(p, with(true, false)), Some(Line::Topic(VoiceTopic::Acknowledge)));
            assert_eq!(t(p, Speaker::default()), Some(Line::Topic(VoiceTopic::Acknowledge)));
        }
        // Switching a toggle weapon off says the acknowledge line even with `attackSpeech` on; `speakOnAttack` off
        // keeps it silent; the same order that switches on says the attack line.
        let off = |speak, attack| Speaker { special: Some(SpecialVoice { speak, attack, deactivate: true }), ..Speaker::default() };
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(t(p, off(true, true)), Some(Line::Topic(VoiceTopic::Acknowledge)), "toggle off ({p:?})");
            assert_eq!(t(p, off(true, false)), Some(Line::Topic(VoiceTopic::Acknowledge)));
            assert_eq!(t(p, off(false, true)), None, "toggle off, speakOnAttack off ({p:?})");
        }
        // Armada I reads neither key.
        assert_eq!(t(Profile::Sta1Classic, off(true, true)), Some(Line::Topic(VoiceTopic::Acknowledge)));
        assert_eq!(t(Profile::Sta1Classic, with(false, true)), Some(Line::Topic(VoiceTopic::Acknowledge)));
    }

    /// A press of a lit special button (no target) clears the order's activate flag: a toggle aura that any ordered
    /// unit runs says the acknowledge line though `attackSpeech` is on; a target click, or the button unlit, says the
    /// attack line (#2112). Before, only a point defence's on state was known.
    #[test]
    fn a_press_of_a_lit_special_button_says_the_acknowledge_line() {
        use sta_sim::view::{UnitFlags, UnitView};
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut aura = sta_content::WeaponDef::new("aura", "rangedobjectaffector", sta_content::WeaponKind::Beam);
            aura.a2_special = sep_special();
            aura.toggle = true;
            aura.sounds.attack_speech = true;
            let mut ship = UnitDef::new("ship", "craft");
            ship.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("aura"), node: String::new(), arc: None });
            let db = ContentDb::builder().profile(profile).features(profile.features()).weapon(aura).unit(ship).build().unwrap();
            let unit = |n: u32| UnitView {
                id: EntityId(n), def: db.key("ship").unwrap(), owner: PlayerId(0),
                pos: sta_sim::Vec3::ZERO, heading: (sta_sim::Fixed::ZERO, sta_sim::Fixed::ONE), speed: sta_sim::Fixed::ZERO,
                hull: [sta_sim::Fixed::ONE; 2], shields: [[sta_sim::Fixed::ZERO; 2]; 4],
                crew: None, energy: None, autonomy: None, flags: UnitFlags::SELECTABLE, progress: None,
            };
            let mut view = sta_sim::WorldView { units: vec![unit(1), unit(2)], ..Default::default() };
            let topic = |view: &sta_sim::WorldView, units: &[u32], activate| {
                let units: Vec<EntityId> = units.iter().map(|&n| EntityId(n)).collect();
                let who = Speaker { special: special_voice(&db, view, &units, units[0], 0, activate), ..Speaker::default() };
                topic_for_order(profile, OrderKind::Special { slot: 0, activate }, who)
            };
            assert_eq!(topic(&view, &[1], false), Some(Line::Topic(VoiceTopic::Attack)), "unlit ({profile:?})");
            // The second ordered unit runs it: the button is partly lit and the press clears the flag for all.
            view.a1_specials.active = vec![(EntityId(2), 0)];
            assert_eq!(topic(&view, &[1, 2], false), Some(Line::Topic(VoiceTopic::Acknowledge)), "lit ({profile:?})");
            assert_eq!(topic(&view, &[1, 2], true), Some(Line::Topic(VoiceTopic::Attack)), "target click or Shift ({profile:?})");
            assert_eq!(topic(&view, &[1], false), Some(Line::Topic(VoiceTopic::Attack)), "not among the ordered units ({profile:?})");
        }
    }

    #[test]
    fn construction_lines_by_producer_and_construction_voice() {
        let db = db(Profile::Fo4);
        let item = |n: &str| db.unit(db.key(n).unwrap()).unwrap().clone();
        let ship = item("cruiser");
        let line = |p, producer: &str, i: &UnitDef, phase| construction_line(p, producer, i, phase);
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(line(p, "shipyard", &ship, BuildPhase::Begin), Some(SHIP_CONSTRUCTION_BEGIN));
            assert_eq!(line(p, "starbase", &ship, BuildPhase::Complete), Some(SHIP_CONSTRUCTION_COMPLETE));
            assert_eq!(line(p, "constructionrig", &item("base"), BuildPhase::Begin), Some(FACILITY_CONSTRUCTION_BEGIN));
            assert_eq!(line(p, "research", &ship, BuildPhase::Complete), Some(RESEARCH_COMPLETE));
            assert_eq!(line(p, "evolver", &ship, BuildPhase::Begin), Some(SHIP_UPGRADE_BEGIN));
        }
        // The Fleet Operations hooks: the item's `constructionVoice` picks the set; 5 is silent.
        for p in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let at_yard = |n: &str, phase| line(p, "shipyard", &item(n), phase);
            assert_eq!(at_yard("cv1", BuildPhase::Begin), Some(SHIP_CONSTRUCTION_BEGIN));
            assert_eq!(at_yard("cv2", BuildPhase::Complete), Some(FACILITY_CONSTRUCTION_COMPLETE));
            assert_eq!(at_yard("cv3", BuildPhase::Begin), Some(RESEARCH_BEGIN));
            assert_eq!(at_yard("cv4", BuildPhase::Complete), Some(SHIP_UPGRADE_COMPLETE));
            assert_eq!(at_yard("cv5", BuildPhase::Begin), None);
        }
        // Stock Armada II has no such key: the producer's lines stand.
        assert_eq!(line(Profile::Sta2Classic, "shipyard", &item("cv3"), BuildPhase::Begin), Some(SHIP_CONSTRUCTION_BEGIN));
        assert_eq!(line(Profile::Sta2Classic, "shipyard", &item("cv5"), BuildPhase::Begin), Some(SHIP_CONSTRUCTION_BEGIN));
    }

    #[test]
    fn a_build_says_its_start_and_end_lines_for_the_local_player_only() {
        let world = |owner: u32| {
            format!(
                r#"{{ units: [
                    {{ id: 1, def: "yard", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                    {{ id: 5, def: "cv3", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 50 }} }}] }},
                  ], events: [{{ at: 20, event: {{ BuildStarted: {{ builder: 1, what: CV3 }} }} }}, {{ at: 40, event: {{ Built: {{ builder: 1, id: 5 }} }} }}] }}"#
            )
        };
        for (profile, said) in [
            (Profile::Sta2Classic, vec![SHIP_CONSTRUCTION_BEGIN, SHIP_CONSTRUCTION_COMPLETE]),
            (Profile::Fo4, vec![RESEARCH_BEGIN, RESEARCH_COMPLETE]),
            (Profile::Sta1Classic, vec![SHIP_CONSTRUCTION_BEGIN, SHIP_CONSTRUCTION_COMPLETE]),
            (Profile::Native, vec![]),
        ] {
            let key = db(profile).key("cv3").unwrap().0.to_string();
            let mut r = rig_as(&world(0).replace("CV3", &key), profile);
            let mut got = Vec::new();
            for _ in 0..30 {
                got.extend(r.frame());
            }
            assert_eq!(got, said, "{profile:?}");
            let mut r = rig_as(&world(1).replace("CV3", &key), profile);
            let mut got = Vec::new();
            for _ in 0..30 {
                got.extend(r.frame());
            }
            assert!(got.is_empty(), "another player's build is not announced: {got:?}");
        }
    }

    /// #2318: the cancel lines per producer, `isShipUpgrade` and `constructionVoice`; the evolver's own line is not
    /// rerouted by the hooks.
    #[test]
    fn cancel_lines_by_producer_and_construction_voice() {
        let db = db(Profile::Fo4);
        let item = |n: &str| db.unit(db.key(n).unwrap()).unwrap().clone();
        let mut upgrade_pod = UnitDef::new("pod_x", "pod");
        upgrade_pod.raw = Arc::new(sta_odf::resolve("pod_x", &mut |_| Some("isShipUpgrade = 1\n".into())).unwrap());
        for p in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(cancel_lines(p, "shipyard", &item("cruiser")), [CONSTRUCTION_CANCELLED]);
            assert_eq!(cancel_lines(p, "constructionrig", &item("base")), [CONSTRUCTION_CANCELLED]);
            assert_eq!(cancel_lines(p, "research", &item("cruiser")), [RESEARCH_CANCELLED, CONSTRUCTION_CANCELLED]);
            assert_eq!(cancel_lines(p, "research", &upgrade_pod), [SHIP_UPGRADE_CANCELLED, CONSTRUCTION_CANCELLED]);
            assert_eq!(cancel_lines(p, "evolver", &item("cruiser")), [SHIP_UPGRADE_CANCELLED, CONSTRUCTION_CANCELLED]);
        }
        for p in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(cancel_lines(p, "shipyard", &item("cv2")), [CONSTRUCTION_CANCELLED]);
            assert_eq!(cancel_lines(p, "shipyard", &item("cv3")), [RESEARCH_CANCELLED]);
            assert_eq!(cancel_lines(p, "research", &item("cv3")), [RESEARCH_CANCELLED, RESEARCH_CANCELLED]);
            assert_eq!(cancel_lines(p, "shipyard", &item("cv4")), [SHIP_UPGRADE_CANCELLED]);
            assert_eq!(cancel_lines(p, "research", &item("cv5")), Vec::<&str>::new());
            assert_eq!(cancel_lines(p, "evolver", &item("cv5")), [SHIP_UPGRADE_CANCELLED]);
        }
        assert_eq!(cancel_lines(Profile::Sta2Classic, "shipyard", &item("cv3")), [CONSTRUCTION_CANCELLED]);
    }

    /// #2318, #2319: a cancelled running build says the producer's cancel lines and a refused start the line of its
    /// first lack, officers the team race's `insufficientOfficersEvent`; the local player's own units only, Armada II
    /// family only. Roots says another event for the biomatter one when the local player's race names that resource
    /// differently.
    #[test]
    fn a_cancel_and_a_refused_start_say_their_advisor_lines() {
        let world = |owner: u32, cv3: &str| {
            format!(
                r#"{{ units: [
                    {{ id: 1, def: "lab", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                    {{ id: 2, def: "cruiser", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 50 }} }}] }},
                  ], events: [
                    {{ at: 20, event: {{ BuildCancelled: {{ builder: 1, what: {cv3} }} }} }},
                    {{ at: 30, event: {{ StartRefused: {{ by: 2, shortage: "Officers" }} }} }},
                    {{ at: 40, event: {{ StartRefused: {{ by: 2, shortage: {{ Resource: 2 }} }} }} }},
                    {{ at: 50, event: {{ StartRefused: {{ by: 2, shortage: {{ Resource: 3 }} }} }} }},
                  ] }}"#
            )
        };
        for (profile, alternative, said) in [
            (Profile::Sta2Classic, false, vec![RESEARCH_CANCELLED, CONSTRUCTION_CANCELLED, "MadeUpShortOfOfficers", INSUFFICIENT_METAL, INSUFFICIENT_BIOMATTER]),
            (Profile::FleetOps4, false, vec![RESEARCH_CANCELLED, RESEARCH_CANCELLED, "MadeUpShortOfOfficers", INSUFFICIENT_METAL, INSUFFICIENT_BIOMATTER]),
            (Profile::Fo4, false, vec![RESEARCH_CANCELLED, RESEARCH_CANCELLED, "MadeUpShortOfOfficers", INSUFFICIENT_METAL, INSUFFICIENT_BIOMATTER]),
            (Profile::Fo4, true, vec![RESEARCH_CANCELLED, RESEARCH_CANCELLED, "MadeUpShortOfOfficers", INSUFFICIENT_METAL, ALTERNATIVE_INSUFFICIENT_BIOMATTER]),
            (Profile::Sta1Classic, false, vec![CONSTRUCTION_CANCELLED]),
            (Profile::Native, false, vec![]),
        ] {
            let with_event = || db(profile).with_race_officer_events(vec![("federation".into(), "MadeUpShortOfOfficers".into())])
                .with_alternative_biomatter(if alternative { vec!["federation".into()] } else { Vec::new() });
            let cv3 = with_event().key("cv3").unwrap().0.to_string();
            for owner in [0, 1] {
                let mut r = rig_as(&world(owner, &cv3), profile);
                r.app.insert_resource(ContentRes(Arc::new(with_event())));
                let mut got = Vec::new();
                for _ in 0..60 {
                    got.extend(r.frame());
                }
                let expected: Vec<String> = if owner == 0 { said.iter().map(|s| s.to_string()).collect() } else { Vec::new() };
                assert_eq!(got, expected, "{profile:?}, owner {owner}");
            }
        }
    }

    /// `replacementEvent`: the speaker the sim names says it, when it is the local player's or the event is `Global`.
    #[test]
    fn a_replacement_says_its_event_for_the_speakers_owner() {
        let run = |owner: u32, weapon: &str, profile| {
            let key = db(profile).key(weapon).unwrap().0;
            let timeline = format!(
                r#"{{ units: [
                    {{ id: 2, def: "cruiser", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                  ], events: [{{ at: 20, event: {{ ReplacementSaid: {{ speaker: 2, weapon: {key} }} }} }}] }}"#
            );
            let mut r = rig_as(&timeline, profile);
            let mut got = Vec::new();
            for _ in 0..30 {
                got.extend(r.frame());
            }
            got
        };
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(run(0, "swap_plain", profile), ["MadeUpSwap"], "{profile:?}");
            assert!(run(1, "swap_plain", profile).is_empty(), "{profile:?}: another player's vessel is not heard");
            assert!(run(1, "swap_global", profile).is_empty(), "{profile:?}: a captain line is the owner's only, Global or not");
            assert!(run(0, "swap_unknown", profile).is_empty(), "{profile:?}: an unknown event is silent");
        }
    }

    /// The computer warns the team that launched the pause, and shows the event at the pause's place; another team gets
    /// the lines of a `Global` event only (`super::pause_warning` tests who else).
    #[test]
    fn a_pause_is_announced_with_what_its_event_shows() {
        for (profile, line) in [
            (Profile::Sta2Classic, "TemporalDisplacementWarning"), (Profile::Fo3, "TemporalDisplacementWarning"),
            (Profile::FleetOps4, "TemporalDisplacementWarning"), (Profile::Fo4, "BaseUnderAttack"),
        ] {
            for owner in [0, 1] {
                let weapon = db(profile).key("pause").unwrap().0;
                let mut r = rig_as(&format!(
                    r#"{{ units: [{{ id: 2, def: "cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}],
                      events: [{{ at: 20, event: {{ PauseLanded: {{ owner: {owner}, weapon: {weapon}, at: {{ x: 5, y: 0, z: 7 }} }} }} }}] }}"#
                ), profile);
                let (mut lines, mut places) = (Vec::new(), Vec::new());
                for _ in 0..30 {
                    lines.extend(r.frame());
                    places.extend(r.app.world_mut().resource_mut::<Messages<crate::sim_link::EventShown>>().drain().filter_map(|e| e.at).map(|at| at.to_f32()));
                }
                let own = usize::from(owner == 0);
                assert_eq!(lines, vec![line; own], "{profile:?}, launched by {owner}");
                assert_eq!(places, vec![[5.0, 0.0, 7.0]; own], "{profile:?}, launched by {owner}");
            }
        }
    }

    #[test]
    fn a_separating_craft_says_its_weapons_event_fire() {
        let world = |owner: u32, new: &str| {
            format!(
                r#"{{ units: [
                    {{ id: 1, def: "galaxy", owner: {owner}, until: 21, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                    {{ id: 2, def: "{new}", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                  ], events: [{{ at: 20, event: {{ Replaced: {{ old: 1, new: 2, select: true }} }} }}] }}"#
            )
        };
        let run = |timeline: &str, profile| {
            let mut r = rig_as(timeline, profile);
            let mut got = Vec::new();
            for _ in 0..30 {
                got.extend(r.frame());
            }
            got
        };
        for profile in [Profile::Sta2Classic, Profile::Fo4] {
            assert_eq!(run(&world(0, "fsaucer"), profile), ["Separate"], "{profile:?}");
            assert!(run(&world(1, "fsaucer"), profile).is_empty(), "only the local player's craft speaks");
            // Any other replacement of the craft (a rank promotion) is not a separation.
            assert!(run(&world(0, "cruiser"), profile).is_empty(), "{profile:?}: a promotion says nothing");
        }
    }

    /// The leader's captain says a fusing weapon's `eventFire` to its owner; the computer its `eventCancel` to every
    /// player of the owner's race.
    #[test]
    fn a_fusion_says_its_start_and_its_end() {
        let run = |owner: u32, profile| {
            let key = db(profile).key("join").unwrap().0;
            let timeline = format!(
                r#"{{ units: [{{ id: 2, def: "cruiser", owner: {owner}, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }}],
                      events: [{{ at: 10, event: {{ FusionStarted: {{ leader: 2, weapon: {key} }} }} }},
                               {{ at: 20, event: {{ FusionCancelled: {{ owner: {owner}, weapon: {key} }} }} }}] }}"#
            );
            let mut r = rig_as(&timeline, profile);
            (0..30).flat_map(|_| r.frame()).collect::<Vec<_>>()
        };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(run(0, profile), ["Separate", "MadeUpSwap"], "{profile:?}");
            assert!(run(1, profile).is_empty(), "{profile:?}: a player of another race");
        }
    }

    fn rig_with(timeline: &str, profile: Profile, tweak: impl Fn(&mut UnitDef)) -> Rig {
        let mut r = rig_as(timeline, profile);
        r.app.insert_resource(ContentRes(Arc::new(db_with(profile, tweak))));
        r
    }

    fn armed(c: &mut UnitDef) {
        c.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("phaser"), node: String::new(), arc: None });
    }

    #[test]
    fn the_fo_select_line_follows_the_seen_enemies_in_reach() {
        let world = WORLD.replace("rails:", "hull: 84, rails:");
        let combat = |sensor: i32, weapon: bool| {
            move |c: &mut UnitDef| {
                if weapon {
                    armed(c);
                }
                c.sensor = sta_sim::Fixed::from_int(sensor);
                c.attack_power = Some(sta_sim::Fixed::from_int(50));
                c.sounds.voice.set(VoiceTopic::SelectCombat, Some("CruiserCombat".into()));
                c.sounds.voice.set(VoiceTopic::SelectEasyCombat, Some("CruiserEasy".into()));
            }
        };
        // The enemy warbird is 500 away: 0.5 / (1.5 + 50) is the easy line. An unarmed unit assesses no situation.
        for (profile, sensor, weapon, said) in [
            (Profile::Fo4, 600, true, "CruiserEasy"),
            (Profile::Fo4, 400, true, "CruiserSelect"),
            (Profile::Fo4, 600, false, "CruiserSelect"),
            (Profile::Fo3, 600, true, "CruiserEasy"),
            (Profile::Sta2Classic, 600, true, "CruiserSelect"),
        ] {
            let mut r = rig_with(&world, profile, combat(sensor, weapon));
            r.select(&[1]);
            assert_eq!(r.frame(), [said], "{profile:?} sensor {sensor} armed {weapon}");
        }
    }

    /// A lone cruiser at the origin and enemy warbirds at `enemies` on the map plane.
    fn alone_with(enemies: &[(i32, i32)]) -> String {
        let mut units = String::from(r#"{ id: 1, def: "cruiser", owner: 0, hull: 84, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },"#);
        for (n, (x, z)) in enemies.iter().enumerate() {
            units += &format!(r#"{{ id: {}, def: "warbird", owner: 1, hull: 84, rails: [{{ at: 0, pos: {{ x: {x}, y: 0, z: {z} }} }}] }},"#, 10 + n);
        }
        format!("{{ units: [{units}], events: [] }}")
    }

    #[test]
    fn the_fo_combat_situation_is_a_square_on_the_map_plane() {
        let tweak = |c: &mut UnitDef| {
            armed(c);
            c.sensor = sta_sim::Fixed::from_int(500);
            c.attack_power = Some(sta_sim::Fixed::from_int(50));
            c.sounds.voice.set(VoiceTopic::SelectEasyCombat, Some("CruiserEasy".into()));
        };
        // 450 along both axes is 636 away, past the sensor range, but inside the square; 550 along one is outside.
        for (at, said) in [((450, 450), "CruiserEasy"), ((550, 0), "CruiserSelect")] {
            let mut r = rig_with(&alone_with(&[at]), Profile::Fo4, tweak);
            r.select(&[1]);
            assert_eq!(r.frame(), [said], "enemy at {at:?}");
        }
    }

    /// A unit placed beside the cruiser: its definition, owner, position on the map plane, and the ticks it appears
    /// and leaves at.
    type Placed<'a> = (&'a str, u32, (i32, i32), u64, Option<u64>);

    /// The cruiser at the origin and the `units` around it.
    fn world_of(units: &[Placed]) -> String {
        let mut out = String::from(r#"{ id: 1, def: "cruiser", owner: 0, hull: 84, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },"#);
        for (n, (def, owner, (x, z), at, until)) in units.iter().enumerate() {
            let until = until.map_or(String::new(), |t| format!("until: {t}, "));
            out += &format!(r#"{{ id: {}, def: "{def}", owner: {owner}, hull: 84, {until}rails: [{{ at: {at}, pos: {{ x: {x}, y: 0, z: {z} }} }}] }},"#, 10 + n);
        }
        format!("{{ units: [{out}], events: [] }}")
    }

    fn flees(c: &mut UnitDef) {
        armed(c);
        c.sensor = sta_sim::Fixed::from_int(500);
        c.sounds.voice.set(VoiceTopic::MoveFleeCombat, Some("CruiserFlee".into()));
    }

    #[test]
    fn the_fo_combat_situation_is_reassessed_every_two_seconds() {
        // An enemy appears next to the cruiser 0.5 s in: a long move at 1.0 s reads the assessment made before it came,
        // one after 2 s the next. Stock Armada II has no combat variants.
        let world = world_of(&[("warbird", 1, (100, 0), 15, None)]);
        for (profile, before, after) in [
            (Profile::Fo4, "CruiserMove", "CruiserFlee"),
            (Profile::Fo3, "CruiserMove", "CruiserFlee"),
            (Profile::FleetOps4, "CruiserMove", "CruiserFlee"),
            (Profile::Sta2Classic, "CruiserMove", "CruiserMove"),
        ] {
            let mut r = rig_with(&world, profile, flees);
            r.until(30);
            r.move_far(1);
            assert_eq!(r.frame(), [before], "{profile:?} at 1 s");
            r.until(2 * 30 + 12);
            r.move_far(1);
            assert_eq!(r.frame(), [after], "{profile:?} after 2 s");
        }
    }

    fn two_enemies_line(c: &mut UnitDef) {
        armed(c);
        c.sensor = sta_sim::Fixed::from_int(500);
        c.attack_power = Some(sta_sim::Fixed::from_f64(0.9));
        c.sounds.voice.set(VoiceTopic::SelectCombat, Some("CruiserCombat".into()));
        c.sounds.voice.set(VoiceTopic::SelectEasyCombat, Some("CruiserEasy".into()));
    }

    #[test]
    fn a_tracked_units_death_reassesses_at_once() {
        // Two enemies (1.0 / 0.9: the normal line); the nearer one, the assessment's nearest enemy, dies at 0.5 s and a
        // third arrives at 0.7 s. At 1.0 s the death has reassessed (one enemy, 0.5 / 0.9: the easy line) and the
        // newcomer is not counted yet.
        let world = world_of(&[("warbird", 1, (100, 0), 0, None), ("warbird", 1, (0, 50), 0, Some(15)), ("warbird", 1, (-100, 0), 21, None)]);
        let mut r = rig_with(&world, Profile::Fo4, two_enemies_line);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserCombat"], "two enemies");
        r.until(30);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserEasy"], "after the death, before the next assessment");
        // The newcomer waits for the next assessment: two enemies again, the normal line.
        r.until(3 * 30);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserCombat"], "2 s after the death");
    }

    #[test]
    fn an_untracked_units_death_waits_for_the_next_assessment() {
        // Two equal enemies; the farther one holds none of the assessment's slots (the first one wins every tie and is
        // the nearer), so its death at 0.5 s leaves the count as it was until the assessment 2 s in.
        let world = world_of(&[("warbird", 1, (100, 0), 0, None), ("warbird", 1, (0, 150), 0, Some(15))]);
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut r = rig_with(&world, profile, two_enemies_line);
            assert!(r.frame().is_empty(), "the first assessment");
            r.until(30);
            r.select(&[1]);
            assert_eq!(r.frame(), ["CruiserCombat"], "{profile:?}: the dead enemy still counts");
            r.until(2 * 30 + 12);
            r.select(&[1]);
            assert_eq!(r.frame(), ["CruiserEasy"], "{profile:?}: reassessed");
        }
    }

    #[test]
    fn the_tracked_units_are_the_engines_slots() {
        use sta_sim::WorldSource;
        let tracked = |profile: Profile, units: &[Placed], edit: &dyn Fn(&mut sta_sim::WorldView)| {
            let db = db_with(profile, flees);
            let source = ScriptedSource::from_json5(&world_of(units), &db).unwrap();
            let mut view = (*source.view()).clone();
            edit(&mut view);
            combat_situation(&db, &view, &sta_sim::ship_upgrades::ShipUpgrades::default(), PlayerId(0), EntityId(1)).map(|(_, t)| t)
        };
        let shields = |id: u32, now: i32, max: i32| {
            move |view: &mut sta_sim::WorldView| {
                let u = view.units.iter_mut().find(|u| u.id == EntityId(id)).unwrap();
                u.shields = [[sta_sim::Fixed::from_int(now), sta_sim::Fixed::from_int(max)]; 4];
            }
        };
        // An enemy in the square but outside the circle (450, 450 is 636 away) is counted, never tracked.
        let corner = [("warbird", 1, (450, 450), 0, None)];
        assert_eq!(tracked(Profile::Fo4, &corner, &|_| ()), Some(vec![]));
        // Allies: the lowest shield fraction and the most shields. A friend without shields has the lowest fraction in
        // Fleet Operations 3.x and 4; Roots skips it there, so the other friend holds both slots.
        let allies = [("cruiser", 0, (100, 0), 0, None), ("cruiser", 0, (0, 100), 0, None)];
        let unshielded = |view: &mut sta_sim::WorldView| {
            shields(10, 50, 100)(view);
            shields(11, 0, 0)(view);
        };
        assert_eq!(tracked(Profile::FleetOps4, &allies, &unshielded), Some(vec![EntityId(10), EntityId(11)]));
        assert_eq!(tracked(Profile::Fo4, &allies, &unshielded), Some(vec![EntityId(10)]));
        // Roots also skips a friend whose cloak is engaging there (it keeps the most-shields slot); the other games
        // do not.
        let engaging = |view: &mut sta_sim::WorldView| {
            shields(10, 50, 100)(view);
            shields(11, 80, 100)(view);
            view.cloak_rows = vec![sta_sim::view::CloakRow { id: EntityId(10), phase: sta_sim::view::CloakPhase::Engaging, left: 5, total: 10 }];
        };
        assert_eq!(tracked(Profile::Fo4, &allies, &engaging), Some(vec![EntityId(11)]));
        assert_eq!(tracked(Profile::Fo3, &allies, &engaging), Some(vec![EntityId(10), EntityId(11)]));
        // Enemies in the circle: the best score, the nearest and the most shields, each its own unit here.
        let enemies = [("warbird", 1, (300, 0), 0, None), ("warbird", 1, (0, 100), 0, None), ("warbird", 1, (-200, 0), 0, None), ("warbird", 1, (0, -400), 0, None)];
        let spread = |view: &mut sta_sim::WorldView| {
            for (id, now) in [(10, 0), (11, 40), (12, 90), (13, 60)] {
                shields(id, now, 100)(view);
            }
        };
        assert_eq!(tracked(Profile::Fo4, &enemies, &spread), Some(vec![EntityId(10), EntityId(11), EntityId(12)]));
        // A unit with only a special weapon assesses too; one without any weapon does not.
        let only = |special: bool| {
            move |c: &mut UnitDef| {
                c.sensor = sta_sim::Fixed::from_int(500);
                if special {
                    c.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("lance"), node: String::new(), arc: None });
                }
            }
        };
        for (special, assesses) in [(true, true), (false, false)] {
            let db = db_with(Profile::Fo4, only(special));
            let source = ScriptedSource::from_json5(&world_of(&corner), &db).unwrap();
            let view = source.view();
            let found = combat_situation(&db, &view, &sta_sim::ship_upgrades::ShipUpgrades::default(), PlayerId(0), EntityId(1));
            assert_eq!(found.map(|(c, _)| c.enemies), assesses.then_some(1), "special weapon only: {special}");
        }
    }

    #[test]
    fn a_special_weapons_range_does_not_widen_the_combat_situation() {
        let lance = |special: bool| {
            move |c: &mut UnitDef| {
                flees(c);
                if special {
                    c.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("lance"), node: String::new(), arc: None });
                }
            }
        };
        // The enemy at 1000 is past the sensor range (500) and within the special's 2000.
        for special in [false, true] {
            let mut r = rig_with(&world_of(&[("warbird", 1, (1000, 0), 0, None)]), Profile::Fo4, lance(special));
            r.move_far(1);
            assert_eq!(r.frame(), ["CruiserMove"], "special weapon {special}");
        }
    }

    #[test]
    fn the_teams_sensor_upgrade_widens_the_combat_situation() {
        // The enemy at 700: past the sensor range (500), within it times the pod's 1.5. Another player's pod does not
        // count for the cruiser's team.
        for (pod_owner, said) in [(None, "CruiserMove"), (Some(0), "CruiserFlee"), (Some(1), "CruiserMove")] {
            let mut units = vec![("warbird", 1, (700, 0), 0, None)];
            if let Some(owner) = pod_owner {
                units.push(("sensor_pod", owner, (0, 3000), 0, None));
            }
            let mut r = rig_with(&world_of(&units), Profile::Fo4, flees);
            r.move_far(1);
            assert_eq!(r.frame(), [said], "pod owned by {pod_owner:?}");
        }
    }

    #[test]
    fn a_decloaking_unit_is_not_counted() {
        use sta_sim::WorldSource;
        let db = db_with(Profile::Fo4, flees);
        let source = ScriptedSource::from_json5(&world_of(&[("warbird", 1, (100, 0), 0, None)]), &db).unwrap();
        let mut view = (*source.view()).clone();
        let enemies = |view: &sta_sim::WorldView| {
            combat_situation(&db, view, &sta_sim::ship_upgrades::ShipUpgrades::default(), PlayerId(0), EntityId(1)).map(|(c, _)| c.enemies)
        };
        assert_eq!(enemies(&view), Some(1), "seen");
        view.cloak_rows = vec![sta_sim::view::CloakRow { id: EntityId(10), phase: sta_sim::view::CloakPhase::Disengaging, left: 5, total: 10 }];
        assert_eq!(enemies(&view), Some(0), "decloaking");
    }

    /// The cruiser's combat situation among `units` (the cruiser tweaked by `tweak`), after `edit` changes the view.
    fn situation(profile: Profile, tweak: impl Fn(&mut UnitDef), units: &[Placed], edit: &dyn Fn(&mut sta_sim::WorldView)) -> Option<(Combat, Vec<EntityId>)> {
        use sta_sim::WorldSource;
        let db = db_with(profile, tweak);
        let source = ScriptedSource::from_json5(&world_of(units), &db).unwrap();
        let mut view = (*source.view()).clone();
        edit(&mut view);
        combat_situation(&db, &view, &sta_sim::ship_upgrades::ShipUpgrades::default(), PlayerId(0), EntityId(1))
    }

    const FLEET_OPS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    #[test]
    fn a_unit_with_a_cloak_detector_counts_a_decloaking_unit() {
        let detector = |c: &mut UnitDef| {
            flees(c);
            c.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("grid"), node: String::new(), arc: None });
        };
        let decloaking = |view: &mut sta_sim::WorldView| {
            view.cloak_rows = vec![sta_sim::view::CloakRow { id: EntityId(10), phase: sta_sim::view::CloakPhase::Disengaging, left: 5, total: 10 }];
        };
        let enemy = [("warbird", 1, (100, 0), 0, None)];
        for profile in FLEET_OPS {
            assert_eq!(situation(profile, detector, &enemy, &decloaking).map(|(c, t)| (c.enemies, t)), Some((1, vec![EntityId(10)])), "{profile:?} with a detector");
            assert_eq!(situation(profile, flees, &enemy, &decloaking).map(|(c, _)| c.enemies), Some(0), "{profile:?} without");
        }
    }

    #[test]
    fn a_derelict_enemy_is_tracked_only_by_a_searching_or_exempt_unit() {
        let enemy = [("warbird", 1, (100, 0), 0, None)];
        let derelict = |view: &mut sta_sim::WorldView| view.target_tests.derelicts = vec![EntityId(10)];
        let searching = |view: &mut sta_sim::WorldView| {
            derelict(view);
            view.target_tests.searching = vec![EntityId(1)];
        };
        let exempt = |view: &mut sta_sim::WorldView| {
            derelict(view);
            view.attrs.races = vec![(EntityId(1), DERELICT_EXEMPT_RACE.into())];
        };
        for profile in FLEET_OPS {
            let found = |edit: &dyn Fn(&mut sta_sim::WorldView)| situation(profile, flees, &enemy, edit).map(|(c, t)| (c.enemies, t));
            assert_eq!(found(&derelict), Some((1, vec![])), "{profile:?}: counted, not tracked");
            assert_eq!(found(&searching), Some((1, vec![EntityId(10)])), "{profile:?}: search and destroy");
            assert_eq!(found(&exempt), Some((1, vec![EntityId(10)])), "{profile:?}: exempt race");
        }
    }

    #[test]
    fn an_enemy_a_mission_bars_as_a_target_for_the_team_is_not_tracked() {
        let enemy = [("warbird", 1, (100, 0), 0, None)];
        for profile in FLEET_OPS {
            for (seat, tracked) in [(0, vec![]), (1, vec![EntityId(10)])] {
                let barred = move |view: &mut sta_sim::WorldView| view.target_tests.barred = vec![(EntityId(10), 1 << seat)];
                assert_eq!(situation(profile, flees, &enemy, &barred).map(|(c, t)| (c.enemies, t)), Some((1, tracked)), "{profile:?}: barred for seat {seat}");
            }
        }
    }

    #[test]
    fn a_unit_that_may_attack_only_planets_tracks_no_enemy() {
        let planets_only = |c: &mut UnitDef| {
            flees(c);
            c.stats.can_only_attack_planets = Some(true);
        };
        let enemy = [("warbird", 1, (100, 0), 0, None)];
        for profile in FLEET_OPS {
            assert_eq!(situation(profile, planets_only, &enemy, &|_| ()).map(|(c, t)| (c.enemies, t)), Some((1, vec![])), "{profile:?}");
        }
    }

    #[test]
    fn an_enemy_hidden_in_a_nebula_is_tracked_only_from_inside_one() {
        let enemy = [("warbird", 1, (100, 0), 0, None)];
        for profile in FLEET_OPS {
            for (hidden, tracked) in [(vec![EntityId(10)], vec![]), (vec![EntityId(1), EntityId(10)], vec![EntityId(10)]), (vec![EntityId(1)], vec![EntityId(10)])] {
                let edit = |view: &mut sta_sim::WorldView| view.target_tests.nebula_hidden.clone_from(&hidden);
                assert_eq!(situation(profile, flees, &enemy, &edit).map(|(c, t)| (c.enemies, t)), Some((1, tracked)), "{profile:?}: hidden {hidden:?}");
            }
        }
    }

    #[test]
    fn the_enemies_marked_invalid_for_the_team_leave_a_second_set_of_slots() {
        // Two equal enemies; the nearer (10) wins every slot. Marked invalid as a target for the cruiser's team, it
        // leaves the second set to the farther (11), so both are tracked; a mark for another team changes nothing.
        let two = [("warbird", 1, (100, 0), 0, None), ("warbird", 1, (0, 150), 0, None)];
        let marked = |bits: u32| move |view: &mut sta_sim::WorldView| view.target_tests.invalid_marks = vec![(EntityId(10), bits)];
        // A unit of the cruiser's team (or of a confirmed ally) transporting to the nearer enemy marks it too.
        let boarded = |carrier_owner: u32| {
            move |view: &mut sta_sim::WorldView| {
                let mut carrier = view.units[0].clone();
                carrier.id = EntityId(20);
                carrier.owner = PlayerId(carrier_owner as u8);
                carrier.pos.x = sta_sim::Fixed::from_int(4000);
                view.units.push(carrier);
                view.transport_rows = vec![(EntityId(20), EntityId(10))];
            }
        };
        for profile in FLEET_OPS {
            let found = |edit: &dyn Fn(&mut sta_sim::WorldView)| situation(profile, flees, &two, edit).map(|(c, t)| (c.enemies, t));
            assert_eq!(found(&|_| ()), Some((2, vec![EntityId(10)])), "{profile:?}: unmarked");
            assert_eq!(found(&marked(1)), Some((2, vec![EntityId(10), EntityId(11)])), "{profile:?}: marked for the team");
            assert_eq!(found(&marked(2)), Some((2, vec![EntityId(10)])), "{profile:?}: marked for another team");
            assert_eq!(found(&boarded(0)), Some((2, vec![EntityId(10), EntityId(11)])), "{profile:?}: own transporter");
            assert_eq!(found(&boarded(2)), Some((2, vec![EntityId(10)])), "{profile:?}: another team's transporter");
        }
        // A class invalid as a target is marked for every team under the Fleet Operations hooks.
        let decoy = [("decoy", 1, (100, 0), 0, None), ("warbird", 1, (0, 150), 0, None)];
        for profile in FLEET_OPS {
            assert_eq!(situation(profile, flees, &decoy, &|_| ()).map(|(c, t)| (c.enemies, t)), Some((2, vec![EntityId(10), EntityId(11)])), "{profile:?}: invalid as a target");
        }
    }

    #[test]
    fn a_fully_phase_cloaked_unit_is_not_counted() {
        use sta_sim::WorldSource;
        // The enemy carries a stock phase cloak, a plain one, or a Fleet Operations cloak with or without `phaseCloak`;
        // only a phasing cloak, fully engaged, takes it out of the count.
        let fleet = |phase: bool| sta_content::def::FleetCloak { initial: false, phase, disable_shields: false, shield_delay: 0, disable_weapons: false, drain: sta_sim::Fixed::ZERO };
        for (class, fleet_cloak, cloaked, counted) in [
            ("phasecloakdevice", None, true, 0),
            ("phasecloakdevice", None, false, 1),
            ("cloakingdevice", None, true, 1),
            ("cloakingdeviceimp", Some(fleet(true)), true, 0),
            ("cloakingdeviceimp", Some(fleet(false)), true, 1),
        ] {
            let base = db_with(Profile::Fo4, flees);
            let mut veil = sta_content::WeaponDef::new("veil", class, sta_content::WeaponKind::Beam);
            veil.fleet_cloak = fleet_cloak;
            let mut b = ContentDb::builder().profile(Profile::Fo4).weapon(veil);
            for w in base.weapons().cloned() {
                b = b.weapon(w);
            }
            for mut u in base.units().cloned() {
                if u.odf == "warbird" {
                    u.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("veil"), node: String::new(), arc: None });
                }
                b = b.unit(u);
            }
            let db = b.build().unwrap();
            let source = ScriptedSource::from_json5(&world_of(&[("warbird", 1, (100, 0), 0, None)]), &db).unwrap();
            let mut view = (*source.view()).clone();
            if cloaked {
                view.cloak_rows = vec![sta_sim::view::CloakRow { id: EntityId(10), phase: sta_sim::view::CloakPhase::Cloaked, left: 0, total: 10 }];
            }
            let found = combat_situation(&db, &view, &sta_sim::ship_upgrades::ShipUpgrades::default(), PlayerId(0), EntityId(1));
            let phase = fleet_cloak.map(|c| c.phase);
            assert_eq!(found.map(|(c, _)| c.enemies), Some(counted), "{class} {phase:?} cloaked {cloaked}");
        }
    }

    #[test]
    fn an_absent_attack_power_counts_one_half() {
        let tweak = |c: &mut UnitDef| {
            armed(c);
            c.sensor = sta_sim::Fixed::from_int(1000);
            c.sounds.voice.set(VoiceTopic::SelectHardCombat, Some("CruiserHard".into()));
        };
        // Two enemies against the cruiser alone, nobody with an attackPower: 1.0 / 0.5 is the hard line.
        let mut r = rig_with(&alone_with(&[(100, 0), (0, 100)]), Profile::Fo3, tweak);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserHard"]);
    }

    #[test]
    fn the_after_combat_line_counts_from_an_enemys_hit_and_a_cloak_forgets_it() {
        let world = |target: u32, by: u32, cloak: bool| {
            let cloak = if cloak { r#"{ at: 5, event: { CloakStarted: { id: 1, on: true, weapon: 0, ticks: 0 } } },"# } else { "" };
            format!(r#"{{ units: [
            {{ id: 1, def: "cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
            {{ id: 2, def: "mute", owner: 0, rails: [{{ at: 0, pos: {{ x: 5000, y: 0, z: 0 }} }}] }},
            {{ id: 9, def: "warbird", owner: 1, rails: [{{ at: 0, pos: {{ x: 5000, y: 0, z: 0 }} }}] }},
          ], events: [{{ at: 3, event: {{ Hit: {{ target: {target}, by: {by}, weapon: 0, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}, {cloak}] }}"#)
        };
        let after = |c: &mut UnitDef| c.sounds.voice.set(VoiceTopic::SelectAfterCombat, Some("CruiserAfter".into()));
        for (target, by, cloak, said) in [(1, 9, false, "CruiserAfter"), (9, 1, false, "CruiserSelect"), (1, 2, false, "CruiserSelect"), (1, 9, true, "CruiserSelect")] {
            let mut r = rig_with(&world(target, by, cloak), Profile::Fo4, after);
            r.wait(2.0);
            r.select(&[1]);
            assert_eq!(r.frame(), [said], "hit {target} by {by}, cloak {cloak}");
        }
    }

    #[test]
    fn absent_unknown_and_known_slots_per_profile() {
        let d = voiced("d", &[(VoiceTopic::Select, "Sel"), (VoiceTopic::Stop, "UnknownStop"), (VoiceTopic::RepairTargetShip, "Rts"), (VoiceTopic::SelectCombat, "UnknownCombat"), (VoiceTopic::SelectEasyCombat, "Easy")]);
        let s = |p, t| slot(p, &d, t, &known);
        for p in ALL_PROFILES {
            assert_eq!(s(p, VoiceTopic::Select), Slot::Event("Sel".into()));
            assert_eq!(s(p, VoiceTopic::Stop), Slot::Silent, "an unknown name is the empty first event: {p:?}");
        }
        // Armada I does not read the repair-target keys; nor does any non-FO engine read the variants.
        assert_eq!(s(Profile::Sta1Classic, VoiceTopic::RepairTargetShip), Slot::Absent);
        assert_eq!(s(Profile::Sta2Classic, VoiceTopic::RepairTargetShip), Slot::Event("Rts".into()));
        assert_eq!(s(Profile::Sta2Classic, VoiceTopic::SelectEasyCombat), Slot::Absent);
        // An absent stock key: absent (alert fallback works) except under the 3.x hook.
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(s(p, VoiceTopic::RedAlert), Slot::Absent, "{p:?}");
        }
        assert_eq!(s(Profile::Fo3, VoiceTopic::RedAlert), Slot::Silent);
        // Combat variants: an unknown name says the stock topic's event in every FO hook; an
        // absent one is silent under 4.x and falls back to the stock topic under 3.x.
        for p in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(s(p, VoiceTopic::SelectCombat), Slot::Event("Sel".into()), "{p:?}");
            assert_eq!(s(p, VoiceTopic::SelectEasyCombat), Slot::Event("Easy".into()));
        }
        assert_eq!(s(Profile::Fo4, VoiceTopic::SelectHardCombat), Slot::Absent);
        assert_eq!(s(Profile::FleetOps4, VoiceTopic::SelectHardCombat), Slot::Absent);
        assert_eq!(s(Profile::Fo3, VoiceTopic::SelectHardCombat), Slot::Event("Sel".into()));
    }

    #[test]
    fn alert_fallback_and_attack_without_fallback() {
        let d = voiced("d", &[(VoiceTopic::Acknowledge, "Ack"), (VoiceTopic::YellowAlert, "Yellow")]);
        let c = Combat::default();
        let say = |p, l| say(p, &d, l, &c, None, &known);
        for p in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(say(p, Line::Topic(VoiceTopic::RedAlert)).as_deref(), Some(COMPUTER_RED_ALERT), "{p:?}");
            assert_eq!(say(p, Line::Topic(VoiceTopic::YellowAlert)).as_deref(), Some("Yellow"));
        }
        assert_eq!(say(Profile::Fo3, Line::Topic(VoiceTopic::RedAlert)), None, "3.x: no advisor fallback");
        for p in ALL_PROFILES {
            assert_eq!(say(p, Line::Topic(VoiceTopic::Attack)), None, "no eventAttack: silent, not the acknowledge line");
            assert_eq!(say(p, Line::Topic(VoiceTopic::Move)), None, "no eventMove: silent, not the acknowledge line");
        }
    }

    #[test]
    fn fo_combat_variant_thresholds() {
        let at = |enemy: f32| Combat { enemies: 1, enemy_power: enemy, friendly_power: 50.0, since_combat: Some(0.0) };
        // Friendly 50 plus attackPower 50: ratio = enemy / 100.
        let sel = |c: &Combat| fo_variant(VoiceTopic::Select, c, 50.0, None);
        assert_eq!(sel(&at(59.0)), VoiceTopic::SelectEasyCombat);
        assert_eq!(sel(&at(60.0)), VoiceTopic::SelectCombat);
        assert_eq!(sel(&at(150.0)), VoiceTopic::SelectCombat);
        assert_eq!(sel(&at(151.0)), VoiceTopic::SelectHardCombat);
        let calm = |s| Combat { since_combat: Some(s), ..Combat::default() };
        assert_eq!(sel(&calm(59.0)), VoiceTopic::SelectAfterCombat);
        assert_eq!(sel(&calm(61.0)), VoiceTopic::Select);
        assert_eq!(sel(&Combat::default()), VoiceTopic::Select);
        // Flee: more than 500 units, and only with enemies around.
        let mv = |c: &Combat, d: f32| fo_variant(VoiceTopic::Move, c, 0.0, Some(d * d));
        assert_eq!(mv(&at(1.0), 501.0), VoiceTopic::MoveFleeCombat);
        assert_eq!(mv(&at(1.0), 499.0), VoiceTopic::Move);
        assert_eq!(mv(&calm(1.0), 501.0), VoiceTopic::Move);
        assert_eq!(fo_variant(VoiceTopic::Repair, &at(1.0), 0.0, None), VoiceTopic::RepairCombat);
        assert_eq!(fo_variant(VoiceTopic::Repair, &calm(1.0), 0.0, None), VoiceTopic::Repair);
        // Only the FO profiles choose variants.
        let d = voiced("d", &[(VoiceTopic::Select, "Sel"), (VoiceTopic::SelectAfterCombat, "After")]);
        assert_eq!(say(Profile::Fo4, &d, Line::Topic(VoiceTopic::Select), &calm(1.0), None, &known).as_deref(), Some("After"));
        assert_eq!(say(Profile::Sta2Classic, &d, Line::Topic(VoiceTopic::Select), &calm(1.0), None, &known).as_deref(), Some("Sel"));
    }

    #[test]
    fn armada_one_suppresses_the_same_topic_for_a_second() {
        let mut s = SameTopic::default();
        assert!(s.admit(0.0, VoiceTopic::Move));
        assert!(!s.admit(0.999, VoiceTopic::Move));
        assert!(s.admit(0.5, VoiceTopic::Stop), "another topic is said");
        assert!(s.admit(1.6, VoiceTopic::Stop));
        let mut r = rig_as(WORLD, Profile::Sta1Classic);
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
        r.order(&[1], OrderKind::Move);
        assert!(r.frame().is_empty(), "the same topic within a second");
        r.wait(1.0);
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
        // Armada II has no such rule.
        let mut r = rig(WORLD);
        r.order(&[1], OrderKind::Move);
        r.frame();
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
    }

    #[test]
    fn orders_say_their_topic_and_the_first_unit_alone_speaks() {
        let mut r = rig(WORLD);
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"], "eventMove, not eventAcknowledge");
        r.order(&[1], OrderKind::Build);
        assert_eq!(r.frame(), ["CruiserAck"]);
        r.order(&[2], OrderKind::Attack);
        assert_eq!(r.frame(), ["WarbirdAttack"]);
        r.order(&[1], OrderKind::Attack);
        assert!(r.frame().is_empty(), "no eventAttack: silent");
        // The first unit speaks; a first unit without a line silences the order.
        r.order(&[3, 2, 1], OrderKind::Move);
        assert!(r.frame().is_empty(), "no fall-through to the next unit");
        r.order(&[2, 1], OrderKind::Move);
        assert_eq!(r.frame(), ["WarbirdMove"]);
        r.order(&[1], OrderKind::Stop);
        assert!(r.frame().is_empty(), "no eventStop key");
        // An alert without its key: the advisor line.
        r.order(&[1], OrderKind::Alert(AlertState::Red));
        assert_eq!(r.frame(), [COMPUTER_RED_ALERT]);
    }

    #[test]
    fn select_speaks_for_the_first_own_unit_only() {
        let mut r = rig(WORLD);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserSelect"]);
        r.select(&[3, 2]);
        assert!(r.frame().is_empty(), "the first selected unit has no line: nobody speaks");
        r.select(&[9, 2]);
        assert_eq!(r.frame(), ["WarbirdSelect"], "an enemy in the selection does not speak");
    }

    /// Event voices are dropped, not queued, while a script's message or music plays.
    #[test]
    fn unit_voices_are_dropped_while_a_script_stream_plays() {
        let mut r = rig(WORLD);
        let mut sounds = crate::ui::presentation::ScriptSounds::default();
        sounds.start_for_test(7);
        r.app.world_mut().insert_resource(sounds);
        r.order(&[1], OrderKind::Move);
        assert!(r.frame().is_empty(), "silent while a script stream plays");
        r.wait(2.0);
        // Not replayed after it: the stream ends, the next order speaks.
        r.app.world_mut().insert_resource(crate::ui::presentation::ScriptSounds::default());
        r.wait(1.0);
        assert!(r.frame().is_empty(), "the dropped order is not queued for afterwards");
        r.order(&[1], OrderKind::Move);
        assert_eq!(r.frame(), ["CruiserMove"]);
    }

    #[test]
    fn nothing_announces_during_a_cineractive_and_nothing_is_replayed_after() {
        let hit = |at: u32, target: u32| format!("{{ at: {at}, event: {{ Hit: {{ target: {target}, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}");
        let tl = format!(
            r#"{{ units: [
                {{ id: 1, def: "cruiser", owner: 0, rails: [{{ at: 0, pos: {{ x: 0, y: 0, z: 0 }} }}] }},
                {{ id: 4, def: "base", owner: 0, rails: [{{ at: 0, pos: {{ x: 30, y: 0, z: 0 }} }}] }},
                {{ id: 9, def: "warbird", owner: 1, rails: [{{ at: 0, pos: {{ x: 500, y: 0, z: 0 }} }}] }},
              ], events: [{}, {}] }}"#,
            hit(20, 4),
            hit(200, 1)
        );
        let mut r = rig(&tl);
        r.app.world_mut().insert_resource(crate::shared::run::CineractiveState { on: true, skippable: false });
        // The start edge cuts a speech line still playing: one stop of the voice bus, once.
        r.app.update();
        let stops = r.log.drain().into_iter().filter(|c| matches!(c, Call::StopBus { bus: Bus::Voice })).count();
        assert_eq!(stops, 1, "the voice bus is cut once when the cutscene starts");
        // An order and a selection during the cutscene are as silent as the hit at tick 20.
        r.order(&[1], OrderKind::Move);
        r.select(&[1]);
        let mut during = Vec::new();
        for _ in 0..40 {
            during.extend(r.frame());
        }
        assert!(during.is_empty(), "no announcement or acknowledgement in a cineractive: {during:?}");
        // A scripted line takes the presentation path (the script's bus) and is not gated here.
        r.app.world_mut().write_message(PlaySound { name: "Narration".into(), at: None, bus: Bus::Ui, source: None, impact: None, race: None });
        r.app.update();
        assert!(r.log.drain().iter().any(|c| matches!(c, Call::Play { name, .. } if name == "Narration")));
        // Control returns: the dropped base alert is not replayed, a new event announces.
        r.app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        let mut after = Vec::new();
        for _ in 0..150 {
            after.extend(r.frame());
        }
        assert_eq!(after, ["EnemyEngaged"], "only the hit after the cineractive announces");
    }

    #[test]
    fn under_attack_alerts_by_kind_and_trigger_interval() {
        let tl = r#"{ units: [
            { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
            { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
          ],
          events: [
            { at: 20, event: { Hit: { target: 4, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 30, y: 0, z: 0 } } } },
            { at: 20, event: { Hit: { target: 1, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 0, y: 0, z: 0 } } } },
            { at: 21, event: { Hit: { target: 4, by: 9, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 30, y: 0, z: 0 } } } },
            { at: 21, event: { Hit: { target: 9, by: 1, weapon: 0, facing: 0, shield: 0, hull: 5, at: { x: 500, y: 0, z: 0 } } } },
          ] }"#;
        let mut r = rig(tl);
        let mut all = Vec::new();
        for _ in 0..40 {
            all.extend(r.frame());
        }
        // Each alert once: the second waits for the first (priority 1), the repeat is inside its interval.
        assert_eq!(all, ["BaseUnderAttack", "EnemyEngaged"]);
    }

    /// `registerTargetHit = 0`: such a hit says no under-attack line and does not start the after-combat time (the
    /// content layer reads the key under the Fleet Operations hooks only).
    #[test]
    fn a_hit_the_target_does_not_register_says_nothing_and_is_no_fight() {
        let db = db(Profile::Fo4);
        for (weapon, line, fought) in [("quiet_shot", None, false), ("heal_shot", None, true)] {
            let event = format!("{{ at: 20, event: {{ Hit: {{ target: 1, by: 9, weapon: {}, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}", db.key(weapon).unwrap().0);
            let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{event}]")), Profile::Fo4);
            let mut all = Vec::new();
            for _ in 0..40 {
                all.extend(r.frame());
            }
            assert_eq!(all.first().map(String::as_str), line, "{weapon}");
            assert_eq!(r.app.world().resource::<VoiceState>().last_combat.contains_key(&EntityId(1)), fought, "{weapon}");
        }
    }

    /// The ring of a self-destruct, a latinum load or a mine array names neither weapon nor shooter: it says no
    /// under-attack line and is no fight. An artillery round's names its shooter and does both. Before: every ring did.
    #[test]
    fn only_a_blast_with_a_shooter_says_the_under_attack_line() {
        for profile in ALL_PROFILES {
            for (by, fought) in [(9, true), (0, false)] {
                let event = format!("{{ at: 20, event: {{ Hit: {{ target: 1, by: {by}, weapon: {}, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}", sta_sim::ContentKey::NONE.0);
                let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{event}]")), profile);
                let mut all = Vec::new();
                for _ in 0..40 {
                    all.extend(r.frame());
                }
                assert_eq!(all, if fought { vec!["EnemyEngaged".to_owned()] } else { Vec::new() }, "{profile:?}: by {by}");
                assert_eq!(r.app.world().resource::<VoiceState>().last_combat.contains_key(&EntityId(1)), fought, "{profile:?}: by {by}");
            }
        }
    }

    /// A hit by a beneficial weapon plays neither the fleet-engaged nor the base-under-attack line under the Fleet
    /// Operations profiles (their hit hooks skip it); the stock Armada II engine plays them for every hit.
    #[test]
    fn a_beneficial_hit_is_silent_under_fleet_operations_only() {
        let hit = |at: u32, target: u32, weapon: &str, db: &ContentDb| {
            format!("{{ at: {at}, event: {{ Hit: {{ target: {target}, by: 9, weapon: {}, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}", db.key(weapon).unwrap().0)
        };
        for profile in ALL_PROFILES {
            let db = db(profile);
            // A plain and a beneficial hit by the same shooter on the same unit in one frame: only the plain one announces.
            let events = [hit(20, 1, "heal_shot", &db), hit(20, 1, "shot_plain", &db)].join(",");
            let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{events}]")), profile);
            let mut mixed = Vec::new();
            for _ in 0..40 {
                mixed.extend(r.frame());
            }
            mixed.retain(|n| n != "ShotSpark");
            assert_eq!(mixed, ["EnemyEngaged"], "{profile:?}: the plain hit still announces beside a beneficial one");
            let events = [hit(20, 4, "heal_shot", &db), hit(21, 1, "heal_shot", &db)].join(",");
            let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{events}]")), profile);
            let mut all = Vec::new();
            for _ in 0..40 {
                all.extend(r.frame());
            }
            let expected: &[&str] = if is_fleet_ops(profile) { &[] } else { &["BaseUnderAttack", "EnemyEngaged"] };
            assert_eq!(all, expected, "{profile:?}");
            let events = [hit(20, 4, "shot_plain", &db), hit(21, 1, "shot_plain", &db)].join(",");
            let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{events}]")), profile);
            let mut all = Vec::new();
            for _ in 0..40 {
                all.extend(r.frame());
            }
            all.retain(|n| n != "ShotSpark");
            assert_eq!(all, ["BaseUnderAttack", "EnemyEngaged"], "{profile:?}: a hit by a plain weapon still announces");
        }
    }

    /// #2020: a hit triggers its ordnance's `shotInfo` event at the unit hit, in every profile: heard for the local
    /// player's unit, for another's only when the event is `Global`; an event the table does not have is silent.
    #[test]
    fn a_hit_triggers_the_ordnances_shot_info_event_at_the_target() {
        for profile in ALL_PROFILES {
            let db = db(profile);
            let key = |name: &str| db.key(name).unwrap().0;
            let hit = |at: u32, target: u32, by: u32, weapon: &str| {
                format!("{{ at: {at}, event: {{ Hit: {{ target: {target}, by: {by}, weapon: {}, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}", key(weapon))
            };
            let events = [hit(20, 1, 2, "shot_plain"), hit(25, 9, 1, "shot_plain"), hit(30, 9, 1, "shot_global"), hit(35, 1, 2, "shot_unknown")].join(",");
            let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{events}]")), profile);
            let mut all = Vec::new();
            for _ in 0..60 {
                all.extend(r.frame());
            }
            all.retain(|n| n != "EnemyEngaged");
            assert_eq!(all, ["ShotSpark", "GlobalSpark"], "{profile:?}");
        }
    }

    fn hit(at: u32, target: u32, by: u32, weapon: u32) -> String {
        format!("{{ at: {at}, event: {{ Hit: {{ target: {target}, by: {by}, weapon: {weapon}, facing: 0, shield: 0, hull: 5, at: {{ x: 0, y: 0, z: 0 }} }} }} }}")
    }

    /// Everything said while `events` happen in `world`.
    fn said(world: &str, events: &str, profile: Profile, everybody: bool) -> Vec<String> {
        let mut r = rig_as(&world.replace("events: []", &format!("events: [{events}]")), profile);
        if everybody {
            r.app.insert_resource(Resolver(Box::new(AllGlobal)));
        }
        (0..40).flat_map(|_| r.frame()).collect()
    }

    /// Where the events admitted so far were raised.
    fn places(r: &mut Rig) -> Vec<Option<[f32; 3]>> {
        r.app.world_mut().resource_mut::<Messages<crate::sim_link::EventShown>>().drain().map(|e| e.at.map(|at| at.to_f32())).collect()
    }

    /// Every line about a unit is raised at that unit, the captain's and the computer's alike.
    #[test]
    fn an_event_is_raised_at_the_unit_it_is_about() {
        for profile in ALL_PROFILES.into_iter().filter(|p| p.is_armada2()) {
            let content = db(profile);
            let key = |name: &str| content.key(name).unwrap().0;
            for event in [
                "{ at: 20, event: { NebulaEntered: { id: 2 } } }".to_owned(),
                format!("{{ at: 20, event: {{ BuildStarted: {{ builder: 2, what: {} }} }} }}", key("cruiser")),
                format!("{{ at: 20, event: {{ BuildCancelled: {{ builder: 2, what: {} }} }} }}", key("cruiser")),
                "{ at: 20, event: { StartRefused: { by: 2, shortage: \"Crew\" } } }".to_owned(),
                hit(20, 2, 9, key("phaser")),
                hit(20, 2, 2, key("shot_plain")),
            ] {
                let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{event}]")), profile);
                let mut at = Vec::new();
                for _ in 0..40 {
                    r.frame();
                    at.extend(places(&mut r));
                }
                assert!(!at.is_empty() && at.iter().all(|at| *at == Some([10.0, 0.0, 0.0])), "{profile:?}: {event}: {at:?}");
            }
            let mut r = rig_as(WORLD, profile);
            places(&mut r);
            r.app.world_mut().write_message(SelectionChanged);
            r.app.insert_resource(Selection(vec![EntityId(2)]));
            r.frame();
            assert_eq!(places(&mut r), [Some([10.0, 0.0, 0.0])], "{profile:?}: a captain's line");
        }
    }

    /// As [`Any`], but every event is `Global`.
    struct AllGlobal;
    impl SoundResolver for AllGlobal {
        fn resolve(&mut self, name: &str) -> Option<Sound> {
            Any(Arc::default()).resolve(name)
        }
        fn event(&self, name: &str) -> Option<EventInfo> {
            Any(Arc::default()).event(name).map(|e| EventInfo { global: true, ..e })
        }
    }

    /// Who hears of a hit, and which line: any shooter counts in the Armada II family and a shooter's owner is told
    /// too; Armada I asks for an enemy.
    #[test]
    fn a_hit_is_announced_at_its_target_and_its_shooter() {
        let world = WORLD.replace("\"mute\"", "\"world\"");
        for profile in ALL_PROFILES {
            let content = db(profile);
            let phaser = content.key("phaser").unwrap().0;
            let family = profile.is_armada2();
            let line = |hit: String| said(&world, &hit, profile, false);
            let only = |heard: bool, name: &str| Vec::from_iter(heard.then(|| name.to_owned()));
            assert_eq!(line(hit(20, 3, 9, phaser)), [if family { "PlanetAttack" } else { "EnemyEngaged" }], "{profile:?}: a planet");
            assert_eq!(line(hit(20, 4, 9, phaser)), ["BaseUnderAttack"], "{profile:?}: a station");
            assert_eq!(line(hit(20, 9, 1, phaser)), only(family, "EnemyEngaged"), "{profile:?}: the shooter is told");
            let own = line(hit(20, 4, 1, phaser));
            assert_eq!(own.contains(&"BaseUnderAttack".to_owned()), family, "{profile:?}: own fire");
            // A shooter that is gone is no known enemy.
            assert_eq!(line(hit(20, 4, 77, phaser)), only(family, "BaseUnderAttack"), "{profile:?}: a shooter that is gone");
            // A heal tells nobody under the Fleet Operations hooks.
            let heal = content.key("heal_shot").unwrap().0;
            assert_eq!(line(hit(20, 9, 1, heal)), only(profile == Profile::Sta2Classic, "EnemyEngaged"), "{profile:?}: a heal's shooter");
        }
    }

    /// A computer line at another player's unit is heard when the events table marks it `Global`.
    #[test]
    fn a_global_computer_line_is_heard_from_every_player() {
        for profile in ALL_PROFILES.into_iter().filter(|p| p.is_armada2()) {
            let cruiser = db(profile).key("cruiser").unwrap().0;
            for (event, line) in [
                ("{ at: 20, event: { NebulaEntered: { id: 9 } } }".to_owned(), ENTERING_DANGEROUS_NEBULA),
                (format!("{{ at: 20, event: {{ BuildStarted: {{ builder: 9, what: {cruiser} }} }} }}"), SHIP_CONSTRUCTION_BEGIN),
                (format!("{{ at: 20, event: {{ BuildCancelled: {{ builder: 9, what: {cruiser} }} }} }}"), CONSTRUCTION_CANCELLED),
                ("{ at: 20, event: { StartRefused: { by: 9, shortage: \"Crew\" } } }".to_owned(), INSUFFICIENT_CREW),
                (hit(20, 9, 77, db(profile).key("phaser").unwrap().0), "EnemyEngaged"),
            ] {
                assert_eq!(said(WORLD, &event, profile, true), [line], "{profile:?}");
                assert!(said(WORLD, &event, profile, false).is_empty(), "{profile:?}: {line} is its owner's unless Global");
            }
        }
    }

    /// The Fleet Operations hook weapons that read `eventFire` have the player's own craft say it as they fire.
    #[test]
    fn a_hook_weapon_that_fires_says_its_event_fire() {
        for profile in ALL_PROFILES {
            for (weapon, says) in [("agent", true), ("cannon", true), ("plain", false)] {
                let key = db(profile).key(weapon).unwrap().0;
                for shooter in [1, 9] {
                    // Two shots of one volley are one line.
                    let shot = format!("{{ at: 20, event: {{ Fired: {{ shooter: {shooter}, weapon: {key}, hardpoint: 0, target: \"None\" }} }} }}");
                    let expected = Vec::from_iter((says && shooter == 1 && profile.has_fo_hook()).then(|| format!("Fire{weapon}")));
                    assert_eq!(said(WORLD, &format!("{shot}, {shot}"), profile, false), expected, "{profile:?} {weapon} by {shooter}");
                }
            }
        }
    }

    /// An event raised at a unit without a race is said in that unit's race, and the next line in the player's again.
    #[test]
    fn a_shot_info_event_is_said_in_the_race_of_the_unit_hit() {
        for profile in ALL_PROFILES {
            let key = db(profile).key("shot_plain").unwrap().0;
            let mut r = rig_as(&WORLD.replace("events: []", &format!("events: [{}]", hit(20, 2, 9, key))), profile);
            r.races.lock().unwrap().clear();
            for _ in 0..40 {
                r.frame();
            }
            let races = r.races.lock().unwrap().clone();
            assert_eq!(races.first(), Some(&Some("romulan".to_owned())), "{profile:?}");
            assert_eq!(races.len(), 2, "{profile:?}: set for the line, and put back: {races:?}");
        }
    }

    #[test]
    fn a_refused_transport_click_says_the_computers_line() {
        for profile in ALL_PROFILES {
            let mut r = rig_as(WORLD, profile);
            r.app.world_mut().write_message(OrderRefused(OrderKind::Transport));
            assert_eq!(r.frame(), Vec::from_iter(profile.is_armada2().then_some(UNABLE_TO_TRANSPORT)), "{profile:?}");
        }
    }

    #[test]
    fn armada_one_build_lines_by_producer() {
        let content = db(Profile::Sta1Classic);
        let ship = content.unit(content.key("cruiser").unwrap()).unwrap();
        let pod = UnitDef::new("up", "pod");
        for (producer, item, begin, complete) in [
            ("shipyard", ship, vec![SHIP_CONSTRUCTION_BEGIN], vec![SHIP_CONSTRUCTION_COMPLETE]),
            ("starbase", ship, vec![SHIP_CONSTRUCTION_BEGIN], vec![SHIP_CONSTRUCTION_COMPLETE]),
            ("starbase", &pod, vec![UPGRADE_CONSTRUCTION_BEGIN, SHIP_CONSTRUCTION_BEGIN], vec![UPGRADE_CONSTRUCTION_COMPLETE]),
            ("constructionrig", ship, vec![FACILITY_CONSTRUCTION_BEGIN], vec![FACILITY_CONSTRUCTION_COMPLETE]),
            ("research", &pod, vec![RESEARCH_BEGIN], vec![RESEARCH_COMPLETE]),
            ("craft", ship, vec![], vec![]),
        ] {
            assert_eq!(build_lines(Profile::Sta1Classic, producer, item, BuildPhase::Begin), begin, "{producer}");
            assert_eq!(build_lines(Profile::Sta1Classic, producer, item, BuildPhase::Complete), complete, "{producer}");
            assert_eq!(cancel_lines(Profile::Sta1Classic, producer, item), [CONSTRUCTION_CANCELLED], "{producer}");
        }
    }

    #[test]
    fn a_cloak_state_change_says_the_craft_line_once_for_the_local_players_craft_only() {
        for profile in ALL_PROFILES {
            let mut r = rig_as(r#"{ units: [
                { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
                { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
                { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
                { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
              ], events: [
                { at: 20, event: { CloakStarted: { id: 1, on: true, weapon: 0, ticks: 30 } } },
                { at: 21, event: { CloakStarted: { id: 9, on: true, weapon: 0, ticks: 30 } } },
                { at: 23, event: { CloakStarted: { id: 3, on: true, weapon: 0, ticks: 30 } } },
                { at: 50, event: { CloakChanged: { id: 1, on: true } } },
                { at: 80, event: { CloakStarted: { id: 1, on: false, weapon: 0, ticks: 30 } } },
              ] }"#, profile);
            let mut all = Vec::new();
            for _ in 0..60 {
                all.extend(r.frame());
            }
            // The enemy and a craft without the key say nothing; the completion says nothing.
            assert_eq!(all, ["CruiserCloak", "CruiserUncloak"], "{profile:?}");
        }
    }

    #[test]
    fn the_nebula_lines_are_said_for_the_local_players_craft_only() {
        let mut r = rig(r#"{ units: [
            { id: 1, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
            { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
          ], events: [
            { at: 20, event: { NebulaEntered: { id: 1 } } },
            { at: 21, event: { NebulaEntered: { id: 9 } } },
            { at: 30, event: { NebulaWarning: { id: 3 } } },
            { at: 40, event: { NebulaWarning: { id: 9 } } },
          ] }"#);
        let mut all = Vec::new();
        for _ in 0..60 {
            all.extend(r.frame());
        }
        // The enemy craft say nothing; a craft with no voice keys still has the computer's line.
        assert_eq!(all, [ENTERING_DANGEROUS_NEBULA, NEBULA_DEATH_IMMINENT]);
    }

    #[test]
    fn the_scavenger_line_is_said_for_the_local_players_derelict_only() {
        let said = |id: u32| {
            let mut r = rig(&r#"{ units: [
                { id: 3, def: "mute", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
                { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
              ], events: [{ at: 20, event: { SalvageTowStarted: { id: TOWED } } }] }"#.replace("TOWED", &id.to_string()));
            (0..60).flat_map(|_| r.frame()).collect::<Vec<_>>()
        };
        assert_eq!(said(3), [SALVAGE_TOW]);
        assert!(said(9).is_empty(), "another player's derelict says nothing here");
    }

    #[test]
    fn a_station_with_the_cloak_key_speaks_too() {
        let mut r = rig(r#"{ units: [
            { id: 4, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 30, y: 0, z: 0 } }] },
          ], events: [
            { at: 20, event: { CloakStarted: { id: 4, on: true, weapon: 0, ticks: 30 } } },
            { at: 50, event: { CloakStarted: { id: 4, on: false, weapon: 0, ticks: 30 } } },
          ] }"#);
        let mut all = Vec::new();
        for _ in 0..40 {
            all.extend(r.frame());
        }
        assert_eq!(all, ["BaseCloak"], "the engage line only: the station names no disengage line");
    }

    #[test]
    fn a_shared_helper_unit_first_does_not_make_the_player_borg() {
        // Roots' loadouts put `all_ai_pod` (race borg) first for every race.
        let r = rig(r#"{ units: [
            { id: 1, def: "pod", owner: 0, rails: [{ at: 0, pos: { x: 0, y: 0, z: 0 } }] },
            { id: 2, def: "base", owner: 0, rails: [{ at: 0, pos: { x: 10, y: 0, z: 0 } }] },
            { id: 3, def: "cruiser", owner: 0, rails: [{ at: 0, pos: { x: 20, y: 0, z: 0 } }] },
            { id: 9, def: "warbird", owner: 1, rails: [{ at: 0, pos: { x: 500, y: 0, z: 0 } }] },
          ], events: [] }"#);
        assert_eq!(*r.races.lock().unwrap(), [Some("federation".to_owned())]);
    }

    #[test]
    fn the_chosen_race_wins_over_the_units_and_enemies_do_not_speak() {
        let mut r = rig(WORLD);
        // Federation (the units say so); the player chose Romulan.
        r.app.world_mut().insert_resource(crate::shared::local_player::LocalRace { name: "romulan".into(), interface: None, interface_sprites: None, music: Vec::new(), button_sounds: None });
        r.frame();
        assert_eq!(*r.races.lock().unwrap(), [Some("federation".to_owned()), Some("romulan".to_owned())]);
        // An enemy warbird being selected is silent; an own unit speaks.
        r.select(&[9]);
        assert!(r.frame().is_empty(), "selecting an enemy unit plays no voice");
        r.wait(1.0);
        r.select(&[1]);
        assert_eq!(r.frame(), ["CruiserSelect"]);
    }

    #[test]
    fn race_follows_the_local_players_units() {
        let r = rig(WORLD);
        // Unit 1 (first owned) is a federation cruiser.
        assert_eq!(*r.races.lock().unwrap(), [Some("federation".to_owned())]);
    }
}
