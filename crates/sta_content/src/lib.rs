//! The content seam (docs/WORKPLAN.md, S5 and S6): everything the simulation
//! knows about units, weapons and maps, as typed, fixed-point definitions.
//!
//! - Every number reaches the sim as [`Fixed`], converted once here
//!   (`Fixed::from_f64` of the parsed value). No other crate parses ODF
//!   numbers for the sim.
//! - A [`ContentDb`] is immutable once built and shared as `Arc`. Its
//!   [`ContentKey`]s index names sorted bytewise, so they agree on every peer
//!   that loaded the same content; [`ContentDb::hash`] says whether it did.
//! - Profile defaults come first, then per-ODF keys switch features per unit.
//!
//! [`ContentDb::load`] builds the database from ODFs ([`odf`], CON-03);
//! the BZN map loader (CON-07) is not written yet and answers
//! [`ContentError::Unsupported`]. [`ContentDb::builder`] and [`fake`] work
//! without any install. [`legacy`] still serves the map view's scenery ODFs.

mod a1_attack_paths;
pub mod admirals_log;
pub mod a1_physics;
pub mod ammunition;
pub mod aip;
pub mod build_availability;
pub mod button_slots;
pub mod confinement;
pub mod db;
pub mod def;
pub mod digest;
pub mod explosion;
pub mod fake;
pub mod features;
pub(crate) mod freight;
pub(crate) mod mine_array;
pub mod fire_arcs;
pub mod formation;
pub mod gui_cfg;
pub mod launch;
pub mod native_muzzle;
pub mod lifecycle;
pub mod modules;
pub mod coverage;
pub mod layered;
pub mod index;
pub mod json5;
pub mod legacy;
pub mod model_sphere;
pub mod profile;
pub mod planet;
pub mod race;
pub mod random_map;
pub mod repair_geometry;
pub mod resources;
pub mod rules;
pub mod techtree;
pub mod tech_level;
pub mod map;
pub mod odf;
pub mod orbital_income;
pub mod ghost_light;
pub mod strings;
pub mod unit;
pub mod weapon;
pub mod stock_special;
pub mod special_wave;
pub mod target_hardpoints;

pub use button_slots::{ButtonSlots, SlotCommand};
pub use aip::{Aip, AipList, AipValue, AipVar, BuildItem};
pub use confinement::{ConfinementInitial, ConfinementOverrides, ConfinementRules, ConfinementSpatial};
pub use a1_physics::{A1AttitudeDynamics, A1Borg, A1Dynamics};
pub use db::{ContentBuilder, ContentDb, DEFAULT_TECH_TREE};
pub use def::{ROOTS_SOUTH_BUFFER, STARBASE_FOOTPRINT_BUFFER};
pub use def::{A1BaseOfficers, A1SpecialDef, A1SpecialKind, ProvidedResearch, A2Effect, A2SpecialDef, A2Target, BorgFlight, BorgLinear, BuildDef, CasualtyDef, ClassLabel, ColonizePodDef, DefRef, DestroyedCost, FederationWeaponDef, FireArc, FlightControl, FxRefs, Hardpoint, LatinumFreighter, LaunchPoint, MineArray, Lookup, MoveStats, NebulaEffects, NebulaKind, NebulaPathing, OrdnanceCrewLoss, OverridePhase, OverrideVisual, PitchServo, RepairDef, ResourceWeaponDef, SelfDestructBlast, ShieldDef, SmoothAttitude, ShotFlare, ShotLight, ShotLook, ShotScale, SoundRefs, TargetMaskDef, ToHitDef, TradeGood, TradeStationDef, TransportDef, UnitDef, UnitStatsDef, VoiceEvents, VoiceTopic, WeaponBaseDef, WeaponDef, WeaponKind, WeaponSounds, WormholeTransitDef};
pub use explosion::{ChunkCfg, ExplosionDef, ExplosionTable, RingShape, ShockwaveDef};
pub use features::{Features, Profile};
pub use formation::{BuiltIn, Formation, Formations, Slot as FormationSlot};
pub use orbital_income::{NodeIncome, StationMining};
pub use ghost_light::GhostLighting;
pub use planet::PlanetRole;
pub use gui_cfg::{Colour, GuiCfg, GuiLayout, GuiValue, Panel, Rect};
pub use index::{OdfEntry, OdfIndex};
pub use strings::{LabelMap, StringTable};
pub use race::{
    Loadout, RaceBoarding, RaceCrew, RaceDef, RaceLogLabels, RaceOfficerText, RaceRepair, Races, SeatRaceRule, StartingResources, dominant_race,
};
pub use map::{field_radius, nebula_radius};
pub use repair_geometry::RepairAttachment;
pub use def::{ResearchSlot, ResearchBuildSlot, SystemUpgrade, UpgradeSystem};
pub use resources::ResourceModel;
pub use rules::{A1AsteroidPathing, A1BlackHolePathing, A1CombatArea, A1DogfightRules, ApproachRules, AutonomyRules, CfgRules, CrewRules, FieldCfg, GroupCfg, GroupRules, LegacyStart, OfficerLimit, OverviewCfg, PathingRules, PopulationRules, Rules, ShotCfg, TransporterRules, WarpRoutingRules, TYPED_CFG_KEYS};
pub use digest::{ContentDigest, DigestEntry, EntryDiff};
pub use profile::{resolve_features, DetectStep, Detection, Overrides, ROOTS_ASSET_VERSION, FEATURE_NAMES, ODF_KEY_PREFIX};
pub use techtree::{Availability, BuildOption, CapacityList, Condition, Owned, Requirement, TechEntry, TechState, TechTree, TtSource, Unmet};
pub use map::{AssaultStart, AsteroidBelt, BeltPath, InitialState, MapDef, MapObject, MapObjective, Region, RegionKind, RegionShape, Scenery, SceneryLight, SceneryPlanet, StartPos, RegionLabel, WormholeLink};
pub use sta_core::{ContentKey, Fixed, Vec3};

/// Why content could not be loaded or built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ContentError {
    /// A loader that is planned but not written yet.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// Two definitions share a name (names compare ASCII case-insensitively,
    /// as ODF names do).
    #[error("duplicate definition: {0}")]
    Duplicate(String),
    /// A definition names another that does not exist.
    #[error("{from} refers to {to}, which is not defined")]
    Dangling { from: String, to: String },
    /// Files include each other in a loop (a file including its own name
    /// means the layer below and is not one).
    #[error("include cycle: {0}")]
    IncludeCycle(String),
    /// A mounted XML tree could not be read in full.
    #[error("{0}")]
    MalformedTechTree(Warning),
}

/// Content loading's result.
pub type Result<T, E = ContentError> = std::result::Result<T, E>;

/// Something a loader skipped or guessed, reported instead of failing the
/// whole load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// The file or definition concerned; empty when none applies.
    pub file: String,
    pub message: String,
}

impl Warning {
    pub fn new(file: impl Into<String>, message: impl Into<String>) -> Warning {
        Warning { file: file.into(), message: message.into() }
    }

    /// A planned loader that is not written yet.
    pub fn unsupported(what: &str) -> Warning {
        Warning::new("", format!("unsupported: {what}"))
    }
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.file.is_empty() { f.write_str(&self.message) } else { write!(f, "{}: {}", self.file, self.message) }
    }
}
