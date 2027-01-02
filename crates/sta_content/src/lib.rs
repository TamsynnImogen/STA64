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
pub mod a1_start;
pub mod ammunition;
pub mod aip;
pub mod bio_pulse;
pub mod build_availability;
pub mod build_time;
pub mod setup_sliders;
pub mod button_slots;
pub mod confinement;
pub mod db;
pub mod def;
pub mod digest;
pub mod explosion;
mod explosion_object;
pub mod fake;
pub mod features;
pub(crate) mod freight;
pub(crate) mod mine_array;
pub mod fire_arcs;
pub mod formation;
pub mod strategic_map;
pub mod team_palette;
pub mod gui_cfg;
pub mod launch;
pub mod native_muzzle;
pub mod lifecycle;
pub mod match_classes;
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
pub mod squadron;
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

pub use button_slots::ButtonSlots;
pub use button_slots::SlotCommand;
pub use aip::Aip;
pub use aip::AipList;
pub use aip::AipValue;
pub use aip::AipVar;
pub use aip::BuildItem;
pub use aip::INITIAL_RECOMPUTE_PERIOD;
pub use confinement::ConfinementInitial;
pub use confinement::ConfinementOverrides;
pub use confinement::ConfinementRules;
pub use confinement::ConfinementSpatial;
pub use a1_physics::A1AttitudeDynamics;
pub use a1_physics::A1Borg;
pub use a1_physics::A1Dynamics;
pub use db::ContentBuilder;
pub use db::ContentDb;
pub use db::DEFAULT_TECH_TREE;
pub use def::{ROOTS_DOWN_BUFFER, ROOTS_SOUTH_BUFFER, STOCK_VERTICAL_BUFFER};
pub use def::BufferPattern;
pub use def::STARBASE_FOOTPRINT_BUFFER;
pub use def::A1BaseOfficers;
pub use def::Controller;
pub use def::A1SpecialDef;
pub use def::A1SpecialKind;
pub use def::ProvidedResearch;
pub use def::A2Effect;
pub use def::{AvatarDef, DisplayDef, SystemsTip};
pub use def::EffectIconDef;
pub use def::A2SpecialDef;
pub use def::A2Target;
pub use def::BorgFlight;
pub use def::BorgLinear;
pub use def::BuildDef;
pub use def::CasualtyDef;
pub use def::ClassLabel;
pub use def::ColonizePodDef;
pub use def::DefRef;
pub use def::DestroyedCost;
pub use def::FederationWeaponDef;
pub use def::FireArc;
pub use def::FlightControl;
pub use def::FxRefs;
pub use def::Hardpoint;
pub use def::LatinumFreighter;
pub use def::LaunchPoint;
pub use def::MineArray;
pub use def::Lookup;
pub use def::MoveStats;
pub use def::NebulaEffects;
pub use def::NebulaKind;
pub use def::NebulaPathing;
pub use def::OrdnanceCrewLoss;
pub use def::OverridePhase;
pub use def::OverrideVisual;
pub use def::{CommandoFall, CommandoPhase};
pub use def::PitchServo;
pub use def::RepairDef;
pub use def::ResourceWeaponDef;
pub use def::SelfDestructBlast;
pub use explosion_object::DeathRing;
pub use def::Wreckage;
pub use def::ShieldDef;
pub use def::SmoothAttitude;
pub use def::ShotFlare;
pub use def::ShotLight;
pub use def::ShotLook;
pub use def::ShotScale;
pub use def::SoundRefs;
pub use def::TargetMaskDef;
pub use def::ToHitDef;
pub use def::TradeGood;
pub use def::TradeStationDef;
pub use def::TransportDef;
pub use def::UnitDef;
pub use def::UnitStatsDef;
pub use def::VoiceEvents;
pub use def::VoiceTopic;
pub use def::WeaponBaseDef;
pub use def::WeaponDef;
pub use def::WeaponKind;
pub use def::WeaponSounds;
pub use def::WormholeTransitDef;
pub use explosion::ChunkCfg;
pub use explosion::ExplosionDef;
pub use explosion::ExplosionTable;
pub use explosion::RingShape;
pub use explosion::RumbleDef;
pub use explosion::ShockwaveDef;
pub use features::Features;
pub use features::Profile;
pub use formation::BuiltIn;
pub use formation::Formation;
pub use formation::Formations;
pub use strategic_map::StrategicMap;
pub use team_palette::TeamPalette;
pub use formation::Slot as FormationSlot;
pub use orbital_income::NodeIncome;
pub use orbital_income::StationMining;
pub use ghost_light::GhostLighting;
pub use planet::PlanetRole;
pub use gui_cfg::Colour;
pub use gui_cfg::GuiCfg;
pub use gui_cfg::GuiLayout;
pub use gui_cfg::GuiValue;
pub use gui_cfg::Panel;
pub use gui_cfg::Rect;
pub use index::OdfEntry;
pub use index::OdfIndex;
pub use strings::LabelMap;
pub use strings::StringTable;
pub use race::Loadout;
pub use race::RaceBoarding;
pub use race::RaceCrew;
pub use race::RaceDef;
pub use race::{RaceButtonSounds, RaceLogLabels};
pub use race::RaceScriptValues;
pub use race::RaceOfficerText;
pub use race::RaceRepair;
pub use race::Races;
pub use race::SeatRaceRule;
pub use race::{StartingResources, StartingUnits};
pub use race::dominant_race;
pub use map::{field_radius, DEFAULT_FIELD_RADIUS, NATIVE_FIELD_RADIUS};
pub use map::{NEBULA_DRAW_RADIUS, nebula_draw_radius, nebula_radius};
pub use repair_geometry::RepairAttachment;
pub use def::ResearchSlot;
pub use def::ResearchBuildSlot;
pub use def::SystemUpgrade;
pub use def::UpgradeSystem;
pub use resources::ResourceModel;
pub use rules::A1AsteroidPathing;
pub use rules::A1BlackHolePathing;
pub use rules::A1CombatArea;
pub use rules::{A1DogfightRules, A2DogfightRules};
pub use rules::ApproachRules;
pub use rules::AutonomyRules;
pub use rules::CfgRules;
pub use rules::BuildTimeTooltip;
pub use rules::AiDifficulty;
pub use rules::Difficulty;
pub use rules::MapDepth;
pub use rules::CrewRules;
pub use rules::TeamCaps;
pub use rules::FieldCfg;
pub use rules::GameSpeed;
pub use rules::GroupCfg;
pub use rules::GroupRules;
pub use rules::{LegacyStart, MissionStart};
pub use rules::OfficerLimit;
pub use rules::OverviewCfg;
pub use rules::StrategicViewCfg;
pub use rules::PathingRules;
pub use rules::PopulationRules;
pub use rules::Rules;
pub use rules::ShotCfg;
pub use rules::TransporterRules;
pub use rules::WarpRoutingRules;
pub use rules::TYPED_CFG_KEYS;
pub use digest::ContentDigest;
pub use digest::DigestEntry;
pub use digest::EntryDiff;
pub use profile::resolve_features;
pub use profile::DetectStep;
pub use profile::Detection;
pub use profile::Overrides;
pub use profile::ROOTS_ASSET_VERSION;
pub use profile::FEATURE_NAMES;
pub use profile::ODF_KEY_PREFIX;
pub use techtree::Availability;
pub use techtree::BuildOption;
pub use techtree::CapacityList;
pub use techtree::Condition;
pub use techtree::Owned;
pub use techtree::Requirement;
pub use techtree::TechEntry;
pub use techtree::TechState;
pub use techtree::TechTree;
pub use techtree::TtSource;
pub use techtree::Unmet;
pub use map::AssaultStart;
pub use map::AsteroidBelt;
pub use map::BeltPath;
pub use map::InitialState;
pub use map::MapDef;
pub use map::MapObject;
pub use map::MapObjective;
pub use map::Region;
pub use map::RegionKind;
pub use map::RegionShape;
pub use map::Scenery;
pub use map::SceneryLight;
pub use map::SceneryPlanet;
pub use map::StartPos;
pub use map::RegionLabel;
pub use map::{ObjectName, WormholeLink, WormholeName};
pub use sta_core::ContentKey;
pub use sta_core::Fixed;
pub use sta_core::Vec3;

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
