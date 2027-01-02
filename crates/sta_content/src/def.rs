//! Unit and weapon definitions: what the sim reads about a thing, in ticks and
//! [`Fixed`]. Seam types (S5); CON-03 fills them from ODFs, CON-04 from JSON5.

use std::sync::Arc;

use sta_core::{ContentKey, Fixed, Tick};

use crate::features::Features;

/// A reference from one definition to another, by ODF name as the data
/// writes it. [`ContentDb`](crate::ContentDb) resolves `key` when it is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefRef {
    pub odf: String,
    /// [`ContentKey::NONE`] until resolved.
    pub key: ContentKey,
}

impl DefRef {
    pub fn new(odf: impl Into<String>) -> DefRef {
        DefRef { odf: odf.into(), key: ContentKey::NONE }
    }
}

/// An ODF `classLabel`, lower-cased (`craft`, `starbase`, `shipyard`, ...;
/// see docs/data/odf_classes.md). Kept as text: which engine class a label
/// means is the sim's business, and many labels have no system yet.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ClassLabel(pub String);

impl ClassLabel {
    pub fn new(label: &str) -> ClassLabel {
        ClassLabel(label.to_ascii_lowercase())
    }

    /// The labels STA64 runs as craft whatever their movement (`sta_sim::EntityKind::of`).
    /// SIM-30: `colony` is the colony ship, a craft in the original (RTTI `Colony` is a `Craft`).
    pub fn is_craft(&self) -> bool {
        matches!(self.0.as_str(), "craft" | "freighter" | "constructionrig" | "wingman" | "repairship" | "cargo_ship"
            | "evolver" | "scavenger" | "fighter" | "colony")
    }

    /// The labels STA64 runs as stations (`sta_sim::EntityKind::of`).
    pub fn is_station(&self) -> bool {
        matches!(self.0.as_str(), "starbase" | "shipyard" | "buildyard" | "research" | "mining" | "p_mining"
            | "sensor" | "trading_station")
    }
}

/// Movement limits, from a craft's physics ODF (`physicsFile`).
///
/// The first five fields are what every movement model reads. The rest are
/// Armada II "smooth physics" keys that only that model reads
/// (`sta_sim::kinematics`); STA64's own model ignores them. Values are the
/// ODF's own, unscaled: each model turns them into rates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveStats {
    /// Cruise speed, units per second (`impulseSpeed`).
    pub max_speed: Fixed,
    /// `forwardAccel`. Native model: a seconds-to-full-speed reciprocal
    /// (speed changes by `forward_accel * max_speed` per second; our
    /// reading). Smooth model: scaled by `combat_speed`.
    pub forward_accel: Fixed,
    /// `turnOmega`. Native model: radians per second. Smooth model: scaled
    /// by `combat_speed`.
    pub turn_omega: Fixed,
    /// `turnAlpha`. Native model: radians per second squared. Smooth model:
    /// a share of the turn rate per second.
    pub turn_alpha: Fixed,
    /// `turnOmegaFractionAtRest`. Native model: the share of the turn rate available at
    /// rest. Smooth model: raises the turn rate above impulse speed only.
    pub turn_at_rest: Fixed,
    /// `combatSpeed`, units per second: the scale of the smooth model's
    /// acceleration and turn rates. Defaults to `max_speed`.
    pub combat_speed: Fixed,
    /// `turnAlphaFractionAtRest`: as `turn_at_rest`, for the smooth model's turn
    /// acceleration. Defaults to `turn_at_rest`.
    pub turn_alpha_at_rest: Fixed,
    /// `tooCloseToTurn`, units: inside it a craft stops rather than circling
    /// round to its point, and arrives once slow enough. Default 50 (the
    /// stock files' "usually 50").
    pub too_close_to_turn: Fixed,
    /// `pathLeadDistance`, units: how far ahead on its path a craft aims,
    /// and how near a waypoint it moves on to the next leg. Default 150 (the
    /// stock files' "usually 150").
    pub path_lead: Fixed,
    /// `turnControlAngle`, degrees: inside it the turn onto a heading is
    /// damped. Default 20.
    pub turn_control_angle: Fixed,
    /// `turnControlSquared`: damp by the square of the remaining share.
    pub turn_control_squared: bool,
    /// `forwardControlDistance`, units: inside it the approach to a stop is
    /// damped. Default 70.
    pub forward_control_distance: Fixed,
    /// `warpSpeed`, units per second; zero when the ODF has none. Read by the
    /// attack approach (SIM-36) from the unit's definition: it is not part of
    /// the smooth fields, the digest or the snapshot's stats mirror; a
    /// snapshot load re-reads it from the definition.
    pub warp_speed: Fixed,
    /// `tooCloseForWarp` (Armada I physics ODFs), units: a plain move
    /// whose goal is farther than this goes to warp (SIM-64; the attack approach
    /// does not read it). Zero when the
    /// ODF has none (Armada II and later: warp on a plain move is opt-in).
    /// Like `warp_speed` the sim reads it from the definition.
    pub too_close_for_warp: Fixed,
    /// `headingCloseEnoughForWarp` (Armada I), degrees: the craft may warp
    /// while its heading is within this of the goal. Zero when absent.
    pub heading_close_for_warp: Fixed,
    /// `backwardAccel`: the smooth model's acceleration whenever the speed a unit asks for is
    /// zero, as a multiple of its forward acceleration, where the unit's `brake_accel` feature
    /// is on (the Fleet Operations hooks). `Some` only there and only when the key is present
    /// and not negative: an explicit zero is a value (no acceleration at all), not an absent
    /// key. `None` (off, absent or negative): the unit uses its forward acceleration. Like
    /// `warp_speed` the sim reads it from the definition (not in the snapshot's stats mirror
    /// nor the movement digest).
    pub backward_accel: Option<Fixed>,
    /// The unit's `brake_accel` feature: the Fleet Operations hooks' speed controller (the
    /// `backwardAccel` rule above and their requested-speed formula, `sta_sim::kinematics`).
    /// Set by the loader from the unit's features; like `warp_speed` the sim reads it from
    /// the definition.
    pub brake_accel: bool,
    /// The Armada II engine's flight control class, from the physics file's
    /// `physics` key (Armada II engine profiles only; `Smooth` elsewhere and
    /// for things that never move). Like `warp_speed` the sim reads it from
    /// the definition.
    pub control: FlightControl,
    /// The Borg control's keys, `Some` only when `control` is
    /// [`FlightControl::Borg`]. Like `warp_speed` the sim reads it from the
    /// definition.
    pub borg: Option<BorgFlight>,
    /// The smooth control's pitch and roll keys, `Some` only under the Armada II engine for a
    /// craft that does not fly the Borg control and whose physics file sets one of them. Like
    /// `warp_speed` the sim reads it from the definition.
    pub attitude: Option<SmoothAttitude>,
}

/// The smooth control's attitude keys, the physics file's own values (scaled by the sim).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmoothAttitude {
    /// The pitch servo; `None` when the file has no `pitchOmega` (STA64 then moves heights by
    /// its own straight-line rule, interim: the original leaves the servo undefined).
    pub pitch: Option<PitchServo>,
    /// `rollCoupling`: the bank per unit of yaw rate, in twentieths of a radian per radian per
    /// second (zero when absent).
    pub roll_coupling: Fixed,
}

/// The smooth control's pitch keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PitchServo {
    /// `pitchOmega`: the pitch rate limit per unit of half the `combatSpeed`, radians per second.
    pub omega: Fixed,
    /// `pitchAlpha`: the pitch acceleration as a share of the pitch rate limit per second.
    pub alpha: Fixed,
    /// `pitchOmegaFractionAtRest`: as `turnOmegaFractionAtRest`, for the pitch rate.
    pub omega_at_rest: Fixed,
    /// `pitchAlphaFractionAtRest`: as `turnAlphaFractionAtRest`, for the pitch acceleration.
    pub alpha_at_rest: Fixed,
    /// `pitchDefault`, degrees, nose up positive: the pitch an idle craft returns to.
    pub default: Fixed,
    /// `pitchDefaultSpeed`: the share (in quarters) of the pitch limits the return to
    /// `pitchDefault` runs at; zero or less holds the last pitch.
    pub default_speed: Fixed,
}

/// The control class an Armada II engine physics file names with `physics`:
/// a case-insensitive prefix `smooth`, `borg` or `hover`; absent or any other
/// value means hover (read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlightControl {
    #[default]
    Smooth,
    Borg,
    /// Interim (STA64): no hover model yet, the sim flies these units smooth.
    Hover,
}

impl FlightControl {
    /// The control a `physics` value selects (`None`: the key is absent).
    pub fn of_value(value: Option<&str>) -> FlightControl {
        let value = value.map(str::trim).unwrap_or_default().as_bytes();
        let starts = |prefix: &str| value.len() >= prefix.len() && value[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes());
        if starts("smooth") {
            FlightControl::Smooth
        } else if starts("borg") {
            FlightControl::Borg
        } else {
            FlightControl::Hover
        }
    }

    /// Stable lower-case name for digests and messages.
    pub fn name(self) -> &'static str {
        match self {
            FlightControl::Smooth => "smooth",
            FlightControl::Borg => "borg",
            FlightControl::Hover => "hover",
        }
    }
}

/// The linear keys of one Borg parameter set, the ODF's own values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BorgLinear {
    /// `braccelControlStiffness`, 1/s^2: velocity and position servo stiffness.
    pub braccel_control_stiffness: Fixed,
    /// `frontBackInertia`: seconds times `combatSpeed`; sets the thrust limit's lag.
    pub front_back_inertia: Fixed,
    /// `tooSlowToTurn`, units per second: below it a craft near its goal holds its facing.
    pub too_slow_to_turn: Fixed,
}

/// An Armada II engine Borg craft's flight keys. Set 0 is the physics file,
/// set 1 the `combatPhysicsFile` over the physics file (a key the combat file
/// leaves out comes from the physics file). The linear keys come from the
/// active set; the spin keys always from set 1 (read from the executable,
/// static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BorgFlight {
    pub sets: [BorgLinear; 2],
    /// `maxRotationSpeed`, radians per second (set 1).
    pub max_rotation_speed: Fixed,
    /// `rotationAcceleration`, 1/s: the spin rate's lag (set 1).
    pub rotation_acceleration: Fixed,
    /// `rotationStiffness`, 1/s^2 (set 1).
    pub rotation_stiffness: Fixed,
}

impl MoveStats {
    /// The common five; the smooth-physics fields take their defaults.
    pub fn from_f32(max_speed: f32, forward_accel: f32, turn_omega: f32, turn_alpha: f32, turn_at_rest: f32) -> MoveStats {
        let f = |v: f32| Fixed::from_f64(v as f64);
        let turn_at_rest = f(turn_at_rest.clamp(0.0, 1.0));
        MoveStats {
            max_speed: f(max_speed),
            forward_accel: f(forward_accel.max(0.01)),
            turn_omega: f(turn_omega),
            turn_alpha: f(turn_alpha.max(0.01)),
            turn_at_rest,
            combat_speed: f(max_speed),
            turn_alpha_at_rest: turn_at_rest,
            ..SMOOTH_DEFAULTS
        }
    }

    /// Whether any smooth-physics field differs from what
    /// [`from_f32`](MoveStats::from_f32) gives. Hashes add those fields only
    /// then, so content without the keys hashes as before.
    pub fn has_smooth_keys(&self) -> bool {
        self.combat_speed != self.max_speed
            || self.turn_alpha_at_rest != self.turn_at_rest
            || self.too_close_to_turn != SMOOTH_DEFAULTS.too_close_to_turn
            || self.path_lead != SMOOTH_DEFAULTS.path_lead
            || self.turn_control_angle != SMOOTH_DEFAULTS.turn_control_angle
            || self.turn_control_squared != SMOOTH_DEFAULTS.turn_control_squared
            || self.forward_control_distance != SMOOTH_DEFAULTS.forward_control_distance
    }

    /// The smooth-physics fields in declaration order, the flag as 0 or 1.
    pub fn smooth_fields(&self) -> [Fixed; 7] {
        [
            self.combat_speed,
            self.turn_alpha_at_rest,
            self.too_close_to_turn,
            self.path_lead,
            self.turn_control_angle,
            if self.turn_control_squared { Fixed::ONE } else { Fixed::ZERO },
            self.forward_control_distance,
        ]
    }

    /// Things that never move (stations, moons).
    pub const STATIC: MoveStats = MoveStats {
        max_speed: Fixed::ZERO,
        forward_accel: Fixed::ONE,
        turn_omega: Fixed::ZERO,
        turn_alpha: Fixed::ONE,
        turn_at_rest: Fixed::ZERO,
        ..SMOOTH_DEFAULTS
    };
}

/// Smooth-physics values for keys a physics ODF leaves out (the defaults
/// of `tooCloseToTurn` and `pathLeadDistance` are the stock comments'
/// "usually"; the control ones are the stock destroyer's). The first seven
/// fields are placeholders every constructor sets.
const SMOOTH_DEFAULTS: MoveStats = MoveStats {
    max_speed: Fixed::ZERO,
    forward_accel: Fixed::ONE,
    turn_omega: Fixed::ZERO,
    turn_alpha: Fixed::ONE,
    turn_at_rest: Fixed::ZERO,
    combat_speed: Fixed::ZERO,
    turn_alpha_at_rest: Fixed::ZERO,
    too_close_to_turn: Fixed::from_int(50),
    path_lead: Fixed::from_int(150),
    turn_control_angle: Fixed::from_int(20),
    turn_control_squared: false,
    forward_control_distance: Fixed::from_int(70),
    warp_speed: Fixed::ZERO,
    too_close_for_warp: Fixed::ZERO,
    heading_close_for_warp: Fixed::ZERO,
    backward_accel: None,
    brake_accel: false,
    control: FlightControl::Smooth,
    borg: None,
    attitude: None,
};

impl Default for MoveStats {
    fn default() -> Self {
        MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2)
    }
}

/// Shield strength. With [`Features::directional_shields`](crate::Features)
/// each of the four facings has `max`; without, there is one pool of `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShieldDef {
    pub max: Fixed,
    /// Regained per tick.
    pub recharge: Fixed,
}

/// Authored repair keys from a unit's resolved ODF. No repair timing or
/// eligibility defaults are inferred here; the simulation decides behavior.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepairDef {
    /// Authored seconds per system hit point, before runtime modifiers, for
    /// engines, weapons, shield generator, life support, sensors.
    /// `None` means absent; `Some(0)` is an authored zero.
    pub system_times: [Option<Fixed>; 5],
    pub repair_facility: Option<bool>,
    pub repair_hardpoint: Option<String>,
    /// Exact signed decimal `repairSide`; malformed or out-of-range values
    /// warn and stay absent. This is metadata, not a native side policy.
    pub repair_side: Option<i32>,
    /// `canShipyardRepair` (FO hooks): `Some(false)` refuses yard repair orders.
    pub can_shipyard_repair: Option<bool>,
    /// `canRepairshipRepair` (FO hooks): `Some(false)` keeps repair ships from beaming this
    /// unit. `None` when absent.
    pub can_repairship_repair: Option<bool>,
    /// `repairRate` of a repair ship (SIM-41): its beam repairs at this many times a yard's
    /// rates (systems and hull; stock 0.25). `None` when absent.
    pub repair_rate: Option<Fixed>,
    /// `repairsShields` (FO/Roots repair ships): the beam also restores shields. `None` when
    /// absent.
    pub repairs_shields: Option<bool>,
    /// Fleet Operations 4 research project which opens this yard to allies.
    pub allied_upgrade: Option<String>,
    /// SIM-45: `recyclesInPlace` (a unit decommissioned where it stands).
    pub recycles_in_place: Option<bool>,
    /// SIM-45: `decommissionFacility` (a yard that takes decommissioned ships), resolved
    /// per profile by the loader (the engine's class defaults included).
    pub decommission_facility: Option<bool>,
    /// SIM-45: a yard's `dilithiumRecyclingFraction` / `metalRecyclingFraction` (else, or when
    /// negative, the race's).
    pub dilithium_recycling: Option<Fixed>,
    pub metal_recycling: Option<Fixed>,
    /// SIM-45 (FO/Roots): `recycleDilithium`, `recycleLatinum`, `recycleMetal`,
    /// `recycleBiomatter` by resource slot, `Some` when any is set (the others 0).
    pub recycle_amounts: Option<[Fixed; 4]>,
    /// SIM-45 (FO/Roots): `recycleTime`, seconds.
    pub recycle_time: Option<Fixed>,
    /// A station with the `recycler` command flag and a positive `recycleExchangeRate`.
    pub recycle_exchange_rate: Option<Fixed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FerengiRole {
    Trader,
    Scavenger,
}

/// The behaviour controller a classic engine attaches to a placed object by its `aiName`
/// (read from the executables, static): it runs the object's orders and its idle routine.
/// `crate::unit` resolves the name per profile; an empty or unknown name gives none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Controller {
    /// The general craft controller.
    Craft,
    /// The starbase controller: the craft controller with its own idle routine.
    Starbase,
    ColonyShip,
    Trader,
    Salvage,
    RepairShip,
    CargoShip,
    Mine,
    Missile,
    /// The Fleet Operations hooks' fighter controller.
    Fighter,
}

/// Where a hardpoint can aim, relative to the unit's heading, without
/// trigonometry: a target is inside when the dot product of its direction
/// with `dir` is at least `min_dot` (the cosine of the half-width).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireArc {
    /// Unit vector in the unit's frame, `(x, z)`, +z ahead.
    pub dir: (Fixed, Fixed),
    pub min_dot: Fixed,
}

/// A weapon mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardpoint {
    pub weapon: DefRef,
    /// Primary model node the shots leave from.
    pub node: String,
    /// `None`: fires all round, or [`Features::fire_arcs`](crate::Features) is off.
    pub arc: Option<FireArc>,
}

/// An articulated weapon on a native unit. Rates and pitch limits are degrees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurretMount {
    pub slot: u8,
    pub node: String,
    pub yaw_rate: Fixed,
    pub pitch_rate: Fixed,
    pub rest_yaw: Fixed,
    pub rest_pitch: Fixed,
    pub yaw_limits: [Fixed; 2],
    pub pitch_limits: [Fixed; 2],
    pub return_to_rest: bool,
}

/// The nodes of its target an Armada I beam ends at, in scaled local space.
#[derive(Debug, Clone, Default)]
pub struct A1BeamHardpoints {
    /// Per system slot, the nodes of `<system>TargetHardpoints` the model has. Armada I's
    /// hull and critical hits aim at the model root: it reads `hullTargetHardpoints` and
    /// `criticalTargetHardpoints` but never uses them (no effect in Armada I; see
    /// [`crate::target_hardpoints`]).
    pub systems: [Vec<sta_core::Vec3>; 5],
}

/// A wormhole gate's (`wormhole_obj`) transit keys (#1481): how it opens and closes and how a
/// craft flies into it. Each `None` where the file has none (or a negative value).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WormholeTransitDef {
    /// `AnimationTime`, seconds from closed to open and back.
    pub animation_time: Option<Fixed>,
    /// `ClosedScale`, `OpenScale`: the model's uniform scale closed and open.
    pub closed_scale: Option<Fixed>,
    pub open_scale: Option<Fixed>,
    /// `SpeedEffectRange`, `MaxSpeedFactor`: where a craft starts to speed up, and the factor
    /// at the centre.
    pub speed_effect_range: Option<Fixed>,
    pub max_speed_factor: Option<Fixed>,
    /// `ScaleEffectRange`, `MaxScaleFactor`: where a craft starts to stretch, and the stretch at
    /// the centre.
    pub scale_effect_range: Option<Fixed>,
    pub max_scale_factor: Option<Fixed>,
    /// `moveBelowCombatArea`: whether the gate hangs below the combat area. The engine's gate
    /// classes set it where the file has none (read from the executable, static).
    pub move_below_combat_area: Option<bool>,
    /// `expireOnClose`: the gate deletes itself once its closing animation ends. Read by the
    /// Armada II family's gate class at creation; Armada I does not read it (read from the
    /// executable, static). A script's `SetWormholeExpireOnClose` sets the same flag.
    pub expire_on_close: bool,
}

/// Where a finished unit leaves its builder (SIM-16), in the builder's own
/// frame (+z ahead, model units times `ScaleSOD`, XZ only). See [`crate::launch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPoint {
    /// Where the new unit appears, `(x, z)`.
    pub offset: (Fixed, Fixed),
    /// Height of a gate aperture, relative to the builder's origin.
    pub height: Fixed,
    /// Unit vector the new unit faces and leaves along, `(x, z)`.
    pub dir: (Fixed, Fixed),
    /// Radius of a circle round the builder's centre that the unit must leave.
    pub clear: Fixed,
    /// The model node (`buildHardpoint`) that gave `offset` and `dir`;
    /// `None`: the stated fallback (builder centre, facing ahead).
    pub node: Option<String>,
}

/// A stock shield collision ellipsoid after model scale and padding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShieldGeometry {
    pub centre: sta_core::Vec3,
    pub axes: sta_core::Vec3,
}

/// What building a thing costs and what it can build.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuildDef {
    /// Cost per resource, indexed by resource id (0 dilithium, 1 latinum,
    /// 2 metal, 3 biomatter; data-driven, so the list may grow).
    pub cost: Vec<Fixed>,
    pub ticks: Tick,
    pub officers: Fixed,
    /// What this unit can build, in button order.
    pub list: Vec<DefRef>,
    /// An authored submenu restricts orders to its resolved children and
    /// ordinary siblings, even if every child failed reference resolution.
    pub has_submenus: bool,
    /// STA64_queueLimit: total station jobs, including the active head.
    /// None selects the profile default; Some(0) disables new admissions.
    pub queue_limit: Option<u32>,
    /// The `buildItem#Availability` / `buildItem#AvailabilityParent` keys per slot, where the
    /// profile reads them (Fo3, Native): one entry per slot `0..build_availability::SLOTS`, empty
    /// slots included, or empty when no slot sets either key. A build-page filter only
    /// ([`crate::build_availability`]).
    pub availability: Vec<crate::build_availability::AvailabilitySlot>,
    /// `buildTime` as read, seconds in single precision, as its bit pattern ([`BuildDef::seconds`]):
    /// the engines multiply this value by the game-setup modifier. `None` for content built in
    /// code, whose time is `ticks`.
    pub seconds_bits: Option<u32>,
    /// Which of its times the game-setup build-time modifier scales ([`crate::build_time`]).
    /// Content built in code scales nothing.
    pub setup_scale: crate::build_time::SetupScale,
}

impl BuildDef {
    /// `buildTime` as read, in seconds.
    pub fn seconds(&self) -> Option<f32> {
        self.seconds_bits.map(f32::from_bits)
    }

    /// The build time in ticks, at least one, in a match whose build-time modifier is `factor`
    /// ([`crate::build_time::modifier`]; `None` where the profile has none): the seconds as read
    /// times the factor, rounded half up, for an item the modifier scales; else `ticks`.
    pub fn ticks_with(&self, factor: Option<f32>) -> Tick {
        self.ticks_for(None, factor)
    }

    /// The build time in ticks, at least one, for a builder whose team takes the computer-player
    /// build-time handicap `ai` (every item) in a match whose build-time modifier is `setup` (the
    /// items it scales): the seconds as read times the handicap (the AI slider times the level's
    /// factor, exact), stored as a single once ([`crate::build_time::extended_product`]), then
    /// times the modifier in single precision, as the Armada II family engines multiply them
    /// (read from the executables, static), rounded half up to ticks. Without either factor,
    /// `ticks`.
    pub fn ticks_for(&self, ai: Option<f64>, setup: Option<f32>) -> Tick {
        let setup = setup.filter(|_| self.setup_scale.build);
        if ai.is_none() && setup.is_none() {
            return self.ticks.max(1);
        }
        let mut seconds = self.seconds().unwrap_or(self.ticks as f32 / sta_core::TICK_HZ as f32).max(0.0);
        if let Some(ai) = ai {
            seconds = crate::build_time::extended_product(ai, seconds);
        }
        let ticks = match setup {
            Some(factor) => crate::build_time::scaled_ticks(seconds, factor),
            None => sta_core::seconds_to_ticks(f64::from(seconds.max(0.0))),
        };
        ticks.max(1)
    }
}

/// A unit voice topic: one slot of the original engine's per-class captain voice, read from the
/// ODF key [`VoiceTopic::key`]. Armada I reads the first 14, Armada II the first 16, the Fleet
/// Operations hooks all 22 ([`VoiceTopic::read_in`]; read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VoiceTopic {
    Select,
    Attack,
    RedAlert,
    YellowAlert,
    GreenAlert,
    Stop,
    Move,
    Repair,
    Transport,
    CloakEngage,
    CloakDisengage,
    /// Read, never said by any engine.
    StandDown,
    Acknowledge,
    /// Read, never said by any engine.
    CancelBuild,
    RepairTargetShip,
    RepairTargetStation,
    SelectEasyCombat,
    SelectCombat,
    SelectHardCombat,
    RepairCombat,
    SelectAfterCombat,
    MoveFleeCombat,
}

impl VoiceTopic {
    pub const ALL: [VoiceTopic; 22] = [
        VoiceTopic::Select,
        VoiceTopic::Attack,
        VoiceTopic::RedAlert,
        VoiceTopic::YellowAlert,
        VoiceTopic::GreenAlert,
        VoiceTopic::Stop,
        VoiceTopic::Move,
        VoiceTopic::Repair,
        VoiceTopic::Transport,
        VoiceTopic::CloakEngage,
        VoiceTopic::CloakDisengage,
        VoiceTopic::StandDown,
        VoiceTopic::Acknowledge,
        VoiceTopic::CancelBuild,
        VoiceTopic::RepairTargetShip,
        VoiceTopic::RepairTargetStation,
        VoiceTopic::SelectEasyCombat,
        VoiceTopic::SelectCombat,
        VoiceTopic::SelectHardCombat,
        VoiceTopic::RepairCombat,
        VoiceTopic::SelectAfterCombat,
        VoiceTopic::MoveFleeCombat,
    ];

    /// The ODF key.
    pub fn key(self) -> &'static str {
        match self {
            VoiceTopic::Select => "eventSelect",
            VoiceTopic::Attack => "eventAttack",
            VoiceTopic::RedAlert => "eventRedAlert",
            VoiceTopic::YellowAlert => "eventYellowAlert",
            VoiceTopic::GreenAlert => "eventGreenAlert",
            VoiceTopic::Stop => "eventStop",
            VoiceTopic::Move => "eventMove",
            VoiceTopic::Repair => "eventRepair",
            VoiceTopic::Transport => "eventTransport",
            VoiceTopic::CloakEngage => "eventCloakEngage",
            VoiceTopic::CloakDisengage => "eventCloakDisengage",
            VoiceTopic::StandDown => "eventStandDown",
            VoiceTopic::Acknowledge => "eventAcknowledge",
            VoiceTopic::CancelBuild => "eventCancelBuild",
            VoiceTopic::RepairTargetShip => "eventRepairTargetShip",
            VoiceTopic::RepairTargetStation => "eventRepairTargetStation",
            VoiceTopic::SelectEasyCombat => "eventSelectEasyCombat",
            VoiceTopic::SelectCombat => "eventSelectCombat",
            VoiceTopic::SelectHardCombat => "eventSelectHardCombat",
            VoiceTopic::RepairCombat => "eventRepairCombat",
            VoiceTopic::SelectAfterCombat => "eventSelectAfterCombat",
            VoiceTopic::MoveFleeCombat => "eventMoveFleeCombat",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    /// A Fleet Operations combat variant's stock topic (`eventSelect` for the select variants,
    /// `eventRepair`, `eventMove`); `None` for a stock topic.
    pub fn base(self) -> Option<VoiceTopic> {
        Some(match self {
            VoiceTopic::SelectEasyCombat | VoiceTopic::SelectCombat | VoiceTopic::SelectHardCombat | VoiceTopic::SelectAfterCombat => VoiceTopic::Select,
            VoiceTopic::RepairCombat => VoiceTopic::Repair,
            VoiceTopic::MoveFleeCombat => VoiceTopic::Move,
            _ => return None,
        })
    }

    /// Whether the profile's engine reads this key: Armada I has no `eventRepairTarget*` and no
    /// combat variants, stock Armada II no combat variants (read from the executable, static).
    pub fn read_in(self, profile: crate::Profile) -> bool {
        use crate::Profile::*;
        match profile {
            Sta1Classic => self.index() <= VoiceTopic::CancelBuild.index(),
            Sta2Classic | Native => self.base().is_none(),
            Fo3 | FleetOps4 | Fo4 => true,
        }
    }
}

/// The event name each [`VoiceTopic`] key gives, exactly as written (event names are looked up
/// case-sensitively). An absent or empty key is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VoiceEvents([Option<String>; 22]);

impl VoiceEvents {
    /// The engine reads an event name into a 40-byte buffer: at most 39 characters count.
    pub const MAX_NAME: usize = 39;

    pub fn get(&self, topic: VoiceTopic) -> Option<&str> {
        self.0[topic.index()].as_deref()
    }

    pub fn set(&mut self, topic: VoiceTopic, name: Option<String>) {
        self.0[topic.index()] = name.map(|n| n.chars().take(Self::MAX_NAME).collect());
    }

    /// Every name set, for preloading and surveys.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter_map(|n| n.as_deref())
    }
}

/// Sound names a unit uses; the client resolves them (CON-10, AUD-02/03).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundRefs {
    /// The unit voice event of each topic.
    pub voice: VoiceEvents,
    pub explode: Option<String>,
    /// `ambientSound`: a looping sound the object carries (every engine).
    pub ambient: Option<String>,
    /// `ambientMinimumFactor` and `ambientMaximumFactor`: the ambient sound's minimum and maximum
    /// distance are `audio.odf`'s `minimumDistance3D` and `maximumDistance3D` times these. `None`:
    /// the engine default 1.0; Armada I reads neither (read from the executables, static).
    pub ambient_factors: [Option<Fixed>; 2],
    /// `constructionVoice` (Fleet Operations hooks only; absent: 0): which fixed advisor lines the
    /// start and end of this item's construction say (the client maps the value).
    pub construction_voice: Option<i64>,
}

/// What a weapon and its ordnance play and say. Client only: not digested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponSounds {
    /// The ordnance's `hitSound`. Playback eligibility depends on class and profile.
    pub hit: Option<String>,
    /// Winning assignment after inheritance, for client audio diagnostics only.
    pub hit_source: Option<sta_odf::KeySource>,
    /// `offSound`: played at the owner when the weapon stops (a cloak's disengage).
    pub off: Option<String>,
    /// `eventFire`: the captain line a separating weapon says when it separates and a fusing weapon when its
    /// ships start to gather (Armada II family).
    pub event_fire: Option<String>,
    /// `eventCancel`: the computer's line when a fusion is called off (Armada II family).
    pub event_cancel: Option<String>,
    /// `speakOnAttack` (Armada II family; default on, never on a self-destruct): off silences the
    /// special-weapon order.
    pub speak_on_attack: bool,
    /// `attackSpeech` (Armada II family; default: not `beneficial`): a special-weapon order says the
    /// attack line when set, the acknowledge line when not.
    pub attack_speech: bool,
    /// The ordnance's `shotInfo` (#2020): the events-table entry a hit triggers at the target, with no race
    /// (every engine; read from the executables, static). `None` when absent or empty.
    pub shot_info: Option<String>,
}

impl Default for WeaponSounds {
    fn default() -> Self {
        Self { hit: None, hit_source: None, off: None, event_fire: None, event_cancel: None, speak_on_attack: true, attack_speech: true, shot_info: None }
    }
}

/// Effect names a unit uses; the client resolves them (RND-09..11).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FxRefs {
    pub explosion: Option<String>,
    /// Damage effects, lightest first.
    pub damage: Vec<String>,
    /// `explosionChunks = 0` (Fleet Operations 4 (Evolution) and Roots, inherited from the parent ODF; absent:
    /// on): no hull pieces when the unit explodes. Read from the hook DLL, static (#1433); the
    /// client applies it under those profiles only.
    pub no_explosion_chunks: bool,
}

/// A thing that can exist in the world: craft, station, yard, resource, moon.
/// One ordered `podHardpoints` slot of an Armada II research station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchSlot {
    pub node: String,
    pub reserved_for: Option<String>,
    pub pose: Option<crate::RepairAttachment>,
}

/// Armada II ship system named by an upgrade pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeSystem { Shields, Engines, Weapons, LifeSupport, Sensors }

/// The declared tier and multiplier of a ship-system upgrade pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemUpgrade {
    pub system: UpgradeSystem,
    pub tier: u32,
    pub multiplier: Fixed,
}

/// One indexed research station chain. The first successor is the tier-3
/// replacement; later successors advance by one tier each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchBuildSlot {
    pub index: usize,
    pub primary: Option<ContentKey>,
    pub successors: Vec<ContentKey>,
}

/// Resolved Armada I starbase officer rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1BaseOfficers {
    pub gain: i32,
    pub maximum_upgrades: u32,
    pub upgrade: Option<ContentKey>,
}

/// One good accepted by an Armada II trading station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeGood {
    pub key: String,
    pub value: Fixed,
}

/// Armada II trading station rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeStationDef {
    /// Resource transfer rate in units per second.
    pub transfer_rate: Fixed,
    /// Profit share as a normalized fraction (15 percent is 0.15).
    pub profit_share: Fixed,
    pub goods: Vec<TradeGood>,
}

/// The latinum cargo rules of an Armada II family freighter (read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatinumFreighter {
    /// `explosionUnitsPerLatinum`: a freighter dying with latinum aboard explodes with its
    /// self-destruct explosion over a radius of its load times this.
    pub explosion_units: Fixed,
    /// `speedFractionCarryingLatinum`: the speed cap at a full latinum hold, as a fraction of the
    /// craft's speed; interpolated by the load fraction.
    pub speed_fraction: Fixed,
    /// Fleet Operations Roots only: `explosionUnitsPerLatinum` holds the engine's marker value, so
    /// an idle freighter of a seat no computer player runs is sent back to mining on every update.
    pub stop_resumes_mining: bool,
}

/// The seeking-mine keys of an Armada II family `minearray` craft (read from the executable,
/// static). A mine array waits at the place it was made, chases the first enemy craft that comes
/// within `detect_range` of the craft's edge, blows up on it with its `selfDestruct` explosion over
/// `destruct_radius`, and goes back home when nothing is in range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MineArray {
    /// `detectRange`: how far past a craft's edge the mine sees it.
    pub detect_range: Fixed,
    /// `acceleration`: the chase acceleration at one unit from the target, falling off with the
    /// distance (`acceleration / distance`).
    pub acceleration: Fixed,
    /// `accelCont`: a constant added to the chase acceleration.
    pub accel_cont: Fixed,
    /// `drag`: taken from the chase acceleration per unit of the mine's speed.
    pub drag: Fixed,
    /// `destructRadius`: the radius of the explosion.
    pub destruct_radius: Fixed,
    /// `returnSpeed`: the speed on the way home.
    pub return_speed: Fixed,
    /// `slowdownDist`: within this distance of home the return speed falls off linearly.
    pub slowdown_dist: Fixed,
}

/// What a Fleet Operations unit costs its owner when it is destroyed (read from the hooks, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DestroyedCost {
    /// Per resource slot; negative: a refund.
    pub resources: [Fixed; crate::resources::SLOTS],
    pub crew: Fixed,
}

/// Resolved neutral replacement on destruction. The threshold is the
/// number of successful outcomes among 2^32 possible uniform draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wreckage {
    pub target: DefRef,
    pub threshold: u64,
}

/// A shockwave's own rule (an explosion ring's): what each frame deals to what it reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfDestructBlast {
    pub damage: Fixed,
    pub radius_factor: Fixed,
    pub rate: Fixed,
    /// The shockwave's `damageVariance`: each frame's damage is `damage` plus this times a
    /// uniform draw in [-1, 1] (read from the executables, static).
    pub variance: Fixed,
    /// The shockwave's own `damageThreshold`, `shieldCrewModifier` and `hullCrewModifier`: each
    /// frame's hit goes through the target's shields, location roll and crew laws as a weapon
    /// hit does, with these keys, not those of the weapon that started the blast (read from the
    /// executables, static; Armada I and the Armada II family alike).
    pub crew_loss: OrdnanceCrewLoss,
    /// The shockwave's rows per target class; `None` when no key has any.
    pub rows: Option<Arc<BlastRows>>,
}

/// A shockwave's rows per target class, looked up as a weapon's are (read from the executables,
/// static: Armada I and the Armada II family alike). A key without rows is empty here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlastRows {
    pub damage: Lookup,
    pub variance: Lookup,
    pub threshold: Lookup,
    pub shield_crew: Lookup,
    pub hull_crew: Lookup,
}

impl SelfDestructBlast {
    /// The damage, its variance and the crew keys against a target of class `odf`: each key's row for
    /// the class, else its plain value. The variance is never below zero.
    pub fn against(&self, odf: &str) -> (Fixed, Fixed, OrdnanceCrewLoss) {
        against(self.damage, self.variance, self.crew_loss, self.rows.as_deref(), odf)
    }
}

fn against(damage: Fixed, variance: Fixed, crew_loss: OrdnanceCrewLoss, rows: Option<&BlastRows>, odf: &str) -> (Fixed, Fixed, OrdnanceCrewLoss) {
    let Some(rows) = rows else { return (damage, variance, crew_loss) };
    let pick = |table: &Lookup, plain: Fixed| table.row(odf).unwrap_or(plain);
    let law = OrdnanceCrewLoss {
        threshold: pick(&rows.threshold, crew_loss.threshold),
        shield: pick(&rows.shield_crew, crew_loss.shield),
        hull: pick(&rows.hull_crew, crew_loss.hull),
    };
    (pick(&rows.damage, damage), pick(&rows.variance, variance).max(Fixed::ZERO), law)
}

/// The damage keys of something that hurts without an ordnance: `damageBase`, `damageVariance`, `damageThreshold`,
/// `shieldCrewModifier` and `hullCrewModifier`, each with its rows per target class.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassDamage {
    pub damage: Fixed,
    /// Never below zero.
    pub variance: Fixed,
    pub crew_loss: OrdnanceCrewLoss,
    /// `None` when no key has any.
    pub rows: Option<Arc<BlastRows>>,
}

impl ClassDamage {
    /// As [`SelfDestructBlast::against`].
    pub fn against(&self, odf: &str) -> (Fixed, Fixed, OrdnanceCrewLoss) {
        against(self.damage, self.variance, self.crew_loss, self.rows.as_deref(), odf)
    }
}

/// Fleet Operations class flags with stock behavior as the default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FleetUnitPolicy {
    pub ignore_interface: bool,
    pub ignored_target: bool,
    pub neutral_appearance: bool,
    pub excluded_from_victory: bool,
    pub keep_research: bool,
    pub lock_queue: bool,
    pub no_footprint: bool,
    pub keep_footprint: bool,
    pub gift_allowed: Option<bool>,
    /// `turnToFire = 0`: the craft does not turn to face its target while it stands and shoots
    /// (the Fleet Operations hooks; default on, inherited; read from the hooks, static).
    pub hold_heading: bool,
    /// `invincible`: the object takes no damage at all: no hull decrease, nothing allocated to
    /// shields, systems or crew; it stays a target. The Fleet Operations hooks copy the class flag
    /// into the engine's per-object invincible state when the object is created; Armada I and
    /// stock Armada II have no ODF reader (read from the executables and hooks, static). Native
    /// keeps it.
    pub invincible: bool,
    /// `priorityBuild`: a queued item of this class goes straight behind the build in progress
    /// (the Fleet Operations hooks; read from the hooks, static). Native keeps it.
    pub priority_build: bool,
}

/// Resolved breeder recipe and producer metadata from the selected module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreederDef {
    pub producer: bool,
    pub mother_radius: Fixed,
    pub consume_radius: Fixed,
    pub seed: Option<DefRef>,
    pub result: Option<DefRef>,
    pub produces: Option<DefRef>,
}

#[derive(Debug, Clone)]
pub struct UnitDef {
    pub breeder: Option<BreederDef>,
    pub ammunition: crate::ammunition::Config,
    pub fleet_policy: FleetUnitPolicy,
    pub overlay_model: Option<String>,
    /// Per mount (index into `hardpoints`) whose `weaponHardpoints#` list names more than one
    /// node, the whole list (every profile), and in the original games per mount without one
    /// an empty list (see `target_hardpoints::weapon_nodes`).
    pub mount_nodes: Vec<(u32, Vec<String>)>,
    pub fighter: Option<FighterDef>,
    /// `clearsFog` (Fleet Operations hooks, any game object; default 1): off, the object's sensors
    /// clear no fog for anyone, and its owner sees it only through another scanner (read from the hooks, static).
    pub clears_fog: bool,
    pub display: DisplayDef,
    pub yard_vanish: u8,
    /// Resolved A2FO mother marker shared by breeders and infestation.
    pub breeder_mother: bool,
    pub yard_research: bool,
    /// `originalClass` (Fleet Operations hooks and Native): the class a double click treats this
    /// craft as, besides its own (ODF stem; read from the hooks, static).
    pub original_class: Option<String>,
    /// `nextrankClass` as the Fleet Operations hooks load it (ODF stem), whatever the rank keys
    /// say: the class a `replacementMode` 4 replacement weapon builds (read from the hooks,
    /// static). The rank-up itself uses [`RankDef::promotion`].
    pub next_rank_class: Option<String>,
    /// Set by [`ContentDb`](crate::ContentDb) when it is built.
    pub key: ContentKey,
    /// ODF name without extension; the definition's name in the database.
    pub odf: String,
    pub class: ClassLabel,
    /// Experience awarded by this class and its Fleet Operations 4 rank.
    pub rank: Option<RankDef>,
    /// The Fleet Operations 4 construction yard's authored module catalogue.
    pub modules: Option<crate::modules::BuildModules>,
    /// Resolved legacy `is_starbase` ODF flag, default false. This is
    /// independent of the simulation's actor kind or producer behavior.
    pub is_starbase: bool,
    /// Armada I officer capacity supplied by a starbase.
    pub a1_base_officers: Option<A1BaseOfficers>,
    /// Armada I officer capacity supplied by an upgrade product.
    pub a1_officer_upgrade_gain: Option<i32>,
    /// Resolved planet rule family, independent of actor kind and colony state.
    /// `None` retains the existing non-planet-metadata path; Native content
    /// opts in explicitly. Filled by the profile-aware ODF loader, or by an author.
    pub planet_role: Option<crate::planet::PlanetRole>,
    /// Effective signed `maxCrewGain` contribution for a Producer planet.
    /// Zero for other roles; this is not a crew stock or population count.
    pub planet_crew_gain: i32,
    /// Effective `crewModifier` of a Background planet (CON-37). `None` for
    /// other roles and where neither the ODF nor a measured profile fallback
    /// (Armada I: 1.2) supplies one. An authored zero is `Some(0)`.
    pub planet_crew_modifier: Option<Fixed>,
    /// Effective `isColonizable` of a Producer planet (CON-37); false for other roles.
    pub planet_colonizable: bool,
    /// Effective `civilianPopulationModifier` of a Producer planet (CON-37);
    /// zero for other roles.
    pub planet_civilian_population_modifier: Fixed,
    /// Population level cap of a Producer planet (SIM-30): the planet ODF's
    /// `maxPopulation` word, 0 unpopulated, 1 sparse, 2 light, 3 medium, 4 heavy
    /// (read from the executable, static). Zero for other roles.
    pub planet_max_population: u8,
    /// Weapon named by the zero-based `cleansingWeaponIndex` of a colony ship.
    pub cleansing_weapon: Option<String>,
    /// Weapon named by the zero-based `weaponIndexForShips` of a freighter (Armada II engine):
    /// a Mine order on an enemy craft attacks it with this weapon.
    pub weapon_for_ships: Option<String>,
    /// `canHaveOrbitalStation` of the resource node a planet names (`resource =`,
    /// e.g. `ResourcePlanet.odf`): an orbital station may be built in its orbit
    /// (SIM-62). False for moons, rocks and everything without the key.
    pub can_have_orbital_station: bool,
    /// SIM-44: the cap file the unit names (`fleetCapFile`), read only where the Dominion War
    /// hook reads it (Fo3, and Native), into a [`CapacityList`](crate::CapacityList) the build
    /// gate applies by the hook's rule (`CapacityList::fleet_cap_allows`; keys at
    /// `odf::fleet_cap_list`). Shared by every unit naming the same file.
    pub fleet_cap: Option<std::sync::Arc<crate::CapacityList>>,
    /// `requiredAlliedRace`, lower-case: a race a confirmed ally (the owner's own team included)
    /// must have. Read by the Dominion War hook only (Fo3, and Native); the other engines have no
    /// reader (read from the executables and hooks, static).
    pub required_allied_race: Option<String>,
    /// `buildableByOwnerRaceOnly`: the product and the owning seat must share a race.
    pub buildable_by_owner_race_only: bool,
    /// Seconds one orbit takes (`orbitTime`) for a station of class `p_mining`,
    /// the class of the orbital mining and processing facilities: `Some` marks a
    /// station that can only be built in a planet's orbit (SIM-62); zero when the
    /// ODF has no `orbitTime`. `None` for every other class.
    pub orbit_time: Option<Fixed>,
    /// Armada I Borg-physics keys from the craft's own physics file (CON-52):
    /// `Some` only under `Sta1Classic` for a craft whose `borgPhysics` is set.
    pub a1_borg: Option<crate::A1Borg>,
    /// Armada I craft-integrator dynamics from this unit's own `physicsFile`.
    /// Present only for mobile units under the effective A1 profile.
    pub a1_combat_dynamics: Option<crate::A1Dynamics>,
    /// Armada I Director’s Cut maneuver points, in the target's local coordinates.
    pub a1_attack_paths: Arc<[Arc<[sta_core::Vec3]>]>,
    /// `miningMultiplier` and `resourcesCanHandle` of a class `p_mining` station
    /// (CON-51). `None` for other classes and for a station with neither key.
    pub station_mining: Option<crate::StationMining>,
    /// Authored `resourcesCanHandle` of an Armada II family freighter; without the key its holds alone decide.
    pub mining_resources: Option<[bool; crate::resources::SLOTS]>,
    /// Trade rules for `trading_station` class units.
    pub trade_station: Option<TradeStationDef>,
    /// Cargo capacity for `cargo_ship` class units.
    pub trade_cargo_capacity: Option<Fixed>,
    /// The stock Armada II neutral trader or scavenger process, from its ODF.
    pub ferengi_role: Option<FerengiRole>,
    /// `combat = 0`: the craft offers no Armada II combat patterns.
    pub attack_modes_off: bool,
    /// The `combat` type bit is off (absent counts as off) in an Armada II family profile: the
    /// can-handle-new-command check refuses attack, anchored attack, transport attack and
    /// search-and-destroy (read from the executable, static; Armada I has no such key). Read by
    /// `sta_sim`'s order admission; the default (false) admits them.
    pub combat_orders_refused: bool,
    /// The behaviour controller `aiName` names under the content's profile (`None`: empty or
    /// unknown). See [`Controller`].
    pub controller: Option<Controller>,
    /// A classic profile and no controller: the engine attaches nothing, so the object carries
    /// out no order, from a player, a computer player or a mission script (read from the
    /// executables, static). STA64's own profile keeps orders for every craft and station. Read
    /// by `sta_sim`'s order admission; the default (false) admits them.
    pub orders_refused: bool,
    /// The income keys of the resource node a planet names (`resource =`): mining
    /// rate, trickle, `isInfinite` and `amt<slot>` (CON-51). `None` when the node
    /// has none. Typed content only: the sim's use of it is SIM-72's.
    pub node_income: Option<crate::NodeIncome>,
    pub race: String,
    pub model: String,
    pub scale: Fixed,
    pub movement: MoveStats,
    /// Under the Armada II engine: whether the craft has a movement control. The engine gives a
    /// craft one only when its physics file reads with a positive `combatSpeed`; with no file, an
    /// unreadable one or `combatSpeed` absent, zero or less it gets none (read from the
    /// executable, static). Read from the value as written, so a positive value below the
    /// simulation's number resolution still counts. `true` outside the Armada II family and
    /// for content built in code.
    pub movement_control: bool,
    /// Maximum hull strength (`maxHealth`).
    pub hull: Fixed,
    /// Resolved shockwave of this unit's Armada II self-destruct explosion.
    pub self_destruct_blast: Option<SelfDestructBlast>,
    /// A2FOWreckage class and chance, independent of fireball effects.
    pub wreckage: Option<Wreckage>,
    pub shields: ShieldDef,
    /// A2FO shield capacities in forward, aft, port and starboard order.
    /// A zero in this template identifies an inactive direction.
    pub shield_facings: Option<[Fixed; 4]>,
    /// Draw this capacity as physical armour, without energy effects.
    pub shields_as_armour: bool,
    /// Starting hull below the maximum, set by code only (no profile reads `curHealth`, a save-file
    /// label, from an ODF); `None` starts at the hull maximum.
    pub initial_hull: Option<Fixed>,
    /// Authored starting shield strength per pool; `None` starts at maximum.
    pub initial_shields: Option<Fixed>,
    /// Starting crew and build cost (`crewCost`), separate from capacity.
    pub crew: Fixed,
    /// `maximumCrew`; absent means the starting crew amount.
    pub maximum_crew: Option<Fixed>,
    /// Authored `facility` flag for station recrewing (SIM-70). An explicit
    /// false is distinct from an absent key; runtime policy resolves absence.
    pub facility: Option<bool>,
    /// Authored `has_crew` flag for station recrewing (SIM-70). An explicit
    /// false is distinct from an absent key; runtime policy resolves absence.
    pub has_crew: Option<bool>,
    /// `maxCrewGain` of a station (SIM-25): what it adds to its team's crew capacity.
    pub crew_gain: Fixed,
    /// The unit's transporter and boarding keys (SIM-46 P0); typed, not read by the sim yet.
    pub transport: TransportDef,
    /// `saneCrewLossMethod` (SIM-39): above 100 crew a shield hit's loss is
    /// in crew points; without it (or at 100 or less) it is a percent of the
    /// unit's current crew.
    pub sane_crew_loss: bool,
    /// Hit points of the unit's systems (SIM-55), in the order engines,
    /// weapons, shield generator, life support, sensors: `enginesHitPoints`,
    /// `weaponsHitPoints`, `shieldGeneratorHitPoints`, `lifeSupportHitPoints`,
    /// `sensorsHitPoints`: whole numbers, 0 for no system. Absent on a ship or station of an
    /// original game: the engine's minimal system ([`crate::unit::ROOT_SYSTEM_HIT_POINTS`]);
    /// absent in STA64's own profile or content built in code: 0.
    pub system_hit_points: [Fixed; 5],
    /// The Armada II family: the ODF gives the shield generator no hit points (zero or less), so
    /// it is never online and the craft never regenerates shields (read from the executables,
    /// static). Content built in code leaves it off.
    pub shield_generator_absent: bool,
    /// The Armada II family: bit `n` set when the ODF gives system `n` (in
    /// [`UnitDef::system_hit_points`] order) no hit points (zero or less after the bonus). The
    /// engine starts such a system offline and never brings it online itself (read from the
    /// executables, static). Content built in code leaves it empty.
    pub systems_absent: u8,
    /// The keys of the engine's crew-casualty model (SIM-39).
    pub casualty: CasualtyDef,
    /// Authored repair metadata only; no profile or runtime policy is implied.
    pub repair: RepairDef,
    /// Raw composed SOD transform of the repair node, when readable.
    pub repair_attachment: Option<crate::repair_geometry::RepairAttachment>,
    pub repair_bounds: Option<crate::repair_geometry::RepairBounds>,
    pub research_slots: Vec<ResearchSlot>,
    pub research_build: Vec<ResearchBuildSlot>,
    /// Station upgrade pods use the station origin instead of an external slot.
    pub research_station_upgrade: bool,
    pub system_upgrade: Option<SystemUpgrade>,
    /// Sensor range, units.
    pub sensor: Fixed,
    pub hardpoints: Vec<Hardpoint>,
    pub turret_mounts: Vec<TurretMount>,
    /// Native weapon origins resolved from the same glTF hierarchy used by the client.
    pub native_muzzles: Vec<crate::native_muzzle::Muzzle>,
    /// Where an Armada II family mine steers on this unit, per hit location, in scaled model
    /// space ([`crate::target_hardpoints::LocationAims`]). `None`: every location aims at the origin.
    pub mine_aim: Option<crate::target_hardpoints::LocationAims>,
    /// The resolved firing nodes of the original games, and the aim nodes an Armada II family
    /// shot's hit location is rolled and aimed with ([`crate::target_hardpoints::HitHardpoints`]).
    /// Empty in Native.
    pub hit_hardpoints: crate::target_hardpoints::HitHardpoints,
    /// Scaled model offsets for stock torpedo launch, by weapon mount index.
    pub torpedo_origins: Vec<(usize, sta_core::Vec3)>,
    pub a1_beam_hardpoints: A1BeamHardpoints,
    /// The model's shield ellipsoid in model space (after `scaleSOD` and `shieldPad`), when a
    /// SOD provides one: Armada I and every Armada II family profile. Stock ordnance hits it
    /// (Armada I and stock Armada II), and Armada II family stations collide by its outline.
    pub shield_geometry: Option<ShieldGeometry>,
    pub build: BuildDef,
    /// Where finished units leave this builder; `None`: not read (the unit
    /// appears at the builder's centre, as before SIM-16).
    pub launch: Option<LaunchPoint>,
    /// The Armada II family: the vertical part of the build node's forward axis (unit length in
    /// three dimensions), which the new unit's exit leg follows; zero elsewhere, or with no node.
    pub launch_rise: Fixed,
    /// The vertical part of the freight dock node's forward axis (unit length in three dimensions;
    /// `dock.dir` is the level part's direction); zero with no node. Only mission scripts read it:
    /// STA64's freighters come in level.
    pub dock_rise: Fixed,
    /// `alwaysRecomputeRallyPoint` of an Armada II family yard: the rally point is worked out
    /// again at every use, so one that was set lasts until the next ship leaves.
    pub always_recompute_rally: bool,
    /// The Armada II family: the height of the model's class sphere centre above its origin, at
    /// `ScaleSOD`, which the default rally point takes; zero elsewhere, or with no model. Set for
    /// builders and freight receivers (trading, mining stations and starbases), the units with a
    /// default rally.
    pub sphere_centre_height: Fixed,
    /// The Armada II family: the engine's class radius the build exit leg, the ahead-of-yard
    /// fallback and the default rally use ([`Self::class_radius`]): the model's class sphere radius
    /// ([`crate::model_sphere`]), in every Armada II-family profile; zero elsewhere, or with no
    /// model, where [`Self::radius`] stands in.
    pub build_radius: Fixed,
    /// `freighterName` of a mining station: the unit (lower-cased ODF name) that
    /// appears free when a construction rig finishes the station; `None`: no key
    /// or the engine's "Unknown" default. Not resolved against the database: a
    /// name that is not a unit spawns nothing.
    pub free_unit: Option<String>,
    /// Where that unit appears: the station's dock node (`dockingHardpoint`,
    /// default `dock`), read from its model like [`launch`](UnitDef::launch).
    /// Only set when `free_unit` is.
    pub dock: Option<LaunchPoint>,
    /// Model node named `gate` on a station with a wormhole-generator weapon.
    pub transwarp_gate: Option<LaunchPoint>,
    /// A sensor array marked `isTranswarpGate` for Armada I mission searches.
    pub is_transwarp_gate: bool,
    /// A wormhole gate's transit keys (#1481); all `None` for any other class.
    pub wormhole_transit: WormholeTransitDef,
    /// Bounding radius of the model times `ScaleSOD`, units (SIM-21); zero:
    /// not read, the unit takes no room.
    pub radius: Fixed,
    /// The original engine's class sphere radius of the model at `ScaleSOD` (the largest radius of
    /// its shield ellipsoid, `shieldPad` included), units ([`crate::model_sphere`]): what the minimap sizes nebula and planet footprints by. Read only
    /// for definitions with a `mapSprite` key; zero otherwise, or when the model has no points.
    /// View only: the sim and the content digest never read it (collision keeps [`Self::radius`]).
    pub sphere_radius: Fixed,
    pub sounds: SoundRefs,
    pub fx: FxRefs,
    /// Special energy pool (`maxSpecialEnergy`); zero: none.
    pub special_energy_max: Fixed,
    /// Special energy regained per second (`specialEnergyRate`).
    pub special_energy_rate: Fixed,
    /// The ODF's `miner` key is set and non-zero. Class `freighter` also mines:
    /// read [`UnitDef::mines`], not this, to ask whether a unit mines.
    pub miner: bool,
    /// The ODF says `miner = 0`: not a miner even if class `freighter` (the Data
    /// Miner of stock Armada II).
    pub miner_off: bool,
    /// Scalar hold size. Zero requests the consumer default only when `holds` is absent.
    pub max_dilithium: Fixed,
    /// Authored hold limits on Armada II freighters, including Fleet Operations' tritanium.
    pub max_latinum: Option<Fixed>,
    pub max_metal: Option<Fixed>,
    /// Armada II Collector hold capacity for extracted biomatter.
    pub max_biomatter: Option<Fixed>,
    /// Armada II family miners: the hold for each slot as the engine reads it, `max<slot>`
    /// (parent's value, root 0). Zero or absent means the freighter cannot carry that resource
    /// (read from the executable, static). Armada I also uses all-zero slots for an empty
    /// `maxScrap` hold. Without slot limits the scalar capacity and its fallback apply.
    pub holds: Option<[Fixed; crate::resources::SLOTS]>,
    /// Units mined per second (`miningRate`); zero: not set.
    pub mining_rate: Fixed,
    /// Units unloaded per second (`dilithiumTransferRate`); zero: not set.
    pub transfer_rate: Fixed,
    /// The transfer interface's per-resource rates. Loaded receiver ODFs
    /// use zero for an absent rate; hand-built definitions can omit the array.
    pub freight_transfer: Option<[Fixed; crate::resources::SLOTS]>,
    /// The Armada II family's transfer rates of crew and officers, `crewTransferRate` and
    /// `officerTransferRate`; zero when absent. No freighter carries either: only mission scripts
    /// read them.
    pub personnel_transfer: [Fixed; 2],
    /// Armada II family mining stations and starbases: `<slot>ConversionRate` per slot; an
    /// unloaded amount of a slot whose rate is above zero is banked as that many times biomatter.
    /// `None` when no slot has a rate.
    pub freight_conversion: Option<[Fixed; crate::resources::SLOTS]>,
    /// Armada II family freighters: the latinum cargo rules.
    pub latinum_freighter: Option<LatinumFreighter>,
    /// Armada II family `minearray` craft: the seeking-mine keys.
    pub mine_array: Option<MineArray>,
    /// Fleet Operations: what the owner pays when the unit is destroyed (`destroyed<slot>Cost`,
    /// `destroyedCrewCost`; negative values refund). `None` when every value is zero.
    pub destroyed_cost: Option<DestroyedCost>,
    /// Resource id a node gives (`resource`, text: latinum 1, metal or
    /// tritanium 2, biomatter 3, anything else 0); `None` when not set.
    pub resource: Option<u8>,
    /// Armada I's `infinite` flag on a resource moon.
    pub a1_infinite_moon: bool,
    /// The class key `scout`: stock Armada I's mark for recording cells in the exploration grid;
    /// in the Armada II family a computer player's scout draw, which also decides whether the
    /// craft takes the red-alert pursuit outside missions (`sta_sim` `alert::a2`).
    pub scout: bool,
    /// Feature switches resolved for this unit (profile defaults, mod
    /// overrides, then the ODF's `Feature_<name>` keys); `None`: the
    /// database-wide set. Read through `ContentDb::unit_features`.
    pub features: Option<Features>,
    /// Owning-unit map-confinement overrides; resolved once through ContentDb.
    pub confinement: crate::ConfinementOverrides,
    /// Path-planner rules of a `nebula_obj` (SIM-23); `None` for every other
    /// class, and for content that predates them.
    pub nebula_pathing: Option<NebulaPathing>,
    /// What a `nebula_obj` does to the craft inside it (SIM-75); `None` for
    /// every other class.
    pub nebula_effects: Option<NebulaEffects>,
    /// Armada I map black-hole gravity and capture parameters.
    pub black_hole: Option<BlackHoleDef>,
    pub special_hazard: Option<crate::stock_special::Hazard>,
    /// Props opt into solidity with `avoidMe = 1`. Craft instead opt out
    /// of mutual separation with zero. Absence selects neither override.
    pub skip_craft_separation: bool,
    /// Explicit solidity flag for props (SIM-21).
    pub avoid_me: bool,
    /// `hidden = 1`: the player never sees or picks it (start helpers).
    pub hidden: bool,
    /// `invalidAsTarget = 1`: automatic target selection skips it.
    pub invalid_as_target: bool,
    /// `attackPower` (SIM-36): how much enemies want to shoot it; automatic
    /// target choice prefers the highest `attackPower / current shields`
    /// (stock), `attackPower / (current hull + current shields)` under the
    /// Fleet Operations hooks. May be zero or negative. `None` when the ODF
    /// has no such key.
    pub attack_power: Option<Fixed>,
    /// `freighterSize` (the Fleet Operations hooks only): how much of a node's computer-player
    /// freighter allowance this freighter takes. `None` when the ODF has no such key.
    pub freighter_size: Option<i64>,
    /// In ticks: `autoExpireTime` (read in the Fleet Operations profiles and Native only) on any
    /// class but a utritium ball, a ball's `lifeTimer`, or (Roots) a latinum object's
    /// `lifeTimer`; the object removes itself that long after it appears (SIM-28).
    pub life: Option<Tick>,
    /// `life` comes from a non-zero `autoExpireTime`: the Fleet Operations hooks count it down for
    /// every craft class and expire the unit at zero, visible or not (read from the hooks, static).
    pub auto_expire: bool,
    /// The resolved ODF, so loaders and tools can reach keys no field reads.
    /// The simulation never reads it (D9): what it needs is a typed field.
    /// Empty for definitions not made from an ODF.
    /// The craft and object keys both stock games read (CON-55). Typed
    /// only: SIM-74 applies them.
    pub stats: UnitStatsDef,
    pub raw: Arc<sta_odf::Odf>,
}

#[derive(Debug, Clone)]
pub struct FighterDef {
    pub carriers: Lookup,
    pub operation_range: Fixed,
}

/// One `buildItem#Provided` grant of a research station (read from the hooks, static): value 1
/// grants the research of the slot's item to the station's owner whoever controls it, value 2 only
/// to a computer-controlled owner; any other value grants nothing (the item is researched as usual).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvidedResearch {
    /// The slot's `buildItem#` (lower-case stem).
    pub item: String,
    /// Value 2: only when the owner is computer-controlled.
    pub ai_only: bool,
}

/// Craft and object stat keys (CON-55), each `None` (a list: empty) when the
/// ODF does not set it. The key names and value types are read from the stock
/// executables, static; nothing here is measured. Not yet applied by the sim.
/// System slots are in [`UnitDef::system_hit_points`] order: engines, weapons,
/// shield generator, life support, sensors.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnitStatsDef {
    /// `intrinsicValue`: the unit's worth to target scoring and the AI.
    pub intrinsic_value: Option<Fixed>,
    /// `hullTargetHardpoints`, as written: an empty name keeps its place.
    pub hull_target_hardpoints: Vec<String>,
    /// `criticalTargetHardpoints`.
    pub critical_target_hardpoints: Vec<String>,
    /// `<system>TargetHardpoints` per system slot.
    pub system_target_hardpoints: [Vec<String>; 5],
    /// `<system>SparkTime` per system slot, seconds.
    pub system_spark_time: [Option<Fixed>; 5],
    /// `shipType` (Armada II), lower case.
    pub ship_type: Option<String>,
    /// `isHero`.
    pub is_hero: Option<bool>,
    /// `possibleCraftNames`, as written: an empty name keeps its row (the companion keys
    /// `possibleCaptainNames`, `possibleCraftRegistry` and `logoFileNames` are read by the same
    /// row). The simulation draws a craft's name over every row, a blank one included.
    pub possible_craft_names: Vec<String>,
    /// `selfDestruct`: the fireball ODF used on destruction, lower case.
    pub self_destruct: Option<String>,
    /// `missileDetonator` (Armada II): an ODF name, lower case.
    pub missile_detonator: Option<String>,
    /// `aiName` names the engine's missile controller, written exactly (the engine's lookup is
    /// case sensitive): an attack order then runs that controller's ram at the
    /// `missileDetonator` weapon's target (read by `sta_sim::orders::missile_detonator`).
    pub missile_controller: bool,
    /// `defaultGreenAlert`.
    pub default_green_alert: Option<bool>,
    /// `alwaysUseSpecialWeapons`.
    pub always_use_special_weapons: Option<bool>,
    /// `defaultSpecialWeaponAutonomy` (Fleet Operations 4 and Roots only): the
    /// special-weapon autonomy a new craft starts with, 0 low to 2 high. `None`
    /// when absent, -1 (no override) or another profile.
    pub default_special_weapon_autonomy: Option<u8>,
    /// `defaultMovementAutonomy` (Fleet Operations 4 and Roots only): as
    /// `default_special_weapon_autonomy`, for the movement autonomy.
    pub default_movement_autonomy: Option<u8>,
    /// `defaultAlertStatus` (Fleet Operations 4 and Roots only): the engine's alert value a new
    /// craft starts at, 0 to 2 (2 green). `None` when absent, -1 (no override) or another profile.
    pub default_alert_status: Option<u8>,
    /// `damagedScan`.
    pub damaged_scan: Option<Fixed>,
    /// `avoidanceClass`.
    pub avoidance_class: Option<i32>,
    /// `collisionRadius`.
    pub collision_radius: Option<Fixed>,
    /// `distanceBelowGrid`: a shared AI build-list identity in the Roots profile when positive.
    pub distance_below_grid: Option<Fixed>,
    /// `moveBelowCombatArea` as written: a flagged class is placed at `y = -distanceBelowGrid` (Armada II
    /// family). Absent, the class default applies ([`UnitDef::moves_below_combat_area`]).
    pub move_below_combat_area: Option<bool>,
    /// `shieldPad`.
    pub shield_pad: Option<Fixed>,
    /// `shieldScale` as written; only Roots reads it ([`UnitDef::shield_contact_scale`]).
    pub shield_scale: Option<Fixed>,
    /// `maxExtraWeapons` (Armada II).
    pub max_extra_weapons: Option<i32>,
    /// `extraWeaponHardpoints`, as written. Only the Fleet Operations profiles use it
    /// ([`crate::target_hardpoints::extra_weapon_nodes`]).
    pub extra_weapon_hardpoints: Vec<String>,
    /// `canAttack`: 0 keeps the class from taking up a fight by itself (read by
    /// `sta_sim::movement::approach`; default 1).
    pub can_attack: Option<bool>,
    /// `canAttackPlanets` (Armada II).
    pub can_attack_planets: Option<bool>,
    /// `canOnlyAttackPlanets` (Armada II).
    pub can_only_attack_planets: Option<bool>,
    /// `recyclesInPlace` (Armada II).
    pub recycles_in_place: Option<bool>,
    /// `addToPlanner` (Armada II craft and stations): 0 keeps the unit out of
    /// the path planner (stock orbital stations). Read by `sta_sim::nav`.
    pub add_to_planner: Option<bool>,
    /// `pushBuildItem0..9`: the final-build queue entries in slot order, as class
    /// stems (gaps and `null` skipped, repeats kept); read by `sta_sim::production`.
    /// Empty where the profile does not read the key (Fleet Operations hooks and Native,
    /// shipyard, starbase and research classes only).
    pub push_build_items: Vec<String>,
    /// `buildItem#Provided` of a research station: the items whose research the station grants
    /// when its construction finishes, in slot order ([`ProvidedResearch`]). Empty where the
    /// profile does not read the key (Fleet Operations hooks and Native, research class only;
    /// read from the hooks, static).
    pub provided_research: Vec<ProvidedResearch>,
    /// `label`: the object label a new object of this class takes when it is made without one
    /// (a script's spawn); a map object's own label wins. Every profile (read from the
    /// executables, static).
    pub label: Option<String>,
    /// `shipIsBuiltByEvolution` (Armada II).
    pub built_by_evolution: Option<bool>,
    /// `shipIsBuiltByShips` (Armada II).
    pub built_by_ships: Option<bool>,
    /// `healthRate` (Armada II).
    pub health_rate: Option<Fixed>,
    /// `percentNebulaWarn` (Armada II).
    pub percent_nebula_warn: Option<Fixed>,
    /// Armada I queue point offset along the dock axis.
    pub docking_buffer: Option<Fixed>,
    /// Armada I docking path turn limit, radians per second.
    pub docking_yaw: Option<Fixed>,
    /// `dockingSpeedFactor` (Armada I).
    pub docking_speed_factor: Option<Fixed>,
    /// `decommissionValue` (Armada I).
    pub decommission_value: Option<i32>,
    /// `aiName`: the name the AI build lists know the unit by, lower case.
    pub ai_name: Option<String>,
    /// Roots only: the officer-cap carrier's `maxExtraWeapons` (whole number, zero when absent),
    /// set when `percentNebulaWarn` is exactly the engine's sentinel. `None` for every other class.
    pub officer_cap_bonus: Option<i64>,
    /// Roots only: the class's `percentNebulaWarn` is exactly zero, so the single-selection builder card keeps
    /// showing the race icon when the class's build queue is full. `false` for every other class.
    pub race_icon_at_full_queue: bool,
    /// Roots only: the class's `percentNebulaWarn` is exactly +0.0, so the engine's entry check refuses its craft
    /// every automatic way through a wormhole gate (path routing, following or guarding through, the gate cursor); a
    /// move ordered onto the gate still takes it in (read from the executable, static). `false` for every other class.
    pub gate_routes_refused: bool,
}

/// What a nebula costs the path planner (SIM-23), from its ODF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NebulaPathing {
    /// `pathing_cost`, on the scale of `RTS_CFG.h`'s `DEFAULT_TERRAIN_VALUE`;
    /// `None`: not set, `NEBULAE_PATHING_COST` applies. STA64's planner reads it only for a
    /// nebula whose class has no known effects, one that blocks (`IMPASSABLE_TERRAIN`), or one
    /// with [`NebulaPathing::cost_authoritative`]; otherwise it costs the nebula by its effects
    /// (`sta_sim::nav`).
    pub cost: Option<i64>,
    /// `pathingCostAuthoritative` (STA64's own key, default 0; the originals ignore it): 1 makes
    /// `pathing_cost` the nebula's route cost as declared, instead of the cost STA64 works out
    /// from its effects (the time it adds, or avoidance for lasting damage).
    pub cost_authoritative: bool,
    /// `addToPathPlanner` (default 1): 0 leaves the nebula out of planning.
    pub planned: bool,
    /// `canWeBuildInHere` (default 0, Armada II family): 1 registers the nebula in the
    /// planners without blocking the station-placement grid.
    pub build_inside: bool,
}

/// What a `nebula_obj` does to the craft inside it (SIM-75), from its ODF.
/// Key names and defaults: read from the executable, static (Armada I and
/// Armada II share them; Armada I has no `craft_max_speed_fraction`). Rates are
/// per second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NebulaEffects {
    /// `disableWeapons`: weapons off inside.
    pub disable_weapons: bool,
    /// `disableShields`: shield generator off inside.
    pub disable_shields: bool,
    /// `disableCrew`: life support off inside.
    pub disable_crew: bool,
    /// `disableSensors`: use damaged scan range inside and briefly after exit.
    pub disable_sensors: bool,
    /// `disableCloak`: no cloak inside.
    pub disable_cloak: bool,
    /// `hideContents`: craft inside are hidden (read, not applied yet).
    pub hide_contents: bool,
    /// `clearEffects`: takes the special-weapon effects off the craft inside, on every tick.
    pub clear_effects: bool,
    /// `damageValue`: damage per second.
    pub damage: Fixed,
    /// `damageVariance` (default 2.0): each tick's damage is `damageValue` plus this times a
    /// uniform draw in [-1, 1] (read from the executables, static).
    pub damage_variance: Fixed,
    /// `damageThreshold` (default 50), `damageCrewModifier` (0.2) and
    /// `damageHullModifier` (0.1): the crew law of that damage, as an
    /// ordnance's `damageThreshold`, `shieldCrewModifier`, `hullCrewModifier`.
    pub crew_loss: OrdnanceCrewLoss,
    /// `regenValue` (whole number): shield points per second.
    pub regen: Fixed,
    /// `repairValue` (whole number): system hit points per second.
    pub repair: Fixed,
    /// `craft_speed_coefficient` (default 0.5): a multiple of the craft's speed.
    /// Applied under the Armada I profile only (interim, not measured); the
    /// Armada II family ignores it (sta_sim `nebula::speed_caps`).
    pub speed_coefficient: Fixed,
    /// `craft_speed_limit`: a speed cap; `None` for a negative value (the
    /// default -1, no cap). Applied under the Armada I profile only; ignored by
    /// the Armada II family.
    pub speed_limit: Option<Fixed>,
    /// `craft_max_speed_fraction`: above 0 it replaces the two keys above: the
    /// speed is capped at this fraction of impulse speed. The only one of the
    /// three that slows a craft in the Armada II family.
    pub max_speed_fraction: Option<Fixed>,
    /// `nebulaType` (default 0; the Armada II family's engine reads it, Armada I selects by
    /// name). See [`NebulaKind`] for what each value does.
    pub kind: i32,
    /// `lifeTimer`: the nebula's own update (the first is 1) in which it is deleted; `None` for 0 or
    /// no key, a permanent nebula. See [`crate::lifecycle::nebula_expiry`].
    pub expiry: Option<Tick>,
}

impl NebulaEffects {
    /// What `nebulaType` makes the nebula do, beyond its other keys.
    pub fn role(&self) -> NebulaKind {
        match self.kind {
            1 | 2 => NebulaKind::Danger,
            3 => NebulaKind::Hiding,
            4 => NebulaKind::Refuge,
            6 => NebulaKind::Blocking,
            _ => NebulaKind::Plain,
        }
    }
}

/// The roles of `nebulaType` values the Armada II family's engine reads (read from the executable,
/// static). Value 5 has no reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NebulaKind {
    /// 0, 5, and every value no code reads.
    Plain,
    /// 1 and 2: a craft entering it hears the computer's warning.
    Danger,
    /// 3: a craft inside loses its timed damage effects.
    Hiding,
    /// 4: a computer scout's refuge when fleeing under attack (`sta_sim` `orders::a2_scout`).
    Refuge,
    /// 6: blocks station placement in the object layer even with `canWeBuildInHere = 1`.
    Blocking,
}

/// The Armada II family engines' `footprintBuffer` for an `is_starbase` class
/// whose ODF chain does not set it; other classes default to 0 (read from the
/// executable, static).
pub const STARBASE_FOOTPRINT_BUFFER: f64 = 100.0;

/// Roots' engine default for an absent `southBuffer`; the other side buffers
/// and every other game default to 0 (read from the executable, static).
pub const ROOTS_SOUTH_BUFFER: f64 = 0.1;

/// The engine default of `downBuffer` and, outside Roots, of `upBuffer`: the vertical margin of a site's
/// object scan on the deep map depth (read from the executable and the Fleet Operations hooks, static).
pub const STOCK_VERTICAL_BUFFER: f64 = 200.0;

/// Roots' engine default for an absent `downBuffer` (read from the executable, static).
pub const ROOTS_DOWN_BUFFER: f64 = 300.0;

/// An attack pattern a Roots class picks with its buffer slots ([`UnitDef::buffer_attack_pattern`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferPattern {
    Circle,
    Cloverleaf,
    FlyBy,
}

/// The Fleet Operations hooks' `freighterSize` when a class chain does not set it (read from the hooks, static).
pub const FO_HOOK_FREIGHTER_SIZE: i64 = 1;

/// The side of the station placement cells when `RTS_CFG.h` does not set `STATION_PLACEMENT_GRID_SIZE` (read
/// from the executable, static; the same in every Armada II family engine).
pub const DEFAULT_STATION_PLACEMENT_GRID_SIZE: f64 = 50.0;

/// The Fleet Operations hooks' `beneficialBuildRadius` when a class chain does not set it (read from the hooks, static).
pub const DEFAULT_BENEFICIAL_BUILD_RADIUS: f64 = 300.0;

/// The objects a station's site is good beside, and what comes of it ([`UnitDef::beneficial_build`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeneficialBuild {
    /// `beneficialBuild`: class names, lower case. A name that is no class counts for nothing.
    pub classes: Vec<String>,
    /// `beneficialBuildRadius`: how near such an object has to stand, its middle to the site's.
    pub radius: Fixed,
    /// `beneficialBuildForce`: a site that is not good is refused. Else the good site only looks different.
    pub force: bool,
    /// `beneficialBuildInvert`: the site is good where no such object is near.
    pub invert: bool,
}

/// The share of a cell the Fleet Operations 4 and Roots hooks add after cutting a `footprintAligned` site down to
/// whole cells, putting it on the cell's centre (read from the hooks, static).
pub const ALIGNED_CELL_OFFSET: f64 = 0.5;

impl UnitDef {
    /// Interface flags enabled by the breeder alias when the inherited ODF omits them.
    pub fn breeder_default_flag(&self, key: &str) -> bool {
        matches!(key, "builder_ship" | "transporter" | "show_movement_autonomy" | "show_sw_autonomy")
            && self.class.0 == "shipyard" && self.raw.class_label().is_some_and(|c| c.eq_ignore_ascii_case("breeder"))
    }

    /// The radius the Armada II family's build exit, fallback node and rally, warp and wormholes
    /// measure by: the engine's class radius ([`Self::build_radius`]) when the content set one,
    /// else the collision radius.
    pub fn class_radius(&self) -> Fixed {
        if self.build_radius > Fixed::ZERO { self.build_radius } else { self.radius }
    }

    /// Fleet Operations field yards use research hardpoints for independently
    /// usable shipyards. Attachment exists even with group selection off.
    pub fn hosts_yards(&self, profile: crate::Profile) -> bool {
        self.class.0 == "research" && !self.research_slots.is_empty()
            && (profile.has_fo_hook() || profile == crate::Profile::Native)
    }

    /// The extension accepts only the effective literal 1. Selection is
    /// local input policy, never a reason to change production or its digest.
    pub fn selects_attached_yards(&self, profile: crate::Profile) -> bool {
        self.hosts_yards(profile) && self.raw.str("selectPodsTogether") == Some("1")
    }

    /// Whether the class is placed below the grid (`moveBelowCombatArea`). Absent, only the black hole
    /// class sets it; moons, wormholes, latinum and every other class do not (read from the executable,
    /// static). `distanceBelowGrid` alone never counts: Roots uses a positive value as an AI tag.
    pub fn moves_below_combat_area(&self) -> bool {
        self.stats.move_below_combat_area.unwrap_or(self.class.0 == "blackhole_obj")
    }

    /// Armada II's directional class margins, in west, south, east, north order:
    /// each widens the model box on its model-local side. Absent keys are 0,
    /// except `southBuffer` under Roots (see [`ROOTS_SOUTH_BUFFER`]).
    pub fn station_placement_margins(&self, profile: crate::Profile) -> [Fixed; 4] {
        ["westBuffer", "southBuffer", "eastBuffer", "northBuffer"].map(|key| {
            let default = if key == "southBuffer" && profile == crate::Profile::Fo4 { ROOTS_SOUTH_BUFFER } else { 0.0 };
            Fixed::from_f64(self.raw.f32(key).filter(|v| v.is_finite()).map_or(default, f64::from))
        })
    }

    /// The margins the object scan adds below and above a site's model box on the deep map depth, in that
    /// order. `downBuffer` defaults to [`STOCK_VERTICAL_BUFFER`] (Roots: [`ROOTS_DOWN_BUFFER`]); `upBuffer`
    /// likewise, except that Roots has no such key: its slot holds `shieldScale`, which is the margin there
    /// (absent 0). A non-finite value counts as absent (read from the executable, static).
    pub fn station_vertical_margins(&self, profile: crate::Profile) -> (Fixed, Fixed) {
        let read = |key: &str, default: f64| Fixed::from_f64(self.raw.f32(key).filter(|v| v.is_finite()).map_or(default, f64::from));
        if profile == crate::Profile::Fo4 {
            (read("downBuffer", ROOTS_DOWN_BUFFER), read("shieldScale", 0.0))
        } else {
            (read("downBuffer", STOCK_VERTICAL_BUFFER), read("upBuffer", STOCK_VERTICAL_BUFFER))
        }
    }

    /// Roots: the factor on the radii of this craft's shield ellipsoid where ordnance meets it, its
    /// `shieldScale` (the Roots engine reads the key into the class slot stock used for `upBuffer`
    /// and scales its ordnance collision test by it when non-zero; read from the executable,
    /// static). `None` in every other game, which has no such key, and for an absent, zero or
    /// negative value (STA64's rule: the engine skips only an exact zero, and a negative value
    /// would turn the shield inside out; no shipped data sets one).
    pub fn shield_contact_scale(&self, profile: crate::Profile) -> Option<Fixed> {
        if profile != crate::Profile::Fo4 {
            return None;
        }
        self.stats.shield_scale.filter(|s| *s > Fixed::ZERO)
    }

    /// Roots: the attack pattern this class's buffer slots choose for a ship with none ordered that a
    /// computer player controls or the neutral side owns. Each of `northBuffer` (circle), `westBuffer`
    /// (cloverleaf) and `eastBuffer` (fly-by) whose raw value is not zero bits (minus zero counts)
    /// overrides the default, in that order, so the later one wins (read from the executable,
    /// static). `None` in every other game, which reads the slots for station placement only.
    pub fn buffer_attack_pattern(&self, profile: crate::Profile) -> Option<BufferPattern> {
        if profile != crate::Profile::Fo4 {
            return None;
        }
        [("eastBuffer", BufferPattern::FlyBy), ("westBuffer", BufferPattern::Cloverleaf), ("northBuffer", BufferPattern::Circle)]
            .into_iter()
            .find(|&(key, _)| self.raw.f32(key).is_some_and(|value| value.to_bits() != 0))
            .map(|(_, pattern)| pattern)
    }

    /// Roots: a class whose `downBuffer` is exactly zero has its shields read as full by the hook's hit effects
    /// (the impact explosion and the shield-hit model), whatever they hold; absent it is the engine's non-zero
    /// default, so stock behaviour (read from the executable and the hook, static). The test is on the raw bits: minus zero
    /// counts as set. No other game reads the key this way.
    pub fn hit_effects_see_full_shields(&self, profile: crate::Profile) -> bool {
        profile == crate::Profile::Fo4 && self.raw.f32("downBuffer").is_some_and(|v| v.to_bits() == 0)
    }

    /// Roots: whether a unit of this class that dies faster than the moving threshold takes the moving
    /// (drifting) death length. Roots' executable tests the class `southBuffer` there: exactly zero
    /// selects the standing length, anything else (minus zero included: the test is on the raw bits) the
    /// moving one; absent, the class keeps Roots' non-zero default, so the moving length (read from the
    /// executable, static). Only the Roots dying phase reads it (`sta_sim::combat::dying`).
    pub fn drifts_when_dying(&self) -> bool {
        self.raw.f32("southBuffer").is_none_or(|v| v.to_bits() != 0)
    }

    /// `footprintAligned`: whether a station built of this class snaps its site to the station placement
    /// grid ([`Self::aligned_site`]). Only the Fleet Operations 4 and Roots hooks read it, on the built
    /// class: `true` or `false`, else a number other than zero; absent, off (read from the hooks, static).
    pub fn footprint_aligned(&self, profile: crate::Profile) -> bool {
        profile.is_fleet_ops4_family()
            && self.raw.str("footprintAligned").is_some_and(|v| {
                let v = v.trim_end_matches(';').trim();
                if v.eq_ignore_ascii_case("true") {
                    true
                } else if v.eq_ignore_ascii_case("false") {
                    false
                } else {
                    self.raw.f32("footprintAligned").is_some_and(|n| n != 0.0)
                }
            })
    }

    /// The build site a `footprintAligned` station of this class takes for the point `(x, z)`, on a placement
    /// grid of `cell` units: each coordinate divided by the cell, truncated toward zero, plus half a cell, times
    /// the cell (world coordinates as the map gives them, the corner at zero). Roots adds the half cell only while
    /// the low byte of the class's `freighterSize` (absent: [`FO_HOOK_FREIGHTER_SIZE`]) is not
    /// zero; a class that sets it to
    /// zero snaps to the cell's corner (read from the hooks, static). `None`: the class does not snap, or the cell
    /// is not positive (STA64's guard; the hooks divide by it).
    pub fn aligned_site(&self, profile: crate::Profile, cell: Fixed, x: Fixed, z: Fixed) -> Option<(Fixed, Fixed)> {
        if !self.footprint_aligned(profile) || cell <= Fixed::ZERO {
            return None;
        }
        let half = profile != crate::Profile::Fo4 || self.freighter_size.unwrap_or(FO_HOOK_FREIGHTER_SIZE) & 0xff != 0;
        let offset = if half { Fixed::from_f64(ALIGNED_CELL_OFFSET) } else { Fixed::ZERO };
        let snap = |v: Fixed| {
            let cells = (v / cell).to_bits() / Fixed::ONE.to_bits();
            (Fixed::from_bits(cells * Fixed::ONE.to_bits()) + offset) * cell
        };
        Some((snap(x), snap(z)))
    }

    /// The class's `beneficialBuild` keys, or `None` without a named class. Every Fleet Operations hook reads them
    /// (inherited), but only the Fleet Operations 4 and Roots ones `beneficialBuildInvert`; no other game has them (read
    /// from the hooks, static).
    pub fn beneficial_build(&self, profile: crate::Profile) -> Option<BeneficialBuild> {
        let reads_invert = match profile {
            crate::Profile::Sta1Classic | crate::Profile::Sta2Classic | crate::Profile::Native => return None,
            crate::Profile::Fo3 => false,
            crate::Profile::FleetOps4 | crate::Profile::Fo4 => true,
        };
        let classes: Vec<String> = self.raw.str("beneficialBuild")?
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '"'))
            .filter(|name| !name.is_empty())
            .map(|name| name.to_ascii_lowercase())
            .map(|name| name.strip_suffix(".odf").map(str::to_owned).unwrap_or(name))
            .collect();
        if classes.is_empty() {
            return None;
        }
        let flag = |key: &str| self.raw.bool(key) == Some(true);
        Some(BeneficialBuild {
            classes,
            radius: Fixed::from_f64(self.raw.f32("beneficialBuildRadius").filter(|v| v.is_finite()).map_or(DEFAULT_BENEFICIAL_BUILD_RADIUS, f64::from)),
            force: flag("beneficialBuildForce"),
            invert: reads_invert && flag("beneficialBuildInvert"),
        })
    }

    /// `footprintBuffer`: the clearance a station keeps from the map edge and
    /// from other stations' clearance. It does not widen the test against
    /// other objects. Absent, it is [`STARBASE_FOOTPRINT_BUFFER`] for an
    /// `is_starbase` class and 0 otherwise.
    pub fn footprint_buffer(&self) -> Fixed {
        let default = if self.is_starbase { STARBASE_FOOTPRINT_BUFFER } else { 0.0 };
        Fixed::from_f64(self.raw.f32("footprintBuffer").filter(|v| v.is_finite()).map_or(default, f64::from))
    }

    /// Whether a stopped object of this class displaces another craft's move goal
    /// (`avoidanceClass`, Armada II family): only zero opts out. Absent, the class default
    /// applies, non-zero for craft, stations and planets, the only classes the rule reads
    /// (read from the executable, static).
    pub fn displaces_goals(&self) -> bool {
        self.stats.avoidance_class.is_none_or(|v| v != 0)
    }

    /// Armada II's yard model animates on dock/undock unless the ODF opts out.
    pub fn animates_repair(&self, profile: crate::Profile) -> bool {
        profile.is_armada2() && self.is_repair_facility(profile) && !self.receives_freight()
            && self.raw.bool("repairAnimation") != Some(false)
    }

    /// Whether a shipyard's model follows its building (`buildAnimation`, class `shipyard`, every game; default off;
    /// read from the executables, static). The value is read as a number, any non-zero value on. In the original games a
    /// starbase reads it too: its class is built on the shipyard's (read from the executables, static).
    pub fn animates_builds(&self, profile: crate::Profile) -> bool {
        (self.class.0 == "shipyard" || (profile.is_original_game() && self.class.0 == "starbase"))
            && self.raw.i64("buildAnimation").map(|v| v != 0).or_else(|| self.raw.bool("buildAnimation")).unwrap_or(false)
    }

    /// Legacy ShipyardClass enables repairs by default, and so does the Fleet Operations
    /// `buildyard`, which the hooks build on it (read from the hooks, static). An authored
    /// flag overrides that default, including on other station classes.
    pub fn is_repair_facility(&self, profile: crate::Profile) -> bool {
        self.repair.repair_facility.unwrap_or(profile.is_original_game()
            && (self.class.0 == "shipyard" || self.class.0 == "buildyard" && profile.has_fo_hook()))
    }

    /// Armada II creates a freighter transfer interface for these classes.
    pub fn receives_freight(&self) -> bool {
        matches!(self.class.0.as_str(), "starbase" | "mining" | "trading_station")
    }

    /// Armada I reads the transfer interface on mining stations alone (executable, static).
    pub fn receives_freight_in(&self, profile: crate::Profile) -> bool {
        if profile == crate::Profile::Sta1Classic { self.class.0 == "mining" } else { self.receives_freight() }
    }

    /// Armada II mobile producers such as Mother are authored as ships
    /// with movement physics and no fixed-facility flag (read from ODFs).
    pub fn allows_station_motion(&self) -> bool {
        matches!(self.class.0.as_str(), "starbase" | "shipyard" | "buildyard" | "research" | "mining" | "sensor" | "trading_station")
            && self.movement.max_speed > Fixed::ZERO
            && !self.is_starbase
            && self.raw.bool("ship") == Some(true)
    }

    /// Wormhole opening duration. Armada II reads AnimationTime in seconds.
    pub fn wormhole_open_ticks(&self) -> u64 {
        let seconds = self.raw.f32("AnimationTime").filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(2.0);
        ((f64::from(seconds) * f64::from(sta_core::TICK_HZ)).round() as u64).max(1)
    }

    /// Whether the class is built on the engine's producer class (shipyard, starbase and the
    /// like). Read from the executable, static.
    pub fn is_producer_class(&self) -> bool {
        matches!(self.class.0.as_str(),
            "shipyard" | "starbase" | "buildyard" | "constructionrig" | "evolver" | "mining" | "research" | "planet" | "producer")
    }

    /// Roots (`Fo4`): the patched engine forces the `shipClass` of every producer class (those
    /// built on the engine's producer class) whose ODF names a `buildHardpoint` to the repair
    /// word, and the Roots hook's selection asks that word, not the station flag. Such a yard
    /// or starbase selects like a ship and the Admiral's Log lists it as one (read from the
    /// executable and hook, static). The other engines keep the station flag.
    pub fn roots_yard_as_ship(&self, profile: crate::Profile) -> bool {
        profile == crate::Profile::Fo4
            && self.is_producer_class()
            && self.raw.str("buildHardpoint").is_some_and(|node| !node.trim().is_empty())
    }

    /// Armada II's embryo producer, consumed when its product finishes.
    pub fn is_evolver(&self) -> bool {
        self.class.0 == "evolver"
    }

    /// Whether the unit mines. The `miner` key decides when the ODF has one
    /// (stock `freight.odf` says `miner = 1`; the Data Miner, `fdata.odf`, is
    /// class `freighter` and says `miner = 0`); without it a `freighter` mines.
    pub fn mines(&self) -> bool {
        !self.miner_off && (self.miner || self.class.0 == "freighter")
    }

    /// Whether this miner can collect resource `slot`: its `resourcesCanHandle` names it (where
    /// read) and, where slot limits apply, its hold for that slot is above zero.
    pub fn can_mine_resource(&self, slot: usize) -> bool {
        self.mines() && self.mining_resources.is_none_or(|mask| {
            mask.get(slot).copied().unwrap_or(false)
        }) && self.holds.is_none_or(|holds| holds.get(slot).is_some_and(|h| *h > Fixed::ZERO))
    }

    /// Whether this miner can collect any resource the node `node` gives
    /// ([`crate::resources::node_slots`]).
    pub fn can_mine_node(&self, node: &UnitDef) -> bool {
        let offered = crate::resources::node_slots(node);
        (0..crate::resources::SLOTS).any(|slot| offered[slot] && self.can_mine_resource(slot))
    }

    /// [`avoid_me`](UnitDef::avoid_me) (the field).
    pub fn avoid_me(&self) -> bool {
        self.avoid_me
    }

    /// A definition with everything zero or empty, to fill field by field.
    pub fn new(odf: &str, class: &str) -> UnitDef {
        let mut raw = sta_odf::Odf::default();
        raw.name = odf.to_owned();
        UnitDef {
            ammunition: crate::ammunition::Config::default(),
            fighter: None,
            clears_fog: true,
            display: DisplayDef::default(),
            yard_vanish: 0,
            breeder: None,
            breeder_mother: false,
            yard_research: false,
            original_class: None,
            next_rank_class: None,
            fleet_policy: FleetUnitPolicy::default(),
            overlay_model: None,
            mount_nodes: Vec::new(),
            key: ContentKey::NONE,
            odf: odf.to_owned(),
            class: ClassLabel::new(class),
            rank: None,
            modules: None,
            is_starbase: false,
            a1_base_officers: None,
            a1_officer_upgrade_gain: None,
            planet_role: None,
            planet_crew_gain: 0,
            planet_crew_modifier: None,
            planet_colonizable: false,
            cleansing_weapon: None,
            weapon_for_ships: None,
            planet_civilian_population_modifier: Fixed::ZERO,
            planet_max_population: 0,
            can_have_orbital_station: false,
            fleet_cap: None,
            required_allied_race: None,
            buildable_by_owner_race_only: false,
            orbit_time: None,
            a1_borg: None,
            a1_combat_dynamics: None,
            a1_attack_paths: Arc::default(),
            station_mining: None,
            mining_resources: None,
            trade_station: None,
            trade_cargo_capacity: None,
            ferengi_role: None,
            attack_modes_off: false,
            combat_orders_refused: false,
            controller: None,
            orders_refused: false,
            node_income: None,
            race: String::new(),
            model: String::new(),
            scale: Fixed::ONE,
            movement: MoveStats::STATIC,
            movement_control: true,
            hull: Fixed::ZERO,
            self_destruct_blast: None,
            wreckage: None,
            shields: ShieldDef::default(),
            shield_facings: None,
            shields_as_armour: false,
            initial_hull: None,
            initial_shields: None,
            crew: Fixed::ZERO,
            maximum_crew: None,
            facility: None,
            has_crew: None,
            crew_gain: Fixed::ZERO,
            transport: TransportDef::default(),
            sane_crew_loss: false,
            system_hit_points: [Fixed::ZERO; 5],
            shield_generator_absent: false,
            systems_absent: 0,
            casualty: CasualtyDef::default(),
            repair: RepairDef::default(),
            repair_attachment: None,
            repair_bounds: None,
            research_slots: Vec::new(),
            research_build: Vec::new(),
            research_station_upgrade: false,
            system_upgrade: None,
            sensor: Fixed::ZERO,
            hardpoints: Vec::new(),
            turret_mounts: Vec::new(),
            native_muzzles: Vec::new(),
            mine_aim: None,
            hit_hardpoints: Default::default(),
            torpedo_origins: Vec::new(),
            a1_beam_hardpoints: A1BeamHardpoints::default(),
            shield_geometry: None,
            build: BuildDef::default(),
            launch: None,
            launch_rise: Fixed::ZERO,
            dock_rise: Fixed::ZERO,
            always_recompute_rally: false,
            sphere_centre_height: Fixed::ZERO,
            build_radius: Fixed::ZERO,
            free_unit: None,
            dock: None,
            transwarp_gate: None,
            is_transwarp_gate: false,
            wormhole_transit: WormholeTransitDef::default(),
            radius: Fixed::ZERO,
            sphere_radius: Fixed::ZERO,
            sounds: SoundRefs::default(),
            fx: FxRefs::default(),
            special_energy_max: Fixed::ZERO,
            special_energy_rate: Fixed::ZERO,
            miner: false,
            miner_off: false,
            max_dilithium: Fixed::ZERO,
            max_latinum: None,
            max_metal: None,
            max_biomatter: None,
            holds: None,
            mining_rate: Fixed::ZERO,
            transfer_rate: Fixed::ZERO,
            freight_transfer: None,
            personnel_transfer: [Fixed::ZERO; 2],
            freight_conversion: None,
            latinum_freighter: None,
            mine_array: None,
            destroyed_cost: None,
            resource: None,
            a1_infinite_moon: false,
            scout: false,
            features: None,
            confinement: crate::ConfinementOverrides::default(),
            nebula_pathing: None,
            nebula_effects: None,
            black_hole: None,
            special_hazard: None,
            skip_craft_separation: false,
            avoid_me: false,
            hidden: false,
            invalid_as_target: false,
            attack_power: None,
            freighter_size: None,
            life: None,
            auto_expire: false,
            stats: UnitStatsDef::default(),
            raw: Arc::new(raw),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlackHoleDef {
    pub radius: Fixed,
    pub event_radius: Fixed,
    pub force: Fixed,
}

/// How a weapon delivers damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WeaponKind {
    /// Hits on firing, drawn for `duration` (phasers, disruptor beams).
    Beam,
    /// Flies at `shot_speed` and hits on arrival (torpedoes, pulses).
    Projectile,
    /// Shoots down projectiles in numbered cycles
    /// ([`Features::point_defense_cycles`](crate::Features)).
    PointDefence,
}

/// Armada I special payload decoded from the launch and ordnance ODFs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum A1SpecialKind {
    Mines, ChainPulsar, EngineOverload, Reflector, DetectCloak,
    Gemini, ShieldDisruptor, EngineeringTeam, PointDefense, Stasis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1SpecialDef {
    pub kind: A1SpecialKind,
    pub duration_ticks: u32,
    pub flight_ticks: u32,
    pub radius: Fixed,
    pub limit: u32,
    pub bonus_damage: Fixed,
    pub reflect_missile: bool,
    pub reflect_beam: bool,
    /// Armada II reflection probability and return-to-shooter probability.
    pub reflect_chance: Option<(Fixed, Fixed)>,
    pub hit_condition: u32,
    pub shields_returned: Fixed,
    pub detect_class: u32,
}

/// Armada II special targeting as selected by the launcher ODF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum A2Target {
    Immediate,
    Entity,
    Point,
}

/// Stock special effects shared by the Armada I and II order paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A2Effect {
    Myotron,
    SensorJammer,
    ContainmentBreach,
    Polaron,
    RestoreShields(Fixed),
    RestoreEnergy(Fixed),
    Remodulate,
    PsychonicBlast(Fixed),
    MicroDrain { system: u32, per_second: Fixed },
    SelfDestruct(Fixed),
    Commando(Fixed),
    Regeneration(Fixed),
    Plasma,
    PlasmaOverload { mount: u32, delay: Tick },
    Damage,
    HoldingBeam { delay: sta_core::Tick, interval: sta_core::Tick, party: Fixed },
    /// The borg bore: crew taken per second (`specialValue`) while the beam is no longer than
    /// `attackRange`, start to end; a longer beam is destroyed. Every game (read from the
    /// executables, static). Absent, the root class's value is zero (inferred: the prototype
    /// class sets no default), so the beam ends at once.
    AutoAssimilator { rate: Fixed, attack_range: Fixed },
    ShieldProjector(Fixed),
    ShieldInversion(Fixed),
    TranswarpGate,
    /// The transwarp drive. `initial` is its ordnance's `initialDistance` (Armada II family; absent, a literal
    /// default that leaves the caster in place; read from the executables, static): at launch the drive is placed that far ahead of the caster's nose
    /// and the caster is ordered to fly there until the jump. Armada I and Native keep none.
    TranswarpDrive { initial: Fixed },
    GalaxySeparate,
    /// A fusing weapon (Armada II family; the class is in no Armada I engine): the ships of
    /// [`FederationWeaponDef::Fuse`] gather in a formation `initial` wide for at most `gather`, close in to
    /// `final_distance` and become one ship. `saucer` picks the formation: the pair's, else the cube's.
    /// `metal` is paid at the start and given back when it is called off.
    Fuse { initial: Fixed, final_distance: Fixed, gather: Tick, saucer: bool, metal: Fixed },
    HoloGenerator,
    TractorBeam(Fixed),
    DeathChant { fire: Fixed, repair: Fixed, damage: Fixed, speed: Fixed },
    Stock(crate::stock_special::StockSpecial),
    FleetOps(FleetSpecial),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FleetSpecial {
    pub kind: FleetSpecialKind,
    pub cost: [Fixed; 4],
    pub crew_cost: Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FleetSpecialKind {
    Sleeper { award_xp: bool },
    Sabotage { probability: Fixed, award_xp: bool },
    Ram { probability: Fixed },
    Detector { radius: Fixed, shrink: Fixed, color: [Fixed; 3] },
    Repair,
    CloakControl(FleetCloak),
    TerrainArtillery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FleetCloak {
    pub initial: bool,
    pub phase: bool,
    pub disable_shields: bool,
    pub shield_delay: Tick,
    pub disable_weapons: bool,
    pub drain: Fixed,
}

impl A2Effect {
    pub fn is_ram(self) -> bool {
        matches!(self, Self::FleetOps(FleetSpecial { kind: FleetSpecialKind::Ram { .. }, .. }))
    }

    pub fn sustained_beam(self) -> bool {
        matches!(self, Self::HoldingBeam { .. } | Self::AutoAssimilator { .. } | Self::ShieldProjector(_) | Self::ShieldInversion(_) | Self::TractorBeam(_)
            | Self::Stock(crate::stock_special::StockSpecial::Beam { .. }))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A2SpecialDef {
    pub target: A2Target,
    pub effect: A2Effect,
    pub duration: sta_core::Tick,
    pub flight: sta_core::Tick,
    pub max_targets: u32,
    pub hit_condition: u32,
    pub projectile: bool,
}

impl A1SpecialDef {
    pub fn new(kind: A1SpecialKind) -> Self {
        Self {
            kind, duration_ticks: 0, flight_ticks: 0, radius: Fixed::ZERO, limit: 0,
            bonus_damage: Fixed::ZERO, reflect_missile: false, reflect_beam: false, reflect_chance: None,
            hit_condition: 0, shields_returned: Fixed::ZERO, detect_class: 0,
        }
    }
}

/// ODF references used by the legacy gate and fusing weapons.
#[derive(Debug, Clone, PartialEq)]
pub enum FederationWeaponDef {
    /// A paired gate to `portal`. `drain` is the special energy a second the open gate costs; it
    /// closes when the pool cannot pay it (zero: no running cost).
    Gate { portal: String, drain: Fixed },
    OmegaTractor,
    /// The ship a fusing weapon builds and the ships it takes.
    Fuse { combined: String, rows: Vec<MultiShipRow> },
}

/// One `multiReqClass#` of a multi-ship weapon: at least `min` and at most `max` ships of `class`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiShipRow {
    pub class: String,
    pub min: usize,
    pub max: usize,
}

/// The row whose ship a group is made around: the first with the smallest minimum, of those that need a ship (Armada II
/// family; read from the executable, static).
pub fn first_row(rows: &[MultiShipRow]) -> Option<usize> {
    (0..rows.len()).filter(|&i| rows[i].min > 0).min_by_key(|&i| rows[i].min)
}

/// What a weapon class says about its icon in the single-unit display's effect bar, all three keys read by the three
/// Fleet Operations hooks only (read from the hooks, static). Every field is stored inverted or off so that
/// `Default` is the keys' own defaults: `showEffectIcon` true, `hasNegativeEffectOnOwner` false, `showAsEffectIcon`
/// false.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EffectIconDef {
    /// `showEffectIcon = 0`: an effect this weapon casts gets no icon.
    pub hidden: bool,
    /// `hasNegativeEffectOnOwner`: the weapon's icon is a negative (red) one, sorted after the positive ones.
    pub negative: bool,
    /// `showAsEffectIcon`: a unit that mounts the weapon shows its icon permanently.
    pub shown_as_effect: bool,
}

impl EffectIconDef {
    /// Whether any key differs from its default.
    pub fn is_set(self) -> bool {
        self != Self::default()
    }
}

/// What a class says about how the client shows its objects (read from the Fleet Operations hooks, static; no other
/// engine has these keys). `Default` is a class without any of them. The simulation reads none of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisplayDef {
    /// `selectHighlight`: the local player's own objects light up while selected or under the pointer. All three hooks;
    /// Fleet Operations 4 and Roots take the parent class's value and 3.x does not, which reads the same here, as
    /// there is no parent class apart from `#include`.
    pub select_highlight: bool,
    /// `renderIgnoreCameraDistance` (Fleet Operations 4 and Roots): the object culling distance does not apply.
    pub any_distance: bool,
    /// The tooltip of the systems picture of the single selection.
    pub systems_tip: SystemsTip,
    /// `avatarBoxIcon` with its `avatarBoxTooltip` (all three hooks, craft and stations only).
    pub avatar: Option<AvatarDef>,
}

/// What the tooltip of the single selection's systems picture says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SystemsTip {
    /// The craft's own name and the class details, as on the stock wireframe (Armada I and stock Armada II have no
    /// systems picture).
    #[default]
    Stock,
    /// The class's `unitName`, the same text at both delays (all three hooks).
    Class,
    /// `hullTooltip` in its place (Fleet Operations 4 and Roots): a string table key, or the text itself.
    Text(String),
}

/// A class's picture in the Fleet Operations avatar box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvatarDef {
    /// The sprite's name.
    pub icon: String,
    /// A string table key, or the text itself.
    pub tooltip: Option<String>,
}

/// A cannon that banks shots (`saveFire`; read from the executables, static). While the target it was last fired at
/// exists, in reach or not, its reload timer runs on below zero, by up to `shots` shot delays, and each shot puts one
/// delay back. A shot also waits `interval` after the one before. Once that target is gone and there is no other, it
/// reloads as any weapon does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShotBank {
    /// `maxShots` (absent 1).
    pub shots: u32,
    /// `minimumShotInterval` in ticks (absent half a second).
    pub interval: u64,
}

impl ShotBank {
    /// The interval of an absent `minimumShotInterval`, in seconds.
    pub const DEFAULT_INTERVAL: f64 = 0.5;

    /// How many ticks below zero the reload timer of a weapon reloading in `refire` ticks may run. With
    /// `whole_seconds` the delay is cut to whole seconds first, so one below a second banks nothing.
    pub fn cap(self, refire: u64, whole_seconds: bool) -> u64 {
        let second = u64::from(sta_core::TICK_HZ);
        let delay = if whole_seconds { refire / second * second } else { refire };
        u64::from(self.shots).saturating_mul(delay)
    }
}

/// Authored Fleet Operations overrides. Disabled flags preserve stock behavior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FleetWeaponPolicy {
    pub override_subsystem: bool,
    pub override_cease_fire: bool,
    pub suppress_retaliation: bool,
    pub terrain_only: bool,
    pub shift_hardpoint: bool,
    pub single_selection: bool,
    /// `showOnlyIfHasTech` (the 3.x hook only): the special's button is hidden, not greyed, while its technology is
    /// unavailable to the team (read from the hooks, static; Evolution and Roots have no reader).
    pub hide_without_tech: bool,
    /// `showRange`: the interface draws the weapon's reach while its button or picture is pointed at.
    pub display_range: bool,
    /// `visibleRange`: the radius drawn for `showRange`, as written, zero and below included; `None`: the weapon's
    /// own `range` (read from the hooks, static).
    pub visible_range: Option<Fixed>,
}

#[derive(Debug, Clone)]
pub struct GroundOrdnance {
    pub explosion: String,
    pub radius: Fixed,
    pub blast: Option<SelfDestructBlast>,
    /// Maximum time for a stock artillery shot to reach its aim.
    pub life: Tick,
}

/// How the after-match log says a craft came about, in the order of the engine's own list; the first
/// changes of class also say how the craft before it went (Armada II family; read from the
/// executables, static).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LogOrigin {
    #[default]
    Built,
    Evolved,
    /// Joined from other craft.
    Fused,
    /// Split off another craft.
    Separated,
    /// Taken from another side.
    Taken,
    Assimilated,
}

impl LogOrigin {
    /// A `replacementCreationType` value. The hooks store any integer unchecked (read from the hooks,
    /// static); one outside the engine's list counts as built here (STA64's own rule).
    pub fn from_key(value: i64) -> Self {
        match value {
            1 => Self::Evolved,
            2 => Self::Fused,
            3 => Self::Separated,
            4 => Self::Taken,
            5 => Self::Assimilated,
            _ => Self::Built,
        }
    }
}

/// A weapon.
#[derive(Debug, Clone)]
pub struct WeaponDef {
    pub ammunition_cost: crate::ammunition::Amounts,
    pub resupply_filter: Option<crate::ammunition::TargetFilter>,
    pub custom_arc: Option<crate::fire_arcs::CustomArc>,
    pub damage_controls: Option<Box<WeaponDamageControls>>,
    pub fleet_policy: FleetWeaponPolicy,
    pub ground_ordnance: Option<GroundOrdnance>,
    /// `replacementRegisterAsNew = 0`: the first craft it makes goes on under its old ship's entry
    /// in the after-match log.
    pub replacement_keeps_log: bool,
    /// `replacementCreationType`: what the log says of a craft with an entry of its own.
    pub replacement_log_creation: LogOrigin,
    pub hull_impact: Option<String>,
    pub shield_impact: Option<String>,
    /// Set by [`ContentDb`](crate::ContentDb) when it is built.
    pub key: ContentKey,
    pub odf: String,
    /// The class of the ordnance, or the weapon's own without one.
    pub class: ClassLabel,
    /// The weapon's own class (its launcher's `classLabel`), whatever it fires.
    pub launcher: ClassLabel,
    pub kind: WeaponKind,
    pub range: Fixed,
    /// Damage per hit.
    pub damage: Fixed,
    /// Ticks between shots.
    pub refire: Tick,
    /// Units per second; zero for beams.
    pub shot_speed: Fixed,
    /// Ticks a beam is drawn; zero for projectiles.
    pub duration: Tick,
    pub fire_sound: Option<String>,
    /// Ordnance or beam effect name (resolved client-side).
    pub fx: Option<String>,
    /// A model beam's drawn size (`weapon::MODEL_BEAM_CLASSES`): ordnance `radiusScale` and `lengthScale`, or the
    /// class defaults; the client scales the `shotGeometry` model by `(radius, radius, length / lengthScale)`.
    /// `None` for every other weapon. Render only: not digested.
    pub shot_scale: Option<ShotScale>,
    /// What the stock look draws the shot from (ordnance look keys). Render only: not digested.
    pub look: ShotLook,
    /// Specials: ticks to engage or disengage (`effectTimer`).
    pub effect_ticks: Tick,
    /// Specials: energy drained per second while active (`energyDrainRate`).
    pub energy_drain: Fixed,
    /// Special energy to trigger the weapon (`specialEnergyCost`).
    pub energy_cost: Fixed,
    /// Special energy a regular shot needs and takes, once per volley: the ordnance's `specialEnergyCost` (zero when
    /// absent). A negative one gives energy. Which games charge it is `sta_sim`'s rule.
    pub shot_energy: Fixed,
    /// The special energy the Evolution and Roots hooks measure a special-weapon button's recharge fill against:
    /// the weapon's own `specialEnergyCost` (zero when absent; the engine's weapon default) plus its ordnance's
    /// `specialEnergyCost` when it has an ordnance (read from the Roots hook and the executable, static).
    /// Presentation only: not digested.
    pub recharge_need: Fixed,
    /// Armada I class parameters, also used by matching stock Armada II weapons.
    pub a1_special: Option<A1SpecialDef>,
    /// Typed Armada II special class parameters.
    pub a2_special: Option<A2SpecialDef>,
    /// What the ordnance does when it lands, whatever launched it (Armada II family).
    pub ordnance_effect: Option<crate::weapon::OrdnanceEffect>,
    pub federation: Option<FederationWeaponDef>,
    /// ODF reference authored by a stock special that creates a map object.
    pub stock_object: Option<String>,
    /// Model scale applied when an Armada I Utritium Beam creates its object.
    /// Presentation only.
    pub a1_utritium_scale: Option<Fixed>,
    /// The shockwave ring the special builds (#1989). Presentation only.
    pub special_wave: Option<crate::special_wave::SpecialWave>,
    pub stock_secondary: Option<String>,
    /// Armada II's `assimilatable` technology identifier.
    pub assimilatable: Option<String>,
    /// Cloak: weapons are off while cloaked (`disableWeapons`, default on).
    pub disable_weapons: bool,
    /// Cloak: a hit decloaks (`decloakOnHit`, default off).
    pub decloak_on_hit: bool,
    /// Roots only, stock cloaking devices: `stepSize` reads zero, so a craft built with this device engages
    /// its cloak (read from the executable, static).
    pub cloak_when_built: bool,
    /// Roots only, stock cloaking devices: `unsafeCloakDistance` is zero, so the craft keeps its
    /// shields up under this cloak; the other Armada II family engines always drop them (read
    /// from the executables, static). STA64 reads an absent key as zero.
    pub cloak_keeps_shields: bool,
    /// A mining beam (ordnance class `minebm`) whose ordnance sets no `lifeSpan`: each pulse lives
    /// until its freighter stops working the node, where [`duration`](WeaponDef::duration) reads
    /// zero (the root ordnance template's life is effectively endless; read from the executable,
    /// static). False for every other weapon.
    pub endless_mining_beam: bool,
    /// Armada I only, a mining beam (ordnance class `minebm`) whose `damageBase` lists a sixth value: what each shot
    /// moves from the moon into the hold (read from the executable, static). `None`: [`damage`](WeaponDef::damage),
    /// as a single value stands for the whole list; a list too short for a sixth takes its first value (interim).
    pub mining_lump: Option<Fixed>,
    /// `initialShotDelayModifier` (a Roots key): `None` when absent, which
    /// the engine treats as -1 (see `sta_sim::combat::weapons`).
    pub initial_shot_delay_modifier: Option<Fixed>,
    /// `ignoreShotDelayEffects` (FO): no shot jitter, no team modifier.
    pub ignore_shot_delay_effects: bool,
    /// The weapon's own class is `ordnancedefenseweapon` (FO's point-defence
    /// class, as opposed to `pointdefenselaser`).
    pub ordnance_defence: bool,
    /// In-flight ordnance class name from `ordName`, for Fleet Ops target lookups.
    pub ordnance_name: Option<String>,
    /// `validTargets` (Fleet Operations hooks): the weapon shoots a target only when the entry of the
    /// target's own class, else the base value, is exactly one (`sta_sim::combat::hit_roll::valid_target`).
    /// An ordnance-defence weapon looks up the incoming ordnance's class. `None`: the key is absent, every target.
    pub valid_targets: Option<Lookup>,
    /// Indexed reloads used by a Fleet Operations CannonImp mount.
    pub cannon_cycle: Option<CannonCycleDef>,
    pub cannon_targets: Option<CannonTargets>,
    /// Armada I's `areacannon` launcher, independent of the ordnance class.
    pub a1_area_cannon: Option<A1AreaCannon>,
    /// The launcher is an area launcher (`areacannon` or `areamissile`): its `hitCondition`
    /// skips one relation only and lets neutrals through (read from the executables, static).
    pub area_launcher: bool,
    /// What a non-special area launcher searches by (Armada II family); only an effect object fires one
    /// as a weapon of its own.
    pub area_volley: Option<AreaVolley>,
    /// A probe torpedo ordnance behind a non-special area launcher (Armada II family; see
    /// [`ProbeDef`]).
    pub probe: Option<ProbeDef>,
    pub uni_ordnance: Option<Box<UniOrdnanceDef>>,
    /// What the drones of a `drones_weapon` do to their target; the launcher's own keys, as it has no ordnance.
    pub drones: Option<Box<ClassDamage>>,
    /// A `regeneration` weapon without `special` under a Fleet Operations hook: its `regenModifier`, hull and
    /// shield points a second. It has no button; a craft that is granted it runs it by itself
    /// (`sta_sim::specials`).
    pub unordered_regeneration: Option<Fixed>,
    pub fleet_cloak: Option<FleetCloak>,
    /// The Fleet Operations effect-bar keys of the weapon class (see [`EffectIconDef`]).
    pub effect_icon: EffectIconDef,
    pub preserve_status: bool,
    /// What makes another weapon class this one's equivalent when a replacement or a rank-up
    /// carries `preserveStatus` weapon state over ([`WeaponDef::equivalent`]).
    pub status_match: StatusMatch,
    /// `activateOnTeamChange` (an FO mod key, default 0): the weapon's special
    /// is engaged for its new owner after a completed team change (SIM-29).
    pub activate_on_team_change: bool,
    /// `toggle`: a repeated special order without a new target switches the active weapon off
    /// (every game; read from the executables and hooks, static). Off when the chain never sets
    /// it; some classes default it on or force it on (see `sta_content::weapon`). STA64's
    /// point defence is the special that reads it (`sta_sim::combat::pd`).
    pub toggle: bool,
    /// `isToggledOn` (#2021): the weapon's toggle state starts on. Only the Fleet Operations hooks read it, in
    /// their replacement-weapon and utility-weapon classes (read from the hooks, static); Armada I and stock
    /// Armada II have no reader. In the hooks the state only shows: neither class acts on it and nothing turns
    /// it off, so STA64 keeps no toggle state for them and the start state is the lit special button. Client
    /// only: not digested.
    pub starts_toggled_on: bool,
    /// `alwaysDeductValues` (the Fleet Operations hooks' cannon class, absent: off): a fire cycle
    /// that made no shot still charges the weapon's energy and resource costs, plays the fire
    /// voice and resets the cooldown (read from the hooks, static). STA64 applies the energy and the cooldown.
    pub always_deduct_values: bool,
    /// `saveFire` with its `maxShots` and `minimumShotInterval`, on the `cannon` class; `None`: the weapon banks
    /// no shots.
    pub shot_bank: Option<ShotBank>,
    /// `forceAudioVisual` (the Fleet Operations hooks' cannon class, absent: off): a fire cycle that made no shot
    /// still plays the fire sound and the owner's fire animation (read from the hooks, static).
    pub force_audio_visual: bool,
    /// The weapon names a `multiReqClass0` (the Armada II family's weapon class counts its
    /// `multiReqClass#` keys as it is built): a multi-ship weapon, whose targeted commanded
    /// order the engine hands to the team-mates and never stores as the craft's order (read
    /// from the executable, static).
    pub multi_ship: bool,
    /// The formation and the two shots of a bio pulse (Armada II family); `None` for every other weapon.
    pub bio_pulse: Option<crate::bio_pulse::BioPulseDef>,
    /// One of the two shots of a bio pulse ([`crate::bio_pulse`]): no craft mounts it. It leaves the mount of the
    /// pulse's weapon without a hit roll and is gone when the pulse ends.
    pub bio_pulse_shot: bool,
    /// The ordnance's crew-loss keys (SIM-39); `None` when it has none of them.
    pub crew_loss: Option<OrdnanceCrewLoss>,
    /// `damageVariance` of the ordnance (SIM-39): each hit does `damageBase`
    /// plus or minus up to this much, uniformly. 0 when absent.
    pub damage_variance: Fixed,
    /// Feature switches resolved for this weapon, as [`UnitDef::features`];
    /// `None`: the database-wide set. Read through
    /// `ContentDb::weapon_features`.
    pub features: Option<Features>,
    /// Explicit weapon override for legacy hardpoint arcs. An omitted value
    /// takes the firing unit's effective setting.
    pub legacy_fire_arcs: Option<bool>,
    /// The arc `restrictFireArc` and `fireArc` give this weapon wherever it is mounted. An authored mount has it in
    /// [`Hardpoint::arc`]; a weapon a craft gains in play has only this one.
    pub arc: Option<FireArc>,
    /// Roots (Fo4) only: the weapon's restricted arc is about the shooter's rear axis, not its
    /// bow. Set when `restrictFireArc` is on and `fireEventID` names an entry of the events
    /// table other than its first (the engine keeps the event's id in that slot and flips the
    /// arc test's sign when it is not zero; read from the executable, static). Resolved once
    /// the events table is known ([`ContentDb::with_game_events`](crate::ContentDb::with_game_events)).
    pub rear_arc: bool,
    /// Roots (Fo4) only, a weapon with `restrictFireArc`: the event `fireEventID` names, which
    /// [`rear_arc`](Self::rear_arc) is resolved from.
    pub rear_arc_event: Option<String>,
    /// `resourceweapon` class only (SIM-24): what the weapon adds to its
    /// owner's stock and who it works for. `None` for every other class.
    pub resource: Option<ResourceWeaponDef>,
    /// A `replaceweapon`, including manual activation (SIM-28); `None` for other weapons.
    pub replace: Option<crate::lifecycle::ReplaceDef>,
    /// The colonizer pod this weapon launches (SIM-30): set when the ordnance's
    /// class is `ColonizerPod`; `None` for every other weapon.
    pub colonize: Option<ColonizePodDef>,
    pub colonize_beam: Option<ColonizeBeamDef>,
    /// The weapon and ordnance base keys both stock games read (CON-54).
    /// Typed only: the sim rules that apply them are SIM-73.
    pub base: WeaponBaseDef,
    /// Sounds and order voice keys. Client only: not digested.
    pub sounds: WeaponSounds,
    pub raw: Arc<sta_odf::Odf>,
}

/// A model beam's `radiusScale` and `lengthScale` (ordnance keys, read from data; defaults: `weapon::model_beam_scale`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShotScale {
    pub radius: Fixed,
    pub length: Fixed,
}

/// The data a stock shot is drawn from: the ordnance ODF's look keys, plus the defaults
/// STA64 applies where a key is absent. Render only: nothing here is read by the sim or
/// digested (D10: peers that differ only in how a shot looks play together). Every
/// `Option` is `None` when the key is absent and no default is known. Lengths are in
/// world units, times in seconds. Evidence grades: key names and which classes read them
/// "read from the executable, static"; presence of a key "read from data".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShotLook {
    /// `Sprite`: the sprite's name in the sprite tables (any ordnance class).
    pub sprite: Option<String>,
    /// `shotGeometry`: the SOD model an ordnance is drawn with (mines, the shield disruptor's shot, the stasis
    /// field). Kept apart from `Sprite`, which [`WeaponDef::fx`] folds it together with.
    pub geometry: Option<String>,
    /// `spriteDuration` as the files have it, zero and below included: the length the sprite's
    /// animation gets. What a missing one sets and whom it reaches differs by game: the client's `render::sprites::pace`. The
    /// Roots mining rule tells zero from missing, so no default is filled in here.
    pub sprite_duration: Option<f32>,
    /// `Radius`: a ribbon's full width, or a billboard's half size (class dependent).
    pub radius: Option<f32>,
    /// `Length`: a pulse's streak length.
    pub length: Option<f32>,
    /// `lifeSpan`: the shot's life, every ordnance class (the sim-facing `WeaponDef::duration`
    /// stays beams-only).
    pub life_span: Option<f32>,
    /// `travelTimeFraction`, beam classes only ([`BEAM_CLASSES`](crate::weapon::BEAM_CLASSES)):
    /// the share of `lifeSpan` the beam takes to grow out and to retract. Armada I always uses
    /// [`ShotLook::DEFAULT_TRAVEL_TIME_FRACTION`]. Other profiles read the authored key with
    /// the same default. `None` for other classes.
    pub travel_time_fraction: Option<f32>,
    /// The muzzle flare, class `phaser` only (and the classes drawn as it, [`ShotLook::drawn_as`]).
    pub flare: Option<ShotFlare>,
    /// The point light the shot carries (`lightColor`); `None` without that key.
    pub light: Option<ShotLight>,
    /// The engine class whose drawing the shot uses when that is not its own class label: `phaser` for the
    /// Fleet Operations hooks' `unibeam`, which they build on the engine's phaser class and give no drawing of its
    /// own (read from the hooks, static). `None`: the class label's own drawing.
    pub drawn_as: Option<String>,
    /// `explosionSizeFactor` (Fleet Operations hooks only): the impact explosions (`explosionHit`,
    /// `explosionShieldHit`) are `Radius` times this, else [`ShotLook::DEFAULT_IMPACT_SIZE_FACTOR`] (read from the
    /// hooks, static). `None` in the profiles without a hook.
    pub impact_size_factor: Option<f32>,
    /// `explosionSprite` (Fleet Operations hooks only): the sprite of a beam's impact particle, drawn when the
    /// ordnance has no `explosionHit` (read from the hooks, static). `None` when absent or in the profiles without a
    /// hook: the engine's fixed impact sprite.
    pub impact_sprite: Option<String>,
    /// `explosionDuration` (Fleet Operations hooks only): the life of that impact particle, seconds, else
    /// [`ShotLook::DEFAULT_IMPACT_DURATION`] (read from the hooks, static). `None` in the profiles without a hook.
    pub impact_duration: Option<f32>,
    /// The computer override's visual (ordnance class `override`, every profile); `None` for other classes.
    pub override_visual: Option<OverrideVisual>,
    /// `particleArt` of a micro-organism drain or a psionic disruption beam (ordnance classes `micro` and
    /// `psidisrupt`, the Armada II family): the model drawn on the target while the effect works on it. `None` when
    /// absent (nothing is drawn), for other classes and in the other profiles.
    pub held_model: Option<String>,
    /// How a commando team stays on its target and falls away (ordnance class `klingoncommandoteam`, every
    /// profile); `None` for other classes.
    pub commando_fall: Option<CommandoFall>,
    /// `rollRate`, radians per second (ordnance class `nanitesordnance`, every profile; else
    /// [`ShotLook::DEFAULT_ROLL_RATE`]); `None` for other classes, which do not read the key.
    pub roll_rate: Option<f32>,
    /// `shieldGeometryName`, as written (every ordnance class, every profile); `None` when absent. It picks the
    /// shield-hit type the ordnance's hits draw (`render/fx/stock_shield_hits.rs`).
    pub shield_geometry: Option<String>,
    /// A chant of this ordnance puts no glow on the craft it holds: `TurnModifier` at exactly
    /// [`ShotLook::CHANT_GLOW_OFF`], in Roots only. The key does nothing else in any game.
    pub chant_glow_off: bool,
}

/// A commando team after its hit (read from the executables, static; Armada I and the Armada II family alike): it
/// rests where it hit for `stayDuration` seconds, then falls from its place on the target for `fallDuration` seconds,
/// `fallRate` world units per second straight down, and is gone. While it falls, each game update adds `rotationRate`
/// radians to its turn and pitches it by the whole turn so far, so it tumbles faster and faster; neither is scaled by
/// the time step. A key the ordnance does not set is 0: the class it is built from is zeroed memory.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CommandoFall {
    /// `stayDuration`, seconds.
    pub stay: f32,
    /// `fallDuration`, seconds.
    pub fall: f32,
    /// `fallRate`, world units per second.
    pub fall_rate: f32,
    /// `rotationRate`, radians per game update.
    pub rotation_rate: f32,
}

/// Where a commando team is a time after its hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CommandoPhase {
    /// Where it hit.
    Stay,
    /// Falling: this far below where it left the target, its pitch turned this many radians.
    Fall { drop: f32, pitch: f32 },
    /// Gone.
    Done,
}

impl CommandoFall {
    /// The phase `age` seconds after the hit, with `updates_per_second` game updates a second (the pitch step is per
    /// update).
    pub fn phase(&self, age: f32, updates_per_second: f32) -> CommandoPhase {
        let stay = self.stay.max(0.0);
        if age < stay {
            return CommandoPhase::Stay;
        }
        let t = age - stay;
        if t >= self.fall.max(0.0) {
            return CommandoPhase::Done;
        }
        let updates = (t * updates_per_second).floor();
        // The sum of every update's whole turn: 1 + 2 + ... + updates.
        CommandoPhase::Fall { drop: self.fall_rate * t, pitch: -self.rotation_rate * updates * (updates + 1.0) / 2.0 }
    }
}

/// The computer override's visual sequence (read from the executables, static): after the hit the `particleArt` model
/// is drawn on a random target hardpoint of the firer for `ownerSystemDuration` seconds, then nothing for
/// `timeBetweenSystems`, then on a random target hardpoint of the target. In the Armada II family it stays there until
/// the takeover ends: nothing clears the model from the takeover's effect before that, and `targetSystemDuration`
/// only times when the hidden ordnance itself expires, which nothing observes. Armada I (not re-checked) and Native
/// keep the earlier reading, the target phase lasting `targetSystemDuration`. A time left out skips its phase (the class prototype
/// is zeroed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OverrideVisual {
    /// `particleArt`: the model's name.
    pub art: Option<String>,
    /// `ownerSystemDuration`, seconds.
    pub owner: f32,
    /// `timeBetweenSystems`, seconds.
    pub between: f32,
    /// `targetSystemDuration`, seconds, where it ends the target phase (Armada I and Native); `None`: the phase lasts until the
    /// takeover ends.
    pub target: Option<f32>,
}

/// Where the computer override's visual is at a moment of its sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverridePhase {
    /// On the firer.
    Owner,
    /// Between the two: drawn nowhere.
    Between,
    /// On the target.
    Target,
    /// Over (Armada I and Native, after `targetSystemDuration`).
    Done,
}

impl OverrideVisual {
    /// The phase `age` seconds after the hit. A phase of zero length is skipped.
    pub fn phase(&self, age: f32) -> OverridePhase {
        let owner = self.owner.max(0.0);
        let between = owner + self.between.max(0.0);
        if age < owner {
            OverridePhase::Owner
        } else if age < between {
            OverridePhase::Between
        } else if self.target.is_none_or(|target| age < between + target.max(0.0)) {
            OverridePhase::Target
        } else {
            OverridePhase::Done
        }
    }
}

impl ShotLook {
    /// `travelTimeFraction` when the key is absent (read from the executable, static).
    pub const DEFAULT_TRAVEL_TIME_FRACTION: f32 = 0.1;
    /// `explosionSizeFactor` when the key is absent: the engine's factor for a beam's impact particle, which the hooks
    /// take as their default (read from the executable and the hooks, static).
    pub const DEFAULT_IMPACT_SIZE_FACTOR: f32 = 2.0;
    /// An ordnance's `Radius` when no class in its chain sets it: the root ordnance class's (read from the executable,
    /// static). The hooks' impact explosions take it as it is, with no lower bound.
    pub const DEFAULT_ORDNANCE_RADIUS: f32 = 0.05;
    /// `explosionDuration` when the key is absent (read from the hooks, static).
    pub const DEFAULT_IMPACT_DURATION: f32 = 1.0;
    /// `rollRate` of a nanite ordnance when the key is absent (read from the executable, static).
    pub const DEFAULT_ROLL_RATE: f32 = 1.0;
    /// The `TurnModifier` that keeps a chant's glow off its craft in Roots (read from the executable, static).
    pub const CHANT_GLOW_OFF: f32 = 99.0;

    /// A nanite shot's roll `age` seconds into its flight, radians, with `updates_per_second` game updates a second
    /// (read from the executables, static). Each update adds `rollRate` times the update's time to a stored angle and
    /// turns the shot by that whole angle. While the shot has a target its orientation is rebuilt from its lead
    /// direction first every update, so the drawn roll is the angle itself: a steady spin of `rollRate` radians a
    /// second. Once it has none (`untargeted_since`, seconds into the flight; 0 for a shot fired with none) nothing
    /// rebuilds it, the turns add up and the spin speeds up. `None` for a shot that does not roll.
    pub fn roll(&self, age: f32, updates_per_second: f32, untargeted_since: Option<f32>) -> Option<f32> {
        self.roll_rate.map(|rate| Self::roll_at(rate, age, updates_per_second, untargeted_since))
    }

    /// [`ShotLook::roll`] for a `rollRate` of `rate`.
    pub fn roll_at(rate: f32, age: f32, updates_per_second: f32, untargeted_since: Option<f32>) -> f32 {
        let age = age.max(0.0);
        let Some(lost) = untargeted_since.map(|t| t.clamp(0.0, age)) else { return rate * age };
        let dt = 1.0 / updates_per_second.max(1e-3);
        // Updates up to the loss, and since it: the roll held at the loss, then each later update turns by the
        // whole angle so far.
        let before = lost / dt;
        let after = (age - lost) / dt;
        rate * lost + rate * dt * (after * before + after * (after + 1.0) * 0.5)
    }
}

/// A phaser's muzzle flare: `flareSprite` and `flareRadiusMultiplier` of the ordnance ODF.
#[derive(Debug, Clone, PartialEq)]
pub struct ShotFlare {
    /// `flareSprite`, else [`ShotFlare::DEFAULT_SPRITE`].
    pub sprite: String,
    /// `flareRadiusMultiplier`, else [`ShotFlare::DEFAULT_RADIUS_MULTIPLIER`]; the flare's
    /// half size is `Radius` times this.
    pub radius_multiplier: f32,
}

impl ShotFlare {
    /// `flareSprite` when absent (read from the executable, static).
    pub const DEFAULT_SPRITE: &'static str = "pflare";
    /// `flareRadiusMultiplier` when absent (read from the executable, static).
    pub const DEFAULT_RADIUS_MULTIPLIER: f32 = 1.4;
}

/// A shot's point light: `lightColor`, `lightFalloffStart`, `lightFalloffRange`. Under the Fleet
/// Operations hooks every object class may carry one too ([`ShotLight::from_odf`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ShotLight {
    /// `lightColor`'s three numbers as authored: the light's colour (read from the executable,
    /// static). Stock data writes them 0..1; STA64 takes a larger number as written, so it
    /// saturates the lit colour (INTERIM: a rescale of such numbers was not traced).
    pub color: [f32; 3],
    /// `lightFalloffStart`, else [`ShotLight::DEFAULT_FALLOFF_START`].
    pub falloff_start: f32,
    /// `lightFalloffRange`, else [`ShotLight::DEFAULT_FALLOFF_RANGE`]. The light is full up to
    /// the start and falls linearly to nothing over the range (the engine's point-light routine,
    /// the one the nebula light takes; read from the executable, static).
    pub falloff_range: f32,
}

impl ShotLight {
    /// `lightFalloffStart` when absent (read from the executable, static).
    pub const DEFAULT_FALLOFF_START: f32 = 100.0;
    /// `lightFalloffRange` when absent (read from the executable, static).
    pub const DEFAULT_FALLOFF_RANGE: f32 = 5.0;

    /// `lightColor`'s three numbers (a trailing `f` or `;` allowed), when all three are finite and
    /// not negative; anything else reads as no light.
    pub fn colour_of(odf: &sta_odf::Odf) -> Option<[f32; 3]> {
        let list = odf.list("lightColor");
        let [r, g, b, ..] = list[..] else { return None };
        let n = |t: &str| t.trim_end_matches(['f', 'F', ';']).parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        Some([n(r)?, n(g)?, n(b)?])
    }

    /// The light a resolved ODF carries: `lightColor`, with its falloff keys or their defaults
    /// (a negative or non-numeric falloff reads as absent). `None` without a colour.
    pub fn from_odf(odf: &sta_odf::Odf) -> Option<ShotLight> {
        let num = |key: &str| odf.f32(key).filter(|v| v.is_finite() && *v >= 0.0);
        Some(ShotLight {
            color: Self::colour_of(odf)?,
            falloff_start: num("lightFalloffStart").unwrap_or(Self::DEFAULT_FALLOFF_START),
            falloff_range: num("lightFalloffRange").unwrap_or(Self::DEFAULT_FALLOFF_RANGE),
        })
    }
}

/// A value with per-target rows (CON-54): `key = base` followed by
/// `"name" value` lines. Which target a row's name selects is the sim's rule
/// (SIM-73); here the names are kept lower-cased as written, in file order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lookup {
    pub base: Fixed,
    /// Shared between the weapons whose tables are equal: Fleet Operations
    /// repeats the same few tables over millions of rows.
    pub rows: LookupRows,
}

/// A2FO's per-weapon permissions and optional per-target damage multipliers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeaponDamageControls {
    pub can_damage_shields: bool,
    pub can_damage_hull: bool,
    pub shield: Lookup,
    pub hull: Lookup,
}

/// Per-mount reload sequence for CannonImp and extension point defence.
/// The first delay follows the first shot, and idle time starts after reload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CannonCycleDef {
    pub delays: Vec<Tick>,
    pub repeat_at: usize,
    pub ready_idle_reset: Tick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CannonTargets {
    pub base: i32,
    pub extra: u32,
    pub primary: bool,
    pub repeat_targets: bool,
    pub self_target: bool,
    /// `autoTargetClosest`: the nearest candidates first, also when the key is absent (read from the hooks, static).
    pub closest: bool,
    pub relation: u8,
    pub invalid: u8,
    pub cloaked: u8,
}

/// A probe torpedo (`probetorpedo` ordnance) fired by a non-special area launcher, Armada II family:
/// the launcher puts one on each target it hits and the probe scans the ground around it for its
/// owner's team until its life runs out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProbeDef {
    /// The scanner's reach (`rangeScan`; the engine's default when absent), measured as a craft's sensor
    /// range is.
    pub scan: Fixed,
    /// How long the probe lives from launch (`lifeSpan`); `None` when absent: for ever.
    pub life: Option<Tick>,
    /// The scanner also sees cloaked craft (`detectCloak`, Roots only).
    pub sees_cloaked: bool,
    /// The launcher's `maxTargets` (its built-in cap when absent).
    pub max_targets: u32,
    /// The launcher's `hitCondition`: 1 skips enemies, 2 allies, any other value none.
    pub hit_condition: u32,
}

/// The keys only the area launcher classes read ([`WeaponDef::area_volley`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaVolley {
    /// `maxTargets` (the classes' built-in cap when absent).
    pub max_targets: u32,
    /// `hitCondition`; each class has its own table.
    pub hit_condition: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct A1AreaCannon {
    pub max_targets: u32,
    pub relation: A1AreaRelation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum A1AreaRelation {
    Any,
    NonEnemies,
    NonAllies,
}

/// Fleet Operations 4 shared UniBeam and UniTorpedo effects, in roll order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniOrdnanceDef {
    /// `damageMode`: 1 [`Self::hull_only`], 2 [`Self::shields_only`]; every other value splits the damage as usual.
    pub damage_mode: i32,
    pub rolls: u16,
    pub effects: [(Lookup, Lookup); 11],
    pub drain_rates: [Fixed; 4],
    pub extra_weapon: Option<String>,
    pub extra_timer_reset: bool,
    pub boarding_rate: Fixed,
    pub boarding_subtract: bool,
}

impl UniOrdnanceDef {
    /// All damage goes past the shields, which lose nothing (read from the hooks and the executable, static).
    pub fn hull_only(&self) -> bool {
        self.damage_mode == 1
    }

    /// Only the shields take damage: what goes through them or is more than they hold is lost, so hull, systems and
    /// crew behind them take none (read from the hooks and the executable, static).
    pub fn shields_only(&self) -> bool {
        self.damage_mode == 2
    }
}

/// The rows of a [`Lookup`]: `(name, value)` in file order.
pub type LookupRows = Arc<[(Arc<str>, Fixed)]>;

impl Lookup {
    /// The rows as `(name, value)`, in file order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Fixed)> {
        self.rows.iter().map(|(name, v)| (&**name, *v))
    }

    /// The row for the unit ODF `odf`, if any. The last matching row wins, as a later row replaces an
    /// earlier one of the same name.
    pub fn row(&self, odf: &str) -> Option<Fixed> {
        let want = odf.trim_end_matches(".odf");
        self.iter()
            .filter(|(name, _)| name.strip_suffix(".odf").unwrap_or(name).eq_ignore_ascii_case(want))
            .map(|(_, v)| v)
            .last()
    }
}

/// To-hit modifiers of a weapon (CON-54), signed, `None` when the ODF has no
/// such key. `<state>ToHit` is the shooter's own movement state, `toHit<state>`
/// the target's (our reading of the key names; not measured). `warp` and
/// `slow` are Armada I's states, `impulse` Armada II's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToHitDef {
    pub stop_to_hit: Option<Fixed>,
    pub to_hit_stop: Option<Fixed>,
    pub impulse_to_hit: Option<Fixed>,
    pub to_hit_impulse: Option<Fixed>,
    pub warp_to_hit: Option<Fixed>,
    pub to_hit_warp: Option<Fixed>,
    pub slow_to_hit: Option<Fixed>,
    pub to_hit_slow: Option<Fixed>,
}

/// What a weapon may be aimed at (CON-54). `None`: the key is absent and the
/// weapon class's own default applies (not typed here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TargetMaskDef {
    /// `targetEnemyCraft`.
    pub enemy_craft: Option<bool>,
    /// `targetEnemyBuildings`.
    pub enemy_buildings: Option<bool>,
    /// `targetAlliedCraft`.
    pub allied_craft: Option<bool>,
    /// `targetAlliedBuildings`.
    pub allied_buildings: Option<bool>,
    /// `targetEnemyPlanets` (Armada II).
    pub enemy_planets: Option<bool>,
    /// `targetEnemyPlanetsOnly` (Armada II).
    pub enemy_planets_only: Option<bool>,
    /// `targetLocation`: aimed at a point, not a unit.
    pub location: Option<bool>,
    /// `AItargetLocation`: the same for computer players.
    pub ai_location: Option<bool>,
}

/// Weapon and ordnance base keys (CON-54), each `None` when the ODF does not
/// set it. Evidence: the key names and value types are read from the stock
/// executables, static; nothing here is measured. Not yet applied by the sim.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WeaponBaseDef {
    /// `hitChance` with its per-target rows.
    pub hit_chance: Option<Lookup>,
    /// The ordnance's `damageBase`, `damageVariance`, `damageThreshold`,
    /// `shieldCrewModifier` and `hullCrewModifier`, only when the key has
    /// per-target rows (the plain values are `WeaponDef::damage`,
    /// `damage_variance` and `crew_loss`).
    pub damage_base: Option<Lookup>,
    pub damage_variance: Option<Lookup>,
    pub damage_threshold: Option<Lookup>,
    pub shield_crew_modifier: Option<Lookup>,
    pub hull_crew_modifier: Option<Lookup>,
    pub to_hit: ToHitDef,
    pub targets: TargetMaskDef,
    /// `needTarget`.
    pub need_target: Option<bool>,
    /// `beneficial`: the weapon helps its target.
    pub beneficial: Option<bool>,
    /// `switchToAttack`.
    pub switch_to_attack: Option<bool>,
    /// `cloakEnable`: usable while cloaked.
    pub cloak_enable: Option<bool>,
    /// `special`: the weapon is a special weapon (read by `sta_sim::movement::approach`).
    pub special: Option<bool>,
    /// `warpEnable` (Armada II): usable at warp.
    pub warp_enable: Option<bool>,
    /// `crewAffectsWeaponDelay`.
    pub crew_affects_weapon_delay: Option<bool>,
    /// `ignoreValidAsTarget` (Armada II).
    pub ignore_valid_as_target: Option<bool>,
    /// `regularWeaponDelay`, seconds.
    pub regular_weapon_delay: Option<Fixed>,
    /// Roots `hitChanceMod`: how the hit roll treats this weapon (0 when absent; read only in the
    /// Roots profile). 1 or 2: a target that cannot move is rolled as a stopped one instead of always
    /// hit; 2 and above: the sensor scrambler does not lower the chance.
    pub hit_chance_mode: i32,
    /// Ordnance `ignoreShield`.
    pub ignore_shield: Option<bool>,
    /// Ordnance `forceInvalidateTarget` (Armada II).
    pub force_invalidate_target: Option<bool>,
    /// Ordnance `lodShift`, read only in the Roots profile (the Roots engine's damage multiplier
    /// on a target with less shield than the base damage, and its crew gate on the
    /// `forceInvalidateTarget` mark; no other game reads it).
    pub lod_shift: Option<Fixed>,
    /// Ordnance `canAttackStations` (Armada II mines).
    pub can_attack_stations: Option<bool>,
    /// Ordnance `specialValue`.
    pub special_value: Option<Fixed>,
    /// Ordnance `shieldDuration`, seconds.
    pub shield_duration: Option<Fixed>,
    /// Ordnance `omegaTurn`: a seeking shot's turn rate.
    pub omega_turn: Option<Fixed>,
    /// Ordnance `seekTime`, seconds.
    pub seek_time: Option<Fixed>,
    /// Ordnance `lifeSpan`, seconds: how long a flown shot lives (read by the sim under
    /// `ordnance_flight`; `WeaponDef::duration` is the life of beams only).
    pub life_span: Option<Fixed>,
    /// Ordnance `shotAccel`.
    pub shot_accel: Option<Fixed>,
    /// Ordnance `detectRadius` (mines).
    pub detect_radius: Option<Fixed>,
    /// Ordnance `travelTimeFraction` (Armada II beams).
    pub travel_time_fraction: Option<Fixed>,
}

/// The keys of a `ColonizerPod` ordnance (SIM-30), read from the ordnance ODF
/// of a weapon (the launcher's `shotDelay` is the weapon's `refire`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColonizePodDef {
    /// `partySize`: colonists one pod carries (default 100).
    pub party_size: Fixed,
    /// `orbitRange`: the colonize range of the ship, from the planet surface.
    pub orbit_range: Fixed,
}

/// How many civilians the beam transfers over its authored transfer time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColonizeBeamDef {
    pub amount: u32,
    pub transfer_ticks: Tick,
    pub duration: Tick,
    pub energy_cost: Fixed,
}

/// Fleet Operations 4 experience rules for a craft class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankDef {
    pub level: i32,
    pub worth_xp: Fixed,
    pub promotion: Option<PromotionDef>,
}

/// The next authored class and the signed changes applied when it is reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotionDef {
    pub odf: String,
    pub required_xp: Fixed,
    pub stock: [Fixed; crate::resources::SLOTS],
    pub crew: Fixed,
}

/// What a hit of this ordnance does to the target's crew (SIM-39): its
/// `damageThreshold`, `shieldCrewModifier` and `hullCrewModifier`. Absent keys
/// read as 0 (no loss).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OrdnanceCrewLoss {
    /// `damageThreshold`: damage below it costs no crew.
    pub threshold: Fixed,
    /// `shieldCrewModifier`: the crew law's factor for the shield part over the threshold.
    pub shield: Fixed,
    /// `hullCrewModifier`: crew lost by a hit that lands on the crew location.
    pub hull: Fixed,
}

/// A unit's transporter and boarding keys (SIM-46 P0). Read, typed and
/// exposed only: no simulation system applies them yet and they are not in
/// the content digest until one does. Absent keys keep the engine's default
/// (read from the executable, static); `None` marks a key the ODF does not
/// carry where its absence means something other than a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportDef {
    /// `transporter`: the unit can transport. `None` when no ODF in its
    /// include chain has the key (Armada I has none).
    pub transporter: Option<bool>,
    /// `assault`: the unit may be ordered to capture (stock and Fleet Operations).
    pub assault: bool,
    /// `boardingPartyStrength`: multiplier on the carrier's boarding parties;
    /// 1.0 when absent, an explicit zero is kept.
    pub boarding_party_strength: Fixed,
    /// `disableShieldsOnTransport`: the carrier's own shields drop while it
    /// transports; true when absent, an explicit zero is kept.
    pub disable_shields_on_transport: bool,
    /// `weldingAnimSpeed` (Roots): only zero against non-zero matters to the
    /// transport-attack rule; `None` when absent.
    pub welding_anim_speed: Option<Fixed>,
    /// `shieldDelay`, seconds: how long a unit's shields stay down after a
    /// hit; `None` when absent.
    pub shield_delay: Option<Fixed>,
    /// `healthBeamRatio` (Fleet Operations 4, Roots): an enemy beams onto this unit only while its hull is at most this
    /// share of the whole; 1.0, the value when absent, is no limit.
    pub health_beam_ratio: Fixed,
    /// `eventTransport`: the event a transport plays (presentation).
    pub event_transport: Option<String>,
}

impl Default for TransportDef {
    fn default() -> Self {
        TransportDef {
            transporter: None,
            assault: false,
            boarding_party_strength: Fixed::ONE,
            disable_shields_on_transport: true,
            welding_anim_speed: None,
            shield_delay: None,
            health_beam_ratio: Fixed::ONE,
            event_transport: None,
        }
    }
}

/// A unit's crew-casualty keys (SIM-39). Arrays are in the order of
/// [`UnitDef::system_hit_points`]: engines, weapons, shield generator, life
/// support, sensors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CasualtyDef {
    /// `shieldProtection`; `None`: the `RTS_CFG.h` `SHIELD_DAMAGE_PROTECTION`.
    pub shield_protection: Option<Fixed>,
    /// `enginesHitPercent`, `weaponsHitPercent`, `shieldGeneratorHitPercent`,
    /// `lifeSupportHitPercent`, `sensorsHitPercent`: the weight of the hit-location roll.
    pub system_hit_percent: [Fixed; 5],
    /// `crewHitPercent`.
    pub crew_hit_percent: Fixed,
    /// `hullHitPercent`; `None`: what the others leave of 100.
    pub hull_hit_percent: Option<Fixed>,
    /// `enginesCrewLoss`, `weaponsCrewLoss`, `shieldGeneratorCrewLoss`,
    /// `lifeSupportCrewLoss`, `sensorsCrewLoss`: percent of crew a dead system kills.
    pub system_crew_loss: [Fixed; 5],
    /// `lifeSupportLoss`: percent of crew per second lost while life support is down.
    pub life_support_loss: Fixed,
    /// `recrewRate`: crew per second a station recrews; `None` is the engine's 10.
    pub recrew_rate: Option<Fixed>,
}

impl Default for CasualtyDef {
    fn default() -> Self {
        CasualtyDef {
            shield_protection: None,
            system_hit_percent: [Fixed::ZERO; 5],
            crew_hit_percent: Fixed::ZERO,
            hull_hit_percent: None,
            system_crew_loss: [Fixed::ZERO; 5],
            life_support_loss: Fixed::ZERO,
            recrew_rate: None,
        }
    }
}

/// The keys of a `resourceweapon` (Fleet Operations 3.x and later; stock
/// Armada I and II have none), read by [`crate::weapon::weapon_def`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceWeaponDef {
    /// Signed amount per resource slot (dilithium, latinum, metal,
    /// biomatter): `addDilithium`, `addLatinum`, `addMetal`, `addBiomatter`.
    pub add: [Fixed; 4],
    /// Signed crew per second (`addCrew`), onto the team's crew stock.
    pub crew: Fixed,
    /// `oneTimeMode`: a lump sum, not a rate. Default off.
    pub one_time: bool,
    /// `alwaysActivePlayer`: works for a human seat without being triggered.
    pub always_player: bool,
    /// `alwaysActiveAI`: the same for an AI seat.
    pub always_ai: bool,
}

/// The keys the Fleet Operations hooks compare to find a weapon's equivalent in another class
/// (read from the hooks and the executable, static). Filled for the hook profiles only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusMatch {
    /// The weapon's own `classLabel`, lower case: the engines' weapon type, one per class label
    /// read (executable, static).
    pub weapon_type: String,
    /// `buttonSlot`, 1 when absent (the root weapon template's value).
    pub button_slot: i64,
    /// `ordName`, lower case, without `.odf`; `None` without ordnance.
    pub ordnance: Option<String>,
    /// `affectorType` of a ranged object affector (`rangedobjectaffector`); `None` for other classes.
    pub affector_type: Option<i64>,
}

impl WeaponDef {
    /// An `areamissile`, whose search has other rules than the `areacannon`'s.
    pub fn is_area_missile(&self) -> bool {
        self.launcher_in(&["areamissile"])
    }

    /// Whether the weapon's own class is one of `classes`. `class` is the ordnance's where there is one, so a rule
    /// about a launcher class asks here.
    pub fn launcher_in(&self, classes: &[&str]) -> bool {
        classes.contains(&self.launcher.0.as_str())
    }

    /// Whether `other` is this weapon's equivalent, the test the Fleet Operations hooks use to carry
    /// `preserveStatus` state to a new class: a ranged object affector matches another one with the
    /// same `affectorType`; any other weapon one of the same weapon type, the same `buttonSlot` and the
    /// same ordnance (or both none). Not the ODF name or the hardpoint (read from the hooks and the
    /// executable, static).
    pub fn equivalent(&self, other: &WeaponDef) -> bool {
        let (a, b) = (&self.status_match, &other.status_match);
        match (a.affector_type, b.affector_type) {
            (Some(x), Some(y)) => x == y,
            (None, None) => a.weapon_type == b.weapon_type && a.button_slot == b.button_slot && a.ordnance == b.ordnance,
            _ => false,
        }
    }

    /// The impact explosion the Fleet Operations hooks build for a torpedo's hit: `explosionShieldHit` while the
    /// target's shields are above zero after the hit, else `explosionHit`; no fallback between the two (read from the
    /// hooks, static). A beam builds only `explosionHit`, from the beam's update (`stock_shots.rs`); the reader keeps
    /// each key to the classes that build it.
    pub fn impact_explosion(&self, shields_after_hit: bool) -> Option<&str> {
        if shields_after_hit { self.shield_impact.as_deref() } else { self.hull_impact.as_deref() }
    }

    /// The impact explosion's radius: the ordnance's `Radius` times `explosionSizeFactor` (read from the hooks,
    /// static; the defaults [`ShotLook::DEFAULT_ORDNANCE_RADIUS`] and [`ShotLook::DEFAULT_IMPACT_SIZE_FACTOR`]).
    pub fn impact_radius(&self) -> f32 {
        let factor = self.look.impact_size_factor.unwrap_or(ShotLook::DEFAULT_IMPACT_SIZE_FACTOR);
        self.look.radius.unwrap_or(ShotLook::DEFAULT_ORDNANCE_RADIUS) * factor
    }

    /// The Federation campaign station mounts this ability directly. The
    /// stock tech trees omit it, including the mission's own tree.
    pub fn campaign_transwarp(&self) -> bool {
        self.odf.eq_ignore_ascii_case("gf6trans")
            && self.a2_special.is_some_and(|s| s.effect == A2Effect::TranswarpGate)
    }

    /// A definition with everything zero or empty, to fill field by field.
    pub fn new(odf: &str, class: &str, kind: WeaponKind) -> WeaponDef {
        let mut raw = sta_odf::Odf::default();
        raw.name = odf.to_owned();
        WeaponDef {
            ammunition_cost: [Fixed::ZERO; 3],
            resupply_filter: None,
            custom_arc: None,
            damage_controls: None,
            key: ContentKey::NONE,
            odf: odf.to_owned(),
            class: ClassLabel::new(class),
            launcher: ClassLabel::new(class),
            kind,
            range: Fixed::ZERO,
            damage: Fixed::ZERO,
            refire: 0,
            shot_speed: Fixed::ZERO,
            duration: 0,
            fire_sound: None,
            fx: None,
            shot_scale: None,
            look: ShotLook::default(),
            effect_ticks: 0,
            energy_drain: Fixed::ZERO,
            energy_cost: Fixed::ZERO,
            shot_energy: Fixed::ZERO,
            recharge_need: Fixed::ZERO,
            a1_special: None,
            a2_special: None,
            federation: None,
            ordnance_effect: None,
            stock_object: None,
            a1_utritium_scale: None,
            special_wave: None,
            stock_secondary: None,
            assimilatable: None,
            disable_weapons: true,
            decloak_on_hit: false,
            cloak_when_built: false,
            cloak_keeps_shields: false,
            endless_mining_beam: false,
            mining_lump: None,
            initial_shot_delay_modifier: None,
            ignore_shot_delay_effects: false,
            ordnance_defence: false,
            ordnance_name: None,
            valid_targets: None,
            cannon_cycle: None,
            cannon_targets: None,
            a1_area_cannon: None,
            area_launcher: false,
            area_volley: None,
            probe: None,
            uni_ordnance: None,
            drones: None,
            unordered_regeneration: None,
            fleet_cloak: None,
            effect_icon: EffectIconDef::default(),
            fleet_policy: FleetWeaponPolicy::default(),
            ground_ordnance: None,
            replacement_keeps_log: false,
            replacement_log_creation: LogOrigin::Built,
            hull_impact: None,
            shield_impact: None,
            preserve_status: false,
            status_match: StatusMatch::default(),
            activate_on_team_change: false,
            toggle: false,
            starts_toggled_on: false,
            always_deduct_values: false,
            shot_bank: None,
            force_audio_visual: false,
            multi_ship: false,
            bio_pulse: None,
            bio_pulse_shot: false,
            crew_loss: None,
            damage_variance: Fixed::ZERO,
            features: None,
            legacy_fire_arcs: None,
            arc: None,
            rear_arc: false,
            rear_arc_event: None,
            resource: None,
            replace: None,
            colonize: None,
            colonize_beam: None,
            base: WeaponBaseDef::default(),
            sounds: WeaponSounds::default(),
            raw: Arc::new(raw),
        }
    }
}
