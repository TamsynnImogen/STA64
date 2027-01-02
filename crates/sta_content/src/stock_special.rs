//! Stock special-weapon payloads used by the shared order and projectile path.

use sta_core::{Fixed, Tick};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    IonStorm,
    Ultritium,
    Nebula,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hazard {
    pub radius: Fixed,
    pub damage: Fixed,
    pub lifetime: Tick,
    /// The ion storm's growth (`ionstorm_obj` only, every profile); `None` for the other field classes.
    pub storm: Option<StormGrowth>,
}

/// How an ion storm's model grows and shrinks (read from the executables, static; every game alike). A counter
/// starts at 1 and rises by 1 per simulation step while it is below `scalingCount`; the model is drawn at the
/// counter times `scalingStepSize`. The storm then holds for its `lifeTimer` and falls by 1 per step back to 1
/// before it is removed. The steps are not scaled by the frame time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StormGrowth {
    /// Steps the counter rises (and later falls): the first whole count at or above `scalingCount`, less 1.
    pub steps: u32,
    /// `scalingStepSize`: the model scale per count.
    pub step_size: Fixed,
}

impl StormGrowth {
    /// `scalingCount` when the key is absent (read from the executable, static).
    pub const DEFAULT_COUNT: f64 = 2.0;
    /// `scalingStepSize` when the key is absent (read from the executable, static).
    pub const DEFAULT_STEP_SIZE: f64 = 1.0;
    /// The longest growth STA64 keeps, in steps (its own bound; a sane count is far below it).
    pub const MAX_STEPS: u32 = 100_000;

    /// From `scalingCount` and `scalingStepSize`, absent keys at their defaults.
    pub fn new(count: Option<f64>, step_size: Option<f64>) -> Self {
        let count = count.filter(|c| c.is_finite()).unwrap_or(Self::DEFAULT_COUNT);
        let steps = if count > 1.0 { (count - 1.0).ceil().min(f64::from(Self::MAX_STEPS)) as u32 } else { 0 };
        let step_size = step_size.filter(|s| s.is_finite()).unwrap_or(Self::DEFAULT_STEP_SIZE).clamp(0.0, 10_000.0);
        Self { steps, step_size: Fixed::from_f64(step_size) }
    }

    /// The counter `age` steps after the storm appeared, of one that holds for `hold` steps; `None` once it is gone.
    pub fn count_at(&self, age: Tick, hold: Tick) -> Option<u32> {
        let grow = Tick::from(self.steps);
        if age <= grow {
            return Some(1 + age as u32);
        }
        if age <= grow + hold {
            return Some(1 + self.steps);
        }
        let back = age - grow - hold;
        (back <= grow).then(|| 1 + self.steps - back as u32)
    }

    /// The storm's whole life in steps: the first step at count 1, growing, holding for `hold`, shrinking.
    pub fn life(&self, hold: Tick) -> Tick {
        hold.saturating_add(2 * Tick::from(self.steps) + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beam {
    ShieldDisruptor,
    ClairvoyantLink,
    PsionicDisruption,
    PlasmaCannon {
        crew: Fixed,
        civilians: Fixed,
    },
    BioPulse {
        charge: Tick,
        rate: Fixed,
    },
    ResourceExtraction {
        rate: Fixed,
        conversion: Fixed,
        interval: Tick,
    },
    Colony {
        rate: Fixed,
    },
    TechAssimilation {
        time: Tick,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aura {
    Cloak,
    /// `damageFactor` in `0..=10`; `rangeFactor` in `-10..=10`, negative only for Roots' hit roll. The
    /// lower bound is STA64's choice, mirroring the upper one; the original's bound is not traced.
    Weapons { damage: Fixed, range: Fixed },
    Sensors { fraction: Fixed },
}

/// How a nanite hit scrambles the hit player's HUD: the ordnance's `movementSpeed`, `minTime`,
/// `maxTime` and `startReturnTime` (read from the Armada II executable, static: the nanite class reads
/// all four with these defaults; Armada I's class reads them too, its consumer is not traced). Client
/// presentation only: no rule of the simulation reads them, so they stay out of the content digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NaniteDrift {
    /// Whole screen pixels: each panel's velocity per axis is drawn from `0..speed` minus half of it.
    pub speed: i32,
    /// Seconds a panel keeps one direction: `min_time` plus a random part of the span to `max_time`.
    pub min_time: Fixed,
    pub max_time: Fixed,
    /// Seconds before the effect ends at which the panels go back to their places.
    pub return_time: Fixed,
}

/// How the black hole creator and the flux wave grow (read from the executables, static; every game alike). The
/// ordnance's scale starts at `initialScale`, grows by (`maxScale` - `initialScale`) / `expansionTime` a second to
/// `maxScale`, holds, then shrinks by (`maxScale` - `initialScale`) / `retractionTime` a second; the effect ends once
/// the scale is back at `initialScale` or below. Its reach is `Radius` times the scale; its `shotGeometry` model is
/// drawn at `visualFactor` times the scale while the scale is at least [`ModelScale::DRAWN_FROM`]. `initial` and
/// `max` reach the simulation through the variant's radii; `visual` is presentation only, outside the digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelScale {
    pub initial: Fixed,
    pub max: Fixed,
    pub visual: Fixed,
}

impl ModelScale {
    /// The constructor defaults of `initialScale` and `visualFactor` (read from the executables, static).
    const INITIAL_DEFAULT: f64 = 0.1;
    const VISUAL_DEFAULT: f64 = 1.0;
    /// The smallest scale at which the model is drawn (read from the executables, static).
    pub const DRAWN_FROM: f32 = 0.01;

    fn read(ord: &mut Reader<'_>, max: f64) -> Self {
        let max = max.max(0.0);
        let initial = ord.num("initialScale").unwrap_or(Self::INITIAL_DEFAULT).clamp(0.0, max);
        let visual = ord.num("visualFactor").unwrap_or(Self::VISUAL_DEFAULT);
        Self { initial: Fixed::from_f64(initial), max: Fixed::from_f64(max), visual: Fixed::from_f64(visual) }
    }

    /// The scale at `fraction` of the way between `initialScale` (0) and `maxScale` (1).
    pub fn scale(self, fraction: f32) -> f32 {
        let (initial, max) = (self.initial.to_f32(), self.max.to_f32());
        initial + (max - initial) * fraction.clamp(0.0, 1.0)
    }

    /// The model's drawn scale at `fraction`, or `None` while the model is not drawn.
    pub fn drawn(self, fraction: f32) -> Option<f32> {
        let scale = self.scale(fraction);
        (scale >= Self::DRAWN_FROM).then(|| scale * self.visual.to_f32())
    }
}

impl Default for NaniteDrift {
    fn default() -> Self {
        Self { speed: 2, min_time: Fixed::from_int(2), max_time: Fixed::from_int(5), return_time: Fixed::from_int(2) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockSpecial {
    GravityMine {
        fraction: Fixed,
        radius: Fixed,
    },
    /// A probe let go without a target; what it does is the weapon's [`crate::def::ProbeDef`].
    Probe,
    RomulanSpy,
    Clairvoyance,
    ComputerOverride,
    /// A push away from its source: with a `wave` the repulsion wave, whose numbers come from the explosion it
    /// builds ([`repulsion_wave`]), without one the repulsion field's shot.
    Repulsion {
        force: Fixed,
        wave: Option<PushWave>,
    },
    SpeedBoost {
        multiplier: Fixed,
    },
    HoloEmitter,
    Nanites {
        ai_duration: Tick,
        drift: NaniteDrift,
    },
    Insanity,
    Field {
        kind: FieldKind,
        growth: Tick,
        shrink: Tick,
        scale: Fixed,
    },
    /// The black hole creator. `start` and `radius` are its reach at `initialScale` and at `maxScale`
    /// ([`ModelScale`]); `centred` is `centerEffectOnTarget`.
    Singularity {
        radius: Fixed,
        start: Fixed,
        growth: Tick,
        shrink: Tick,
        centred: bool,
        model: ModelScale,
    },
    TransientRift,
    NebulaFlux {
        radius: Fixed,
        damage: Fixed,
    },
    Beam {
        effect: Beam,
        drain: Fixed,
        /// The bio pulse's break reach (its launcher `range`, centre to centre); zero for every other
        /// beam, which breaks on its launcher's `range` by class instead (sta_sim `step_stock_beam`).
        reach: Fixed,
    },
    /// The drones of a `drones_weapon`; what they do is [`WeaponDef::drones`](crate::WeaponDef::drones).
    Drones,
    Aura {
        effect: Aura,
        interval: Tick,
    },
    /// The flux wave; `start`, `radius` and `model` as for [`StockSpecial::Singularity`].
    FluxWave {
        radius: Fixed,
        start: Fixed,
        growth: Tick,
        shrink: Tick,
        disable: Tick,
        /// `spinRate`: the most a craft it catches turns about its own three axes (x pitch, y yaw, z roll), radians
        /// per second.
        spin: [Fixed; 3],
        model: ModelScale,
    },
    ShareTechnology,
    QuantumSingularity {
        min: Fixed,
        max: Fixed,
        step: Fixed,
        /// `numSections` as written (a float in the original, no clamp).
        sectors: Fixed,
    },
}

/// The growing arc of a repulsion wave: on every tick of its life it hurts and pushes what it has reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushWave {
    /// The cosine of the half-angle it covers about its direction.
    pub cone_cos: Fixed,
    /// How far it goes: the ordnance's `explosionRadius` times the explosion's `radiusFactor`.
    pub end: Fixed,
    /// The explosion's `rate`: the arc grows by twice this a second.
    pub rate: Fixed,
    /// The explosion's `damageBase`, per second. Without a value above [`WAVE_MIN_DAMAGE`] the wave is only drawn.
    pub damage: Fixed,
}

/// A shockwave acts on craft only when its plain `damageBase` is above this (read from the executables, static).
pub const WAVE_MIN_DAMAGE: f64 = 0.1;

impl StockSpecial {
    pub(crate) fn digest(self, c: &mut crate::digest::Canon) {
        let name = match self {
            Self::GravityMine { fraction, radius } => {
                c.fixed("slow", fraction).fixed("detect_radius", radius);
                "gravity_mine"
            }
            Self::Probe => "probe",
            Self::RomulanSpy => "romulan_spy",
            Self::Clairvoyance => "clairvoyance",
            Self::ComputerOverride => "computer_override",
            Self::Repulsion { force, wave } => {
                c.fixed("force", force);
                if let Some(PushWave { cone_cos, end, rate, damage }) = wave {
                    c.fixed("cone_cos", cone_cos).fixed("end", end).fixed("rate", rate).fixed("damage", damage);
                }
                "repulsion"
            }
            Self::SpeedBoost { multiplier } => {
                c.fixed("speed_multiplier", multiplier);
                "speed_boost"
            }
            Self::HoloEmitter => "holo_emitter",
            // `drift` is HUD presentation on the hit player's client, not a sim rule.
            Self::Nanites { ai_duration, drift: _ } => {
                c.int("ai_duration", ai_duration);
                "nanites"
            }
            Self::Insanity => "insanity",
            Self::Field {
                kind,
                growth,
                shrink,
                scale,
            } => {
                c.int("growth", growth)
                    .int("shrink", shrink)
                    .fixed("scale", scale);
                match kind {
                    FieldKind::IonStorm => "ion_storm",
                    FieldKind::Ultritium => "ultritium",
                    FieldKind::Nebula => "generated_nebula",
                }
            }
            // `model.visual` is presentation, not a sim rule.
            Self::Singularity {
                radius,
                start,
                growth,
                shrink,
                centred,
                model: _,
            } => {
                c.fixed("radius", radius)
                    .fixed("start_radius", start)
                    .int("growth", growth)
                    .int("shrink", shrink)
                    .int("centred", u8::from(centred));
                "singularity"
            }
            Self::TransientRift => "transient_rift",
            Self::NebulaFlux { radius, damage } => {
                c.fixed("radius", radius).fixed("damage", damage);
                "nebula_flux"
            }
            Self::Beam {
                effect,
                drain,
                reach,
            } => {
                c.fixed("drain", drain).fixed("reach", reach);
                match effect {
                    Beam::ShieldDisruptor => "shield_disruptor_beam",
                    Beam::ClairvoyantLink => "clairvoyant_link",
                    Beam::PsionicDisruption => "psionic_disruption",
                    Beam::PlasmaCannon { crew, civilians } => {
                        c.fixed("crew", crew).fixed("civilians", civilians);
                        "accelerated_plasma"
                    }
                    Beam::BioPulse {
                        charge,
                        rate,
                    } => {
                        c.int("charge", charge).fixed("rate", rate);
                        "bio_pulse"
                    }
                    Beam::ResourceExtraction {
                        rate,
                        conversion,
                        interval,
                    } => {
                        c.fixed("rate", rate)
                            .fixed("conversion", conversion)
                            .int("interval", interval);
                        "resource_extraction"
                    }
                    Beam::Colony { rate } => {
                        c.fixed("rate", rate);
                        "colony_beam"
                    }
                    Beam::TechAssimilation { time } => {
                        c.int("assimilation_time", time);
                        "tech_assimilation_beam"
                    }
                }
            }
            Self::Drones => "drones",
            Self::Aura { effect, interval } => {
                c.int("interval", interval);
                match effect {
                    Aura::Cloak => "cloak_aura",
                    Aura::Weapons { damage, range } => {
                        c.fixed("damage", damage).fixed("range", range);
                        "weapon_aura"
                    }
                    Aura::Sensors { fraction } => {
                        c.fixed("sensor_fraction", fraction);
                        "sensor_aura"
                    }
                }
            }
            Self::FluxWave {
                radius,
                start,
                growth,
                shrink,
                disable,
                spin,
                model: _,
            } => {
                c.fixed("radius", radius)
                    .fixed("start_radius", start)
                    .int("growth", growth)
                    .int("shrink", shrink)
                    .int("disable", disable);
                // Only when set, so a wave without the key keeps its digest.
                if spin != [Fixed::ZERO; 3] {
                    c.list("spin", spin.map(crate::digest::fixed_text));
                }
                "flux_wave"
            }
            Self::ShareTechnology => "share_technology",
            Self::QuantumSingularity {
                min,
                max,
                step,
                sectors,
            } => {
                c.fixed("search_min", min)
                    .fixed("search_max", max)
                    .fixed("search_step", step)
                    .fixed("search_sectors", sectors);
                "quantum_singularity"
            }
        };
        c.raw("stock_effect", name);
    }
}

use crate::odf::Reader;

/// Armada II and Fleet Operations look the full-size hold up under a name with a trailing space,
/// which no ODF line can match, so their black holes and flux waves always hold full size this
/// long and `timeAtMaxSize` has no effect there; Armada I reads the key and takes the same hold
/// when it is absent (read from the executables, static).
const TIME_AT_MAX_SIZE_SECONDS: f64 = 5.0;

/// Rule: the black hole creator's and the flux wave's growth time when `expansionTime` is absent; both
/// classes start with it in every game that has them (read from the executables, static).
const EXPANSION_SECONDS: f64 = 10.0;

/// Rule: their shrink time when `retractionTime` is absent (read from the executables, static).
const RETRACTION_SECONDS: f64 = 5.0;

/// A growth, hold or shrink phase in ticks: the key's seconds, `default` when absent, never negative.
fn phase_ticks(ord: &mut Reader<'_>, key: &str, default: f64) -> sta_core::Tick {
    sta_core::seconds_to_ticks(ord.num(key).unwrap_or(default).max(0.0))
}

/// The utritium beam's constructor default for `scaleCount` (read from the executable, static).
const UTRITIUM_SCALE_COUNT_DEFAULT: i32 = 5;

/// The bio pulse's constructor default for `mainDelay`, the seconds from the cast to the main
/// unit's shot (read from the executable, static).
const BIO_PULSE_MAIN_DELAY_SECONDS: f64 = 1.0;

/// The bio pulse's constructor default for `specialEnergyLossRate` and `damageRate`, per second
/// (read from the executable, static).
const BIO_PULSE_RATE_DEFAULT: f64 = 100.0;

/// `assimilationTime` of a tech assimilation beam whose ODF has none, in seconds (read from the executable, static).
pub(crate) const ASSIMILATION_SECONDS: f64 = 5.0;

/// `duration` of a drones weapon whose ODF has none, in seconds (read from the executable, static).
pub(crate) const DRONES_SECONDS: f64 = 15.0;

/// The explosion the repulsion wave builds by this fixed name when it fires (Armada I and the
/// Armada II family alike; read from the executables, static).
pub(crate) const REPULSION_WAVE_EXPLOSION: &str = "wrwave";

/// The wave explosion class's defaults for `repulsionForce`, `waveArc` (degrees) and
/// `disableTime` (seconds) (read from the executables, static).
const WAVE_FORCE_DEFAULT: f64 = 50.0;
const WAVE_ARC_DEFAULT: f64 = 90.0;
const WAVE_DISABLE_SECONDS_DEFAULT: f64 = 10.0;

/// The nanite HUD scramble's keys, with the class defaults where absent. The speed is an integer key
/// (a fraction is cut off); negative values count as zero (STA64's guard: the original's random draw
/// is not defined for them, not measured).
fn nanite_drift(ord: &mut Reader<'_>) -> NaniteDrift {
    let default = NaniteDrift::default();
    let seconds = |ord: &mut Reader<'_>, key, default: Fixed| ord.num(key).map_or(default, |v| Fixed::from_f64(v.max(0.0)));
    NaniteDrift {
        speed: ord.num("movementSpeed").map_or(default.speed, |v| v.max(0.0).min(f64::from(i32::MAX)) as i32),
        min_time: seconds(ord, "minTime", default.min_time),
        max_time: seconds(ord, "maxTime", default.max_time),
        return_time: seconds(ord, "startReturnTime", default.return_time),
    }
}

/// The repulsion wave from its explosion ODF ([`REPULSION_WAVE_EXPLOSION`]): craft inside
/// `waveArc` are pushed away at `repulsionForce` and their engines stay off for `disableTime`.
/// `None` (no such ODF) leaves the explosion class's defaults.
///
/// `radius` is the ordnance's `explosionRadius`; `radiusFactor`, `rate` and `damageBase` are the explosion's.
///
/// The wedge the wave hits ends at the arc's last ray, from the ray table its `waveArc` and `rays` build
/// ([`crate::explosion::arc_edge_degrees`]; read from the executables, static, Armada I and the Armada II family
/// alike), not at half of `waveArc`; a last ray past the side mirrors back. Where the original never finishes
/// building that table, STA64 warns and keeps half of `waveArc`. Native (`ray_table` false) keeps half of `waveArc`.
pub(crate) fn repulsion_wave(mut wave: Option<&mut Reader<'_>>, radius: Fixed, ray_table: bool) -> (StockSpecial, Tick) {
    let mut num = |key, default: f64| wave.as_deref_mut().and_then(|r| r.num(key)).unwrap_or(default);
    let force = num("repulsionForce", WAVE_FORCE_DEFAULT).max(0.0);
    let written = num("waveArc", WAVE_ARC_DEFAULT);
    let arc = written.clamp(0.0, 360.0);
    let disable = num("disableTime", WAVE_DISABLE_SECONDS_DEFAULT).max(0.0);
    let damage = num("damageBase", 0.0).max(0.0);
    let mut present = |key| wave.as_deref_mut().and_then(|r| r.num(key)).map(|v| Fixed::from_f64(v.max(0.0)));
    let (radius_factor, rate) = crate::explosion::blast_defaults(present("radiusFactor"), present("rate"));
    let mut num = |key, default: f64| wave.as_deref_mut().and_then(|r| r.num(key)).unwrap_or(default);
    let rays = num("rays", f64::from(crate::explosion::DEFAULT_RAYS)).max(0.0).floor().min(1.0e6) as u32;
    let mut half = arc / 2.0;
    if ray_table {
        // The table takes `waveArc` as written (a negative arc keeps the ring's angles); the bound is STA64's.
        match crate::explosion::arc_edge_degrees(written.clamp(-1.0e6, 1.0e6) as f32, rays) {
            Some(edge) => half = f64::from(edge),
            None => {
                if let Some(r) = &mut wave {
                    r.warnings.push(crate::Warning::new(r.file, format!(
                        "waveArc {arc} with rays {rays}: the original games never finish loading this wave (the ray table needs at least two rays and a step of one degree); STA64 uses half the arc"
                    )));
                }
            }
        }
    }
    (
        StockSpecial::Repulsion {
            force: Fixed::from_f64(force),
            wave: Some(PushWave {
                cone_cos: crate::weapon::fire_arc(half.to_radians()).min_dot,
                end: radius * radius_factor,
                rate,
                damage: Fixed::from_f64(damage),
            }),
        },
        sta_core::seconds_to_ticks(disable),
    )
}

/// `spinRate` of a flux wave: three numbers with commas between them. The first axis that does not read, and those
/// after it, do not turn (read from the executable, static). The sign says nothing, as the spin is drawn either way.
fn spin_rate(ord: &Reader<'_>) -> [Fixed; 3] {
    let mut spin = [Fixed::ZERO; 3];
    for (rate, part) in spin.iter_mut().zip(ord.odf.str("spinRate").unwrap_or_default().split(',')) {
        let Some((number, read)) = sta_odf::leading_number(part) else { break };
        let value = number.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0);
        *rate = Fixed::from_f64(value.abs().min(1000.0));
        if read != part.len() {
            break;
        }
    }
    spin
}

/// Is this weapon's special the repulsion wave, whose numbers come from its explosion ODF?
pub fn is_repulsion_wave(weapon: &crate::WeaponDef) -> bool {
    weapon.a2_special.is_some_and(|special| {
        matches!(special.effect, crate::A2Effect::Stock(StockSpecial::Repulsion { wave: Some(_), .. }))
    })
}

/// How long a clairvoyance reveals its target. `key`: the ordnance's `specialValue`.
fn clairvoyance_time(key: sta_core::Tick, profile: crate::Profile) -> sta_core::Tick {
    use crate::Profile;
    match profile {
        // Read from the executable, static.
        Profile::Fo4 => key,
        // One second; the class does not ask for the key (read from the executable, static; the Fleet Operations
        // hooks leave it).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => sta_core::seconds_to_ticks(1.0),
        // Armada I is not read; its special is not built here. Native is STA64's own.
        Profile::Sta1Classic | Profile::Native => key,
    }
}

pub(crate) fn parse(
    launcher: &mut Reader<'_>,
    ordnance: Option<&sta_odf::Odf>,
    class: &str,
    ord_class: Option<&str>,
    a1: bool,
    profile: crate::Profile,
) -> Option<(StockSpecial, sta_core::Tick)> {
    if class == "speed_boost" && !a1 {
        // `speedModifier`, with the engine's default when absent (read from the executable, static). A negative factor is kept: Roots
        // builds faster by its magnitude and leaves the speed alone (`sta_sim::specials::Specials::build_boost`);
        // elsewhere it changes nothing. The bounds (1 to 10 for a speed factor, -1000 below zero) are STA64's.
        let factor = launcher.num("speedModifier").unwrap_or(3.0);
        let factor = if factor < 0.0 { factor.max(-1000.0) } else { factor.clamp(1.0, 10.0) };
        return Some((StockSpecial::SpeedBoost { multiplier: Fixed::from_f64(factor) }, 0));
    }
    if !a1 {
        match class {
            "techassim" => return Some((StockSpecial::ShareTechnology, 0)),
            // Its gate stays as long as gates do, and its ship for good: the weapon times nothing.
            "quantumeffect"
                if launcher.odf.str("shipID").is_some()
                    && launcher.odf.str("wormholeID").is_some() =>
            {
                // The four search keys are floats read as written, with no clamp (read from the
                // executable, static); how the sim walks them: sta_sim `singularity_exit`.
                return Some((
                    StockSpecial::QuantumSingularity {
                        min: launcher.fixed("minRadius"),
                        max: launcher.fixed("maxRadius"),
                        step: launcher.fixed("deltaRadius"),
                        sectors: launcher.fixed("numSections"),
                    },
                    0,
                ));
            }
            "biopulse"
                if crate::weapon::specials::multi_ship_rows(launcher.odf).iter().any(|row| row.min > 0) =>
            {
                // `chargeDelay` is read by the constructor only and has no effect.
                let value = |r: &mut Reader<'_>, key, default: f64| r.num(key).unwrap_or(default).max(0.0);
                let charge = sta_core::seconds_to_ticks(value(launcher, "mainDelay", BIO_PULSE_MAIN_DELAY_SECONDS));
                let drain = Fixed::from_f64(value(launcher, "specialEnergyLossRate", BIO_PULSE_RATE_DEFAULT));
                return Some((
                    StockSpecial::Beam {
                        effect: Beam::BioPulse {
                            charge,
                            rate: Fixed::from_f64(value(launcher, "damageRate", BIO_PULSE_RATE_DEFAULT)),
                        },
                        drain,
                        reach: launcher.fixed("range"),
                    },
                    // No time limit: the pulse holds until the main unit's special energy runs out.
                    sta_core::Tick::MAX,
                ));
            }
            "drones_weapon" => {
                // A whole-number key: a fraction is cut off (read from the executable, static).
                let seconds = launcher.num("duration").map_or(DRONES_SECONDS, |v| v.max(0.0).trunc());
                return Some((StockSpecial::Drones, sta_core::seconds_to_ticks(seconds)));
            }
            "rangedobjectaffector" => {
                let factor = |r: &mut Reader<'_>, key| {
                    Fixed::from_f64(r.num(key).unwrap_or(1.0).clamp(0.0, 10.0))
                };
                let effect = match launcher.odf.i64("affectorType").unwrap_or(0) {
                    0 => Aura::Cloak,
                    1 => Aura::Weapons {
                        damage: factor(launcher, "damageFactor"),
                        // Kept negative: Roots' hit roll reads a negative factor (read from the
                        // executable, static); the reach clamps it at zero (`sta_sim` weapons). The
                        // -10 bound is STA64's choice, mirroring the upper one; the original's bound
                        // is not traced.
                        range: Fixed::from_f64(launcher.num("rangeFactor").unwrap_or(1.0).clamp(-10.0, 10.0)),
                    },
                    2 => Aura::Sensors {
                        fraction: factor(launcher, "percentReduction").min(Fixed::ONE),
                    },
                    _ => return None,
                };
                let interval =
                    sta_core::seconds_to_ticks(launcher.num("timeBetween").unwrap_or(0.5).max(0.0))
                        .max(1);
                return Some((StockSpecial::Aura { effect, interval }, 0));
            }
            _ => {}
        }
    }
    let mut ord = Reader {
        odf: ordnance?,
        file: launcher.file,
        warnings: launcher.warnings,
    };
    let duration = ord.ticks("specialValue");
    let effect = match (class, ord_class) {
        ("minelayer", Some("gravmine")) => StockSpecial::GravityMine {
            fraction: Fixed::from_f64(
                ord.num("slowPercent").unwrap_or(10.0).clamp(0.0, 100.0) / 100.0,
            ),
            radius: Fixed::from_f64(ord.num("detectRadius").unwrap_or(50.0).max(0.0)),
        },
        // Every Armada II family engine has the probe ordnance, and its mine launcher releases any ordnance (read from
        // the executables, static). Armada I was not read.
        // profile-guard: allow, which games read the class pair belongs in this loader.
        ("minelayer", Some("probetorpedo")) if profile.is_armada2() => StockSpecial::Probe,
        ("cannon", Some("romulanspy")) => {
            return Some((StockSpecial::RomulanSpy, ord.ticks("lifeSpan")));
        }
        ("areacannon", Some("clairvoyance")) if !a1 => {
            return Some((StockSpecial::Clairvoyance, clairvoyance_time(duration, profile)));
        }
        ("cannon", Some("override")) => StockSpecial::ComputerOverride,
        // The push belongs to the repulsion field ordnance's hit, so any launcher class that fires it pushes:
        // Roots fires it from a plain launcher (read from the executables, static).
        (_, Some("rfield")) => StockSpecial::Repulsion {
            force: Fixed::from_f64(ord.num("repulsionForce").unwrap_or(10.0).max(0.0)),
            wave: None,
        },
        // The ordnance's own `repulsionForce` and `waveArc` are read and never used: the push,
        // the arc and the engine hold come from the explosion the wave builds, which the loader
        // reads through [`repulsion_wave`] (read from the executables, static).
        ("cannon", Some("repulsionwave")) => return Some(repulsion_wave(None, Fixed::ZERO, true)),
        ("areacannon", Some("holoemitter")) => StockSpecial::HoloEmitter,
        // Armada I's area missile was not compared.
        ("areamissile", Some("holoemitter")) if !a1 => StockSpecial::HoloEmitter,
        ("cannon", Some("nanitesordnance")) => StockSpecial::Nanites {
            ai_duration: sta_core::seconds_to_ticks(
                ord.num("AIeffectTime").unwrap_or(10.0).max(0.0),
            ),
            drift: nanite_drift(&mut ord),
        },
        ("areacannon", Some("insanity")) if !a1 => StockSpecial::Insanity,
        ("cannon", Some("ionstorm_tp")) => StockSpecial::Field {
            kind: FieldKind::IonStorm,
            growth: 0,
            shrink: 0,
            scale: Fixed::ONE,
        },
        // The beam makes the object, so the Fleet Operations cannon that fires one does it too
        // (`crate::weapon` leaves it out for the stock engine).
        ("cannon" | "cannonimp", Some("utribeam")) => StockSpecial::Field {
            kind: FieldKind::Ultritium,
            growth: ord.ticks("lifeSpan"),
            shrink: 0,
            // `scaleCount` has no effect in Armada II and Fleet Operations: the class stores it and
            // nothing reads it (read from the executable, static), so its constructor default
            // stands in. What drives the growth there is not traced (see TODO.md).
            scale: Fixed::ONE + ord.fixed("scaleValue") * if a1 {
                ord.fixed("scaleCount")
            } else {
                Fixed::from_int(UTRITIUM_SCALE_COUNT_DEFAULT)
            },
        },
        ("nebgeneration", Some("nebcreator")) if !a1 => {
            let growth = ord.ticks("growTime");
            let shrink = ord.ticks("shrinkTime");
            return Some((
                StockSpecial::Field {
                    kind: FieldKind::Nebula,
                    growth,
                    shrink,
                    scale: ord.fixed("maxSize").max(Fixed::ONE),
                },
                growth
                    .saturating_add(ord.ticks("stableTime"))
                    .saturating_add(shrink),
            ));
        }
        // The black hole is the ordnance's: a cannon that launches one opens it as the toggle does (the
        // Armada II family builds every launcher's ordnance from its class; read from the executables,
        // static). Armada I keeps the toggle alone.
        ("toggleweapon", Some("blackholecreator")) | ("cannon", Some("blackholecreator")) if class == "toggleweapon" || !a1 => {
            // Growth and shrink rates and full-size hold are read from data.
            let growth = phase_ticks(&mut ord, "expansionTime", EXPANSION_SECONDS);
            let shrink = phase_ticks(&mut ord, "retractionTime", RETRACTION_SECONDS);
            // Armada I matches the key as a line prefix: it reads `timeAtMaxSize = 3` but not
            // `timeAtMaxSize=3` (read from the executable, static). STA64 reads both forms there.
            let hold = if a1 {
                phase_ticks(&mut ord, "timeAtMaxSize", TIME_AT_MAX_SIZE_SECONDS)
            } else {
                sta_core::seconds_to_ticks(TIME_AT_MAX_SIZE_SECONDS)
            };
            let max = ord.num("maxScale").unwrap_or(10.1);
            let model = ModelScale::read(&mut ord, max);
            let reach = ord.fixed("Radius");
            // Armada I has no `centerEffectOnTarget`: its black hole always opens at the shooter. The Armada II
            // family opens it on the target with the key set (read from the executables, static).
            let centred = !a1 && ord.flag("centerEffectOnTarget").unwrap_or(false);
            return Some((
                StockSpecial::Singularity {
                    radius: reach * model.max,
                    start: reach * model.initial,
                    growth,
                    shrink,
                    centred,
                    model,
                },
                growth.saturating_add(hold).saturating_add(shrink),
            ));
        }
        ("transriftweapon", Some("trans_rift")) if !a1 => {
            // The original initializes both apertures with ten seconds.
            return Some((
                StockSpecial::TransientRift,
                sta_core::seconds_to_ticks(10.0),
            ));
        }
        ("targneb", Some("nebulaflux")) if !a1 => StockSpecial::NebulaFlux {
            radius: ord.fixed("damage_range"),
            damage: ord.fixed("damage"),
        },
        ("toggleweapon", Some("fluxwave")) if !a1 => {
            // Absent, the flux wave grows and shrinks as long as the black hole creator: its class starts with
            // the same two times (read from the executables, static; Roots constructor unchanged).
            let growth = phase_ticks(&mut ord, "expansionTime", EXPANSION_SECONDS);
            let shrink = phase_ticks(&mut ord, "retractionTime", RETRACTION_SECONDS);
            // The flux wave's class defaults `maxScale` to 10.1 as the black hole creator's does (read from the
            // executables, static).
            let max = ord.num("maxScale").unwrap_or(10.1);
            let model = ModelScale::read(&mut ord, max);
            let reach = ord.fixed("Radius");
            return Some((
                StockSpecial::FluxWave {
                    radius: reach * model.max,
                    start: reach * model.initial,
                    growth,
                    shrink,
                    disable: ord.ticks("duration"),
                    spin: spin_rate(&ord),
                    model,
                },
                growth
                    .saturating_add(sta_core::seconds_to_ticks(TIME_AT_MAX_SIZE_SECONDS))
                    .saturating_add(shrink),
            ));
        }
        _ if !a1 => {
            let beam = match (class, ord_class) {
                ("toggleweapon", Some("shield_disruptor")) => Beam::ShieldDisruptor,
                ("toggleweapon", Some("cvoyantlink")) => Beam::ClairvoyantLink,
                ("toggleweapon", Some("psidisrupt")) => Beam::PsionicDisruption,
                ("toggleweapon", Some("accelcannon")) => Beam::PlasmaCannon {
                    crew: ord.fixed("maxCrewMembersKilled"),
                    civilians: ord.fixed("maxCiviliansKilled"),
                },
                ("cannon", Some("colonybm")) => Beam::Colony {
                    rate: ord.fixed("transferAmount") / ord.fixed("transferTime").max(Fixed::ONE),
                },
                ("toggleweapon", Some("resourceextractionbeam")) => Beam::ResourceExtraction {
                    rate: ord.fixed("drainRate"),
                    conversion: Fixed::from_f64(
                        ord.num("conversionRate").unwrap_or(1.0).clamp(0.0, 1_000.0),
                    ),
                    // No game reads `extractionInterval`; the original's pulse interval is
                    // not traced (see TODO.md), so the drain runs every tick.
                    interval: 1,
                },
                ("toggleweapon", Some("tech_assim_beam")) => Beam::TechAssimilation {
                    time: phase_ticks(&mut ord, "assimilationTime", ASSIMILATION_SECONDS),
                },
                _ => return None,
            };
            let drain = if matches!(beam, Beam::Colony { .. } | Beam::PlasmaCannon { .. }) {
                Fixed::ZERO
            } else {
                ord.fixed("specialEnergyCost")
            };
            // `targetRange` has no effect on these beams: the tech assimilation class reads it and never uses
            // it, the others never read it (read from the executable, static). Their break distance follows
            // the launcher's `range` per class (sta_sim `step_stock_beam`).
            let reach = Fixed::ZERO;
            let duration = match beam {
                Beam::Colony { .. } => ord.ticks("transferTime").max(1),
                Beam::PlasmaCannon { .. } => sta_core::seconds_to_ticks(5.0),
                Beam::PsionicDisruption | Beam::ClairvoyantLink => Tick::MAX,
                _ => ord.ticks("lifeSpan"),
            };
            return Some((
                StockSpecial::Beam {
                    effect: beam,
                    drain,
                    reach,
                },
                duration,
            ));
        }
        _ => return None,
    };
    Some((effect, duration))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weapon_aura(range: &str) -> Aura {
        let odf = sta_odf::resolve("x", &mut |_| Some(format!("affectorType = 1\nrangeFactor = {range}\n"))).unwrap();
        let mut warnings = Vec::new();
        let mut launcher = Reader { odf: &odf, file: "w.odf", warnings: &mut warnings };
        match parse(&mut launcher, None, "rangedobjectaffector", None, false, crate::Profile::Sta2Classic) {
            Some((StockSpecial::Aura { effect, .. }, _)) => effect,
            other => panic!("{other:?}"),
        }
    }

    /// A weapon enhancer keeps a negative `rangeFactor` for Roots' hit roll, within `-10..=10`.
    #[test]
    fn a_weapon_aura_keeps_a_negative_range_factor() {
        let range = |text| match weapon_aura(text) {
            Aura::Weapons { range, .. } => range,
            other => panic!("{other:?}"),
        };
        assert_eq!(range("-0.5"), Fixed::from_f64(-0.5));
        assert_eq!(range("-40"), Fixed::from_int(-10));
        assert_eq!(range("40"), Fixed::from_int(10));
        assert_eq!(range("1.5"), Fixed::from_f64(1.5));
    }

    /// The speed boost keeps a negative `speedModifier` (Roots' build boost) and bounds a speed factor to 1..10.
    #[test]
    fn a_speed_boost_keeps_a_negative_factor() {
        let factor = |text: &str| {
            let odf = sta_odf::resolve("x", &mut |_| Some(text.to_owned())).unwrap();
            let mut warnings = Vec::new();
            let mut launcher = Reader { odf: &odf, file: "w.odf", warnings: &mut warnings };
            match parse(&mut launcher, None, "speed_boost", None, false, crate::Profile::Sta2Classic) {
                Some((StockSpecial::SpeedBoost { multiplier }, _)) => multiplier,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(factor("speedModifier = -1.75\n"), Fixed::from_f64(-1.75));
        assert_eq!(factor("speedModifier = 0.5\n"), Fixed::ONE);
        assert_eq!(factor("speedModifier = 40\n"), Fixed::from_int(10));
        assert_eq!(factor(""), Fixed::from_int(3));
    }

    /// `spinRate` is three numbers with commas between them; reading stops at the first that is none (the original's
    /// scan, read from the executable, static).
    #[test]
    fn a_flux_waves_spin_is_three_numbers_with_commas() {
        let spin = |text: &str| {
            let odf = sta_odf::resolve("x", &mut |_| Some(text.to_owned())).unwrap();
            let mut warnings = Vec::new();
            spin_rate(&Reader { odf: &odf, file: "o.odf", warnings: &mut warnings }).map(Fixed::to_f32)
        };
        assert_eq!(spin("spinRate = 1.5, -2,0.25\n"), [1.5, 2.0, 0.25]);
        assert_eq!(spin("spinRate = 3\n"), [3.0, 0.0, 0.0]);
        assert_eq!(spin("spinRate = 3 4 5\n"), [3.0, 0.0, 0.0]);
        assert_eq!(spin("spinRate = 3, x, 5\n"), [3.0, 0.0, 0.0]);
        assert_eq!(spin(""), [0.0; 3]);
    }
}
