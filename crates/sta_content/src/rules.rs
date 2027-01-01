//! The typed rules of `RTS_CFG.h` (D9): officer limits, the path planner,
//! the keys Classic Enhanced changes, and each race's starting forces. No
//! raw header value reaches the simulation; every value here is an
//! entry of the content digest ([`Rules::digest_entries`], D10), except
//! [`TransporterRules`] (SIM-46 P0), which the sim does not read yet.

use crate::digest::{Canon, DigestEntry, quoted};
use crate::{RaceBoarding, RaceRepair, Races, SeatRaceRule, UnitDef, Warning};
use sta_assets::cfg_h::CfgH;
use sta_core::Fixed;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfficerLimit {
    /// Native label-map key; cosmetic, excluded from the rules hash.
    pub key: String,
    pub value: i32,
}

/// Armada I dogfight steering values read by the native stationary-target
/// pursuit path. An unsupported angle expression uses the executable fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1DogfightRules {
    pub pursuit_angle: Fixed,
    pub anchor_radius: Fixed,
}

impl A1DogfightRules {
    const KEYS: [&'static str; 2] = ["ANCHOR_PURSUIT_POINT_ANGLE", "ANCHOR_RADIUS"];

    fn pursuit_angle(cfg: &CfgH) -> Option<f32> {
        let raw = cfg.raw(Self::KEYS[0])?.trim();
        if let Some(value) = cfg.f32(Self::KEYS[0]) {
            return Some(value);
        }
        // The stock header spells this as `(3.14159/6)`. CfgH's float reader
        // deliberately accepts literals only, so support this local form
        // without broadening the shared header expression parser.
        let expression = raw.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(raw);
        let (numerator, denominator) = expression.split_once('/')?;
        let value = numerator.trim().parse::<f32>().ok()? / denominator.trim().parse::<f32>().ok()?;
        (value.is_finite()).then_some(value)
    }
}

/// The Armada II family's attack-pattern values from `RTS_CFG.h` (read by every Armada II
/// engine, read from the executable, static): the circle's radius multiplier
/// (`cfgDOGFIGHT_RADIUS_MODIFIER`) and the angle the circle's aim point runs ahead of the craft
/// (`ANCHOR_PURSUIT_POINT_ANGLE`, the same entry Armada I reads). `None`: the header has no valid
/// value and the executable's own initial value applies ([`Rules::dogfight_radius_modifier`],
/// [`Rules::pattern_pursuit_angle`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct A2DogfightRules {
    pub radius_modifier: Option<Fixed>,
    pub pursuit_angle: Option<Fixed>,
}

impl Default for A1DogfightRules {
    fn default() -> Self {
        A1DogfightRules {
            pursuit_angle: Fixed::from_f64(std::f64::consts::FRAC_PI_6),
            anchor_radius: Fixed::from_int(4),
        }
    }
}

/// Armada I's combat area heights: craft fly midway between the two, and a wormhole gate hangs
/// below the floor (read from the executable, static, and measured). A header without a key
/// keeps the executable's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1CombatArea {
    pub floor: Fixed,
    pub ceiling: Fixed,
}

impl A1CombatArea {
    const KEYS: [&'static str; 2] = ["SHIP_COMBAT_FLOOR", "SHIP_COMBAT_CEILING"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> A1CombatArea {
        let mut area = A1CombatArea::default();
        for (key, slot) in Self::KEYS.iter().zip([&mut area.floor, &mut area.ceiling]) {
            if cfg.raw(key).is_none() {
                continue;
            }
            match cfg.f32(key).filter(|v| v.is_finite() && v.abs() <= 1.0e6) {
                Some(v) => *slot = Fixed::from_f64(f64::from(v)),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a numeric literal; using the executable default"))),
            }
        }
        area
    }
}

impl Default for A1CombatArea {
    fn default() -> Self {
        A1CombatArea { floor: Fixed::ZERO, ceiling: Fixed::from_int(80) }
    }
}

/// Armada I black-hole avoidance and powered craft collision rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1BlackHolePathing {
    /// An absent cost uses the impassable terrain value.
    pub cost: Option<i64>,
    pub safety: Fixed,
}

impl Default for A1BlackHolePathing {
    fn default() -> Self {
        Self { cost: None, safety: Fixed::from_f64(1.5) }
    }
}

impl A1BlackHolePathing {
    const KEYS: [&'static str; 2] = ["BLACKHOLE_PATHING_COST", "BLACKHOLE_PATHING_SAFETY_COEFFICIENT"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Self {
        let mut rules = Self::default();
        if cfg.raw(Self::KEYS[0]).is_some_and(|v| !v.trim().eq_ignore_ascii_case("IMPASSABLE_TERRAIN")) {
            rules.cost = cfg.f32(Self::KEYS[0]).filter(|v| v.is_finite())
                .map(|v| (v.round() as i64).clamp(-1_000_000_000, 1_000_000_000));
            if rules.cost.is_none() {
                warnings.push(Warning::new("RTS_CFG.h", "BLACKHOLE_PATHING_COST is invalid; using impassable terrain"));
            }
        }
        if cfg.raw(Self::KEYS[1]).is_some() {
            match cfg.f32(Self::KEYS[1]).filter(|v| v.is_finite() && (0.0..=1_000_000.0).contains(v)) {
                Some(v) => rules.safety = Fixed::from_f64(f64::from(v)),
                None => warnings.push(Warning::new("RTS_CFG.h", "BLACKHOLE_PATHING_SAFETY_COEFFICIENT is invalid; using the stock value")),
            }
        }
        rules
    }
}

/// Armada I's asteroid footprint in the route planner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1AsteroidPathing {
    /// Cost of the swept path of an attached belt.
    pub belt_cost: i64,
    /// Total width of each square stamped into the planner.
    pub width: Fixed,
}

impl Default for A1AsteroidPathing {
    fn default() -> Self {
        Self { belt_cost: 1000, width: Fixed::from_int(200) }
    }
}

impl A1AsteroidPathing {
    pub(crate) const COST_KEY: &str = "ASTEROID_BELT_PATHING_COST";
    pub(crate) const WIDTH_KEY: &str = "ASTEROID_BELT_PATHING_DISTANCE";

    fn from_cfg(cfg: &CfgH, pathing: PathingRules, warnings: &mut Vec<Warning>) -> Self {
        let mut result = Self::default();
        if let Some(raw) = cfg.raw(Self::COST_KEY) {
            if raw.trim().eq_ignore_ascii_case("IMPASSABLE_TERRAIN") {
                result.belt_cost = pathing.impassable;
            } else if let Some(value) = cfg.f32(Self::COST_KEY).filter(|v| v.is_finite()) {
                result.belt_cost = (value as i64).clamp(-1_000_000_000, 1_000_000_000);
            } else {
                warnings.push(Warning::new("RTS_CFG.h", "ASTEROID_BELT_PATHING_COST is invalid; using the executable default"));
            }
        }
        if cfg.raw(Self::WIDTH_KEY).is_some() {
            if let Some(value) = cfg.f32(Self::WIDTH_KEY).filter(|v| v.is_finite() && (0.0..=1_000_000.0).contains(v)) {
                result.width = Fixed::from_f64(f64::from(value));
            } else {
                warnings.push(Warning::new("RTS_CFG.h", "ASTEROID_BELT_PATHING_DISTANCE is invalid; using the executable default"));
            }
        }
        result
    }
}

/// The typed rules. Which `RTS_CFG.h` keys are typed is data-driven: the ones
/// the sim reads and the ones the installed mods change (see [`CfgRules`]);
/// [`TYPED_CFG_KEYS`] lists them for the coverage report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    normal_weapon_tech: bool,
    a2fo_muzzle_flashes: bool,
    a2fo_build_tooltips: bool,
    a2fo_yard_routing: bool,
    a2fo_station_rotation: bool,
    a2fo_module_technology: bool,
    legacy_nebula_sensors: bool,
    custom_fire_arcs: Option<bool>,
    upgrade_pod_maximum_tier: Option<u32>,
    pub officer_limits: Vec<OfficerLimit>,
    /// The mounted menu's choices. Only the resolved match values affect play.
    pub a1_start_choices: crate::a1_start::Choices,
    starts: Vec<StartRule>,
    /// `RTS_CFG.h`'s path-planner block, when the header has any of its keys.
    pathing: Option<PathingRules>,
    /// Team crew accumulation (SIM-25), when the header or a race has a key.
    crew: Option<CrewRules>,
    /// What a team's race changes about the team (SIM-54): only the races
    /// whose rule is not the identity, lower-case key, first match wins.
    seat_races: Vec<(String, SeatRaceRule)>,
    /// Race keys that disable trading with `canTrade = 0`; all others default true.
    trade_denied: Vec<String>,
    ferengi_visit_ticks: Option<sta_core::Tick>,
    /// Authored race repair metadata by ODF stem (SIM-40), absent when unset.
    race_repairs: Vec<(String, RaceRepair)>,
    /// `(race name, ODF stem)` for the rows above: a unit's race key is the name.
    race_repair_stems: Vec<(String, String)>,
    /// `miningRateModifier` by lower-case race key (CON-51), only races that author one.
    race_mining: Vec<(String, Fixed)>,
    /// Armada I's `planetCrewAccumulationModifier` by race key (sorted, lower case as
    /// loaded); empty in every other profile, which never reads it.
    planet_crew_modifiers: Vec<(String, Fixed)>,
    /// Authored race boarding keys by lower-case race key (SIM-46 P0), only
    /// the races that set any. The three the sim reads are digested (SIM-69).
    race_boarding: Vec<(String, RaceBoarding)>,
    /// `RTS_CFG.h`'s default craft autonomy, when the header sets either key.
    autonomy: Option<AutonomyRules>,
    /// `RTS_CFG.h`'s attack warp distance (SIM-36), when the header sets it.
    approach: Option<ApproachRules>,
    /// `RTS_CFG.h`'s warp planner keys (#1148), when the header sets either.
    warp_routing: Option<WarpRoutingRules>,
    /// A content-level warp switch set in code: see [`Rules::warp_enabled`].
    warp: Option<bool>,
    /// Planet population levels and growth (SIM-30), when the header sets all of them.
    population: Option<PopulationRules>,
    /// `RTS_CFG.h`'s transporter keys (SIM-46 P0), when the header sets any; digested (SIM-69).
    transporter: Option<TransporterRules>,
    /// The other typed `RTS_CFG.h` keys.
    pub cfg: CfgRules,
    /// The render-only shot keys (not digested).
    pub shots: ShotCfg,
    /// [`CINE_SOUND_DAMPENING_KEY`], when the header sets it: see [`Rules::cine_sound_dampening`].
    cine_sound_dampening: Option<Fixed>,
    /// The game-speed keys as the header sets them: see [`Rules::game_speed`].
    game_speed: (Option<i64>, Option<Fixed>),
    /// [`BUILDTIME_TOOLTIP_KEY`], when the header sets it: see [`Rules::build_time_tooltip`].
    build_time_tooltip: Option<i64>,
    /// The keys of the order point and its height (client input only, not digested).
    pub overview: OverviewCfg,
    /// The strategic-view growth of small craft (render only, not digested).
    pub strategic_view: StrategicViewCfg,
    /// Warp-suppression multipliers shared by the minimap and simulation.
    pub fields: FieldCfg,
    /// Armada I's header-level start (`cfgStarting*`), see [`LegacyStart`].
    legacy_start: LegacyStart,
    /// The Armada II family's header-level mission start (`STARTING_*`), see [`MissionStart`].
    mission_start: MissionStart,
    /// The Armada II family's team resource maxima, see [`TeamCaps`].
    team_caps: TeamCaps,
    /// Explicit `cfgMaxOfficers`, independently of the A2 officer limit keys.
    a1_max_officers: Option<i32>,
    a1_dogfight: A1DogfightRules,
    cloverleaf_radius_modifier: Option<Fixed>,
    a2_dogfight: A2DogfightRules,
    a1_combat_area: A1CombatArea,
    a1_black_hole_pathing: A1BlackHolePathing,
    a1_asteroid_pathing: A1AsteroidPathing,
    legacy_a1_movement: bool,
    legacy_a1_scouting: bool,
    pub(crate) legacy_fo_queues: bool,
    pub(crate) pre_name_journal: bool,
    pub(crate) legacy_mining_cargo: bool,
    pub(crate) legacy_recycle_cost: bool,
    legacy_a1_cloaked_specials: bool,
    /// The group-movement keys (CON-59), as the header authors them.
    group: GroupCfg,
}

/// The Roots engine's sound multiplier while a cineractive runs. Its config table entry is the one
/// the other engines call `NEBULAE_PATHING_COST`, renamed (read from the executable, static; the
/// value is read from data). Presentation only: not digested and not in [`TYPED_CFG_KEYS`].
pub const CINE_SOUND_DAMPENING_KEY: &str = "CINE_SOUND_DAMPENING";

/// The Roots engine's default game-speed setting and the speed factor per setting step. Mission
/// Lua reads the setting, so both are digested (when they differ from the compiled values); not
/// in [`TYPED_CFG_KEYS`]. See [`Rules::game_speed`].
pub const DEFAULT_GAMESPEED_KEY: &str = "cfgDEFAULT_GAMESPEED";
pub const GAMESPEED_SCALING_KEY: &str = "GAMESPEED_SCALING";

/// The Roots engine's build-tooltip mode ([`BuildTimeTooltip`]). Its config table entry is the one
/// the other engines call `cfgFREIGHTERS_PER_NEBULA`, renamed; no other engine or hook reads that
/// entry (read from the executables and hooks, static). Presentation only: not digested and not in
/// [`TYPED_CFG_KEYS`].
pub const BUILDTIME_TOOLTIP_KEY: &str = "cfgBUILDTIME_TOOLTIP";

/// What the Roots build tooltip adds ([`Rules::build_time_tooltip`]; read from the executable,
/// static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BuildTimeTooltip {
    /// Nothing: the engine's value when the header leaves the entry out, any value but 1 and 2, and
    /// every profile but Roots.
    #[default]
    Off,
    /// A build-time entry with the item's build time for the user's team, scaled.
    BuildTime,
    /// The officer entry shows the officer cost times the game-setup build-time modifier.
    ScaledOfficers,
}

/// The game-speed setting a profile starts a session at, and the speed factor of one setting
/// step: setting times scaling is the speed relative to real time ([`Rules::game_speed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSpeed {
    pub default_setting: i64,
    pub scaling: Fixed,
}

impl GameSpeed {
    /// The engine's compiled values, which every profile but Roots always uses (read from the
    /// executable, static).
    pub fn compiled() -> GameSpeed {
        GameSpeed { default_setting: 3, scaling: Fixed::from_f64(f64::from(1.0f32 / 3.0)) }
    }
}

const SYSTEM_HITPOINTS_BONUS_KEY: &str = "SYSTEM_HITPOINTS_BONUS";
const USE_SYSTEM_HITPOINTS_KEY: &str = "USE_SYSTEM_HITPOINTS";

const FERENGI_VISIT_KEY: &str = "cfgTSTATION_TIME_BETWEEN_FERENGI";
const DEFAULT_FERENGI_VISIT: sta_core::Tick = 60 * sta_core::TICK_HZ as sta_core::Tick;

const CLOVERLEAF_RADIUS_KEY: &str = "cfgCLOVERLEAF_RADIUS_MODIFIER";
const DOGFIGHT_RADIUS_KEY: &str = "cfgDOGFIGHT_RADIUS_MODIFIER";
const FIRE_ARC_KEY: &str = "firearc";
const TYPED_LEN: usize = 13 + A1BlackHolePathing::KEYS.len() + A1CombatArea::KEYS.len() + A1DogfightRules::KEYS.len() + PathingRules::KEYS.len() + AutonomyRules::KEYS.len() + ApproachRules::KEYS.len() + CfgRules::KEYS.len() + LegacyStart::KEYS.len() + PopulationRules::KEYS.len() + FieldCfg::KEYS.len() + GroupCfg::KEYS.len() + WarpRoutingRules::KEYS.len() + OverviewCfg::BAND_KEYS.len() + MissionStart::KEYS.len();

/// Every `RTS_CFG.h` key [`Rules`] reads.
pub const TYPED_CFG_KEYS: [&str; TYPED_LEN] = {
    let mut out = [""; TYPED_LEN];
    out[0] = "upgradePodMaximumTier";
    out[1] = "MP_OFFICER_LIMIT";
    out[2] = "MP_OFFICER_LIST_SIZE";
    out[3] = "SINGLE_PLAYER_OFFICER_LIMIT";
    out[4] = "STARTING_CREW_CAPACITY";
    let mut i = 0;
    while i < PathingRules::KEYS.len() {
        out[5 + i] = PathingRules::KEYS[i];
        i += 1;
    }
    let mut a = 0;
    while a < AutonomyRules::KEYS.len() {
        out[5 + i + a] = AutonomyRules::KEYS[a];
        a += 1;
    }
    let mut w = 0;
    while w < ApproachRules::KEYS.len() {
        out[5 + i + a + w] = ApproachRules::KEYS[w];
        w += 1;
    }
    let mut j = 0;
    while j < CfgRules::KEYS.len() {
        out[5 + i + a + w + j] = CfgRules::KEYS[j];
        j += 1;
    }
    let mut l = 0;
    while l < LegacyStart::KEYS.len() {
        out[5 + i + a + w + j + l] = LegacyStart::KEYS[l];
        l += 1;
    }
    let mut p = 0;
    while p < PopulationRules::KEYS.len() {
        out[5 + i + a + w + j + l + p] = PopulationRules::KEYS[p];
        p += 1;
    }
    let mut f = 0;
    while f < FieldCfg::KEYS.len() {
        out[5 + i + a + w + j + l + p + f] = FieldCfg::KEYS[f];
        f += 1;
    }
    let mut g = 0;
    while g < GroupCfg::KEYS.len() {
        out[5 + i + a + w + j + l + p + f + g] = GroupCfg::KEYS[g];
        g += 1;
    }
    let mut r = 0;
    while r < WarpRoutingRules::KEYS.len() {
        out[5 + i + a + w + j + l + p + f + g + r] = WarpRoutingRules::KEYS[r];
        r += 1;
    }
    let mut b = 0;
    while b < OverviewCfg::BAND_KEYS.len() {
        out[5 + i + a + w + j + l + p + f + g + r + b] = OverviewCfg::BAND_KEYS[b];
        b += 1;
    }
    let mut s = 0;
    while s < MissionStart::KEYS.len() {
        out[5 + i + a + w + j + l + p + f + g + r + b + s] = MissionStart::KEYS[s];
        s += 1;
    }
    out[TYPED_LEN - 14] = DOGFIGHT_RADIUS_KEY;
    out[TYPED_LEN - 13] = SYSTEM_HITPOINTS_BONUS_KEY;
    out[TYPED_LEN - 12] = USE_SYSTEM_HITPOINTS_KEY;
    out[TYPED_LEN - 11] = A1AsteroidPathing::COST_KEY;
    out[TYPED_LEN - 10] = A1AsteroidPathing::WIDTH_KEY;
    out[TYPED_LEN - 9] = A1BlackHolePathing::KEYS[0];
    out[TYPED_LEN - 8] = A1BlackHolePathing::KEYS[1];
    out[TYPED_LEN - 7] = FIRE_ARC_KEY;
    out[TYPED_LEN - 6] = FERENGI_VISIT_KEY;
    out[TYPED_LEN - 5] = CLOVERLEAF_RADIUS_KEY;
    out[TYPED_LEN - 4] = A1CombatArea::KEYS[0];
    out[TYPED_LEN - 3] = A1CombatArea::KEYS[1];
    out[TYPED_LEN - 2] = A1DogfightRules::KEYS[0];
    out[TYPED_LEN - 1] = A1DogfightRules::KEYS[1];
    out
};

/// Team crew rules: `STARTING_CREW_CAPACITY` (Armada I: `cfgMaxCrew`) from
/// `RTS_CFG.h` and each race's `crewAccumulationRate` (crew per second per
/// starbase).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CrewRules {
    /// What a team can hold with no starbase or planet (`STARTING_CREW_CAPACITY`).
    pub starting_capacity: Option<i64>,
    /// `MAX_CREW`: the most a team's crew capacity can grow to, and what the
    /// A2 script call `GetMaxCrew` returns for any handle (SIM-54).
    pub max_crew: Option<i64>,
    /// Armada I: a stock above the capacity is cut down to it while the team
    /// gains crew (measured on the original). Armada II keeps it (measured).
    pub clamps_stock: bool,
    /// Race key (lower case, sorted) and its accumulation rate per second.
    pub races: Vec<(String, Fixed)>,
}

/// The two `RTS_CFG.h` keys that only change how weapon shots are drawn. Render only: not
/// digested and not in [`TYPED_CFG_KEYS`] (D9, D10: peers that differ only in how a shot
/// looks play together). `None`: the header does not set the key; [`ShotCfg::miss_lifetime`] and
/// [`ShotCfg::team_colour`] give what then holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShotCfg {
    /// `BEAM_MISS_LIFETIME` (float, seconds): how long, counted from the shot, a beam whose
    /// target is lost keeps being drawn towards where it pointed (read from the executable,
    /// static; the value is read from data).
    pub beam_miss_lifetime: Option<Fixed>,
    /// `NORMAL_WEAPON_TEAM_COLOR` (flag): when set, phasers, pulses and photon, poleron and
    /// shield-removing torpedoes take the owner's team colour, else they are white (read
    /// from the executable, static; the value is read from data).
    pub normal_weapon_team_color: Option<bool>,
    /// Fleet Operations' integer switch for the stock shield hit tint.
    pub shield_effect_damage_colored: Option<bool>,
    /// `SHIELD_EFFECT_RESCALE` (whole number): Fleet Operations 4 and Roots draw shield hits at
    /// twice the engine's size when it is 1 (read from the executable, static; the value is read
    /// from data). See [`ShotCfg::shield_hit_scale`].
    pub shield_effect_rescale: Option<bool>,
}

impl ShotCfg {
    pub const KEYS: [&'static str; 4] = [
        "BEAM_MISS_LIFETIME", "NORMAL_WEAPON_TEAM_COLOR", "SHIELD_EFFECT_DAMAGE_COLORED", "SHIELD_EFFECT_RESCALE",
    ];

    /// [`beam_miss_lifetime`](Self::beam_miss_lifetime) in seconds, with the engine's own value for a header without
    /// the key. `None`: a beam ends the moment its target is lost.
    pub fn miss_lifetime(&self, profile: crate::Profile) -> Option<f32> {
        let own = match profile {
            // Read from the executables, static.
            crate::Profile::Sta2Classic | crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 => Some(0.1),
            crate::Profile::Sta1Classic => None, // INTERIM: its own value was not read.
            crate::Profile::Native => None,      // Ours.
        };
        self.beam_miss_lifetime.map(|m| m.to_f32()).or(own)
    }

    /// Whether normal weapons take the owner's team colour (absent: no; read from the Armada II family's executables,
    /// static).
    pub fn team_colour(&self) -> bool {
        self.normal_weapon_team_color.unwrap_or(false)
    }

    /// The Fleet Ops 4 family tints shield hits only for integer value 1 (its default). The FO 3.x
    /// hook removes the engine's tint, so its shield hits are always white whatever `RTS_CFG.h` says
    /// (read from the executable, static). The other profiles tint (the engine's rule).
    pub fn shield_damage_tint(&self, profile: crate::Profile) -> bool {
        match profile {
            crate::Profile::FleetOps4 | crate::Profile::Fo4 => self.shield_effect_damage_colored.unwrap_or(true),
            crate::Profile::Fo3 => false,
            _ => true,
        }
    }

    /// The size factor of a shield hit's cap, on all three axes, over the engine's own size. The
    /// FO 3.x hook always doubles it; the Fleet Operations 4 hooks (FleetOps4, and Roots under
    /// `Fo4`) double it only when `SHIELD_EFFECT_RESCALE` is 1 (read from the executable,
    /// static). Absent key: no doubling (INTERIM: the hooks' default for an absent key was not
    /// read; the shipped FO 4 and Roots headers set it to 1). Roots' per-craft `shieldScale`
    /// multiplies on top of this. Armada I, Armada II and Native: 1.
    pub fn shield_hit_scale(&self, profile: crate::Profile) -> f32 {
        match profile {
            crate::Profile::Fo3 => 2.0,
            crate::Profile::FleetOps4 | crate::Profile::Fo4 if self.shield_effect_rescale == Some(true) => 2.0,
            _ => 1.0,
        }
    }

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> ShotCfg {
        let mut out = ShotCfg::default();
        if cfg.raw("BEAM_MISS_LIFETIME").is_some() {
            match cfg.f32("BEAM_MISS_LIFETIME").filter(|v| v.is_finite() && (0.0..=1.0e4).contains(v)) {
                Some(v) => out.beam_miss_lifetime = Some(Fixed::from_f64(v as f64)),
                None => warnings.push(Warning::new("RTS_CFG.h", "BEAM_MISS_LIFETIME is not a non-negative number; treated as unset")),
            }
        }
        if cfg.raw("NORMAL_WEAPON_TEAM_COLOR").is_some() {
            match cfg.f32("NORMAL_WEAPON_TEAM_COLOR").filter(|v| v.is_finite()) {
                Some(v) => out.normal_weapon_team_color = Some(v != 0.0),
                None => warnings.push(Warning::new("RTS_CFG.h", "NORMAL_WEAPON_TEAM_COLOR is not a number; treated as unset")),
            }
        }
        if cfg.raw("SHIELD_EFFECT_DAMAGE_COLORED").is_some() {
            match cfg.i64("SHIELD_EFFECT_DAMAGE_COLORED") {
                Some(v) => out.shield_effect_damage_colored = Some(v == 1),
                None => warnings.push(Warning::new("RTS_CFG.h", "SHIELD_EFFECT_DAMAGE_COLORED is not a whole number; treated as unset")),
            }
        }
        if cfg.raw("SHIELD_EFFECT_RESCALE").is_some() {
            match cfg.i64("SHIELD_EFFECT_RESCALE") {
                Some(v) => out.shield_effect_rescale = Some(v == 1),
                None => warnings.push(Warning::new("RTS_CFG.h", "SHIELD_EFFECT_RESCALE is not a whole number; treated as unset")),
            }
        }
        out
    }
}

/// The `RTS_CFG.h` keys of the main view's order point (the point a move, warp move, patrol or rally goes to) and
/// of its height. Client input only: not digested and not in [`TYPED_CFG_KEYS`] (D9, D10: an order carries its
/// point; peers that place it differently still play together). `None`: the header does not set the key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OverviewCfg {
    /// `cfgTACTICAL_WHERE_MODE` (whole number): where the order point's height comes from while it is not being
    /// lifted (read from the executable, static; the value is read from data). See [`OverviewCfg::where_mode`].
    pub tactical_where_mode: Option<i64>,
    /// `DISABLE_HEIGHT_CHANGE` (whole number): the Fleet Operations hook's switch; 1 removes the height gesture
    /// and the height posts (read from the hook, static; the value is read from data).
    pub disable_height_change: Option<i64>,
    /// `SHIP_COMBAT_FLOOR` and `SHIP_COMBAT_CEILING`: the heights a lifted order point is clamped to (read from
    /// the executable, static). Read again here because the typed copy is Armada I's only.
    pub combat_floor: Option<Fixed>,
    pub combat_ceiling: Option<Fixed>,
    /// `SKINNY_SHIP_COMBAT_FLOOR` and `SKINNY_SHIP_COMBAT_CEILING`: the band of the shallow map depth
    /// (read from the Armada II executable, static; the values are read from data).
    pub skinny_combat_floor: Option<Fixed>,
    pub skinny_combat_ceiling: Option<Fixed>,
    /// `DEEP_SPACE_SHIP_COMBAT_FLOOR` and `DEEP_SPACE_SHIP_COMBAT_CEILING`: the band of the deep map depth
    /// (read from the Armada II executable, static; the values are read from data).
    pub deep_combat_floor: Option<Fixed>,
    pub deep_combat_ceiling: Option<Fixed>,
    /// `GRID_FX_MAX_SIZE`: the order-point square is a quarter of it on each side of the point, and the order
    /// ring starts at this size (read from the executables, static; the value is read from data).
    pub grid_fx_max_size: Option<Fixed>,
    /// `GRID_FX_MIN_SIZE`: the order ring goes once it is smaller than this (read from the executables, static).
    pub grid_fx_min_size: Option<Fixed>,
    /// `GRID_FX_GROWTH_RATE`: the factor of one step of the order ring's size (read from the executables, static).
    /// Kept only between 0 and 1: STA64's own guard, since a ring that does not shrink would never go.
    pub grid_fx_growth_rate: Option<Fixed>,
    /// `GRID_FX_GROWTH_INTERVAL`: the seconds of real time that pass before the order ring's next step (read from
    /// the executables, static).
    pub grid_fx_growth_interval: Option<Fixed>,
    /// `GRID_FX_ROTATION_SPEED`: the order ring's turn, in radians at its start size (read from the executables,
    /// static).
    pub grid_fx_rotation_speed: Option<Fixed>,
}

impl OverviewCfg {
    pub const KEYS: [&'static str; 5] = [
        "cfgTACTICAL_WHERE_MODE", "DISABLE_HEIGHT_CHANGE", "SHIP_COMBAT_FLOOR", "SHIP_COMBAT_CEILING", "GRID_FX_MAX_SIZE",
    ];

    /// The combat bands the simulation reads besides the plain pair (which Armada I's typed copy lists):
    /// the shallow and the deep map depth's floor and ceiling. Digested only when set.
    pub const BAND_KEYS: [&'static str; 4] = [
        "SKINNY_SHIP_COMBAT_FLOOR", "SKINNY_SHIP_COMBAT_CEILING", "DEEP_SPACE_SHIP_COMBAT_FLOOR", "DEEP_SPACE_SHIP_COMBAT_CEILING",
    ];

    /// `cfgTACTICAL_WHERE_MODE`, or 3 when the header does not set it (the executable's default; read from the
    /// executable, static).
    pub fn where_mode(&self) -> i64 {
        self.tactical_where_mode.unwrap_or(3)
    }

    /// Whether the player may lift the order point. Armada I has no such input (read from the executable,
    /// static). The Fleet Operations family (FO 3.x, FO 4, Roots) reads its hook's `DISABLE_HEIGHT_CHANGE`
    /// (absent: 0, the gesture stays); the stock Armada II executable has no reader for that key, so Armada II
    /// and STA64's own content always allow it (read from the executable and the hook, static).
    pub fn height_change(&self, profile: crate::Profile) -> bool {
        match profile {
            crate::Profile::Sta1Classic => false,
            crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 => self.disable_height_change != Some(1),
            crate::Profile::Sta2Classic | crate::Profile::Native => true,
        }
    }

    /// The lowest and highest height of a lifted order point: the header's combat floor and ceiling.
    /// The client order-point clamp keeps its own Armada I-era default (0 and 80) where the header
    /// omits them (INTERIM), while the simulation's [`Self::combat_height_band`] uses the Armada II
    /// executable defaults when the keys are absent so client order lifting and simulation goal
    /// clamping do not conflate the two profiles. It reads the plain pair whatever the match's map
    /// depth; the simulation clamps the point to the depth's band afterwards.
    pub fn height_bounds(&self) -> (f32, f32) {
        let floor = self.combat_floor.map_or(0.0, Fixed::to_f32);
        let ceiling = self.combat_ceiling.map_or(80.0, Fixed::to_f32);
        (floor.min(ceiling), floor.max(ceiling))
    }

    /// The Armada II family combat height band `(floor, ceiling)` in fixed point for a match's map depth
    /// (read from the Armada II executable, static; FO3/FO4/Roots derived): the shallow depth takes
    /// `SKINNY_SHIP_COMBAT_FLOOR`/`_CEILING`, the normal one `SHIP_COMBAT_FLOOR`/`_CEILING`, the deep one
    /// `DEEP_SPACE_SHIP_COMBAT_FLOOR`/`_CEILING`. A key `RTS_CFG.h` omits keeps the executable's own value.
    pub fn combat_height_band(&self, depth: MapDepth) -> (Fixed, Fixed) {
        // The executable's initial values of the six entries (read from the Armada II executable, static).
        const A2_DEFAULT_SKINNY_BAND: (i32, i32) = (-400, 400);
        const A2_DEFAULT_PLAIN_BAND: (i32, i32) = (-1250, 1250);
        const A2_DEFAULT_DEEP_BAND: (i32, i32) = (-3000, 3000);
        let (floor, ceiling, default) = match depth {
            MapDepth::Skinny => (self.skinny_combat_floor, self.skinny_combat_ceiling, A2_DEFAULT_SKINNY_BAND),
            MapDepth::Normal => (self.combat_floor, self.combat_ceiling, A2_DEFAULT_PLAIN_BAND),
            MapDepth::Deep => (self.deep_combat_floor, self.deep_combat_ceiling, A2_DEFAULT_DEEP_BAND),
        };
        let floor = floor.unwrap_or(Fixed::from_int(default.0));
        let ceiling = ceiling.unwrap_or(Fixed::from_int(default.1));
        (floor.min(ceiling), floor.max(ceiling))
    }

    /// The height band a client or host reader of the match clamps to, as `(floor, ceiling)` in `f32`: the
    /// Armada II family takes the band of the match's map depth ([`Self::combat_height_band`], the executable's
    /// own value for an entry the header omits); Armada I and STA64's own content keep the plain pair
    /// ([`Self::height_bounds`]). One helper for every reader (the order-point lift clamp, the minimap order
    /// height, the computer players' bounds, the mission map corners).
    pub fn match_height_bounds(&self, profile: crate::Profile, depth: MapDepth) -> (f32, f32) {
        if profile.is_armada2() {
            let (floor, ceiling) = self.combat_height_band(depth);
            (floor.to_f32(), ceiling.to_f32())
        } else {
            self.height_bounds()
        }
    }

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> OverviewCfg {
        let whole = |key: &str, warnings: &mut Vec<Warning>| -> Option<i64> {
            cfg.raw(key)?;
            let v = cfg.i64(key);
            if v.is_none() {
                warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a whole number; treated as unset")));
            }
            v
        };
        let number = |key: &str, warnings: &mut Vec<Warning>| -> Option<Fixed> {
            cfg.raw(key)?;
            match cfg.f32(key).filter(|v| v.is_finite() && v.abs() <= 1.0e6) {
                Some(v) => Some(Fixed::from_f64(f64::from(v))),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number; treated as unset")));
                    None
                }
            }
        };
        let quiet = |key: &str| cfg.f32(key).filter(|v| v.is_finite() && v.abs() <= 1.0e6).map(|v| Fixed::from_f64(f64::from(v)));
        OverviewCfg {
            tactical_where_mode: whole("cfgTACTICAL_WHERE_MODE", warnings),
            disable_height_change: whole("DISABLE_HEIGHT_CHANGE", warnings),
            // A bad value is already reported by Armada I's typed copy of these two keys.
            combat_floor: quiet("SHIP_COMBAT_FLOOR"),
            combat_ceiling: quiet("SHIP_COMBAT_CEILING"),
            skinny_combat_floor: quiet("SKINNY_SHIP_COMBAT_FLOOR"),
            skinny_combat_ceiling: quiet("SKINNY_SHIP_COMBAT_CEILING"),
            deep_combat_floor: quiet("DEEP_SPACE_SHIP_COMBAT_FLOOR"),
            deep_combat_ceiling: quiet("DEEP_SPACE_SHIP_COMBAT_CEILING"),
            grid_fx_max_size: number("GRID_FX_MAX_SIZE", warnings).filter(|v| *v > Fixed::ZERO),
            grid_fx_min_size: number("GRID_FX_MIN_SIZE", warnings).filter(|v| *v > Fixed::ZERO),
            grid_fx_growth_rate: number("GRID_FX_GROWTH_RATE", warnings).filter(|v| *v > Fixed::ZERO && *v < Fixed::ONE),
            grid_fx_growth_interval: number("GRID_FX_GROWTH_INTERVAL", warnings).filter(|v| *v >= Fixed::ZERO),
            grid_fx_rotation_speed: number("GRID_FX_ROTATION_SPEED", warnings),
        }
    }
}

/// The two `RTS_CFG.h` keys of the Armada II family's strategic-view growth: a craft (any class the engine builds
/// on its craft class, stations included) whose model radius is below `cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS` is drawn
/// larger while the normal (overview) camera is on, by that radius over its own, at most
/// `cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE` (read from the Armada II executable, static; the Fleet Operations builds and
/// Roots leave it as it is, read from the Roots build, static, the others derived). Render only: not digested and not
/// in [`TYPED_CFG_KEYS`]. `None`: the header does not set the key, and the executable's own value holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StrategicViewCfg {
    /// `cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS`.
    pub min_object_radius: Option<Fixed>,
    /// `cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE`.
    pub max_object_scale: Option<Fixed>,
}

impl StrategicViewCfg {
    pub const KEYS: [&'static str; 2] = ["cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS", "cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE"];
    // The executable's initial values of the two entries, kept when the header omits them (read from the Armada II
    // executable, static).
    const DEFAULT_MIN_RADIUS: f32 = 25.0;
    const DEFAULT_MAX_SCALE: f32 = 1.75;

    /// The growth registered for a craft whose model radius (after `scaleSOD`) is `radius`, or `None` when the
    /// profile has no such growth (Armada I, STA64's own content) or the craft is not below the minimum. A zero
    /// radius takes the maximum, as the executable's division does.
    pub fn growth(&self, profile: crate::Profile, radius: f32) -> Option<f32> {
        if !profile.is_armada2() || !radius.is_finite() || radius < 0.0 {
            return None;
        }
        let min = self.min_object_radius.map_or(Self::DEFAULT_MIN_RADIUS, Fixed::to_f32);
        let max = self.max_object_scale.map_or(Self::DEFAULT_MAX_SCALE, Fixed::to_f32);
        (radius < min).then(|| if radius > 0.0 { (min / radius).min(max) } else { max })
    }

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> StrategicViewCfg {
        // A negative minimum grows nothing and a scale of zero or less would draw nothing or a mirror: both are
        // refused as unset (STA64's guard; no shipped header comes near either).
        let mut read = |key: &str, ok: fn(f32) -> bool| -> Option<Fixed> {
            cfg.raw(key)?;
            match cfg.f32(key).filter(|v| v.is_finite() && v.abs() <= 1.0e4 && ok(*v)) {
                Some(v) => Some(Fixed::from_f64(f64::from(v))),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number in range; treated as unset")));
                    None
                }
            }
        };
        StrategicViewCfg {
            min_object_radius: read(Self::KEYS[0], |v| v >= 0.0),
            max_object_scale: read(Self::KEYS[1], |v| v > 0.0),
        }
    }
}

/// The two `RTS_CFG.h` keys that size the warp-suppression fields the minimap draws: a planet's
/// bounding radius and a black hole's, each times its multiplier (read from the executable,
/// static; the values are read from data). Both keys are digested when authored and listed in
/// [`TYPED_CFG_KEYS`] because the simulation reads the field radius.
/// `None`: the header does not set the key, and no field is drawn for that class (the engine's
/// own default for an absent key was not read; INTERIM).
///
/// The whole rule (which classes have a field, and its radius) lives in one place,
/// [`Rules::warp_suppression_radius`], shared by the minimap and the no-warp rule (issue #1012).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FieldCfg {
    /// `cfgPLANET_DEWARP_RADIUS_MULTIPLIER`.
    pub planet_dewarp_radius_multiplier: Option<Fixed>,
    /// `cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER`.
    pub black_hole_dewarp_radius_multiplier: Option<Fixed>,
}

impl FieldCfg {
    pub const KEYS: [&'static str; 2] = ["cfgPLANET_DEWARP_RADIUS_MULTIPLIER", "cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> FieldCfg {
        let mut read = |key: &str| -> Option<Fixed> {
            cfg.raw(key)?;
            match cfg.f32(key).filter(|v| v.is_finite() && (0.0..=1.0e4).contains(v)) {
                Some(v) => Some(Fixed::from_f64(v as f64)),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a non-negative number; treated as unset")));
                    None
                }
            }
        };
        FieldCfg { planet_dewarp_radius_multiplier: read(Self::KEYS[0]), black_hole_dewarp_radius_multiplier: read(Self::KEYS[1]) }
    }
}

/// The autonomy a new craft starts with (CON-46, D9), from `RTS_CFG.h`:
/// `CRAFT_DEFAULT_MOVEMENT_AUTONOMY` and `CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY`,
/// 0 low, 1 medium, 2 high. An absent key reads as the engine's own default,
/// movement 1 and special weapon 0 (read from the executable, static). The
/// installs set 1 and 2 (Roots, Fleet Ops 4.0), 1 and 1 (Classic Enhanced)
/// and nothing (plain Classic): read from the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutonomyRules {
    pub movement: u8,
    pub special_weapon: u8,
}

impl Default for AutonomyRules {
    fn default() -> Self {
        AutonomyRules { movement: 1, special_weapon: 0 }
    }
}

impl AutonomyRules {
    const KEYS: [&'static str; 2] = ["CRAFT_DEFAULT_MOVEMENT_AUTONOMY", "CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Option<Self> {
        if !Self::KEYS.iter().any(|k| cfg.raw(k).is_some()) {
            return None;
        }
        let stock = Self::default();
        let mut level = |key: &str, default: u8| match cfg.raw(key) {
            None => default,
            // Whole numbers only, but `2.0` counts as 2 as for the path rules.
            Some(_) => match cfg.i64(key).or_else(|| cfg.f32(key).filter(|v| v.is_finite() && v.fract() == 0.0).map(|v| v as i64)).filter(|v| (0..=2).contains(v)) {
                Some(v) => v as u8,
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not 0, 1 or 2; the engine default is used")));
                    default
                }
            },
        };
        Some(AutonomyRules {
            movement: level(Self::KEYS[0], stock.movement),
            special_weapon: level(Self::KEYS[1], stock.special_weapon),
        })
    }
}

/// Planet population rules (SIM-30), from `RTS_CFG.h`: the population a planet
/// of each level holds (`cfgPOP_SPARSE`, `cfgPOP_LIGHT`, `cfgPOP_MEDIUM`,
/// `cfgPOP_HEAVY`, people) and `cfgPLANET_CIVILIAN_RATE_MODIFIER`. The engine's
/// own defaults are overwritten by the header (read from the executable,
/// static); all five keys must be present, otherwise `None` and the colony
/// rules are inactive. The A2 family installs set 1000/2000/3000/5000 and 0.20
/// (read from data); Armada I and the Fleet Ops line have no population system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopulationRules {
    /// People of a planet at level 1..=4 (sparse, light, medium, heavy).
    pub levels: [Fixed; 4],
    /// `cfgPLANET_CIVILIAN_RATE_MODIFIER`.
    pub civilian_rate_modifier: Fixed,
}

impl PopulationRules {
    const KEYS: [&'static str; 5] =
        ["cfgPOP_SPARSE", "cfgPOP_LIGHT", "cfgPOP_MEDIUM", "cfgPOP_HEAVY", "cfgPLANET_CIVILIAN_RATE_MODIFIER"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Option<Self> {
        if !Self::KEYS.iter().any(|k| cfg.raw(k).is_some()) {
            return None;
        }
        let mut vals = [Fixed::ZERO; 5];
        for (v, key) in vals.iter_mut().zip(Self::KEYS) {
            match cfg.f32(key).filter(|x| x.is_finite() && *x >= 0.0) {
                Some(x) => *v = Fixed::from_f64(x.min(1.0e9) as f64),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is missing or not a non-negative number; the population rules are inactive")));
                    return None;
                }
            }
        }
        Some(PopulationRules { levels: [vals[0], vals[1], vals[2], vals[3]], civilian_rate_modifier: vals[4] })
    }

    /// People a planet of `level` (0..=4) holds at most; level 0 holds none.
    pub fn cap(&self, level: u8) -> Fixed {
        match level {
            1..=4 => self.levels[usize::from(level) - 1],
            _ => Fixed::ZERO,
        }
    }
}

/// Fleet Operations uses this header name for the menu visibility switch (#2421).
/// The simulation retains its existing digest label for content built with
/// [`Rules::with_warp`]. Reading this name from a header cannot disable flight.
pub const WARP_KEY: &str = "GAME_OPTIONS_WARP";

/// The Fleet Operations hooks read this header name for the visibility of the map depth control in the
/// setup menus: only the value 1 shows it, absent counts as 1 (a lookup name; read from the hook, static).
/// A match's depth is the setup's choice, never the header's.
pub const MAP_DEPTH_KEY: &str = "GAME_OPTIONS_MAP_DEPTH";

/// Whether content has warp: yes, for every profile; only content built in code may switch it
/// off ([`Rules::with_warp`]). Warp in a match follows the match options.
pub const WARP_DEFAULT: bool = true;

/// How far an attacker warps toward its target (SIM-36, D9):
/// `cfg_MIN_MOVE_WARP_DISTANCE`, compared with the surface-to-surface
/// distance to the target. Above it an attack approach may warp; below it the
/// approach drops out of warp and closes in. Absent: 1500, the executable's
/// own default (read from the executable, static). The installs set 1100
/// (stock Armada II, STA2 Classic and Classic Enhanced) and 999999 (Roots,
/// Fleet Ops 4.0 and 3.2.7, which never warp on an attack): read from the
/// data; the stock and Classic values are measured.
///
/// A second key, `cfgTOO_CLOSE_TO_WARP`, is the same for a warp move (#1102, D10): the craft
/// asks for warp only while it is strictly farther than this from the point it flies to,
/// centre to point (read from the executable, static; not measured). INTERIM: where the
/// header does not set it, [`ApproachRules::DEFAULT_TOO_CLOSE_TO_WARP`], the distance STA64's
/// warp move used before it read the key (the original's own default is not settled), so
/// content without the key behaves as before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApproachRules {
    pub min_move_warp_distance: Fixed,
    pub too_close_to_warp: Fixed,
}

impl Default for ApproachRules {
    fn default() -> Self {
        ApproachRules { min_move_warp_distance: Fixed::from_int(1500), too_close_to_warp: Self::DEFAULT_TOO_CLOSE_TO_WARP }
    }
}

impl ApproachRules {
    const KEYS: [&'static str; 2] = ["cfg_MIN_MOVE_WARP_DISTANCE", "cfgTOO_CLOSE_TO_WARP"];

    /// INTERIM default of `cfgTOO_CLOSE_TO_WARP`: STA64's own, see the type's documentation.
    pub const DEFAULT_TOO_CLOSE_TO_WARP: Fixed = Fixed::from_int(800);

    /// `None` when the header sets neither key. A key that is set but is no distance warns
    /// and keeps its default; the other key is still read.
    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Option<Self> {
        let mut read = |key: &str, default: &str| -> Option<Fixed> {
            cfg.raw(key)?;
            // As the header's `float` reads (f32); clamped so the fixed point holds it.
            let value = cfg.f32(key).filter(|v| v.is_finite() && *v >= 0.0).map(|v| Fixed::from_f64(v.min(1.0e9) as f64));
            if value.is_none() {
                warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a distance; {default} is used")));
            }
            value
        };
        let attack = read(Self::KEYS[0], "the engine default");
        let warp_move = read(Self::KEYS[1], "STA64's default");
        if attack.is_none() && warp_move.is_none() {
            return None;
        }
        let d = ApproachRules::default();
        Some(ApproachRules {
            min_move_warp_distance: attack.unwrap_or(d.min_move_warp_distance),
            too_close_to_warp: warp_move.unwrap_or(d.too_close_to_warp),
        })
    }
}

/// The warp planner's keys of `RTS_CFG.h` (#1148; ADR 0004 D9, D10). A craft that wants warp
/// plans its way on a planner in which the warp-suppression field of every planet
/// ([`Rules::warp_suppression_radius`]), grown by `cfg_WARP_INHIBITION_BUFFER` world units,
/// costs `cfg_WARP_INHIBITION_COST` per cell on the scale where open space is
/// `DEFAULT_TERRAIN_VALUE`: dearer than open space, not blocked. Read from the executable,
/// static; the keys read from data; that a warp leg goes round a field at about that
/// distance: measured.
///
/// INTERIM: what the original uses where the header sets neither key is not established.
/// STA64's own defaults are [`WarpRoutingRules::DEFAULT_BUFFER`] and
/// [`WarpRoutingRules::DEFAULT_COST`]. A cost at or below that of open space (zero included)
/// gives the fields no part in planning; a cost below zero is the planner's "impassable"
/// (INTERIM: what the original does with either is not established).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarpRoutingRules {
    /// World units added to a field's radius.
    pub buffer: Fixed,
    /// The cost of a cell of a field, as the header writes it (a whole number).
    pub cost: i64,
}

impl Default for WarpRoutingRules {
    fn default() -> Self {
        WarpRoutingRules { buffer: Self::DEFAULT_BUFFER, cost: Self::DEFAULT_COST }
    }
}

impl WarpRoutingRules {
    const KEYS: [&'static str; 2] = ["cfg_WARP_INHIBITION_BUFFER", "cfg_WARP_INHIBITION_COST"];

    /// INTERIM default of the buffer: STA64's own (two of the planner's finest cells).
    pub const DEFAULT_BUFFER: Fixed = Fixed::from_int(100);
    /// INTERIM default of the cost: STA64's own (ten times the default cost of open space).
    pub const DEFAULT_COST: i64 = 1000;

    /// `None` when the header sets neither key. A key that is set but is no number warns and
    /// keeps its default; the other key is still read. The cost may be an expression in whole
    /// numbers and other keys, as the header's other pathing costs.
    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Option<Self> {
        if !Self::KEYS.iter().any(|k| cfg.raw(k).is_some()) {
            return None;
        }
        let d = Self::default();
        let mut bad = |key: &str| warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number; STA64's default is used")));
        let buffer = match cfg.raw(Self::KEYS[0]) {
            None => d.buffer,
            // As the header's `float` reads (f32); bounded so the fixed point holds it.
            Some(_) => match cfg.f32(Self::KEYS[0]).filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0e6) {
                Some(v) => Fixed::from_f64(v as f64),
                None => {
                    bad(Self::KEYS[0]);
                    d.buffer
                }
            },
        };
        let cost = match cfg.raw(Self::KEYS[1]) {
            None => d.cost,
            Some(_) => match cfg.i64(Self::KEYS[1]).or_else(|| cfg.f32(Self::KEYS[1]).filter(|v| v.is_finite()).map(|v| v.round() as i64)) {
                Some(v) => v.clamp(-1_000_000_000, 1_000_000_000),
                None => {
                    bad(Self::KEYS[1]);
                    d.cost
                }
            },
        };
        Some(WarpRoutingRules { buffer, cost })
    }
}

/// The transporter keys of `RTS_CFG.h` (SIM-46 P0): reach, delays and the
/// number of simultaneous transports. Defaults are the engine's own when the
/// header leaves a key out (read from the executable, static; Armada I's
/// executable was not analysed). The header's values are read from the data
/// and differ between games and mods.
///
/// The transport rules of the sim read all four (SIM-69), so a header that
/// sets any is in the content digest ([`Rules::digest_entries`]); a header
/// without them digests as before. The coverage report still lists a mod's
/// change as ignored until the keys join `TYPED_CFG_KEYS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransporterRules {
    /// `TRANSPORTER_RANGE` (float, 300).
    pub range: Fixed,
    /// `TRANSPORTER_DELAY`, seconds (float, 1.0).
    pub delay: Fixed,
    /// `TRANSPORTER_ACTION_DELAY`, seconds (float, 1.0).
    pub action_delay: Fixed,
    /// `TRANSPORTER_MAX` (int, 5).
    pub max: i64,
}

impl Default for TransporterRules {
    fn default() -> Self {
        TransporterRules { range: Fixed::from_int(300), delay: Fixed::ONE, action_delay: Fixed::ONE, max: 5 }
    }
}

impl TransporterRules {
    /// The header keys, in field order.
    const KEYS: [&'static str; 4] = ["TRANSPORTER_RANGE", "TRANSPORTER_DELAY", "TRANSPORTER_ACTION_DELAY", "TRANSPORTER_MAX"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Option<Self> {
        if !Self::KEYS.iter().any(|k| cfg.raw(k).is_some()) {
            return None;
        }
        let d = Self::default();
        let mut warn = |key: &str, what: &str| warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not {what}; the engine default is used")));
        let mut real = |key: &str, default: Fixed| {
            if cfg.raw(key).is_none() {
                return default;
            }
            // As the header's `float` reads (f32); clamped so the fixed point holds it.
            match cfg.f32(key).filter(|v| v.is_finite() && *v >= 0.0) {
                Some(v) => Fixed::from_f64(f64::from(v.min(1.0e9))),
                None => {
                    warn(key, "a non-negative number");
                    default
                }
            }
        };
        let (range, delay, action_delay) = (real(Self::KEYS[0], d.range), real(Self::KEYS[1], d.delay), real(Self::KEYS[2], d.action_delay));
        let max = if cfg.raw(Self::KEYS[3]).is_none() {
            d.max
        } else {
            match cfg.i64(Self::KEYS[3]).filter(|v| *v >= 0) {
                Some(v) => v.min(1_000_000),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{} is not a non-negative whole number; the engine default is used", Self::KEYS[3])));
                    d.max
                }
            }
        };
        Some(TransporterRules { range, delay, action_delay, max })
    }
}

/// The team resource maxima of the Armada II family's `RTS_CFG.h`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TeamCaps {
    /// `MAX_DILITHIUM`.
    pub dilithium: Option<i64>,
    /// `MAX_METAL`.
    pub metal: Option<i64>,
    /// `MAX_LATINUM`.
    pub latinum: Option<i64>,
    /// `MAX_BIOMATTER`.
    pub biomatter: Option<i64>,
}

impl TeamCaps {
    /// The maximum of the stock slot `slot`; `None` when the header has no entry for it.
    pub fn of_slot(self, slot: usize) -> Option<i64> {
        [self.dilithium, self.latinum, self.metal, self.biomatter].get(slot).copied().flatten()
    }

    const KEYS: [&'static str; 4] = ["MAX_DILITHIUM", "MAX_METAL", "MAX_LATINUM", "MAX_BIOMATTER"];

    /// Read for the mission queries `GetMaxDilithium`, `GetMaxMetal` and `GetMaxLatinum`, which
    /// answer the header's value for every team, and for the script resource writes
    /// (`SetMetal`, `AddMetal`, ...) and every income, which clamp to it (read from the executable, static). The
    /// setup's third level of starting resources gives a team these amounts
    /// (`StartingResources::Unlimited`), so they are digested when set.
    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> TeamCaps {
        let mut read = |key: &str| {
            cfg.raw(key)?;
            let v = cfg.f32(key).filter(|v| v.is_finite()).map(|v| (v as f64).clamp(-1.0e9, 1.0e9).trunc() as i64);
            if v.is_none() {
                warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number; treated as unset")));
            }
            v
        };
        let [dilithium, metal, latinum, biomatter] = Self::KEYS.map(&mut read);
        TeamCaps { dilithium, metal, latinum, biomatter }
    }
}

/// What a seat starts with when its race ODF authors no start (`normal*`,
/// `lots*`): Armada I's `RTS_CFG.h` carries one start for every race,
/// `cfgStartingDilithium` and `cfgStartingCrew`, and its officer maximum,
/// `cfgMaxOfficers`. Armada I has dilithium and crew only (officers are a cap);
/// its race ODFs have none of Armada II's `normaldilithium` keys. Keys read
/// from the stock data and named by the executable (static);
/// that Instant Action grants exactly these is not measured on a running
/// Armada I. The executable reads the dilithium maximum when either start
/// key is missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LegacyStart {
    /// `cfgStartingDilithium`: the dilithium stock of a seat.
    pub dilithium: Option<i64>,
    /// `cfgMaxDilithium`: the team's maximum stock unless a map provides its own.
    pub max_dilithium: Option<i64>,
    /// `cfgStartingCrew`: the team crew stock of a seat.
    pub crew: Option<i64>,
    /// `cfgMaxOfficers`: the officer cap of a seat.
    pub officers: Option<i64>,
}

impl LegacyStart {
    const KEYS: [&'static str; 4] = ["cfgStartingCrew", "cfgStartingDilithium", "cfgMaxOfficers", "cfgMaxDilithium"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> LegacyStart {
        let mut read = |key: &str| {
            cfg.raw(key)?;
            let v = cfg.i64(key).filter(|v| *v >= 0).map(|v| v.min(1_000_000_000));
            if v.is_none() {
                warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a nonnegative integer; treated as unset")));
            }
            v
        };
        let max_dilithium = cfg.i64("cfgMaxDilithium").filter(|v| *v >= 0).map(|v| v.min(1_000_000_000));
        let mut start = |key| read(key).or_else(|| max_dilithium.filter(|_| cfg.raw(key).is_none()));
        LegacyStart { crew: start("cfgStartingCrew"), dilithium: start("cfgStartingDilithium"), max_dilithium, // Same precedence as the officer list: `cfgMaxOfficers` counts only when no
        // Armada II style officer key is present.
        officers: if cfg.raw("MP_OFFICER_LIMIT").is_none() && cfg.raw("SINGLE_PLAYER_OFFICER_LIMIT").is_none() {
            cfg.i64("cfgMaxOfficers").filter(|v| *v >= 0).map(|v| v.min(1_000_000_000))
        } else {
            None
        } }
    }
}

/// What `RTS_CFG.h` gives every team of a mission before the map's team table replaces it (Armada II
/// family; read from the executables, static). Only a mission reads these: a skirmish starts from the
/// race. A field is `None` where the header has no such entry, which counts as zero once the header
/// has any of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MissionStart {
    /// `STARTING_DILITHIUM`.
    pub dilithium: Option<i64>,
    /// `STARTING_LATINUM`.
    pub latinum: Option<i64>,
    /// `STARTING_METAL`.
    pub metal: Option<i64>,
    /// `STARTING_CREW`.
    pub crew: Option<i64>,
    /// `SINGLE_PLAYER_OFFICER_LIMIT`, at most `MAX_OFFICERS`: the officer limit of a team whose map
    /// gives none.
    pub officers: Option<i64>,
}

impl MissionStart {
    const KEYS: [&'static str; 4] = ["STARTING_DILITHIUM", "STARTING_LATINUM", "STARTING_METAL", "STARTING_CREW"];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> MissionStart {
        let value = |key: &str| cfg.i64(key).filter(|v| *v >= 0).map(|v| v.min(1_000_000_000));
        let [dilithium, latinum, metal, crew] = Self::KEYS.map(|key| {
            let v = value(key);
            if v.is_none() && cfg.raw(key).is_some() {
                warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a nonnegative integer; treated as unset")));
            }
            v
        });
        let officers = value("SINGLE_PLAYER_OFFICER_LIMIT").map(|v| value("MAX_OFFICERS").map_or(v, |max| v.min(max)));
        MissionStart { dilithium, latinum, metal, crew, officers }
    }

    /// The header has at least one of the `STARTING_*` stocks.
    pub fn is_set(&self) -> bool {
        self.stocks().iter().any(Option::is_some)
    }

    /// The stocks in the order of [`Self::KEYS`].
    fn stocks(&self) -> [Option<i64>; 4] {
        [self.dilithium, self.latinum, self.metal, self.crew]
    }
}

/// The map depth a match is set up with: the Armada II family's game setup option that picks which of
/// three combat height bands the match's terrain takes (see [`OverviewCfg::combat_height_band`]).
/// Normal by default, the original's (read from the Armada II executable, static).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MapDepth {
    Skinny,
    #[default]
    Normal,
    Deep,
}

impl MapDepth {
    /// The three depths in the order a setup control steps through them.
    pub const ALL: [MapDepth; 3] = [MapDepth::Skinny, MapDepth::Normal, MapDepth::Deep];

    /// The key a preset file writes.
    pub fn key(self) -> &'static str {
        match self {
            MapDepth::Skinny => "skinny",
            MapDepth::Normal => "normal",
            MapDepth::Deep => "deep",
        }
    }

    pub fn from_key(key: &str) -> Option<MapDepth> {
        MapDepth::ALL.into_iter().find(|d| d.key().eq_ignore_ascii_case(key.trim()))
    }

    /// One step toward deep, or the same depth at the end.
    pub fn deeper(self) -> MapDepth {
        match self {
            MapDepth::Skinny => MapDepth::Normal,
            MapDepth::Normal | MapDepth::Deep => MapDepth::Deep,
        }
    }

    /// One step toward skinny, or the same depth at the end.
    pub fn shallower(self) -> MapDepth {
        match self {
            MapDepth::Deep => MapDepth::Normal,
            MapDepth::Normal | MapDepth::Skinny => MapDepth::Skinny,
        }
    }
}

/// A single-player campaign's difficulty level, chosen by the player. The Armada II family engines
/// know four levels; hardcore counts as hard wherever a rule reads the level through the engine's
/// usual query (read from the executable, static).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
    Hardcore,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard, Difficulty::Hardcore];

    /// Stable lower-case key, for settings files.
    pub const fn key(self) -> &'static str {
        match self {
            Difficulty::Easy => "easy",
            Difficulty::Normal => "normal",
            Difficulty::Hard => "hard",
            Difficulty::Hardcore => "hardcore",
        }
    }

    /// The levels a player may choose in `profile`, in the order of [`Difficulty::ALL`].
    pub fn offered(profile: crate::Profile) -> &'static [Difficulty] {
        match profile {
            // Read from the executable, static: the engine knows no fourth level.
            crate::Profile::Sta1Classic => &[Difficulty::Easy, Difficulty::Normal, Difficulty::Hard],
            // Read from the executable, static.
            crate::Profile::Sta2Classic | crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 => &Self::ALL,
            // Ours, not chosen.
            crate::Profile::Native => &Self::ALL,
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.key().eq_ignore_ascii_case(key.trim()))
    }
}

/// A computer player's difficulty level, as the Armada II family engines scale its build times
/// and costs by it: a computer seat of the easy, medium (STA64's normal) or hard kind; the
/// engines' fourth, hardest computer kind takes the hard entries (read from the executable,
/// static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AiDifficulty {
    Easy = 0,
    Medium = 1,
    Hard = 2,
}

/// The other `RTS_CFG.h` keys STA2 Classic Enhanced Gameplay changes against
/// STA2 Classic (six of the eight changed lines CON-34's coverage report
/// finds in the installed headers; the other two are [`AutonomyRules`]),
/// typed so the digest names them. `None`: the header
/// does not set the key; no default is invented where the original engine's
/// own default is not known. No sim system consumes them yet; they are
/// rules, so peers must agree on them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CfgRules {
    /// `SHIELD_DAMAGE_PROTECTION` (float; Classic 0.8, Enhanced 0.9).
    pub shield_damage_protection: Option<Fixed>,
    /// `REPAIR_SHIP_DISTANCE` (float; Classic 180, Enhanced 230).
    pub repair_ship_distance: Option<Fixed>,
    /// `BASE_CREW_PER_SEC` (float; Enhanced only, 30). See
    /// [`yard_crew_per_sec`](CfgRules::yard_crew_per_sec).
    pub base_crew_per_sec: Option<Fixed>,
    /// `cfgFREIGHTERS_PER_NEBULA` (int; Classic 1, Enhanced 3).
    pub freighters_per_nebula: Option<i64>,
    /// `HARD_AI_COST_HANDICAP` (float; Classic 0.6, Enhanced 0.5).
    pub hard_ai_cost_handicap: Option<Fixed>,
    /// `HARD_AI_SPEED_HANDICAP` (float; Classic 0.7, Enhanced 0.6).
    pub hard_ai_speed_handicap: Option<Fixed>,
    /// `MEDIUM_AI_COST_HANDICAP` (float): see [`ai_cost_handicap`](CfgRules::ai_cost_handicap).
    pub medium_ai_cost_handicap: Option<Fixed>,
    /// `MEDIUM_AI_SPEED_HANDICAP` (float): see [`ai_speed_handicap`](CfgRules::ai_speed_handicap).
    pub medium_ai_speed_handicap: Option<Fixed>,
    /// `EASY_AI_COST_HANDICAP` (float).
    pub easy_ai_cost_handicap: Option<Fixed>,
    /// `EASY_AI_SPEED_HANDICAP` (float).
    pub easy_ai_speed_handicap: Option<Fixed>,
    /// `cfgFACING_WEIGHT` (float; 0.2 in every Armada II family header): the
    /// share of a hit's system-location weight that comes from the distance of
    /// the shooter's firing node to each system's aim hardpoints (SIM-39; the
    /// blend is in `sta_sim`'s casualty roll, made when a shot is fired).
    pub facing_weight: Option<Fixed>,
    /// `cfgFACING_CONSTANT` (int; 3): the distance falloff of that blend.
    pub facing_constant: Option<i64>,
    /// `DECONSTRUCT_PERCENT_TIME` (float; A2 0.67, Roots 0.3): a recycle takes this share of
    /// the unit's build time (SIM-45, read from the executable, static).
    pub deconstruct_percent_time: Option<Fixed>,
    /// `cfgBIOMATTER_RECYCLE_FRACTION` (float; A2 0, Roots 0.5): the share of the biomatter cost
    /// a recycle returns (SIM-45, read from the executable, static).
    pub biomatter_recycle_fraction: Option<Fixed>,
    /// `MAP_EDGE_BUFFER` (float): the Armada II family's build sites keep their
    /// footprint clearance strictly this far inside the map (read from the
    /// executable, static). Read it through [`map_edge_margin`](CfgRules::map_edge_margin).
    pub map_edge_buffer: Option<Fixed>,
    /// `SYSTEM_HITPOINTS_BONUS` (int): added to every system with positive hit points when the
    /// install is loaded (`unit::add_system_hit_point_bonus`); not digested here, the unit hit
    /// points that carry it are.
    pub system_hitpoints_bonus: Option<i64>,
    /// `USE_SYSTEM_HITPOINTS` (int): Armada I adds the bonus only when this is not 0.
    pub use_system_hitpoints: Option<i64>,
    /// `cfgFREIGHTERS_PER_MOON` (int): how many computer-player freighters a resource node takes
    /// when one picks its own node (stock: a count; Fleet Operations: summed `freighterSize`).
    pub freighters_per_moon: Option<i64>,
    /// `cfgRESOURCE_THREAT_PENALTY_COEFFICIENT` (float): scales the threat a computer player's
    /// freighter weighs against a node's distance when it picks its own node.
    pub resource_threat_penalty_coefficient: Option<Fixed>,
    /// `EASY_MINING_MODIFIER` (float): the factor on the human player's mining in a single-player
    /// campaign mission on the easy level ([`mining_difficulty_factor`](CfgRules::mining_difficulty_factor)).
    pub easy_mining_modifier: Option<Fixed>,
    /// `HARD_MINING_MODIFIER` (float): the same on the hard and hardcore levels.
    pub hard_mining_modifier: Option<Fixed>,
    /// `STATION_PLACEMENT_GRID_SIZE` (float): the side of the engine's station placement cells, which a
    /// `footprintAligned` station's build site snaps to ([`station_grid_size`](CfgRules::station_grid_size)).
    pub station_placement_grid_size: Option<Fixed>,
    /// `EASY_AI_CLOAK_PERCENT` (float): see [`ai_cloak_percent`](CfgRules::ai_cloak_percent).
    pub easy_ai_cloak_percent: Option<Fixed>,
    /// `MEDIUM_AI_CLOAK_PERCENT` (float).
    pub medium_ai_cloak_percent: Option<Fixed>,
    /// `HARD_AI_CLOAK_PERCENT` (float).
    pub hard_ai_cloak_percent: Option<Fixed>,
    /// `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` (float): see
    /// [`min_move_distance_for_cloak`](CfgRules::min_move_distance_for_cloak).
    pub min_move_for_cloak: Option<Fixed>,
    /// `cfgPLANET_BASE_BUILD_BUFFER` (float): see [`planet_base_distance`](CfgRules::planet_base_distance).
    pub planet_base_build_buffer: Option<Fixed>,
    /// `cfgRESOURCE_LATINUM_SPACING` (float): see [`resource_base_spacing`](CfgRules::resource_base_spacing).
    pub resource_latinum_spacing: Option<Fixed>,
    /// `EASY_DAMAGE` (float): the factor on the damage the human player's units take in a single-player campaign
    /// mission on the easy level ([`damage_difficulty_factor`](CfgRules::damage_difficulty_factor)).
    pub easy_damage: Option<Fixed>,
    /// `HARD_DAMAGE` (float): the same on the hard and hardcore levels.
    pub hard_damage: Option<Fixed>,
    /// `EASY_SPECIAL_WEAPON_FIRE_MODIFIER` (float): see
    /// [`special_weapon_fire_modifier`](CfgRules::special_weapon_fire_modifier).
    pub easy_special_weapon_fire: Option<Fixed>,
    /// `DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIER` (float).
    pub default_special_weapon_fire: Option<Fixed>,
    /// `HARD_SPECIAL_WEAPON_FIRE_MODIFIER` (float).
    pub hard_special_weapon_fire: Option<Fixed>,
    /// `MEDIUM_AI_COST_AND_SPEED_HANDICAP` (float, Armada I): see
    /// [`ai_cost_and_speed_handicap`](CfgRules::ai_cost_and_speed_handicap).
    pub medium_ai_cost_and_speed: Option<Fixed>,
    /// `HARD_AI_COST_AND_SPEED_HANDICAP` (float, Armada I).
    pub hard_ai_cost_and_speed: Option<Fixed>,
}

impl CfgRules {
    /// The engine's yard crew refill rate when `RTS_CFG.h` does not set
    /// `BASE_CREW_PER_SEC` (read from the executable, static).
    pub const DEFAULT_CREW_PER_SEC: i32 = 20;

    /// Crew per second a yard refills (`BASE_CREW_PER_SEC`, D9): the header's
    /// value, else 20. A negative value reads as 0. No sim system refills
    /// crew at a yard yet; this is the rate it will use.
    pub fn yard_crew_per_sec(&self) -> Fixed {
        self.base_crew_per_sec.unwrap_or(Fixed::from_int(Self::DEFAULT_CREW_PER_SEC)).max(Fixed::ZERO)
    }

    /// `MAP_EDGE_BUFFER` when the header does not set it: the engine's own value (read from the
    /// executables, static; the same in every Armada II family engine).
    pub const DEFAULT_MAP_EDGE_BUFFER: Fixed = Fixed::from_int(100);

    /// How far inside the map the Armada II family keeps build sites, open spots and scout points:
    /// `MAP_EDGE_BUFFER`, else the engine's own margin.
    pub fn map_edge_margin(&self) -> Fixed {
        self.map_edge_buffer.unwrap_or(Self::DEFAULT_MAP_EDGE_BUFFER)
    }

    /// The side of the station placement cells: `STATION_PLACEMENT_GRID_SIZE`, else the engine's own
    /// ([`DEFAULT_STATION_PLACEMENT_GRID_SIZE`](crate::def::DEFAULT_STATION_PLACEMENT_GRID_SIZE)).
    pub fn station_grid_size(&self) -> Fixed {
        self.station_placement_grid_size.unwrap_or_else(|| Fixed::from_f64(crate::def::DEFAULT_STATION_PLACEMENT_GRID_SIZE))
    }

    /// `EASY_MINING_MODIFIER` when the header does not set it: the engine's own value (read from
    /// the executable, static).
    pub const DEFAULT_EASY_MINING_MODIFIER: Fixed = Fixed::from_int(2);
    /// `HARD_MINING_MODIFIER` when the header does not set it: the engine's own value (read from
    /// the executable, static).
    pub const DEFAULT_HARD_MINING_MODIFIER: Fixed = Fixed::from_bits(Fixed::ONE.to_bits() / 2);

    /// The factor a single-player campaign's difficulty puts on the human player's mining, freighter
    /// and orbital income alike: easy takes `EASY_MINING_MODIFIER`, hard and hardcore take
    /// `HARD_MINING_MODIFIER` (the engine reads hardcore as hard here), normal none; each the
    /// header's value, else the engine's. Armada II family only (read from the executable, static;
    /// the Fleet Operations hooks and Roots leave the rule alone, derived). `None`: no factor.
    pub fn mining_difficulty_factor(&self, difficulty: crate::Difficulty) -> Option<Fixed> {
        match difficulty {
            crate::Difficulty::Normal => None,
            crate::Difficulty::Easy => Some(self.easy_mining_modifier.unwrap_or(Self::DEFAULT_EASY_MINING_MODIFIER)),
            crate::Difficulty::Hard | crate::Difficulty::Hardcore => {
                Some(self.hard_mining_modifier.unwrap_or(Self::DEFAULT_HARD_MINING_MODIFIER))
            }
        }
    }

    /// `EASY_DAMAGE` when the header does not set it: the engines' own value (read from the Armada I and the stock
    /// Armada II executable, static).
    pub const DEFAULT_EASY_DAMAGE: Fixed = Fixed::from_bits(Fixed::ONE.to_bits() / 2);
    /// `HARD_DAMAGE` when the header does not set it (as [`DEFAULT_EASY_DAMAGE`](CfgRules::DEFAULT_EASY_DAMAGE)).
    pub const DEFAULT_HARD_DAMAGE: Fixed = Fixed::from_int(2);

    /// The factor a single-player campaign's difficulty puts on the damage the human player's craft and stations take:
    /// easy takes `EASY_DAMAGE`, hard and hardcore take `HARD_DAMAGE`, normal none; each the header's value, else the
    /// engine's (read from the executables, static). Armada I has no hardcore level: that it counts as hard there is
    /// STA64's own. `None`: no factor.
    pub fn damage_difficulty_factor(&self, difficulty: crate::Difficulty) -> Option<Fixed> {
        match difficulty {
            crate::Difficulty::Normal => None,
            crate::Difficulty::Easy => Some(self.easy_damage.unwrap_or(Self::DEFAULT_EASY_DAMAGE)),
            crate::Difficulty::Hard | crate::Difficulty::Hardcore => Some(self.hard_damage.unwrap_or(Self::DEFAULT_HARD_DAMAGE)),
        }
    }

    /// The engines' `*_SPECIAL_WEAPON_FIRE_MODIFIER` when the header does not set them, easy, normal and hard (read
    /// from the Armada I and the stock Armada II executable, static).
    pub const DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIERS: [Fixed; 3] = [Fixed::from_int(2), Fixed::ONE, Fixed::from_bits(Fixed::ONE.to_bits() / 4)];

    /// The factor on the wait between two special weapons a team's units choose by themselves: the level's `EASY_`,
    /// `DEFAULT_` or `HARD_SPECIAL_WEAPON_FIRE_MODIFIER`, else the engine's own. Hardcore takes the hard entry (read
    /// from the executables, static).
    pub fn special_weapon_fire_modifier(&self, level: crate::Difficulty) -> Fixed {
        let [easy, normal, hard] = Self::DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIERS;
        match level {
            crate::Difficulty::Easy => self.easy_special_weapon_fire.unwrap_or(easy),
            crate::Difficulty::Normal => self.default_special_weapon_fire.unwrap_or(normal),
            crate::Difficulty::Hard | crate::Difficulty::Hardcore => self.hard_special_weapon_fire.unwrap_or(hard),
        }
    }

    /// The Armada I engine's `MEDIUM_` and `HARD_AI_COST_AND_SPEED_HANDICAP` when the header does not set them (read
    /// from the executable, static).
    pub const DEFAULT_AI_COST_AND_SPEED: (f32, f32) = (0.75, 0.5);

    /// The one factor an Armada I computer player of `level` has on its costs and its build times: the level's
    /// `MEDIUM_` or `HARD_AI_COST_AND_SPEED_HANDICAP`, else the engine's own; none on the easy level, which has no key
    /// (read from the executable, static). In single precision.
    pub fn ai_cost_and_speed_handicap(&self, level: AiDifficulty) -> Option<f32> {
        let (medium, hard) = Self::DEFAULT_AI_COST_AND_SPEED;
        match level {
            AiDifficulty::Easy => None,
            AiDifficulty::Medium => Some(self.medium_ai_cost_and_speed.map_or(medium, Fixed::to_f32)),
            AiDifficulty::Hard => Some(self.hard_ai_cost_and_speed.map_or(hard, Fixed::to_f32)),
        }
    }

    /// The engine's computer-player handicaps when `RTS_CFG.h` does not set them, per level
    /// ([`AiDifficulty`]), as `(build-time factor, cost factor)`: the same in the stock Armada II
    /// executable and the Roots engine (read from the executables, static).
    pub const DEFAULT_AI_HANDICAPS: [(f32, f32); 3] = [(1.2, 1.2), (0.75, 0.75), (0.5, 0.5)];

    /// The factor a computer player of `level` builds its items' build time with: the
    /// level's `EASY_`, `MEDIUM_` or `HARD_AI_SPEED_HANDICAP`, else the engine's own
    /// ([`DEFAULT_AI_HANDICAPS`](CfgRules::DEFAULT_AI_HANDICAPS)). In single precision, as the
    /// header's `float` reads.
    pub fn ai_speed_handicap(&self, level: AiDifficulty) -> f32 {
        let set = match level {
            AiDifficulty::Easy => self.easy_ai_speed_handicap,
            AiDifficulty::Medium => self.medium_ai_speed_handicap,
            AiDifficulty::Hard => self.hard_ai_speed_handicap,
        };
        set.map_or(Self::DEFAULT_AI_HANDICAPS[level as usize].0, Fixed::to_f32)
    }

    /// The factor a computer player of `level` pays its build costs with: the level's `EASY_`,
    /// `MEDIUM_` or `HARD_AI_COST_HANDICAP`, else the engine's own
    /// ([`DEFAULT_AI_HANDICAPS`](CfgRules::DEFAULT_AI_HANDICAPS)). In single precision.
    pub fn ai_cost_handicap(&self, level: AiDifficulty) -> f32 {
        let set = match level {
            AiDifficulty::Easy => self.easy_ai_cost_handicap,
            AiDifficulty::Medium => self.medium_ai_cost_handicap,
            AiDifficulty::Hard => self.hard_ai_cost_handicap,
        };
        set.map_or(Self::DEFAULT_AI_HANDICAPS[level as usize].1, Fixed::to_f32)
    }

    /// The engine's chance that a computer player's craft cloaks, in percent per level, when `RTS_CFG.h` does not
    /// set it (read from the stock Armada II executable, static; taken over for the rest of the family).
    pub const DEFAULT_AI_CLOAK_PERCENTS: [Fixed; 3] = [Fixed::from_int(25), Fixed::from_int(50), Fixed::from_int(75)];
    /// The engine's `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` when the header does not set it (as
    /// [`DEFAULT_AI_CLOAK_PERCENTS`](CfgRules::DEFAULT_AI_CLOAK_PERCENTS)).
    pub const DEFAULT_MIN_MOVE_FOR_CLOAK: Fixed = Fixed::from_int(1500);

    /// The chance, in percent, that a craft of a computer player of `level` cloaks when it takes a long move or
    /// starts to scout: the level's `EASY_`, `MEDIUM_` or `HARD_AI_CLOAK_PERCENT`, else the engine's own
    /// ([`DEFAULT_AI_CLOAK_PERCENTS`](CfgRules::DEFAULT_AI_CLOAK_PERCENTS)).
    pub fn ai_cloak_percent(&self, level: AiDifficulty) -> Fixed {
        let set = match level {
            AiDifficulty::Easy => self.easy_ai_cloak_percent,
            AiDifficulty::Medium => self.medium_ai_cloak_percent,
            AiDifficulty::Hard => self.hard_ai_cloak_percent,
        };
        set.unwrap_or(Self::DEFAULT_AI_CLOAK_PERCENTS[level as usize])
    }

    /// How far a computer player's craft must be sent before it may cloak for the way:
    /// `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK`, else the engine's own.
    pub fn min_move_distance_for_cloak(&self) -> Fixed {
        self.min_move_for_cloak.unwrap_or(Self::DEFAULT_MIN_MOVE_FOR_CLOAK)
    }

    /// The engine's `cfgPLANET_BASE_BUILD_BUFFER` when the header does not set it (read from the stock Armada II
    /// executable, static; taken over for the rest of the family).
    pub const DEFAULT_PLANET_BASE_BUILD_BUFFER: Fixed = Fixed::from_int(800);
    /// The engine's `cfgRESOURCE_LATINUM_SPACING` when the header does not set it (as
    /// [`DEFAULT_PLANET_BASE_BUILD_BUFFER`](CfgRules::DEFAULT_PLANET_BASE_BUILD_BUFFER)).
    pub const DEFAULT_RESOURCE_LATINUM_SPACING: Fixed = Fixed::from_int(500);

    /// How far from a planet's surface a computer player founds a base beside it: `cfgPLANET_BASE_BUILD_BUFFER`,
    /// else the engine's own.
    pub fn planet_base_distance(&self) -> Fixed {
        self.planet_base_build_buffer.unwrap_or(Self::DEFAULT_PLANET_BASE_BUILD_BUFFER)
    }

    /// A computer player founds no base at a resource nearer than this to what another of its bases was founded at:
    /// `cfgRESOURCE_LATINUM_SPACING`, else the engine's own.
    pub fn resource_base_spacing(&self) -> Fixed {
        self.resource_latinum_spacing.unwrap_or(Self::DEFAULT_RESOURCE_LATINUM_SPACING)
    }

    /// The keys, in the order of [`texts`](CfgRules::texts).
    pub const KEYS: [&'static str; 33] = [
        "BASE_CREW_PER_SEC",
        "HARD_AI_COST_HANDICAP",
        "HARD_AI_SPEED_HANDICAP",
        "REPAIR_SHIP_DISTANCE",
        "SHIELD_DAMAGE_PROTECTION",
        "cfgFREIGHTERS_PER_NEBULA",
        "cfgFACING_WEIGHT",
        "cfgFACING_CONSTANT",
        "DECONSTRUCT_PERCENT_TIME",
        "cfgBIOMATTER_RECYCLE_FRACTION",
        "MAP_EDGE_BUFFER",
        "cfgFREIGHTERS_PER_MOON",
        "cfgRESOURCE_THREAT_PENALTY_COEFFICIENT",
        "EASY_MINING_MODIFIER",
        "HARD_MINING_MODIFIER",
        "STATION_PLACEMENT_GRID_SIZE",
        "MEDIUM_AI_COST_HANDICAP",
        "MEDIUM_AI_SPEED_HANDICAP",
        "EASY_AI_COST_HANDICAP",
        "EASY_AI_SPEED_HANDICAP",
        "EASY_AI_CLOAK_PERCENT",
        "MEDIUM_AI_CLOAK_PERCENT",
        "HARD_AI_CLOAK_PERCENT",
        "cfg_MIN_MOVE_DISTANCE_FOR_CLOAK",
        "cfgPLANET_BASE_BUILD_BUFFER",
        "cfgRESOURCE_LATINUM_SPACING",
        "EASY_DAMAGE",
        "HARD_DAMAGE",
        "EASY_SPECIAL_WEAPON_FIRE_MODIFIER",
        "DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIER",
        "HARD_SPECIAL_WEAPON_FIRE_MODIFIER",
        "MEDIUM_AI_COST_AND_SPEED_HANDICAP",
        "HARD_AI_COST_AND_SPEED_HANDICAP",
    ];

    /// Each value as the digest renders it (`unset` when absent), in
    /// [`KEYS`](CfgRules::KEYS) order.
    fn texts(&self) -> [String; 33] {
        let real = |v: Option<Fixed>| v.map_or_else(|| "unset".to_owned(), crate::digest::fixed_text);
        let int = |v: Option<i64>| v.map_or_else(|| "unset".to_owned(), |v| v.to_string());
        [
            real(self.base_crew_per_sec),
            real(self.hard_ai_cost_handicap),
            real(self.hard_ai_speed_handicap),
            real(self.repair_ship_distance),
            real(self.shield_damage_protection),
            int(self.freighters_per_nebula),
            real(self.facing_weight),
            int(self.facing_constant),
            real(self.deconstruct_percent_time),
            real(self.biomatter_recycle_fraction),
            real(self.map_edge_buffer),
            int(self.freighters_per_moon),
            real(self.resource_threat_penalty_coefficient),
            real(self.easy_mining_modifier),
            real(self.hard_mining_modifier),
            real(self.station_placement_grid_size),
            real(self.medium_ai_cost_handicap),
            real(self.medium_ai_speed_handicap),
            real(self.easy_ai_cost_handicap),
            real(self.easy_ai_speed_handicap),
            real(self.easy_ai_cloak_percent),
            real(self.medium_ai_cloak_percent),
            real(self.hard_ai_cloak_percent),
            real(self.min_move_for_cloak),
            real(self.planet_base_build_buffer),
            real(self.resource_latinum_spacing),
            real(self.easy_damage),
            real(self.hard_damage),
            real(self.easy_special_weapon_fire),
            real(self.default_special_weapon_fire),
            real(self.hard_special_weapon_fire),
            real(self.medium_ai_cost_and_speed),
            real(self.hard_ai_cost_and_speed),
        ]
    }

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> CfgRules {
        let mut warn = |key: &str, what: &str| warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not {what}; treated as unset")));
        let mut real = |key: &str| {
            cfg.raw(key)?;
            // As the header's `float` reads (f32), so equal text is equal everywhere.
            let v = cfg.f32(key).filter(|v| v.is_finite() && v.abs() <= 1.0e9).map(|v| Fixed::from_f64(v as f64));
            if v.is_none() {
                warn(key, "a number");
            }
            v
        };
        let shield_damage_protection = real("SHIELD_DAMAGE_PROTECTION");
        let repair_ship_distance = real("REPAIR_SHIP_DISTANCE");
        let base_crew_per_sec = real("BASE_CREW_PER_SEC");
        let hard_ai_cost_handicap = real("HARD_AI_COST_HANDICAP");
        let hard_ai_speed_handicap = real("HARD_AI_SPEED_HANDICAP");
        let medium_ai_cost_handicap = real("MEDIUM_AI_COST_HANDICAP");
        let medium_ai_speed_handicap = real("MEDIUM_AI_SPEED_HANDICAP");
        let easy_ai_cost_handicap = real("EASY_AI_COST_HANDICAP");
        let easy_ai_speed_handicap = real("EASY_AI_SPEED_HANDICAP");
        let facing_weight = real("cfgFACING_WEIGHT");
        let deconstruct_percent_time = real("DECONSTRUCT_PERCENT_TIME");
        let biomatter_recycle_fraction = real("cfgBIOMATTER_RECYCLE_FRACTION");
        let map_edge_buffer = real("MAP_EDGE_BUFFER");
        let resource_threat_penalty_coefficient = real("cfgRESOURCE_THREAT_PENALTY_COEFFICIENT");
        let easy_mining_modifier = real("EASY_MINING_MODIFIER");
        let hard_mining_modifier = real("HARD_MINING_MODIFIER");
        let station_placement_grid_size = real("STATION_PLACEMENT_GRID_SIZE");
        let easy_ai_cloak_percent = real("EASY_AI_CLOAK_PERCENT");
        let medium_ai_cloak_percent = real("MEDIUM_AI_CLOAK_PERCENT");
        let hard_ai_cloak_percent = real("HARD_AI_CLOAK_PERCENT");
        let min_move_for_cloak = real("cfg_MIN_MOVE_DISTANCE_FOR_CLOAK");
        let planet_base_build_buffer = real("cfgPLANET_BASE_BUILD_BUFFER");
        let resource_latinum_spacing = real("cfgRESOURCE_LATINUM_SPACING");
        let easy_damage = real("EASY_DAMAGE");
        let hard_damage = real("HARD_DAMAGE");
        let easy_special_weapon_fire = real("EASY_SPECIAL_WEAPON_FIRE_MODIFIER");
        let default_special_weapon_fire = real("DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIER");
        let hard_special_weapon_fire = real("HARD_SPECIAL_WEAPON_FIRE_MODIFIER");
        let medium_ai_cost_and_speed = real("MEDIUM_AI_COST_AND_SPEED_HANDICAP");
        let hard_ai_cost_and_speed = real("HARD_AI_COST_AND_SPEED_HANDICAP");
        let mut int = |key: &str| {
            cfg.raw(key)?;
            let v = cfg.i64(key).map(|v| v.clamp(-1_000_000_000, 1_000_000_000));
            if v.is_none() {
                warn(key, "a whole number");
            }
            v
        };
        CfgRules {
            shield_damage_protection,
            repair_ship_distance,
            base_crew_per_sec,
            freighters_per_nebula: int("cfgFREIGHTERS_PER_NEBULA"),
            hard_ai_cost_handicap,
            hard_ai_speed_handicap,
            medium_ai_cost_handicap,
            medium_ai_speed_handicap,
            easy_ai_cost_handicap,
            easy_ai_speed_handicap,
            facing_weight,
            facing_constant: int("cfgFACING_CONSTANT"),
            deconstruct_percent_time,
            biomatter_recycle_fraction,
            map_edge_buffer,
            system_hitpoints_bonus: int(SYSTEM_HITPOINTS_BONUS_KEY),
            use_system_hitpoints: int(USE_SYSTEM_HITPOINTS_KEY),
            freighters_per_moon: int("cfgFREIGHTERS_PER_MOON"),
            resource_threat_penalty_coefficient,
            easy_mining_modifier,
            hard_mining_modifier,
            station_placement_grid_size,
            easy_ai_cloak_percent,
            medium_ai_cloak_percent,
            hard_ai_cloak_percent,
            min_move_for_cloak,
            planet_base_build_buffer,
            resource_latinum_spacing,
            easy_damage,
            hard_damage,
            easy_special_weapon_fire,
            default_special_weapon_fire,
            hard_special_weapon_fire,
            medium_ai_cost_and_speed,
            hard_ai_cost_and_speed,
        }
    }
}

/// The path planner's terrain costs (SIM-23), from `RTS_CFG.h`'s PATHING
/// block. Missing keys keep the stock value, which Armada II and Fleet
/// Operations ship identically. Costs are on the scale of
/// `DEFAULT_TERRAIN_VALUE`; `IMPASSABLE_TERRAIN` marks a blocked cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathingRules {
    /// `USE_PATH_PLANNING` (1).
    pub enabled: bool,
    /// `DEFAULT_TERRAIN_VALUE` (100): open space.
    pub default_cost: i64,
    /// `IMPASSABLE_TERRAIN` (-1).
    pub impassable: i64,
    /// `OFF_MAP_PATHING_COST` (90000): outside the map, when a unit may go there.
    pub off_map_cost: i64,
    /// `NEBULAE_PATHING_COST` (300): a nebula whose ODF sets no `pathing_cost`.
    pub nebula_cost: i64,
    /// `NEBULAE_PATHING_SAFETY_COEFFICIENT` (1.8): nebula radius multiplier.
    pub nebula_safety: Fixed,
    /// `HIGHEST_QUADTREE_GRID_RESOLUTION` (50): the finest planner cell, units.
    pub resolution: Fixed,
}

impl Default for PathingRules {
    fn default() -> Self {
        PathingRules {
            enabled: true,
            default_cost: 100,
            impassable: -1,
            off_map_cost: 90_000,
            nebula_cost: 300,
            // As the header's `float` reads (f32), so stock and absent agree.
            nebula_safety: Fixed::from_f64(1.8f32 as f64),
            resolution: Fixed::from_int(50),
        }
    }
}

impl PathingRules {
    const KEYS: [&'static str; 7] = [
        "USE_PATH_PLANNING",
        "DEFAULT_TERRAIN_VALUE",
        "IMPASSABLE_TERRAIN",
        "OFF_MAP_PATHING_COST",
        "NEBULAE_PATHING_COST",
        "NEBULAE_PATHING_SAFETY_COEFFICIENT",
        "HIGHEST_QUADTREE_GRID_RESOLUTION",
    ];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> Option<Self> {
        if !Self::KEYS.iter().any(|k| cfg.raw(k).is_some()) {
            return None;
        }
        let stock = Self::default();
        let mut bad = |key: &str| warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number; the stock value is used")));
        let mut int = |key: &str, default: i64| match cfg.raw(key) {
            None => default,
            Some(_) => cfg.i64(key).or_else(|| cfg.f32(key).filter(|v| v.is_finite()).map(|v| v.round() as i64)).map(|v| v.clamp(-1_000_000_000, 1_000_000_000)).unwrap_or_else(|| { bad(key); default }),
        };
        let enabled = int("USE_PATH_PLANNING", 1) != 0;
        let default_cost = int("DEFAULT_TERRAIN_VALUE", stock.default_cost);
        let impassable = int("IMPASSABLE_TERRAIN", stock.impassable);
        let off_map_cost = int("OFF_MAP_PATHING_COST", stock.off_map_cost);
        let nebula_cost = int("NEBULAE_PATHING_COST", stock.nebula_cost);
        let mut real = |key: &str, default: Fixed| match cfg.raw(key) {
            None => default,
            Some(_) => match cfg.f32(key).filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0e6) {
                Some(v) => Fixed::from_f64(v as f64),
                None => { warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number; the stock value is used"))); default }
            },
        };
        Some(PathingRules {
            enabled,
            default_cost,
            impassable,
            off_map_cost,
            nebula_cost,
            nebula_safety: real("NEBULAE_PATHING_SAFETY_COEFFICIENT", stock.nebula_safety),
            resolution: real("HIGHEST_QUADTREE_GRID_RESOLUTION", stock.resolution),
        })
    }

    /// Each value as the digest renders it, in [`KEYS`](PathingRules::KEYS) order.
    fn texts(&self) -> [String; 7] {
        let f = crate::digest::fixed_text;
        [
            u8::from(self.enabled).to_string(),
            self.default_cost.to_string(),
            self.impassable.to_string(),
            self.off_map_cost.to_string(),
            self.nebula_cost.to_string(),
            f(self.nebula_safety),
            f(self.resolution),
        ]
    }
}

/// The group-movement keys of `RTS_CFG.h` (CON-59, ADR 0011 G12) as the header
/// authors them: `None` where it sets none (the profile's default then applies,
/// see [`GroupRules`]). Read from data; the keys are digested when they differ
/// from the profile's default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupCfg {
    /// `FORMATION_SPACING`: the unit formation files are written in, world units.
    pub formation_spacing: Option<Fixed>,
    /// `FORMATION_LEADER_SLOWDOWN`: the factor the group leader's speed is held
    /// to (G7).
    pub leader_slowdown: Option<Fixed>,
    /// `cfgDEFAULT_TO_FORMATION_MOVE`: the default move mode of the Armada II
    /// family, true for the formation move (G4). Read by every profile but
    /// Armada I.
    pub default_to_formation_move: Option<bool>,
    /// `DEFAULT_TO_FORMATION_MOVE`: the same rule under Armada I's spelling
    /// (G4); read by Armada I only, the other spelling is ignored there.
    pub a1_default_to_formation_move: Option<bool>,
    /// `FORMATIONS_RELATIVE_TO_SHIP`: Armada I's rule (ADR 0011 G8, a profile
    /// rule under ADR 0004 D2); read and digested under Armada I only. INTERIM:
    /// whether another profile has the rule is not established.
    pub formations_relative_to_ship: Option<bool>,
}

impl GroupCfg {
    pub const KEYS: [&'static str; 5] = [
        "FORMATION_SPACING",
        "FORMATION_LEADER_SLOWDOWN",
        "cfgDEFAULT_TO_FORMATION_MOVE",
        "DEFAULT_TO_FORMATION_MOVE",
        "FORMATIONS_RELATIVE_TO_SHIP",
    ];

    fn from_cfg(cfg: &CfgH, warnings: &mut Vec<Warning>) -> GroupCfg {
        let mut real = |key: &str, max: f32| -> Option<Fixed> {
            cfg.raw(key)?;
            match cfg.f32(key).filter(|v| v.is_finite() && *v > 0.0 && *v <= max) {
                Some(v) => Some(Fixed::from_f64(f64::from(v))),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a positive number; the profile default is used")));
                    None
                }
            }
        };
        let formation_spacing = real(Self::KEYS[0], 1.0e4);
        let leader_slowdown = real(Self::KEYS[1], 100.0);
        let mut flag = |key: &str| -> Option<bool> {
            cfg.raw(key)?;
            match cfg.f32(key).filter(|v| v.is_finite()) {
                Some(v) => Some(v != 0.0),
                None => {
                    warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a number; the profile default is used")));
                    None
                }
            }
        };
        let default_to_formation_move = flag(Self::KEYS[2]);
        let a1_default_to_formation_move = flag(Self::KEYS[3]);
        let formations_relative_to_ship = flag(Self::KEYS[4]);
        GroupCfg { formation_spacing, leader_slowdown, default_to_formation_move, a1_default_to_formation_move, formations_relative_to_ship }
    }
}

/// The group-movement rules the simulation reads (ADR 0011 G12), resolved for a
/// profile: the header's keys ([`GroupCfg`]) over the profile's defaults, and
/// the constants the executables carry, which no header sets.
///
/// Evidence of the defaults: the leader slowdown (1.0 in stock Armada II, Fleet
/// Operations 3.2.7 and Roots, 0.9 in Armada I) and the default move mode per
/// profile (ADR 0011 G4) are read from data. The spacing
/// default is needed so that formation files can be scaled when a header sets
/// no spacing; its number was read from data while building CON-59, not from
/// the ADR. What the engine does for an absent key was not read, so all key
/// defaults are INTERIM. Armada I's cluster radius is read from its executable.
/// The other constants are the Armada II executable's (read, static; not
/// measured); Armada I takes them too, where the stuck-follower rule is STA64's
/// own (G6) and its dissolve constants are not read (INTERIM).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupRules {
    /// `FORMATION_SPACING`, world units.
    pub formation_spacing: Fixed,
    /// `FORMATION_LEADER_SLOWDOWN`.
    pub leader_slowdown: Fixed,
    /// The default move mode: true is the formation move (G4).
    pub default_to_formation_move: bool,
    /// Armada I's `FORMATIONS_RELATIVE_TO_SHIP` (G8); false under every other
    /// profile whatever the header says (interim, see [`GroupCfg`]).
    pub formations_relative_to_ship: bool,
    /// A craft joins a cluster whose centre is this near (G1).
    pub cluster_radius: Fixed,
    /// A follower farther than this from its slot point (G6)...
    pub stuck_far_distance: Fixed,
    /// ...that gained less than this...
    pub stuck_far_progress: Fixed,
    /// ...in this many seconds plans for itself.
    pub stuck_far_seconds: u32,
    /// Or farther than this with no progress...
    pub stuck_near_distance: Fixed,
    /// ...in this many seconds.
    pub stuck_near_seconds: u32,
    /// A follower plans again when its slot point has moved more than this.
    pub replan_distance: Fixed,
    /// The group is dissolved when this share, in percent, of its members...
    pub dissolve_share_percent: u32,
    /// ...is within this distance of the destination (G10).
    pub dissolve_distance: Fixed,
}

impl GroupRules {
    /// The defaults of `profile`: the key defaults (INTERIM, see the type) and
    /// the executables' constants. Native takes the Armada II family's, as
    /// STA64's own rules start from them.
    pub fn defaults(profile: crate::Profile) -> GroupRules {
        use crate::Profile::{Fo3, Sta1Classic};
        GroupRules {
            // INTERIM, read from data (see the type); not a measured rule.
            formation_spacing: Fixed::from_int(100),
            leader_slowdown: if profile == Sta1Classic { Fixed::from_f64(0.9f32 as f64) } else { Fixed::ONE },
            default_to_formation_move: !matches!(profile, Fo3 | Sta1Classic),
            formations_relative_to_ship: false,
            cluster_radius: Fixed::from_int(if profile == Sta1Classic { 800 } else { 1200 }),
            stuck_far_distance: Fixed::from_int(1000),
            stuck_far_progress: Fixed::from_int(100),
            stuck_far_seconds: 8,
            stuck_near_distance: Fixed::from_int(500),
            stuck_near_seconds: 16,
            replan_distance: Fixed::from_int(1500),
            dissolve_share_percent: 75,
            dissolve_distance: Fixed::from_int(700),
        }
    }

    fn resolved(cfg: &GroupCfg, profile: crate::Profile) -> GroupRules {
        let d = GroupRules::defaults(profile);
        GroupRules {
            formation_spacing: cfg.formation_spacing.unwrap_or(d.formation_spacing),
            leader_slowdown: cfg.leader_slowdown.unwrap_or(d.leader_slowdown),
            default_to_formation_move: if profile == crate::Profile::Sta1Classic { cfg.a1_default_to_formation_move } else { cfg.default_to_formation_move }
                .unwrap_or(d.default_to_formation_move),
            formations_relative_to_ship: profile == crate::Profile::Sta1Classic && cfg.formations_relative_to_ship.unwrap_or(d.formations_relative_to_ship),
            ..d
        }
    }
}

/// A race's starting forces, as the sim gives them (`Races::loadout_with_mode`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct StartRule {
    /// The race ODF's stem: unique, unlike the race key (`observer` and
    /// `federation` share `federation`).
    stem: String,
    race: String,
    /// `instantActionSlot`; which race a key means depends on it.
    slot: Option<i64>,
    normal: [i64; 4],
    lots: [i64; 4],
    crew: [Option<i64>; 2],
    /// `standardUnits`, as the race ODF lists them.
    units: Vec<String>,
    /// Alternative lists affect peer agreement only on Armada I.
    alternate: Option<[Vec<String>; 2]>,
}

impl Rules {
    pub fn normal_weapon_tech(&self) -> bool {
        self.normal_weapon_tech
    }

    pub fn with_normal_weapon_tech(mut self, enabled: bool) -> Self {
        self.normal_weapon_tech = enabled;
        self
    }

    /// Presentation only. Disabled unless the mounted mod selects the module.
    pub fn a2fo_muzzle_flashes(&self) -> bool {
        self.a2fo_muzzle_flashes
    }

    pub fn with_a2fo_muzzle_flashes(mut self, enabled: bool) -> Self {
        self.a2fo_muzzle_flashes = enabled;
        self
    }

    /// Presentation-only support for the installed build-tooltip module.
    pub fn a2fo_build_tooltips(&self) -> bool {
        self.a2fo_build_tooltips
    }

    pub(crate) fn with_a2fo_build_tooltips(mut self, enabled: bool) -> Self {
        self.a2fo_build_tooltips = enabled;
        self
    }

    /// Local HUD dispatch only. The selected yard is recorded in the ordinary order.
    pub fn a2fo_yard_routing(&self) -> bool {
        self.a2fo_yard_routing
    }

    pub fn with_a2fo_yard_routing(mut self, enabled: bool) -> Self {
        self.a2fo_yard_routing = enabled;
        self
    }

    pub fn a2fo_station_rotation(&self) -> bool {
        self.a2fo_station_rotation
    }

    pub fn with_a2fo_station_rotation(mut self, enabled: bool) -> Self {
        self.a2fo_station_rotation = enabled;
        self
    }

    pub fn a2fo_module_technology(&self) -> bool {
        self.a2fo_module_technology
    }

    pub fn with_a2fo_module_technology(mut self, enabled: bool) -> Self {
        self.a2fo_module_technology = enabled;
        self
    }

    pub(crate) fn with_legacy_nebula_sensors(mut self) -> Self {
        self.legacy_nebula_sensors = true;
        self
    }

    pub(crate) fn legacy_nebula_sensors(&self) -> bool {
        self.legacy_nebula_sensors
    }

    /// Minimum interval between neutral trader dispatches to the same station.
    pub fn ferengi_visit_ticks(&self) -> sta_core::Tick {
        self.ferengi_visit_ticks.unwrap_or(DEFAULT_FERENGI_VISIT)
    }

    /// Maximum effective ship-system pod tier (A2FO extension, default 6).
    pub fn upgrade_pod_maximum_tier(&self) -> u32 {
        self.upgrade_pod_maximum_tier.unwrap_or(6)
    }

    pub fn custom_fire_arcs(&self) -> bool {
        self.custom_fire_arcs.unwrap_or(true)
    }

    fn read_custom_fire_arcs(&mut self, cfg: &CfgH, warnings: &mut Vec<Warning>) {
        if cfg.raw(FIRE_ARC_KEY).is_none() { return; }
        match cfg.i64(FIRE_ARC_KEY) {
            Some(0) => self.custom_fire_arcs = Some(false),
            Some(1) => self.custom_fire_arcs = Some(true),
            _ => warnings.push(Warning::new("RTS_CFG.h", "firearc requires 0 or 1; last valid value retained")),
        }
    }

    fn read_upgrade_pod_maximum_tier(&mut self, cfg: &CfgH, warnings: &mut Vec<Warning>) {
        let key = "upgradePodMaximumTier";
        if cfg.raw(key).is_none() { return; }
        match cfg.i64(key).filter(|v| (3..=16).contains(v)) {
            Some(value) => self.upgrade_pod_maximum_tier = Some(value as u32),
            None => warnings.push(Warning::new("RTS_CFG.h", format!("{key} is not a whole number from 3 to 16; last valid value retained"))),
        }
    }

    pub fn from_header(text: &str) -> (Self, Vec<Warning>) {
        let cfg = CfgH::parse(text);
        let mut warnings = Vec::new();
        let mut rules = Self::default();
        rules.read_custom_fire_arcs(&cfg, &mut warnings);
        rules.read_upgrade_pod_maximum_tier(&cfg, &mut warnings);
        if cfg.raw("MP_OFFICER_LIMIT").is_some() {
            match (cfg.i64("MP_OFFICER_LIST_SIZE"), cfg.integer_pairs("MP_OFFICER_LIMIT")) {
                (Some(size), Some(rows)) if size >= 0 && usize::try_from(size).ok() == Some(rows.len())
                    && rows.iter().all(|(_, value)| i32::try_from(*value).is_ok() && *value >= 0) => {
                    rules.officer_limits = rows.into_iter().map(|(key, value)| OfficerLimit { key, value: value as i32 }).collect();
                }
                _ => warnings.push(Warning::new("RTS_CFG.h", "invalid MP_OFFICER_LIMIT/count or unresolved/nonnegative integer expression; officer maximum unavailable")),
            }
        } else if let Some(value) = cfg.i64("SINGLE_PLAYER_OFFICER_LIMIT") {
            if let Some(value) = i32::try_from(value).ok().filter(|v| *v >= 0) {
                rules.officer_limits.push(OfficerLimit {
                    key: "ol_normal".into(),
                    value,
                });
            } else {
                warnings.push(Warning::new(
                    "RTS_CFG.h",
                    "invalid SINGLE_PLAYER_OFFICER_LIMIT; officer maximum unavailable",
                ));
            }
        }
        rules.legacy_start = LegacyStart::from_cfg(&cfg, &mut warnings);
        rules.mission_start = MissionStart::from_cfg(&cfg, &mut warnings);
        rules.team_caps = TeamCaps::from_cfg(&cfg, &mut warnings);
        let mut dogfight = A1DogfightRules::default();
        if cfg.raw(A1DogfightRules::KEYS[0]).is_some() {
            match A1DogfightRules::pursuit_angle(&cfg).filter(|v| *v >= 0.0) {
                Some(v) => {
                    dogfight.pursuit_angle = Fixed::from_f64(f64::from(v).min(1.0e9));
                    rules.a2_dogfight.pursuit_angle = Some(dogfight.pursuit_angle);
                }
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{} is not a non-negative numeric angle; using the executable default", A1DogfightRules::KEYS[0]))),
            }
        }
        if cfg.raw(A1DogfightRules::KEYS[1]).is_some() {
            match cfg.f32(A1DogfightRules::KEYS[1]).filter(|v| v.is_finite() && *v >= 0.0) {
                Some(v) => dogfight.anchor_radius = Fixed::from_f64(f64::from(v).min(1.0e9)),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{} is not a non-negative numeric literal; using the executable default", A1DogfightRules::KEYS[1]))),
            }
        }
        rules.a1_dogfight = dogfight;
        if cfg.raw(CLOVERLEAF_RADIUS_KEY).is_some() {
            match cfg.f32(CLOVERLEAF_RADIUS_KEY).filter(|v| (0.0..=1.0e6).contains(v)) {
                Some(v) => rules.cloverleaf_radius_modifier = Some(Fixed::from_f64(f64::from(v))),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{CLOVERLEAF_RADIUS_KEY} is not a valid radius multiplier; using the stock default"))),
            }
        }
        if cfg.raw(DOGFIGHT_RADIUS_KEY).is_some() {
            match cfg.f32(DOGFIGHT_RADIUS_KEY).filter(|v| (0.0..=1.0e6).contains(v)) {
                Some(v) => rules.a2_dogfight.radius_modifier = Some(Fixed::from_f64(f64::from(v))),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{DOGFIGHT_RADIUS_KEY} is not a valid radius multiplier; using the executable default"))),
            }
        }
        rules.a1_combat_area = A1CombatArea::from_cfg(&cfg, &mut warnings);
        rules.a1_max_officers = cfg.raw("cfgMaxOfficers")
            .and_then(|_| cfg.i64("cfgMaxOfficers"))
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| *n >= 0);
        // Armada I has no multiplayer officer list: `cfgMaxOfficers` is the one cap.
        if rules.officer_limits.is_empty() && cfg.raw("MP_OFFICER_LIMIT").is_none() && cfg.raw("SINGLE_PLAYER_OFFICER_LIMIT").is_none() && cfg.raw("cfgMaxOfficers").is_some() {
            match cfg.i64("cfgMaxOfficers").and_then(|v| i32::try_from(v).ok()).filter(|v| *v >= 0) {
                Some(value) => rules.officer_limits.push(OfficerLimit { key: "ol_normal".into(), value }),
                None => warnings.push(Warning::new("RTS_CFG.h", "invalid cfgMaxOfficers; officer maximum unavailable")),
            }
        }
        rules.pathing = PathingRules::from_cfg(&cfg, &mut warnings);
        let starting = cfg.i64("STARTING_CREW_CAPACITY").filter(|c| *c >= 0).map(|c| c.min(1_000_000_000));
        let max_crew = cfg.i64("MAX_CREW").filter(|c| *c >= 0).map(|c| c.min(1_000_000_000));
        if starting.is_some() || max_crew.is_some() {
            rules.crew = Some(CrewRules { starting_capacity: starting, max_crew, clamps_stock: false, races: Vec::new() });
        } else if let Some(max) = cfg.i64("cfgMaxCrew").filter(|c| *c >= 0) {
            // Armada I: a team's capacity is `cfgMaxCrew` whatever it owns, until a map's
            // team table gives the team its own (read from the executable, static; measured).
            rules.crew = Some(CrewRules { starting_capacity: Some(max.min(1_000_000_000)), max_crew: None, clamps_stock: true, races: Vec::new() });
        }
        rules.population = PopulationRules::from_cfg(&cfg, &mut warnings);
        rules.autonomy = AutonomyRules::from_cfg(&cfg, &mut warnings);
        rules.approach = ApproachRules::from_cfg(&cfg, &mut warnings);
        rules.warp_routing = WarpRoutingRules::from_cfg(&cfg, &mut warnings);
        rules.cfg = CfgRules::from_cfg(&cfg, &mut warnings);
        rules.ferengi_visit_ticks = cfg.f32(FERENGI_VISIT_KEY).filter(|v| v.is_finite() && *v >= 0.0)
            .map(|seconds| (f64::from(seconds) * f64::from(sta_core::TICK_HZ)).ceil() as sta_core::Tick);
        rules.shots = ShotCfg::from_cfg(&cfg, &mut warnings);
        if cfg.raw(CINE_SOUND_DAMPENING_KEY).is_some() {
            match cfg.f32(CINE_SOUND_DAMPENING_KEY).filter(|v| v.is_finite() && (-1.0e6..=1.0e6).contains(v)) {
                Some(v) => rules.cine_sound_dampening = Some(Fixed::from_f64(f64::from(v))),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{CINE_SOUND_DAMPENING_KEY} is not a number; treated as unset"))),
            }
        }
        if cfg.raw(DEFAULT_GAMESPEED_KEY).is_some() {
            match cfg.i64(DEFAULT_GAMESPEED_KEY).filter(|v| (1..=1_000).contains(v)) {
                Some(v) => rules.game_speed.0 = Some(v),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{DEFAULT_GAMESPEED_KEY} is not a whole number from 1 to 1000; treated as unset"))),
            }
        }
        if cfg.raw(BUILDTIME_TOOLTIP_KEY).is_some() {
            match cfg.i64(BUILDTIME_TOOLTIP_KEY) {
                Some(v) => rules.build_time_tooltip = Some(v),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{BUILDTIME_TOOLTIP_KEY} is not a whole number; treated as unset"))),
            }
        }
        if cfg.raw(GAMESPEED_SCALING_KEY).is_some() {
            match cfg.f32(GAMESPEED_SCALING_KEY).filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0e3) {
                Some(v) => rules.game_speed.1 = Some(Fixed::from_f64(f64::from(v))),
                None => warnings.push(Warning::new("RTS_CFG.h", format!("{GAMESPEED_SCALING_KEY} is not a positive number; treated as unset"))),
            }
        }
        rules.overview = OverviewCfg::from_cfg(&cfg, &mut warnings);
        rules.strategic_view = StrategicViewCfg::from_cfg(&cfg, &mut warnings);
        rules.fields = FieldCfg::from_cfg(&cfg, &mut warnings);
        rules.group = GroupCfg::from_cfg(&cfg, &mut warnings);
        rules.a1_black_hole_pathing = A1BlackHolePathing::from_cfg(&cfg, &mut warnings);
        rules.a1_asteroid_pathing = A1AsteroidPathing::from_cfg(&cfg, rules.pathing(), &mut warnings);
        rules.transporter = TransporterRules::from_cfg(&cfg, &mut warnings);
        (rules, warnings)
    }

    /// The group-movement rules for `profile`: the header's keys over the
    /// profile's defaults (CON-59, ADR 0011 G12).
    pub fn group_rules(&self, profile: crate::Profile) -> GroupRules {
        GroupRules::resolved(&self.group, profile)
    }

    /// The group-movement keys as the header authors them.
    pub fn group_cfg(&self) -> GroupCfg {
        self.group
    }

    /// Set the authored group-movement keys (tests and content built in code).
    pub fn with_group_cfg(mut self, group: GroupCfg) -> Self {
        self.group = group;
        self
    }

    /// The group-movement rules as digest entries (D10), for `profile`: one
    /// `RTS_CFG.h:<KEY>` entry per rule whose value is not the profile's
    /// default, so an absent key and the default digest alike and content that
    /// leaves them out keeps its hash. The default-move key is named
    /// `cfgDEFAULT_TO_FORMATION_MOVE` whichever spelling the profile reads;
    /// the relative-to-ship key digests under Armada I only.
    pub fn group_digest_entries(&self, profile: crate::Profile) -> Vec<DigestEntry> {
        let (d, r) = (GroupRules::defaults(profile), self.group_rules(profile));
        let mut out = Vec::new();
        let mut put = |key: &str, changed: bool, value: String| {
            if changed {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value));
            }
        };
        put(GroupCfg::KEYS[0], r.formation_spacing != d.formation_spacing, crate::digest::fixed_text(r.formation_spacing));
        put(GroupCfg::KEYS[1], r.leader_slowdown != d.leader_slowdown, crate::digest::fixed_text(r.leader_slowdown));
        put(GroupCfg::KEYS[2], r.default_to_formation_move != d.default_to_formation_move, u8::from(r.default_to_formation_move).to_string());
        put(GroupCfg::KEYS[4], r.formations_relative_to_ship != d.formations_relative_to_ship, u8::from(r.formations_relative_to_ship).to_string());
        out
    }

    /// The sound multiplier the Roots engine sets when a cineractive starts (`MuteSounds` with the
    /// header's [`CINE_SOUND_DAMPENING_KEY`]); its end sets 1 again (read from the executable,
    /// static). `None` where the header does not set the key; only the Roots engine reads it.
    pub fn cine_sound_dampening(&self) -> Option<Fixed> {
        self.cine_sound_dampening
    }

    /// What the build tooltip of `profile` adds: the Roots engine reads [`BUILDTIME_TOOLTIP_KEY`]
    /// (1 the build time, 2 the scaled officer cost, anything else or absent nothing); no other
    /// engine has a reader (read from the executables and hooks, static).
    pub fn build_time_tooltip(&self, profile: crate::Profile) -> BuildTimeTooltip {
        match (profile, self.build_time_tooltip) {
            (crate::Profile::Fo4, Some(1)) => BuildTimeTooltip::BuildTime,
            (crate::Profile::Fo4, Some(2)) => BuildTimeTooltip::ScaledOfficers,
            _ => BuildTimeTooltip::Off,
        }
    }

    /// The game-speed setting a session of `profile` starts at and the speed factor per setting.
    /// The Roots engine reads both from the header, with the compiled value where the header
    /// leaves a key out; the other engines have no reader and always use the compiled values (read
    /// from the executable, static).
    pub fn game_speed(&self, profile: crate::Profile) -> GameSpeed {
        let compiled = GameSpeed::compiled();
        match profile {
            crate::Profile::Fo4 => GameSpeed {
                default_setting: self.game_speed.0.unwrap_or(compiled.default_setting),
                scaling: self.game_speed.1.unwrap_or(compiled.scaling),
            },
            _ => compiled,
        }
    }

    /// The path planner's rules: the header's, else the stock values.
    pub fn pathing(&self) -> PathingRules {
        self.pathing.unwrap_or_default()
    }

    pub fn a1_black_hole_pathing(&self) -> A1BlackHolePathing {
        self.a1_black_hole_pathing
    }

    pub fn a1_asteroid_pathing(&self) -> A1AsteroidPathing {
        self.a1_asteroid_pathing
    }

    /// Replays use the movement rules they were recorded with.
    pub fn legacy_a1_movement(&self) -> bool {
        self.legacy_a1_movement
    }

    pub(crate) fn use_legacy_a1_movement(&mut self) {
        self.legacy_a1_movement = true;
    }

    pub fn legacy_a1_scouting(&self) -> bool {
        self.legacy_a1_scouting
    }

    /// Playback of games recorded before repeat construction was active.
    pub fn legacy_fo_queues(&self) -> bool {
        self.legacy_fo_queues
    }

    /// Replay playback from before craft names consumed the simulation RNG.
    pub fn pre_name_journal(&self) -> bool {
        self.pre_name_journal
    }

    pub(crate) fn use_legacy_a1_scouting(&mut self) {
        self.legacy_a1_scouting = true;
    }

    pub fn legacy_a1_cloaked_specials(&self) -> bool {
        self.legacy_a1_cloaked_specials
    }

    pub(crate) fn use_legacy_a1_cloaked_specials(&mut self) {
        self.legacy_a1_cloaked_specials = true;
    }

    pub(crate) fn a1_asteroid_digest_entries(&self) -> Vec<DigestEntry> {
        let rules = self.a1_asteroid_pathing;
        let defaults = A1AsteroidPathing::default();
        let mut entries = Vec::new();
        if rules.belt_cost != defaults.belt_cost {
            entries.push(DigestEntry::new(format!("RTS_CFG.h:{}", A1AsteroidPathing::COST_KEY), rules.belt_cost.to_string()));
        }
        if rules.width != defaults.width {
            entries.push(DigestEntry::new(format!("RTS_CFG.h:{}", A1AsteroidPathing::WIDTH_KEY), crate::digest::fixed_text(rules.width)));
        }
        entries
    }

    pub(crate) fn a1_black_hole_digest_entries(&self) -> Vec<DigestEntry> {
        let rules = self.a1_black_hole_pathing;
        let mut entries = Vec::new();
        if let Some(cost) = rules.cost.filter(|&cost| cost >= 0 && cost > self.pathing().impassable) {
            entries.push(DigestEntry::new(format!("RTS_CFG.h:{}", A1BlackHolePathing::KEYS[0]), cost.to_string()));
        }
        if rules.safety != A1BlackHolePathing::default().safety {
            entries.push(DigestEntry::new(format!("RTS_CFG.h:{}", A1BlackHolePathing::KEYS[1]), crate::digest::fixed_text(rules.safety)));
        }
        entries
    }

    /// Set the path planner's rules (tests and content built in code).
    pub fn with_pathing(mut self, pathing: PathingRules) -> Self {
        self.pathing = Some(pathing);
        self
    }

    /// What a team of `race` (a unit race key, any case) changes about the
    /// team: the identity for a race with no authored or derived rule.
    pub fn seat_race(&self, race: &str) -> SeatRaceRule {
        let race = race.trim();
        self.seat_races.iter().find(|(k, _)| k.eq_ignore_ascii_case(race)).map_or_else(SeatRaceRule::default, |(_, r)| *r)
    }

    pub(crate) fn has_unused_recycle_resource(&self) -> bool {
        self.seat_races
            .iter()
            .any(|(_, r)| r.unused[0] || r.unused[2] || r.unused[3])
    }

    /// Set the seat race rules (tests and content built in code).
    pub fn with_seat_races(mut self, rules: Vec<(String, SeatRaceRule)>) -> Self {
        self.seat_races = rules;
        self
    }

    /// Whether the race can trade; races without an explicit denial default true.
    pub fn can_trade(&self, race: &str) -> bool {
        let race = race.trim();
        !self.trade_denied.iter().any(|k| k.eq_ignore_ascii_case(race))
    }

    /// Set races explicitly denied from trading (tests and content built in code).
    pub fn with_trade_denied(mut self, races: Vec<String>) -> Self {
        let mut races: Vec<_> = races.into_iter().map(|k| k.trim().to_ascii_lowercase()).filter(|k| !k.is_empty()).collect();
        races.sort();
        races.dedup();
        self.trade_denied = races;
        self
    }

    /// The race's `miningRateModifier`, `None` when the race authors none (the
    /// engine default was not read). Content only: the sim's use of it is SIM-72's.
    pub fn race_mining_rate_modifier(&self, race: &str) -> Option<Fixed> {
        let race = race.trim();
        self.race_mining.iter().find(|(k, _)| k.eq_ignore_ascii_case(race)).map(|(_, v)| *v)
    }

    /// Armada I: the race's `planetCrewAccumulationModifier`, the multiplier on the
    /// crew rate of a starbase built while a planet exists (measured on the original).
    /// `None` for a race without crew keys and in every other profile.
    pub fn planet_crew_modifier(&self, race: &str) -> Option<Fixed> {
        let race = race.trim();
        self.planet_crew_modifiers.iter().find(|(k, _)| k.eq_ignore_ascii_case(race)).map(|(_, v)| *v)
    }

    /// Set the Armada I planet crew modifiers (tests and content built in code).
    pub fn with_planet_crew_modifiers(mut self, rows: Vec<(String, Fixed)>) -> Self {
        self.planet_crew_modifiers = rows;
        self
    }

    /// Set the race mining modifiers (tests and content built in code).
    pub fn with_race_mining(mut self, rows: Vec<(String, Fixed)>) -> Self {
        self.race_mining = rows;
        self
    }

    /// Authored repair metadata for an exact race ODF stem, not a unit race key.
    pub fn race_repair(&self, stem: &str) -> Option<RaceRepair> {
        let stem = crate::odf::stem(stem);
        self.race_repairs.iter().find(|(key, _)| *key == stem).map(|(_, repair)| *repair)
    }

    /// Repair metadata of the race a unit carries (its race key, the ODF's `name`):
    /// through the name's file stem when the race is known, else the key as a stem.
    pub fn race_repair_of(&self, race: &str) -> Option<RaceRepair> {
        let name = race.trim().to_ascii_lowercase();
        match self.race_repair_stems.iter().find(|(n, _)| *n == name) {
            Some((_, stem)) => self.race_repair(stem),
            None => self.race_repair(&name),
        }
    }

    /// The races with repair rules whose name is not the stem those are kept under: `(name, stem)`. The first row
    /// of a name counts, as in [`Self::race_repair_of`].
    pub(crate) fn renamed_race_repairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.race_repair_stems.iter().enumerate()
            .filter(|(i, (name, stem))| name != stem && self.race_repair(stem).is_some()
                && !self.race_repair_stems[..*i].iter().any(|(earlier, _)| earlier == name))
            .map(|(_, (name, stem))| (name.as_str(), stem.as_str()))
    }

    /// Set which race name has which repair stem (tests and content built in code).
    pub fn with_race_repair_stems(mut self, rows: Vec<(String, String)>) -> Self {
        self.race_repair_stems = rows.into_iter().map(|(n, s)| (n.trim().to_ascii_lowercase(), crate::odf::stem(&s))).collect();
        self
    }

    /// Set synthetic race repair metadata; canonical stems keep the first row.
    pub fn with_race_repairs(mut self, rows: Vec<(String, RaceRepair)>) -> Self {
        let mut rows: Vec<_> = rows
            .into_iter()
            .map(|(stem, repair)| (crate::odf::stem(&stem), repair))
            .filter(|(stem, repair)| !stem.is_empty() && *repair != RaceRepair::default())
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows.dedup_by(|a, b| a.0 == b.0);
        self.race_repairs = rows;
        self
    }

    /// The boarding keys of a race by its key (`unitedfederation`), any case:
    /// the race ODF's values with the engine defaults for absent keys, and all
    /// defaults for a race that sets none (SIM-46 P0; digested when it differs from the defaults, SIM-69).
    pub fn race_boarding(&self, name: &str) -> RaceBoarding {
        let n = name.trim().to_ascii_lowercase();
        self.race_boarding.iter().find(|(k, _)| *k == n).map(|(_, b)| b.clone()).unwrap_or_default()
    }

    /// Every race's own `transportSprite`, as written (races that name none left out): the client resolves these
    /// sprites up front (presentation only).
    pub fn transport_sprites(&self) -> impl Iterator<Item = &str> {
        self.race_boarding.iter().filter_map(|(_, b)| b.transport_sprite.as_deref())
    }

    /// Set the race boarding keys (tests and content built in code).
    pub fn with_race_boarding(mut self, rows: Vec<(String, RaceBoarding)>) -> Self {
        self.race_boarding = rows.into_iter().map(|(k, b)| (k.trim().to_ascii_lowercase(), b)).collect();
        self
    }

    /// The team crew rules, when the content has any.
    pub fn crew(&self) -> Option<&CrewRules> {
        self.crew.as_ref()
    }

    /// Set the crew rules (tests and content built in code).
    pub fn with_crew(mut self, crew: CrewRules) -> Self {
        self.crew = Some(crew);
        self
    }

    /// The planet population rules, when the content has them (SIM-30).
    pub fn population(&self) -> Option<&PopulationRules> {
        self.population.as_ref()
    }

    /// Set the population rules (tests and content built in code).
    pub fn with_population(mut self, population: PopulationRules) -> Self {
        self.population = Some(population);
        self
    }

    /// The default craft autonomy: the header's, else the engine's.
    pub fn autonomy(&self) -> AutonomyRules {
        self.autonomy.unwrap_or_default()
    }

    /// Set the default autonomy (tests and content built in code).
    pub fn with_autonomy(mut self, autonomy: AutonomyRules) -> Self {
        self.autonomy = Some(autonomy);
        self
    }

    /// The transporter rules: the header's values, the engine's defaults for
    /// the keys it leaves out (SIM-46 P0; the sim does not read them yet).
    pub fn transporter(&self) -> TransporterRules {
        self.transporter.unwrap_or_default()
    }

    /// Set the transporter rules (tests and content built in code).
    pub fn with_transporter(mut self, transporter: TransporterRules) -> Self {
        self.transporter = Some(transporter);
        self
    }

    /// The attack warp distance: the header's, else the engine's.
    pub fn approach(&self) -> ApproachRules {
        self.approach.unwrap_or_default()
    }

    /// The warp planner's buffer and cost: the header's, else STA64's own defaults.
    pub fn warp_routing(&self) -> WarpRoutingRules {
        self.warp_routing.unwrap_or_default()
    }

    /// Set the warp planner's keys (tests and content built in code).
    pub fn with_warp_routing(mut self, warp_routing: WarpRoutingRules) -> Self {
        self.warp_routing = Some(warp_routing);
        self
    }

    /// Whether this content has warp at all (#1102, ADR 0004 D10): [`WARP_DEFAULT`] unless content
    /// built in code switched it off. No header key switches it (#1382, [`WARP_KEY`]). Off, no
    /// craft enters or stays at warp by any path that asks the sim's warp permission; Armada I's
    /// own cruise model is another mechanism and does not ask it.
    pub fn warp_enabled(&self) -> bool {
        self.warp.unwrap_or(WARP_DEFAULT)
    }

    /// Set the content-level warp switch (tests and content built in code); `None`: as a header
    /// without the key.
    pub fn with_warp(mut self, on: Option<bool>) -> Self {
        self.warp = on;
        self
    }

    /// Set the attack warp distance (tests and content built in code).
    pub fn with_approach(mut self, approach: ApproachRules) -> Self {
        self.approach = Some(approach);
        self
    }

    /// Read `RTS_CFG.h` as the layers inherit it (D11: a header may include its
    /// own name from the layer below, see [`crate::layered`]). An include
    /// cycle is an error.
    pub(crate) fn load(vfs: &sta_vfs::Vfs, races: &Races, profile: crate::Profile) -> Result<(Self, Vec<Warning>), crate::ContentError> {
        let resolved = crate::layered::resolve(vfs, "RTS_CFG.h", 0).map_err(|e| crate::ContentError::IncludeCycle(e.0))?.unwrap_or_default();
        let mut warnings = resolved.warnings;
        let (mut rules, parsed) = Self::from_header(&resolved.text);
        warnings.extend(parsed);
        // Parse each mounted copy, parent to child. Invalid child values do
        // not erase the last valid inherited extension value.
        let mut inherited = Self::default();
        for version in (1..vfs.resolve_all("RTS_CFG.h").len()).rev() {
            match crate::layered::resolve(vfs, "RTS_CFG.h", version) {
                Ok(Some(layer)) => {
                    let cfg = CfgH::parse(&layer.text);
                    inherited.read_upgrade_pod_maximum_tier(&cfg, &mut warnings);
                    inherited.read_custom_fire_arcs(&cfg, &mut warnings);
                }
                Ok(None) => {}
                Err(e) => warnings.push(Warning::new("RTS_CFG.h", format!("could not read inherited upgradePodMaximumTier: {e}"))),
            }
        }
        rules.upgrade_pod_maximum_tier = rules.upgrade_pod_maximum_tier.or(inherited.upgrade_pod_maximum_tier);
        rules.custom_fire_arcs = rules.custom_fire_arcs.or(inherited.custom_fire_arcs);
        if profile == crate::Profile::Sta1Classic {
            rules.a1_start_choices = crate::a1_start::Choices::from_labels(&crate::LabelMap::load(vfs), &mut warnings);
        }
        rules.starts = races
            .iter()
            .map(|race| StartRule {
                stem: race.stem.clone(),
                race: race.name.clone(),
                slot: race.slot,
                normal: race.stock.map(|n| n.clamp(0, 1_000_000_000)),
                lots: race.lots_stock.map(|n| n.clamp(0, 1_000_000_000)),
                crew: [race.normal_crew, race.lots_crew].map(|v| v.map(|n| n.clamp(0, 1_000_000_000))),
                units: race.standard_units.clone(),
                alternate: (profile == crate::Profile::Sta1Classic)
                    .then(|| [race.minimal_units.clone(), race.super_units.clone()]),
            })
            .collect();
        // Stems are ODF names, unique per install; lookups go stem first.
        rules.starts.sort_by(|a, b| a.stem.cmp(&b.stem));
        rules.starts.dedup_by(|a, b| a.stem == b.stem);
        let mut rates: Vec<(String, Fixed)> = races.crew_rates().map(|(k, c)| (k.to_owned(), c.accumulation_rate)).collect();
        if !rates.is_empty() {
            rates.sort_by(|a, b| a.0.cmp(&b.0));
            rates.dedup_by(|a, b| a.0 == b.0);
            rules.crew.get_or_insert_with(CrewRules::default).races = rates;
        }
        rules.seat_races = races.seat_rules().map(|(k, r)| (k.to_owned(), r)).collect();
        rules.trade_denied = races.trade_denied_races().map(str::to_owned).collect();
        rules.race_mining = races.mining_rate_modifiers().map(|(k, v)| (k.to_owned(), v)).collect();
        let mut planet: Vec<(String, Fixed)> = races.crew_rates().filter_map(|(k, c)| Some((k.to_owned(), c.planet_modifier?))).collect();
        planet.sort_by(|a, b| a.0.cmp(&b.0));
        planet.dedup_by(|a, b| a.0 == b.0);
        rules.planet_crew_modifiers = planet;
        rules = rules.with_race_repairs(races.repair_rules().map(|(stem, repair)| (stem.to_owned(), repair)).collect());
        rules.race_repair_stems = races.repair_stems().map(|(n, s)| (n.to_owned(), s.to_owned())).collect();
        rules.race_boarding = races.boarding_rules().map(|(k, b)| (k.to_owned(), b.clone())).collect();
        Ok((rules, warnings))
    }

    /// The warp-suppression multipliers, as the header sets them.
    pub fn fields(&self) -> FieldCfg {
        self.fields
    }

    /// The radius of the warp-suppression field of a unit of this definition, world units: its
    /// class radius ([`UnitDef::class_radius`]) times the class's multiplier; `None` for a class with no
    /// field, an unset multiplier or an unread radius.
    ///
    /// Read from the Armada II executable, static, for planets and black holes. The
    /// multipliers come from the active header. Armada I's executable rule was not checked.
    pub fn warp_suppression_radius(&self, def: &UnitDef) -> Option<Fixed> {
        let multiplier = match def.raw.class_label()?.to_ascii_lowercase().as_str() {
            "planet" => self.fields.planet_dewarp_radius_multiplier,
            "blackhole_obj" => self.fields.black_hole_dewarp_radius_multiplier,
            _ => None,
        }?;
        let radius = def.class_radius();
        (radius > Fixed::ZERO).then(|| radius * multiplier)
    }

    /// [`Rules::warp_suppression_radius`] for a planet only: the fields the warp planner routes
    /// round (#1148). `None` for every other class.
    pub fn planet_warp_suppression_radius(&self, def: &UnitDef) -> Option<Fixed> {
        def.raw.class_label().filter(|c| c.eq_ignore_ascii_case("planet")).and_then(|_| self.warp_suppression_radius(def))
    }

    /// Armada I's header-level start, for a race that authors none.
    pub fn legacy_start(&self) -> LegacyStart {
        self.legacy_start
    }

    /// What the header gives every team of a mission ([`MissionStart`]).
    pub fn mission_start(&self) -> MissionStart {
        self.mission_start
    }

    /// The header's team resource maxima (`MAX_DILITHIUM`, `MAX_METAL`, `MAX_LATINUM`).
    pub fn team_caps(&self) -> TeamCaps {
        self.team_caps
    }

    /// Explicit `cfgMaxOfficers`; an inherited A2 cap is not used here.
    pub fn a1_max_officers(&self) -> Option<i32> {
        self.a1_max_officers
    }

    /// Armada I dogfight pursuit steering configuration, with executable defaults.
    pub fn a1_dogfight(&self) -> A1DogfightRules {
        self.a1_dogfight
    }

    /// Armada II's Cloverleaf radius multiplier, with the stock default.
    pub fn cloverleaf_radius_modifier(&self) -> Fixed {
        self.cloverleaf_radius_modifier.unwrap_or_else(Self::default_cloverleaf_radius_modifier)
    }

    fn default_cloverleaf_radius_modifier() -> Fixed {
        Fixed::from_f64(f64::from(1.2_f32))
    }

    pub(crate) fn without_cloverleaf_rule(mut self) -> Self {
        self.cloverleaf_radius_modifier = None;
        self
    }

    /// The Armada II family's circle pattern radius multiplier (`cfgDOGFIGHT_RADIUS_MODIFIER`): the
    /// circle's radius is this times the target's bounding radius, at most the craft's longest weapon
    /// range. Without a valid header value, the executable's initial value (read from the
    /// executable, static; every install's header sets its own).
    pub fn dogfight_radius_modifier(&self) -> Fixed {
        self.a2_dogfight.radius_modifier.unwrap_or_else(Self::default_dogfight_radius_modifier)
    }

    fn default_dogfight_radius_modifier() -> Fixed {
        Fixed::from_int(10)
    }

    /// The Armada II family's pursuit angle for the circle pattern (`ANCHOR_PURSUIT_POINT_ANGLE`, in
    /// radians): the aim point runs this far ahead of the craft on the circle. Without a valid header
    /// value, the executable's initial value, pi/4 (read from the executable,
    /// static; every install's header sets its own).
    pub fn pattern_pursuit_angle(&self) -> Fixed {
        self.a2_dogfight.pursuit_angle.unwrap_or_else(Self::default_pattern_pursuit_angle)
    }

    fn default_pattern_pursuit_angle() -> Fixed {
        Fixed::from_f64(std::f64::consts::FRAC_PI_4)
    }

    /// These rules with the Armada II family's attack-pattern values replaced.
    pub fn with_a2_dogfight(mut self, values: A2DogfightRules) -> Self {
        self.a2_dogfight = values;
        self
    }

    /// The Armada II family's attack-pattern values, for content of another game.
    pub(crate) fn without_a2_dogfight_rules(mut self) -> Self {
        self.a2_dogfight = A2DogfightRules::default();
        self
    }

    /// Armada I's combat area heights, with executable defaults.
    pub fn a1_combat_area(&self) -> A1CombatArea {
        self.a1_combat_area
    }

    /// The rules only Armada I reads, back at their defaults.
    pub(crate) fn without_a1_rules(mut self) -> Self {
        self.a1_dogfight = A1DogfightRules::default();
        self.a1_combat_area = A1CombatArea::default();
        self
    }

    pub fn officer_limit(&self, choice: usize) -> Option<i32> {
        self.officer_limits.get(choice).map(|limit| limit.value)
    }

    /// The rules as digest entries (D10): `RTS_CFG.h:<KEY>` for every typed
    /// header key, with the resolved value (the stock value where the header
    /// sets none and one is known, `unset` where not), and `race:<name>` for
    /// each race's starting forces. Officer labels are display text and left
    /// out; `SINGLE_PLAYER_OFFICER_LIMIT` resolves into `MP_OFFICER_LIMIT`.
    pub fn digest_entries(&self) -> Vec<DigestEntry> {
        let mut out = vec![DigestEntry::new(
            "RTS_CFG.h:MP_OFFICER_LIMIT",
            format!("[{}]", self.officer_limits.iter().map(|l| l.value.to_string()).collect::<Vec<_>>().join(",")),
        )];
        if self.normal_weapon_tech {
            out.push(DigestEntry::new("module:a2fonormalweapontech", "1"));
        }
        if self.a2fo_station_rotation {
            out.push(DigestEntry::new("module:a2fostationrotation", "1"));
        }
        if self.ferengi_visit_ticks() != DEFAULT_FERENGI_VISIT {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{FERENGI_VISIT_KEY}"), self.ferengi_visit_ticks().to_string()));
        }
        // Mission Lua reads the speed setting (`Game.gameSpeed`), so peers must agree on it.
        let speed = self.game_speed(crate::Profile::Fo4);
        let compiled = GameSpeed::compiled();
        if speed.default_setting != compiled.default_setting {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{DEFAULT_GAMESPEED_KEY}"), speed.default_setting.to_string()));
        }
        if speed.scaling != compiled.scaling {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{GAMESPEED_SCALING_KEY}"), crate::digest::fixed_text(speed.scaling)));
        }
        if self.upgrade_pod_maximum_tier() != 6 {
            out.push(DigestEntry::new("RTS_CFG.h:upgradePodMaximumTier", self.upgrade_pod_maximum_tier().to_string()));
        }
        if !self.custom_fire_arcs() {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{FIRE_ARC_KEY}"), "0"));
        }
        for (key, value) in PathingRules::KEYS.iter().zip(self.pathing().texts()) {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value));
        }
        // Resolved values: an absent key and the engine default digest alike.
        let a = self.autonomy();
        for (key, value) in AutonomyRules::KEYS.iter().zip([a.movement, a.special_weapon]) {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value.to_string()));
        }
        // The warp switch: only when it differs from the default, so an absent key and one that
        // restates the default digest alike and content without it keeps its hash.
        if self.warp_enabled() != WARP_DEFAULT {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{WARP_KEY}"), u8::from(self.warp_enabled()).to_string()));
        }
        // The two warp distances: each only when it differs from its default, so an absent key
        // and the default digest alike and content without it keeps its hash.
        let (approach, approach_default) = (self.approach(), ApproachRules::default());
        if approach.min_move_warp_distance != approach_default.min_move_warp_distance {
            out.push(DigestEntry::new(
                format!("RTS_CFG.h:{}", ApproachRules::KEYS[0]),
                crate::digest::fixed_text(approach.min_move_warp_distance),
            ));
        }
        if approach.too_close_to_warp != approach_default.too_close_to_warp {
            out.push(DigestEntry::new(
                format!("RTS_CFG.h:{}", ApproachRules::KEYS[1]),
                crate::digest::fixed_text(approach.too_close_to_warp),
            ));
        }
        // The warp planner's two keys (#1148, D10): each only when it differs from its default,
        // so content without them keeps its hash.
        let (routing, routing_default) = (self.warp_routing(), WarpRoutingRules::default());
        if routing.buffer != routing_default.buffer {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{}", WarpRoutingRules::KEYS[0]), crate::digest::fixed_text(routing.buffer)));
        }
        if routing.cost != routing_default.cost {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{}", WarpRoutingRules::KEYS[1]), routing.cost.to_string()));
        }
        let cloverleaf = self.cloverleaf_radius_modifier();
        if cloverleaf != Self::default_cloverleaf_radius_modifier() {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{CLOVERLEAF_RADIUS_KEY}"), crate::digest::fixed_text(cloverleaf)));
        }
        // The Armada II family's pattern values (cleared for other games), each when it differs from
        // the executable's.
        let radius = self.dogfight_radius_modifier();
        if radius != Self::default_dogfight_radius_modifier() {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{DOGFIGHT_RADIUS_KEY}"), crate::digest::fixed_text(radius)));
        }
        // One entry per key: Armada I's below names the same entry (content of one game keeps one).
        if let Some(angle) = self.a2_dogfight.pursuit_angle.filter(|a| *a != Self::default_pattern_pursuit_angle())
            && self.a1_dogfight.pursuit_angle == A1DogfightRules::default().pursuit_angle
        {
            out.push(DigestEntry::new(format!("RTS_CFG.h:{}", A1DogfightRules::KEYS[0]), crate::digest::fixed_text(angle)));
        }
        if self.a1_dogfight.pursuit_angle != A1DogfightRules::default().pursuit_angle {
            out.push(DigestEntry::new(
                format!("RTS_CFG.h:{}", A1DogfightRules::KEYS[0]),
                crate::digest::fixed_text(self.a1_dogfight.pursuit_angle),
            ));
        }
        if self.a1_dogfight.anchor_radius != A1DogfightRules::default().anchor_radius {
            out.push(DigestEntry::new(
                format!("RTS_CFG.h:{}", A1DogfightRules::KEYS[1]),
                crate::digest::fixed_text(self.a1_dogfight.anchor_radius),
            ));
        }
        // The combat area (#1552), each height only when it differs from its default.
        let area = A1CombatArea::default();
        for (key, value, default) in [(A1CombatArea::KEYS[0], self.a1_combat_area.floor, area.floor), (A1CombatArea::KEYS[1], self.a1_combat_area.ceiling, area.ceiling)] {
            if value != default {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), crate::digest::fixed_text(value)));
            }
        }
        // The shallow and deep combat bands (#2258), only when set, so content without them keeps its hash.
        let o = &self.overview;
        for (key, value) in OverviewCfg::BAND_KEYS.iter().zip([o.skinny_combat_floor, o.skinny_combat_ceiling, o.deep_combat_floor, o.deep_combat_ceiling]) {
            if let Some(value) = value {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), crate::digest::fixed_text(value)));
            }
        }
        // The facing keys (SIM-39), the recycle keys (SIM-45), the map edge buffer and the freighter node keys only when set, so content
        // without them keeps its hash.
        for (i, (key, value)) in CfgRules::KEYS.iter().zip(self.cfg.texts()).enumerate() {
            if i >= 6 && value == "unset" {
                continue;
            }
            out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value));
        }
        // Only when set, so content without the keys keeps its hash.
        for (key, value) in [("cfgStartingCrew", self.legacy_start.crew), ("cfgStartingDilithium", self.legacy_start.dilithium)] {
            if let Some(value) = value {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value.to_string()));
            }
        }
        for (key, value) in MissionStart::KEYS.iter().zip(self.mission_start.stocks()) {
            if let Some(value) = value {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value.to_string()));
            }
        }
        if let Some(officers) = self.mission_start.officers.filter(|_| self.mission_start.is_set()) {
            out.push(DigestEntry::new("RTS_CFG.h:SINGLE_PLAYER_OFFICER_LIMIT", officers.to_string()));
        }
        // SIM-30: only when set, so content without the keys keeps its hash.
        if let Some(p) = &self.population {
            for (key, value) in PopulationRules::KEYS.iter().zip(p.levels.into_iter().chain([p.civilian_rate_modifier])) {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), crate::digest::fixed_text(value)));
            }
        }
        // Only authored multipliers contribute, preserving the digest of content without them.
        for (key, value) in FieldCfg::KEYS.iter().zip([self.fields.planet_dewarp_radius_multiplier, self.fields.black_hole_dewarp_radius_multiplier]) {
            if let Some(value) = value {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), crate::digest::fixed_text(value)));
            }
        }
        let caps = self.team_caps;
        for (key, value) in TeamCaps::KEYS.iter().zip([caps.dilithium, caps.metal, caps.latinum, caps.biomatter]) {
            if let Some(value) = value {
                out.push(DigestEntry::new(format!("RTS_CFG.h:{key}"), value.to_string()));
            }
        }
        let crew = self.crew.as_ref();
        out.push(DigestEntry::new(
            "RTS_CFG.h:STARTING_CREW_CAPACITY",
            crew.and_then(|c| c.starting_capacity).map_or_else(|| "unset".to_owned(), |c| c.to_string()),
        ));
        let rates = crew.map(|c| c.races.iter().map(|(k, r)| format!("{}:{}", quoted(k), crate::digest::fixed_text(*r))).collect::<Vec<_>>()).unwrap_or_default();
        out.push(DigestEntry::new("crew:accumulation", format!("[{}]", rates.join(","))));
        // New entries only when set, so content with neither key keeps its digest.
        if let Some(max) = crew.and_then(|c| c.max_crew) {
            out.push(DigestEntry::new("RTS_CFG.h:MAX_CREW", max.to_string()));
        }
        if crew.is_some_and(|c| c.clamps_stock) {
            out.push(DigestEntry::new("crew:clamps-stock", "1"));
        }
        if !self.seat_races.is_empty() {
            let rows = self
                .seat_races
                .iter()
                .map(|(k, r)| {
                    let mut row = format!("{}:{}:{}", quoted(k), crate::digest::fixed_text(r.officer_multiplier), crate::digest::fixed_text(r.latinum_scale));
                    // Appended only when set, so rules without the `uses…` flags keep their text.
                    if r.unused.contains(&true) {
                        row.push_str(&format!(":unused={}", r.unused.map(|u| if u { '1' } else { '0' }).iter().collect::<String>()));
                    }
                    if r.crew_free {
                        row.push_str(":crew-free");
                    }
                    row
                })
                .collect::<Vec<_>>();
            out.push(DigestEntry::new("race:seat-rules", format!("[{}]", rows.join(","))));
        }
        for race in &self.trade_denied {
            out.push(DigestEntry::new(crate::digest::key("race-trade:", race), "can_trade=0"));
        }
        // SIM-69: the transport rules read these (sim-visible), only when set, so content without the keys keeps its digest.
        if let Some(t) = self.transporter {
            let value = Canon::new().fixed("range", t.range).fixed("delay", t.delay).fixed("action_delay", t.action_delay).int("max", t.max).finish();
            out.push(DigestEntry::new("RTS_CFG.h:TRANSPORTER", value));
        }
        for (race, b) in &self.race_boarding {
            let d = RaceBoarding::default();
            if (b.boarding_strength, b.can_commandeer, b.can_be_commandeered) != (d.boarding_strength, d.can_commandeer, d.can_be_commandeered) {
                let value = Canon::new()
                    .fixed("boarding_strength", b.boarding_strength)
                    .flag("can_commandeer", b.can_commandeer)
                    .flag("can_be_commandeered", b.can_be_commandeered)
                    .finish();
                out.push(DigestEntry::new(crate::digest::key("race-boarding:", race), value));
            }
            // The psionic insanity gate reads it; only when it differs, so other content keeps its digest.
            if !b.affected_by_psionic_insanity {
                out.push(DigestEntry::new(crate::digest::key("race-insanity:", race), "affected=0"));
            }
            // The AI craft retreat-to-repair rule reads both thresholds; only when non-default.
            if b.retreat_strength != d.retreat_strength || b.crew_retreat_ratio != d.crew_retreat_ratio {
                let value = Canon::new()
                    .fixed("retreat_strength", b.retreat_strength)
                    .fixed("crew_retreat_ratio", b.crew_retreat_ratio)
                    .finish();
                out.push(DigestEntry::new(crate::digest::key("race-retreat:", race), value));
            }
        }
        // Only Armada I fills these, so the other profiles keep their hash.
        if !self.planet_crew_modifiers.is_empty() {
            let rows = self.planet_crew_modifiers.iter().map(|(k, v)| format!("{}:{}", quoted(k), crate::digest::fixed_text(*v))).collect::<Vec<_>>();
            out.push(DigestEntry::new("crew:planet-modifier", format!("[{}]", rows.join(","))));
        }
        // CON-51: only when a race authors one, so content without the key keeps its hash.
        if !self.race_mining.is_empty() {
            let rows = self.race_mining.iter().map(|(k, v)| format!("{}:{}", quoted(k), crate::digest::fixed_text(*v))).collect::<Vec<_>>();
            out.push(DigestEntry::new("race:mining-rate", format!("[{}]", rows.join(","))));
        }
        for (stem, repair) in &self.race_repairs {
            let mut canon = Canon::new();
            canon
                .opt_fixed("strength", repair.strength)
                .opt_fixed("yellow", repair.yellow)
                .opt_fixed("red", repair.red)
                .opt_fixed("crew_yellow_status", repair.crew_yellow_status)
                .opt_fixed("crew_red_status", repair.crew_red_status);
            // SIM-74: only when the race sets them, so a race without the keys keeps its text.
            if repair.weapon_yellow.is_some() || repair.weapon_red.is_some() {
                canon.opt_fixed("weapon_yellow", repair.weapon_yellow).opt_fixed("weapon_red", repair.weapon_red);
            }
            // SIM-45: only when set, so races without them keep their hash.
            if repair.recycle_dilithium.is_some() || repair.recycle_metal.is_some() {
                canon.opt_fixed("recycle_dilithium", repair.recycle_dilithium).opt_fixed("recycle_metal", repair.recycle_metal);
            }
            let value = canon.finish();
            out.push(DigestEntry::new(crate::digest::key("race-repair:", stem), value));
        }
        for s in &self.starts {
            let opt = |v: Option<i64>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
            let nums = |v: [i64; 4]| format!("[{}]", v.map(|n| n.to_string()).join(","));
            let mut value = Canon::new();
            value.text("race", &s.race)
                .raw("slot", &opt(s.slot))
                .raw("normal", &nums(s.normal))
                .raw("lots", &nums(s.lots))
                .raw("crew", &opt(s.crew[0]))
                .raw("lots_crew", &opt(s.crew[1]))
                .list("units", s.units.iter().map(|u| quoted(&u.to_ascii_lowercase())));
            if let Some([minimal, super_side]) = &s.alternate {
                for (key, list) in [("minimal", minimal), ("super", super_side)] {
                    if !list.is_empty() {
                        value.list(key, list.iter().map(|u| quoted(&u.to_ascii_lowercase())));
                    }
                }
            }
            out.push(DigestEntry::new(crate::digest::key("race:", &s.stem), value.finish()));
        }
        out
    }
}

#[cfg(test)]
mod shot_cfg_tests {
    use super::*;
    use crate::Profile;

    fn parse(text: &str) -> (ShotCfg, usize) {
        let mut w = Vec::new();
        let c = ShotCfg::from_cfg(&CfgH::parse(text), &mut w);
        (c, w.len())
    }

    #[test]
    fn absent_keys_are_unset_without_a_warning() {
        let (c, w) = parse("");
        assert_eq!((c, w, c.team_colour()), (ShotCfg::default(), 0, false));
    }

    #[test]
    fn the_miss_lifetime_is_a_bounded_number() {
        let (c, w) = parse("float BEAM_MISS_LIFETIME = 0.3f;\n");
        assert_eq!((c.beam_miss_lifetime, w), (Some(Fixed::from_f64(0.3f32 as f64)), 0));
        for bad in ["-1", "x", "1e5"] {
            let (c, w) = parse(&format!("float BEAM_MISS_LIFETIME = {bad};\n"));
            assert_eq!((c.beam_miss_lifetime, w), (None, 1), "{bad}");
        }
    }

    #[test]
    fn a_header_without_the_miss_lifetime_leaves_the_armada_two_engines_their_own() {
        let absent = ShotCfg::default();
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert!(absent.miss_lifetime(profile).is_some_and(|s| s > 0.0), "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(absent.miss_lifetime(profile), None, "{profile:?}");
        }
        // The header's value counts everywhere, zero included.
        let (zero, _) = parse("float BEAM_MISS_LIFETIME = 0.0f;\n");
        for profile in Profile::ALL {
            assert_eq!(zero.miss_lifetime(profile), Some(0.0), "{profile:?}");
        }
    }

    #[test]
    fn the_team_colour_flag_reads_both_values_and_rejects_text() {
        let (c, w) = parse("int NORMAL_WEAPON_TEAM_COLOR = 1;\n");
        assert_eq!((c.normal_weapon_team_color, c.team_colour(), w), (Some(true), true, 0));
        let (c, w) = parse("int NORMAL_WEAPON_TEAM_COLOR = 0;\n");
        assert_eq!((c.normal_weapon_team_color, c.team_colour(), w), (Some(false), false, 0));
        let (c, w) = parse("int NORMAL_WEAPON_TEAM_COLOR = x;\n");
        assert_eq!((c.normal_weapon_team_color, w), (None, 1));
    }

    #[test]
    fn shield_damage_tint_uses_the_fleet_ops_four_integer_switch() {
        use crate::Profile;

        assert!(ShotCfg::default().shield_damage_tint(Profile::Fo4));
        for (value, enabled) in [(0, false), (1, true), (2, false), (-1, false)] {
            let (cfg, warnings) = parse(&format!("int SHIELD_EFFECT_DAMAGE_COLORED = {value};"));
            assert_eq!(warnings, 0);
            for profile in [Profile::FleetOps4, Profile::Fo4] {
                assert_eq!(cfg.shield_damage_tint(profile), enabled);
            }
            for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
                assert!(cfg.shield_damage_tint(profile));
            }
            assert!(!cfg.shield_damage_tint(Profile::Fo3), "FO 3.x hits are white whatever the switch says");
        }
        let (invalid, warnings) = parse("int SHIELD_EFFECT_DAMAGE_COLORED = invalid;");
        assert_eq!(warnings, 1);
        assert!(invalid.shield_damage_tint(Profile::Fo4));
    }

    #[test]
    fn shield_hit_scale_follows_each_fleet_ops_hook() {
        use crate::Profile;

        // Absent key: only the FO 3.x hook doubles (it ignores the switch).
        let absent = ShotCfg::default();
        assert_eq!(absent.shield_hit_scale(Profile::Fo3), 2.0);
        for profile in [Profile::FleetOps4, Profile::Fo4, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
            assert_eq!(absent.shield_hit_scale(profile), 1.0, "{profile:?}");
        }
        for (value, doubled) in [(1, true), (0, false), (2, false), (-1, false)] {
            let (cfg, warnings) = parse(&format!("int SHIELD_EFFECT_RESCALE = {value};"));
            assert_eq!(warnings, 0);
            let want = if doubled { 2.0 } else { 1.0 };
            for profile in [Profile::FleetOps4, Profile::Fo4] {
                assert_eq!(cfg.shield_hit_scale(profile), want, "{profile:?} = {value}");
            }
            assert_eq!(cfg.shield_hit_scale(Profile::Fo3), 2.0, "FO 3.x doubles whatever the switch says");
            for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
                assert_eq!(cfg.shield_hit_scale(profile), 1.0, "{profile:?} has no such switch");
            }
        }
        let (invalid, warnings) = parse("int SHIELD_EFFECT_RESCALE = big;");
        assert_eq!(warnings, 1);
        assert_eq!(invalid.shield_hit_scale(Profile::Fo4), 1.0);
    }

    #[test]
    fn the_keys_stay_out_of_the_digest() {
        let (set, _) = parse("float BEAM_MISS_LIFETIME = 0.3f;\nint NORMAL_WEAPON_TEAM_COLOR = 1;\nint SHIELD_EFFECT_DAMAGE_COLORED = 0;\n");
        assert_ne!(set, ShotCfg::default());
        assert_eq!(Rules::default().digest_entries(), Rules { shots: set, ..Rules::default() }.digest_entries());
        assert!(ShotCfg::KEYS.iter().all(|k| !TYPED_CFG_KEYS.contains(k)));
    }

    #[test]
    fn the_build_tooltip_mode_is_read_for_roots_only_and_stays_out_of_the_digest() {
        use crate::Profile;
        for (text, mode) in [("1", BuildTimeTooltip::BuildTime), ("2", BuildTimeTooltip::ScaledOfficers), ("0", BuildTimeTooltip::Off), ("3", BuildTimeTooltip::Off)] {
            let (rules, warnings) = Rules::from_header(&format!("int cfgBUILDTIME_TOOLTIP = {text};\n"));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(rules.build_time_tooltip(Profile::Fo4), mode, "{text}");
            for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
                assert_eq!(rules.build_time_tooltip(profile), BuildTimeTooltip::Off, "{profile:?}");
            }
            assert_eq!(rules.digest_entries(), Rules::default().digest_entries());
        }
        assert!(!TYPED_CFG_KEYS.contains(&BUILDTIME_TOOLTIP_KEY));
        assert_eq!(Rules::default().build_time_tooltip(Profile::Fo4), BuildTimeTooltip::Off, "absent: the engine's 0");
        // The other engines' name for the slot sets nothing here.
        assert_eq!(Rules::from_header("int cfgFREIGHTERS_PER_NEBULA = 2;\n").0.build_time_tooltip(Profile::Fo4), BuildTimeTooltip::Off);
        let (bad, warnings) = Rules::from_header("int cfgBUILDTIME_TOOLTIP = often;\n");
        assert_eq!((bad.build_time_tooltip(Profile::Fo4), warnings.len()), (BuildTimeTooltip::Off, 1));
    }

    #[test]
    fn cineractive_sound_dampening_is_read_and_stays_out_of_the_digest() {
        let (rules, warnings) = Rules::from_header("float CINE_SOUND_DAMPENING = 0.25;\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(rules.cine_sound_dampening(), Some(Fixed::from_f64(f64::from(0.25f32))));
        assert_eq!(rules.digest_entries(), Rules::default().digest_entries());
        assert!(!TYPED_CFG_KEYS.contains(&CINE_SOUND_DAMPENING_KEY));
        assert_eq!(Rules::from_header("float NEBULAE_PATHING_COST = 0.25;\n").0.cine_sound_dampening(), None);
        let (bad, warnings) = Rules::from_header("float CINE_SOUND_DAMPENING = loud;\n");
        assert_eq!((bad.cine_sound_dampening(), warnings.len()), (None, 1));
    }

    #[test]
    fn game_speed_keys_are_read_on_roots_only_and_digested() {
        use crate::Profile;
        let (rules, warnings) = Rules::from_header("int cfgDEFAULT_GAMESPEED = 6;\nfloat GAMESPEED_SCALING = 0.5;\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(rules.game_speed(Profile::Fo4), GameSpeed { default_setting: 6, scaling: Fixed::from_f64(0.5) });
        for other in [Profile::Native, Profile::Fo3, Profile::Sta2Classic, Profile::Sta1Classic, Profile::FleetOps4] {
            assert_eq!(rules.game_speed(other), GameSpeed::compiled(), "{other:?} has no reader");
        }
        let half = Rules::from_header("int cfgDEFAULT_GAMESPEED = 6;\n").0;
        assert_eq!(half.game_speed(Profile::Fo4), GameSpeed { default_setting: 6, ..GameSpeed::compiled() }, "the compiled scaling where unset");
        assert_ne!(rules.digest_entries(), Rules::default().digest_entries(), "mission Lua reads them: peers must agree");
        assert_ne!(rules.digest_entries(), half.digest_entries(), "each key moves the digest");
        let compiled = Rules::from_header("int cfgDEFAULT_GAMESPEED = 3;\n").0;
        assert_eq!(compiled.digest_entries(), Rules::default().digest_entries(), "the compiled value adds no entry");
        assert!(!TYPED_CFG_KEYS.contains(&DEFAULT_GAMESPEED_KEY) && !TYPED_CFG_KEYS.contains(&GAMESPEED_SCALING_KEY));
        let (bad, warnings) = Rules::from_header("int cfgDEFAULT_GAMESPEED = 0;\nfloat GAMESPEED_SCALING = -1;\n");
        assert_eq!((bad.game_speed(Profile::Fo4), warnings.len()), (GameSpeed::compiled(), 2));
    }
}

#[cfg(test)]
mod field_cfg_tests {
    use super::*;

    fn parse(text: &str) -> (FieldCfg, usize) {
        let mut w = Vec::new();
        let c = FieldCfg::from_cfg(&CfgH::parse(text), &mut w);
        (c, w.len())
    }

    #[test]
    fn absent_keys_are_unset_without_a_warning() {
        assert_eq!(parse(""), (FieldCfg::default(), 0));
    }

    #[test]
    fn both_multipliers_are_read_and_bad_values_are_unset() {
        let (c, w) = parse("float cfgPLANET_DEWARP_RADIUS_MULTIPLIER = 4.5f;\nint cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER = 100;\n");
        assert_eq!((c.planet_dewarp_radius_multiplier, c.black_hole_dewarp_radius_multiplier, w), (Some(Fixed::from_f64(4.5)), Some(Fixed::from_int(100)), 0));
        let (c, w) = parse("float cfgPLANET_DEWARP_RADIUS_MULTIPLIER = -2;\nint cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER = x;\n");
        assert_eq!((c, w), (FieldCfg::default(), 2));
        let (rules, _) = Rules::from_header("int cfgPLANET_DEWARP_RADIUS_MULTIPLIER = 3;\n");
        assert_eq!(rules.fields().planet_dewarp_radius_multiplier, Some(Fixed::from_int(3)));
    }

    #[test]
    fn the_field_radius_is_the_bounding_radius_times_the_class_multiplier() {
        let (rules, _) = Rules::from_header("int cfgPLANET_DEWARP_RADIUS_MULTIPLIER = 4;\nint cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER = 100;\n");
        let def = |class: &str, radius: i32| {
            let mut d = UnitDef::new("t", class);
            d.raw = std::sync::Arc::new(sta_odf::resolve("t", &mut |_| Some(format!("classLabel = \"{class}\"\n"))).unwrap());
            d.radius = Fixed::from_int(radius);
            d
        };
        assert_eq!(rules.warp_suppression_radius(&def("planet", 260)), Some(Fixed::from_int(1040)));
        assert_eq!(rules.warp_suppression_radius(&def("blackhole_obj", 10)), Some(Fixed::from_int(1000)));
        // The class radius, when the content has one, in place of the hull circle.
        let sized = UnitDef { build_radius: Fixed::from_int(300), ..def("planet", 260) };
        assert_eq!(rules.warp_suppression_radius(&sized), Some(Fixed::from_int(1200)));
        assert_eq!(rules.warp_suppression_radius(&def("craft", 10)), None);
        assert_eq!(rules.warp_suppression_radius(&def("planet", 0)), None, "an unread radius");
        assert_eq!(Rules::default().warp_suppression_radius(&def("planet", 260)), None, "an unset key");
    }

    #[test]
    fn authored_multipliers_change_the_digest_but_absent_keys_keep_it() {
        use crate::digest::ContentDigest;

        let baseline = ContentDigest::from_entries(Rules::default().digest_entries());
        let (absent, _) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        let absent_digest = ContentDigest::from_entries(absent.digest_entries());
        assert_eq!(absent_digest, baseline);
        for key in FieldCfg::KEYS {
            assert!(TYPED_CFG_KEYS.contains(&key));
            assert!(baseline.get(&format!("RTS_CFG.h:{key}")).is_none());
        }

        let (set, warnings) = Rules::from_header("int cfgPLANET_DEWARP_RADIUS_MULTIPLIER = 3;\nint cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER = 100;\n");
        assert!(warnings.is_empty());
        let digest = ContentDigest::from_entries(set.digest_entries());
        assert_ne!(digest, baseline);
        assert_eq!(digest.get("RTS_CFG.h:cfgPLANET_DEWARP_RADIUS_MULTIPLIER"), Some("3"));
        assert_eq!(digest.get("RTS_CFG.h:cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER"), Some("100"));
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;
    use crate::digest::ContentDigest;
    use crate::Profile;

    fn digest(rules: &Rules, profile: Profile) -> ContentDigest {
        ContentDigest::from_entries(rules.group_digest_entries(profile))
    }

    #[test]
    fn absent_keys_give_the_profiles_defaults() {
        let (rules, warnings) = Rules::from_header("int UNRELATED = 3;\n");
        assert!(warnings.is_empty());
        for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo4, Profile::Fo3, Profile::Sta1Classic] {
            assert_eq!(rules.group_rules(profile), GroupRules::defaults(profile), "{profile:?}");
            assert!(rules.group_digest_entries(profile).is_empty(), "{profile:?}");
        }
        let (a2, a1, fo3) = (GroupRules::defaults(Profile::Sta2Classic), GroupRules::defaults(Profile::Sta1Classic), GroupRules::defaults(Profile::Fo3));
        assert_eq!((a2.default_to_formation_move, fo3.default_to_formation_move, a1.default_to_formation_move), (true, false, false));
        assert_eq!((a2.leader_slowdown, a1.leader_slowdown), (Fixed::ONE, Fixed::from_f64(0.9f32 as f64)));
        assert!(!a1.formations_relative_to_ship);
    }

    #[test]
    fn group_defaults_use_each_profiles_cluster_radius() {
        for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo4, Profile::Fo3, Profile::Sta1Classic] {
            let g = GroupRules::defaults(profile);
            let radius = if profile == Profile::Sta1Classic { 800 } else { 1200 };
            assert_eq!(
                (g.cluster_radius, g.stuck_far_distance, g.stuck_far_progress, g.stuck_far_seconds, g.stuck_near_distance, g.stuck_near_seconds),
                (Fixed::from_int(radius), Fixed::from_int(1000), Fixed::from_int(100), 8, Fixed::from_int(500), 16),
            );
            assert_eq!((g.replan_distance, g.dissolve_share_percent, g.dissolve_distance), (Fixed::from_int(1500), 75, Fixed::from_int(700)));
        }
    }

    #[test]
    fn the_header_overrides_what_it_sets_and_keeps_the_rest() {
        let (rules, warnings) = Rules::from_header("float FORMATION_SPACING = 120.0;\nfloat FORMATION_LEADER_SLOWDOWN = 0.75;\nint cfgDEFAULT_TO_FORMATION_MOVE = 0;\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let g = rules.group_rules(Profile::Sta2Classic);
        assert_eq!((g.formation_spacing, g.leader_slowdown, g.default_to_formation_move), (Fixed::from_int(120), Fixed::from_f64(0.75), false));
        assert_eq!(g.cluster_radius, Fixed::from_int(1200));
        assert!(!g.formations_relative_to_ship);
    }

    #[test]
    fn each_profile_reads_its_own_spelling_of_the_default_move_key() {
        let (a1, _) = Rules::from_header("int DEFAULT_TO_FORMATION_MOVE = 1;\nint FORMATIONS_RELATIVE_TO_SHIP = 1;\n");
        let g = a1.group_rules(Profile::Sta1Classic);
        assert!(g.default_to_formation_move && g.formations_relative_to_ship);
        // The other spelling is ignored: Armada II family profiles keep their default.
        assert_eq!(a1.group_rules(Profile::Sta2Classic).default_to_formation_move, GroupRules::defaults(Profile::Sta2Classic).default_to_formation_move);
        assert!(!a1.group_rules(Profile::Fo3).default_to_formation_move);
        let (both, _) = Rules::from_header("int cfgDEFAULT_TO_FORMATION_MOVE = 0;\nint DEFAULT_TO_FORMATION_MOVE = 1;\n");
        assert!(!both.group_rules(Profile::Sta2Classic).default_to_formation_move);
        assert!(both.group_rules(Profile::Sta1Classic).default_to_formation_move);
        for key in GroupCfg::KEYS {
            assert!(TYPED_CFG_KEYS.contains(&key), "{key}");
        }
    }

    #[test]
    fn a_bad_value_warns_and_keeps_the_default() {
        let (rules, warnings) = Rules::from_header("float FORMATION_SPACING = wide;\nfloat FORMATION_LEADER_SLOWDOWN = -1.0;\nint cfgDEFAULT_TO_FORMATION_MOVE = yes;\n");
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert_eq!(rules.group_cfg(), GroupCfg::default());
        assert_eq!(rules.group_rules(Profile::Fo3), GroupRules::defaults(Profile::Fo3));
    }

    #[test]
    fn the_digest_holds_a_value_that_is_not_the_profiles_default_under_one_key_each() {
        let (rules, _) = Rules::from_header("float FORMATION_SPACING = 120.0;\nint cfgDEFAULT_TO_FORMATION_MOVE = 0;\nfloat FORMATION_LEADER_SLOWDOWN = 1.0;\n");
        let d = digest(&rules, Profile::Sta2Classic);
        assert_eq!(d.get("RTS_CFG.h:FORMATION_SPACING"), Some("120"));
        assert_eq!(d.get("RTS_CFG.h:cfgDEFAULT_TO_FORMATION_MOVE"), Some("0"));
        assert_eq!(d.get("RTS_CFG.h:FORMATION_LEADER_SLOWDOWN"), None, "the profile's own value digests like an absent key");
        // The same header under Fleet Operations 3.2.7 differs in other keys: values, not presence.
        let fo3 = digest(&rules, Profile::Fo3);
        assert_eq!(fo3.get("RTS_CFG.h:cfgDEFAULT_TO_FORMATION_MOVE"), None);
        assert_eq!(rules.group_digest_entries(Profile::Sta1Classic).len(), 2, "spacing and slowdown differ from the profile defaults; the mode equals its default");
    }

    #[test]
    fn each_key_changes_the_resolved_rules_and_so_the_digest() {
        let base = digest(&Rules::default(), Profile::Sta2Classic);
        for header in [
            "float FORMATION_SPACING = 90.0;\n",
            "float FORMATION_LEADER_SLOWDOWN = 0.9;\n",
            "int cfgDEFAULT_TO_FORMATION_MOVE = 0;\n",
        ] {
            let (rules, w) = Rules::from_header(header);
            assert!(w.is_empty(), "{w:?}");
            assert_ne!(digest(&rules, Profile::Sta2Classic), base, "{header}");
        }
    }

    #[test]
    fn the_relative_to_ship_key_counts_under_armada_i_only() {
        let (rules, w) = Rules::from_header("int FORMATIONS_RELATIVE_TO_SHIP = 1;\n");
        assert!(w.is_empty(), "{w:?}");
        assert_ne!(digest(&rules, Profile::Sta1Classic), digest(&Rules::default(), Profile::Sta1Classic));
        for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo4, Profile::Fo3] {
            assert!(!rules.group_rules(profile).formations_relative_to_ship, "{profile:?}");
            assert_eq!(digest(&rules, profile), digest(&Rules::default(), profile), "{profile:?}");
        }
    }
}

#[cfg(test)]
mod approach_tests {
    use super::*;

    /// [`WARP_KEY`] is a shell control (#2421). Changing its visibility
    /// leaves warp on and the rules digest unchanged. Content built in
    /// code may still switch warp off, and that is digested.
    #[test]
    fn warp_menu_visibility_is_independent_of_the_content_rule() {
        let digest = |r: &Rules| crate::digest::ContentDigest::from_entries(r.digest_entries());
        let key = format!("RTS_CFG.h:{WARP_KEY}");
        let (none, w) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        assert!(w.is_empty());
        assert_eq!(none.warp_enabled(), WARP_DEFAULT);
        for text in ["int GAME_OPTIONS_WARP = 0;\n", "int GAME_OPTIONS_WARP = 1;\n", "int GAME_OPTIONS_WARP = maybe;\n"] {
            let (header, w) = Rules::from_header(text);
            assert!(w.is_empty(), "{text}: {w:?}");
            assert!(header.warp_enabled(), "{text}");
            assert_eq!(digest(&header).hash64(), digest(&none).hash64(), "{text}");
        }
        assert!(!crate::TYPED_CFG_KEYS.contains(&WARP_KEY));
        // set in code, as a test or content built in code does
        let off = Rules::default().with_warp(Some(false));
        assert!(!off.warp_enabled());
        assert_eq!(digest(&off).get(&key), Some("0"));
        assert!(Rules::default().with_warp(None).warp_enabled());
    }

    /// `cfgTOO_CLOSE_TO_WARP` (#1102): typed, read beside the attack key without disturbing it,
    /// and digested only off its default. Values authored for the test.
    #[test]
    fn the_warp_move_distance_is_typed_and_digested_only_off_its_default() {
        let digest = |r: &Rules| crate::digest::ContentDigest::from_entries(r.digest_entries());
        let key = "RTS_CFG.h:cfgTOO_CLOSE_TO_WARP";
        let (none, _) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        assert_eq!(none.approach().too_close_to_warp, ApproachRules::DEFAULT_TOO_CLOSE_TO_WARP);
        assert!(digest(&none).get(key).is_none());

        let (set, w) = Rules::from_header("float cfgTOO_CLOSE_TO_WARP = 640.0;\n");
        assert!(w.is_empty());
        assert_eq!(set.approach().too_close_to_warp, Fixed::from_int(640));
        assert_eq!(set.approach().min_move_warp_distance, ApproachRules::default().min_move_warp_distance, "the attack key keeps its default");
        assert_eq!(digest(&set).get(key), Some(crate::digest::fixed_text(Fixed::from_int(640)).as_str()));
        assert!(digest(&set).get("RTS_CFG.h:cfg_MIN_MOVE_WARP_DISTANCE").is_none());
        assert_ne!(digest(&set).hash64(), digest(&none).hash64());

        // Set to the default: the same digest as a header without the key.
        let default = ApproachRules::DEFAULT_TOO_CLOSE_TO_WARP.to_f32();
        let (explicit, _) = Rules::from_header(&format!("float cfgTOO_CLOSE_TO_WARP = {default:.1};\n"));
        assert_eq!(digest(&explicit).hash64(), digest(&none).hash64());

        // Both keys, and a bad value for one: the other is still read.
        let (both, w) = Rules::from_header("float cfg_MIN_MOVE_WARP_DISTANCE = 1200.0;\nfloat cfgTOO_CLOSE_TO_WARP = 640.0;\n");
        assert!(w.is_empty());
        assert_eq!((both.approach().min_move_warp_distance, both.approach().too_close_to_warp), (Fixed::from_int(1200), Fixed::from_int(640)));
        let (bad, w) = Rules::from_header("float cfg_MIN_MOVE_WARP_DISTANCE = 1200.0;\nfloat cfgTOO_CLOSE_TO_WARP = near;\n");
        assert_eq!(w.len(), 1);
        assert_eq!((bad.approach().min_move_warp_distance, bad.approach().too_close_to_warp), (Fixed::from_int(1200), ApproachRules::DEFAULT_TOO_CLOSE_TO_WARP));
        assert!(crate::TYPED_CFG_KEYS.contains(&"cfgTOO_CLOSE_TO_WARP"));
    }

    #[test]
    fn the_warp_distance_is_typed_and_digested_only_off_the_engine_default() {
        let (none, _) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        assert_eq!(none.approach().min_move_warp_distance, Fixed::from_int(1500));
        let (stock, w) = Rules::from_header("float cfg_MIN_MOVE_WARP_DISTANCE = 1100.0;\n");
        assert!(w.is_empty());
        assert_eq!(stock.approach().min_move_warp_distance, Fixed::from_int(1100));
        let (fo, _) = Rules::from_header("float cfg_MIN_MOVE_WARP_DISTANCE = 999999.0;\n");
        assert_eq!(fo.approach().min_move_warp_distance, Fixed::from_int(999_999));
        let (bad, w) = Rules::from_header("float cfg_MIN_MOVE_WARP_DISTANCE = far;\n");
        assert_eq!(w.len(), 1);
        assert_eq!(bad.approach(), ApproachRules::default());
        let key = "RTS_CFG.h:cfg_MIN_MOVE_WARP_DISTANCE";
        let (explicit, _) = Rules::from_header("float cfg_MIN_MOVE_WARP_DISTANCE = 1500.0;\n");
        let digest = |r: &Rules| crate::digest::ContentDigest::from_entries(r.digest_entries());
        assert!(digest(&none).get(key).is_none());
        assert_eq!(digest(&none), digest(&explicit), "absent and the default digest alike");
        assert_eq!(digest(&stock).get(key), Some("1100"));
        assert_ne!(digest(&stock), digest(&fo));
    }
}

#[cfg(test)]
mod autonomy_tests {
    use super::*;

    #[test]
    fn absent_keys_read_as_the_engine_defaults() {
        let (rules, warnings) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        assert!(warnings.is_empty());
        assert_eq!(rules.autonomy(), AutonomyRules { movement: 1, special_weapon: 0 });
    }

    #[test]
    fn the_installed_headers_values_are_read() {
        for (text, want) in [
            ("int CRAFT_DEFAULT_MOVEMENT_AUTONOMY = 1;\nint CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = 2;\n", (1, 2)),
            ("int CRAFT_DEFAULT_MOVEMENT_AUTONOMY = 1;\nint CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = 1;\n", (1, 1)),
            // One key only: the other keeps the engine default.
            ("int CRAFT_DEFAULT_MOVEMENT_AUTONOMY = 2;\n", (2, 0)),
        ] {
            let (rules, warnings) = Rules::from_header(text);
            assert!(warnings.is_empty(), "{warnings:?}");
            let a = rules.autonomy();
            assert_eq!((a.movement, a.special_weapon), want, "{text}");
            let d = crate::digest::ContentDigest::from_entries(rules.digest_entries());
            assert_eq!(d.get("RTS_CFG.h:CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY"), Some(want.1.to_string().as_str()));
        }
    }

    #[test]
    fn one_valid_and_one_invalid_key_keep_the_valid_one() {
        let (rules, warnings) = Rules::from_header("int CRAFT_DEFAULT_MOVEMENT_AUTONOMY = 2;\nint CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = 9;\n");
        assert_eq!(warnings.len(), 1);
        assert_eq!(rules.autonomy(), AutonomyRules { movement: 2, special_weapon: 0 });
        let (rules, _) = Rules::from_header("int CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = 2;\n");
        assert_eq!(rules.autonomy(), AutonomyRules { movement: 1, special_weapon: 2 });
    }

    #[test]
    fn expressions_and_whole_floats_are_read() {
        let (rules, warnings) = Rules::from_header("int BASE = 1;\nint CRAFT_DEFAULT_MOVEMENT_AUTONOMY = BASE + 1;\nfloat CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = 2.0;\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(rules.autonomy(), AutonomyRules { movement: 2, special_weapon: 2 });
    }

    #[test]
    fn the_content_hash_sees_values_not_presence() {
        // An absent key and the engine default are the same rule (D10).
        let plain = sta_content_fake_hash(Rules::default());
        assert_eq!(plain, sta_content_fake_hash(Rules::default().with_autonomy(AutonomyRules::default())));
        assert_ne!(
            sta_content_fake_hash(Rules::default().with_autonomy(AutonomyRules { movement: 1, special_weapon: 1 })),
            sta_content_fake_hash(Rules::default().with_autonomy(AutonomyRules { movement: 1, special_weapon: 2 })),
        );
    }

    fn sta_content_fake_hash(rules: Rules) -> u64 {
        let fake = crate::fake::db();
        let mut b = crate::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            b = b.unit(u.clone());
        }
        b.build().unwrap().with_rules(rules).hash()
    }

    #[test]
    fn a_bad_level_warns_and_keeps_the_default() {
        let (rules, warnings) = Rules::from_header("int CRAFT_DEFAULT_MOVEMENT_AUTONOMY = 7;\nint CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = high;\n");
        assert_eq!(warnings.len(), 2);
        assert_eq!(rules.autonomy(), AutonomyRules::default());
    }
}

#[cfg(test)]
mod warp_routing_tests {
    use super::*;
    use crate::digest::ContentDigest;

    fn digest(rules: &Rules) -> ContentDigest {
        ContentDigest::from_entries(rules.digest_entries())
    }

    /// The two warp planner keys (#1148): read from the header, the cost also as an expression
    /// in other keys; absent, STA64's own defaults; digested only where they differ from them.
    #[test]
    fn the_buffer_and_the_cost_are_read_defaulted_and_digested_only_when_they_differ() {
        let (none, w) = Rules::from_header("int DEFAULT_TERRAIN_VALUE = 100;\n");
        assert!(w.is_empty());
        assert_eq!(none.warp_routing(), WarpRoutingRules::default());
        assert_eq!(none.warp_routing(), WarpRoutingRules { buffer: WarpRoutingRules::DEFAULT_BUFFER, cost: WarpRoutingRules::DEFAULT_COST });
        let d = digest(&none);
        assert!(d.get("RTS_CFG.h:cfg_WARP_INHIBITION_BUFFER").is_none() && d.get("RTS_CFG.h:cfg_WARP_INHIBITION_COST").is_none());

        let (set, w) = Rules::from_header("int DEFAULT_TERRAIN_VALUE = 100;\nfloat cfg_WARP_INHIBITION_BUFFER = 75.5;\nint cfg_WARP_INHIBITION_COST = DEFAULT_TERRAIN_VALUE * 7;\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(set.warp_routing(), WarpRoutingRules { buffer: Fixed::from_f64(75.5), cost: 700 });
        let d = digest(&set);
        assert!(d.get("RTS_CFG.h:cfg_WARP_INHIBITION_BUFFER").is_some());
        assert_eq!(d.get("RTS_CFG.h:cfg_WARP_INHIBITION_COST"), Some("700"));
        assert_ne!(d.hash64(), digest(&none).hash64());

        // one key alone: the other keeps its default and is not digested
        let (one, _) = Rules::from_header("float cfg_WARP_INHIBITION_BUFFER = 20.0;\n");
        assert_eq!(one.warp_routing(), WarpRoutingRules { buffer: Fixed::from_int(20), cost: WarpRoutingRules::DEFAULT_COST });
        assert!(digest(&one).get("RTS_CFG.h:cfg_WARP_INHIBITION_COST").is_none());
        // a header that restates the defaults is the same content as one without the keys
        let restated = format!("float cfg_WARP_INHIBITION_BUFFER = {}.0;\nint cfg_WARP_INHIBITION_COST = {};\n", WarpRoutingRules::DEFAULT_BUFFER.to_bits() >> 32, WarpRoutingRules::DEFAULT_COST);
        let (same, _) = Rules::from_header(&restated);
        assert_eq!(digest(&same).hash64(), digest(&Rules::from_header("").0).hash64());

        // a value that is no number warns and keeps the default; the other key is still read
        let (bad, w) = Rules::from_header("float cfg_WARP_INHIBITION_BUFFER = \"wide\";\nint cfg_WARP_INHIBITION_COST = 300;\n");
        assert_eq!(bad.warp_routing(), WarpRoutingRules { buffer: WarpRoutingRules::DEFAULT_BUFFER, cost: 300 });
        assert!(w.iter().any(|w| w.to_string().contains("cfg_WARP_INHIBITION_BUFFER")), "{w:?}");
        let (neg, w) = Rules::from_header("float cfg_WARP_INHIBITION_BUFFER = -5.0;\n");
        assert_eq!(neg.warp_routing().buffer, WarpRoutingRules::DEFAULT_BUFFER);
        assert!(!w.is_empty());
        // both keys are in the typed list
        for key in WarpRoutingRules::KEYS {
            assert!(TYPED_CFG_KEYS.contains(&key), "{key}");
        }
    }
}

#[cfg(test)]
mod pathing_tests {
    use super::*;

    /// The PATHING block as Armada II and Fleet Operations ship it.
    const STOCK: &str = "// PATHING\nint OFF_MAP_PATHING_COST = 90000;\nfloat HIGHEST_QUADTREE_GRID_RESOLUTION = 50.0;\n\
        int USE_PATH_PLANNING = 1;\nint IMPASSABLE_TERRAIN = -1;\nint DEFAULT_TERRAIN_VALUE = 100;\n\
        float NEBULAE_PATHING_COST = 300.0;\nfloat NEBULAE_PATHING_SAFETY_COEFFICIENT = 1.8;\n";

    #[test]
    fn the_stock_header_matches_the_defaults() {
        let (rules, warnings) = Rules::from_header(STOCK);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(rules.pathing(), PathingRules::default());
    }

    #[test]
    fn a_header_without_the_block_digests_like_the_stock_block() {
        // Values, not presence: absent and stock resolve alike.
        let (rules, _) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        assert_eq!(rules.pathing(), PathingRules::default());
        let (stock, _) = Rules::from_header(STOCK);
        assert_eq!(rules.digest_entries(), stock.digest_entries());
        let d = crate::digest::ContentDigest::from_entries(rules.digest_entries());
        assert_eq!(d.get("RTS_CFG.h:OFF_MAP_PATHING_COST"), Some("90000"));
        assert_eq!(d.get("RTS_CFG.h:USE_PATH_PLANNING"), Some("1"));
    }

    #[test]
    fn a_mod_changes_what_it_sets_and_keeps_the_rest() {
        let (rules, warnings) = Rules::from_header(
            "int USE_PATH_PLANNING = 0;\nfloat NEBULAE_PATHING_COST = 450.0;\nint DEFAULT_TERRAIN_VALUE = 100;\nint OFF_MAP_PATHING_COST = DEFAULT_TERRAIN_VALUE * 4;\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let p = rules.pathing();
        assert!(!p.enabled);
        assert_eq!(p.nebula_cost, 450);
        assert_eq!(p.off_map_cost, 400);
        assert_eq!(p.nebula_safety, PathingRules::default().nebula_safety);
        let (bad, warnings) = Rules::from_header("float NEBULAE_PATHING_SAFETY_COEFFICIENT = wide;\n");
        assert_eq!(bad.pathing().nebula_safety, PathingRules::default().nebula_safety);
        assert_eq!(warnings.len(), 1);
    }
}

#[cfg(test)]
mod cfg_tests {
    use super::*;
    use crate::digest::ContentDigest;

    /// The eight lines STA2 Classic Enhanced Gameplay changes, as both
    /// headers write them (comments as in the installed files).
    const CLASSIC: &str = "float HARD_AI_COST_HANDICAP = 0.6;\nfloat HARD_AI_SPEED_HANDICAP = 0.7;\n\
        int cfgFREIGHTERS_PER_NEBULA = 1;\nfloat SHIELD_DAMAGE_PROTECTION = 0.8;\nfloat REPAIR_SHIP_DISTANCE = 180;\n";
    const ENHANCED: &str = "float HARD_AI_COST_HANDICAP = 0.5; // JanB: decreased from 0.6\n\
        float HARD_AI_SPEED_HANDICAP = 0.6; // JanB: decreased from 0.7\nint cfgFREIGHTERS_PER_NEBULA = 3;\n\
        float SHIELD_DAMAGE_PROTECTION = 0.9; // JanB: increased from 0.8\nfloat BASE_CREW_PER_SEC = 30.0;\n\
        float REPAIR_SHIP_DISTANCE = 230;\nint CRAFT_DEFAULT_MOVEMENT_AUTONOMY = 1;\nint CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY = 1;\n";

    #[test]
    fn the_enhanced_keys_are_typed() {
        let (c, w) = Rules::from_header(CLASSIC);
        assert!(w.is_empty(), "{w:?}");
        let (e, w) = Rules::from_header(ENHANCED);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.cfg.freighters_per_nebula, Some(1));
        assert_eq!(e.cfg.freighters_per_nebula, Some(3));
        assert_eq!(e.cfg.shield_damage_protection, Some(Fixed::from_f64(0.9f32 as f64)));
        assert_eq!(e.cfg.repair_ship_distance, Some(Fixed::from_int(230)));
        assert_eq!(c.cfg.base_crew_per_sec, None);
        assert_eq!(e.cfg.base_crew_per_sec, Some(Fixed::from_int(30)));
        assert_eq!(c.cfg.yard_crew_per_sec(), Fixed::from_int(20), "absent key: the engine default");
        assert_eq!(e.cfg.yard_crew_per_sec(), Fixed::from_int(30));
        let neg = CfgRules { base_crew_per_sec: Some(Fixed::from_int(-5)), ..CfgRules::default() };
        assert_eq!(neg.yard_crew_per_sec(), Fixed::ZERO);
        assert_eq!(e.autonomy(), AutonomyRules { movement: 1, special_weapon: 1 });
        // Every changed line is a differing digest key.
        let (dc, de) = (ContentDigest::from_entries(c.digest_entries()), ContentDigest::from_entries(e.digest_entries()));
        let keys: Vec<String> = dc.differences(&de).into_iter().map(|d| d.key).collect();
        let mut want: Vec<String> = CfgRules::KEYS[..6].iter().chain(&["CRAFT_DEFAULT_SPECIALWEAPON_AUTONOMY"]).map(|k| format!("RTS_CFG.h:{k}")).collect();
        want.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        // Movement autonomy: Enhanced sets 1, the engine default.
        assert_eq!(keys, want);
        let first = dc.first_difference(&de).unwrap();
        assert_eq!((first.key.as_str(), first.ours.as_deref(), first.theirs.as_deref()), ("RTS_CFG.h:BASE_CREW_PER_SEC", Some("unset"), Some("30")));
    }

    #[test]
    fn bad_values_warn_and_stay_unset() {
        let (r, w) = Rules::from_header("float SHIELD_DAMAGE_PROTECTION = lots;\nint cfgFREIGHTERS_PER_NEBULA = 2.5;\n");
        assert_eq!((r.cfg.shield_damage_protection, r.cfg.freighters_per_nebula), (None, None));
        assert_eq!(w.len(), 2);
    }

    #[test]
    fn computer_handicaps_read_each_level_and_fall_back_to_the_engine() {
        let (r, w) = Rules::from_header(
            "float EASY_AI_SPEED_HANDICAP = 1.5;\nfloat MEDIUM_AI_COST_HANDICAP = 0.25;\nfloat HARD_AI_COST_HANDICAP = 0.125;\n",
        );
        assert!(w.is_empty(), "{w:?}");
        let cfg = &r.cfg;
        assert_eq!(cfg.ai_speed_handicap(AiDifficulty::Easy), 1.5);
        assert_eq!(cfg.ai_cost_handicap(AiDifficulty::Medium), 0.25);
        assert_eq!(cfg.ai_cost_handicap(AiDifficulty::Hard), 0.125);
        // Unset entries take the engine's own values.
        let [easy, medium, hard] = CfgRules::DEFAULT_AI_HANDICAPS;
        assert_eq!(cfg.ai_cost_handicap(AiDifficulty::Easy), easy.1);
        assert_eq!(cfg.ai_speed_handicap(AiDifficulty::Medium), medium.0);
        assert_eq!(cfg.ai_speed_handicap(AiDifficulty::Hard), hard.0);
        // A header value that is not a whole binary fraction keeps its single-precision value.
        let (odd, _) = Rules::from_header("float MEDIUM_AI_SPEED_HANDICAP = 0.3;\n");
        assert_eq!(odd.cfg.ai_speed_handicap(AiDifficulty::Medium), 0.3f32);
    }

    #[test]
    fn computer_cloak_chances_read_each_level_and_fall_back_to_the_engine() {
        let (r, w) = Rules::from_header("float EASY_AI_CLOAK_PERCENT = 12;\nfloat HARD_AI_CLOAK_PERCENT = 0;\nfloat cfg_MIN_MOVE_DISTANCE_FOR_CLOAK = 640.0;\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(r.cfg.ai_cloak_percent(AiDifficulty::Easy), Fixed::from_int(12));
        assert_eq!(r.cfg.ai_cloak_percent(AiDifficulty::Medium), CfgRules::DEFAULT_AI_CLOAK_PERCENTS[1]);
        assert_eq!(r.cfg.ai_cloak_percent(AiDifficulty::Hard), Fixed::ZERO);
        assert_eq!(r.cfg.min_move_distance_for_cloak(), Fixed::from_int(640));
        let none = Rules::from_header("").0;
        assert_eq!(none.cfg.min_move_distance_for_cloak(), CfgRules::DEFAULT_MIN_MOVE_FOR_CLOAK);
    }

    #[test]
    fn the_base_distances_are_read_and_fall_back_to_the_engine() {
        let (r, w) = Rules::from_header("float cfgPLANET_BASE_BUILD_BUFFER = 123.0;\nfloat cfgRESOURCE_LATINUM_SPACING = 45;\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((r.cfg.planet_base_distance(), r.cfg.resource_base_spacing()), (Fixed::from_int(123), Fixed::from_int(45)));
        let none = Rules::from_header("").0.cfg;
        assert_eq!(none.planet_base_distance(), CfgRules::DEFAULT_PLANET_BASE_BUILD_BUFFER);
        assert_eq!(none.resource_base_spacing(), CfgRules::DEFAULT_RESOURCE_LATINUM_SPACING);
    }

    #[test]
    fn campaign_difficulty_factors_read_the_header_and_fall_back_to_the_engine() {
        use crate::Difficulty::*;
        let (r, w) = Rules::from_header(
            "float EASY_DAMAGE = 0.75;\nfloat DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIER = 3.0;\nfloat HARD_SPECIAL_WEAPON_FIRE_MODIFIER = 0.5;\n",
        );
        assert!(w.is_empty(), "{w:?}");
        let quarter = Fixed::ONE / Fixed::from_int(4);
        assert_eq!(r.cfg.damage_difficulty_factor(Easy), Some(quarter * Fixed::from_int(3)));
        assert_eq!(r.cfg.damage_difficulty_factor(Normal), None);
        assert_eq!(r.cfg.damage_difficulty_factor(Hard), Some(CfgRules::DEFAULT_HARD_DAMAGE));
        assert_eq!(r.cfg.damage_difficulty_factor(Hardcore), Some(CfgRules::DEFAULT_HARD_DAMAGE));
        assert_eq!(r.cfg.special_weapon_fire_modifier(Easy), CfgRules::DEFAULT_SPECIAL_WEAPON_FIRE_MODIFIERS[0]);
        assert_eq!(r.cfg.special_weapon_fire_modifier(Normal), Fixed::from_int(3));
        assert_eq!(r.cfg.special_weapon_fire_modifier(Hardcore), quarter + quarter);
    }

    #[test]
    fn hardcore_is_offered_in_every_game_but_armada_one() {
        use crate::Profile;
        for profile in Profile::ALL {
            let hardcore = Difficulty::offered(profile).contains(&Difficulty::Hardcore);
            assert_eq!(hardcore, profile != Profile::Sta1Classic, "{profile:?}");
        }
    }

    #[test]
    fn armada_one_computer_players_have_one_factor_and_none_on_easy() {
        let (r, w) = Rules::from_header("float MEDIUM_AI_COST_AND_SPEED_HANDICAP = 0.3;\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(r.cfg.ai_cost_and_speed_handicap(AiDifficulty::Easy), None);
        assert_eq!(r.cfg.ai_cost_and_speed_handicap(AiDifficulty::Medium), Some(0.3f32));
        assert_eq!(r.cfg.ai_cost_and_speed_handicap(AiDifficulty::Hard), Some(CfgRules::DEFAULT_AI_COST_AND_SPEED.1));
    }

    #[test]
    fn every_typed_key_is_listed_once() {
        let mut keys = TYPED_CFG_KEYS.to_vec();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), TYPED_CFG_KEYS.len());
        assert!(TYPED_CFG_KEYS.iter().all(|k| !k.is_empty()));
        // The digest has one entry per typed key but the two officer keys
        // that resolve into MP_OFFICER_LIMIT, and the attack warp distance,
        // which is digested only when it differs from the engine default.
        // The two facing keys are digested only when set (SIM-39).
        let mut rules = Rules::default().with_approach(ApproachRules { min_move_warp_distance: Fixed::from_int(1100), too_close_to_warp: Fixed::from_int(900) }).with_warp(Some(false));
        // The two warp planner keys are digested only when they differ from STA64's defaults (#1148).
        rules = rules.with_warp_routing(WarpRoutingRules { buffer: WarpRoutingRules::DEFAULT_BUFFER + Fixed::ONE, cost: WarpRoutingRules::DEFAULT_COST + 1 });
        let (ferengi, _) = Rules::from_header("float cfgTSTATION_TIME_BETWEEN_FERENGI = 90;");
        rules.ferengi_visit_ticks = ferengi.ferengi_visit_ticks;
        assert_eq!(rules.ferengi_visit_ticks(), 90 * sta_core::TICK_HZ as sta_core::Tick);
        rules.upgrade_pod_maximum_tier = Some(9);
        rules.legacy_start = LegacyStart { dilithium: Some(1), crew: Some(2), ..LegacyStart::default() };
        rules.mission_start = MissionStart { dilithium: Some(1), latinum: Some(2), metal: Some(3), crew: Some(4), officers: None };
        rules.cfg.facing_weight = Some(Fixed::ONE);
        rules.cfg.facing_constant = Some(3);
        rules.cfg.deconstruct_percent_time = Some(Fixed::ONE);
        rules.cfg.biomatter_recycle_fraction = Some(Fixed::ONE);
        rules.cfg.map_edge_buffer = Some(Fixed::from_int(100));
        rules.cfg.station_placement_grid_size = Some(Fixed::from_int(64));
        rules.cfg.freighters_per_moon = Some(4);
        rules.cfg.resource_threat_penalty_coefficient = Some(Fixed::ONE);
        rules.cfg.easy_mining_modifier = Some(Fixed::from_int(3));
        rules.cfg.hard_mining_modifier = Some(Fixed::ONE);
        rules.cfg.medium_ai_cost_handicap = Some(Fixed::ONE);
        rules.cfg.medium_ai_speed_handicap = Some(Fixed::ONE);
        rules.cfg.easy_ai_cost_handicap = Some(Fixed::ONE);
        rules.cfg.easy_ai_speed_handicap = Some(Fixed::ONE);
        rules.cfg.easy_ai_cloak_percent = Some(Fixed::ONE);
        rules.cfg.medium_ai_cloak_percent = Some(Fixed::ONE);
        rules.cfg.hard_ai_cloak_percent = Some(Fixed::ONE);
        rules.cfg.min_move_for_cloak = Some(Fixed::ONE);
        rules.cfg.planet_base_build_buffer = Some(Fixed::ONE);
        rules.cfg.resource_latinum_spacing = Some(Fixed::ONE);
        rules.cfg.easy_damage = Some(Fixed::ONE);
        rules.cfg.hard_damage = Some(Fixed::ONE);
        rules.cfg.easy_special_weapon_fire = Some(Fixed::ONE);
        rules.cfg.default_special_weapon_fire = Some(Fixed::ONE);
        rules.cfg.hard_special_weapon_fire = Some(Fixed::ONE);
        rules.cfg.medium_ai_cost_and_speed = Some(Fixed::ONE);
        rules.cfg.hard_ai_cost_and_speed = Some(Fixed::ONE);
        rules.fields.planet_dewarp_radius_multiplier = Some(Fixed::ONE);
        rules.fields.black_hole_dewarp_radius_multiplier = Some(Fixed::ONE);
        rules.custom_fire_arcs = Some(false);
        rules.a1_dogfight = A1DogfightRules { pursuit_angle: Fixed::ONE, anchor_radius: Fixed::from_int(5) };
        rules.cloverleaf_radius_modifier = Some(Fixed::from_int(2));
        rules.a2_dogfight = A2DogfightRules { radius_modifier: Some(Fixed::from_int(3)), pursuit_angle: Some(Fixed::ONE) };
        rules.a1_combat_area = A1CombatArea { floor: Fixed::ONE, ceiling: Fixed::from_int(90) };
        rules.overview = OverviewCfg {
            skinny_combat_floor: Some(Fixed::ONE), skinny_combat_ceiling: Some(Fixed::from_int(2)),
            deep_combat_floor: Some(Fixed::from_int(3)), deep_combat_ceiling: Some(Fixed::from_int(4)), ..OverviewCfg::default()
        };
        rules.a1_black_hole_pathing = A1BlackHolePathing { cost: Some(350), safety: Fixed::from_int(2) };
        rules.a1_asteroid_pathing = A1AsteroidPathing { belt_cost: 201, width: Fixed::from_int(150) };
        let pop = PopulationRules { levels: [Fixed::from_int(1000); 4], civilian_rate_modifier: Fixed::ONE };
        let rules = rules.with_population(pop);
        let mut entries = rules.digest_entries();
        entries.extend(rules.a1_black_hole_digest_entries());
        entries.extend(rules.a1_asteroid_digest_entries());
        let d = ContentDigest::from_entries(entries);
        // The dilithium maximum contributes through the effective starting amounts.
        // The group keys (CON-59) resolve against the profile, so they digest through
        // `group_digest_entries` (see `group_tests`). The system hit point keys digest through
        // the unit hit points they change when the install is loaded.
        let through_units = [SYSTEM_HITPOINTS_BONUS_KEY, USE_SYSTEM_HITPOINTS_KEY];
        for k in TYPED_CFG_KEYS.iter().filter(|k| !matches!(**k, "MP_OFFICER_LIST_SIZE" | "SINGLE_PLAYER_OFFICER_LIMIT" | "cfgMaxOfficers" | "cfgMaxDilithium") && !GroupCfg::KEYS.contains(k) && !through_units.contains(k)) {
            assert!(d.get(&format!("RTS_CFG.h:{k}")).is_some(), "{k}");
        }
    }
}

#[cfg(test)]
mod legacy_start_tests {
    use super::*;
    use crate::digest::ContentDigest;

    const A1: &str = "int cfgMaxDilithium = 888888;\nint cfgMaxOfficers = 77;\nint cfgMaxCrew = 55555;\nint cfgStartingDilithium = 1234;\nint cfgStartingCrew = 2345;\n";

    #[test]
    fn armada_one_header_start_and_officer_cap_are_typed() {
        let (r, w) = Rules::from_header(A1);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(r.legacy_start(), LegacyStart { dilithium: Some(1234), max_dilithium: Some(888888), crew: Some(2345), officers: Some(77) });
        assert_eq!(r.officer_limit(0), Some(77));
        let d = ContentDigest::from_entries(r.digest_entries());
        assert_eq!(d.get("RTS_CFG.h:cfgStartingDilithium"), Some("1234"));
        assert_eq!(d.get("RTS_CFG.h:cfgStartingCrew"), Some("2345"));
    }

    #[test]
    fn the_mission_start_is_read_and_digested_when_set() {
        let (r, w) = Rules::from_header("int STARTING_DILITHIUM = 11;\nint STARTING_METAL = 33;\nint STARTING_CREW = -4;\nint SINGLE_PLAYER_OFFICER_LIMIT = 9;\nint MAX_OFFICERS = 8;\n");
        assert_eq!(w.len(), 1, "a negative stock is reported: {w:?}");
        assert_eq!(r.mission_start(), MissionStart { dilithium: Some(11), latinum: None, metal: Some(33), crew: None, officers: Some(8) });
        assert!(r.mission_start().is_set());
        assert!(!Rules::from_header("int SINGLE_PLAYER_OFFICER_LIMIT = 9;\n").0.mission_start().is_set());
        let digest = ContentDigest::from_entries(r.digest_entries());
        assert_eq!((digest.get("RTS_CFG.h:STARTING_METAL"), digest.get("RTS_CFG.h:STARTING_LATINUM")), (Some("33"), None));
        assert_eq!(digest.get("RTS_CFG.h:SINGLE_PLAYER_OFFICER_LIMIT"), Some("8"));
    }

    #[test]
    fn team_resource_maxima_are_read_and_digested_when_set() {
        let text = "int MAX_DILITHIUM = 4321;\nint MAX_METAL =\t 765;\nint MAX_LATINUM = 12.9;\nint MAX_BIOMATTER = 55;\n";
        let (r, w) = Rules::from_header(text);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(r.team_caps(), TeamCaps { dilithium: Some(4321), metal: Some(765), latinum: Some(12), biomatter: Some(55) });
        assert_eq!(Rules::from_header("").0.team_caps(), TeamCaps::default());
        let digest = ContentDigest::from_entries(r.digest_entries());
        assert_eq!((digest.get("RTS_CFG.h:MAX_DILITHIUM"), digest.get("RTS_CFG.h:MAX_BIOMATTER")), (Some("4321"), Some("55")));
        assert_eq!(ContentDigest::from_entries(Rules::default().digest_entries()).get("RTS_CFG.h:MAX_DILITHIUM"), None);
        let (bad, w) = Rules::from_header("int MAX_METAL = lots;\n");
        assert_eq!((bad.team_caps().metal, w.len()), (None, 1));
    }

    #[test]
    fn missing_armada_one_start_uses_the_dilithium_maximum() {
        let (rules, warnings) = Rules::from_header("int cfgMaxDilithium = 900;\nint cfgStartingCrew = 0;\n");
        assert!(warnings.is_empty());
        assert_eq!(rules.legacy_start().dilithium, Some(900));
        assert_eq!(rules.legacy_start().crew, Some(0));
    }

    #[test]
    fn a_header_without_the_keys_keeps_its_digest_and_an_explicit_officer_list_wins() {
        let (none, _) = Rules::from_header("int SOMETHING_ELSE = 1;\n");
        assert_eq!(none.legacy_start(), LegacyStart::default());
        assert_eq!(none.officer_limit(0), None);
        let d = ContentDigest::from_entries(none.digest_entries());
        assert!(d.get("RTS_CFG.h:cfgStartingDilithium").is_none() && d.get("RTS_CFG.h:cfgStartingCrew").is_none());
        let (r, _) = Rules::from_header("int SINGLE_PLAYER_OFFICER_LIMIT = 7;\nint cfgMaxOfficers = 33;\n");
        assert_eq!(r.officer_limits.len(), 1);
        assert_eq!(r.officer_limit(0), Some(7));
        assert_eq!(r.legacy_start().officers, None, "an explicit officer key wins: cfgMaxOfficers is not a second source");
    }

    #[test]
    fn bad_values_warn_and_stay_unset() {
        let (r, w) = Rules::from_header("int cfgStartingDilithium = lots;\nint cfgStartingCrew = -5;\nint cfgMaxOfficers = many;\n");
        assert_eq!(r.legacy_start(), LegacyStart::default());
        assert_eq!(r.officer_limit(0), None);
        assert_eq!(w.len(), 3);
    }

    #[test]
    fn armada_two_pattern_values_are_loaded_with_executable_fallbacks() {
        let (none, warnings) = Rules::from_header("");
        assert!(warnings.is_empty());
        assert_eq!(none.dogfight_radius_modifier(), Fixed::from_int(10));
        assert_eq!(none.pattern_pursuit_angle(), Fixed::from_f64(std::f64::consts::FRAC_PI_4));
        let (set, warnings) = Rules::from_header("float cfgDOGFIGHT_RADIUS_MODIFIER = 2.5;\nfloat ANCHOR_PURSUIT_POINT_ANGLE = (3.0/4);\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(set.dogfight_radius_modifier(), Fixed::from_f64(2.5));
        assert_eq!(set.pattern_pursuit_angle(), Fixed::from_f64(0.75));
        let d = crate::digest::ContentDigest::from_entries(set.without_a1_rules().digest_entries());
        assert!(d.get("RTS_CFG.h:cfgDOGFIGHT_RADIUS_MODIFIER").is_some());
        assert!(d.get("RTS_CFG.h:ANCHOR_PURSUIT_POINT_ANGLE").is_some(), "the pattern angle is digested once Armada I's is cleared");
        let (bad, warnings) = Rules::from_header("float cfgDOGFIGHT_RADIUS_MODIFIER = -1;\n");
        assert_eq!((bad.dogfight_radius_modifier(), warnings.len()), (Fixed::from_int(10), 1));
        assert!(TYPED_CFG_KEYS.contains(&DOGFIGHT_RADIUS_KEY));
    }

    #[test]
    fn cloverleaf_radius_modifier_is_loaded_and_digested_when_changed() {
        let (default, warnings) = Rules::from_header("float cfgCLOVERLEAF_RADIUS_MODIFIER = 1.2;");
        assert!(warnings.is_empty());
        assert_eq!(default.cloverleaf_radius_modifier(), Rules::default().cloverleaf_radius_modifier());
        let (custom, warnings) = Rules::from_header("float cfgCLOVERLEAF_RADIUS_MODIFIER = 2.0;");
        assert!(warnings.is_empty());
        assert_eq!(custom.cloverleaf_radius_modifier(), Fixed::from_int(2));
        let key = "RTS_CFG.h:cfgCLOVERLEAF_RADIUS_MODIFIER";
        assert!(custom.digest_entries().iter().any(|entry| entry.key == key));
        assert!(!default.digest_entries().iter().any(|entry| entry.key == key));
        assert!(TYPED_CFG_KEYS.contains(&CLOVERLEAF_RADIUS_KEY));
        assert!(TYPED_CFG_KEYS.contains(&FERENGI_VISIT_KEY));
    }

    // The literal mirrors the typed-in header text below and its expected parse; it is not meant as pi.
    #[allow(clippy::approx_constant)]
    #[test]
    fn a1_dogfight_defaults_and_nondefaults_are_typed_and_digested() {
        let (defaults, warnings) = Rules::from_header("");
        assert!(warnings.is_empty());
        assert_eq!(defaults.a1_dogfight(), A1DogfightRules::default());
        assert!(defaults.digest_entries().iter().all(|e| !e.key.contains("ANCHOR_")));

        // The stock parenthesized division remains supported locally even
        // though CfgH::f32 itself only accepts numeric literals.
        let (rules, warnings) = Rules::from_header(
            "float ANCHOR_PURSUIT_POINT_ANGLE = (3.14159/6);\nfloat ANCHOR_RADIUS = 5.0;\n",
        );
        assert_eq!(rules.a1_dogfight().pursuit_angle, Fixed::from_f64(f64::from(3.14159f32 / 6.0f32)));
        assert_eq!(rules.a1_dogfight().anchor_radius, Fixed::from_int(5));
        assert!(warnings.is_empty());
        let entries = rules.digest_entries();
        assert!(entries.iter().any(|e| e.key == "RTS_CFG.h:ANCHOR_RADIUS"));
        assert!(entries.iter().any(|e| e.key == "RTS_CFG.h:ANCHOR_PURSUIT_POINT_ANGLE"));
        assert!(TYPED_CFG_KEYS.contains(&"ANCHOR_PURSUIT_POINT_ANGLE"));
        assert!(TYPED_CFG_KEYS.contains(&"ANCHOR_RADIUS"));
    }
}

#[cfg(test)]
mod crew_tests {
    use super::*;
    use crate::digest::ContentDigest;

    fn digest(text: &str) -> ContentDigest {
        ContentDigest::from_entries(Rules::from_header(text).0.digest_entries())
    }

    #[test]
    fn max_crew_and_seat_rules_are_read_and_digested_only_when_set() {
        let d = digest("int STARTING_CREW_CAPACITY = 250;\nint MAX_CREW = 99999;\n");
        assert_eq!(Rules::from_header("int MAX_CREW = 99999;\n").0.crew().unwrap().max_crew, Some(99999));
        assert_eq!(d.get("RTS_CFG.h:MAX_CREW"), Some("99999"));
        let none = ContentDigest::from_entries(Rules::default().digest_entries());
        assert_eq!(none.get("RTS_CFG.h:MAX_CREW"), None);
        assert_eq!(none.get("race:seat-rules"), None);
        let rule = SeatRaceRule { officer_multiplier: Fixed::from_f64(0.5), ..SeatRaceRule::default() };
        let set = Rules::default().with_seat_races(vec![("x".into(), rule)]);
        assert_eq!(set.seat_race("X"), rule);
        assert_eq!(set.seat_race("y"), SeatRaceRule::default());
        assert_eq!(none.first_difference(&ContentDigest::from_entries(set.digest_entries())).unwrap().key, "race:seat-rules");
    }

    #[test]
    fn starting_crew_capacity_is_read_and_digested() {
        let (rules, _) = Rules::from_header("int STARTING_CREW_CAPACITY = 250;\n");
        assert_eq!(rules.crew().unwrap().starting_capacity, Some(250));
        let d = digest("int STARTING_CREW_CAPACITY = 250;\n");
        assert_eq!(d.get("RTS_CFG.h:STARTING_CREW_CAPACITY"), Some("250"));
        assert_ne!(d, digest("int STARTING_CREW_CAPACITY = 251;\n"));
        let (none, _) = Rules::from_header("int SOMETHING_ELSE = 1;\n");
        assert!(none.crew().is_none());
        assert_eq!(digest("int SOMETHING_ELSE = 1;\n").get("RTS_CFG.h:STARTING_CREW_CAPACITY"), Some("unset"));
    }

    #[test]
    fn race_accumulation_rates_are_digested() {
        let rates = |r: Vec<(String, Fixed)>| ContentDigest::from_entries(
            Rules::default().with_crew(CrewRules { starting_capacity: None, max_crew: None, clamps_stock: false, races: r }).digest_entries(),
        );
        let a = rates(vec![("fed".into(), Fixed::from_int(2))]);
        let b = rates(vec![("fed".into(), Fixed::from_int(3))]);
        assert_eq!(a.first_difference(&b).unwrap().key, "crew:accumulation");
        assert_eq!(a.get("crew:accumulation"), Some("[\"fed\":2]"));
    }
}

#[cfg(test)]
mod population_tests {
    use super::*;
    use crate::digest::ContentDigest;

    const HEADER: &str = "int cfgPOP_SPARSE = 1000;\nint cfgPOP_LIGHT = 2000;\nint cfgPOP_MEDIUM = 3000;\nint cfgPOP_HEAVY = 5000;\nfloat cfgPLANET_CIVILIAN_RATE_MODIFIER = 0.20;\n";

    #[test]
    fn the_population_keys_are_read_and_digested() {
        let (rules, w) = Rules::from_header(HEADER);
        assert!(w.is_empty(), "{w:?}");
        let p = rules.population().unwrap();
        assert_eq!([1u8, 2, 3, 4].map(|l| p.cap(l)), [1000, 2000, 3000, 5000].map(Fixed::from_int));
        assert_eq!(p.cap(0), Fixed::ZERO);
        assert_eq!(p.civilian_rate_modifier, Fixed::from_f64(0.2f32 as f64));
        let d = ContentDigest::from_entries(rules.digest_entries());
        assert_eq!(d.get("RTS_CFG.h:cfgPOP_HEAVY"), Some("5000"));
        let other = Rules::from_header(&HEADER.replace("5000", "6000")).0;
        assert_ne!(d, ContentDigest::from_entries(other.digest_entries()));
    }

    #[test]
    fn absent_or_partial_keys_leave_the_rules_inactive_and_the_digest_alone() {
        let (none, w) = Rules::from_header("int SOMETHING_ELSE = 3;\n");
        assert!(none.population().is_none() && w.is_empty());
        let d = ContentDigest::from_entries(none.digest_entries());
        assert!(d.get("RTS_CFG.h:cfgPOP_SPARSE").is_none());
        let (part, w) = Rules::from_header("int cfgPOP_SPARSE = 1000;\n");
        assert!(part.population().is_none());
        assert_eq!(w.len(), 1);
    }
}

#[cfg(test)]
mod strategic_view_cfg_tests {
    use super::*;
    use crate::Profile;

    fn parse(text: &str) -> (StrategicViewCfg, usize) {
        let mut w = Vec::new();
        let c = StrategicViewCfg::from_cfg(&CfgH::parse(text), &mut w);
        (c, w.len())
    }

    /// #2304: a craft below the minimum radius grows by the minimum over its radius, capped by the maximum; one at
    /// or above it does not grow; Armada I and STA64's own content never grow anything.
    #[test]
    fn a_small_craft_grows_up_to_the_cap_in_the_armada_ii_family_only() {
        let (c, w) = parse("float cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS = 40.0;\nfloat cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE = 1.5;\n");
        assert_eq!(w, 0);
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(c.growth(profile, 32.0), Some(1.25), "{profile:?}");
            assert_eq!(c.growth(profile, 10.0), Some(1.5), "capped: {profile:?}");
            assert_eq!(c.growth(profile, 0.0), Some(1.5), "a zero radius takes the cap: {profile:?}");
            assert_eq!(c.growth(profile, 40.0), None, "at the minimum: {profile:?}");
            assert_eq!(c.growth(profile, 90.0), None, "{profile:?}");
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(c.growth(profile, 10.0), None, "{profile:?}");
        }
    }

    /// Absent keys keep the executable's own values; a header that caps the growth at 1 still registers it (the
    /// craft counts as drawn at a scale of its own, at its own size); bad values are treated as unset.
    #[test]
    fn absent_keys_keep_the_executables_values_and_bad_ones_are_unset() {
        let (bare, w) = parse("");
        assert_eq!((bare, w), (StrategicViewCfg::default(), 0));
        let g = bare.growth(Profile::Sta2Classic, 20.0).unwrap();
        assert!(g > 1.0 && g < 2.0, "{g}");
        assert_eq!(bare.growth(Profile::Sta2Classic, 1.0), bare.growth(Profile::Sta2Classic, 2.0), "both capped");
        let (flat, _) = parse("float cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE = 1.0;\n");
        assert_eq!(flat.growth(Profile::FleetOps4, 10.0), Some(1.0));
        let (bad, w) = parse("float cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS = -3.0;\nfloat cfgMAX_STRATEGIC_VIEW_OBJECT_SCALE = 0.0;\n");
        assert_eq!((bad, w), (StrategicViewCfg::default(), 2));
    }

    #[test]
    fn the_rules_carry_the_header_values() {
        let (rules, _) = Rules::from_header("float cfgMIN_STRATEGIC_VIEW_OBJECT_RADIUS = 12.0;\n");
        assert_eq!(rules.strategic_view.min_object_radius, Some(Fixed::from_int(12)));
        assert_eq!(rules.strategic_view.max_object_scale, None);
    }
}

#[cfg(test)]
mod overview_cfg_tests {
    use super::*;
    use crate::Profile;

    fn parse(text: &str) -> (OverviewCfg, usize) {
        let mut w = Vec::new();
        let c = OverviewCfg::from_cfg(&CfgH::parse(text), &mut w);
        (c, w.len())
    }

    #[test]
    fn an_absent_where_mode_is_the_executables_three_and_absent_bounds_the_defaults() {
        let (c, w) = parse("");
        assert_eq!((c, w), (OverviewCfg::default(), 0));
        assert_eq!(c.where_mode(), 3);
        assert_eq!(c.height_bounds(), (0.0, 80.0));
        let (c, w) = parse("int cfgTACTICAL_WHERE_MODE = 1;\nfloat SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 30.0;\nfloat GRID_FX_MAX_SIZE = 12.0;\n");
        assert_eq!((c.where_mode(), c.height_bounds(), w), (1, (-20.0, 30.0), 0));
        assert_eq!(c.grid_fx_max_size, Some(Fixed::from_int(12)));
        // The order ring's entries; a growth rate that would not shrink the ring is not taken.
        let (c, w) = parse("float GRID_FX_MIN_SIZE = 3.0;\nfloat GRID_FX_GROWTH_RATE = 0.5;\nfloat GRID_FX_GROWTH_INTERVAL = 2.0;\nfloat GRID_FX_ROTATION_SPEED = -4.0;\n");
        assert_eq!((c.grid_fx_min_size, c.grid_fx_growth_interval, w), (Some(Fixed::from_int(3)), Some(Fixed::from_int(2)), 0));
        assert_eq!((c.grid_fx_growth_rate, c.grid_fx_rotation_speed), (Some(Fixed::from_f64(0.5)), Some(Fixed::from_int(-4))));
        assert_eq!(parse("float GRID_FX_GROWTH_RATE = 1.5;\n").0.grid_fx_growth_rate, None);
        assert_eq!(parse("float GRID_FX_GROWTH_RATE = later;\n").1, 1);
        assert_eq!(parse("int cfgTACTICAL_WHERE_MODE = soon;\n").1, 1);
    }

    /// The height bounds every client and host reader takes (#2258): the Armada II family the depth's band, the
    /// others the plain pair.
    #[test]
    fn match_height_bounds_take_the_depth_band_in_the_armada_two_family_only() {
        use crate::Profile;
        let (c, _) = parse("float SKINNY_SHIP_COMBAT_FLOOR = -5.0;\nfloat SKINNY_SHIP_COMBAT_CEILING = 25.0;\nfloat SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\n");
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(c.match_height_bounds(profile, MapDepth::Skinny), (-5.0, 25.0));
            assert_eq!(c.match_height_bounds(profile, MapDepth::Normal), (-20.0, 60.0));
            // The deep pair is absent from this header: the executable's own.
            assert_eq!(c.match_height_bounds(profile, MapDepth::Deep), (-3000.0, 3000.0));
        }
        for profile in [Profile::Sta1Classic, Profile::Native] {
            assert_eq!(c.match_height_bounds(profile, MapDepth::Skinny), c.height_bounds());
        }
        assert_eq!(parse("").0.match_height_bounds(Profile::Fo4, MapDepth::Normal), (-1250.0, 1250.0));
    }

    /// The three combat bands (#2258): the map depth picks its own pair, a key the header omits keeps
    /// the executable's value for that pair, and a bad value is treated as unset.
    #[test]
    fn the_map_depth_picks_one_of_three_combat_bands() {
        let (c, w) = parse("float SKINNY_SHIP_COMBAT_FLOOR = -5.0;\nfloat SKINNY_SHIP_COMBAT_CEILING = 25.0;\nfloat SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\nfloat DEEP_SPACE_SHIP_COMBAT_FLOOR = 150.0;\nfloat DEEP_SPACE_SHIP_COMBAT_CEILING = -90.0;\n");
        let fx = |v: i32| Fixed::from_int(v);
        assert_eq!(w, 0);
        assert_eq!(c.combat_height_band(MapDepth::Skinny), (fx(-5), fx(25)));
        assert_eq!(c.combat_height_band(MapDepth::Normal), (fx(-20), fx(60)));
        assert_eq!(c.combat_height_band(MapDepth::Deep), (fx(-90), fx(150)), "a swapped pair is ordered");
        let (bare, _) = parse("");
        let bands = [MapDepth::Skinny, MapDepth::Normal, MapDepth::Deep].map(|d| bare.combat_height_band(d));
        assert!(bands[0].1 < bands[1].1 && bands[1].1 < bands[2].1, "the executable's pairs widen with the depth: {bands:?}");
        let (half, _) = parse("float DEEP_SPACE_SHIP_COMBAT_CEILING = 500.0;\nfloat SKINNY_SHIP_COMBAT_FLOOR = nonsense;\n");
        assert_eq!(half.combat_height_band(MapDepth::Deep), (bands[2].0, fx(500)));
        assert_eq!(half.combat_height_band(MapDepth::Skinny), bands[0]);
    }

    /// The simulation reads the shallow and deep pairs, so a mod's values move the content digest and each
    /// key is a typed key; content without them keeps its digest.
    #[test]
    fn the_shallow_and_deep_pairs_are_digested_only_when_set() {
        let base = Rules::default().digest_entries();
        for key in OverviewCfg::BAND_KEYS {
            assert!(TYPED_CFG_KEYS.contains(&key), "{key}");
            let (rules, _) = Rules::from_header(&format!("float {key} = 12.0;\n"));
            let entries = rules.digest_entries();
            assert!(entries.iter().any(|e| e.key == format!("RTS_CFG.h:{key}")), "{key}");
            assert_eq!(entries.len(), base.len() + 1, "{key} adds exactly its own entry");
        }
        assert_eq!(Rules::from_header("float SHIP_COMBAT_FLOOR = 0.0;\n").0.digest_entries().len(), base.len());
    }

    /// The switch is read only where the Fleet Operations hook reads it; Armada I has no gesture at all.
    #[test]
    fn the_height_switch_gates_the_fleet_operations_family_only() {
        let (off, _) = parse("int DISABLE_HEIGHT_CHANGE = 1;\n");
        let (on, _) = parse("int DISABLE_HEIGHT_CHANGE = 0;\n");
        let (absent, _) = parse("");
        for p in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert!(!off.height_change(p) && on.height_change(p) && absent.height_change(p), "{p:?}");
        }
        for p in [Profile::Sta2Classic, Profile::Native] {
            assert!(off.height_change(p) && absent.height_change(p), "{p:?}");
        }
        assert!(!absent.height_change(Profile::Sta1Classic));
    }
}
