//! Races and what a seat starts with (INT-M3).
//!
//! `races.odf` lists the race ODFs (`race0 = "federation.odf"`, ...). Each race
//! ODF (read from the installs, Armada II and Fleet Operations alike) holds:
//!
//! - `name`: the race key unit definitions carry (`unitedfederation`);
//! - `displaykey` (or Armada I's `displayname`): the localized key or literal
//!   caption, separate from that race key. Original Armada I setup instead
//!   uses the control captions in the mounted label map;
//! - `instantactionslot`: its nonnegative place in the skirmish setup, including
//!   zero; absent or invalid slots do not make a modern race playable;
//! - `interfaceconfiguration`: its GUI cfg (`gui_federation.cfg`), and its music:
//!   `singleplayermusic` / `multiplayermusic` (Armada II, Fleet Operations: one file
//!   each) or the `track0`, `track1`, ... play list, which only Armada I and the Fleet Operations 4 engines read
//!   ([`track_rule`]); see [`Races::playlist`] for how they combine;
//! - `standardunits1..`: what a normal start places (an outpost, the race's
//!   faction object and an effect), `minimalunits1..`: what a minimal start
//!   places (a construction ship), and the stock of a start at the "normal"
//!   and "lots" resource settings (`normaldilithium`, `normallatinum`, ...).
//!
//! [`Races::loadout`] uses only a known race's resolved `standardunits` in
//! authored numeric order, including duplicates, and its "normal" stock.
//! Unresolved entries are skipped; an empty authored start stays empty.
//! Unknown races use [`default_loadout`], the synthetic bare-content fallback.

mod a1_sides;

use crate::odf::Loader;
use crate::{ContentDb, ContentKey, Fixed, Profile, Warning};

/// Resources per player: dilithium, latinum, metal, biomatter.
pub const RESOURCES: usize = 4;

/// The stock of a fallback start (Fleet Operations' "normal" federation).
pub const DEFAULT_STOCK: [i32; RESOURCES] = [4000, 2000, 0, 500];

/// The authored starting-resource choice for a skirmish seat.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartingResources {
    #[default]
    Normal,
    Lots,
    /// Every resource and the crew at the team's maximum, whatever the race
    /// ([`StartingResources::levels`] names the games that have it).
    Unlimited,
}

impl StartingResources {
    /// The levels a match of `profile` offers, in setup order. The Armada II family's header lists
    /// three (read from data); the third gives a team its maximum of everything (read from the
    /// stock Armada II executable, static; Fleet Operations 3.x derived). Armada I has a start
    /// menu of its own (`crate::a1_start`) and Native keeps the two amounts per race.
    pub fn levels(profile: Profile) -> &'static [StartingResources] {
        use StartingResources::{Lots, Normal, Unlimited};
        match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &[Normal, Lots, Unlimited],
            Profile::Sta1Classic | Profile::Native => &[Normal, Lots],
        }
    }

    /// The next level the setup button of `profile` steps to, back to the first after the last.
    pub fn next(self, profile: Profile) -> StartingResources {
        let levels = Self::levels(profile);
        let at = levels.iter().position(|level| *level == self).map_or(0, |i| i + 1);
        levels[at % levels.len()]
    }

    /// The level as it counts for a match of `profile`: the default where the profile lacks it.
    pub fn counted(self, profile: Profile) -> StartingResources {
        if Self::levels(profile).contains(&self) { self } else { StartingResources::Normal }
    }
}

/// Armada I's start selector. An empty Map seat falls back to Standard.
/// The other profiles always use Standard.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartingUnits {
    Map,
    Minimal,
    #[default]
    Standard,
    Super,
}

/// The officer text keys of one race ODF: string-table keys, as authored. Which of them a game reads,
/// and from where, differs per profile (see the HUD's `officer_text`); the loader keeps what is written.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RaceOfficerText {
    /// `officerRes`: the officer word of cost and requirement text.
    pub res: Option<String>,
    /// `officerTooltip`: the officer readout's short tooltip (Armada II family).
    pub tooltip: Option<String>,
    /// `officerVerboseTooltip`: its verbose tooltip (Armada II family).
    pub verbose_tooltip: Option<String>,
    /// `officerName`: the label of the officer readout (Armada I).
    pub name: Option<String>,
    /// `officerOperate`: the "to operate" word of the requirement text (Armada I).
    pub operate: Option<String>,
}

/// The string-table keys a race ODF names for the Admiral's Log's Ships screen: the line of a ship
/// that was commissioned and of one that was recycled (the log reads `creationLabel` and
/// `recycledLabel` in every profile of the Armada II family; read from the executable, static).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RaceLogLabels {
    pub creation: Option<String>,
    pub recycled: Option<String>,
}

/// The sounds every standard in-game button plays, from the race ODF (#2230). The Armada II family
/// (stock Armada II, Fleet Operations 3.x and 4, Roots) reads `clickSound` and `rolloverSound` when a
/// race is set up; absent, each defaults to the race's `name` as written with `_click.wav` or
/// `_rollover.wav` appended. At match start the local player's race sets them for every standard
/// button (read from the executable, static; the Fleet Operations hooks and Roots leave the reads and
/// the call unchanged). Armada I has no such keys (no literal in its executable): no entry there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceButtonSounds {
    /// `clickSound`: played when a standard button is pressed.
    pub click: String,
    /// `rolloverSound`: played when the pointer comes onto a standard button.
    pub rollover: String,
}

/// One race ODF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceDef {
    /// The ODF's stem (`federation`).
    pub stem: String,
    /// The race key of its units, lower case (`unitedfederation`).
    pub name: String,
    /// Authored localization key or literal caption; never a simulation race ID.
    pub display_key: Option<String>,
    /// `instantactionslot`: `None` when the race is not playable.
    pub slot: Option<i64>,
    /// `interfaceconfiguration` (`gui_federation.cfg`).
    pub interface: Option<String>,
    /// Authored `interfaceSprites` GUI table, independent of the layout cfg.
    pub interface_sprites: Option<String>,
    /// `interfaceSpritesOverrideGlobal`, a key of earlier STA64 versions: read so that a mod which
    /// sets it loads without a warning, and without effect. The race's `interfaceSprites` table
    /// wins over the common interface table for the names it defines in every game, whatever is
    /// written here.
    pub interface_sprites_override_global: bool,
    pub single_player_music: Option<String>,
    pub multiplayer_music: Option<String>,
    /// The music play list `track0`, `track1`, ... in order, up to the first missing index, empty entries left out;
    /// empty in a profile whose engine reads no such key ([`track_rule`]).
    pub music_tracks: Vec<String>,
    /// `standardunits1..`, ODF stems.
    pub standard_units: Vec<String>,
    /// `minimalunits1..`, ODF stems.
    pub minimal_units: Vec<String>,
    /// `superUnits1..9` in Armada I. Empty in every other profile.
    pub super_units: Vec<String>,
    /// The "normal" start stock per resource id.
    pub stock: [i64; RESOURCES],
    /// The "lots" start stock per resource id.
    pub lots_stock: [i64; RESOURCES],
    /// Authored crew stock, absent when the ODF does not configure it.
    pub normal_crew: Option<i64>,
    pub lots_crew: Option<i64>,
}

impl RaceDef {
    /// Whether the race's ships and stations are grown, not built: it starts a match with biomatter and with neither
    /// dilithium nor metal. STA64's own reading of the start stock, for the look of hull damage only: the games have
    /// no key that says so. A race that gets biomatter next to the others uses it as one more supply. Armada I has no
    /// biomatter.
    pub fn living_hulls(&self) -> bool {
        let [dilithium, _, metal, biomatter] = self.stock;
        biomatter > 0 && dilithium <= 0 && metal <= 0
    }

    /// Which ODF family supplies a newly placed fleet. Map's own objects
    /// are handled by the simulation before it requests a replacement.
    pub fn start_units(&self, mode: StartingUnits) -> (&'static str, &[String]) {
        match mode {
            StartingUnits::Minimal => ("minimalUnits", &self.minimal_units),
            StartingUnits::Super => ("superUnits", &self.super_units),
            StartingUnits::Standard | StartingUnits::Map => ("standardUnits", &self.standard_units),
        }
    }

    /// The race's gameplay music: the one file of `singleplayermusic` / `multiplayermusic`
    /// (`multiplayer` picks which is tried first, the other is the fallback), and only when
    /// neither key gives a file, the `track0..` list. A race that names an Armada II key
    /// keeps the Armada II meaning. [`Races::playlist`] adds the Fleet Operations 4 rule.
    pub fn playlist(&self, multiplayer: bool) -> Vec<String> {
        match self.music_file(multiplayer) {
            Some(file) => vec![file],
            None => self.music_tracks.clone(),
        }
    }

    /// The one music file for the mode: `multiplayer` picks which key is tried first, the other is the fallback.
    fn music_file(&self, multiplayer: bool) -> Option<String> {
        let (first, second) = if multiplayer { (&self.multiplayer_music, &self.single_player_music) } else { (&self.single_player_music, &self.multiplayer_music) };
        first.clone().or_else(|| second.clone())
    }
}

/// How a profile's engine reads a race's `track#` music list (#1790; read from the executable, static, and for the
/// Fleet Operations 4 engines from their hook, static).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TrackRule {
    /// Not read (stock Armada II, Fleet Operations 3.x: no reader in the engine or the hook).
    Unread,
    /// Armada I and Native: played when the race names no music file.
    #[default]
    InPlaceOfFile,
    /// FleetOps4 and Fo4: the hook plays the race's music file for the mode, then every track after it.
    AfterFile,
}

/// The [`TrackRule`] of `profile`. Native keeps STA64's own rule (the list in place of a missing file).
pub fn track_rule(profile: Profile) -> TrackRule {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 => TrackRule::Unread,
        Profile::Sta1Classic | Profile::Native => TrackRule::InPlaceOfFile,
        Profile::FleetOps4 | Profile::Fo4 => TrackRule::AfterFile,
    }
}

/// Whether the engine loads the classes a seat's race lists in `preloadUnits#` when a match starts (read from the
/// executables and hooks, static). Ours does not read the key.
pub fn reads_preload_units(profile: Profile) -> bool {
    match profile {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native => false,
    }
}

/// What a seat starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loadout {
    pub units: Vec<ContentKey>,
    pub stock: [Fixed; RESOURCES],
    pub crew: Option<Fixed>,
    /// Where it came from: `race <stem>` or `default`.
    pub source: String,
}

/// The crew keys of a race ODF: crew added to the team per second per
/// starbase, and `planetCrewAccumulationModifier`, the multiplier for a starbase
/// built while a planet exists. Only Armada I applies the modifier (measured on
/// the original), so it is `None` in the Armada II family (read from the executables,
/// static); Roots reads a zero for something else ([`Races::alternative_biomatter`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceCrew {
    pub accumulation_rate: Fixed,
    pub planet_modifier: Option<Fixed>,
}

/// The boarding and transport keys of a race ODF (SIM-46 P0). Typed only: no
/// simulation system or AI reads them yet and they are not in the content
/// digest until one does. Absent keys keep the engine's default (read from
/// the executable, static; Armada I's executable was not analysed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceBoarding {
    /// `boardingStrength`: the race's multiplier on boarding parties (1.0).
    pub boarding_strength: Fixed,
    /// `canCommandeer`: the race's units may capture others (true).
    pub can_commandeer: bool,
    /// `canBeCommandeered`: the race's units may be captured (true).
    pub can_be_commandeered: bool,
    /// `transportSprite`: the sprite shown on a transporting unit
    /// (presentation); `None` when absent, then [`DEFAULT_TRANSPORT_SPRITE`].
    pub transport_sprite: Option<String>,
    /// `retreatStrength`: the shield (or hull under FO hooks) fraction below
    /// which an AI-controlled craft retreats to repair (0.25; read from the
    /// executables, static).
    pub retreat_strength: Fixed,
    /// `crewRetreatRatio`: the crew share below which an AI-controlled craft
    /// retreats to repair while attacking (0.15; read from the executables, static).
    pub crew_retreat_ratio: Fixed,
    /// `transportToEnemyOnHard` (false). Parsed only: the Armada II family engine reads
    /// it but nothing uses the value, so no profile acts on it (#2050; executable and hooks, static).
    pub transport_to_enemy_on_hard: bool,
    /// `transportToFriendsOnNotEasy` (true). As `transport_to_enemy_on_hard`: read, never used.
    pub transport_to_friends_on_not_easy: bool,
    /// `affectedByPsionicInsanity`: the race's units can be driven insane by the psionic insanity
    /// ordnance (true). Armada II and the Fleet Operations engines read it; Armada I has no such key
    /// and keeps the default (read from the executable, static).
    pub affected_by_psionic_insanity: bool,
}

/// The sprite the Armada II family's engines show on a transporting unit when its race names none: a lookup
/// name of the original (ADR 0003), read from the executable, static; a mod's sprite table may define it.
pub const DEFAULT_TRANSPORT_SPRITE: &str = "ftransport";

impl Default for RaceBoarding {
    fn default() -> Self {
        RaceBoarding {
            boarding_strength: Fixed::ONE,
            can_commandeer: true,
            can_be_commandeered: true,
            transport_sprite: None,
            // 0.25 and 0.15 as the ODF's f32 reads them, so written defaults equal the defaults.
            retreat_strength: Fixed::from_f64(f64::from(0.25f32)),
            crew_retreat_ratio: Fixed::from_f64(f64::from(0.15f32)),
            transport_to_enemy_on_hard: false,
            transport_to_friends_on_not_easy: true,
            affected_by_psionic_insanity: true,
        }
    }
}

/// Authored race repair metadata from a resolved race ODF (SIM-40).
/// Absence differs from an explicitly authored zero; no runtime defaults are inferred.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaceRepair {
    pub strength: Option<Fixed>,
    pub yellow: Option<Fixed>,
    pub red: Option<Fixed>,
    pub crew_yellow_status: Option<Fixed>,
    pub crew_red_status: Option<Fixed>,
    /// `weaponYellow` / `weaponRed`: a weapon's reload multiplier at yellow / red
    /// crew status (SIM-74, read by `sta_sim` under `crew_weapon_delay`).
    pub weapon_yellow: Option<Fixed>,
    pub weapon_red: Option<Fixed>,
    /// `recycleDilithiumFraction` / `recycleMetalFraction`: the share of the cost an in-place
    /// recycle returns, and a yard's when it sets none (SIM-45; the executable's default is 0.8).
    pub recycle_dilithium: Option<Fixed>,
    pub recycle_metal: Option<Fixed>,
}

impl RaceRepair {
    fn is_empty(self) -> bool {
        self == Self::default()
    }
}

/// What a mission script reads of one race ODF: the Roots Lua loader's `Race` fields, which read
/// the engine's race record raw (`mmm_loader.dll`, read from its source and binary, static). Never
/// in the content digest: no rule of the sim reads them through this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RaceScriptValues {
    /// The race key of its units (`RaceDef::name`), lower case.
    pub name: String,
    /// `displayName`: the string-table key as authored, not resolved text.
    pub display_key: Option<String>,
    /// `instantActionSlot`: the race's place in the setup list; `None` when it has none.
    pub slot: Option<i64>,
    /// The race's number: its place in `races.odf`'s list, from 0 (the engine numbers each race
    /// record as it reads it; read from the executable, static).
    pub number: i64,
    /// `boardingStrength`, the engine default when absent.
    pub boarding_strength: Fixed,
    /// `repairStrength` as authored; `None` when absent.
    pub repair_strength: Option<Fixed>,
}

/// What a team's race changes about the team itself (SIM-54), read from the
/// race ODF when it differs from the identity:
///
/// - `maxOfficerMultiplier` (float, default 1): the officer cap is
///   `floor(multiplier * limit)`. Read from the executable (static) and from
///   data: only `species8472` sets it (0.24) in Armada II stock and Classic.
/// - `latinumCostModifier` (float, a proposed STA64 key, 1 when neither it
///   nor the derivation applies): scales the latinum part of what the team
///   pays for a build. Stock Armada II's latinum cost getter charges no
///   latinum to a team whose race has the lookup name [`LATINUM_FREE_RACE`];
///   the loader derives 0 for that race when the key is absent, under the
///   Armada II profile only: the Fleet Operations 3.x hook jumps over the test
///   (every race pays), the Evolution and Roots hooks replace it with the race
///   `uses<resource>` flags below, and Armada I has no latinum (read from the
///   executables and hooks, static). An authored key, including `1`, replaces
///   the derivation.
/// - `usesDilithium`, `usesLatinum`, `usesMetal`, `usesBiomatter` (flags,
///   default 1; Fleet Operations 4 and Roots only): `0` frees the team of
///   that resource's build cost. The Evolution and Roots hooks' cost getters
///   return 0 for it (read from the hooks, static); no other engine has the
///   keys.
/// - `usesCrew` (flag, default 1; the same two games): `0` makes the hooks'
///   crew cost getter return 0, so the team's builds take no crew, need none
///   and give none back. The built ship has its class's crew all the same
///   (read from the hooks, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatRaceRule {
    pub officer_multiplier: Fixed,
    pub latinum_scale: Fixed,
    /// Per stock slot: the race does not use the resource (`uses<resource> = 0`),
    /// so its build cost is not charged.
    pub unused: [bool; crate::resources::SLOTS],
    /// The race's builds take no crew from the team (`usesCrew = 0`).
    pub crew_free: bool,
}

impl Default for SeatRaceRule {
    fn default() -> Self {
        SeatRaceRule { officer_multiplier: Fixed::ONE, latinum_scale: Fixed::ONE, unused: [false; crate::resources::SLOTS], crew_free: false }
    }
}

/// The race lookup name stock Armada II's latinum cost getter frees of latinum
/// (`Race::Find` by this name; read from the executable, static). Only the
/// Armada II profile derives the exemption from it.
const LATINUM_FREE_RACE: &str = "borg";

// Fixed fallback lookup names in the Armada II race loader (static).
const A2_DEFAULT_LAYOUT: &str = "gui_fed.cfg";
const A2_DEFAULT_SPRITES: &str = "gui_federation.spr";

/// The race keys that allow resource gifts, by gift slot (the four stock slots, then crew), with the
/// value a race without the key gets. The Dominion War hook (Fo3) reads its own spellings for the
/// second and fourth slot and leaves the first off by default; the Evolution and Roots hooks read the
/// stock resource names, every slot on by default (read from the hooks, static).
fn gift_keys(profile: Profile) -> [(&'static str, bool); 5] {
    if profile == Profile::Fo3 {
        [("allowGiveDilithium", false), ("allowGiveTritan", true), ("allowGiveMetal", true), ("allowGiveSupply", true), ("allowGiveCrew", true)]
    } else {
        [("allowGiveDilithium", true), ("allowGiveLatinum", true), ("allowGiveMetal", true), ("allowGiveBiomatter", true), ("allowGiveCrew", true)]
    }
}

/// The `race#` slots past which [`Races`] keeps no name position (STA64's bound against a
/// huge numbered key; the race lists themselves are bounded elsewhere).
const MAX_NUMBERED_RACE_SLOT: usize = 256;

/// Every race of an install.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Races {
    original_sides: Option<a1_sides::Sides>,
    races: Vec<RaceDef>,
    /// `crewAccumulationRate` / `planetCrewAccumulationModifier` per race
    /// key (SIM-25), filled by the loader only.
    crew: Vec<(String, RaceCrew)>,
    /// The races whose [`SeatRaceRule`] is not the identity, by key, in race order.
    seat: Vec<(String, SeatRaceRule)>,
    /// Authored repair values keyed by race ODF stem, not unit race key.
    repair: Vec<(String, RaceRepair)>,
    /// `(race name, ODF stem)` of the races with repair values: unit race keys are
    /// names, the repair rows are keyed by stem (SIM-69).
    repair_names: Vec<(String, String)>,
    /// `miningRateModifier` per race key (CON-51), only races that author one.
    mining: Vec<(String, Fixed)>,
    /// The races that set any boarding key (SIM-46 P0), by key, in race order.
    boarding: Vec<(String, RaceBoarding)>,
    /// Race keys that explicitly disable trading (`canTrade = 0`).
    trade_denied: Vec<String>,
    collect_latinum_denied: Vec<String>,
    ctf_denied: Vec<String>,
    colonize_denied: Vec<String>,
    ctf_units: Vec<(String, Vec<String>)>,
    /// Race keys that explicitly opt out of Fleet Operations experience.
    xp_denied: Vec<String>,
    pub(crate) owner_suffixes: Vec<(String, String)>,
    /// The officer text keys of races that author any, by race key.
    officer_text: Vec<(String, RaceOfficerText)>,
    log_labels: Vec<(String, RaceLogLabels)>,
    /// `preloadUnits#` by ODF stem, races that list any ([`reads_preload_units`]).
    preload_units: Vec<(String, Vec<String>)>,
    /// `clickSound` / `rolloverSound` with their defaults, by race key; empty in Armada I ([`RaceButtonSounds`]).
    button_sounds: Vec<(String, RaceButtonSounds)>,
    /// `insufficientOfficersEvent` by race key and by ODF stem, races that author one (Armada II family only).
    officer_events: Vec<(String, String)>,
    /// Races (key and ODF stem) that call the biomatter resource by its other name ([`Races::alternative_biomatter`]).
    alternative_biomatter: Vec<String>,
    gift_denied: Vec<(String, u8)>,
    /// Each race's `name` as written, trimmed: the original engines match a unit's `race` to it
    /// letter case and all (see [`Races::case_mismatch`]). One entry per `race#` slot, so the
    /// position is the engine's race number; an empty entry is a slot without a named race.
    authored_names: Vec<String>,
    /// `(name as written, ODF stem)`, the first race of each exact name, in race order: what a
    /// unit's `race` finds ([`Races::of_unit_race`]).
    unit_names: Vec<(String, String)>,
    /// How the loading profile reads `track#` ([`track_rule`]).
    tracks: TrackRule,
    /// Legacy profiles and loaded catalogues are authoritative. Only a bare
    /// native/fake database may infer its choices from unit definitions.
    authoritative: bool,
}

fn stem(name: &str) -> String {
    crate::odf::stem(name)
}

fn starting_units(odf: &sta_odf::Odf, prefix: &str, stock_slots: bool) -> Vec<String> {
    if stock_slots {
        // Both stock executables query suffixes 1 through 9 (static, #1793).
        // Ask for each slot so Armada I keeps its prefix-first lookup.
        return (1..=9)
            .filter_map(|slot| odf.raw(&format!("{prefix}{slot}")))
            .map(stem)
            .filter(|name| !name.is_empty())
            .collect();
    }
    numbered(odf, prefix)
}

fn numbered(odf: &sta_odf::Odf, prefix: &str) -> Vec<String> {
    crate::odf::numbered(odf, prefix)
        .into_iter()
        .filter(|(i, _)| *i > 0)
        .map(|(_, raw)| stem(raw))
        .filter(|s| !s.is_empty())
        .collect()
}

fn nonnegative_integer(odf: &sta_odf::Odf, key: &str) -> Option<i64> {
    let token = odf.str(key)?.split_whitespace().next()?
        .trim_end_matches(';').trim_end_matches(['f', 'F']).trim_end_matches(';');
    token.parse::<i64>().ok().or_else(|| {
        let value = token.parse::<f64>().ok()?;
        (value.is_finite() && value >= 0.0 && value < i64::MAX as f64 && value.fract() == 0.0)
            .then_some(value as i64)
    }).filter(|&slot| slot >= 0)
}

/// A2FOExtensions A1Compat supplies missing crew, dilithium and metal starts
/// from the cheat grants in active headers, with 10,000 built-in per resource.
/// Read from the module source. Lots is 1.5 times normal, rounded half up.
fn compat_start(vfs: &sta_vfs::Vfs) -> [i64; 3] {
    let keys = ["SHOWMETHEMONEY_CREW", "SHOWMETHEMONEY_DILITHIUM", "SHOWMETHEMONEY_METAL"];
    let mut amounts = [10_000; 3];
    for (layer, source) in vfs.resolve_all("RTS_CFG.h").into_iter().rev() {
        let Some(index) = vfs.layer_index(layer) else { continue };
        let Ok(bytes) = vfs.read_from(index, source) else { continue };
        let header = sta_assets::cfg_h::CfgH::parse(&crate::strings::decode_text(&bytes));
        for (key, amount) in keys.into_iter().zip(&mut amounts) {
            let value = header.i64(key).or_else(|| header.f32(key)
                .filter(|n| n.is_finite() && *n >= 0.0)
                .map(|n| n.round() as i64));
            if let Some(value) = value.filter(|&n| n >= 0) {
                *amount = value.min(1_000_000_000);
            }
        }
    }
    amounts
}

impl Races {
    /// The races of a mounted install.
    pub fn load(vfs: &sta_vfs::Vfs, index: &crate::OdfIndex) -> (Races, Vec<Warning>) {
        let profile = Profile::detect(vfs);
        let bridge = crate::profile::a1_compat(vfs);
        let compat = profile != Profile::Sta1Classic && bridge;
        let a1_menu = profile == Profile::Sta1Classic || compat;
        let defaults = compat.then(|| compat_start(vfs));
        let (mut races, warnings) = Races::load_internal(profile, a1_menu, defaults, &mut |n, v| index.load(vfs, n, v));
        // An indexed but unreadable catalogue is not an intentionally bare DB.
        races.authoritative |= index.get("races").is_some();
        if profile == Profile::Sta1Classic && !bridge {
            races.original_sides = a1_sides::Sides::load(vfs, &mut races.races);
        }
        (races, warnings)
    }

    /// The races `races.odf` lists, through a loader (tests give an in-memory one).
    pub fn load_with(loader: &mut Loader<'_>) -> (Races, Vec<Warning>) {
        Self::load_with_profile(Profile::Native, loader)
    }

    /// Apply profile-specific race-menu defaults after ordinary layered ODF resolution.
    pub fn load_with_profile(profile: Profile, loader: &mut Loader<'_>) -> (Races, Vec<Warning>) {
        Self::load_with_policy(profile, profile == Profile::Sta1Classic, loader)
    }

    /// [`load_with_profile`](Races::load_with_profile), with the Armada I race-menu policy
    /// chosen apart from the profile: an A1 compatibility mod keeps its engine's profile.
    pub fn load_with_policy(profile: Profile, a1_menu: bool, loader: &mut Loader<'_>) -> (Races, Vec<Warning>) {
        Self::load_internal(profile, a1_menu, None, loader)
    }

    fn load_internal(profile: Profile, a1_menu: bool, compat: Option<[i64; 3]>, loader: &mut Loader<'_>) -> (Races, Vec<Warning>) {
        let mut warnings = Vec::new();
        let root = loader("races.odf", 0);
        let authoritative = root.is_some() || profile.is_original_game();
        // The Fleet Operations engines keep the stock race reader and no hook reads the start
        // lists, so they query the same nine slots (read from the executables and hooks, static).
        let stock_slots = profile == Profile::Sta1Classic || (profile == Profile::Sta2Classic && !a1_menu)
            || profile.has_fo_hook();
        let list = match crate::odf::resolve_for_profile("races", profile, &mut |name, version| {
            if version == 0 && stem(name) == "races" {
                root.clone()
            } else {
                loader(name, version)
            }
        }) {
            Ok(o) => o,
            Err(e) => {
                warnings.push(Warning::new("races.odf", e.to_string()));
                return (Races { original_sides: None, races: Vec::new(), crew: Vec::new(), seat: Vec::new(), repair: Vec::new(), repair_names: Vec::new(), boarding: Vec::new(), trade_denied: Vec::new(), collect_latinum_denied: Vec::new(), ctf_denied: Vec::new(), colonize_denied: Vec::new(), ctf_units: Vec::new(), xp_denied: Vec::new(), owner_suffixes: Vec::new(), officer_text: Vec::new(), log_labels: Vec::new(), preload_units: Vec::new(), button_sounds: Vec::new(), officer_events: Vec::new(), alternative_biomatter: Vec::new(), gift_denied: Vec::new(), mining: Vec::new(), tracks: track_rule(profile), authoritative, authored_names: Vec::new(), unit_names: Vec::new() }, warnings);
            }
        };
        let declared = nonnegative_integer(&list, "numberofraces");
        if list.raw("numberofraces").is_some() && declared.is_none() {
            warnings.push(Warning::new("races.odf", "numberOfRaces must be a nonnegative integer"));
            return (Races { original_sides: None, races: Vec::new(), crew: Vec::new(), seat: Vec::new(), repair: Vec::new(), repair_names: Vec::new(), boarding: Vec::new(), trade_denied: Vec::new(), collect_latinum_denied: Vec::new(), ctf_denied: Vec::new(), colonize_denied: Vec::new(), ctf_units: Vec::new(), xp_denied: Vec::new(), owner_suffixes: Vec::new(), officer_text: Vec::new(), log_labels: Vec::new(), preload_units: Vec::new(), button_sounds: Vec::new(), officer_events: Vec::new(), alternative_biomatter: Vec::new(), gift_denied: Vec::new(), mining: Vec::new(), tracks: track_rule(profile), authoritative, authored_names: Vec::new(), unit_names: Vec::new() }, warnings);
        }
        // Both stock loaders initialise the count to zero before reading it, and the Fleet
        // Operations engines run the stock loader (read from the executables, static). Native
        // keeps an implicit list.
        let declared = match profile {
            Profile::Native => declared,
            _ => Some(declared.unwrap_or(0)),
        };
        // Walk authored keys rather than an arbitrary fixed cap or a potentially
        // enormous declared count. Inherited trailing keys are inactive when a
        // child lowers numberOfRaces.
        let mut entries: Vec<u64> = if list.lookup_policy() == sta_odf::LookupPolicy::PrefixFirst {
            crate::odf::prefix_numbered_indices(&list, "race").into_iter()
                .filter(|&index| declared.is_none_or(|count| index < count as u64)).collect()
        } else { list.keys().filter_map(|key| {
            let key = key.to_ascii_lowercase();
            let index = key.strip_prefix("race")?.parse::<u64>().ok()?;
            (key == format!("race{index}") && declared.is_none_or(|count| index < count as u64))
                .then_some(index)
        }).collect() };
        entries.sort_unstable();
        let mut races = Vec::new();
        let mut interfaces = Vec::new();
        let mut crew_rates: Vec<(String, RaceCrew)> = Vec::new();
        let mut seat_rules: Vec<(String, SeatRaceRule)> = Vec::new();
        let mut repair_rules: Vec<(String, RaceRepair)> = Vec::new();
        let mut repair_names: Vec<(String, String)> = Vec::new();
        let mut mining_rates: Vec<(String, Fixed)> = Vec::new();
        let mut boarding_rules: Vec<(String, RaceBoarding)> = Vec::new();
        let mut trade_denied: Vec<String> = Vec::new();
        let mut collect_latinum_denied = Vec::new();
        let mut ctf_denied = Vec::new();
        let mut colonize_denied = Vec::new();
        let mut ctf_units = Vec::new();
        let mut xp_denied = Vec::new();
        let mut owner_suffixes = Vec::new();
        let mut officer_text: Vec<(String, RaceOfficerText)> = Vec::new();
        let mut log_labels: Vec<(String, RaceLogLabels)> = Vec::new();
        let mut preload_units: Vec<(String, Vec<String>)> = Vec::new();
        let mut button_sounds: Vec<(String, RaceButtonSounds)> = Vec::new();
        let mut officer_events: Vec<(String, String)> = Vec::new();
        let mut alternative_biomatter: Vec<String> = Vec::new();
        let mut gift_denied = Vec::new();
        let mut authored_names = Vec::new();
        let mut unit_names: Vec<(String, String)> = Vec::new();
        for i in entries {
            let Some(file) = list.str(&format!("race{i}")) else {
                continue;
            };
            let s = stem(file);
            match crate::odf::resolve_for_profile(&s, profile, loader) {
                Ok(o) => {
                    let Some(name) = o
                        .str("name")
                        .map(|n| n.trim().to_ascii_lowercase())
                        .filter(|n| !n.is_empty())
                    else {
                        warnings.push(Warning::new(format!("{s}.odf"), "race has no name"));
                        continue;
                    };
                    // One entry per `race#` slot, position = the engine's race number: a slot
                    // without a race, or a race without a name, stays an empty entry.
                    if let Ok(slot) = usize::try_from(i)
                        && slot < MAX_NUMBERED_RACE_SLOT
                        && slot >= authored_names.len()
                    {
                        authored_names.resize(slot, String::new());
                        authored_names.extend(o.str("name").map(|n| n.trim().to_owned()));
                    }
                    if let Some(written) = o.str("name").map(str::trim)
                        && !unit_names.iter().any(|(n, _)| n == written)
                    {
                        unit_names.push((written.to_owned(), s.clone()));
                    }
                    let text = |k: &str| {
                        o.str(k)
                            .map(str::trim)
                            .filter(|v| !v.is_empty())
                            .map(str::to_owned)
                    };
                    let grant = |mode: &str, key: &str, index: usize| {
                        if o.raw(key).is_some() {
                            return None;
                        }
                        let amount = compat?[index];
                        Some(if mode == "lots" { (3 * amount + 1) / 2 } else { amount })
                    };
                    let stock = |mode: &str, slot: usize| {
                        let key = crate::resources::odf_key(slot, mode, "");
                        let fallback = match slot {
                            crate::resources::DILITHIUM => Some(1),
                            crate::resources::METAL => Some(2),
                            _ => None,
                        };
                        o.i64(&key).or_else(|| grant(mode, &key, fallback?)).unwrap_or(0).max(0)
                    };
                    let mut crew = |mode: &str| {
                        let key = format!("{mode}crew");
                        let value = nonnegative_integer(&o, &key);
                        if o.raw(&key).is_some() && value.is_none() {
                            warnings.push(Warning::new(format!("{s}.odf"), format!("{key} must be a nonnegative integer")));
                        }
                        value.or_else(|| grant(mode, &key, 0))
                    };
                    let normal_crew = crew("normal");
                    let lots_crew = crew("lots");
                    let a1 = profile == Profile::Sta1Classic;
                    let slot = if a1 { None } else { nonnegative_integer(&o, "instantactionslot") };
                    if !a1 && o.raw("instantactionslot").is_some() && slot.is_none() {
                        warnings.push(Warning::new(format!("{s}.odf"), "instantActionSlot must be a nonnegative integer"));
                    }
                    interfaces.push(o.raw("interfaceconfiguration").is_some());
                    // Slot inference above uses authored presence, before the engine
                    // supplies any missing interface paths (including in A1 compatibility mods).
                    let interface_file = |key: &str, default: &str| {
                        text(key).or_else(|| (profile.is_armada2() && o.raw(key).is_none()).then(|| default.to_owned()))
                    };
                    // Both stock loaders supply three crew per second (static).
                    // Preserve the existing handling of malformed explicit rates.
                    let missing = o.raw("crewaccumulationrate").is_none();
                    if profile.is_original_game() || !missing {
                        let num = |k: &str, default: f32| o.f32(k).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(default);
                        crew_rates.push((
                            name.clone(),
                            RaceCrew {
                                accumulation_rate: Fixed::from_f64(f64::from(num("crewaccumulationrate", if a1 || missing { 3.0 } else { 0.0 })).min(1.0e6)),
                                // INTERIM: an absent key reads as 1 (the engine default was not read).
                                planet_modifier: a1.then(|| Fixed::from_f64(f64::from(num("planetcrewaccumulationmodifier", 1.0)).min(1.0e3))),
                            },
                        ));
                    }
                    let factor = |k: &str| o.f32(k).filter(|v| v.is_finite() && *v >= 0.0).map(|v| Fixed::from_f64(f64::from(v).min(1.0e3)));
                    let rule = SeatRaceRule {
                        officer_multiplier: if a1 { Fixed::ONE } else { factor("maxofficermultiplier").unwrap_or(Fixed::ONE) },
                        latinum_scale: factor("latinumcostmodifier").unwrap_or(if name == LATINUM_FREE_RACE && profile == Profile::Sta2Classic {
                            Fixed::ZERO
                        } else {
                            Fixed::ONE
                        }),
                        // Only the Evolution and Roots hooks read the flags (read from the hooks, static).
                        unused: std::array::from_fn(|slot| {
                            profile.is_fleet_ops4_family()
                                && o.bool(&format!("uses{}", crate::resources::KEYS[slot])) == Some(false)
                        }),
                        crew_free: profile.is_fleet_ops4_family() && o.bool("usescrew") == Some(false),
                    };
                    if rule != SeatRaceRule::default() {
                        seat_rules.push((name.clone(), rule));
                    }
                    if o.raw("cantrade").is_some() {
                        match o.bool("cantrade") {
                            Some(false) => trade_denied.push(name.clone()),
                            Some(true) => {}
                            None => warnings.push(Warning::new(format!("{s}.odf"), "canTrade must be a flag; trading remains enabled")),
                        }
                    }
                    if !a1 && o.bool("canPlayCollectLatinum") == Some(false) {
                        collect_latinum_denied.push(name.clone());
                    }
                    if !a1 && o.bool("canPlayCaptureTheFlag") == Some(false) {
                        ctf_denied.push(name.clone());
                    }
                    if !a1 && o.bool("canPlayColonizePlanets") == Some(false) {
                        colonize_denied.push(name.clone());
                    }
                    let flag_units = numbered(&o, "ctfunits");
                    if !flag_units.is_empty() {
                        ctf_units.push((s.clone(), flag_units));
                    }
                    // A2FOODFVariants shares the faction suffix convention.
                    // An explicit empty or invalid value opts out, even for Borg.
                    if let Some(raw) = o.str("factionTextureSuffix").or_else(|| (name == "borg").then_some("_b"))
                    {
                        let suffix = raw.trim();
                        if (1..=32).contains(&suffix.len())
                            && suffix.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                        {
                            owner_suffixes.push((name.clone(), suffix.to_ascii_lowercase()));
                        }
                    }
                    if o.bool("canGainXP") == Some(false) {
                        xp_denied.push(name.clone());
                    }
                    if profile.has_fo_hook() {
                        let mask = gift_keys(profile).iter().enumerate().fold(0, |mask, (slot, &(key, default))| {
                            if o.bool(key).unwrap_or(default) { mask } else { mask | (1 << slot) }
                        });
                        if mask != 0 { gift_denied.push((name.clone(), mask)); }
                    }
                    // CON-51: the race's factor on mining income, only when authored (absent: not measured).
                    // Ignored on purpose in Armada I, whose engine has no reader for it (read from the
                    // executable, static).
                    if !a1 && let Some(v) = crate::orbital_income::read_nonneg(&format!("{s}.odf"), &o, "miningRateModifier", &mut warnings) {
                        mining_rates.push((name.clone(), v));
                    }
                    // SIM-46 P0: typed boarding keys; a bad value keeps the default.
                    {
                        const KEYS: [&str; 9] = [
                            "boardingstrength", "cancommandeer", "canbecommandeered", "transportsprite",
                            "retreatstrength", "crewretreatratio", "transporttoenemyonhard", "transporttofriendsonnoteasy",
                            "affectedbypsionicinsanity",
                        ];
                        if KEYS.iter().any(|k| o.raw(k).is_some()) {
                            let d = RaceBoarding::default();
                            let flag = |k: &str, default: bool| o.bool(k).unwrap_or(default);
                            let real = |k: &str, default: Fixed| {
                                o.f32(k).filter(|v| v.is_finite() && *v >= 0.0).map_or(default, |v| Fixed::from_f64(f64::from(v).min(1.0e3)))
                            };
                            boarding_rules.push((name.clone(), RaceBoarding {
                                boarding_strength: real("boardingstrength", d.boarding_strength),
                                can_commandeer: flag("cancommandeer", d.can_commandeer),
                                can_be_commandeered: flag("canbecommandeered", d.can_be_commandeered),
                                transport_sprite: text("transportsprite"),
                                retreat_strength: real("retreatstrength", d.retreat_strength),
                                crew_retreat_ratio: real("crewretreatratio", d.crew_retreat_ratio),
                                transport_to_enemy_on_hard: flag("transporttoenemyonhard", d.transport_to_enemy_on_hard),
                                transport_to_friends_on_not_easy: flag("transporttofriendsonnoteasy", d.transport_to_friends_on_not_easy),
                                // No reader in Armada I's executable (static): the default there.
                                affected_by_psionic_insanity: if profile == Profile::Sta1Classic {
                                    d.affected_by_psionic_insanity
                                } else {
                                    flag("affectedbypsionicinsanity", d.affected_by_psionic_insanity)
                                },
                            }));
                        }
                    }
                    // ODF::f32 applies the stock numeric suffix convention. Check the
                    // signed 32.32 range before converting: Fixed::from_f64 saturates.
                    let mut repair_value = |key: &str| {
                        o.raw(key)?;
                        match o.f32(key).map(f64::from).filter(|v| v.is_finite() && *v >= -2147483648.0 && *v < 2147483648.0) {
                            Some(v) => Some(Fixed::from_f64(v)),
                            None => {
                                warnings.push(Warning::new(format!("{s}.odf"), format!("{key} must be a finite representable number")));
                                None
                            }
                        }
                    };
                    let repair = RaceRepair {
                        strength: repair_value("repairstrength"),
                        yellow: repair_value("repairyellow"),
                        red: repair_value("repairred"),
                        crew_yellow_status: repair_value("crewyellowstatus"),
                        crew_red_status: repair_value("crewredstatus"),
                        weapon_yellow: repair_value("weaponyellow"),
                        weapon_red: repair_value("weaponred"),
                        recycle_dilithium: repair_value("recycledilithiumfraction"),
                        recycle_metal: repair_value("recyclemetalfraction"),
                    };
                    if !repair.is_empty() {
                        repair_names.push((name.clone(), s.clone()));
                        repair_rules.push((s.clone(), repair));
                    }
                    let officers = RaceOfficerText {
                        res: text("officerres"),
                        tooltip: text("officertooltip"),
                        verbose_tooltip: text("officerverbosetooltip"),
                        name: text("officername"),
                        operate: text("officeroperate"),
                    };
                    if officers != RaceOfficerText::default() {
                        officer_text.push((name.clone(), officers));
                    }
                    let labels = RaceLogLabels { creation: text("creationlabel"), recycled: text("recycledlabel") };
                    if labels != RaceLogLabels::default() {
                        log_labels.push((name.clone(), labels));
                    }
                    if reads_preload_units(profile) {
                        // From 0 up to the first missing one (read from the hooks, static).
                        let units: Vec<_> = (0..).map_while(|i| o.raw(&format!("preloadUnits{i}"))).map(stem).filter(|u| !u.is_empty()).collect();
                        if !units.is_empty() {
                            preload_units.push((s.clone(), units));
                        }
                    }
                    if profile != Profile::Sta1Classic {
                        // The default is built from `name` as written (the lookup ignores case).
                        let authored = o.str("name").map_or_else(|| name.clone(), |n| n.trim().to_owned());
                        let sounds = RaceButtonSounds {
                            click: text("clicksound").unwrap_or_else(|| format!("{authored}_click.wav")),
                            rollover: text("rolloversound").unwrap_or_else(|| format!("{authored}_rollover.wav")),
                        };
                        button_sounds.push((name.clone(), sounds));
                    }
                    // Roots tests this multiplier for exactly zero, and nothing else; absent it is not zero (read from
                    // the executable, static). The other Armada II family games never read it.
                    if profile == Profile::Fo4 && o.f32("planetcrewaccumulationmodifier") == Some(0.0) {
                        alternative_biomatter.push(name.clone());
                        if s != name {
                            alternative_biomatter.push(s.clone());
                        }
                    }
                    // The event a producer of the race's team says when a build waits for officers: the Armada II
                    // family reads it from the race ODF; Armada I has no such key (read from the executable, static).
                    if profile != Profile::Sta1Classic
                        && let Some(event) = text("insufficientofficersevent")
                    {
                        officer_events.push((name.clone(), event.clone()));
                        if s != name {
                            officer_events.push((s.clone(), event));
                        }
                    }
                    races.push(RaceDef {
                        stem: s,
                        name,
                        display_key: if a1 {
                            text("displayname")
                        } else {
                            text("displaykey").or_else(|| if a1_menu { text("displayname") } else { None })
                        },
                        slot,
                        interface: interface_file("interfaceconfiguration", A2_DEFAULT_LAYOUT),
                        interface_sprites: interface_file("interfacesprites", A2_DEFAULT_SPRITES),
                        interface_sprites_override_global: o.bool("interfacespritesoverrideglobal").unwrap_or(false),
                        single_player_music: if a1 { None } else { text("singleplayermusic") },
                        multiplayer_music: if a1 { None } else { text("multiplayermusic") },
                        // `track0`, `track1`, ... while the key exists (the first missing index ends the list);
                        // empty entries are dropped. Not read at all where the engine has no reader.
                        music_tracks: if track_rule(profile) == TrackRule::Unread {
                            Vec::new()
                        } else {
                            (0..)
                                .map_while(|i| o.raw(&format!("track{i}")))
                                .map(|raw| raw.trim().trim_matches('"').trim().to_owned())
                                .filter(|s| !s.is_empty())
                                .collect()
                        },
                        standard_units: starting_units(&o, "standardunits", stock_slots),
                        minimal_units: starting_units(&o, "minimalunits", stock_slots),
                        super_units: if a1 { starting_units(&o, "superunits", true) } else { Vec::new() },
                        stock: std::array::from_fn(|slot| stock("normal", slot)),
                        lots_stock: std::array::from_fn(|slot| stock("lots", slot)),
                        normal_crew,
                        lots_crew,
                    });
                }
                Err(e) => warnings.push(Warning::new(format!("{s}.odf"), e.to_string())),
            }
        }
        if a1_menu {
            // A2FOExtensions config.rs::a2fo_rs_config_race: preserve a fully
            // valid explicit table. Otherwise keep all interfaces in declaration
            // order for the bridge, explicit picks and custom rosters. A mounted
            // original setup picks its own controls from this catalogue.
            let count = declared.unwrap_or(races.len() as i64);
            let mut occupied = std::collections::BTreeSet::new();
            let valid = races.iter().all(|r| r.slot.is_some_and(|s| s < count && occupied.insert(s)));
            if !valid {
                let mut next = 0;
                for (race, has_interface) in races.iter_mut().zip(interfaces) {
                    race.slot = has_interface.then(|| {
                        let slot = next;
                        next += 1;
                        slot
                    });
                }
            }
        }
        repair_rules.sort_by(|a, b| a.0.cmp(&b.0));
        repair_rules.dedup_by(|a, b| a.0 == b.0);
        trade_denied.sort();
        trade_denied.dedup();
        collect_latinum_denied.sort();
        collect_latinum_denied.dedup();
        xp_denied.sort();
        xp_denied.dedup();
        (Races { original_sides: None, races, crew: crew_rates, seat: seat_rules, repair: repair_rules, repair_names, boarding: boarding_rules, trade_denied, collect_latinum_denied, ctf_denied, colonize_denied, ctf_units, xp_denied, owner_suffixes, officer_text, log_labels, preload_units, button_sounds, officer_events, alternative_biomatter, gift_denied, mining: mining_rates, tracks: track_rule(profile), authoritative, authored_names, unit_names }, warnings)
    }

    pub fn from_defs(races: Vec<RaceDef>) -> Races {
        let authored_names = races.iter().map(|r| r.name.clone()).collect();
        let mut unit_names: Vec<(String, String)> = Vec::new();
        for r in &races {
            if !unit_names.iter().any(|(n, _)| *n == r.name) {
                unit_names.push((r.name.clone(), r.stem.clone()));
            }
        }
        Races { original_sides: None, authored_names, unit_names, races, crew: Vec::new(), seat: Vec::new(), repair: Vec::new(), repair_names: Vec::new(), boarding: Vec::new(), trade_denied: Vec::new(), collect_latinum_denied: Vec::new(), ctf_denied: Vec::new(), colonize_denied: Vec::new(), ctf_units: Vec::new(), xp_denied: Vec::new(), owner_suffixes: Vec::new(), officer_text: Vec::new(), log_labels: Vec::new(), preload_units: Vec::new(), button_sounds: Vec::new(), officer_events: Vec::new(), alternative_biomatter: Vec::new(), gift_denied: Vec::new(), mining: Vec::new(), tracks: TrackRule::InPlaceOfFile, authoritative: true }
    }

    /// The race whose `name` a unit's `race` value matches only when letter case is ignored, if
    /// none matches it exactly. The original engines (all five) compare the two case-sensitively
    /// and find no race for such a unit, and stock Armada II stops as soon as one is built
    /// (measured, #1763); STA64 folds case and plays it, so the loader warns.
    pub fn case_mismatch(&self, race: &str) -> Option<&str> {
        let race = race.trim();
        if race.is_empty() || self.authored_names.iter().any(|n| n == race) {
            return None;
        }
        self.authored_names.iter().find(|n| n.eq_ignore_ascii_case(race)).map(String::as_str)
    }

    /// The team colour table entry each race is drawn in in a scripted mission, by race `name` as written, in race
    /// order; empty in a profile without the rule. Armada II family: a race keeps the colour of the table entry
    /// whose lookup name equals its `name` exactly (letter case counts), the first entry when none does, and in a
    /// scripted mission an object of that race is drawn in it instead of its team's colour (read from the
    /// executable and the hooks, static). The table is the profile's ([`crate::team_palette::palette_names`]): the
    /// stock Armada II list, or the Fleet Operations hooks' list in FO 3.x, FO 4 and Roots. A unit finds its race
    /// by name, the first race of that name winning. Armada I is not read; STA64's own profile has no such rule.
    pub fn mission_colour_entries(&self, profile: Profile) -> Vec<(String, u32)> {
        let Some(names) = crate::team_palette::palette_names(profile) else {
            return Vec::new();
        };
        let mut entries: Vec<(String, u32)> = Vec::new();
        for authored in self.authored_names.iter().filter(|n| !n.is_empty()) {
            if entries.iter().any(|(k, _)| k == authored) {
                continue;
            }
            let entry = names.iter().position(|n| n == authored).unwrap_or(0);
            entries.push((authored.clone(), u32::try_from(entry).unwrap_or(0)));
        }
        entries
    }

    /// The race a unit's `race` value finds: the first race (in race order) whose `name` equals it
    /// exactly, letter case included, as every original engine looks it up (read from the
    /// executables, static). A value that matches only when case is ignored finds none (see
    /// [`Races::case_mismatch`]). Unlike [`Races::get`], an ODF stem never matches.
    pub fn of_unit_race(&self, race: &str) -> Option<&RaceDef> {
        let race = race.trim();
        let (_, stem) = self.unit_names.iter().find(|(n, _)| n == race)?;
        self.races.iter().find(|r| r.stem == *stem)
    }

    /// A Dominion War `requiredAlliedRace` value as the hook resolves it at
    /// load: the engine's race lookup, an exact case-sensitive compare with
    /// the race files' `name`, first match wins (executable, static). The race
    /// the engine numbers first means no requirement (`Ok(None)`: the hook
    /// tests only a race number above zero; hook, static); any other match is
    /// that race's key in lower case. A name that matches no race is `None`:
    /// the original stops at load, STA64 warns and drops the requirement.
    pub fn allied_race_requirement(&self, name: &str) -> Option<Option<String>> {
        match self.authored_names.iter().position(|n| n == name.trim())? {
            0 => Some(None),
            _ => Some(Some(name.trim().to_ascii_lowercase())),
        }
    }

    /// The crew keys of a race by its key (`unitedfederation`), any case.
    pub fn crew(&self, name: &str) -> Option<RaceCrew> {
        let n = name.trim().to_ascii_lowercase();
        self.crew.iter().find(|(k, _)| *k == n).map(|(_, c)| *c)
    }

    /// The [`SeatRaceRule`]s that are not the identity, in race order.
    pub fn seat_rules(&self) -> impl Iterator<Item = (&str, SeatRaceRule)> {
        self.seat.iter().map(|(k, r)| (k.as_str(), *r))
    }

    /// `(race name, ODF stem)` of the races that set repair values.
    pub fn repair_stems(&self) -> impl Iterator<Item = (&str, &str)> {
        self.repair_names.iter().map(|(n, s)| (n.as_str(), s.as_str()))
    }

    /// `miningRateModifier` per race key (CON-51), races that author one only.
    pub fn mining_rate_modifiers(&self) -> impl Iterator<Item = (&str, Fixed)> {
        self.mining.iter().map(|(k, v)| (k.as_str(), *v))
    }

    /// Authored repair metadata by race ODF stem, in canonical stem order.
    pub fn repair_rules(&self) -> impl Iterator<Item = (&str, RaceRepair)> {
        self.repair.iter().map(|(stem, repair)| (stem.as_str(), *repair))
    }

    /// The boarding keys of a race by its key (`unitedfederation`), any case:
    /// the ODF's own values with the engine defaults for absent keys, and
    /// all defaults for a race that sets none (SIM-46 P0; the sim does not read them yet).
    pub fn boarding(&self, name: &str) -> RaceBoarding {
        let n = name.trim().to_ascii_lowercase();
        self.boarding.iter().find(|(k, _)| *k == n).map(|(_, b)| b.clone()).unwrap_or_default()
    }

    /// Race keys whose ODF explicitly sets `canTrade = 0`; all other races trade.
    pub fn trade_denied_races(&self) -> impl Iterator<Item = &str> {
        self.trade_denied.iter().map(String::as_str)
    }

    /// Armada II and Fleet Operations races can opt out of the Collect Latinum game type.
    pub fn can_play_collect_latinum(&self, name: &str) -> bool {
        !self.collect_latinum_denied.iter().any(|race| race.eq_ignore_ascii_case(name))
    }

    /// The game modes that limit the playable races in the installed race data.
    pub fn can_play_objective(&self, name: &str, objective: &crate::MapObjective) -> bool {
        match objective {
            crate::MapObjective::ToTheDeath | crate::MapObjective::Assault { .. } => true,
            crate::MapObjective::CollectLatinum { .. } => self.can_play_collect_latinum(name),
            crate::MapObjective::CaptureTheFlag => !self.ctf_denied.iter().any(|race| race.eq_ignore_ascii_case(name)),
            crate::MapObjective::ColonizePlanets | crate::MapObjective::DefendPlanet => !self.colonize_denied.iter().any(|race| race.eq_ignore_ascii_case(name)),
        }
    }

    /// The officer text keys the race ODF authors, by race key (any case).
    pub fn officer_text(&self, name: &str) -> Option<&RaceOfficerText> {
        let n = name.trim().to_ascii_lowercase();
        self.officer_text.iter().find(|(k, _)| *k == n).map(|(_, t)| t)
    }

    /// The Admiral's Log label keys the race ODF authors, by race key (any case).
    pub fn log_labels(&self, name: &str) -> Option<&RaceLogLabels> {
        let n = name.trim().to_ascii_lowercase();
        self.log_labels.iter().find(|(k, _)| *k == n).map(|(_, t)| t)
    }

    /// The race's in-game button sounds by race key (any case); `None` in Armada I and for an unknown race.
    pub fn button_sounds(&self, name: &str) -> Option<&RaceButtonSounds> {
        let n = name.trim().to_ascii_lowercase();
        self.button_sounds.iter().find(|(k, _)| *k == n).map(|(_, t)| t)
    }

    pub(crate) fn preload_table(&self) -> Vec<(String, Vec<String>)> {
        // By stem, then by key: a key finds the race that [`Self::get`] finds.
        let of = |race: &RaceDef| self.preload_units.iter().find(|(s, _)| *s == race.stem).map(|(_, u)| u.clone());
        let stems = self.races.iter().map(|r| &r.stem);
        let names = self.races.iter().map(|r| &r.name);
        stems.chain(names).filter_map(|n| Some((n.clone(), of(self.get(n)?)?))).collect()
    }

    pub(crate) fn log_label_table(&self) -> &[(String, RaceLogLabels)] {
        &self.log_labels
    }

    /// Every race's `insufficientOfficersEvent`, by race key and by ODF stem, for the content database.
    pub(crate) fn officer_event_table(&self) -> &[(String, String)] {
        &self.officer_events
    }

    /// The races, by key and by ODF stem, whose `planetCrewAccumulationModifier` is zero in Roots: a player of one
    /// reads the biomatter resource under its other name (`ContentDb::race_alternative_biomatter`).
    pub(crate) fn alternative_biomatter(&self) -> &[String] {
        &self.alternative_biomatter
    }

    /// Every race's authored officer text keys, for the content database.
    pub(crate) fn officer_texts(&self) -> &[(String, RaceOfficerText)] {
        &self.officer_text
    }

    /// Authored metadata only. Legacy games use the normal loadout for Capture the Flag.
    pub fn ctf_units(&self, name: &str) -> Option<&[String]> {
        let race = self.get_playable(name).or_else(|| self.get(name))?;
        self.ctf_units.iter().find(|(stem, _)| *stem == race.stem).map(|(_, units)| units.as_slice())
    }

    pub(crate) fn gift_denied(&self) -> &[(String, u8)] { &self.gift_denied }

    pub(crate) fn xp_denied_races(&self) -> &[String] {
        &self.xp_denied
    }

    /// One row per race key, in race order: of the races sharing a key, the playable one, else the
    /// first (the race a lookup by name finds).
    pub(crate) fn script_values(&self) -> Vec<RaceScriptValues> {
        let mut out: Vec<RaceScriptValues> = Vec::new();
        for first in &self.races {
            if out.iter().any(|r| r.name == first.name) {
                continue;
            }
            let race = self.races.iter().find(|r| r.name == first.name && r.slot.is_some_and(|s| s >= 0)).unwrap_or(first);
            let number = self.races.iter().position(|r| std::ptr::eq(r, race)).unwrap_or_default() as i64;
            out.push(RaceScriptValues {
                name: race.name.clone(),
                number,
                display_key: race.display_key.clone(),
                slot: race.slot,
                boarding_strength: self.boarding(&race.name).boarding_strength,
                repair_strength: self.repair.iter().find(|(stem, _)| *stem == race.stem).and_then(|(_, r)| r.strength),
            });
        }
        out
    }

    /// The races that set any boarding key, by lower-case key, in race order.
    pub fn boarding_rules(&self) -> impl Iterator<Item = (&str, &RaceBoarding)> {
        self.boarding.iter().map(|(k, b)| (k.as_str(), b))
    }

    /// Every race's crew keys, in race order.
    pub fn crew_rates(&self) -> impl Iterator<Item = (&str, RaceCrew)> {
        self.crew.iter().map(|(k, c)| (k.as_str(), *c))
    }

    pub fn is_empty(&self) -> bool {
        self.races.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &RaceDef> {
        self.races.iter()
    }

    /// A race by its ODF stem (`federation`) or key (`unitedfederation`), any case.
    pub fn get(&self, name: &str) -> Option<&RaceDef> {
        let n = name.trim().to_ascii_lowercase();
        // The ODF's stem first (`observer` and `federation` share the key `federation`),
        // then the playable race of that key, then any.
        self.races
            .iter()
            .find(|r| r.stem == n)
            .or_else(|| self.races.iter().find(|r| r.name == n && r.slot.is_some_and(|slot| slot >= 0)))
            .or_else(|| self.races.iter().find(|r| r.name == n))
    }

    /// Profile-aware music selection. Legacy multiplayer does not borrow the mission file (#1793).
    pub fn playlist(&self, def: &RaceDef, multiplayer: bool) -> Vec<String> {
        if self.tracks == TrackRule::InPlaceOfFile {
            // Native keeps its fallback. Stock Armada I only loads numbered tracks.
            return def.playlist(multiplayer);
        }
        let file = if multiplayer {
            def.multiplayer_music.clone()
        } else {
            def.music_file(false)
        };
        match self.tracks {
            TrackRule::AfterFile => file.into_iter().chain(def.music_tracks.iter().cloned()).collect(),
            _ => file.into_iter().collect(),
        }
    }

    /// The tracks the Fleet Operations 4 engines draw the menu music from, unshuffled: every race of the
    /// race list in its order, unplayable ones included, with both of its music files and then its
    /// numbered tracks. A track named more than once stays in more than once, and both files count after
    /// a match as well (measured; for Roots the return from a match is inferred from the same code).
    pub fn menu_pool(&self) -> Vec<String> {
        self.races
            .iter()
            .flat_map(|r| r.single_player_music.iter().chain(&r.multiplayer_music).chain(&r.music_tracks))
            .cloned()
            .collect()
    }

    fn slotted(&self) -> Vec<&RaceDef> {
        self.races.iter().filter(|r| r.slot.is_some_and(|slot| slot >= 0)).collect()
    }

    /// All slotted races, including compatibility aliases used by maps.
    pub fn playable(&self) -> Vec<&RaceDef> {
        let mut v = self.slotted();
        v.sort_by_key(|r| (r.slot, &r.stem));
        v
    }

    fn setup_choices(&self, profile: Profile) -> Vec<&RaceDef> {
        if profile == Profile::Sta1Classic && let Some(sides) = &self.original_sides {
            return sides.rows.map(|i| &self.races[i]).into();
        }
        if !profile.is_armada2() {
            return self.playable();
        }
        // The picker gives a slot to the first declaration in races.odf (#2378).
        // Stable sort before deduplication. A stem or caption is not a tiebreaker.
        let mut v = self.slotted();
        v.sort_by_key(|r| r.slot);
        v.dedup_by_key(|r| r.slot);
        v
    }

    /// A playable unit race key, in setup order. Unlike `get`, an unrelated
    /// ODF stem cannot shadow a key emitted by the player race picker.
    pub fn get_playable(&self, key: &str) -> Option<&RaceDef> {
        let key = key.trim();
        self.playable().into_iter().find(|race| race.name.eq_ignore_ascii_case(key))
    }

    /// What a seat of `race` (a unit race key) starts with.
    pub fn loadout(&self, db: &ContentDb, race: &str) -> Loadout {
        self.loadout_with_mode(db, race, StartingResources::Normal)
    }

    /// What a seat starts with under the selected resource mode.
    pub fn loadout_with_mode(&self, db: &ContentDb, race: &str, mode: StartingResources) -> Loadout {
        self.loadout_with_units(db, race, mode, StartingUnits::Standard)
    }

    /// Resolve only the selected race list. The Armada I lobby and map
    /// supply their own stock independently of the race's resource mode.
    pub fn loadout_with_units(&self, db: &ContentDb, race: &str, mode: StartingResources, units: StartingUnits) -> Loadout {
        if let Some(r) = self.get_playable(race).or_else(|| self.get(race)) {
            let units = if db.profile() == Profile::Sta1Classic { units } else { StartingUnits::Standard };
            let units = r.start_units(units).1.iter().filter_map(|s| {
                db.key(s).filter(|&k| db.unit(k).is_some())
            }).collect();
            let (mut stock, mut crew) = match mode.counted(db.profile()) {
                StartingResources::Normal => (r.stock, r.normal_crew),
                StartingResources::Lots => (r.lots_stock, r.lots_crew),
                // Ours: a maximum the header leaves out keeps the race's "lots" amount.
                StartingResources::Unlimited => {
                    let caps = db.rules().team_caps();
                    let mut stock = r.lots_stock;
                    for (slot, amount) in stock.iter_mut().enumerate() {
                        *amount = caps.of_slot(slot).unwrap_or(*amount);
                    }
                    (stock, db.rules().crew().and_then(|c| c.max_crew).or(r.lots_crew))
                }
            };
            // Armada II family: a race without the key starts at zero of that resource, crew
            // included; skirmish never falls back to the header (read from the executables,
            // static, and no hook changes it). A mission takes the map's team
            // table, else the header's start, and never comes here (`sta_mission::start_stock`).
            if db.profile().is_armada2() {
                crew = crew.or(Some(0));
            }
            // A race that authors no start for the mode (Armada I's race ODFs
            // have no `normal*` keys) takes the header's: `cfgStartingDilithium`
            // and `cfgStartingCrew`, the same for every race and both modes.
            if stock == [0; RESOURCES] && crew.is_none() {
                let header = db.rules().legacy_start();
                if let Some(d) = header.dilithium {
                    stock[crate::resources::DILITHIUM] = d;
                }
                crew = header.crew;
            }
            return Loadout {
                units,
                stock: stock.map(|n| Fixed::from_int(n.clamp(0, 1_000_000_000) as i32)),
                crew: crew.map(|n| Fixed::from_int(n.clamp(0, 1_000_000_000) as i32)),
                source: format!("race {}", r.stem),
            };
        }
        default_loadout(db, race)
    }
}

/// Whether a seat of `race` owning `key` can build something at once: it has a
/// build list and, with a tech tree, at least one entry of it is available.
pub fn can_build(db: &ContentDb, key: ContentKey, race: &str) -> bool {
    let Some(u) = db.unit(key).filter(|u| !u.build.list.is_empty()) else {
        return false;
    };
    match db.tech_tree() {
        Some(tree) => {
            let own = crate::Owned::new(race).with(&u.odf, 1);
            tree.build_options(db, &u.odf, &own, false)
                .iter()
                .any(|o| o.availability.is_available())
        }
        None => true,
    }
}

/// The race's basic construction ship: of its `constructionrig`s, those the
/// tech tree (when the content has one) lets build something from the start,
/// the one with the shortest build list, by ODF name. Fleet Operations 4.0's
/// `fconst` is not in its tree; its Mediterranean class is the one that builds
/// the outposts.
pub fn basic_builder(db: &ContentDb, race: &str) -> Option<ContentKey> {
    let race = race.trim().to_ascii_lowercase();
    db.units()
        .filter(|u| {
            u.race.eq_ignore_ascii_case(&race)
                && u.class.0 == "constructionrig"
                && can_build(db, u.key, &race)
        })
        .min_by(|a, b| (a.build.list.len(), &a.odf).cmp(&(b.build.list.len(), &b.odf)))
        .map(|u| u.key)
}

/// The fallback start of `race`: its first shipyard (else starbase) that builds
/// something, and its first miner (else mobile builder), by ODF name, with
/// [`DEFAULT_STOCK`]. Empty when the race has neither.
pub fn default_loadout(db: &ContentDb, race: &str) -> Loadout {
    let race = race.trim().to_ascii_lowercase();
    let mut of_race: Vec<&crate::UnitDef> = db
        .units()
        .filter(|u| u.race.to_ascii_lowercase() == race)
        .collect();
    of_race.sort_by(|a, b| a.odf.cmp(&b.odf));
    let mut units = Vec::new();
    let builds = |u: &&&crate::UnitDef| !u.build.list.is_empty();
    let mobile = |u: &&&crate::UnitDef| u.movement.max_speed > Fixed::ZERO;
    for class in ["shipyard", "starbase"] {
        if let Some(u) = of_race
            .iter()
            .filter(builds)
            .find(|u| u.class.0 == class && !mobile(u))
        {
            units.push(u.key);
            break;
        }
    }
    let miner = of_race
        .iter()
        .find(|u| u.mines() && mobile(u))
        .or_else(|| of_race.iter().filter(builds).find(|u| mobile(u)));
    if let Some(u) = miner {
        units.push(u.key);
    }
    Loadout {
        units,
        stock: DEFAULT_STOCK.map(Fixed::from_int),
        crew: None,
        source: "default".into(),
    }
}

/// The named choices offered in setup order. The original Armada I controls
/// and modern slot lists are independent of start-unit availability.
/// Only a bare database without a race catalogue may infer races from its units.
pub fn skirmish_races(races: &Races, db: &ContentDb) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in races.setup_choices(db.profile()) {
        if !out.contains(&r.name) {
            out.push(r.name.clone());
        }
    }
    if !races.authoritative {
        let mut all: Vec<String> = db
            .units()
            .map(|u| u.race.to_ascii_lowercase())
            .filter(|r| !r.is_empty())
            .collect();
        all.sort();
        all.dedup();
        out = all
            .into_iter()
            .filter(|r| !races.loadout(db, r).units.is_empty())
            .collect();
    }
    out
}

/// The race a player's forces belong to: the `race` key that most of `unit_races` share
/// (empty values are ignored; a tie goes to the one seen first).
///
/// A start loadout is not all of one race: Roots' `standardUnits` begin with the shared
/// helper units `all_ai_pod` (race `borg`) and `all_start` (race `species8472`) for every
/// race, so "the race of the first unit" names Borg for a Federation player. What the player
/// chose is what its units mostly are, and that is read from their ODFs.
pub fn dominant_race<'a>(unit_races: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for r in unit_races.into_iter().filter(|r| !r.trim().is_empty()) {
        match counts.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(r)) {
            Some((_, n)) => *n += 1,
            None => counts.push((r, 1)),
        }
    }
    let mut best: Option<(&str, usize)> = None;
    for (r, n) in counts {
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((r, n));
        }
    }
    best.map(|(r, _)| r)
}

#[cfg(test)]
#[path = "race/eligibility_tests.rs"]
mod eligibility_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn loader(
        files: &[(&str, &str)],
    ) -> impl FnMut(&str, usize) -> Option<String> {
        let map: HashMap<String, String> = files
            .iter()
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect();
        move |n, v| {
            if v == 0 {
                map.get(n.to_ascii_lowercase().trim_end_matches(".odf"))
                    .cloned()
            } else {
                None
            }
        }
    }

    const FILES: &[(&str, &str)] = &[
        (
            "races",
            "numberofraces = 3\nrace0 = \"norace.odf\"\nrace1 = \"federation.odf\"\nrace2 = \"klingon.odf\"\n",
        ),
        ("norace", "name = \"norace\"\n"),
        (
            "federation",
            "name = \"unitedfederation\"\ninstantactionslot = 2\ninterfaceconfiguration = \"gui_federation.cfg\"\nmultiplayermusic = \"Federation.mp3\"\n\
             minimalunits1 = \"fx_miner.odf\"\nstandardunits1 = \"fx_yard.odf\"\nstandardunits2 = \"fx_effects.odf\"\nstandardunits3 = \"fx_station.odf\"\n\
             normaldilithium = 4000\nnormallatinum = 2000\nnormalmetal = 0\nnormalbiomatter = 500\n",
        ),
        ("klingon", "name = \"klingon\"\ninstantactionslot = 3\n"),
    ];

    /// #1763: a unit's `race` matching a race name only when case is ignored is found, so the
    /// loader can warn; an exact match, an unknown name and a blank one are not.
    #[test]
    fn a_race_value_differing_only_in_case_is_reported() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "numberofraces = 1\nrace0 = \"stars.odf\"\n"),
            ("stars", "name = \"starfarers\"\n"),
        ]));
        assert_eq!(races.case_mismatch("Starfarers"), Some("starfarers"));
        assert_eq!(races.case_mismatch(" STARFARERS "), Some("starfarers"));
        assert_eq!(races.case_mismatch("starfarers"), None);
        assert_eq!(races.case_mismatch("hivefolk"), None);
        assert_eq!(races.case_mismatch(""), None);
    }

    fn races() -> Races {
        let (r, w) = Races::load_with(&mut loader(FILES));
        assert!(w.is_empty(), "{w:?}");
        r
    }

    #[test]
    fn stock_race_lists_require_a_count_and_respect_inherited_bounds() {
        let list = |profile, header: &str| {
            let (races, warnings) = Races::load_with_profile(profile, &mut loader(&[
                ("races", header),
                ("base", "numberOfRaces=1\nrace0=sun\nrace1=rain"),
                ("sun", "name=sun"),
                ("rain", "name=rain"),
            ]));
            assert!(warnings.is_empty(), "{profile:?} {warnings:?}");
            races.iter().map(|r| r.name.clone()).collect::<Vec<_>>()
        };
        for profile in Profile::ALL {
            let implicit = list(profile, "race0=sun");
            // #1793: the Fleet Operations engines run the stock loader too; Native alone infers.
            if profile != Profile::Native {
                assert!(implicit.is_empty(), "{profile:?}");
            } else {
                assert_eq!(implicit, ["sun"], "{profile:?}");
            }
            assert!(list(profile, "numberOfRaces=0\nrace0=sun").is_empty());
            assert_eq!(list(profile, "#include \"base.odf\"\n"), ["sun"], "{profile:?}");
        }
    }

    #[test]
    fn compat_start_defaults_are_per_field_and_keep_authored_zero() {
        let (races, warnings) = Races::load_internal(Profile::Fo4, true, Some([21, 31, 41]), &mut loader(&[
            ("races", "numberOfRaces=1\nrace0=child"),
            ("base", "name=fx\ninterfaceConfiguration=layout.cfg\nnormalCrew=0\nnormalLatinum=9"),
            ("child", "#include \"base.odf\"\nlotsDilithium=7\nlotsBiomatter=3"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        let race = races.get("child").unwrap();
        assert_eq!(race.stock, [31, 9, 41, 0]);
        assert_eq!(race.lots_stock, [7, 0, 62, 3]);
        assert_eq!([race.normal_crew, race.lots_crew], [Some(0), Some(32)]);
    }
    #[test]
    fn race_defaults_distinguish_absent_from_explicit_and_inherited_values() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces=3\nrace0=bare\nrace1=child\nrace2=blank"),
            ("bare", "name=bare"),
            ("base", "interfaceConfiguration=frame.cfg\ninterfaceSprites=art.spr\ncrewAccumulationRate=0"),
            ("child", "#include \"base.odf\"\nname=child"),
            ("blank", "name=blank\ninterfaceConfiguration=\"\"\ninterfaceSprites=\"\"\ncrewAccumulationRate=7"),
        ];
        for profile in Profile::ALL {
            let (races, warnings) = Races::load_with_profile(profile, &mut loader(FILES));
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            let bare = races.get("bare").unwrap();
            assert_eq!(bare.interface.as_deref(), profile.is_armada2().then_some(A2_DEFAULT_LAYOUT));
            assert_eq!(bare.interface_sprites.as_deref(), profile.is_armada2().then_some(A2_DEFAULT_SPRITES));
            assert_eq!(races.crew("bare").map(|r| r.accumulation_rate),
                (profile != Profile::Native).then_some(Fixed::from_int(3)));
            let child = races.get("child").unwrap();
            assert_eq!(child.interface.as_deref(), Some("frame.cfg"));
            assert_eq!(child.interface_sprites.as_deref(), Some("art.spr"));
            assert_eq!(races.crew("child").unwrap().accumulation_rate, Fixed::ZERO);
            let blank = races.get("blank").unwrap();
            assert_eq!((blank.interface.as_ref(), blank.interface_sprites.as_ref()), (None, None));
            assert_eq!(races.crew("blank").unwrap().accumulation_rate, Fixed::from_int(7));
        }
    }

    #[test]
    fn a1_stock_ignores_modern_race_keys_while_compat_keeps_them() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces=2\nrace0=first\nrace1=second"),
            ("first", "name=dawn\ninterfaceConfiguration=f.cfg\ninstantActionSlot=1\ndisplayName=Sun\ndisplayKey=Day\nmaxOfficerMultiplier=2\ncanPlayCaptureTheFlag=0\ncanPlayColonizePlanets=0\ncanPlayCollectLatinum=0"),
            ("second", "name=dusk\ninstantActionSlot=0"),
        ];
        for profile in [Profile::Sta1Classic, Profile::Fo4, Profile::Native] {
            let (races, warnings) = Races::load_with_policy(profile, true, &mut loader(FILES));
            assert!(warnings.is_empty(), "{warnings:?}");
            let stock = profile == Profile::Sta1Classic;
            let race = races.get("dawn").unwrap();
            assert_eq!(race.display_key.as_deref(), Some(if stock { "Sun" } else { "Day" }));
            assert_eq!(race.slot, Some(if stock { 0 } else { 1 }));
            assert_eq!(races.get("dusk").unwrap().slot, (!stock).then_some(0));
            assert_eq!(races.seat_rules().count(), usize::from(!stock));
            for objective in [crate::MapObjective::CaptureTheFlag, crate::MapObjective::ColonizePlanets] {
                assert_eq!(races.can_play_objective("dawn", &objective), stock);
            }
        }
    }

    #[test]
    fn interface_sprite_table_is_authored_and_inherited_independently() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=child\nrace1=blank\nrace2=absent"),
            ("base", "name=fx\ninterfaceConfiguration=layout.cfg\ninterfaceSprites=authored.spr"),
            ("child", "#include \"base.odf\"\ninstantActionSlot=0"),
            ("blank", "name=blank\ninterfaceSprites=\" \""),
            ("absent", "name=absent\ninterfaceConfiguration=gui_wrong.cfg"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        let child = races.get("child").unwrap();
        assert_eq!(child.interface.as_deref(), Some("layout.cfg"));
        assert_eq!(child.interface_sprites.as_deref(), Some("authored.spr"));
        assert_eq!(races.get("blank").unwrap().interface_sprites, None);
        assert_eq!(races.get("absent").unwrap().interface_sprites, None);
    }

    #[test]
    fn interface_sprites_override_global_is_off_unless_set_and_inherited() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=child\nrace1=off\nrace2=absent"),
            ("base", "name=fx\ninterfaceSprites=authored.spr\ninterfaceSpritesOverrideGlobal=1"),
            ("child", "#include \"base.odf\"\ninstantActionSlot=0"),
            ("off", "name=off\ninterfaceSprites=authored.spr\ninterfaceSpritesOverrideGlobal=0"),
            ("absent", "name=absent\ninterfaceSprites=authored.spr"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(races.get("child").unwrap().interface_sprites_override_global);
        assert!(!races.get("off").unwrap().interface_sprites_override_global);
        assert!(!races.get("absent").unwrap().interface_sprites_override_global);
    }

    /// #2230: the Armada II family reads `clickSound` / `rolloverSound` (inherited like any key), and
    /// builds the default from the race's `name` as written; Armada I has no such keys.
    #[test]
    fn button_sounds_come_from_the_race_odf_with_a_name_based_default() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces=3\nrace0=own\nrace1=plain\nrace2=child"),
            ("own", "name=Invented\nclickSound=own_press.wav\nrolloverSound=own_enter.ogg"),
            ("plain", "name = \"Plainfolk\""),
            ("child", "#include \"own.odf\"\nname=kid"),
        ];
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let (races, warnings) = Races::load_with_profile(profile, &mut loader(FILES));
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            let own = races.button_sounds("INVENTED").unwrap();
            assert_eq!((own.click.as_str(), own.rollover.as_str()), ("own_press.wav", "own_enter.ogg"), "{profile:?}");
            let plain = races.button_sounds("plainfolk").unwrap();
            assert_eq!((plain.click.as_str(), plain.rollover.as_str()), ("Plainfolk_click.wav", "Plainfolk_rollover.wav"), "{profile:?}");
            let kid = races.button_sounds("kid").unwrap();
            assert_eq!((kid.click.as_str(), kid.rollover.as_str()), ("own_press.wav", "own_enter.ogg"), "{profile:?}: inherited keys");
            assert_eq!(races.button_sounds("nobody"), None);
        }
        let (a1, _) = Races::load_with_profile(Profile::Sta1Classic, &mut loader(FILES));
        assert_eq!(a1.button_sounds("plainfolk"), None, "Armada I reads no button sound keys");
    }

    #[test]
    fn display_key_preserves_authored_case_literal_and_inheritance() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=child\nrace1=literal\nrace2=blank\nrace3=absent"),
            ("parent", "name=internal_fed\ndisplayKey=GUI_RD_FEDERATION"),
            ("child", "#include \"parent.odf\"\ninstantActionSlot=0"),
            ("literal", "name=internal_borg\ndisplayKey=\"Borg Collective\"\ninstantActionSlot=1"),
            ("blank", "name=blank\ndisplayKey=\" \""),
            ("absent", "name=absent"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(races.get("child").unwrap().display_key.as_deref(), Some("GUI_RD_FEDERATION"));
        assert_eq!(races.get("literal").unwrap().display_key.as_deref(), Some("Borg Collective"));
        assert_eq!(races.get("blank").unwrap().display_key, None);
        assert_eq!(races.get("absent").unwrap().display_key, None);
        assert_eq!(races.playable().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["internal_fed", "internal_borg"]);
    }

    #[test]
    fn a1_display_name_is_a_caption_fallback_without_changing_race_ids() {
        let (races, warnings) = Races::load_with_policy(Profile::Fo4, true, &mut loader(&[
            ("races", "numberOfRaces=3\nrace0=fed\nrace1=borg\nrace2=blank"),
            ("fed", "name=federation\ndisplayName=\"Federation\"\ninterfaceConfiguration=gui_fed.cfg"),
            ("borg", "name=borg\ndisplayName=\"Borg Collective\"\ndisplayKey=GUI_RD_BORG\ninterfaceConfiguration=gui_bor.cfg"),
            ("blank", "name=blank\ndisplayName=\" \"\ninterfaceConfiguration=gui_blank.cfg"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(races.playable().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["federation", "borg", "blank"]);
        assert_eq!(races.get_playable("federation").unwrap().display_key.as_deref(), Some("Federation"));
        assert_eq!(races.get_playable("borg").unwrap().display_key.as_deref(), Some("GUI_RD_BORG"));
        assert_eq!(races.get_playable("blank").unwrap().display_key, None);
        let (modern, _) = Races::load_with_profile(Profile::Fo4, &mut loader(&[
            ("races", "numberOfRaces=1\nrace0=fed"),
            ("fed", "name=federation\ndisplayName=\"Federation\"\ninstantActionSlot=0"),
        ]));
        assert_eq!(modern.get_playable("federation").unwrap().display_key, None);
    }

    /// `affectedByPsionicInsanity` (default 1) is read in the Armada II family; Armada I has no
    /// such key and keeps the default.
    #[test]
    fn psionic_insanity_race_flag_is_read_in_the_armada2_family_only() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces = 2\nrace0 = \"a.odf\"\nrace1 = \"b.odf\"\n"),
            ("a", "name = \"alpha\"\naffectedByPsionicInsanity = 0\n"),
            ("b", "name = \"beta\"\naffectedByPsionicInsanity = 1\n"),
        ];
        for profile in Profile::ALL {
            let (races, _) = Races::load_with_profile(profile, &mut loader(FILES));
            let read = profile != Profile::Sta1Classic;
            assert_eq!(races.boarding("alpha").affected_by_psionic_insanity, !read, "{profile:?}");
            assert!(races.boarding("beta").affected_by_psionic_insanity, "{profile:?}");
        }
    }

    #[test]
    fn an_a1_compatibility_mod_gets_the_armada_i_menu_on_its_own_profile() {
        const A1_TABLE: &[(&str, &str)] = &[
            ("races", "numberOfRaces = 3\nrace0 = \"borg.odf\"\nrace1 = \"fed.odf\"\nrace2 = \"norace.odf\"\n"),
            ("borg", "name = \"borg\"\ninterfaceConfiguration = \"gui_bor.cfg\"\n"),
            ("fed", "name = \"federation\"\ninterfaceConfiguration = \"gui_fed.cfg\"\n"),
            ("norace", "name = \"norace\"\n"),
        ];
        let (r, w) = Races::load_with_policy(Profile::Fo4, true, &mut loader(A1_TABLE));
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(r.playable().iter().map(|r| r.stem.as_str()).collect::<Vec<_>>(), ["borg", "fed"]);
        let (r, _) = Races::load_with_profile(Profile::Fo4, &mut loader(A1_TABLE));
        assert!(r.playable().is_empty(), "without the module, Roots rules: no slots, no races");
    }

    #[test]
    fn a_mission_track_alone_is_not_a_multiplayer_track_in_the_armada_two_family() {
        let files: &[(&str, &str)] = &[
            ("races", "numberOfRaces=2\nrace0=alpha\nrace1=beta"),
            ("alpha", "name=alpha\nsinglePlayerMusic=solo.wav\ntrack0=extra.wav"),
            ("beta", "name=beta\nsinglePlayerMusic=solo.wav\nmultiPlayerMusic=\"\""),
        ];
        for profile in Profile::ALL {
            let (races, _) = Races::load_with_profile(profile, &mut loader(files));
            let play = |name| races.playlist(races.get(name).unwrap(), true);
            match profile {
                Profile::Sta2Classic | Profile::Fo3 => assert!(play("alpha").is_empty()),
                Profile::FleetOps4 | Profile::Fo4 | Profile::Sta1Classic => assert_eq!(play("alpha"), ["extra.wav"]),
                Profile::Native => assert_eq!(play("alpha"), ["solo.wav"]),
            }
            assert_eq!(play("beta").is_empty(), profile != Profile::Native, "{profile:?}");
        }
    }

    #[test]
    fn the_menu_pool_takes_every_race_in_list_order_and_keeps_repeats() {
        let files: &[(&str, &str)] = &[
            ("races", "numberOfRaces=3\nrace0=late\nrace1=watcher\nrace2=early"),
            ("late", "name=qa\ninstantActionSlot=5\nsinglePlayerMusic=\"solo.ogg\"\nmultiPlayerMusic=\"group.ogg\"\ntrack0=\"t0.ogg\"\ntrack1=\"t1.ogg\""),
            ("watcher", "name=qb\nsinglePlayerMusic=\"\"\ntrack0=\"solo.ogg\"\ntrack1=\"w1.ogg\""),
            ("early", "name=qc\ninstantActionSlot=0\nmultiPlayerMusic=\"last.ogg\""),
        ];
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            let (races, _) = Races::load_with_profile(profile, &mut loader(files));
            assert_eq!(races.menu_pool(), ["solo.ogg", "group.ogg", "t0.ogg", "t1.ogg", "solo.ogg", "w1.ogg", "last.ogg"], "{profile:?}");
        }
        assert!(Races::default().menu_pool().is_empty());
    }

    #[test]
    fn reads_races_and_start_keys() {
        let r = races();
        assert_eq!(r.iter().count(), 3);
        let f = r.get("UnitedFederation").unwrap();
        assert_eq!((f.stem.as_str(), f.slot), ("federation", Some(2)));
        assert_eq!(r.get("federation"), Some(f));
        assert_eq!(f.interface.as_deref(), Some("gui_federation.cfg"));
        assert_eq!(f.interface_sprites, None);
        assert_eq!(f.multiplayer_music.as_deref(), Some("Federation.mp3"));
        assert_eq!(f.standard_units, ["fx_yard", "fx_effects", "fx_station"]);
        assert_eq!(f.minimal_units, ["fx_miner"]);
        assert_eq!(f.stock, [4000, 2000, 0, 500]);
        assert_eq!(r.get("norace").unwrap().slot, None);
        let slots: Vec<_> = r.playable().iter().map(|r| r.stem.as_str()).collect();
        assert_eq!(slots, ["federation", "klingon"]);
    }

    #[test]
    fn music_playlist_is_the_single_file_else_the_track_list() {
        // Armada I race ODFs list `track0..`; Armada II ones name one file per mode, and a
        // race with both kinds of keys (stock Species 8472) keeps its Armada II file.
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=a1\nrace1=a2\nrace2=none\nrace3=both\nrace4=gap"),
            ("a1", "name=fx\ninstantActionSlot=0\ntrack0=\"m300.wav\"\ntrack1=\"m115.wav\"\ntrack2=\"m100.wav\""),
            ("a2", "name=fy\ninstantActionSlot=1\nsinglePlayerMusic=\"sp.wav\"\nmultiPlayerMusic=\"mp.wav\""),
            ("none", "name=fz\ninstantActionSlot=2"),
            ("both", "name=fw\ninstantActionSlot=3\nmultiPlayerMusic=\"mp.wav\"\nsinglePlayerMusic=\"\"\ntrack0=\"t0.wav\"\ntrack1=\"t1.wav\""),
            ("gap", "name=fv\ninstantActionSlot=4\ntrack0=\"a.wav\"\ntrack2=\"c.wav\"\ntrack3=\"\""),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(races.get("a1").unwrap().playlist(false), ["m300.wav", "m115.wav", "m100.wav"]);
        assert_eq!(races.get("a1").unwrap().playlist(true), ["m300.wav", "m115.wav", "m100.wav"]);
        assert_eq!(races.get("a2").unwrap().playlist(false), ["sp.wav"]);
        assert_eq!(races.get("a2").unwrap().playlist(true), ["mp.wav"]);
        assert!(races.get("none").unwrap().playlist(false).is_empty());
        assert_eq!(races.get("both").unwrap().playlist(false), ["mp.wav"]);
        assert_eq!(races.get("both").unwrap().playlist(true), ["mp.wav"]);
        assert_eq!(races.get("gap").unwrap().playlist(false), ["a.wav"], "the first missing index ends the list");
    }

    /// #1790: stock Armada II and Fleet Operations 3.x never read `track#`; the Fleet Operations 4 engines play the
    /// mode's file and then every track; Armada I plays the list in place of a file. The list ends at the first
    /// missing index everywhere it is read.
    #[test]
    fn the_track_list_follows_each_engine() {
        let files: &[(&str, &str)] = &[
            ("races", "numberOfRaces=3\nrace0=both\nrace1=list\nrace2=gap"),
            ("both", "name=qa\ninstantActionSlot=0\nsinglePlayerMusic=\"solo.wav\"\nmultiPlayerMusic=\"group.wav\"\ntrack0=\"t0.wav\"\ntrack1=\"t1.wav\""),
            ("list", "name=qb\ninstantActionSlot=1\ntrack0=\"t0.wav\"\ntrack1=\"\"\ntrack2=\"t2.wav\""),
            ("gap", "name=qc\ninstantActionSlot=2\ntrack1=\"t1.wav\""),
        ];
        for profile in Profile::ALL {
            let (races, warnings) = Races::load_with_profile(profile, &mut loader(files));
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            let play = |stem: &str, mp: bool| races.playlist(races.get(stem).unwrap(), mp);
            let (both_sp, both_mp, list, gap) = (play("both", false), play("both", true), play("list", false), play("gap", false));
            match profile {
                Profile::Sta2Classic | Profile::Fo3 => {
                    assert_eq!((both_sp, both_mp), (vec!["solo.wav".to_owned()], vec!["group.wav".to_owned()]), "{profile:?}");
                    assert!(list.is_empty() && gap.is_empty(), "{profile:?}: no reader");
                }
                Profile::FleetOps4 | Profile::Fo4 => {
                    assert_eq!(both_sp, ["solo.wav", "t0.wav", "t1.wav"], "{profile:?}");
                    assert_eq!(both_mp, ["group.wav", "t0.wav", "t1.wav"], "{profile:?}");
                    assert_eq!(list, ["t0.wav", "t2.wav"], "{profile:?}: an empty entry is skipped, not a stop");
                    assert!(gap.is_empty(), "{profile:?}: no index 0");
                }
                Profile::Sta1Classic => {
                    assert_eq!(both_sp, ["t0.wav", "t1.wav"]);
                    assert_eq!(both_mp, both_sp);
                    assert_eq!(list, ["t0.wav", "t2.wav"]);
                    assert!(gap.is_empty());
                }
                Profile::Native => {
                    assert_eq!((both_sp, both_mp), (vec!["solo.wav".to_owned()], vec!["group.wav".to_owned()]), "{profile:?}");
                    assert_eq!(list, ["t0.wav", "t2.wav"], "{profile:?}");
                    assert!(gap.is_empty(), "{profile:?}: no index 0");
                }
            }
        }
    }

    #[test]
    fn loadout_uses_only_resolved_authored_standard_units() {
        // This checks authored list handling, not missing FO lifecycle parity.
        let db = crate::fake::db();
        let mut def = races().get("federation").cloned().unwrap();
        def.name = "fx".into();
        def.standard_units = vec![
            "fx_station".into(), "fx_effects".into(), "fx_yard".into(),
            "fx_station".into(), "fx_beam".into(),
        ];
        let r = Races::from_defs(vec![def]);
        let l = r.loadout(&db, "fx");
        let names: Vec<_> = l.units.iter().map(|&k| db.name(k).unwrap()).collect();
        assert_eq!(names, ["fx_station", "fx_yard", "fx_station"]);
        assert_eq!(l.source, "race federation");
        assert_eq!(l.stock[0], Fixed::from_int(4000));
    }

    #[test]
    fn known_empty_and_stub_starts_do_not_infer_units() {
        // Authored correctness does not supply missing FO lifecycle parity.
        let base = crate::fake::db();
        let mut stub = crate::UnitDef::new("fx_outposts", "shipyard");
        stub.race = "fx".into();
        stub.raw = std::sync::Arc::new(
            sta_odf::resolve("fx_outposts", &mut |_| {
                Some("originalclass = \"fx_yard\"\n".into())
            })
            .unwrap(),
        );
        let mut b = crate::ContentDb::builder()
            .profile(base.profile())
            .features(base.features().clone());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            b = b.unit(u.clone());
        }
        let db = b.unit(stub).build().unwrap();
        let mut def = races().get("federation").cloned().unwrap();
        def.name = "fx".into();
        def.standard_units = vec!["fx_outposts".into()];
        def.minimal_units.clear();
        let l = Races::from_defs(vec![def.clone()]).loadout(&db, "fx");
        let names: Vec<_> = l.units.iter().map(|&k| db.name(k).unwrap()).collect();
        assert_eq!(names, ["fx_outposts"]);
        def.standard_units.clear();
        def.minimal_units = vec!["fx_yard".into()];
        let empty = Races::from_defs(vec![def.clone()]).loadout(&db, "fx");
        assert!(empty.units.is_empty());
        assert_eq!(empty.source, "race federation");
        def.standard_units = vec!["missing".into()];
        let missing = Races::from_defs(vec![def]).loadout(&db, "fx");
        assert!(missing.units.is_empty());
        assert_eq!(missing.source, "race federation");
    }

    #[test]
    fn stock_start_slots_keep_gaps_and_duplicates_but_stop_after_nine() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces=1\nrace0=sample"),
            ("sample", "name=sample\nstandardUnits0=zero\nstandardUnits1=base\nstandardUnits4=yard\nstandardUnits9=base\nstandardUnits10=extra\nminimalUnits1=probe\nminimalUnits9=tug\nminimalUnits10=extra\nsuperUnits0=zero\nsuperUnits1=tug\nsuperUnits4=scout\nsuperUnits9=tug\nsuperUnits10=extra"),
        ];
        // #1793: the Fleet Operations engines query the same nine slots.
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let (races, _) = Races::load_with_profile(profile, &mut loader(FILES));
            let race = races.get("sample").unwrap();
            assert_eq!(race.standard_units, ["base", "yard", "base"], "{profile:?}");
            assert_eq!(race.minimal_units, ["probe", "tug"], "{profile:?}");
            if profile == Profile::Sta1Classic {
                assert_eq!(race.super_units, ["tug", "scout", "tug"]);
            } else {
                assert!(race.super_units.is_empty(), "{profile:?}");
            }
        }
        for profile in [Profile::Native, Profile::Sta2Classic] {
            let compat = profile == Profile::Sta2Classic;
            let (races, _) = Races::load_with_policy(profile, compat, &mut loader(FILES));
            let race = races.get("sample").unwrap();
            assert_eq!(race.standard_units, ["base", "yard", "base", "extra"]);
            assert_eq!(race.minimal_units, ["probe", "tug", "extra"]);
        }
    }

    #[test]
    fn stock_start_slots_keep_the_engines_lookup_policy_and_digest_only_the_resolved_force() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces=1\nrace0=sample"),
            ("sample", "name=sample\nstandardUnits10=first\nstandardUnits1=second"),
        ];
        let (a1, _) = Races::load_with_profile(Profile::Sta1Classic, &mut loader(FILES));
        assert_eq!(a1.get("sample").unwrap().standard_units, ["first"]);
        let (a2, _) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(FILES));
        assert_eq!(a2.get("sample").unwrap().standard_units, ["second"]);
        let hash = |races: &Races| {
            let (rules, _) = crate::Rules::load(&sta_vfs::Vfs::default(), races, Profile::Sta2Classic).unwrap();
            crate::fake::db().with_rules(rules).hash()
        };
        let (without_extra, _) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(&[
            ("races", "numberOfRaces=1\nrace0=sample"),
            ("sample", "name=sample\nstandardUnits1=second"),
        ]));
        let (with_ninth, _) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(&[
            ("races", "numberOfRaces=1\nrace0=sample"),
            ("sample", "name=sample\nstandardUnits1=second\nstandardUnits9=other"),
        ]));
        assert_eq!(hash(&a2), hash(&without_extra));
        assert_ne!(hash(&a2), hash(&with_ninth));
    }

    #[test]
    fn numbered_start_keys_keep_gaps_high_indexes_and_repeated_values() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=fx"),
            ("fx", "name=fx\ninstantActionSlot=0\nstandardUnits0=fx_miner\nstandardUnits1=fx_station\nstandardUnits3=fx_yard\nstandardUnits40=fx_station"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(races.get("fx").unwrap().standard_units, ["fx_station", "fx_yard", "fx_station"]);
        let db = crate::fake::db();
        let names: Vec<_> = races.loadout(&db, "fx").units.iter().map(|&k| db.name(k).unwrap()).collect();
        assert_eq!(names, ["fx_station", "fx_yard", "fx_station"]);
    }

    #[test]
    fn a_race_without_data_gets_the_documented_default() {
        let db = crate::fake::db();
        let l = Races::default().loadout(&db, "fx");
        let names: Vec<_> = l.units.iter().map(|&k| db.name(k).unwrap()).collect();
        assert_eq!(names, ["fx_yard", "fx_miner"]);
        assert_eq!(l.source, "default");
        assert_eq!(l.stock, DEFAULT_STOCK.map(Fixed::from_int));
        assert_eq!(l.crew, None);
        let lots = Races::default().loadout_with_mode(&db, "fx", StartingResources::Lots);
        assert_eq!(lots.stock, l.stock);
        assert_eq!(lots.crew, None);
        assert!(Races::default().loadout(&db, "nobody").units.is_empty());
    }

    #[test]
    fn resolved_modes_keep_authored_stock_crew_and_exact_units() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=child"),
            ("base", "name=fx\ninstantActionSlot=0\nstandardUnits1=fx_station\nstandardUnits2=fx_yard\nstandardUnits3=fx_station\nnormalDilithium=11\nnormalLatinum=12\nnormalMetal=13\nnormalBiomatter=14\nlotsDilithium=21\nlotsLatinum=22\nlotsMetal=23\nlotsBiomatter=24\nnormalCrew=0\nlotsCrew=31"),
            ("child", "#include \"base.odf\"\nnormalLatinum=17\nlotsMetal=27\nlotsCrew=37"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        let race = races.get("child").unwrap();
        assert_eq!(race.stock, [11, 17, 13, 14]);
        assert_eq!(race.lots_stock, [21, 22, 27, 24]);
        assert_eq!(race.normal_crew, Some(0));
        assert_eq!(race.lots_crew, Some(37));
        let db = crate::fake::db();
        let normal = races.loadout(&db, "fx");
        let lots = races.loadout_with_mode(&db, "fx", StartingResources::Lots);
        let names = |l: &Loadout| l.units.iter().map(|&k| db.name(k).unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(names(&normal), ["fx_station", "fx_yard", "fx_station"]);
        assert_eq!(names(&lots), names(&normal));
        assert_eq!(normal.stock, [11, 17, 13, 14].map(Fixed::from_int));
        assert_eq!(lots.stock, [21, 22, 27, 24].map(Fixed::from_int));
        assert_eq!(normal.crew, Some(Fixed::ZERO));
        assert_eq!(lots.crew, Some(Fixed::from_int(37)));
    }

    #[test]
    fn the_officer_shortage_event_is_kept_as_authored_outside_armada_one() {
        let files = [
            ("races", "numberOfRaces=2\nrace0=alpha_odf\nrace1=plain"),
            ("alpha_odf", "name=Alpha\ninstantActionSlot=0\ninsufficientOfficersEvent = \"MadeUpShortOfOfficers\""),
            ("plain", "name=plain\ninstantActionSlot=1"),
        ];
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let (races, warnings) = Races::load_with_profile(profile, &mut loader(&files));
            let rows = races.officer_event_table();
            assert!(rows.contains(&("alpha".into(), "MadeUpShortOfOfficers".into())), "{profile:?}: {rows:?} {warnings:?}");
            assert!(rows.contains(&("alpha_odf".into(), "MadeUpShortOfOfficers".into())), "{profile:?}: by stem too");
            assert!(!rows.iter().any(|(k, _)| k == "plain"), "{profile:?}");
            let db = crate::fake::db().with_race_officer_events(rows.to_vec());
            assert_eq!(db.race_officer_event("ALPHA"), Some("MadeUpShortOfOfficers"), "exact case kept");
            assert_eq!(db.race_officer_event("plain"), None);
        }
        let (races, _) = Races::load_with_profile(Profile::Sta1Classic, &mut loader(&files));
        assert!(races.officer_event_table().is_empty(), "Armada I has no such key");
    }

    /// Roots: a `planetCrewAccumulationModifier` of zero, and only that, picks the biomatter resource's other name;
    /// no other game reads it that way.
    #[test]
    fn a_zero_planet_crew_modifier_names_the_biomatter_resource_differently_in_roots_only() {
        let files = [
            ("races", "numberOfRaces=3\nrace0=alpha_odf\nrace1=plain\nrace2=one"),
            ("alpha_odf", "name=Alpha\ninstantActionSlot=0\nplanetCrewAccumulationModifier = 0"),
            ("plain", "name=plain\ninstantActionSlot=1"),
            ("one", "name=one\ninstantActionSlot=2\nplanetCrewAccumulationModifier = 1"),
        ];
        for profile in Profile::ALL {
            let (races, _) = Races::load_with_profile(profile, &mut loader(&files));
            let db = crate::fake::db().with_alternative_biomatter(races.alternative_biomatter().to_vec());
            for (race, alternative) in [("ALPHA", true), ("alpha_odf", true), ("plain", false), ("one", false)] {
                assert_eq!(db.race_alternative_biomatter(race), alternative && profile == Profile::Fo4, "{profile:?} {race}");
            }
        }
    }

    /// Only a race that starts with biomatter and with neither dilithium nor metal has living hulls.
    #[test]
    fn a_race_that_starts_with_biomatter_alone_has_living_hulls() {
        let files = [
            ("races", "numberOfRaces=4\nrace0=grown\nrace1=supplied\nrace2=metal\nrace3=silent"),
            ("grown", "name=Grown_Ones\ninstantActionSlot=0\nnormalBiomatter=900\nnormalLatinum=5"),
            ("supplied", "name=supplied\ninstantActionSlot=1\nnormalBiomatter=900\nnormalMetal=40"),
            ("metal", "name=metal\ninstantActionSlot=2\nnormalDilithium=40"),
            ("silent", "name=silent\ninstantActionSlot=3"),
        ];
        let (races, _) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(&files));
        let living: Vec<&str> = races.iter().filter(|r| r.living_hulls()).map(|r| r.name.as_str()).collect();
        assert_eq!(living, ["grown_ones"]);
        let db = crate::fake::db().with_living_hulls(vec!["grown_ones".into()]);
        assert!(db.living_hulls("Grown_Ones ") && !db.living_hulls("metal"));
    }

    /// B12: a race keeps the table entry named exactly like it (case counts), else the first entry; the table is
    /// the profile's (stock list or the hooks' list), the first race of a name wins, and Armada I and STA64's
    /// own profile have no such rule. Race names here are taken from the tables' constants or invented.
    #[test]
    fn a_race_is_drawn_in_the_table_entry_named_like_it_in_its_profile() {
        use crate::team_palette::{ARMADA_TWO_PALETTE_NAMES, FLEET_OPS_PALETTE_NAMES, FLEET_OPS_PALETTE_READ};
        let fo = &FLEET_OPS_PALETTE_NAMES[..FLEET_OPS_PALETTE_READ];
        let both = *ARMADA_TWO_PALETTE_NAMES.iter().skip(1).find(|n| fo.contains(n)).expect("a name both tables have");
        let stock_only = *ARMADA_TWO_PALETTE_NAMES.iter().skip(1).find(|n| !fo.contains(n)).expect("a stock-only name");
        let shouted = both.to_ascii_uppercase();
        let files = [
            ("races", "numberOfRaces=3\nrace0=one\nrace1=two\nrace2=three".to_owned()),
            ("one", format!("name={both}\ninstantActionSlot=1")),
            ("two", format!("name={stock_only}\ninstantActionSlot=2")),
            ("three", "name=hivefolk\ninstantActionSlot=3".to_owned()),
        ];
        let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let pos = |names: &[&str], name: &str| u32::try_from(names.iter().position(|n| *n == name).unwrap()).unwrap();
        let (races, _) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(&files));
        assert_eq!(races.mission_colour_entries(Profile::Sta2Classic), [
            (both.to_owned(), pos(&ARMADA_TWO_PALETTE_NAMES, both)),
            (stock_only.to_owned(), pos(&ARMADA_TWO_PALETTE_NAMES, stock_only)),
            ("hivefolk".to_owned(), 0),
        ], "an unknown name takes the first entry");
        // Letter case counts in the table lookup and in a unit's race: a name in other letters is a race of its
        // own (the first entry), and the first race of an exact name is the one a unit finds.
        let case_files = [
            ("races", "numberOfRaces=3\nrace0=four\nrace1=one\nrace2=five".to_owned()),
            ("four", format!("name={shouted}")),
            ("one", format!("name={both}")),
            ("five", format!("name={both}")),
        ];
        let case_files: Vec<(&str, &str)> = case_files.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let (races, _) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(&case_files));
        assert_eq!(races.mission_colour_entries(Profile::Sta2Classic), [
            (shouted.clone(), 0),
            (both.to_owned(), pos(&ARMADA_TWO_PALETTE_NAMES, both)),
        ]);
        let text = format!("{} = 1 1 1\n", ARMADA_TWO_PALETTE_NAMES[0]);
        let palette = crate::TeamPalette::from_entries(&crate::team_palette::parse(&text), Profile::Sta2Classic, None);
        let db = crate::fake::db().with_team_palette(palette)
            .with_race_colour_entries(races.mission_colour_entries(Profile::Sta2Classic));
        assert!(db.mission_race_colour(both).is_some());
        assert!(db.mission_race_colour(&shouted).is_some());
        let other_case = format!("{}{}", both[..1].to_ascii_uppercase(), &both[1..]);
        assert!(other_case != shouted && other_case != both);
        assert_eq!(db.mission_race_colour(&other_case), None, "a race value in other letters finds no race: team colour");
        let (races, _) = Races::load_with_profile(Profile::Fo4, &mut loader(&files));
        let rows = races.mission_colour_entries(Profile::Fo4);
        assert_eq!(rows[0], (both.to_owned(), pos(fo, both)), "the hooks' list, its own positions");
        assert_eq!(rows[1], (stock_only.to_owned(), 0), "a stock name the hooks' list lacks falls to the first entry");
        for profile in [Profile::Sta1Classic, Profile::Native] {
            let (races, _) = Races::load_with_profile(profile, &mut loader(&files));
            assert!(races.mission_colour_entries(profile).is_empty(), "{profile:?} has no such rule");
        }
    }

    /// A unit's `race` finds the first race whose `name` equals it exactly; an ODF stem never matches and letter
    /// case counts. Names invented.
    #[test]
    fn a_unit_race_finds_its_race_by_name_not_by_stem() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=alpha\nrace1=beta\nrace2=gamma"),
            ("alpha", "name=beta\ninstantActionSlot=1"),
            ("beta", "name=Delta\ninstantActionSlot=2"),
            ("gamma", "name=beta"),
        ]));
        assert_eq!(races.get("beta").unwrap().stem, "beta", "the stem lookup finds the file named so");
        assert_eq!(races.of_unit_race("beta").unwrap().stem, "alpha", "a unit finds the first race named so");
        assert_eq!(races.of_unit_race(" beta ").unwrap().stem, "alpha");
        assert_eq!(races.of_unit_race("Delta").unwrap().stem, "beta");
        assert_eq!(races.of_unit_race("delta"), None, "letter case counts");
        assert_eq!(races.of_unit_race("gamma"), None, "a stem is not a name");
        let fixed = Races::from_defs(races.iter().cloned().collect());
        assert_eq!(fixed.of_unit_race("delta").unwrap().stem, "beta", "built from definitions: their keys");
    }

    #[test]
    fn script_values_give_each_race_key_once_with_its_raw_values() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=alpha\nrace1=plain\nrace2=watcher"),
            ("alpha", "name=Alpha\ninstantActionSlot=1\ndisplayKey=MADE_UP_ALPHA\nboardingStrength=1.5\nrepairStrength=2.5"),
            ("plain", "name=plain\ninstantActionSlot=0"),
            ("watcher", "name=Alpha"),
        ]));
        let rows = races.script_values();
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["alpha", "plain"]);
        assert_eq!(rows[0].display_key.as_deref(), Some("MADE_UP_ALPHA"));
        assert_eq!((rows[0].slot, rows[0].boarding_strength, rows[0].repair_strength), (Some(1), Fixed::from_f64(1.5), Some(Fixed::from_f64(2.5))));
        assert_eq!((rows[1].slot, rows[1].boarding_strength, rows[1].repair_strength), (Some(0), Fixed::ONE, None));
        assert_eq!((rows[0].number, rows[1].number), (0, 1), "each race's place in the race list");
        // The playable record of a shared key gives the number: here the second one.
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=watcher\nrace1=alpha"),
            ("alpha", "name=Alpha\ninstantActionSlot=0"),
            ("watcher", "name=Alpha"),
        ]));
        assert_eq!(races.script_values()[0].number, 1);
        let db = crate::fake::db().with_race_script_values(rows.clone());
        assert_eq!(db.race_script_values("ALPHA"), Some(&rows[0]));
        assert_eq!(db.race_script_values("nosuchrace"), None);
        // Presentation and script lookups only: the content digest does not see them.
        assert_eq!(db.digest(), crate::fake::db().digest());
    }

    #[test]
    fn the_preload_list_runs_from_zero_to_the_first_gap_in_the_fleet_operations_games() {
        let files = [
            ("races", "numberOfRaces=3\nrace0=old\nrace1=alpha_odf\nrace2=plain"),
            ("old", "name=Alpha\npreloadUnits0=\"wrong\""),
            ("alpha_odf", "name=Alpha\ninstantActionSlot=0\npreloadUnits0=\"Rig.odf\"\npreloadUnits1=\"yard\"\npreloadUnits3=\"late\""),
            ("plain", "name=plain\ninstantActionSlot=1"),
        ];
        for profile in Profile::ALL {
            let (races, _) = Races::load_with_profile(profile, &mut loader(&files));
            let db = crate::fake::db().with_race_preload_units(races.preload_table());
            let read = !matches!(profile, Profile::Sta1Classic | Profile::Sta2Classic | Profile::Native);
            let want: &[&str] = if read { &["rig", "yard"] } else { &[] };
            assert_eq!(db.race_preload_units("ALPHA"), want, "{profile:?}: the playable race of the key");
            assert_eq!(db.race_preload_units("alpha_odf"), want, "{profile:?}");
            assert!(db.race_preload_units("plain").is_empty() && db.race_preload_units("nobody").is_empty());
        }
    }

    #[test]
    fn the_log_label_keys_are_kept_as_authored_per_race() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=alpha\nrace1=plain"),
            ("alpha", "name=Alpha\ninstantActionSlot=0\ncreationLabel=MADE_UP_NEW\nrecycledLabel=MADE_UP_GONE"),
            ("plain", "name=plain\ninstantActionSlot=1"),
        ]));
        let alpha = races.log_labels("ALPHA").unwrap();
        assert_eq!((alpha.creation.as_deref(), alpha.recycled.as_deref()), (Some("MADE_UP_NEW"), Some("MADE_UP_GONE")));
        assert_eq!(races.log_labels("plain"), None);
        let db = crate::fake::db().with_race_log_labels(vec![("alpha".into(), alpha.clone())]);
        assert_eq!(db.race_log_labels("Alpha"), Some(alpha));
    }

    #[test]
    fn a_race_with_no_authored_start_takes_the_headers_in_both_modes() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=bare\nrace1=own"),
            ("bare", "name=bare\ninstantActionSlot=0"),
            ("own", "name=own\ninstantActionSlot=1\nnormalDilithium=11\nlotsDilithium=21"),
        ]));
        let (rules, _) = crate::Rules::from_header("int cfgStartingDilithium = 3500;\nint cfgStartingCrew = 4000;\n");
        let db = crate::fake::db().with_rules(rules);
        for mode in [StartingResources::Normal, StartingResources::Lots] {
            let l = races.loadout_with_mode(&db, "bare", mode);
            assert_eq!(l.stock, [3500, 0, 0, 0].map(Fixed::from_int));
            assert_eq!(l.crew, Some(Fixed::from_int(4000)));
        }
        // A race that authors a start keeps it; the header does not add to it.
        let own = races.loadout_with_mode(&db, "own", StartingResources::Normal);
        assert_eq!((own.stock, own.crew), ([11, 0, 0, 0].map(Fixed::from_int), None));
        // No header keys: nothing is invented.
        let plain = races.loadout(&crate::fake::db(), "bare");
        assert_eq!((plain.stock, plain.crew), ([Fixed::ZERO; 4], None));
    }

    /// Armada II family: a race without a start key starts at zero of that resource, crew
    /// included, and skirmish never takes the header's start (read from the executables, static).
    #[test]
    fn an_armada_two_family_race_without_start_keys_starts_at_zero() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=bare\nrace1=own"),
            ("bare", "name=bare\ninstantActionSlot=0"),
            ("own", "name=own\ninstantActionSlot=1\nnormalDilithium=11\nlotsCrew=17"),
        ]));
        let (rules, _) = crate::Rules::from_header("int cfgStartingDilithium = 3500;\nint cfgStartingCrew = 4000;\n");
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let db = ContentDb::builder().profile(profile).build().unwrap().with_rules(rules.clone());
            for mode in [StartingResources::Normal, StartingResources::Lots] {
                let l = races.loadout_with_mode(&db, "bare", mode);
                assert_eq!((l.stock, l.crew), ([Fixed::ZERO; 4], Some(Fixed::ZERO)), "{profile:?} {mode:?}");
            }
            let own = races.loadout_with_mode(&db, "own", StartingResources::Normal);
            assert_eq!((own.stock, own.crew), ([11, 0, 0, 0].map(Fixed::from_int), Some(Fixed::ZERO)), "{profile:?}");
            let own = races.loadout_with_mode(&db, "own", StartingResources::Lots);
            assert_eq!((own.stock, own.crew), ([Fixed::ZERO; 4], Some(Fixed::from_int(17))), "{profile:?}");
        }
    }

    #[test]
    fn the_third_level_starts_at_the_team_maxima_in_the_armada_two_family() {
        let (races, _) = Races::load_with(&mut loader(&[
            ("races", "race0=own"),
            ("own", "name=own\ninstantActionSlot=0\nnormalDilithium=11\nlotsDilithium=21\nlotsMetal=22\nlotsCrew=23"),
        ]));
        let header = "int MAX_DILITHIUM = 901;\nint MAX_LATINUM = 902;\nint MAX_BIOMATTER = 904;\nint MAX_CREW = 905;\n";
        let (rules, _) = crate::Rules::from_header(header);
        use crate::Profile;
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = ContentDb::builder().profile(profile).build().unwrap().with_rules(rules.clone());
            let l = races.loadout_with_mode(&db, "own", StartingResources::Unlimited);
            // The header names no metal maximum: the race's larger amount stays.
            assert_eq!((l.stock, l.crew), ([901, 902, 22, 904].map(Fixed::from_int), Some(Fixed::from_int(905))), "{profile:?}");
            let mut mode = StartingResources::Normal;
            let steps: Vec<_> = (0..3).map(|_| { mode = mode.next(profile); mode }).collect();
            assert_eq!(steps, [StartingResources::Lots, StartingResources::Unlimited, StartingResources::Normal]);
        }
        // Where the setup has two levels a third counts as the first.
        assert_eq!(StartingResources::Lots.next(Profile::Native), StartingResources::Normal);
        let db = ContentDb::builder().profile(Profile::Native).build().unwrap().with_rules(rules);
        assert_eq!(races.loadout_with_mode(&db, "own", StartingResources::Unlimited).stock[0], Fixed::from_int(11));
    }

    #[test]
    fn officer_text_keys_are_kept_as_authored_per_race() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=alpha\nrace1=beta\nrace2=plain"),
            ("alpha", "name=Alphan\nofficerRes=\"K_RES\"\nofficerTooltip=\"K_TIP\"\nofficerVerboseTooltip=\"K_VTIP\""),
            ("beta", "name=beta\nofficerName=K_NAME\nofficerOperate=K_OP\nofficerRes=K_BRES"),
            ("plain", "name=plain"),
        ]));
        assert!(warnings.is_empty(), "{warnings:?}");
        let alpha = races.officer_text("ALPHAN").unwrap();
        assert_eq!(
            (alpha.res.as_deref(), alpha.tooltip.as_deref(), alpha.verbose_tooltip.as_deref(), alpha.name.as_deref()),
            (Some("K_RES"), Some("K_TIP"), Some("K_VTIP"), None)
        );
        let beta = races.officer_text("beta").unwrap();
        assert_eq!((beta.name.as_deref(), beta.operate.as_deref(), beta.res.as_deref()), (Some("K_NAME"), Some("K_OP"), Some("K_BRES")));
        assert_eq!(races.officer_text("plain"), None);
    }

    #[test]
    fn missing_and_invalid_crew_remain_absent() {
        let (races, warnings) = Races::load_with(&mut loader(&[
            ("races", "race0=missing\nrace1=invalid"),
            ("missing", "name=missing\ninstantActionSlot=0"),
            ("invalid", "name=invalid\ninstantActionSlot=1\nnormalCrew=-1\nlotsCrew=word"),
        ]));
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings.iter().any(|w| w.message.contains("normalcrew")));
        assert!(warnings.iter().any(|w| w.message.contains("lotscrew")));
        for race in races.iter() {
            assert_eq!(race.normal_crew, None);
            assert_eq!(race.lots_crew, None);
        }
        let db = crate::fake::db();
        assert_eq!(races.loadout(&db, "missing").crew, None);
        assert_eq!(races.loadout_with_mode(&db, "invalid", StartingResources::Lots).crew, None);
    }

    #[test]
    fn seat_rules_are_read_and_the_borg_latinum_rule_is_derived_unless_authored() {
        let files: &[(&str, &str)] = &[
            ("races", "numberOfRaces=5\nrace0=fed\nrace1=spec\nrace2=borg\nrace3=freeborg\nrace4=paid"),
            ("fed", "name=federation"),
            ("spec", "name=species8472\nmaxOfficerMultiplier=0.24f"),
            ("borg", "name=borg"),
            ("freeborg", "name=freeborg"),
            ("paid", "name=borg\nlatinumCostModifier=1"),
        ];
        let (races, warnings) = Races::load_with_profile(Profile::Sta2Classic, &mut loader(files));
        assert!(warnings.is_empty(), "{warnings:?}");
        let rules: Vec<_> = races.seat_rules().collect();
        // Only non-identity rules are kept: the default race, the freeborg (a different name) and
        // the authored `latinumCostModifier = 1` carry none.
        assert_eq!(
            rules,
            vec![
                ("species8472", SeatRaceRule { officer_multiplier: Fixed::from_f64(0.24f32 as f64), ..SeatRaceRule::default() }),
                ("borg", SeatRaceRule { latinum_scale: Fixed::ZERO, ..SeatRaceRule::default() }),
            ]
        );
        // Only stock Armada II has the name test: Armada I has no latinum, the Fleet Operations
        // hooks remove or replace it, and STA64's own profile keeps only the authored key.
        let (stock, _) = Races::load_with_profile(Profile::Sta1Classic, &mut loader(files));
        assert_eq!(stock.seat_rules().count(), 0);
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            let (races, _) = Races::load_with_profile(profile, &mut loader(files));
            assert_eq!(races.seat_rules().map(|(name, _)| name).collect::<Vec<_>>(), ["species8472"], "{profile:?}");
        }
    }

    #[test]
    fn uses_flags_free_a_resource_under_the_evolution_and_roots_hooks_only() {
        let files: &[(&str, &str)] = &[
            ("races", "numberOfRaces=4\nrace0=plain
race1=frugal
race2=spelled
race3=machine"),
            ("plain", "name=plain
usesLatinum=1"),
            ("frugal", "name=frugal
usesDilithium=0
usesBiomatter=false"),
            ("spelled", "name=spelled
USESMETAL=0
latinumCostModifier=0.5"),
            ("machine", "name=machine
usesCrew=0"),
        ];
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            let (races, warnings) = Races::load_with_profile(profile, &mut loader(files));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(
                races.seat_rules().collect::<Vec<_>>(),
                vec![
                    ("frugal", SeatRaceRule { unused: [true, false, false, true], ..SeatRaceRule::default() }),
                    ("spelled", SeatRaceRule { latinum_scale: Fixed::from_f64(0.5), unused: [false, false, true, false], ..SeatRaceRule::default() }),
                    ("machine", SeatRaceRule { crew_free: true, ..SeatRaceRule::default() }),
                ],
                "{profile:?}"
            );
        }
        // No other engine has the flags.
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Native] {
            let (races, _) = Races::load_with_profile(profile, &mut loader(files));
            assert!(races.seat_rules().all(|(_, rule)| rule.unused == [false; 4] && !rule.crew_free), "{profile:?}");
        }
    }

    /// Gift keys per hook: the Dominion War hook reads its own spellings for the second and fourth
    /// slot and leaves the first off unless a race turns it on; Evolution and Roots read the stock
    /// names with every slot on. The classic profiles read none (invented race names).
    #[test]
    fn gift_keys_follow_each_hook_spelling_and_default() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces = 3\nrace0 = \"a.odf\"\nrace1 = \"b.odf\"\nrace2 = \"c.odf\"\n"),
            ("a", "name = \"alpha\"\nallowGiveLatinum = 0\nallowGiveBiomatter = 0\n"),
            ("b", "name = \"beta\"\nallowGiveTritan = 0\nallowGiveSupply = 0\nallowGiveDilithium = 1\n"),
            ("c", "name = \"gamma\"\n"),
        ];
        let mask = |profile, race: &str| {
            let (races, _) = Races::load_with_profile(profile, &mut loader(FILES));
            races.gift_denied().iter().find(|(name, _)| name == race).map_or(0, |&(_, mask)| mask)
        };
        assert_eq!([mask(Profile::Fo3, "alpha"), mask(Profile::Fo3, "beta"), mask(Profile::Fo3, "gamma")], [0b0_0001, 0b0_1010, 0b0_0001]);
        for profile in [Profile::FleetOps4, Profile::Fo4] {
            assert_eq!([mask(profile, "alpha"), mask(profile, "beta"), mask(profile, "gamma")], [0b0_1010, 0, 0], "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
            assert_eq!([mask(profile, "alpha"), mask(profile, "beta"), mask(profile, "gamma")], [0, 0, 0], "{profile:?}");
        }
    }

    /// Sweep M2: Armada I's engine has no reader for the race mining factor, so its races author none; every other
    /// profile keeps it (invented race name).
    #[test]
    fn armada_one_ignores_the_race_mining_factor() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces = 1\nrace0 = \"a.odf\"\n"),
            ("a", "name = \"alpha\"\nminingRateModifier = 2\n"),
        ];
        for profile in Profile::ALL {
            let (races, _) = Races::load_with_profile(profile, &mut loader(FILES));
            let factor = races.mining_rate_modifiers().map(|(_, v)| v).next();
            let expected = (profile != Profile::Sta1Classic).then_some(Fixed::from_int(2));
            assert_eq!(factor, expected, "{profile:?}");
        }
    }

    /// Bench batch 5: only Armada I keeps the race's planet crew modifier, so the rules of every
    /// other profile carry none and their content digest has no planet-modifier entry (invented
    /// race name and value).
    #[test]
    fn only_armada_one_keeps_the_planet_crew_modifier() {
        const FILES: &[(&str, &str)] = &[
            ("races", "numberOfRaces = 1\nrace0 = \"a.odf\"\n"),
            ("a", "name = \"alpha\"\nplanetCrewAccumulationModifier = 1.4\n"),
        ];
        for profile in Profile::ALL {
            let (races, _) = Races::load_with_profile(profile, &mut loader(FILES));
            let a1 = profile == Profile::Sta1Classic;
            let modifier = races.crew_rates().find_map(|(_, c)| c.planet_modifier);
            assert_eq!(modifier, a1.then(|| Fixed::from_f64(f64::from(1.4f32))), "{profile:?}");
            let (rules, _) = crate::Rules::load(&sta_vfs::Vfs::default(), &races, profile).unwrap();
            assert_eq!(rules.planet_crew_modifier("alpha"), modifier, "{profile:?}");
            let entry = rules.digest_entries().iter().any(|e| e.key == "crew:planet-modifier");
            assert_eq!(entry, a1, "{profile:?}");
        }
    }
}
