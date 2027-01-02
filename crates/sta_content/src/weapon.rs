//! [`WeaponDef`] from a weapon's resolved ODF and its ordnance ODF (CON-03).
//! See [`crate::odf`].
//!
//! A weapon ODF (`cannon`, `launcher`, a cloaking device, ...) says what the
//! mount does; its `ordName` ODF (`phaser`, `photontorpedo`, ...) says what
//! flies or is drawn.
//!
//! | field | key (ODF) |
//! |---|---|
//! | `class` | the ordnance's `classLabel`, else the weapon's own (so a cloaking device stays `cloakingdeviceimp`) |
//! | `kind` | `PointDefence` for `ordnancedefenseweapon` and `pointdefenselaser`; `Beam` for beam ordnance ([`BEAM_CLASSES`]) or no ordnance; else `Projectile` |
//! | `range`, `refire` | `range`, `shotDelay` (Native: else the first `shotDelay<n>`) seconds, as ticks |
//! | `damage` | ordnance `damageBase` |
//! | `shot_speed` | ordnance `shotSpeed`, projectiles only |
//! | `duration` | ordnance `lifespan` seconds, beams and mining beams (class `minebm`) only; `STA64_duration` seconds on the weapon ODF overrides it (point defence has no lifespan) |
//! | `fire_sound`, `fx` | `fireSound`; ordnance `shotGeometry` (else `sprite`) |
//! | `sounds` (client only) | ordnance `hitSound`, `shotInfo`; `offSound`; not Armada I: `eventFire`, `eventCancel`, `speakOnAttack` (default on, off for `selfdestruct`), `attackSpeech` (default not `beneficial`) |
//! | specials | `effectTimer`, `energyDrainRate`, `specialEnergyCost`, `disableWeapons` (default on), `decloakOnHit` |
//! | shot timing | `initialShotDelayModifier` (signed; absent stays `None`), `ignoreShotDelayEffects`; `ordnance_defence` is the weapon's own class `ordnancedefenseweapon` |
//! | `resource` (class `resourceweapon`) | `addDilithium`, `addLatinum`, `addMetal`, `addBiomatter`, `addCrew` (signed), `oneTimeMode`, `alwaysActivePlayer`, `alwaysActiveAI` |
//! | `colonize` | ordnance class `ColonizerPod`: `partySize` (default 100), `orbitRange` (SIM-30) |
//! | `base` (CON-54) | weapon: `hitChance` (+ rows), `stopToHitModifier`, `toHitStopModifier`, `impulseToHitModifier`, `toHitImpulseModifier`, `warpToHitModifier`, `toHitWarpModifier`, `slowToHitModifier`, `toHitSlowModifier`, `targetEnemyCraft`, `targetEnemyBuildings`, `targetAlliedCraft`, `targetAlliedBuildings`, `targetEnemyPlanets`, `targetEnemyPlanetsOnly`, `targetLocation`, `AItargetLocation`, `needTarget`, `beneficial`, `switchToAttack`, `cloakEnable`, `warpEnable`, `crewAffectsWeaponDelay`, `ignoreValidAsTarget`, `regularWeaponDelay`; ordnance: rows of `damageBase`, `damageVariance`, `damageThreshold`, `shieldCrewModifier`, `hullCrewModifier`, and `ignoreShield`, `forceInvalidateTarget`, `canAttackStations`, `specialValue`, `shieldDuration`, `omegaTurn`, `seekTime`, `lifeSpan` (torpedo classes only; seconds, the sim reads it under `ordnance_flight`), `shotAccel`, `detectRadius`, `travelTimeFraction` |
//! | `look` | render data ([`ShotLook`]). Only the resolved Roots direct-credit rule enters the digest: ordnance `Sprite`, `spriteDuration`, `Radius`, `Length`, `lifeSpan` (every class), `travelTimeFraction` (beam classes, default 0.1), `flareSprite` / `flareRadiusMultiplier` (class `phaser`, defaults `pflare` / 1.4), `lightColor` with `lightFalloffStart` / `lightFalloffRange` (defaults 100 / 5) |
//! | hardpoint arc | `restrictFireArc = 1` with `fireArc` as the half-width in radians (absent: [`A2_FIRE_ARC_DEFAULT`]; zero or less: never fires; above pi: every angle); the Armada II family tests the 3-D angle from the shooter's centre, strictly, and Roots turns the arc to the rear when `fireEventID` names an event other than the table's first ([`WeaponDef::rear_arc`]); in Armada I the fixed bow wedge [`A1_RESTRICTED_ARC_SLOPE`] (no `fireArc` key) |
//! | A1 specials | A1-provenance launch/ordnance classes and their class-specific keys, decoded in [`a1_special`]; launch `specialEnergyCost` precedes ordnance in Armada I; in the Armada II family the ordnance's counts ([`PAYS_ORDNANCE_ENERGY`]) |

mod muzzle_flash;
pub use muzzle_flash::MuzzleFlash;
pub use ordnance_effect::OrdnanceEffect;

use sta_core::Fixed;
use sta_odf::Odf;

use crate::def::{A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ShotFlare, ShotLight, ShotLook, ClassLabel, FireArc, Lookup, ResourceWeaponDef, TargetMaskDef, ToHitDef, WeaponBaseDef, WeaponDef, WeaponKind};
use crate::odf::{numbered, stem, Reader};
use crate::Warning;

mod ordnance_effect;
pub(crate) mod specials;

use specials::{AREA_LAUNCHER_TARGETS, a1_special, a2_special, fleet_cloak, fleet_special, hit_condition, is_area_launcher, regeneration_rate};

/// Whether the hooks' cannon class (`cannonimp`) reloads by its numbered delays, one after the other
/// ([`WeaponDef::cannon_cycle`]). A point defence has a switch of its own (`point_defense_cycles`).
pub fn cannons_run_their_delays(profile: crate::Profile) -> bool {
    use crate::Profile;
    match profile {
        // The class has a shot-delay routine of its own in every hook (read from the hooks, static; Roots measured
        // too). That the 3.x hook leaves the engine's general routine alone concerns the other weapons only.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // They have neither the class nor the keys (read from the executables, static).
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        // Ours: as Fleet Operations.
        Profile::Native => true,
    }
}

/// Ordnance classes that are drawn as a beam rather than flown.
pub const BEAM_CLASSES: &[&str] = &["phaser", "utribeam", "unibeam", "pdlbeam", "holding_bm", "tractor_bm"];

/// The ordnance classes whose beam runs the engine's own beam update, whose hull impact the Fleet Operations hooks
/// replace by the ordnance's `explosionHit` (read from the hooks, static). Lower case.
pub const HOOK_IMPACT_BEAM_CLASSES: &[&str] = &["phaser", "unibeam", "beam", "plasmaoverdrive", "warpcoreoverload", "remodulation", "psychonicblast"];

/// The probe torpedo's ordnance class.
pub const PROBE_CLASS: &str = "probetorpedo";
/// A probe's `rangeScan` when absent (read from the executable, static).
const PROBE_SCAN_DEFAULT: f64 = 200.0;

/// Ordnance classes of the torpedoes that fly under `ordnance_flight` (a seeking launch phase,
/// then a straight run at the target; read from the executable, static). The plasma cannon and
/// the chain pulsar share their control but have a flight of their own and are not covered.
pub const TORPEDO_CLASSES: &[&str] = &["photontorpedo", "polerontorpedo", "shieldremovingtorpedo"];

/// The Fleet Operations hooks' own torpedo class. Its shots run the engine's stock missile routine
/// (the hooks build its class on the missile's init, control and flight; read from the hooks, static).
pub const UNI_TORPEDO_CLASS: &str = "unitorpedo";

/// The Armada II engine's plain missile class, the base of its torpedoes: its shots run the same
/// missile routine as theirs, flight and shield contact (read from the executable, static; the Fleet
/// Operations hooks leave it unpatched). Armada I is not established and keeps it unflown.
pub const MISSILE_CLASS: &str = "missile";

/// Whether a shot of ordnance class `class` (lower case) flies under `ordnance_flight` in `profile`:
/// one of [`TORPEDO_CLASSES`], [`MISSILE_CLASS`] in the Armada II family, or [`UNI_TORPEDO_CLASS`]
/// where a Fleet Operations hook defines it.
pub fn flies_as_torpedo(profile: crate::Profile, class: &str) -> bool {
    TORPEDO_CLASSES.contains(&class)
        || (profile.is_armada2() && class == MISSILE_CLASS)
        || (profile.has_fo_hook() && class == UNI_TORPEDO_CLASS)
}

/// The ordnance class of a mining beam (freighters' and orbital stations').
pub const MINING_BEAM_CLASS: &str = "minebm";

/// The ordnance classes the Armada II engine draws as a model beam: the `shotGeometry` model at the firing hardpoint,
/// +z toward the beam's end, scaled `(radiusScale, radiusScale, length / lengthScale)` (read from the executable,
/// static; the same in FO 3.x, FO 4 and Roots, whose hooks do not touch the drawing). The mining beam, the tractor beam,
/// the holding beam and the hologram generator's ordnance; and (#2334) the Borg bore, the technology assimilation beam,
/// the resource extraction beam and the shield disruptor's beam, which end on their target's centre.
pub const MODEL_BEAM_CLASSES: &[&str] = &[
    MINING_BEAM_CLASS, "tractor_bm", "holding_bm", "hologenerator",
    "borgbore", "tech_assim_beam", "resourceextractionbeam", "shield_disruptor",
];

/// The Borg bore's ordnance class.
const BORG_BORE_CLASS: &str = "borgbore";

/// A model beam's `lengthScale` when its ordnance leaves the key out: the class default of every model beam class but
/// the Borg bore (read from the executable, static; the same in the Armada II family).
pub const MODEL_BEAM_DEFAULT_LENGTH_SCALE: f64 = 5.0;

/// A model beam's `radiusScale` when its ordnance leaves the key out (read from the executable, static; as
/// [`MODEL_BEAM_DEFAULT_LENGTH_SCALE`]).
pub const MODEL_BEAM_DEFAULT_RADIUS_SCALE: f64 = 2.5;

/// The Borg bore's `lengthScale` and `radiusScale` when its ordnance leaves the keys out: zero, as its class never sets
/// them (read from the executable, static; the Armada II family). Drawn as nothing.
pub const BORG_BORE_DEFAULT_SCALE: f64 = 0.0;

/// The drawn size of a model beam ([`MODEL_BEAM_CLASSES`]): its ordnance's `radiusScale` and `lengthScale`. The Armada
/// II family draws all eight classes so and takes the class default for an absent key (the Borg bore's is zero, the
/// others' [`MODEL_BEAM_DEFAULT_RADIUS_SCALE`] and [`MODEL_BEAM_DEFAULT_LENGTH_SCALE`]); a value of zero or below is kept
/// as given, no class clamps it (read from the executable, static). Armada I and Native draw the mining beam only, take
/// one for an absent key (Armada I's class defaults were not read) and replace a value of zero or below by it (as before;
/// not measured). `family`: the Armada II family's rules apply (not Armada I compatible content).
fn model_beam_scale(o: &mut Reader<'_>, class: Option<&str>, family: bool) -> Option<crate::def::ShotScale> {
    let class = class.filter(|c| MODEL_BEAM_CLASSES.contains(c))?;
    if !family && class != MINING_BEAM_CLASS {
        return None;
    }
    let (radius, length) = match (family, class == BORG_BORE_CLASS) {
        (false, _) => (1.0, 1.0),
        (true, true) => (BORG_BORE_DEFAULT_SCALE, BORG_BORE_DEFAULT_SCALE),
        (true, false) => (MODEL_BEAM_DEFAULT_RADIUS_SCALE, MODEL_BEAM_DEFAULT_LENGTH_SCALE),
    };
    let read = |o: &mut Reader<'_>, key: &str, default: f64| {
        let v = o.num(key);
        if family { v.unwrap_or(default) } else { v.filter(|v| *v > 0.0).unwrap_or(default) }
    };
    let radius = read(o, "radiusScale", radius);
    let length = read(o, "lengthScale", length);
    Some(crate::def::ShotScale { radius: Fixed::from_f64(radius), length: Fixed::from_f64(length) })
}

/// Roots sends the yield straight to the bank only for an explicitly zero
/// mining-beam sprite duration (static, #1786). Missing and invalid keys stay absent.
pub(crate) fn direct_mining_credit(profile: crate::Profile, weapon: &WeaponDef) -> bool {
    profile == crate::Profile::Fo4
        && weapon.class.0 == MINING_BEAM_CLASS
        && weapon.look.sprite_duration == Some(0.0)
}

/// Index into `unit.hardpoints` of the mining weapon a miner uses on a node of resource `slot`:
/// weapon slot 1 for dilithium, slot 2 for any other resource, chosen by weapon index, not by
/// key (read from the executable, static). A chosen slot without a mining beam falls back to the
/// first mining beam, so one-beam units and mods are unchanged; `None` when there is none.
pub fn mining_hardpoint(db: &crate::ContentDb, unit: &crate::UnitDef, slot: usize) -> Option<usize> {
    let mines = |i: usize| {
        unit.hardpoints.get(i).and_then(|hp| db.weapon(hp.weapon.key)).is_some_and(|w| w.class.0 == MINING_BEAM_CLASS)
    };
    let want = usize::from(slot != crate::resources::DILITHIUM);
    if mines(want) { Some(want) } else { (0..unit.hardpoints.len()).find(|&i| mines(i)) }
}

/// Weapon classes that shoot down ordnance.
const POINT_DEFENCE: &[&str] = &["ordnancedefenseweapon", "pointdefenselaser"];
/// The stock engines' own cloaking device classes.
const STOCK_CLOAK_CLASSES: &[&str] = &["cloakingdevice", "phasecloakdevice"];
/// Weapon classes that take the special energy their ordnance names, not their own `specialEnergyCost`, when they go
/// off (Armada II family; read from the executables, static; `cannonimp` from the hooks). A cloak, point defence,
/// regeneration, a nebula or wormhole generator and the like pay their own. Armada I was not compared.
const PAYS_ORDNANCE_ENERGY: &[&str] = &[
    "cannon", "cannonimp", "launcher", "areacannon", "areamissile", "toggleweapon", "hologen_weapon", "minelayer",
    "transriftweapon", "transwarpconduit",
];
/// Every cloaking device class, the Fleet Operations hook's included.
const CLOAK_CLASSES: &[&str] = &["cloakingdevice", "phasecloakdevice", "cloakingdeviceimp"];

/// How a weapon class takes `toggle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToggleClass {
    /// The ODF chain's value; off when no definition sets it (the root class is zeroed).
    Read,
    /// The ODF chain's value; on when no definition sets it (the class's own template).
    ReadDefaultOn,
    /// On whatever the ODF says: the class sets it after the read.
    ForcedOn,
}

impl ToggleClass {
    /// The Armada II family's classes (read from the executables, static). Armada I's list is the
    /// same without `rangedobjectaffector`, `speed_boost` and `hologen_weapon`, classes it does not
    /// have, so one list serves every game (read from the executable, static).
    fn of(class: &str) -> ToggleClass {
        match class {
            "wormholegen" => ToggleClass::ReadDefaultOn,
            "cloakingdevice" | "phasecloakdevice" | "detectcloak" | "rangedobjectaffector" | "reflectweapon"
            | "regeneration" | "speed_boost" | "toggleweapon" | "hologen_weapon" => ToggleClass::ForcedOn,
            _ => ToggleClass::Read,
        }
    }

    fn resolve(self, authored: Option<bool>) -> bool {
        match self {
            ToggleClass::Read => authored.unwrap_or(false),
            ToggleClass::ReadDefaultOn => authored.unwrap_or(true),
            ToggleClass::ForcedOn => true,
        }
    }
}

/// Seconds to engage and to disengage a cloak whose ODF sets no `effectTimer`: the engines'
/// parameter default for the cloak classes (read from the executable, static).
const CLOAK_EFFECT_TIMER_DEFAULT: f64 = 10.0;

/// `unsafeCloakDistance` of a stock cloaking device whose ODF sets none: the device class's
/// constructor default, unchanged in Roots (read from the executable, static). Nonzero, so a
/// Roots device without the key drops the shields while cloaking.
const UNSAFE_CLOAK_DISTANCE_DEFAULT: f64 = 400.0;

/// Armada I's restricted fire arc: a horizontal wedge about the bow bounded by
/// `forward ± slope x right`, so a half-angle of `atan(slope)`, about 30 degrees. A fixed
/// engine value, not read from data; Armada I has no `fireArc` key (read from the
/// executable, static).
pub(crate) const A1_RESTRICTED_ARC_SLOPE: f64 = 0.58;

/// Shield points per second a shield-inversion ordnance drains when its ODF sets no
/// `drainRate`: the class reader's literal default in every engine (read from the
/// executable, static).
const SHIELD_INVERSION_DRAIN_DEFAULT: f64 = 10.0;

/// Half-width in radians of a restricted arc whose ODF sets no `fireArc`, in the Armada II
/// engines (stock, Fleet Operations, Roots): the weapon class reader's literal default,
/// not inherited from the parent class (read from the executable, static).
pub(crate) const A2_FIRE_ARC_DEFAULT: f64 = 0.58;

/// An arc no target passes: an authored `fireArc` of zero or less (or one that is not a
/// number, which the engines read as zero) never fires, because the engines' arc test is a
/// strict `angle < fireArc` (read from the executable, static). A dot product never exceeds one.
pub(crate) const CLOSED_ARC: FireArc = FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot: Fixed::from_int(2) };

/// An Armada II arc every target passes: an authored `fireArc` above pi, which the engines'
/// strict `angle < fireArc` passes at every angle up to pi (read from the executable, static).
/// A cosine is never below minus one.
pub(crate) const OPEN_ARC: FireArc = FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot: Fixed::from_int(-2) };

/// Armada I's restricted arc: `cos(atan(slope)) = 1 / sqrt(1 + slope^2)`. Only correctly
/// rounded operations (multiply, add, square root, divide), so every platform gets the same
/// bits; libm's `cos` and `atan` carry no such promise.
pub(crate) fn a1_restricted_arc() -> FireArc {
    let s = A1_RESTRICTED_ARC_SLOPE;
    FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot: Fixed::from_f64(1.0 / (1.0 + s * s).sqrt()) }
}

/// An arc ahead of the mount, `half` radians either side.
pub(crate) fn fire_arc(half: f64) -> FireArc {
    FireArc {
        dir: (Fixed::ZERO, Fixed::ONE),
        // Loader-only trigonometry; `ContentDb::hash` catches a platform
        // whose cosine differs in the last bit.
        min_dot: Fixed::from_f64(half.min(std::f64::consts::PI).cos()),
    }
}

/// A signed number, `None` when the key is absent or not a number (the latter warns).
fn signed(r: &mut Reader, key: &str) -> Option<Fixed> {
    r.num(key).map(Fixed::from_f64)
}

/// `key` with its table rows (`"name" value`). `None` when the key is absent.
///
/// Rows may follow the base value on the key's own line; a row without a number counts as zero and a name
/// given twice keeps its last value (the Armada II engine's reader, which the hooks share, takes each quoted name in the
/// value's text, then a number or zero; read from the executable, static; Armada I's is not read and taken as the same).
/// A value that is one quoted text and nothing else is a base value, not a row.
pub(crate) fn lookup(r: &mut Reader, key: &str) -> Option<Lookup> {
    let raw = r.odf.raw(key)?.trim();
    let own_line = raw.find('"').filter(|&at| at > 0 || raw[1..].split_once('"').is_some_and(|(_, value)| !value.trim().is_empty()));
    let base = match own_line {
        Some(at) => row_number(&raw[..at]).unwrap_or(Fixed::ZERO),
        None => signed(r, key).unwrap_or(Fixed::ZERO),
    };
    let mut rows = Vec::new();
    let odf = r.odf;
    for line in own_line.map(|at| &raw[at..]).into_iter().chain(odf.rows(key)) {
        let mut fields = line.split('"').skip(1);
        while let (Some(name), Some(value)) = (fields.next(), fields.next()) {
            let name = name.trim().to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            let value = row_number(value).unwrap_or_else(|| {
                r.warnings.push(Warning::new(r.file, format!("{key} row \"{name}\" has no number; read as 0")));
                Fixed::ZERO
            });
            match rows.iter_mut().find(|(known, _): &&mut (std::sync::Arc<str>, Fixed)| **known == *name) {
                Some(row) => row.1 = value,
                None => rows.push((std::sync::Arc::<str>::from(name), value)),
            }
        }
    }
    Some(Lookup { base, rows: rows.into() })
}

/// The number a table value starts with.
fn row_number(text: &str) -> Option<Fixed> {
    let value = sta_odf::leading_number(text)?.0.parse::<f64>().ok().filter(|v| v.is_finite())?;
    Some(Fixed::from_f64(value.clamp(-1.0e9, 1.0e9)))
}

/// As [`lookup`], kept only when the key has rows.
fn rows_only(r: &mut Reader, key: &str) -> Option<Lookup> {
    lookup(r, key).filter(|l| !l.rows.is_empty())
}

fn damage_controls(r: &mut Reader) -> Option<Box<crate::def::WeaponDamageControls>> {
    let can_damage_shields = r.flag("canDamageShields").unwrap_or(true);
    let can_damage_hull = r.flag("canDamageHull").unwrap_or(true);
    let mut modifier = |key| {
        let base = Fixed::from_f64(r.num(key).filter(|value| *value >= 0.0).unwrap_or(1.0));
        let mut rows = Vec::new();
        for line in r.odf.raw(key).into_iter().chain(r.odf.rows(key)) {
            // FleetOps lookup rows can follow the fallback on the same line.
            let mut fields = line.split('"').skip(1);
            while let (Some(name), Some(value)) = (fields.next(), fields.next()) {
                let name = name.trim();
                let value = value.split_whitespace().next().and_then(|number| {
                    number.trim_end_matches(';').trim_end_matches(['f', 'F']).parse::<f64>().ok()
                }).filter(|value| value.is_finite() && *value >= 0.0).unwrap_or(1.0);
                if !name.is_empty() {
                    rows.push((name.to_ascii_lowercase().into(), Fixed::from_f64(value.min(1.0e9))));
                }
            }
        }
        Lookup { base, rows: rows.into() }
    };
    let shield = modifier("shieldDamageModifier");
    let hull = modifier("hullDamageModifier");
    let stock = |table: &Lookup| table.base == Fixed::ONE && table.rows.is_empty();
    (!(can_damage_shields && can_damage_hull && stock(&shield) && stock(&hull))).then(|| {
        Box::new(crate::def::WeaponDamageControls { can_damage_shields, can_damage_hull, shield, hull })
    })
}

/// The 3.x hook reads the boarding-subtract flag under this spelling; the Evolution and Roots
/// hooks read `boardingCrewSubtract` (read from the hooks, static).
const FO3_BOARDING_SUBTRACT: &str = "boardingCrewSubstract";

fn uni_ordnance(r: &mut Reader, profile: crate::Profile) -> Option<Box<crate::def::UniOrdnanceDef>> {
    let damage_mode = r.odf.i64("damageMode").and_then(|mode| i32::try_from(mode).ok()).unwrap_or(0);
    let rolls = r.odf.i64("affectedSystems").unwrap_or(0).clamp(0, i64::from(u16::MAX)) as u16;
    if damage_mode == 0 && rolls == 0 { return None; }
    let effects = ["disableWeapons", "disableEngines", "disableShields", "disableLifeSupport", "disableSensors",
        "drainCrew", "drainShield", "drainSpecialEnergy", "drainHull", "extraWeapon", "boarding"].map(|name| {
        (lookup(r, &format!("{name}Percent")).unwrap_or_default(), lookup(r, &format!("{name}Time")).unwrap_or_default())
    });
    Some(Box::new(crate::def::UniOrdnanceDef {
        damage_mode,
        rolls,
        effects,
        // Signed: a negative rate gives back instead of taking (see the sim's drain).
        drain_rates: ["drainCrewRate", "drainShieldRate", "drainSpecialEnergyRate", "drainHullRate"]
            .map(|key| signed(r, key).unwrap_or(Fixed::ZERO)),
        extra_weapon: r.text("extraWeapon").map(|name| stem(&name)).filter(|name| !name.is_empty() && name != "null"),
        // The 3.x hook reads no `extraWeaponTimerReset`: a re-hit always keeps the longer of the
        // remaining and the new time, as the key's default does (read from the hook, static).
        extra_timer_reset: profile == crate::Profile::Fo3 || r.flag("extraWeaponTimerReset").unwrap_or(true),
        // An int: one party of that many crew (read from the hooks, static).
        boarding_rate: Fixed::from_int(r.num("boardingRate").filter(|v| v.is_finite())
            .map_or(0, |v| v.trunc().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32)),
        boarding_subtract: r.flag(if profile == crate::Profile::Fo3 { FO3_BOARDING_SUBTRACT } else { "boardingCrewSubtract" })
            .unwrap_or(false),
    }))
}

/// Interned rows of one weapon lookup table.
type LookupRows = std::sync::Arc<[(std::sync::Arc<str>, Fixed)]>;

/// Shares equal tables and names between weapons (CON-54): an ordnance is read
/// once per weapon that fires it, and Fleet Operations pastes the same table
/// into thousands of files.
#[derive(Default)]
pub(crate) struct LookupPool {
    names: std::collections::HashSet<std::sync::Arc<str>>,
    tables: std::collections::HashSet<LookupRows>,
}

impl LookupPool {
    pub fn share(&mut self, b: &mut WeaponBaseDef) {
        let tables = [&mut b.hit_chance, &mut b.damage_base, &mut b.damage_variance, &mut b.damage_threshold, &mut b.shield_crew_modifier, &mut b.hull_crew_modifier];
        for l in tables.into_iter().flatten() {
            if let Some(shared) = self.tables.get(&*l.rows) {
                l.rows = std::sync::Arc::clone(shared);
                continue;
            }
            let rows: Vec<_> = l.rows.iter().map(|(name, v)| {
                let name = match self.names.get(&**name) {
                    Some(n) => std::sync::Arc::clone(n),
                    None => {
                        self.names.insert(std::sync::Arc::clone(name));
                        std::sync::Arc::clone(name)
                    }
                };
                (name, *v)
            }).collect();
            l.rows = rows.into();
            self.tables.insert(std::sync::Arc::clone(&l.rows));
        }
    }
}

/// The weapon's own base keys (CON-54).
fn weapon_base(r: &mut Reader) -> WeaponBaseDef {
    WeaponBaseDef {
        hit_chance: lookup(r, "hitChance"),
        to_hit: ToHitDef {
            stop_to_hit: signed(r, "stopToHitModifier"),
            to_hit_stop: signed(r, "toHitStopModifier"),
            impulse_to_hit: signed(r, "impulseToHitModifier"),
            to_hit_impulse: signed(r, "toHitImpulseModifier"),
            warp_to_hit: signed(r, "warpToHitModifier"),
            to_hit_warp: signed(r, "toHitWarpModifier"),
            slow_to_hit: signed(r, "slowToHitModifier"),
            to_hit_slow: signed(r, "toHitSlowModifier"),
        },
        targets: TargetMaskDef {
            enemy_craft: r.flag("targetEnemyCraft"),
            enemy_buildings: r.flag("targetEnemyBuildings"),
            allied_craft: r.flag("targetAlliedCraft"),
            allied_buildings: r.flag("targetAlliedBuildings"),
            enemy_planets: r.flag("targetEnemyPlanets"),
            enemy_planets_only: r.flag("targetEnemyPlanetsOnly"),
            location: r.flag("targetLocation"),
            ai_location: r.flag("AItargetLocation"),
        },
        need_target: r.flag("needTarget"),
        beneficial: r.flag("beneficial"),
        switch_to_attack: r.flag("switchToAttack"),
        cloak_enable: r.flag("cloakEnable"),
        warp_enable: r.flag("warpEnable"),
        special: r.flag("special"),
        crew_affects_weapon_delay: r.flag("crewAffectsWeaponDelay"),
        ignore_valid_as_target: r.flag("ignoreValidAsTarget"),
        regular_weapon_delay: signed(r, "regularWeaponDelay"),
        ..WeaponBaseDef::default()
    }
}

/// The ordnance's base keys into `b` (CON-54).
fn ordnance_base(o: &mut Reader, b: &mut WeaponBaseDef) {
    b.damage_base = rows_only(o, "damageBase");
    b.damage_variance = rows_only(o, "damageVariance");
    b.damage_threshold = rows_only(o, "damageThreshold");
    b.shield_crew_modifier = rows_only(o, "shieldCrewModifier");
    b.hull_crew_modifier = rows_only(o, "hullCrewModifier");
    b.ignore_shield = o.flag("ignoreShield");
    b.force_invalidate_target = o.flag("forceInvalidateTarget");
    b.can_attack_stations = o.flag("canAttackStations");
    b.special_value = signed(o, "specialValue");
    b.shield_duration = signed(o, "shieldDuration");
    b.omega_turn = signed(o, "omegaTurn");
    b.seek_time = signed(o, "seekTime");
    b.shot_accel = signed(o, "shotAccel");
    b.detect_radius = signed(o, "detectRadius");
    b.travel_time_fraction = signed(o, "travelTimeFraction");
}

/// A finite, non-negative number (the look keys are sizes and times); anything else reads as absent.
fn look_num(r: &mut Reader, key: &str) -> Option<f32> {
    r.num(key).filter(|v| v.is_finite() && *v >= 0.0).map(|v| v as f32)
}

/// Whether a micro-organism drain and a psionic disruption beam draw their `particleArt` on the target.
fn draws_held_model(profile: crate::Profile) -> bool {
    match profile {
        // Read from the executables, static.
        crate::Profile::Sta2Classic | crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 => true,
        // Armada I: not read whether its micro-organism drain draws it; it has no psionic disruption beam.
        crate::Profile::Sta1Classic => false,
        // Ours.
        crate::Profile::Native => false,
    }
}

/// The ordnance look keys (see [`ShotLook`]). Read from data (key presence); the classes
/// that read `travelTimeFraction` and the flare keys, and their defaults, are read from the
/// executable, static.
fn shot_look(o: &mut Reader, class: &str, profile: crate::Profile) -> ShotLook {
    let light = ShotLight::colour_of(o.odf).map(|color| ShotLight {
        color,
        falloff_start: look_num(o, "lightFalloffStart").unwrap_or(ShotLight::DEFAULT_FALLOFF_START),
        falloff_range: look_num(o, "lightFalloffRange").unwrap_or(ShotLight::DEFAULT_FALLOFF_RANGE),
    });
    let travel_time_fraction = BEAM_CLASSES.contains(&class).then(|| {
        if profile == crate::Profile::Sta1Classic {
            // Armada.exe Beam::vf17 uses the same tenth for growth and retraction.
            ShotLook::DEFAULT_TRAVEL_TIME_FRACTION
        } else {
            look_num(o, "travelTimeFraction").unwrap_or(ShotLook::DEFAULT_TRAVEL_TIME_FRACTION)
        }
    });
    ShotLook {
        // Every ordnance class reads it under a hook; the reader is clamped to non-negative sizes like the other look keys.
        drawn_as: None,
        impact_size_factor: profile.has_fo_hook().then(|| look_num(o, "explosionSizeFactor").unwrap_or(ShotLook::DEFAULT_IMPACT_SIZE_FACTOR)),
        impact_sprite: if profile.has_fo_hook() { o.text("explosionSprite") } else { None },
        impact_duration: profile.has_fo_hook().then(|| look_num(o, "explosionDuration").unwrap_or(ShotLook::DEFAULT_IMPACT_DURATION)),
        override_visual: (class == "override").then(|| crate::def::OverrideVisual {
            art: o.text("particleArt"),
            owner: look_num(o, "ownerSystemDuration").unwrap_or(0.0),
            between: look_num(o, "timeBetweenSystems").unwrap_or(0.0),
            target: (!profile.is_armada2()).then(|| look_num(o, "targetSystemDuration").unwrap_or(0.0)),
        }),
        held_model: if ["micro", "psidisrupt"].contains(&class) && draws_held_model(profile) { o.text("particleArt") } else { None },
        commando_fall: (class == "klingoncommandoteam").then(|| {
            let mut signed = |key: &str| o.num(key).filter(|v| v.is_finite()).map_or(0.0, |v| v as f32);
            crate::def::CommandoFall {
                stay: signed("stayDuration"),
                fall: signed("fallDuration"),
                fall_rate: signed("fallRate"),
                rotation_rate: signed("rotationRate"),
            }
        }),
        roll_rate: (class == "nanitesordnance").then(|| {
            o.num("rollRate").filter(|v| v.is_finite()).map_or(ShotLook::DEFAULT_ROLL_RATE, |v| v as f32)
        }),
        shield_geometry: o.text("shieldGeometryName"),
        // Read from the executables, static: only the Roots engine compares the key before it lights the craft.
        chant_glow_off: match profile {
            crate::Profile::Fo4 => look_num(o, "TurnModifier") == Some(ShotLook::CHANT_GLOW_OFF),
            crate::Profile::Sta1Classic | crate::Profile::Sta2Classic | crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Native => false,
        },
        sprite: o.text("sprite"),
        geometry: o.text("shotGeometry"),
        // Kept below zero as well: that is not a missing key.
        sprite_duration: o.num("spriteDuration").filter(|v| v.is_finite()).map(|v| v as f32),
        radius: look_num(o, "Radius"),
        length: look_num(o, "Length"),
        life_span: look_num(o, "lifeSpan"),
        travel_time_fraction,
        flare: (class == "phaser").then(|| ShotFlare {
            sprite: o.text("flareSprite").unwrap_or_else(|| ShotFlare::DEFAULT_SPRITE.to_owned()),
            // Armada I has no such key and draws the default flare (read from the executable, static).
            radius_multiplier: if profile == crate::Profile::Sta1Classic {
                ShotFlare::DEFAULT_RADIUS_MULTIPLIER
            } else {
                look_num(o, "flareRadiusMultiplier").unwrap_or(ShotFlare::DEFAULT_RADIUS_MULTIPLIER)
            },
        }),
        light,
    }
}

/// The definition of weapon `name`, and the arc its hardpoints are limited to.
pub fn weapon_def(name: &str, odf: &Odf, ordnance: Option<&Odf>, warnings: &mut Vec<Warning>) -> (WeaponDef, Option<FireArc>) {
    weapon_def_with_a1(name, odf, ordnance, false, warnings)
}

/// Decode only for an A1-provenance load. Generic A2 launch classes are not
/// enough to identify these specials; the ordnance class is authoritative.
pub(crate) fn weapon_def_with_a1(name: &str, odf: &Odf, ordnance: Option<&Odf>, a1: bool, warnings: &mut Vec<Warning>) -> (WeaponDef, Option<FireArc>) {
    weapon_def_for_profile(name, odf, ordnance, crate::Profile::Native, a1, warnings)
}

/// Authored point defence cycles are all-or-nothing. In particular, a
/// hole must not turn the prefix before it into a rapid repeating burst.
/// Keep weapons without numbered fields on their existing profile path.
fn interception_cycle(odf: &Odf) -> Result<Option<crate::def::CannonCycleDef>, ()> {
    let mut delays = Vec::new();
    let mut seen = 0u64;
    let number = |key: &str| {
        let text = odf.str(key).ok_or(())?.trim().trim_end_matches(';').trim();
        let value = text.parse::<f64>().map_err(|_| ())?;
        if value.is_finite() && value >= 0.0 { Ok(value) } else { Err(()) }
    };
    for key in odf.keys() {
        let Some(prefix) = key.get(..9) else { continue };
        if !prefix.eq_ignore_ascii_case("shotDelay") { continue; }
        let suffix = &key[9..];
        if suffix.is_empty() || !suffix.as_bytes()[0].is_ascii_digit() { continue; }
        let index = suffix.parse::<usize>().map_err(|_| ())?;
        if index >= 64 || seen & (1 << index) != 0 { return Err(()); }
        seen |= 1 << index;
        delays.resize(delays.len().max(index + 1), 0);
        delays[index] = sta_core::seconds_to_ticks(number(key)?);
    }
    if delays.is_empty() { return Ok(None); }
    if seen.count_ones() as usize != delays.len() { return Err(()); }
    let optional = |key: &str| if odf.raw(key).is_some() { number(key) } else { Ok(0.0) };
    let repeat = optional("saveFireCyclePoint")?;
    if repeat.fract() != 0.0 || repeat >= delays.len() as f64 { return Err(()); }
    Ok(Some(crate::def::CannonCycleDef {
        delays, repeat_at: repeat as usize,
        ready_idle_reset: sta_core::seconds_to_ticks(optional("shotCycleResetTime")?),
    }))
}

pub(crate) fn weapon_def_for_profile(name: &str, odf: &Odf, ordnance: Option<&Odf>, profile: crate::Profile, a1_compat: bool, warnings: &mut Vec<Warning>) -> (WeaponDef, Option<FireArc>) {
    let a1 = profile == crate::Profile::Sta1Classic || a1_compat;
    let a2 = profile.is_armada2() && !a1_compat;
    let file = format!("{}.odf", stem(name));
    let own = odf.class_label().unwrap_or("").trim().to_ascii_lowercase();
    let ord_class = ordnance.and_then(|o| o.class_label()).map(|c| c.trim().to_ascii_lowercase());
    let kind = if POINT_DEFENCE.contains(&own.as_str()) {
        WeaponKind::PointDefence
    } else {
        match &ord_class {
            Some(c) if !BEAM_CLASSES.contains(&c.as_str()) => WeaponKind::Projectile,
            _ => WeaponKind::Beam,
        }
    };
    let class = ord_class.as_deref().filter(|c| !c.is_empty()).unwrap_or(&own).to_owned();
    let mut d = WeaponDef::new(name.trim().trim_end_matches(".odf"), &class, kind);
    d.class = ClassLabel::new(&class);
    d.launcher = ClassLabel::new(&own);
    d.raw = std::sync::Arc::new(odf.clone());
    // The replacement weapon class exists in the Fleet Operations hooks only: Armada I and stock
    // Armada II have no such class and read none of its `replacement*` keys, so they are ignored on
    // purpose there (read from the executables and hooks, static). Native keeps the class.
    if profile.has_fo_hook() || profile == crate::Profile::Native {
        d.replace = crate::lifecycle::replace_def(odf);
    }

    let mut r = Reader { odf, file: &file, warnings };
    d.ammunition_cost = crate::ammunition::read_costs(&mut r, profile);
    d.custom_arc = crate::fire_arcs::CustomArc::read(&mut r);
    if !a1 {
        d.damage_controls = damage_controls(&mut r);
    }
    d.resupply_filter = (own == "resupplyweapon").then(|| crate::ammunition::TargetFilter::read(&mut r));
    // An absent `range` or `shotDelay` takes the weapon class's built-in root value in the Armada
    // II family (read from the executable, static; the Evolution and Roots hooks replace the
    // shot-delay getter, not the root). Armada I is paused and Native keeps zero.
    d.range = if a2 && odf.raw("range").is_none() { Fixed::from_int(WEAPON_RANGE_DEFAULT) } else { r.fixed("range") };
    let absent_delay = if a2 { sta_core::seconds_to_ticks(WEAPON_SHOT_DELAY_DEFAULT) } else { 0 };
    // Numbered `shotDelay#` keys exist only in the Fleet Operations hooks, and only their cannon class reads
    // them, for its cycle (`cannon_cycle`); every other weapon has the plain key alone. A cannon keeps the plain
    // delay beside the cycle: it alone times the first shot, one second when absent (read from the executables and
    // the hooks, static; the first shot measured in Roots).
    d.refire = match numbered(odf, "shotdelay").first() {
        // Ours: any weapon without the plain key takes its first number.
        Some((n, _)) if profile == crate::Profile::Native && odf.raw("shotDelay").is_none() => r.ticks(&format!("shotDelay{n}")),
        _ if odf.raw("shotDelay").is_some() => r.ticks("shotDelay"),
        _ => absent_delay,
    };
    if kind == WeaponKind::PointDefence && !a1 {
        match interception_cycle(odf) {
            Ok(cycle) => d.cannon_cycle = cycle,
            Err(()) => {
                r.warnings.push(Warning::new(r.file, "invalid point defence cycle, using plain shotDelay"));
                // Never use a stray numbered entry as the fallback.
                if odf.raw("shotDelay").is_none() { d.refire = absent_delay; }
                d.cannon_cycle = Some(crate::def::CannonCycleDef {
                    delays: vec![d.refire], repeat_at: 0, ready_idle_reset: 0,
                });
            }
        }
    }
    d.fire_sound = r.text("fireSound");
    let cloak_class = CLOAK_CLASSES.contains(&own.as_str());
    d.effect_ticks = match r.num("effectTimer") {
        None if cloak_class => sta_core::seconds_to_ticks(CLOAK_EFFECT_TIMER_DEFAULT),
        _ => r.ticks("effectTimer"),
    };
    // A plain cloaking device never reads `energyDrainRate`: only the phase cloak (and the Fleet
    // Operations cloak, which derives from it) drains while cloaked (read from the executable, static).
    d.energy_drain = if own == "cloakingdevice" { Fixed::ZERO } else { r.fixed("energyDrainRate") };
    d.energy_cost = r.fixed("specialEnergyCost");
    let own_energy_cost = d.energy_cost;
    // Roots' object constructor engages a cloaking device whose `stepSize` raw bits are zero; an absent key is
    // the default 0.1. It finds the device by a type test the Fleet Operations cloak class passes too, since the
    // Roots hook derives that class from the stock device (read from the executable and the hook, static).
    d.cloak_when_built = profile == crate::Profile::Fo4
        && CLOAK_CLASSES.contains(&own.as_str())
        && odf.raw("stepSize").and_then(|v| v.trim().parse::<f32>().ok()).is_some_and(|v| v.to_bits() == 0);
    // Roots' stock devices drop the shields only with a nonzero `unsafeCloakDistance` (read from the
    // executable, static); no other engine reads the key. Absent, the device's class default applies.
    d.cloak_keeps_shields = profile == crate::Profile::Fo4
        && STOCK_CLOAK_CLASSES.contains(&own.as_str())
        && r.num("unsafeCloakDistance").unwrap_or(UNSAFE_CLOAK_DISTANCE_DEFAULT) == 0.0;
    // `STA64_duration`: seconds the weapon stays active, for kinds whose ordnance
    // gives none (point defence). Overrides the ordnance's `lifespan`.
    let own_duration = r.num("STA64_duration").filter(|s| *s >= 0.0).map(sta_core::seconds_to_ticks);
    // `disableWeapons` is a nebula key in the stock engines: their cloaking devices never read it
    // and always hold the craft's weapons (read from the executable, static). The Fleet Operations
    // cloak (`cloakingdeviceimp`) reads it from its hook.
    d.disable_weapons = if STOCK_CLOAK_CLASSES.contains(&own.as_str()) {
        true
    } else {
        r.flag("disableWeapons").unwrap_or(true)
    };
    // The Fleet Operations weapon keys below are read by every hook build (3.x, Evolution and
    // Roots: string and code reference in each, read from the hooks, static).
    let fo_hook = profile.has_fo_hook();
    d.preserve_status = fo_hook && r.flag("preserveStatus") == Some(true);
    if fo_hook {
        d.status_match = crate::def::StatusMatch {
            weapon_type: own.clone(),
            // Absent inherits the parent class, and the root weapon template sets 1 (read from the
            // executable, static), so an absent key and an explicit 1 compare equal.
            button_slot: odf.i64("buttonSlot").unwrap_or(1),
            ordnance: odf.str("ordName").map(|name| stem(name).trim().to_ascii_lowercase()).filter(|name| !name.is_empty()),
            affector_type: (own == "rangedobjectaffector").then(|| odf.i64("affectorType").unwrap_or(0)),
        };
    }
    if fo_hook {
        d.fleet_policy = crate::def::FleetWeaponPolicy {
            override_subsystem: r.flag("overrideSubSystem") == Some(true),
            override_cease_fire: r.flag("overrideCeaseFire") == Some(true),
            terrain_only: own == "cannonimp" && r.flag("targetTerrainOnly") == Some(true),
            shift_hardpoint: own == "cannonimp" && r.flag("HardpointShift") == Some(true),
            single_selection: r.flag("showInMultiSelect") == Some(false),
            hide_without_tech: profile == crate::Profile::Fo3 && r.flag("showOnlyIfHasTech") == Some(true),
            display_range: r.flag("showRange") == Some(true),
            visible_range: r.num("visibleRange").map(Fixed::from_f64),
            ..Default::default()
        };
    }
    // The effect bar's three keys (the hooks' weapon class reader; defaults true, false, false; the
    // parent class's value when absent, which the resolved ODF already carries).
    if fo_hook {
        d.effect_icon = crate::def::EffectIconDef {
            hidden: r.flag("showEffectIcon") == Some(false),
            negative: r.flag("hasNegativeEffectOnOwner") == Some(true),
            shown_as_effect: r.flag("showAsEffectIcon") == Some(true),
        };
    }
    // `isToggledOn`: the Fleet Operations hooks' replacement-weapon and utility-weapon (the class that also
    // carries `linkWeapon`) classes copy it into the weapon's toggle state as they build it, so it starts
    // toggled on. The state only lights the button: neither class acts on it, and nothing turns it off later.
    // No Armada I or stock Armada II reader (read from the executable and the hooks, static). Native keeps it.
    if (fo_hook || profile == crate::Profile::Native) && matches!(own.as_str(), "replaceweapon" | "utilityweapon") {
        d.starts_toggled_on = r.flag("isToggledOn").unwrap_or(false);
    }
    // `alwaysDeductValues`: the Fleet Operations hooks' cannon class only (read from the hooks, static).
    if fo_hook && own == "cannonimp" {
        d.always_deduct_values = r.flag("alwaysDeductValues").unwrap_or(false);
        d.force_audio_visual = r.flag("forceAudioVisual").unwrap_or(false);
    }
    // Banked shots: every game's cannon class reads them (read from the executables, static). The hooks' `cannonimp`
    // builds on that class but runs a timer of its own, which never banks (read from the hooks, static).
    if own == "cannon" && r.flag("saveFire").unwrap_or(false) {
        d.shot_bank = Some(crate::def::ShotBank {
            shots: r.num("maxShots").filter(|v| v.is_finite()).map_or(1, |v| v.clamp(0.0, f64::from(u32::MAX)) as u32),
            interval: sta_core::seconds_to_ticks(
                r.num("minimumShotInterval").filter(|v| v.is_finite()).map_or(crate::def::ShotBank::DEFAULT_INTERVAL, |v| v.max(0.0)),
            ),
        });
    }
    // Only a grant (`extraWeapon`, a Fleet Operations hook key) gives such a weapon to a craft that runs it.
    if fo_hook && own == "regeneration" && r.flag("special") != Some(true) {
        d.unordered_regeneration = Some(regeneration_rate(&mut r));
    }
    // `multiReqClass#`: counted by the weapon class of the Armada II family (read from the
    // executable, static).
    d.bio_pulse = (a2 && own == "biopulse").then(|| crate::bio_pulse::BioPulseDef::read(&mut r, specials::multi_ship_rows(odf)));
    d.multi_ship = a2 && odf.str("multiReqClass0").is_some_and(|s| !s.is_empty());
    if fo_hook && own == "replaceweapon" {
        d.replacement_keeps_log = r.flag("replacementRegisterAsNew") == Some(false);
        d.replacement_log_creation = odf.i64("replacementCreationType").map_or_else(Default::default, crate::def::LogOrigin::from_key);
    }
    if fo_hook && own == "cloakingdeviceimp" {
        d.fleet_cloak = Some(fleet_cloak(&mut r));
    }
    d.decloak_on_hit = r.flag("decloakOnHit").unwrap_or(false);
    // `initialShotDelayModifier`: only the Evolution and Roots hooks read it; Armada I, stock
    // Armada II and the 3.x hook ignore it (read from the executable, static). Native keeps it.
    if matches!(profile, crate::Profile::FleetOps4 | crate::Profile::Fo4 | crate::Profile::Native) {
        d.initial_shot_delay_modifier = r.num("initialShotDelayModifier").map(Fixed::from_f64);
    }
    // `ignoreShotDelayEffects`: only the Evolution and Roots hooks read it; Armada I, stock
    // Armada II and the 3.x hook have no such key (read from the executables and hooks, static).
    d.ignore_shot_delay_effects = matches!(profile, crate::Profile::FleetOps4 | crate::Profile::Fo4 | crate::Profile::Native)
        && r.flag("ignoreShotDelayEffects").unwrap_or(false);
    d.ordnance_defence = own == "ordnancedefenseweapon";
    if kind == WeaponKind::Projectile {
        d.ordnance_name = r.text("ordName").map(|name| name.trim().to_ascii_lowercase());
    }
    // Every weapon class of the Fleet Operations hooks reads `validTargets`; absent, everything is a valid target. The
    // stock engines have no such key (read from the hooks and the executables, static).
    if fo_hook || d.ordnance_defence {
        d.valid_targets = lookup(&mut r, "validTargets");
    }
    if own == "cannonimp" {
        if fo_hook && ["baseTargets", "maxExtraTargets", "usePrimaryTarget", "targetLoop", "targetSelf", "autoTargetClosest", "hitMode", "hitInvalid", "hitCloaked"]
            .into_iter().any(|key| odf.raw(key).is_some())
        {
            let mode = |name| odf.i64(name).and_then(|v| u8::try_from(v).ok()).unwrap_or(0);
            d.cannon_targets = Some(crate::def::CannonTargets {
                base: odf.i64("baseTargets").and_then(|v| i32::try_from(v).ok()).unwrap_or(1),
                extra: odf.i64("maxExtraTargets").and_then(|v| u32::try_from(v).ok()).unwrap_or(0),
                primary: r.flag("usePrimaryTarget").unwrap_or(true), repeat_targets: r.flag("targetLoop").unwrap_or(false),
                self_target: r.flag("targetSelf").unwrap_or(false), closest: r.flag("autoTargetClosest").unwrap_or(true),
                relation: mode("hitMode"), invalid: mode("hitInvalid"), cloaked: mode("hitCloaked"),
            });
        }
        let mut delays = Vec::new();
        for (expected, (index, _)) in numbered(odf, "shotdelay").into_iter().enumerate() {
            if expected != index as usize {
                break;
            }
            delays.push(r.ticks(&format!("shotDelay{index}")));
        }
        if !delays.is_empty() {
            let repeat_at = r.num("saveFireCyclePoint").and_then(|n| {
                (n.is_finite() && n >= 0.0 && n < delays.len() as f64).then_some(n as usize)
            }).unwrap_or(0);
            d.cannon_cycle = Some(crate::def::CannonCycleDef {
                delays,
                repeat_at,
                ready_idle_reset: r.ticks("shotCycleResetTime"),
            });
        }
    }
    d.activate_on_team_change = r.flag("activateOnTeamChange").unwrap_or(false);
    // Every game reads `toggle` into the weapon class (read from the executables, static).
    d.toggle = ToggleClass::of(&own).resolve(r.flag("toggle"));
    d.base = weapon_base(&mut r);
    // `hitChanceMod`: Roots' weapon constructor reads it (absent 0) in place of a stock key, and its
    // rewritten hit roll uses it; no other game has the key (read from the executables, static).
    if profile == crate::Profile::Fo4 {
        d.base.hit_chance_mode = r.num("hitChanceMod").filter(|v| v.is_finite()).map_or(0, |v| v.clamp(i32::MIN as f64, i32::MAX as f64) as i32);
    }
    // Client-only sound keys. `offSound` every engine. `speakOnAttack` (root on) and `attackSpeech` (root: not
    // `beneficial`) choose the special-weapon order's voice, and a self-destruct is never voiced on its order;
    // `eventFire` names a separating or fusing weapon's line, `eventCancel` the computer's when a fusion is
    // called off. Armada I reads none of these (read from the executables, static).
    d.sounds.off = r.text("offSound");
    if !a1 {
        d.sounds.speak_on_attack = own != "selfdestruct" && r.flag("speakOnAttack").unwrap_or(true);
        d.sounds.attack_speech = r.flag("attackSpeech").unwrap_or(d.base.beneficial != Some(true));
        d.sounds.event_fire = r.text("eventFire");
        d.sounds.event_cancel = r.text("eventCancel");
    }
    if a1 {
        // Armada II family keys with no string in Armada I (read from the executable, static).
        d.base.warp_enable = None;
        d.base.ignore_valid_as_target = None;
    }
    d.area_launcher = is_area_launcher(&own);
    let max_targets = |r: &mut Reader| r.num("maxTargets").map_or(AREA_LAUNCHER_TARGETS, |n| n.clamp(0.0, i32::MAX as f64) as u32);
    if profile.is_armada2() && let (Some(ord), Some(class)) = (ordnance, ord_class.as_deref()) {
        let ord_file = format!("{}.odf", odf.str("ordName").map(stem).unwrap_or_default());
        // A special weapon's own reader warns of a bad value.
        let mut heard = Vec::new();
        let warnings = if d.base.special == Some(true) { &mut heard } else { &mut *r.warnings };
        d.ordnance_effect = OrdnanceEffect::read(profile, ord, class, &ord_file, warnings);
    }
    // The probe torpedo is an engine class in every Armada II family game: a non-special area launcher fires one
    // at each target it hits; it scans `rangeScan` around it for `lifeSpan`. Only Roots copies `detectCloak`
    // into its scanner (read from the executables, static). The special weapon of class `minelayer` releases one free
    // probe instead (`stock_special::StockSpecial::Probe`).
    let releases = own == "minelayer" && d.base.special == Some(true);
    if profile.is_armada2() && (own == "areacannon" && d.base.special != Some(true) || releases)
        && ord_class.as_deref() == Some(PROBE_CLASS)
        && let Some(ord) = ordnance
    {
        let (scan, life, sees_cloaked) = {
            let mut o = Reader { odf: ord, file: &file, warnings: &mut *r.warnings };
            // `detectCloak` is an integer: its whole part counts.
            let sees_cloaked = profile == crate::Profile::Fo4 && ord.i64("detectCloak").is_some_and(|v| v != 0);
            let scan = o.num("rangeScan").unwrap_or(PROBE_SCAN_DEFAULT).max(0.0);
            let life = o.num("lifeSpan").map(|seconds| sta_core::seconds_to_ticks(seconds.max(0.0)));
            (Fixed::from_f64(scan.min(1.0e6)), life, sees_cloaked)
        };
        d.probe = Some(crate::def::ProbeDef {
            scan, life, sees_cloaked,
            // A released probe has no target.
            max_targets: if releases { 0 } else { max_targets(&mut r) },
            hit_condition: if releases { 0 } else { hit_condition(&mut r, &own) },
        });
    } else if profile.is_armada2() && d.area_launcher {
        d.area_volley = Some(crate::def::AreaVolley { max_targets: max_targets(&mut r), hit_condition: hit_condition(&mut r, &own) });
    }
    if profile == crate::Profile::Sta1Classic && own == "areacannon" {
        use crate::def::{A1AreaCannon, A1AreaRelation};
        // The launcher defaults to 20 hits and no stance filter (static).
        let max_targets = odf.i64("maxTargets").map_or(AREA_LAUNCHER_TARGETS, |n| n.clamp(0, i64::from(i32::MAX)) as u32);
        let relation = match odf.i64("hitCondition") {
            Some(1) => A1AreaRelation::NonEnemies,
            Some(2) => A1AreaRelation::NonAllies,
            _ => A1AreaRelation::Any,
        };
        d.a1_area_cannon = Some(A1AreaCannon { max_targets, relation });
    }

    // The resource weapon class exists in the Fleet Operations hooks only; Armada I and stock
    // Armada II have no such class (read from the executables and hooks, static).
    if own == "resourceweapon" && (fo_hook || profile == crate::Profile::Native) {
        let mut add = [Fixed::ZERO; crate::resources::SLOTS];
        for (slot, key) in crate::resources::KEYS.iter().enumerate() {
            // Signed: the Roots Tal Shiar weapons take (`addDilithium = -100`).
            if let Some(v) = r.num(&format!("add{key}")) {
                add[slot] = Fixed::from_f64(v);
            }
        }
        d.resource = Some(ResourceWeaponDef {
            add,
            crew: r.num("addCrew").map_or(Fixed::ZERO, Fixed::from_f64),
            one_time: r.flag("oneTimeMode").unwrap_or(false),
            always_player: r.flag("alwaysActivePlayer").unwrap_or(false),
            always_ai: r.flag("alwaysActiveAI").unwrap_or(false),
        });
    }

    let arc = match r.flag("restrictFireArc") {
        // Armada I reads no `fireArc`: a restricted weapon fires inside its fixed bow wedge.
        Some(true) if profile == crate::Profile::Sta1Classic => Some(a1_restricted_arc()),
        // The Armada II engines read `fireArc` with a fixed default of their own, not the parent
        // class's, and test `angle < fireArc`: zero or less never passes. Native keeps its open
        // arc for an absent or non-positive value.
        Some(true) if profile == crate::Profile::Native => r.num("fireArc").filter(|a| *a > 0.0).map(fire_arc),
        // Above pi every angle passes, a target dead astern included; exactly pi does not pass it.
        Some(true) => match if r.odf.raw("fireArc").is_some() { r.num("fireArc").unwrap_or(0.0) } else { A2_FIRE_ARC_DEFAULT } {
            half if half > std::f64::consts::PI => Some(OPEN_ARC),
            half if half > 0.0 => Some(fire_arc(half)),
            _ => Some(CLOSED_ARC),
        },
        _ => None,
    };
    // Roots keeps the event `fireEventID` names in a slot its arc test reads: resolved against the
    // events table into `rear_arc` (read from the executable, static).
    if profile == crate::Profile::Fo4 && arc.is_some() {
        d.rear_arc_event = r.text("fireEventID").map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
    }

    if let Some(ord) = ordnance {
        let mut o = Reader { odf: ord, file: &file, warnings };
        // The ordnance's `hitSound` (every engine; the special ordnance classes play it).
        d.sounds.hit = o.text("hitSound");
        d.sounds.hit_source = ord.source("hitSound").cloned();
        // `shotInfo`: every engine reads it in the ordnance class and, on a hit on a live target, triggers that
        // entry of the events table at the target with no race (read from the executables, static).
        d.sounds.shot_info = o.text("shotInfo").map(|name| name.trim().to_owned()).filter(|name| !name.is_empty());
        let impact = |reader: &mut Reader, key| reader.text(key).map(|name| stem(&name))
            .filter(|name| !name.is_empty() && name != "null");
        if fo_hook {
            d.fleet_policy.suppress_retaliation = o.flag("registerTargetHit") == Some(false);
            d.hull_impact = impact(&mut o, "explosionHit");
            d.shield_impact = impact(&mut o, "explosionShieldHit");
        }
        // Every engine runs the stock artillery class, the Fleet Operations builds included: their
        // hooks leave it alone (read from the executables and hooks, static). The hooks'
        // terrain-only cannon keeps its own rule; Native has no artillery class of its own yet.
        let stock_artillery = profile.is_original_game() && !d.fleet_policy.terrain_only
            && d.base.targets.location == Some(true) && d.base.special != Some(true);
        if class == "artillery" && (stock_artillery || d.fleet_policy.terrain_only) {
            // The native ArtilleryClass reads the shockwave name and radius from the ordnance (static).
            d.ground_ordnance = Some(crate::def::GroundOrdnance {
                explosion: impact(&mut o, "objectName").unwrap_or_else(|| "xartil".to_owned()),
                radius: o.num("blastRadius").map_or(Fixed::from_int(100), Fixed::from_f64).max(Fixed::ZERO),
                blast: None,
                life: if stock_artillery { o.ticks("lifeSpan") } else { 0 },
            });
            if d.fleet_policy.terrain_only {
                d.energy_cost = o.fixed("specialEnergyCost").max(Fixed::ZERO);
            }
        }
        if fo_hook && matches!(class.as_str(), "unitorpedo" | "unibeam") {
            d.uni_ordnance = uni_ordnance(&mut o, profile);
        }
        d.damage = o.fixed("damageBase");
        ordnance_base(&mut o, &mut d.base);
        if a1 {
            // No such ordnance key in Armada I (read from the executable, static).
            d.base.force_invalidate_target = None;
        }
        // `lodShift`: every Armada II family engine stores it, only the Roots engine reads it
        // (read from the executables, static).
        if profile == crate::Profile::Fo4 {
            d.base.lod_shift = signed(&mut o, "lodShift");
        }
        let loss = crate::def::OrdnanceCrewLoss {
            threshold: o.fixed("damageThreshold"),
            shield: o.fixed("shieldCrewModifier"),
            hull: o.fixed("hullCrewModifier"),
        };
        d.crew_loss = (loss != crate::def::OrdnanceCrewLoss::default()).then_some(loss);
        if ord_class.as_deref() == Some("colonizerpod") {
            // SIM-30: read from data (A2 colonizer pod ordnance: 100 and 150).
            let party_size = o.num("partySize").filter(|n| *n >= 0.0).unwrap_or(100.0);
            d.colonize = Some(crate::def::ColonizePodDef { party_size: Fixed::from_f64(party_size), orbit_range: o.fixed("orbitRange") });
        }
        if profile.is_armada2() && !a1_compat && ord_class.as_deref() == Some("colonybm") {
            let seconds = o.num("transferTime").filter(|&value| value > 0.0).unwrap_or(4.0);
            let amount = ord.i64("transferAmount").unwrap_or(100).clamp(1, 1_000_000) as u32;
            let transfer_ticks = sta_core::seconds_to_ticks(seconds).max(1);
            let duration = own_duration.unwrap_or_else(|| o.ticks("lifespan"));
            let energy_cost = o.num("specialEnergyCost").map(Fixed::from_f64).unwrap_or(Fixed::from_int(100));
            d.colonize_beam = Some(crate::def::ColonizeBeamDef { amount, transfer_ticks, duration, energy_cost });
        }
        d.damage_variance = o.fixed("damageVariance");
        d.fx = o.text("shotGeometry").or_else(|| o.text("sprite"));
        // The hooks build `unibeam` on the engine's phaser class: it reads the phaser's look keys (the muzzle flare too)
        // and is drawn as a phaser (read from the hooks, static).
        let drawn_as = (fo_hook && class == "unibeam").then_some("phaser");
        d.look = shot_look(&mut o, drawn_as.or(ord_class.as_deref()).unwrap_or(""), profile);
        d.look.drawn_as = drawn_as.map(str::to_owned);
        // The hooks build the hull explosion from the engine's beam update ([`HOOK_IMPACT_BEAM_CLASSES`]) and from
        // the photon and Uni torpedoes' hit, the shield explosion only from those torpedoes' hit (read from the hooks,
        // static).
        let torpedo = matches!(class.as_str(), "photontorpedo" | "unitorpedo");
        if !(torpedo || HOOK_IMPACT_BEAM_CLASSES.contains(&class.as_str())) {
            d.hull_impact = None;
        }
        if !torpedo {
            d.shield_impact = None;
        }
        match kind {
            WeaponKind::Beam => d.duration = o.ticks("lifespan"),
            _ => {
                d.shot_speed = o.fixed("shotSpeed");
                // A torpedo's life, read by the sim under `ordnance_flight` (the other classes' lives are read elsewhere or not at all).
                if ord_class.as_deref().is_some_and(|c| flies_as_torpedo(profile, c)) {
                    d.base.life_span = signed(&mut o, "lifeSpan");
                }
                // A mining beam (class `minebm`) is not one of the drawn beam classes above and stays a
                // projectile kind, but its `lifeSpan` is how long each pulse lives: the orbital income of
                // the sim and the drawn beam both read it (read from data; the kind is unchanged).
                if ord_class.as_deref() == Some(MINING_BEAM_CLASS) {
                    d.duration = o.ticks("lifespan");
                    d.endless_mining_beam = o.num("lifespan").is_none();
                    if profile == crate::Profile::Sta1Classic {
                        d.mining_lump = o.odf.list("damageBase").get(5).and_then(|v| v.parse::<f64>().ok())
                            .filter(|v| v.is_finite()).map(Fixed::from_f64);
                    }
                }
            }
        }
        d.shot_scale = model_beam_scale(&mut o, ord_class.as_deref(), a2);
    } else if !matches!(own.as_str(), "wormholegen" | "separatingweapon" | "fusingweapon" | "selfdestruct" | "drones_weapon")
        && (kind != WeaponKind::Beam || odf.raw("range").is_some() && d.range > Fixed::ZERO && d.effect_ticks == 0 && d.energy_cost == Fixed::ZERO)
    {
        // A weapon that shoots but has no ordnance to read damage from.
        warnings.push(Warning::new(&file, "no ordName (or its ODF is missing): damage 0"));
    }
    if let Some(ticks) = own_duration {
        d.duration = ticks;
    }
    if a1 || a2 {
        use crate::stock_special::{FieldKind, StockSpecial};
        if a1 || d.base.special == Some(true) || own == "detectcloak" {
            d.a1_special = a1_special(odf, ordnance, &own, ord_class.as_deref(), &file, warnings);
            if a2 && let Some(data) = d.a1_special.as_mut().filter(|s| s.kind == A1SpecialKind::Reflector) {
                let mut l = Reader { odf, file: &file, warnings };
                let chance = |r: &mut Reader<'_>, key| {
                    Fixed::from_f64(r.num(key).unwrap_or(1.0).clamp(0.0, 1.0))
                };
                data.reflect_chance = Some((chance(&mut l, "reflectionRatio"), chance(&mut l, "reflectHitOwnerRatio")));
            }
        }
        if d.a1_special.is_none() {
            // The stock engine has no `cannonimp` to fire an object-making beam.
            if fo_hook || own != "cannonimp" || ord_class.as_deref() != Some("utribeam") {
                d.a2_special = a2_special(odf, ordnance, &own, ord_class.as_deref(), a1, profile, &file, warnings);
            }
            if fo_hook && d.base.special == Some(true) {
                let mut launch = Reader { odf, file: &file, warnings };
                d.a2_special = fleet_special(&mut launch, &own, profile).or(d.a2_special);
                if d.ground_ordnance.is_some() && let Some(ord) = ordnance {
                    d.a2_special = Some(A2SpecialDef {
                        target: A2Target::Point,
                        effect: A2Effect::FleetOps(crate::def::FleetSpecial {
                            kind: crate::def::FleetSpecialKind::TerrainArtillery,
                            cost: crate::resources::KEYS.map(|key| launch.fixed(&format!("{key}Cost"))),
                            crew_cost: launch.fixed("crewCost"),
                        }),
                        duration: 0, flight: ord.f32("lifeSpan").map_or(0, |t| sta_core::seconds_to_ticks(f64::from(t))),
                        max_targets: 1, hit_condition: 0, projectile: true,
                    });
                }
                if let Some(rule) = d.a2_special.as_mut().filter(|rule| matches!(rule.effect,
                    A2Effect::FleetOps(crate::def::FleetSpecial { kind: crate::def::FleetSpecialKind::Sabotage { .. }, .. })))
                {
                    rule.projectile = ordnance.is_some() && kind == WeaponKind::Projectile;
                    rule.flight = d.duration;
                }
                // A cannon of the hooks sends its repulsion field out as a launcher does.
                let field_flies = match profile {
                    // Read from the hook, static.
                    crate::Profile::FleetOps4 | crate::Profile::Fo4 => true,
                    // Not established.
                    crate::Profile::Fo3 => false,
                    // They have no such cannon.
                    crate::Profile::Sta1Classic | crate::Profile::Sta2Classic | crate::Profile::Native => false,
                };
                if let Some(rule) = d.a2_special.as_mut().filter(|rule| field_flies && own == "cannonimp"
                    && matches!(rule.effect, A2Effect::Stock(StockSpecial::Repulsion { wave: None, .. })))
                {
                    rule.projectile = true;
                }
                if matches!(d.a2_special.map(|rule| rule.effect), Some(A2Effect::RestoreShields(_)))
                    && let Some(odf) = ordnance && let Some(amount) = odf.f32("shieldAmount")
                    && let Some(rule) = &mut d.a2_special
                {
                    rule.effect = A2Effect::RestoreShields(Fixed::from_f64(f64::from(amount.max(0.0))));
                }
            }
            if let Some(special) = d.a2_special.filter(|s| s.effect.sustained_beam()) {
                d.kind = WeaponKind::Beam;
                d.duration = special.flight;
            }
        }
        let effect = d.a2_special.map(|s| s.effect);
        if matches!(effect, Some(A2Effect::Stock(StockSpecial::Drones))) {
            d.drones = Some(Box::new(crate::odf::class_damage(&mut Reader { odf, file: &file, warnings })));
        }
        if a2 {
            d.assimilatable = odf.str("assimilatable").map(str::trim)
                .filter(|value| !value.is_empty() && *value != "0").map(stem);
        }
        d.stock_object = match effect {
            Some(A2Effect::Stock(StockSpecial::Field { kind, .. })) => ordnance.and_then(|o| {
                o.str(if kind == FieldKind::Nebula { "nebulaID" } else { "objectName" }).map(stem)
            }),
            Some(A2Effect::Stock(StockSpecial::QuantumSingularity { .. })) => odf.str("wormholeID").map(stem),
            _ => None,
        };
        if profile == crate::Profile::Sta1Classic
            && matches!(effect, Some(A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, .. })))
        {
            // The original beam sets the created object's three scale axes
            // directly from scaleValue on its first simulation update.
            let scale = ordnance.and_then(|odf| odf.f32("scaleValue")).filter(|v| v.is_finite()).unwrap_or(0.1);
            d.a1_utritium_scale = Some(Fixed::from_f64(f64::from(scale)));
        }
        {
            let ord_file = format!("{}.odf", odf.str("ordName").map(stem).unwrap_or_default());
            let mut ord_warnings = Vec::new();
            let mut ord = ordnance.map(|o| Reader { odf: o, file: &ord_file, warnings: &mut ord_warnings });
            let mut launch = Reader { odf, file: &file, warnings };
            d.special_wave = crate::special_wave::special_wave(&mut launch, ord.as_mut(), &own, ord_class.as_deref(), d.range, a1);
            // An ordnance shared by several launchers is read once per launcher: warn once for it.
            for w in ord_warnings {
                if !warnings.iter().any(|seen| seen.file == w.file && seen.message == w.message) {
                    warnings.push(w);
                }
            }
        }
        d.stock_secondary = match effect {
            Some(A2Effect::Stock(StockSpecial::QuantumSingularity { .. })) => odf.str("shipID").map(stem),
            _ => None,
        };
        d.federation = match effect {
            Some(A2Effect::TranswarpGate) => {
                // Both stock games and the FO hooks count down lifetime without testing it.
                // The gate closes on unpaid drain or manual switch-off (static, #1791).
                // Keep the separate A1 compatibility override outside Sta1Classic.
                let timed = a1 && profile != crate::Profile::Sta1Classic;
                let mut launch = Reader { odf, file: &file, warnings };
                if let Some(rule) = &mut d.a2_special {
                    rule.duration = if timed { launch.ticks("lifetime") } else { sta_core::Tick::MAX };
                }
                Some(crate::def::FederationWeaponDef::Gate {
                    portal: stem(odf.str("wormholeID").unwrap_or_default()),
                    drain: if timed { Fixed::ZERO } else {
                        Fixed::from_f64(f64::from(odf.f32("drainRate").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1_000_000.0)))
                    },
                })
            }
            Some(A2Effect::Stock(StockSpecial::TransientRift)) => ordnance
                .and_then(|o| o.str("objectName"))
                .map(|portal| crate::def::FederationWeaponDef::Gate { portal: stem(portal), drain: Fixed::ZERO }),
            Some(A2Effect::TractorBeam(_)) if ordnance.and_then(|o| o.i64("omegaType")).is_some_and(|v| v != 0) => {
                Some(crate::def::FederationWeaponDef::OmegaTractor)
            }
            Some(A2Effect::Fuse { .. }) => Some(crate::def::FederationWeaponDef::Fuse {
                combined: stem(odf.str("fusedClass").unwrap_or_default()),
                rows: specials::multi_ship_rows(odf),
            }),
            _ => None,
        };
        if (d.a1_special.is_some() || d.a2_special.is_some())
            && (odf.raw("specialEnergyCost").is_none() || profile.is_armada2() && PAYS_ORDNANCE_ENERGY.contains(&own.as_str()))
            && !matches!(d.a2_special.map(|rule| rule.effect), Some(A2Effect::FleetOps(_)))
            && let Some(ord) = ordnance
        {
            let mut o = Reader { odf: ord, file: &file, warnings };
            d.energy_cost = o.fixed("specialEnergyCost");
        }
    }
    // The hooks' recharge fill adds the ordnance's cost to the weapon's own, whatever the class (read from the
    // Roots hook, static). Warnings for the ordnance key are not repeated here.
    let ordnance_cost = ordnance.map_or(Fixed::ZERO, |ord| Reader { odf: ord, file: &file, warnings: &mut Vec::new() }.fixed("specialEnergyCost"));
    d.recharge_need = own_energy_cost + ordnance_cost;
    d.shot_energy = ordnance_cost;
    (d, arc)
}

/// Rule: a weapon's `range` when its ODF has none: the weapon class's built-in root value in the
/// Armada II family (read from the executable, static).
const WEAPON_RANGE_DEFAULT: i32 = 100;

/// Rule: a weapon's `shotDelay`, seconds, when its ODF has none: the weapon class's built-in root
/// value in the Armada II family (read from the executable, static).
const WEAPON_SHOT_DELAY_DEFAULT: f64 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn miner_db(slots: &[(&str, &str)]) -> (crate::ContentDb, crate::UnitDef) {
        let mut b = crate::ContentDb::builder();
        let mut unit = crate::UnitDef::new("t_miner", "freighter");
        for (name, class) in slots {
            let mut w = WeaponDef::new(name, class, WeaponKind::Beam);
            w.fx = Some(format!("{name}_model"));
            b = b.weapon(w);
            unit.hardpoints.push(crate::Hardpoint { weapon: crate::DefRef::new(*name), node: "hp01".into(), arc: None });
        }
        let db = b.unit(unit).build().unwrap();
        let unit = db.unit(db.key("t_miner").unwrap()).unwrap().clone();
        (db, unit)
    }

    fn picked(db: &crate::ContentDb, u: &crate::UnitDef, slot: usize) -> Option<String> {
        let i = mining_hardpoint(db, u, slot)?;
        db.weapon(u.hardpoints[i].weapon.key)?.fx.clone()
    }

    #[test]
    fn two_beams_follow_the_resource() {
        let (db, u) = miner_db(&[("t_blue", "minebm"), ("t_brown", "minebm")]);
        assert_eq!(picked(&db, &u, crate::resources::DILITHIUM).as_deref(), Some("t_blue_model"));
        for slot in [crate::resources::LATINUM, crate::resources::METAL, crate::resources::BIOMATTER] {
            assert_eq!(picked(&db, &u, slot).as_deref(), Some("t_brown_model"));
        }
    }

    /// Every fusing weapon is one, whatever its formation and rows; rows end at the first number without a class.
    #[test]
    fn a_fusing_weapon_reads_its_rows_and_its_formation() {
        use crate::def::{FederationWeaponDef, MultiShipRow};
        let parse = |profile, text: &str| {
            let odf = sta_odf::resolve("w", &mut |_| Some(format!("classLabel = \"fusingweapon\"\nspecial = 1\n{text}"))).unwrap();
            weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0
        };
        let rows = "fusedClass = \"big.odf\"\nmultiReqClass0 = \"a.odf\"\nmultiReqMin0 = 3\nmultiReqMax0 = 5\nmultiReqClass1 = \"b.odf\"\nmultiReqMin1 = 2\n\
                    multiReqClass2 = \"c.odf\"\nmultiReqClass4 = \"d.odf\"\n";
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let w = parse(profile, rows);
            let Some(A2Effect::Fuse { initial, final_distance, gather, saucer, metal }) = w.a2_special.map(|s| s.effect) else { panic!("{profile:?}") };
            assert_eq!((initial, final_distance, saucer, metal), (Fixed::ONE, Fixed::ZERO, false, Fixed::ZERO), "the class's own");
            assert_eq!(gather, sta_core::seconds_to_ticks(45.0));
            let row = |class: &str, min, max| MultiShipRow { class: class.into(), min, max };
            assert_eq!(w.federation, Some(FederationWeaponDef::Fuse { combined: "big".into(), rows: vec![row("a", 3, 5), row("b", 2, 2), row("c", 0, 0)] }));
            let w = parse(profile, &format!("{rows}saucerFormation = 1\ndisbandTime = 20\nfusingMetalCost = 70\neventCancel = \"Off\"\n"));
            assert!(matches!(w.a2_special.map(|s| s.effect), Some(A2Effect::Fuse { saucer: true, gather, metal, .. })
                if gather == sta_core::seconds_to_ticks(20.0) && metal == Fixed::from_int(70)));
            assert_eq!(w.sounds.event_cancel.as_deref(), Some("Off"));
            assert!(parse(profile, "fusedClass = \"big.odf\"\n").a2_special.is_none(), "no ships to take");
        }
        assert!(parse(crate::Profile::Sta1Classic, rows).a2_special.is_none(), "Armada I has no such class");
    }

    #[test]
    fn one_beam_serves_every_resource() {
        let (db, u) = miner_db(&[("t_only", "minebm")]);
        for slot in 0..4 {
            assert_eq!(mining_hardpoint(&db, &u, slot), Some(0));
        }
    }

    #[test]
    fn a_weapon_that_is_no_mining_beam_is_not_picked() {
        let (db, u) = miner_db(&[("t_gun", "phaser"), ("t_beam", "minebm")]);
        assert_eq!(mining_hardpoint(&db, &u, crate::resources::DILITHIUM), Some(1), "slot 1 is no beam: the first beam");
        assert_eq!(mining_hardpoint(&db, &u, crate::resources::METAL), Some(1));
        let (db, u) = miner_db(&[("t_beam", "minebm"), ("t_gun", "phaser")]);
        assert_eq!(mining_hardpoint(&db, &u, crate::resources::METAL), Some(0), "slot 2 is no beam: the first beam");
        let (db, u) = miner_db(&[("t_gun", "phaser")]);
        assert_eq!(mining_hardpoint(&db, &u, 0), None);
    }

    fn parse(text: &str) -> WeaponDef {
        let odf = sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
        weapon_def("w", &odf, None, &mut Vec::new()).0
    }

    fn with_ordnance(weapon: &str, ordnance: &str) -> (WeaponDef, Vec<Warning>) {
        let w = sta_odf::resolve("w", &mut |_| Some(weapon.to_owned())).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some(ordnance.to_owned())).unwrap();
        let mut warnings = Vec::new();
        let def = weapon_def("w", &w, Some(&o), &mut warnings).0;
        (def, warnings)
    }

    /// The hooks' recharge fill measures against the weapon's own cost plus its ordnance's, whichever of the two
    /// the special's readiness takes.
    #[test]
    fn the_recharge_need_adds_the_ordnance_cost_to_the_weapons_own() {
        let both = with_ordnance("classLabel = \"launcher\"\nspecial = 1\nspecialEnergyCost = 30\n", "specialEnergyCost = 20\n").0;
        assert_eq!(both.recharge_need, Fixed::from_int(50));
        let ordnance_only = with_ordnance("classLabel = \"launcher\"\nspecial = 1\n", "specialEnergyCost = 20\n").0;
        assert_eq!(ordnance_only.recharge_need, Fixed::from_int(20));
        assert_eq!(parse("classLabel = \"launcher\"\nspecial = 1\nspecialEnergyCost = 30\n").recharge_need, Fixed::from_int(30));
    }

    /// An ordinary shot costs what the ordnance names; the launcher's own key does not count.
    #[test]
    fn an_ordinary_shot_costs_what_its_ordnance_names() {
        let torpedo = "classLabel = \"photontorpedo\"\n";
        let gun = "classLabel = \"cannon\"\nordName = \"o\"\nspecialEnergyCost = 30\n";
        assert_eq!(with_ordnance(gun, &format!("{torpedo}specialEnergyCost = 20\n")).0.shot_energy, Fixed::from_int(20));
        assert_eq!(with_ordnance(gun, torpedo).0.shot_energy, Fixed::ZERO);
        assert_eq!(parse(gun).shot_energy, Fixed::ZERO);
    }

    fn sounds_in(profile: crate::Profile, weapon: &str, ordnance: &str) -> crate::def::WeaponSounds {
        let w = sta_odf::resolve("w", &mut |_| Some(weapon.to_owned())).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some(ordnance.to_owned())).unwrap();
        weapon_def_for_profile("w", &w, Some(&o), profile, false, &mut Vec::new()).0.sounds
    }

    #[test]
    fn inherited_impact_sound_retains_the_defining_file() {
        let w = sta_odf::resolve("launcher", &mut |_| Some(r#"ordName = "child""#.into())).unwrap();
        let o = sta_odf::resolve("child", &mut |name| Some(match name.trim_end_matches(".odf") {
            "child" => r#"#include "parent.odf""#.into(),
            "parent" => "classLabel = \"phaser\"\nhitSound = \"spark.wav\"".into(),
            _ => return None,
        })).unwrap();
        let sounds = weapon_def_for_profile("launcher", &w, Some(&o), crate::Profile::FleetOps4, false, &mut Vec::new()).0.sounds;
        assert_eq!(sounds.hit.as_deref(), Some("spark.wav"));
        let origin = sounds.hit_source.unwrap();
        assert_eq!(origin.file.trim_end_matches(".odf"), "parent");
        assert_eq!(origin.line, 2);
    }

    #[test]
    fn the_sound_keys_are_read_from_the_weapon_and_its_ordnance() {
        let gun = "classLabel = \"launcher\"\nordName = \"o\"\noffSound = \"off.wav\"\neventFire = \"Fire\"\n";
        let ord = "classLabel = \"myotron\"\nhitSound = \"hit.wav\"\n";
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let s = sounds_in(profile, gun, ord);
            assert_eq!((s.hit.as_deref(), s.off.as_deref(), s.event_fire.as_deref()), (Some("hit.wav"), Some("off.wav"), Some("Fire")), "{profile:?}");
        }
        // Armada I reads the hit and off sounds but not `eventFire`.
        let s = sounds_in(crate::Profile::Sta1Classic, gun, ord);
        assert_eq!((s.hit.as_deref(), s.off.as_deref(), s.event_fire.as_deref()), (Some("hit.wav"), Some("off.wav"), None));
    }

    #[test]
    fn the_special_order_voice_keys_default_by_beneficial_and_self_destruct() {
        let ord = "classLabel = \"myotron\"\n";
        let a2 = crate::Profile::Sta2Classic;
        let read = |s: crate::def::WeaponSounds| (s.speak_on_attack, s.attack_speech);
        assert_eq!(read(sounds_in(a2, "classLabel = \"launcher\"\nordName = \"o\"\n", ord)), (true, true));
        assert_eq!(read(sounds_in(a2, "classLabel = \"launcher\"\nordName = \"o\"\nbeneficial = 1\n", ord)), (true, false));
        assert_eq!(read(sounds_in(a2, "classLabel = \"launcher\"\nordName = \"o\"\nbeneficial = 1\nattackSpeech = 1\nspeakOnAttack = 0\n", ord)), (false, true));
        assert_eq!(read(sounds_in(a2, "classLabel = \"selfdestruct\"\nspeakOnAttack = 1\n", ord)), (false, true));
        // Armada I reads neither: the defaults stand whatever the file says.
        assert_eq!(read(sounds_in(crate::Profile::Sta1Classic, "classLabel = \"launcher\"\nordName = \"o\"\nspeakOnAttack = 0\nattackSpeech = 0\n", ord)), (true, true));
    }

    #[test]
    fn base_keys_absent_stay_unset() {
        let (w, warnings) = with_ordnance("classLabel = \"cannon\"\nordName = \"o\"\n", "classLabel = \"photontorpedo\"\ndamageBase = 20\n");
        assert_eq!(w.base, WeaponBaseDef::default());
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn damage_controls_use_weapon_lookups_with_individual_fallbacks() {
        let weapon = parse("classLabel=\"cannon\"\n\
            canDamageHull=false\n\
            shieldDamageModifier=2.0 \"fcruise1.odf\" 0.5 \"bcruise1.odf\" -2\n\
            \"fdestroy\" 0\n\
            hullDamageModifier=-1\n\
            \"bbase\" 0.25f;\n");
        let controls = weapon.damage_controls.unwrap();
        assert!(controls.can_damage_shields);
        assert!(!controls.can_damage_hull);
        assert_eq!(controls.shield.base, Fixed::from_int(2));
        assert_eq!(controls.shield.iter().collect::<Vec<_>>(), [
            ("fcruise1.odf", Fixed::from_f64(0.5)), ("bcruise1.odf", Fixed::ONE), ("fdestroy", Fixed::ZERO),
        ]);
        assert_eq!(controls.hull.base, Fixed::ONE);
        assert_eq!(controls.hull.iter().collect::<Vec<_>>(), [("bbase", Fixed::from_f64(0.25))]);
        let (other, _) = with_ordnance("classLabel=\"cannon\"\n", "classLabel=\"phaser\"\ncanDamageHull=false\n");
        assert!(other.damage_controls.is_none());
    }

    /// #2049: `slowToHitModifier` and `toHitSlowModifier` have no effect in any game (read only by
    /// the weapon class constructor; read from the executables, static). STA64 keeps them out
    /// of the content digest, so no rule can come to depend on them unnoticed.
    #[test]
    fn the_slow_hit_modifiers_change_nothing() {
        let digest = |extra: &str| {
            let w = parse(&format!("classLabel = \"cannon\"\nrange = 300\n{extra}"));
            let profile = crate::Profile::Sta2Classic;
            crate::ContentDb::builder().profile(profile).features(profile.features()).weapon(w).build().unwrap().hash()
        };
        assert_eq!(digest(""), digest("slowToHitModifier = 0.5\ntoHitSlowModifier = -0.5\n"));
        assert_ne!(digest(""), digest("stopToHitModifier = 0.5\n"), "a modifier the games use is digested");
    }

    #[test]
    fn weapon_base_keys_are_read() {
        let w = parse(
            "classLabel = \"cannon\"\nhitChance = 0.9f\n\"FBattle.odf\" 0.5\n\"fscout.odf\"\t0.25f;\n\
             stopToHitModifier = -0.1\ntoHitStopModifier = 0.2\nimpulseToHitModifier = 0.05\ntoHitImpulseModifier = -0.3\n\
             warpToHitModifier = 1\ntoHitWarpModifier = 2\nslowToHitModifier = 3\ntoHitSlowModifier = 4\n\
             targetEnemyCraft = 1\ntargetEnemyBuildings = 0\ntargetAlliedCraft = 0\ntargetAlliedBuildings = 1\n\
             targetEnemyPlanets = 1\ntargetEnemyPlanetsOnly = 0\ntargetLocation = 1\nAItargetLocation = 0\n\
             needTarget = 1\nbeneficial = 0\nswitchToAttack = 1\ncloakEnable = 1\nwarpEnable = 0\n\
             crewAffectsWeaponDelay = 0\nignoreValidAsTarget = 1\nregularWeaponDelay = 1.5\nspecial = 1\n",
        );
        let b = &w.base;
        let hit = b.hit_chance.as_ref().unwrap();
        assert_eq!(hit.base, Fixed::from_f64(0.9f32 as f64));
        assert_eq!(hit.iter().collect::<Vec<_>>(), [("fbattle.odf", Fixed::from_f64(0.5)), ("fscout.odf", Fixed::from_f64(0.25))]);
        assert_eq!(b.to_hit.stop_to_hit, Some(Fixed::from_f64(-0.1f32 as f64)));
        assert_eq!(b.to_hit.to_hit_impulse, Some(Fixed::from_f64(-0.3f32 as f64)));
        assert_eq!((b.to_hit.warp_to_hit, b.to_hit.to_hit_slow), (Some(Fixed::ONE), Some(Fixed::from_int(4))));
        let t = b.targets;
        assert_eq!((t.enemy_craft, t.enemy_buildings, t.allied_craft, t.allied_buildings), (Some(true), Some(false), Some(false), Some(true)));
        assert_eq!((t.enemy_planets, t.enemy_planets_only, t.location, t.ai_location), (Some(true), Some(false), Some(true), Some(false)));
        assert_eq!((b.need_target, b.beneficial, b.switch_to_attack, b.cloak_enable, b.warp_enable), (Some(true), Some(false), Some(true), Some(true), Some(false)));
        assert_eq!((b.crew_affects_weapon_delay, b.ignore_valid_as_target), (Some(false), Some(true)));
        assert_eq!(b.regular_weapon_delay, Some(Fixed::from_f64(1.5)));
        assert_eq!(b.special, Some(true));
    }

    #[test]
    fn direct_mining_reads_the_resolved_ordnance_not_the_launcher() {
        let launcher = "classLabel = miningbeam\nspriteDuration = 0\n";
        for (value, zero) in [
            ("", false),
            ("spriteDuration=0", true),
            ("spriteDuration=0.002", false),
            ("spriteDuration=-3", false),
            ("spriteDuration=invalid", false),
        ] {
            for class in ["minebm", "phaser"] {
                let (beam, _) = with_ordnance(launcher, &format!("classLabel={class}\n{value}\n"));
                for profile in crate::Profile::ALL {
                    assert_eq!(
                        direct_mining_credit(profile, &beam),
                        profile == crate::Profile::Fo4 && class == "minebm" && zero,
                        "{profile:?} {class} {value}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_mining_beam_reads_its_radius_and_length_scale_and_other_classes_do_not() {
        let w = "classLabel = \"cannon\"\nordName = \"o\"\n";
        let (m, _) = with_ordnance(w, "classLabel = \"minebm\"\nlifeSpan = 1\nradiusScale = 2.5\nlengthScale = 5\nshotGeometry = \"x.sod\"\n");
        assert_eq!(m.shot_scale, Some(crate::def::ShotScale { radius: Fixed::from_f64(2.5), length: Fixed::from_int(5) }));
        let (bare, _) = with_ordnance(w, "classLabel = \"minebm\"\nlifeSpan = 1\n");
        assert_eq!(bare.shot_scale.map(|s| (s.radius, s.length)), Some((Fixed::ONE, Fixed::ONE)));
        let (t, _) = with_ordnance(w, "classLabel = \"photontorpedo\"\nradiusScale = 2.5\nlengthScale = 5\n");
        assert_eq!(t.shot_scale, None);
    }

    /// The Armada II family draws the tractor, holding and hologram generator ordnance as model beams too, an absent
    /// scale takes the class default there (the Borg bore's is zero) and a non-positive one stays; Armada I and Native keep the mining beam only, at one.
    #[test]
    fn model_beams_take_their_class_defaults_in_the_armada_two_family() {
        let w = "classLabel = \"cannon\"\nordName = \"o\"\n";
        let scale = |profile: crate::Profile, ord: &str| {
            let o = sta_odf::resolve("o", &mut |_| Some(ord.to_owned())).unwrap();
            let l = sta_odf::resolve("w", &mut |_| Some(w.to_owned())).unwrap();
            weapon_def_for_profile("w", &l, Some(&o), profile, false, &mut Vec::new()).0.shot_scale.map(|s| (f64::from(s.radius.to_f32()), f64::from(s.length.to_f32())))
        };
        let family = [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4];
        for class in MODEL_BEAM_CLASSES {
            for profile in family {
                let default = if *class == "borgbore" { (BORG_BORE_DEFAULT_SCALE, BORG_BORE_DEFAULT_SCALE) } else { (MODEL_BEAM_DEFAULT_RADIUS_SCALE, MODEL_BEAM_DEFAULT_LENGTH_SCALE) };
                assert_eq!(scale(profile, &format!("classLabel = \"{class}\"\n")), Some(default), "{class} {profile:?}");
                // No class clamps a value of zero or below: it is kept as given.
                assert_eq!(scale(profile, &format!("classLabel = \"{class}\"\nradiusScale = 0\nlengthScale = -2\n")), Some((0.0, -2.0)), "{class} {profile:?}");
                assert_eq!(scale(profile, &format!("classLabel = \"{class}\"\nradiusScale = -1\nlengthScale = 0\n")), Some((-1.0, 0.0)), "{class} {profile:?}");
                assert_eq!(scale(profile, &format!("classLabel = \"{class}\"\nradiusScale = 3\nlengthScale = 4\n")), Some((3.0, 4.0)), "{class} {profile:?}");
            }
            for profile in [crate::Profile::Sta1Classic, crate::Profile::Native] {
                let want = (*class == MINING_BEAM_CLASS).then_some((1.0, 1.0));
                assert_eq!(scale(profile, &format!("classLabel = \"{class}\"\n")), want, "{class} {profile:?}");
                // Armada I and Native keep replacing a value of zero or below by the one default.
                assert_eq!(scale(profile, &format!("classLabel = \"{class}\"\nradiusScale = 0\nlengthScale = -2\n")), want, "{class} {profile:?}");
            }
        }
        assert_eq!(scale(crate::Profile::Fo4, "classLabel = \"phaser\"\nradiusScale = 3\n"), None);
    }

    /// #2334: the Borg bore, the technology assimilation, resource extraction and shield disruptor beams are model beams
    /// in the Armada II family (their keys read, their scale applied), not in Armada I.
    #[test]
    fn the_other_toggled_model_beams_are_model_beams_in_the_armada_two_family() {
        let w = "classLabel = \"toggleweapon\"\nordName = \"o\"\n";
        let scale = |profile: crate::Profile, class: &str| {
            let ord = format!("classLabel = \"{class}\"\nradiusScale = 3\nlengthScale = 4\n");
            let o = sta_odf::resolve("o", &mut |_| Some(ord.clone())).unwrap();
            let l = sta_odf::resolve("w", &mut |_| Some(w.to_owned())).unwrap();
            weapon_def_for_profile("w", &l, Some(&o), profile, false, &mut Vec::new()).0.shot_scale.map(|s| (s.radius.to_f32(), s.length.to_f32()))
        };
        for class in ["borgbore", "tech_assim_beam", "resourceextractionbeam", "shield_disruptor"] {
            assert_eq!(scale(crate::Profile::Fo4, class), Some((3.0, 4.0)), "{class}");
            assert_eq!(scale(crate::Profile::Sta2Classic, class), Some((3.0, 4.0)), "{class}");
            assert_eq!(scale(crate::Profile::Sta1Classic, class), None, "{class}");
        }
    }

    #[test]
    fn ordnance_base_keys_and_damage_rows_are_read() {
        let (w, warnings) = with_ordnance(
            "classLabel = \"cannon\"\nordName = \"o\"\n",
            "classLabel = \"photontorpedo\"\ndamageBase = 20\n\"zmama.odf\" 2\ndamageVariance = 3\nhullCrewModifier = 1\n\"a.odf\" 0\n\
             ignoreShield = 1\nforceInvalidateTarget = 1\ncanAttackStations = 0\nspecialValue = 7\nshieldDuration = 0.5\n\
             omegaTurn = 1.25\nseekTime = 2\nshotAccel = 30\ndetectRadius = 150\ntravelTimeFraction = 0.75\n",
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        let b = &w.base;
        // The plain values stay where they were.
        assert_eq!((w.damage, w.damage_variance), (Fixed::from_int(20), Fixed::from_int(3)));
        let damage = b.damage_base.as_ref().unwrap();
        assert_eq!((damage.base, damage.iter().collect::<Vec<_>>()), (Fixed::from_int(20), vec![("zmama.odf", Fixed::from_int(2))]));
        // No rows: not repeated here.
        assert_eq!(b.damage_variance, None);
        assert_eq!(b.hull_crew_modifier.as_ref().map(|l| l.rows.len()), Some(1));
        assert_eq!((b.ignore_shield, b.force_invalidate_target, b.can_attack_stations), (Some(true), Some(true), Some(false)));
        assert_eq!((b.special_value, b.shield_duration), (Some(Fixed::from_int(7)), Some(Fixed::from_f64(0.5))));
        assert_eq!((b.omega_turn, b.seek_time, b.shot_accel), (Some(Fixed::from_f64(1.25)), Some(Fixed::from_int(2)), Some(Fixed::from_int(30))));
        assert_eq!((b.detect_radius, b.travel_time_fraction), (Some(Fixed::from_int(150)), Some(Fixed::from_f64(0.75))));
    }

    #[test]
    fn malformed_base_values_warn_and_are_skipped() {
        let odf = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nhitChance = 0.5\n\"a.odf\" lots\n\"b.odf\" 1\nneedTarget = maybe\nstopToHitModifier = fast\n".to_owned())).unwrap();
        let mut warnings = Vec::new();
        let w = weapon_def("w", &odf, None, &mut warnings).0;
        assert_eq!(w.base.hit_chance.as_ref().unwrap().iter().collect::<Vec<_>>(), [("a.odf", Fixed::ZERO), ("b.odf", Fixed::ONE)], "a table row without a number is zero");
        assert_eq!((w.base.need_target, w.base.to_hit.stop_to_hit), (None, None));
        assert_eq!(warnings.len(), 3, "{warnings:?}");
    }

    #[test]
    fn equal_tables_are_shared() {
        let text = "classLabel = \"cannon\"\nhitChance = 0.5\n\"a.odf\" 1\n\"b.odf\" 2\n";
        let (mut one, mut two) = (parse(text), parse(text));
        let mut other = parse("classLabel = \"cannon\"\nhitChance = 0.5\n\"a.odf\" 3\n");
        let mut pool = LookupPool::default();
        pool.share(&mut one.base);
        pool.share(&mut two.base);
        pool.share(&mut other.base);
        let rows = |w: &WeaponDef| std::sync::Arc::clone(&w.base.hit_chance.as_ref().unwrap().rows);
        assert!(std::sync::Arc::ptr_eq(&rows(&one), &rows(&two)));
        assert!(!std::sync::Arc::ptr_eq(&rows(&one), &rows(&other)));
        assert!(std::sync::Arc::ptr_eq(&rows(&one)[0].0, &rows(&other)[0].0), "names are shared across tables");
        assert_eq!(one.base, parse(text).base, "sharing changes no value");
    }

    #[test]
    fn shot_timing_keys() {
        let w = parse("[WeaponClass]\nclassLabel = \"cannon\"\nshotDelay = 2.0\n");
        assert_eq!(w.initial_shot_delay_modifier, None);
        assert!(!w.ignore_shot_delay_effects && !w.ordnance_defence);
        let w = parse("[WeaponClass]\nclassLabel = \"cannon\"\ninitialShotDelayModifier = 0.0\nignoreShotDelayEffects = 1\n");
        assert_eq!(w.initial_shot_delay_modifier, Some(Fixed::ZERO));
        assert!(w.ignore_shot_delay_effects);
        let w = parse("[WeaponClass]\nclassLabel = \"cannon\"\ninitialShotDelayModifier = -0.5\n");
        assert_eq!(w.initial_shot_delay_modifier, Some(Fixed::from_f64(-0.5)));
        let w = parse("[WeaponClass]\nclassLabel = \"ordnancedefenseweapon\"\n");
        assert!(w.ordnance_defence && w.kind == WeaponKind::PointDefence);
        let w = parse("[WeaponClass]\nclassLabel = \"pointdefenselaser\"\n");
        assert!(!w.ordnance_defence);
    }

    #[test]
    fn toggle_is_read_off_by_default_on_for_wormhole_generators_and_forced_on_some_classes() {
        use crate::Profile::*;
        let read = |profile, text: &str| {
            let odf = sta_odf::resolve("w", &mut |_| Some(format!("[WeaponClass]\n{text}"))).unwrap();
            weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0.toggle
        };
        for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
            assert!(!read(profile, "classLabel = \"pointdefenselaser\"\n"), "{profile:?}: root off");
            assert!(read(profile, "classLabel = \"ordnancedefenseweapon\"\ntoggle = 1\n"), "{profile:?}");
            assert!(!read(profile, "classLabel = \"ordnancedefenseweapon\"\ntoggle = 0\n"), "{profile:?}");
            assert!(read(profile, "classLabel = \"wormholegen\"\n"), "{profile:?}: class default on");
            assert!(!read(profile, "classLabel = \"wormholegen\"\ntoggle = 0\n"), "{profile:?}");
            for class in ["cloakingdevice", "phasecloakdevice", "detectcloak", "rangedobjectaffector", "reflectweapon", "regeneration", "speed_boost", "toggleweapon", "hologen_weapon"] {
                assert!(read(profile, &format!("classLabel = \"{class}\"\ntoggle = 0\n")), "{profile:?} {class}: forced on");
            }
        }
    }

    #[test]
    fn hit_chance_mode_is_read_only_by_roots() {
        use crate::Profile::*;
        let gun = sta_odf::resolve("gun", &mut |_| Some("[WeaponClass]\nclassLabel = \"phaser\"\nhitChanceMod = 2\n".to_owned())).unwrap();
        for profile in crate::Profile::ALL {
            let mode = weapon_def_for_profile("gun", &gun, None, profile, false, &mut Vec::new()).0.base.hit_chance_mode;
            assert_eq!(mode, if profile == Fo4 { 2 } else { 0 }, "{profile:?}");
        }
    }

    #[test]
    fn initial_shot_delay_modifier_is_read_only_by_the_evolution_and_roots_hooks() {
        use crate::Profile::*;
        let launcher = sta_odf::resolve("gun", &mut |_| Some("[WeaponClass]\nclassLabel = \"cannon\"\ninitialShotDelayModifier = 0.5\n".to_owned())).unwrap();
        let read = |profile| weapon_def_for_profile("gun", &launcher, None, profile, false, &mut Vec::new()).0.initial_shot_delay_modifier;
        for profile in [FleetOps4, Fo4, Native] {
            assert_eq!(read(profile), Some(Fixed::from_f64(0.5)), "{profile:?}");
        }
        for profile in [Sta1Classic, Sta2Classic, Fo3] {
            assert_eq!(read(profile), None, "{profile:?} has no effect");
        }
    }

    #[test]
    fn preserve_status_equivalence_is_read_for_the_hook_profiles() {
        use crate::Profile::*;
        use crate::def::StatusMatch;
        let resolve = |name: &str, text: &'static str| sta_odf::resolve(name, &mut |_| Some(text.to_owned())).unwrap();
        let field = resolve("field", "[WeaponClass]\nclassLabel = \"rangedobjectaffector\"\nbuttonSlot = 4\naffectorType = 2\n");
        let gun = resolve("gun", "[WeaponClass]\nclassLabel = \"launcher\"\nordName = \"Slug.odf\"\n");
        let read = |odf, profile| weapon_def_for_profile("w", odf, None, profile, false, &mut Vec::new()).0;
        for profile in [Fo3, FleetOps4, Fo4] {
            assert_eq!(read(&field, profile).status_match, StatusMatch { weapon_type: "rangedobjectaffector".into(), button_slot: 4, ordnance: None, affector_type: Some(2) }, "{profile:?}");
            assert_eq!(read(&gun, profile).status_match, StatusMatch { weapon_type: "launcher".into(), button_slot: 1, ordnance: Some("slug".into()), affector_type: None }, "{profile:?}");
        }
        for profile in [Sta1Classic, Sta2Classic, Native] {
            assert_eq!(read(&field, profile).status_match, StatusMatch::default(), "{profile:?}");
        }
    }

    /// The range-skip `buttonSlot` the Roots engagement range tests (`sta_sim` `attack_range`) arrives
    /// through a parsed weapon ODF: the value as written, `1` when absent, in every hook profile.
    #[test]
    fn the_range_skip_button_slot_is_read_from_a_parsed_weapon_odf() {
        use crate::Profile::*;
        let parse = |text: &str| sta_odf::resolve("gun", &mut |_| Some(text.to_owned())).unwrap();
        let skip = parse("[WeaponClass]\nclassLabel = \"phaser\"\nbuttonSlot = 9999\n");
        let plain = parse("[WeaponClass]\nclassLabel = \"phaser\"\n");
        let slot = |odf, profile| weapon_def_for_profile("w", odf, None, profile, false, &mut Vec::new()).0.status_match.button_slot;
        for profile in [Fo3, FleetOps4, Fo4] {
            assert_eq!(slot(&skip, profile), 9999, "{profile:?}");
            assert_eq!(slot(&plain, profile), 1, "{profile:?}");
        }
    }

    #[test]
    fn equivalent_weapons_share_type_slot_and_ordnance_or_affector_type() {
        use crate::def::StatusMatch;
        let w = |kind: &str, slot, ordnance: Option<&str>, affector| {
            let mut d = WeaponDef::new("w", kind, WeaponKind::Beam);
            d.status_match = StatusMatch { weapon_type: kind.into(), button_slot: slot, ordnance: ordnance.map(str::to_owned), affector_type: affector };
            d
        };
        let beam = w("beam", 1, Some("ray"), None);
        assert!(beam.equivalent(&w("beam", 1, Some("ray"), None)));
        assert!(!beam.equivalent(&w("beam", 2, Some("ray"), None)), "buttonSlot");
        assert!(!beam.equivalent(&w("beam", 1, Some("glow"), None)), "ordnance");
        assert!(!beam.equivalent(&w("beam", 1, None, None)), "one without ordnance");
        assert!(!beam.equivalent(&w("cannon", 1, Some("ray"), None)), "weapon type");
        assert!(w("beam", 0, None, None).equivalent(&w("beam", 0, None, None)), "both without ordnance");
        let field = w("rangedobjectaffector", 1, None, Some(3));
        assert!(field.equivalent(&w("rangedobjectaffector", 6, Some("ray"), Some(3))), "affectorType alone");
        assert!(!field.equivalent(&w("rangedobjectaffector", 1, None, Some(4))));
        assert!(!field.equivalent(&w("rangedobjectaffector", 1, None, None)));
    }

    #[test]
    fn fleet_operations_weapon_keys_apply_under_every_fo_hook() {
        use crate::Profile::*;
        let resolve = |name: &str, text: &'static str| sta_odf::resolve(name, &mut |_| Some(text.to_owned())).unwrap();
        let gun = resolve("gun", "[WeaponClass]\nclassLabel = \"cannonimp\"\nordName = \"slug\"\npreserveStatus = 1\n\
            overrideSubSystem = 1\nHardpointShift = 1\nshowRange = 1\nvisibleRange = 321\nusePrimaryTarget = 0\nmaxExtraTargets = 2\n");
        let slug = resolve("slug", "[OrdnanceClass]\nclassLabel = \"photontorpedo\"\nexplosionHit = \"bang\"\n\
            explosionShieldHit = \"fizz\"\nregisterTargetHit = 0\n");
        let cloak = resolve("veil", "[WeaponClass]\nclassLabel = \"cloakingdeviceimp\"\ninitialCloak = 1\ndecloakShieldDelay = 3\n");
        for profile in crate::Profile::ALL {
            let fo = matches!(profile, Fo3 | FleetOps4 | Fo4);
            let w = weapon_def_for_profile("gun", &gun, Some(&slug), profile, false, &mut Vec::new()).0;
            let p = w.fleet_policy;
            assert_eq!((w.preserve_status, p.override_subsystem, p.shift_hardpoint, p.display_range), (fo, fo, fo, fo), "{profile:?}");
            assert_eq!(p.visible_range, fo.then(|| Fixed::from_int(321)), "{profile:?}");
            for (written, read) in [("0", 0), ("-40", -40)] {
                let odf = sta_odf::resolve("gun", &mut |_| Some(format!("classLabel = \"cannonimp\"\nvisibleRange = {written}\n"))).unwrap();
                let p = weapon_def_for_profile("gun", &odf, None, profile, false, &mut Vec::new()).0.fleet_policy;
                assert_eq!(p.visible_range, fo.then(|| Fixed::from_int(read)), "as written, {profile:?}");
            }
            assert_eq!(w.cannon_targets.map(|t| (t.primary, t.extra)), fo.then_some((false, 2)), "{profile:?}");
            for (written, closest) in [("", true), ("autoTargetClosest = 1\n", true), ("autoTargetClosest = 0\n", false)] {
                let odf = sta_odf::resolve("gun", &mut |_| Some(format!("classLabel = \"cannonimp\"\nbaseTargets = 2\n{written}"))).unwrap();
                let targets = weapon_def_for_profile("gun", &odf, None, profile, false, &mut Vec::new()).0.cannon_targets;
                assert_eq!(targets.map(|t| t.closest), fo.then_some(closest), "{written:?}, {profile:?}");
            }
            assert_eq!((w.hull_impact.as_deref(), w.shield_impact.as_deref()), if fo { (Some("bang"), Some("fizz")) } else { (None, None) }, "{profile:?}");
            assert_eq!(p.suppress_retaliation, fo, "{profile:?}");
            let c = weapon_def_for_profile("veil", &cloak, None, profile, false, &mut Vec::new()).0;
            assert_eq!(c.fleet_cloak.map(|c| (c.initial, c.shield_delay)), fo.then(|| (true, sta_core::seconds_to_ticks(3.0))), "{profile:?}");
        }
    }

    #[test]
    fn the_effect_bar_keys_are_read_by_the_hook_profiles_with_their_defaults() {
        use crate::Profile::*;
        let resolve = |name: &str, text: &'static str| sta_odf::resolve(name, &mut |_| Some(text.to_owned())).unwrap();
        let plain = resolve("plain", "[WeaponClass]\nclassLabel = \"cannon\"\n");
        let set = resolve("set", "[WeaponClass]\nclassLabel = \"cannon\"\nshowEffectIcon = 0\nhasNegativeEffectOnOwner = 1\nshowAsEffectIcon = 1\n");
        let read = |odf, profile| weapon_def_for_profile("w", odf, None, profile, false, &mut Vec::new()).0.effect_icon;
        for profile in crate::Profile::ALL {
            let fo = matches!(profile, Fo3 | FleetOps4 | Fo4);
            assert_eq!(read(&plain, profile), crate::def::EffectIconDef::default(), "{profile:?}");
            assert!(!read(&plain, profile).is_set());
            let expected = if fo { crate::def::EffectIconDef { hidden: true, negative: true, shown_as_effect: true } } else { Default::default() };
            assert_eq!(read(&set, profile), expected, "{profile:?}");
        }
    }

    #[test]
    fn the_three_x_hook_reads_the_crew_subtract_flag_under_its_own_spelling() {
        use crate::Profile::*;
        let resolve = |name: &str, text: &'static str| sta_odf::resolve(name, &mut |_| Some(text.to_owned())).unwrap();
        let gun = resolve("gun", "[WeaponClass]\nclassLabel = \"cannon\"\nordName = \"jolt\"\n");
        let jolt = resolve("jolt", "[OrdnanceClass]\nclassLabel = \"unitorpedo\"\naffectedSystems = 1\nboardingRate = 4.9\n\
            extraWeaponTimerReset = 0\nboardingCrewSubtract = 1\n");
        let misspelt = resolve("jolt", "[OrdnanceClass]\nclassLabel = \"unitorpedo\"\naffectedSystems = 1\nboardingRate = 4\n\
            boardingCrewSubstract = 1\n");
        let read = |profile, ord| weapon_def_for_profile("gun", &gun, Some(ord), profile, false, &mut Vec::new()).0.uni_ordnance
            .map(|u| (u.boarding_rate, u.extra_timer_reset, u.boarding_subtract));
        for profile in [FleetOps4, Fo4] {
            assert_eq!(read(profile, &jolt), Some((Fixed::from_int(4), false, true)), "{profile:?}: an int party size");
            assert_eq!(read(profile, &misspelt), Some((Fixed::from_int(4), true, false)), "{profile:?}");
        }
        assert_eq!(read(Fo3, &jolt), Some((Fixed::from_int(4), true, false)), "Fo3 has no reset key and reads the other spelling");
        assert_eq!(read(Fo3, &misspelt), Some((Fixed::from_int(4), true, true)));
        for profile in [Sta1Classic, Sta2Classic, Native] {
            assert_eq!(read(profile, &jolt), None, "{profile:?}");
        }
    }

    #[test]
    fn shot_delay_effects_and_resource_weapons_follow_each_game() {
        use crate::Profile::*;
        let resolve = |text: &'static str| sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
        let gun = resolve("[WeaponClass]\nclassLabel = \"cannon\"\nignoreShotDelayEffects = 1\n");
        let supply = resolve("classLabel = \"resourceweapon\"\naddMetal = 2\nalwaysActivePlayer = 1\n");
        for profile in crate::Profile::ALL {
            let read = |odf| weapon_def_for_profile("w", odf, None, profile, false, &mut Vec::new()).0;
            assert_eq!(read(&gun).ignore_shot_delay_effects, matches!(profile, FleetOps4 | Fo4 | Native), "{profile:?}");
            assert_eq!(read(&supply).resource.is_some(), profile.has_fo_hook() || profile == Native, "{profile:?}");
        }
    }

    /// Sweep M2: Armada I and stock Armada II have no replacement weapon class, so its keys build no replacement rule
    /// there; the Fleet Operations hooks and Native keep it.
    #[test]
    fn only_the_fleet_operations_hooks_and_native_read_the_replacement_class() {
        let swap = sta_odf::resolve("w", &mut |_| Some(
            "classLabel = \"replaceweapon\"\nreplacement0class0 = \"other\"\nreplacementKeepName = 1\n".to_owned()
        )).unwrap();
        for profile in crate::Profile::ALL {
            let w = weapon_def_for_profile("w", &swap, None, profile, false, &mut Vec::new()).0;
            assert_eq!(w.replace.is_some(), profile.has_fo_hook() || profile == crate::Profile::Native, "{profile:?}");
        }
    }

    /// The two keys of the after-match log: absent, a result opens an entry of its own and counts as built.
    #[test]
    fn only_the_fleet_operations_hooks_read_how_the_log_takes_a_replacement() {
        use crate::def::LogOrigin::{Assimilated, Built, Evolved, Fused, Separated, Taken};
        let read = |keys: &str, profile| {
            let odf = sta_odf::resolve("w", &mut |_| Some(format!("classLabel = \"replaceweapon\"\nreplacement0class0 = \"other\"\n{keys}"))).unwrap();
            let w = weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0;
            (w.replacement_keeps_log, w.replacement_log_creation)
        };
        for profile in crate::Profile::ALL {
            let hook = profile.has_fo_hook();
            assert_eq!(read("", profile), (false, Built), "{profile:?}");
            assert_eq!(read("replacementRegisterAsNew = 1\n", profile), (false, Built), "{profile:?}");
            assert_eq!(read("replacementRegisterAsNew = 0\n", profile), (hook, Built), "{profile:?}");
            for (value, origin) in [(0, Built), (1, Evolved), (2, Fused), (3, Separated), (4, Taken), (5, Assimilated), (6, Built), (-1, Built)] {
                let want = if hook { origin } else { Built };
                assert_eq!(read(&format!("replacementCreationType = {value}\n"), profile), (false, want), "{profile:?} {value}");
            }
        }
    }

    /// #2021: `isToggledOn` starts a replacement or utility weapon toggled on under the Fleet Operations hooks
    /// (and Native); Armada I and stock Armada II have no reader, and no other class takes it.
    #[test]
    fn only_the_fleet_operations_replacement_and_utility_weapons_start_toggled_on() {
        let read = |text: &str, profile| {
            let odf = sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
            weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0.starts_toggled_on
        };
        let swap = "classLabel = \"replaceweapon\"\nreplacement0class0 = \"other\"\nisToggledOn = 1\n";
        for profile in crate::Profile::ALL {
            let reads = profile.has_fo_hook() || profile == crate::Profile::Native;
            assert_eq!(read(swap, profile), reads, "{profile:?}");
            assert!(!read("classLabel = \"replaceweapon\"\nreplacement0class0 = \"other\"\n", profile), "absent: off, {profile:?}");
            assert_eq!(read("classLabel = \"UtilityWeapon\"\nisToggledOn = 1\n", profile), reads, "utility, {profile:?}");
            assert!(!read("classLabel = \"UtilityWeapon\"\nlinkWeapon = 2\n", profile), "utility absent: off, {profile:?}");
            assert!(!read("classLabel = \"launcher\"\nisToggledOn = 1\n", profile), "another class, {profile:?}");
        }
    }

    /// `saveFire` and its two numbers, on the `cannon` class in every game; `forceAudioVisual` on the hooks'
    /// `cannonimp` alone.
    #[test]
    fn the_cannon_class_reads_the_shot_bank_and_the_hooks_cannon_force_audio_visual() {
        use crate::def::ShotBank;
        let def = |text: &str, profile| {
            let odf = sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
            weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0
        };
        let second = u64::from(sta_core::TICK_HZ);
        for profile in crate::Profile::ALL {
            let read = |text: &str| def(text, profile).shot_bank;
            assert_eq!(read("classLabel = \"cannon\"\nsaveFire = 1\n"), Some(ShotBank { shots: 1, interval: second / 2 }), "{profile:?}");
            assert_eq!(read("classLabel = \"cannon\"\nsaveFire = 1\nmaxShots = 3\nminimumShotInterval = 2\n"), Some(ShotBank { shots: 3, interval: 2 * second }), "{profile:?}");
            assert_eq!(read("classLabel = \"cannon\"\nmaxShots = 3\n"), None, "the flag is off by default, {profile:?}");
            for other in ["phaser", "cannonimp", "areacannon"] {
                assert_eq!(read(&format!("classLabel = \"{other}\"\nsaveFire = 1\n")), None, "{other}, {profile:?}");
            }
            let forced = |class: &str| def(&format!("classLabel = \"{class}\"\nforceAudioVisual = 1\n"), profile).force_audio_visual;
            assert_eq!(forced("cannonimp"), profile.has_fo_hook(), "{profile:?}");
            assert!(!forced("cannon"), "{profile:?}");
        }
        let bank = ShotBank { shots: 2, interval: 0 };
        assert_eq!((bank.cap(3 * second + second / 2, true), bank.cap(second - 1, true)), (6 * second, 0), "whole seconds of the delay");
        assert_eq!(bank.cap(3 * second + second / 2, false), 7 * second, "the delay as it is");
    }

    /// `alwaysDeductValues` is read on the Fleet Operations hooks' cannon class only (absent: off).
    #[test]
    fn only_the_fleet_operations_cannon_class_reads_always_deduct_values() {
        let read = |text: &str, profile| {
            let odf = sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
            weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0.always_deduct_values
        };
        for profile in crate::Profile::ALL {
            assert_eq!(read("classLabel = \"cannonimp\"\nalwaysDeductValues = 1\n", profile), profile.has_fo_hook(), "{profile:?}");
            assert!(!read("classLabel = \"cannonimp\"\n", profile), "absent: off, {profile:?}");
            assert!(!read("classLabel = \"cannon\"\nalwaysDeductValues = 1\n", profile), "another class, {profile:?}");
        }
    }

    /// A regeneration weapon without `special` keeps its rate under the Fleet Operations hooks only, and is no special.
    #[test]
    fn a_regeneration_without_special_keeps_its_rate_under_the_fleet_operations_hooks() {
        let read = |text: &str, profile| {
            let odf = sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
            let w = weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0;
            (w.unordered_regeneration, w.a2_special.is_some())
        };
        for profile in crate::Profile::ALL {
            let rate = |n| profile.has_fo_hook().then(|| Fixed::from_int(n));
            assert_eq!(read("classLabel = \"regeneration\"\nregenModifier = 7\n", profile), (rate(7), false), "{profile:?}");
            assert_eq!(read("classLabel = \"regeneration\"\n", profile), (rate(10), false), "{profile:?}: the class default");
            assert_eq!(read("classLabel = \"regeneration\"\nspecial = 1\nregenModifier = 7\n", profile).0, None, "{profile:?}: a special");
            assert_eq!(read("classLabel = \"launcher\"\nregenModifier = 7\n", profile), (None, false), "{profile:?}: another class");
        }
    }

    /// A weapon naming a `multiReqClass0` is a multi-ship weapon in the Armada II family.
    #[test]
    fn a_weapon_with_a_multi_ship_class_is_multi_ship_in_the_armada_two_family() {
        let read = |text: &str, profile| {
            let odf = sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
            weapon_def_for_profile("w", &odf, None, profile, false, &mut Vec::new()).0.multi_ship
        };
        for profile in crate::Profile::ALL {
            assert_eq!(read("classLabel = \"beam\"\nmultiReqClass0 = \"fx_mate\"\n", profile), profile.is_armada2(), "{profile:?}");
            assert!(!read("classLabel = \"beam\"\n", profile), "absent, {profile:?}");
        }
    }

    /// #2020: every engine reads the ordnance's `shotInfo`; an empty name is no event.
    #[test]
    fn every_engine_reads_the_ordnance_shot_info() {
        let gun = "classLabel = \"launcher\"\nordName = \"o\"\n";
        for profile in crate::Profile::ALL {
            assert_eq!(sounds_in(profile, gun, "classLabel = \"photontorpedo\"\nshotInfo = \"InventedImpact\"\n").shot_info.as_deref(), Some("InventedImpact"), "{profile:?}");
            assert_eq!(sounds_in(profile, gun, "classLabel = \"photontorpedo\"\nshotInfo = \"\"\n").shot_info, None, "{profile:?}");
        }
    }

    #[test]
    fn only_roots_reads_the_ordnance_lod_shift() {
        let gun = sta_odf::resolve("gun", &mut |_| Some("[WeaponClass]\nclassLabel = \"cannon\"\nlodShift = 3\n".to_owned())).unwrap();
        let shot = sta_odf::resolve("shot", &mut |_| Some("classLabel = \"photontorpedo\"\nlodShift = 2.5\n".to_owned())).unwrap();
        for profile in crate::Profile::ALL {
            let b = weapon_def_for_profile("gun", &gun, Some(&shot), profile, false, &mut Vec::new()).0.base;
            let read = (profile == crate::Profile::Fo4).then(|| Fixed::from_f64(2.5));
            assert_eq!(b.lod_shift, read, "{profile:?}: the ordnance's value, never the weapon's");
        }
    }

    #[test]
    fn armada_one_ignores_the_target_and_warp_flags() {
        use crate::Profile::*;
        let gun = sta_odf::resolve("gun", &mut |_| Some("[WeaponClass]\nclassLabel = \"cannon\"\nwarpEnable = 1\nignoreValidAsTarget = 1\n".to_owned())).unwrap();
        let shot = sta_odf::resolve("shot", &mut |_| Some("classLabel = \"photontorpedo\"\nforceInvalidateTarget = 1\n".to_owned())).unwrap();
        for profile in crate::Profile::ALL {
            let b = weapon_def_for_profile("gun", &gun, Some(&shot), profile, false, &mut Vec::new()).0.base;
            let read = (profile != Sta1Classic).then_some(true);
            assert_eq!((b.warp_enable, b.ignore_valid_as_target, b.force_invalidate_target), (read, read, read), "{profile:?}");
        }
    }

    #[test]
    fn only_a_roots_stock_cloak_with_a_zero_unsafe_distance_keeps_the_shields() {
        use crate::Profile::*;
        let read = |profile, class: &str, distance: Option<&str>| {
            let text = format!("[WeaponClass]\nclassLabel = \"{class}\"\n{}", distance.map_or(String::new(), |d| format!("unsafeCloakDistance = {d}\n")));
            let odf = sta_odf::resolve("dev", &mut |_| Some(text.clone())).unwrap();
            weapon_def_for_profile("dev", &odf, None, profile, false, &mut Vec::new()).0.cloak_keeps_shields
        };
        for profile in [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4] {
            for class in ["cloakingdevice", "phasecloakdevice", "cloakingdeviceimp"] {
                let stock = class != "cloakingdeviceimp";
                // Absent reads the class default, which is nonzero: the shields drop.
                for (distance, zero) in [(Some("0"), true), (None, false), (Some("7"), false)] {
                    assert_eq!(read(profile, class, distance), profile == Fo4 && stock && zero, "{profile:?} {class} {distance:?}");
                }
            }
        }
    }

    #[test]
    fn a_zero_step_size_builds_a_cloak_engaged_in_roots_only() {
        use crate::Profile::*;
        let read = |profile, class: &str, step: Option<&str>| {
            let text = format!("[WeaponClass]\nclassLabel = \"{class}\"\n{}", step.map_or(String::new(), |s| format!("stepSize = {s}\n")));
            let odf = sta_odf::resolve("dev", &mut |_| Some(text.clone())).unwrap();
            weapon_def_for_profile("dev", &odf, None, profile, false, &mut Vec::new()).0.cloak_when_built
        };
        for profile in [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4] {
            for class in ["cloakingdevice", "phasecloakdevice", "cloakingdeviceimp"] {
                for (step, zero) in [(Some("0"), true), (Some("0.0"), true), (Some("0.5"), false), (Some("-0.0"), false), (None, false)] {
                    let want = profile == Fo4 && zero;
                    assert_eq!(read(profile, class, step), want, "{profile:?} {class} {step:?}");
                }
            }
        }
    }

    #[test]
    fn numbered_interception_policy_is_inherited_bounded_and_all_or_nothing() {
        use crate::Profile;
        for class in ["PointDefenseLaser", "OrdnanceDefenseWeapon"] {
            let parse = |profile, fields: &str| {
                let root = format!("#include \"base.odf\"\n{fields}\n");
                let base = format!("[WeaponClass]\nclassLabel = \"{class}\"\nshotDelay = 2\nshotDelay0 = 0.1\n");
                let odf = sta_odf::resolve("child", &mut |name| {
                    Some(if name.starts_with("base") { base.clone() } else { root.clone() })
                }).unwrap();
                let mut warnings = vec![];
                let gun = weapon_def_for_profile("child", &odf, None, profile, false, &mut warnings).0;
                (gun.cannon_cycle, warnings)
            };
            for profile in Profile::ALL {
                let (cycle, _) = parse(profile, "shotDelay1 = 0.2\nsaveFireCyclePoint = 1\nshotCycleResetTime = 3");
                if profile == Profile::Sta1Classic {
                    assert!(cycle.is_none());
                    continue;
                }
                let cycle = cycle.unwrap();
                assert_eq!((cycle.delays, cycle.repeat_at, cycle.ready_idle_reset), (vec![3, 6], 1, 90));
            }
            let fields = (1..64).map(|i| format!("shotDelay{i} = 0\n")).collect::<String>();
            let (cycle, _) = parse(Profile::Fo4, &fields);
            assert_eq!(cycle.unwrap().delays.len(), 64);
            for bad in [
                "shotDelay2 = 1", "shotDelay64 = 1", "shotDelay1 = NaN", "shotDelay1 = -1",
                "shotDelay1 = 1x", "saveFireCyclePoint = 1", "saveFireCyclePoint = 0.5",
                "shotCycleResetTime = -0.5", "shotCycleResetTime = inf",
            ] {
                let (fallback, warnings) = parse(Profile::Fo4, bad);
                assert_eq!(fallback.unwrap().delays, [60], "{bad}");
                assert!(!warnings.is_empty(), "{bad}");
            }
        }
    }

    #[test]
    fn numbered_shot_delays_are_the_cannon_classs_alone() {
        use crate::Profile::*;
        let read_as = |class: &str, profile| {
            let gun = sta_odf::resolve("gun", &mut |_| Some(format!("[WeaponClass]\nclassLabel = \"{class}\"\nshotDelay0 = 2.5\n"))).unwrap();
            let def = weapon_def_for_profile("gun", &gun, None, profile, false, &mut Vec::new()).0;
            (def.refire, def.cannon_cycle.is_some())
        };
        let read = |profile| read_as("cannon", profile).0;
        assert_eq!(read(Native), sta_core::seconds_to_ticks(2.5), "ours: the first number stands in");
        // The hooks keep the class's own delay, here absent. Only their cannon class has the cycle beside it; any
        // other weapon reloads by the class's own delay.
        for profile in [Fo3, FleetOps4, Fo4] {
            let absent = sta_core::seconds_to_ticks(WEAPON_SHOT_DELAY_DEFAULT);
            assert_eq!(read_as("cannon", profile), (absent, false), "{profile:?}");
            assert_eq!(read_as("cannonimp", profile), (absent, true), "{profile:?}");
        }
        // The plain key alone: absent, Armada II takes the class default (Armada I paused: zero).
        assert_eq!(read(Sta2Classic), sta_core::seconds_to_ticks(WEAPON_SHOT_DELAY_DEFAULT), "reads the plain key only");
        assert_eq!(read(Sta1Classic), 0, "reads the plain key only");
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    fn look(class: &str, body: &str) -> ShotLook {
        let w = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nordName = \"o\"\n".to_owned())).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some(format!("classLabel = \"{class}\"\n{body}"))).unwrap();
        weapon_def("w", &w, Some(&o), &mut Vec::new()).0.look
    }

    /// Sweep M3: the commando fall keys are the team's, signed; an unset key is 0. Other classes read none.
    #[test]
    fn a_commando_team_reads_its_fall_keys() {
        let l = look("klingoncommandoteam", "stayDuration = 4\nfallDuration = 3\nfallRate = 12\nrotationRate = -0.5\n");
        assert_eq!(l.commando_fall, Some(crate::def::CommandoFall { stay: 4.0, fall: 3.0, fall_rate: 12.0, rotation_rate: -0.5 }));
        assert_eq!(look("klingoncommandoteam", "").commando_fall, Some(crate::def::CommandoFall::default()));
        assert_eq!(look("photontorpedo", "stayDuration = 4\n").commando_fall, None);
    }

    /// Sweep M3: the team stays, falls with its pitch stepped faster each update, then is gone.
    #[test]
    fn a_commando_team_stays_then_falls_then_is_gone() {
        use crate::def::{CommandoFall, CommandoPhase};
        let f = CommandoFall { stay: 2.0, fall: 3.0, fall_rate: 10.0, rotation_rate: 0.25 };
        assert_eq!(f.phase(1.9, 10.0), CommandoPhase::Stay);
        // Each update pitches it by the whole turn so far: 1 + 2 + ... + 10 steps in the first second of the fall.
        assert_eq!(f.phase(3.0, 10.0), CommandoPhase::Fall { drop: 10.0, pitch: -0.25 * 55.0 });
        // No frame-time factor: more updates a second turn it further.
        assert_eq!(f.phase(3.0, 20.0), CommandoPhase::Fall { drop: 10.0, pitch: -0.25 * 210.0 });
        assert_eq!(f.phase(5.0, 10.0), CommandoPhase::Done);
        assert_eq!(CommandoFall::default().phase(0.0, 10.0), CommandoPhase::Done);
    }

    /// Sweep M3: a nanite shot reads `rollRate` (a built-in default when unset). With a target it spins steadily at `rollRate` radians
    /// a second; without one its roll speeds up over the flight.
    #[test]
    fn a_nanite_shot_spins_steadily_with_a_target_and_faster_without() {
        assert_eq!(look("nanitesordnance", "rollRate = 12\n").roll_rate, Some(12.0));
        assert_eq!(look("nanitesordnance", "").roll_rate, Some(ShotLook::DEFAULT_ROLL_RATE));
        assert_eq!(look("photontorpedo", "rollRate = 12\n").roll_rate, None);
        let l = look("nanitesordnance", "rollRate = 2\n");
        let held = |t: f32| l.roll(t, 10.0, None).unwrap();
        assert_eq!([0.0, 0.5, 1.0, 3.0].map(held), [0.0, 1.0, 2.0, 6.0]);
        // Fired with no target: the first update turns by rate x dt; each second turns more than the last.
        let free = |t: f32| l.roll(t, 10.0, Some(0.0)).unwrap();
        assert!((free(0.1) - 0.2).abs() < 1e-5, "{}", free(0.1));
        assert!(free(2.0) - free(1.0) > 1.5 * (free(1.0) - free(0.0)));
        // Lost after a second: steady until then, faster afterwards, continuous at the loss.
        let lost = |t: f32| l.roll(t, 10.0, Some(1.0)).unwrap();
        assert_eq!(lost(0.5), 1.0);
        assert!((lost(1.0) - 2.0).abs() < 1e-5);
        assert!(lost(1.1) - lost(1.0) > held(1.1) - held(1.0) + 1e-3);
        assert_eq!(look("photontorpedo", "").roll(1.0, 10.0, None), None);
    }

    /// Sweep M3: `shieldGeometryName` is kept as written for every ordnance class.
    #[test]
    fn every_ordnance_keeps_its_shield_geometry_name() {
        assert_eq!(look("photontorpedo", "shieldGeometryName = \"MyShield\"\n").shield_geometry.as_deref(), Some("MyShield"));
        assert_eq!(look("phaser", "").shield_geometry, None);
    }

    #[test]
    fn keys_are_read_for_every_class() {
        let l = look("photontorpedo", "Sprite = \"sp\"\nspriteDuration = 0.7\nRadius = 7.5\nLength = 33\nlifeSpan = 4\n");
        assert_eq!((l.sprite.as_deref(), l.sprite_duration, l.radius, l.length, l.life_span), (Some("sp"), Some(0.7), Some(7.5), Some(33.0), Some(4.0)));
        assert_eq!((l.travel_time_fraction, l.flare, l.light), (None, None, None));
        assert_eq!(look("photontorpedo", ""), ShotLook::default());
    }

    #[test]
    fn the_shot_geometry_is_kept_apart_from_the_sprite() {
        let l = look("antimine", "shotGeometry = \"mine.sod\"\nSprite = \"sp\"\n");
        assert_eq!((l.geometry.as_deref(), l.sprite.as_deref()), (Some("mine.sod"), Some("sp")));
        assert_eq!(look("antimine", "Sprite = \"sp\"\n").geometry, None);
        // An included base file's model reaches the ordnance; the ordnance's own key overrides it.
        let files = |name: &str| match name.trim_end_matches(".odf") {
            "w" => Some("classLabel = \"cannon\"\nordName = \"o\"\n".to_owned()),
            "base" => Some("shotGeometry = \"base.sod\"\n".to_owned()),
            "o" => Some("#include \"base.odf\"\nclassLabel = \"temporal\"\n".to_owned()),
            "o2" => Some("#include \"base.odf\"\nclassLabel = \"temporal\"\nshotGeometry = \"own.sod\"\n".to_owned()),
            _ => None,
        };
        let w = sta_odf::resolve("w", &mut |n| files(n)).unwrap();
        let geometry = |ord: &str| {
            let o = sta_odf::resolve(ord, &mut |n| files(n)).unwrap();
            weapon_def("w", &w, Some(&o), &mut Vec::new()).0.look.geometry
        };
        assert_eq!(geometry("o").as_deref(), Some("base.sod"));
        assert_eq!(geometry("o2").as_deref(), Some("own.sod"));
    }

    #[test]
    fn beam_classes_default_the_travel_time_fraction() {
        assert_eq!(look("phaser", "").travel_time_fraction, Some(0.1));
        assert_eq!(look("pdlbeam", "travelTimeFraction = 0.01\n").travel_time_fraction, Some(0.01));
        assert_eq!(look("pphaser", "travelTimeFraction = 0.5\n").travel_time_fraction, None);
    }

    #[test]
    fn armada_one_has_a_fixed_beam_travel_time_fraction() {
        let launcher = sta_odf::resolve("w", &mut |_| Some("classLabel = \"phaser\"\n".into())).unwrap();
        let ordnance = sta_odf::resolve("o", &mut |_| Some("classLabel = \"phaser\"\ntravelTimeFraction = 0.25\n".into())).unwrap();
        let travel = |profile| {
            weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.look.travel_time_fraction
        };
        assert_eq!(travel(crate::Profile::Sta1Classic), Some(0.1));
        assert_eq!(travel(crate::Profile::Sta2Classic), Some(0.25));
    }

    #[test]
    fn only_phasers_have_a_flare_with_defaults_and_overrides() {
        let f = look("phaser", "").flare.unwrap();
        assert_eq!((f.sprite.as_str(), f.radius_multiplier), ("pflare", 1.4));
        let f = look("phaser", "flareSprite = \"x\"\nflareRadiusMultiplier = 2\n").flare.unwrap();
        assert_eq!((f.sprite.as_str(), f.radius_multiplier), ("x", 2.0));
        assert_eq!(look("pdlbeam", "flareSprite = \"x\"\n").flare, None);
        assert_eq!(look("pphaser", "").flare, None);
    }

    fn def_in(profile: crate::Profile, class: &str, body: &str) -> WeaponDef {
        let w = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nordName = \"o\"\n".to_owned())).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some(format!("classLabel = \"{class}\"\n{body}"))).unwrap();
        weapon_def_for_profile("w", &w, Some(&o), profile, false, &mut Vec::new()).0
    }

    /// `validTargets`: every weapon class of the three hooks reads it, with its base value and rows; without the key a
    /// weapon has the table of the file it includes, and none when no file sets one. The stock games have no such key.
    #[test]
    fn valid_targets_is_read_for_every_weapon_class_under_the_hooks_only() {
        let load = |profile, name: &str| {
            let source = |file: &str| match file.trim_end_matches(".odf") {
                "first" => Some("classLabel = \"cannon\"\nvalidTargets = 0\n\"fx_listed\" 1.0\n".to_owned()),
                "second" => Some("#include \"first.odf\"\n".to_owned()),
                "plain" => Some("classLabel = \"launcher\"\n".to_owned()),
                _ => None,
            };
            let w = sta_odf::resolve(name, &mut |file| source(file)).unwrap();
            weapon_def_for_profile(name, &w, None, profile, false, &mut Vec::new()).0.valid_targets
        };
        for profile in crate::Profile::ALL {
            for name in ["first", "second"] {
                let table = load(profile, name).map(|t| (t.base, t.iter().map(|(n, v)| (n.to_string(), v)).collect::<Vec<_>>()));
                assert_eq!(table, profile.has_fo_hook().then(|| (Fixed::ZERO, vec![("fx_listed".to_owned(), Fixed::ONE)])), "{profile:?} {name}");
            }
            assert_eq!(load(profile, "plain"), None, "{profile:?}");
        }
    }

    /// A table may start on the key's own line, and a row without a number is zero, not missing.
    #[test]
    fn a_lookup_takes_rows_of_its_own_line_and_a_row_without_a_number_as_zero() {
        let read = |text: &str| {
            let odf = sta_odf::resolve("w", &mut |_| Some(format!("classLabel = \"cannon\"\n{text}\n"))).unwrap();
            let table = weapon_def_for_profile("w", &odf, None, crate::Profile::Fo4, false, &mut Vec::new()).0.valid_targets.unwrap();
            (table.base.to_f32(), table.iter().map(|(n, v)| (n.to_string(), v.to_f32())).collect::<Vec<_>>())
        };
        let row = |name: &str, value| (name.to_owned(), value);
        assert_eq!(read("validTargets = 1 \"fx_a.odf\" 0.5\n\"fx_b\" 0"), (1.0, vec![row("fx_a.odf", 0.5), row("fx_b", 0.0)]));
        assert_eq!(read("validTargets = \"fx_a\" 1 \"fx_b\" 0.25"), (0.0, vec![row("fx_a", 1.0), row("fx_b", 0.25)]));
        assert_eq!(read("validTargets = 1\n\"fx_a\"\n\"fx_b\" 0"), (1.0, vec![row("fx_a", 0.0), row("fx_b", 0.0)]));
        assert_eq!(read("validTargets = 0\n\"fx_a\" 1\n\"fx_b\" 1\n\"fx_a\" 0"), (0.0, vec![row("fx_a", 0.0), row("fx_b", 1.0)]));
        assert_eq!(read("validTargets = 1"), (1.0, vec![]));
    }

    /// #1958: `showOnlyIfHasTech` is read by the 3.x hook only; Evolution, Roots and the stock games have no reader.
    #[test]
    fn show_only_if_has_tech_is_read_in_fo3_only() {
        for profile in crate::Profile::ALL {
            let w = sta_odf::resolve("w", &mut |_| Some("classLabel = \"launcher\"\nordName = \"o\"\nshowOnlyIfHasTech = 1\n".to_owned())).unwrap();
            let d = weapon_def_for_profile("w", &w, None, profile, false, &mut Vec::new()).0;
            assert_eq!(d.fleet_policy.hide_without_tech, profile == crate::Profile::Fo3, "{profile:?}");
        }
    }

    /// #1783: the hooks build `unibeam` on the engine's phaser class, so under them it has the phaser's muzzle flare
    /// and drawing; Armada I and stock Armada II have no such class. Invented values.
    #[test]
    fn a_unibeam_is_drawn_as_a_phaser_with_its_flare_under_every_fo_hook() {
        for profile in crate::Profile::ALL {
            let fo = profile.has_fo_hook();
            let d = def_in(profile, "unibeam", "flareSprite = \"x\"\nflareRadiusMultiplier = 2\nlifeSpan = 1\n");
            // Before: no flare and its own class's drawing in every profile.
            assert_eq!(d.look.flare.map(|f| (f.sprite, f.radius_multiplier)), fo.then(|| ("x".to_owned(), 2.0)), "{profile:?}");
            assert_eq!(d.look.drawn_as.as_deref(), fo.then_some("phaser"), "{profile:?}");
            assert_eq!(d.class.0, "unibeam", "{profile:?}: the class label stays");
            assert_eq!(def_in(profile, "utribeam", "flareSprite = \"x\"\n").look.flare, None, "{profile:?}");
        }
    }

    /// #1783: under the hooks the impact explosions are `Radius` times `explosionSizeFactor` (default 2); the beams of
    /// the engine's beam update raise only the hull explosion, the photon and Uni torpedoes both. Invented values.
    #[test]
    fn impact_explosions_are_sized_by_the_factor_and_kept_to_beams_and_photon_torpedoes() {
        let keys = "explosionHit = \"bang\"\nexplosionShieldHit = \"fizz\"\nRadius = 6\n";
        for profile in [crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let d = def_in(profile, "photontorpedo", &format!("{keys}explosionSizeFactor = 2.5\n"));
            assert_eq!(d.impact_radius(), 15.0, "{profile:?}");
            // Before: `Radius` alone (a factor of 1), and an absent `Radius` 8, a smaller one 1.
            assert_eq!(def_in(profile, "photontorpedo", keys).impact_radius(), 12.0, "{profile:?}");
            assert_eq!(def_in(profile, "photontorpedo", "explosionHit = \"bang\"\n").impact_radius(), 0.1, "{profile:?}");
            assert_eq!(def_in(profile, "photontorpedo", "explosionHit = \"bang\"\nRadius = 0.25\n").impact_radius(), 0.5, "{profile:?}");
            for class in ["photontorpedo", "unitorpedo"] {
                let d = def_in(profile, class, keys);
                assert_eq!((d.impact_explosion(true), d.impact_explosion(false)), (Some("fizz"), Some("bang")), "{profile:?} {class}");
            }
            // Before: the beams raised the shield explosion too.
            for class in ["phaser", "unibeam", "beam", "plasmaoverdrive", "warpcoreoverload", "remodulation", "PsychonicBlast"] {
                let d = def_in(profile, class, keys);
                assert_eq!((d.shield_impact.as_deref(), d.hull_impact.as_deref()), (None, Some("bang")), "{profile:?} {class}");
            }
            // Before: these beams raised both.
            for class in ["utribeam", "pdlbeam", "holding_bm", "tractor_bm"] {
                let d = def_in(profile, class, keys);
                assert_eq!((d.shield_impact.as_deref(), d.hull_impact.as_deref()), (None, None), "{profile:?} {class}");
            }
            // Before: any class with the keys raised them.
            for class in ["pphaser", "artillery", "plasmacannon", "polerontorpedo"] {
                let d = def_in(profile, class, keys);
                assert_eq!((d.impact_explosion(true), d.impact_explosion(false)), (None, None), "{profile:?} {class}");
            }
        }
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic] {
            let d = def_in(profile, "photontorpedo", &format!("{keys}explosionSizeFactor = 2.5\n"));
            assert_eq!((d.look.impact_size_factor, d.impact_explosion(false)), (None, None), "{profile:?}");
        }
    }

    /// R5: the hooks read `explosionSprite` and `explosionDuration` for the beam's impact particle; Armada I and stock
    /// Armada II have no such keys. Invented values.
    #[test]
    fn the_hooks_read_the_beam_impact_sprite_and_its_life() {
        let keys = "explosionSprite = \"Spark9\"\nexplosionDuration = 0.5\n";
        for profile in crate::Profile::ALL {
            let set = def_in(profile, "phaser", keys).look;
            let bare = def_in(profile, "phaser", "").look;
            if profile.has_fo_hook() {
                assert_eq!((set.impact_sprite.as_deref(), set.impact_duration), (Some("Spark9"), Some(0.5)), "{profile:?}");
                assert_eq!((bare.impact_sprite, bare.impact_duration), (None, Some(ShotLook::DEFAULT_IMPACT_DURATION)), "{profile:?}");
            } else {
                assert_eq!((set.impact_sprite, set.impact_duration), (None, None), "{profile:?}");
            }
        }
    }

    /// The Armada II family reads the model a drain and a psionic disruption draw on their target; no other class does.
    #[test]
    fn a_drain_and_a_disruption_read_their_model_in_the_armada_two_family() {
        use crate::Profile;
        for (profile, reads) in [
            (Profile::Sta1Classic, false), (Profile::Sta2Classic, true), (Profile::Fo3, true),
            (Profile::FleetOps4, true), (Profile::Fo4, true), (Profile::Native, false),
        ] {
            for class in ["micro", "psidisrupt"] {
                let model = |body: &str| def_in(profile, class, body).look.held_model;
                assert_eq!(model("particleArt = \"fx_cloud\"\n"), reads.then(|| "fx_cloud".to_owned()), "{profile:?} {class}");
                assert_eq!(model(""), None, "{profile:?} {class}: no key, no model");
            }
            assert_eq!(def_in(profile, "phaser", "particleArt = \"fx_cloud\"\n").look.held_model, None, "{profile:?}");
        }
    }

    /// R5: the computer override reads its visual's model and timers in every game, absent ones skipping their phase. In the Armada II
    /// family the model stays on the target until the takeover ends, whatever `targetSystemDuration` says; Armada I
    /// and Native keep the earlier reading. Invented values.
    #[test]
    fn the_computer_override_reads_its_visual_timers_in_every_profile() {
        use crate::def::{OverridePhase as P, OverrideVisual};
        for profile in crate::Profile::ALL {
            let target = (!profile.is_armada2()).then_some(2.0);
            let v = def_in(profile, "override", "particleArt = \"zap\"\nownerSystemDuration = 1\ntimeBetweenSystems = 0.5\ntargetSystemDuration = 2\n").look.override_visual;
            assert_eq!(v, Some(OverrideVisual { art: Some("zap".into()), owner: 1.0, between: 0.5, target }), "{profile:?}");
            let empty = OverrideVisual { target: target.map(|_| 0.0), ..Default::default() };
            assert_eq!(def_in(profile, "override", "").look.override_visual, Some(empty), "{profile:?}");
            assert_eq!(def_in(profile, "phaser", "targetSystemDuration = 2\n").look.override_visual, None, "{profile:?}");
        }
        let a2 = OverrideVisual { art: None, owner: 1.0, between: 0.5, target: None };
        assert_eq!([0.0, 0.99, 1.0, 1.49, 1.5, 3.49, 3.5, 60.0].map(|t| a2.phase(t)),
            [P::Owner, P::Owner, P::Between, P::Between, P::Target, P::Target, P::Target, P::Target]);
        let a1 = OverrideVisual { target: Some(2.0), ..a2.clone() };
        assert_eq!([1.5, 3.49, 3.5].map(|t| a1.phase(t)), [P::Target, P::Target, P::Done]);
        // Zero durations skip straight to the target, for good in the Armada II family.
        assert_eq!(OverrideVisual::default().phase(0.0), P::Target);
        assert_eq!(OverrideVisual { target: Some(0.0), ..Default::default() }.phase(0.0), P::Done);
        // No owner phase and a short gap: on the target a tenth of a second after the hit, until the takeover ends.
        let short = OverrideVisual { between: 0.1, ..Default::default() };
        assert_eq!([0.05, 0.1, 0.2, 20.0].map(|t| short.phase(t)), [P::Between, P::Target, P::Target, P::Target]);
    }

    #[test]
    fn armada_one_draws_the_default_flare_size() {
        let launcher = sta_odf::resolve("w", &mut |_| Some("classLabel = \"phaser\"\n".into())).unwrap();
        let ordnance = sta_odf::resolve("o", &mut |_| Some("classLabel = \"phaser\"\nflareRadiusMultiplier = 3\n".into())).unwrap();
        let flare = |profile| {
            weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.look.flare.unwrap().radius_multiplier
        };
        assert_eq!(flare(crate::Profile::Sta1Classic), ShotFlare::DEFAULT_RADIUS_MULTIPLIER);
        assert_eq!(flare(crate::Profile::Sta2Classic), 3.0);
    }

    #[test]
    fn a_light_needs_a_colour_and_defaults_its_falloff() {
        let l = look("pphaser", "lightColor = 210 90 40\n").light.unwrap();
        assert_eq!((l.color, l.falloff_start, l.falloff_range), ([210.0, 90.0, 40.0], 100.0, 5.0));
        let l = look("photontorpedo", "lightColor = 0.5f 0.25 1\nlightFalloffStart = 60\nlightFalloffRange = 9\n").light.unwrap();
        assert_eq!((l.color, l.falloff_start, l.falloff_range), ([0.5, 0.25, 1.0], 60.0, 9.0));
        assert_eq!(look("pphaser", "lightFalloffStart = 60\n").light, None);
        assert_eq!(look("pphaser", "lightColor = 1 2\n").light, None);
    }

    #[test]
    fn any_odf_reads_its_light_the_same_way() {
        // Invented values: tab-separated numbers, a negative falloff reads as absent, a bad channel means no light.
        let odf = |text: &str| sta_odf::resolve("x", &mut |_| Some(text.into())).unwrap();
        let l = ShotLight::from_odf(&odf("classLabel = \"scrap\"\nlightColor = 1\t0.5\t0\nlightFalloffStart = 300\nlightFalloffRange = -2\n")).unwrap();
        assert_eq!((l.color, l.falloff_start, l.falloff_range), ([1.0, 0.5, 0.0], 300.0, ShotLight::DEFAULT_FALLOFF_RANGE));
        assert_eq!(ShotLight::from_odf(&odf("lightColor = 1 x 0\n")), None);
        assert_eq!(ShotLight::from_odf(&odf("lightColor = 1 -1 0\n")), None);
        assert_eq!(ShotLight::from_odf(&odf("lightFalloffStart = 300\n")), None);
    }

    #[test]
    fn keys_are_inherited_through_includes_and_overridden() {
        let mut files = std::collections::HashMap::new();
        files.insert("base", "classLabel = \"phaser\"\nRadius = 3\nlifeSpan = 1.5\nflareRadiusMultiplier = 2\nlightColor = 1 1 1\n");
        files.insert("child", "#include \"base.odf\"\nRadius = 5.5\nflareSprite = \"y\"\n");
        let w = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nordName = \"o\"\n".to_owned())).unwrap();
        let o = sta_odf::resolve("child", &mut |n| files.get(n.trim_end_matches(".odf")).map(|s| (*s).to_owned())).unwrap();
        let l = weapon_def("w", &w, Some(&o), &mut Vec::new()).0.look;
        assert_eq!((l.radius, l.life_span), (Some(5.5), Some(1.5)));
        let f = l.flare.unwrap();
        assert_eq!((f.sprite.as_str(), f.radius_multiplier), ("y", 2.0));
        assert!(l.light.is_some());
    }

    #[test]
    fn negative_and_malformed_values_read_as_absent() {
        let l = look("phaser", "Radius = -3\nlifeSpan = soon\nLength = inf\nspriteDuration = -inf\n");
        assert_eq!((l.radius, l.life_span, l.length, l.sprite_duration), (None, None, None, None));
        // The games tell a duration below zero from a missing one, which takes the engine's own.
        assert_eq!(look("phaser", "spriteDuration = -2\n").sprite_duration, Some(-2.0));
        assert_eq!(look("phaser", "spriteDuration = 0\n").sprite_duration, Some(0.0));
    }

    #[test]
    fn the_colony_beam_reads_the_same_in_the_whole_armada_two_family() {
        let launcher = sta_odf::resolve("fixture", &mut |_| Some("classLabel = \"launcher\"\n".to_owned())).unwrap();
        let ordnance = sta_odf::resolve("beam", &mut |_| Some(
            "classLabel = \"colonybm\"\nlifeSpan = 3\ntransferTime = 2\ntransferAmount = 80\nspecialEnergyCost = 40\n".to_owned()
        )).unwrap();
        let read = |profile| weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0;
        let stock = read(crate::Profile::Sta2Classic);
        let beam = stock.colonize_beam.unwrap();
        assert_eq!((beam.amount, beam.transfer_ticks, beam.duration, beam.energy_cost), (80, 60, 90, Fixed::from_int(40)));
        // The Fleet Operations engines keep the stock colony routines (before: only stock Armada II).
        for profile in [crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let fo = read(profile);
            assert_eq!(fo.colonize_beam, stock.colonize_beam, "{profile:?}");
            assert_eq!((stock.kind, stock.duration, stock.energy_cost), (fo.kind, fo.duration, fo.energy_cost));
        }
        assert!(read(crate::Profile::Sta1Classic).colonize_beam.is_none());
    }

    /// An absent `range` or `shotDelay` takes the weapon class's built-in root value in the Armada
    /// II family; Native keeps zero; a written value wins.
    #[test]
    fn absent_range_and_shot_delay_take_the_class_defaults_in_the_armada_two_family() {
        let read = |profile, text: &str| {
            let odf = sta_odf::resolve("gun", &mut |_| Some(format!("classLabel = \"cannon\"\n{text}"))).unwrap();
            weapon_def_for_profile("gun", &odf, None, profile, false, &mut Vec::new()).0
        };
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let bare = read(profile, "");
            assert_eq!((bare.range, bare.refire), (Fixed::from_int(WEAPON_RANGE_DEFAULT), sta_core::seconds_to_ticks(WEAPON_SHOT_DELAY_DEFAULT)), "{profile:?}");
            let set = read(profile, "range = 450\nshotDelay = 2\n");
            assert_eq!((set.range, set.refire), (Fixed::from_int(450), sta_core::seconds_to_ticks(2.0)), "{profile:?}");
        }
        let native = read(crate::Profile::Native, "");
        assert_eq!((native.range, native.refire), (Fixed::ZERO, 0));
    }

    #[test]
    fn shared_area_special_reads_ordnance_cost_and_effect_in_both_games() {
        let launcher = sta_odf::resolve("gmyotron", &mut |_| Some(
            "classLabel = \"areamissile\"\nspecial = 1\nordName = \"myotron\"\nmaxTargets = 4\nhitCondition = 2\nrange = 400\n".to_owned()
        )).unwrap();
        let ordnance = sta_odf::resolve("myotron", &mut |_| Some(
            "classLabel = \"myotron\"\nspecialEnergyCost = 1000\nspecialValue = 15\nlifeSpan = 10\n".to_owned()
        )).unwrap();
        let mut warnings = Vec::new();
        let a2 = weapon_def_for_profile("gmyotron", &launcher, Some(&ordnance), crate::Profile::Sta2Classic, false, &mut warnings).0;
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(a2.energy_cost, Fixed::from_int(1000));
        assert_eq!(a2.a1_special, None);
        assert_eq!(a2.a2_special, Some(A2SpecialDef {
            target: A2Target::Immediate,
            effect: A2Effect::Myotron,
            duration: sta_core::seconds_to_ticks(15.0),
            flight: sta_core::seconds_to_ticks(10.0),
            max_targets: 4,
            hit_condition: 2,
            projectile: true,
        }));
        let a1 = weapon_def_for_profile("gmyotron", &launcher, Some(&ordnance), crate::Profile::Sta1Classic, false, &mut Vec::new()).0;
        assert_eq!(a1.a2_special, a2.a2_special);
        assert_eq!(a1.energy_cost, a2.energy_cost);
    }

    /// The transwarp drive reads its ordnance's `initialDistance` (absent: the caster stays put) in the Armada II family only;
    /// Armada I and Native keep the stop.
    #[test]
    fn the_transwarp_drive_reads_initial_distance_in_the_armada_ii_family() {
        let launcher = sta_odf::resolve("fixture", &mut |_| Some(
            "classLabel = \"transwarpconduit\"\nspecial = 1\ntargetLocation = 1\nneedTarget = 1\n".to_owned()
        )).unwrap();
        for (ord, value) in [("initialDistance = 20\n", 20.0), ("initialDistance = -5\n", -5.0), ("", 0.0)] {
            let ordnance = sta_odf::resolve("shot", &mut |_| Some(format!("classLabel = \"transwarpdrive\"\nlifeSpan = 1\n{ord}"))).unwrap();
            let read = |profile| weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0
                .a2_special.map(|s| s.effect);
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                assert_eq!(read(profile), Some(A2Effect::TranswarpDrive { initial: Fixed::from_f64(value) }), "{profile:?} {ord}");
            }
            assert_eq!(read(crate::Profile::Sta1Classic), Some(A2Effect::TranswarpDrive { initial: Fixed::ZERO }), "{ord}");
            // Native builds no such special from this launcher, or one that reads no distance.
            assert!(matches!(read(crate::Profile::Native), None | Some(A2Effect::TranswarpDrive { initial: Fixed::ZERO })), "{ord}");
        }
    }

    #[test]
    fn the_containment_breach_reads_the_area_limit_and_disable_time_in_every_game() {
        let ordnance = sta_odf::resolve("shot", &mut |_| Some(
            "classLabel = \"containbreach\"\nspecialValue = 8\nspecialEnergyCost = 50\nlifeSpan = 1\n".to_owned()
        )).unwrap();
        for (limit, expected) in [("", 20), ("maxTargets = 4\n", 4), ("maxTargets = -1\n", 0)] {
            let launcher = sta_odf::resolve("fixture", &mut |_| Some(format!(
                "classLabel = \"areacannon\"\nspecial = 1\nhitCondition = 2\nrange = 400\n{limit}"
            ))).unwrap();
            let read = |profile| weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0;
            let a1 = read(crate::Profile::Sta1Classic);
            assert_eq!(a1.a2_special, Some(A2SpecialDef {
                target: A2Target::Immediate,
                effect: A2Effect::ContainmentBreach,
                duration: sta_core::seconds_to_ticks(8.0),
                flight: sta_core::seconds_to_ticks(1.0),
                max_targets: expected,
                hit_condition: 2,
                projectile: false,
            }));
            assert_eq!(a1.energy_cost, Fixed::from_int(50));
            assert_eq!(a1.a1_area_cannon, Some(crate::def::A1AreaCannon {
                max_targets: expected,
                relation: crate::def::A1AreaRelation::NonAllies,
            }));
            // The Armada II family builds the same effect (before: Armada I only).
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                assert_eq!(read(profile).a2_special, a1.a2_special, "{profile:?}");
            }
        }
        // It acts on its first update with a target, so even an area missile launches it as no projectile.
        let missile = sta_odf::resolve("fixture", &mut |_| Some(
            "classLabel = \"areamissile\"\nspecial = 1\nrange = 400\n".to_owned())).unwrap();
        let rule = weapon_def_for_profile("fixture", &missile, Some(&ordnance), crate::Profile::Fo4, false, &mut Vec::new()).0
            .a2_special.unwrap();
        assert_eq!((rule.effect, rule.projectile, rule.max_targets), (A2Effect::ContainmentBreach, false, 20));
    }

    /// Only the area launchers read `maxTargets` (absent: twenty) and `hitCondition`; another launcher takes all
    /// it finds and filters no relation (before: an absent cap was unlimited, and every launcher read both keys).
    #[test]
    fn only_area_launchers_read_the_target_cap_and_hit_condition() {
        let ordnance = sta_odf::resolve("myotron", &mut |_| Some("classLabel = \"myotron\"\nspecialValue = 5\n".to_owned())).unwrap();
        let rule = |class: &str, keys: &str, profile| {
            let launcher = sta_odf::resolve("fixture", &mut |_| Some(format!("classLabel = \"{class}\"\nspecial = 1\n{keys}"))).unwrap();
            let w = weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0;
            (w.area_launcher, w.a2_special.map(|r| (r.max_targets, r.hit_condition)))
        };
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            for class in ["areacannon", "areamissile"] {
                assert_eq!(rule(class, "", profile), (true, Some((20, 0))), "{profile:?} {class}");
                assert_eq!(rule(class, "maxTargets = 3\nhitCondition = 1\n", profile), (true, Some((3, 1))), "{profile:?} {class}");
            }
            assert_eq!(rule("cannon", "maxTargets = 3\nhitCondition = 1\n", profile), (false, Some((u32::MAX, 0))), "{profile:?}");
            // A negative value is one the area cannon does not know; for the missile it is 0.
            assert_eq!(rule("areacannon", "hitCondition = -1\n", profile).1, Some((20, u32::MAX)), "{profile:?}");
            assert_eq!(rule("areamissile", "hitCondition = -1\n", profile).1, Some((20, 0)), "{profile:?}");
        }
    }

    /// `class` is the ordnance's and `launcher` the weapon's own, so the two area launchers stay apart whatever they fire.
    #[test]
    fn a_weapon_keeps_its_launchers_class_beside_its_ordnances() {
        let ordnance = sta_odf::resolve("bolt", &mut |_| Some("classLabel = \"phaser\"\n".to_owned())).unwrap();
        for (class, missile) in [("areacannon", false), ("areamissile", true), ("cannon", false)] {
            let launcher = sta_odf::resolve("fixture", &mut |_| Some(format!("classLabel = \"{class}\"\n"))).unwrap();
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                let read = |ordnance| weapon_def_for_profile("fixture", &launcher, ordnance, profile, false, &mut Vec::new()).0;
                let w = read(Some(&ordnance));
                assert_eq!((w.class.0.as_str(), w.launcher_in(&["cannon", class]), w.launcher_in(&["phaser"]), w.is_area_missile()), ("phaser", true, false, missile), "{profile:?}");
                assert_eq!((read(None).class.0.as_str(), read(None).launcher.0.as_str()), (class, class), "{profile:?}: without ordnance");
            }
        }
    }

    /// Armada I special path: the area launchers read `maxTargets` (absent: the class cap) and `hitCondition`;
    /// another launcher of the same ordnance reads neither (before: every launcher read both, and an absent cap
    /// was zero, so the hold hit nothing).
    #[test]
    fn armada_one_special_launchers_read_the_target_keys_only_from_area_classes() {
        let ordnance = sta_odf::resolve("overload", &mut |_| Some("classLabel = \"warpcoreoverload\"\n".to_owned())).unwrap();
        let rule = |class: &str, keys: &str| {
            let launcher = sta_odf::resolve("fixture", &mut |_| Some(format!("classLabel = \"{class}\"\nspecial = 1\n{keys}"))).unwrap();
            let w = weapon_def_for_profile("fixture", &launcher, Some(&ordnance), crate::Profile::Sta1Classic, false, &mut Vec::new()).0;
            w.a1_special.map(|s| (s.limit, s.hit_condition))
        };
        for class in ["areacannon", "areamissile"] {
            assert_eq!(rule(class, ""), Some((AREA_LAUNCHER_TARGETS, 0)), "{class}");
            assert_eq!(rule(class, "maxTargets = 3\nhitCondition = 2\n"), Some((3, 2)), "{class}");
        }
        assert_eq!(rule("launcher", "maxTargets = 3\nhitCondition = 2\n"), Some((u32::MAX, 0)));
    }

    #[test]
    fn armada_one_regular_area_cannon_uses_launcher_target_rules() {
        use crate::def::{A1AreaCannon, A1AreaRelation};
        let ordnance = sta_odf::resolve("bolt", &mut |_| Some("classLabel = \"phaser\"\n".to_owned())).unwrap();
        for (keys, wanted) in [
            ("", A1AreaCannon { max_targets: 20, relation: A1AreaRelation::Any }),
            ("maxTargets = 5\nhitCondition = 2\n", A1AreaCannon { max_targets: 5, relation: A1AreaRelation::NonAllies }),
            ("maxTargets = -1\nhitCondition = 1\n", A1AreaCannon { max_targets: 0, relation: A1AreaRelation::NonEnemies }),
        ] {
            let launcher = sta_odf::resolve("fixture", &mut |_| Some(format!("classLabel = \"areacannon\"\n{keys}"))).unwrap();
            let read = |profile| weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0;
            let a1 = read(crate::Profile::Sta1Classic);
            assert_eq!(a1.class.0, "phaser");
            assert_eq!(a1.a1_area_cannon, Some(wanted));
            assert!(read(crate::Profile::Sta2Classic).a1_area_cannon.is_none());
        }
    }

    #[test]
    fn micro_drain_uses_the_keys_from_its_game() {
        let launcher = sta_odf::resolve("fixture", &mut |_| Some(
            "classLabel = \"areamissile\"\nspecial = 1\n".to_owned()
        )).unwrap();
        let ordnance = sta_odf::resolve("shot", &mut |_| Some(
            "classLabel = \"micro\"\nspecialEnergyDelay = 4\nspecialEnergyDrainRate = 40\nDrainTime = 5\nDrainRate = 100\naffectedSystem = 7\n".to_owned()
        )).unwrap();
        for (a1, seconds, system, rate) in [(true, 4.0, 9, 10), (false, 5.0, 1, 20)] {
            let profile = if a1 { crate::Profile::Sta1Classic } else { crate::Profile::Sta2Classic };
            let (weapon, _) = weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new());
            let rule = weapon.a2_special.unwrap();
            assert_eq!(rule.duration, sta_core::seconds_to_ticks(seconds));
            assert_eq!(rule.effect, A2Effect::MicroDrain { system, per_second: Fixed::from_int(rate) });
        }
    }

    /// The Armada II family reads `affectedSystem` as 0 (hull) or 1 (special energy); any other value takes
    /// the parent class's choice, special energy. No value reaches the crew or shield drains.
    #[test]
    fn micro_drain_other_affected_systems_drain_special_energy() {
        let launcher = sta_odf::resolve("fixture", &mut |_| Some("classLabel = \"areamissile\"\nspecial = 1\n".to_owned())).unwrap();
        for (value, system) in [(None, 0), (Some("0"), 0), (Some("1"), 1), (Some("7"), 1), (Some("8"), 1), (Some("10"), 1), (Some("-1"), 1)] {
            let text = format!("classLabel = \"micro\"\nDrainTime = 5\nDrainRate = 100\n{}", value.map_or(String::new(), |v| format!("affectedSystem = {v}\n")));
            let ordnance = sta_odf::resolve("shot", &mut |_| Some(text.clone())).unwrap();
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                let (weapon, _) = weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new());
                let Some(A2Effect::MicroDrain { system: read, .. }) = weapon.a2_special.map(|rule| rule.effect) else { panic!("{profile:?}: no drain") };
                assert_eq!(read, system, "{profile:?} affectedSystem = {value:?}");
            }
        }
    }

    /// The Armada II family's micro drain without `lifeSpan` flies with no time limit (`Tick::MAX`); a `lifeSpan` of
    /// zero or below gives no tick. Armada I keeps a flight of zero without the key.
    #[test]
    fn micro_drain_without_life_span_has_no_time_limit_in_the_armada_ii_family() {
        let launcher = sta_odf::resolve("fixture", &mut |_| Some("classLabel = \"areamissile\"\nspecial = 1\n".to_owned())).unwrap();
        let flight = |profile, life: Option<&str>| {
            let text = format!("classLabel = \"micro\"\nDrainTime = 5\nDrainRate = 100\n{}", life.map_or(String::new(), |v| format!("lifeSpan = {v}\n")));
            let ordnance = sta_odf::resolve("shot", &mut |_| Some(text.clone())).unwrap();
            weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.a2_special.unwrap().flight
        };
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            assert_eq!(flight(profile, None), sta_core::Tick::MAX, "{profile:?}");
            assert_eq!(flight(profile, Some("0")), 0, "{profile:?}");
            assert_eq!(flight(profile, Some("-2")), 0, "{profile:?}");
            assert_eq!(flight(profile, Some("2")), sta_core::seconds_to_ticks(2.0), "{profile:?}");
        }
        assert_eq!(flight(crate::Profile::Sta1Classic, None), 0);
    }

    /// Both area launchers fire a hologram emitter, which acts at once and does not fly. Armada I knows the area
    /// cannon's only.
    #[test]
    fn both_area_launchers_fire_a_hologram_emitter() {
        let ordnance = sta_odf::resolve("shot", &mut |_| Some("classLabel = \"holoemitter\"\nspecialValue = 5\nlifeSpan = 3\n".to_owned())).unwrap();
        for profile in crate::Profile::ALL {
            for class in ["areacannon", "areamissile"] {
                let launcher = sta_odf::resolve("fixture", &mut |_| Some(format!("classLabel = \"{class}\"\nspecial = 1\nneedTarget = 1\n"))).unwrap();
                let rule = weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.a2_special;
                let expected = match profile {
                    crate::Profile::Native => continue,
                    crate::Profile::Sta1Classic => class == "areacannon",
                    crate::Profile::Sta2Classic | crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 => true,
                };
                assert_eq!(
                    rule.map(|rule| (rule.effect, rule.target, rule.projectile)),
                    expected.then_some((A2Effect::Stock(crate::stock_special::StockSpecial::HoloEmitter), A2Target::Entity, false)),
                    "{profile:?} {class}",
                );
            }
        }
    }

    /// The clairvoyance reveals for its `specialValue` in Roots, for one second whatever the key says in the other
    /// games of the Armada II family.
    #[test]
    fn clairvoyance_takes_its_time_from_the_key_in_roots_only() {
        let launcher = sta_odf::resolve("fixture", &mut |_| Some("classLabel = \"areacannon\"\nspecial = 1\nneedTarget = 1\n".to_owned())).unwrap();
        for value in ["specialValue = 7\n", ""] {
            let ordnance = sta_odf::resolve("shot", &mut |_| Some(format!("classLabel = \"clairvoyance\"\n{value}"))).unwrap();
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                let rule = weapon_def_for_profile("fixture", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.a2_special.unwrap();
                let seconds = match (profile, value) {
                    (crate::Profile::Fo4, "") => 0.0,
                    (crate::Profile::Fo4, _) => 7.0,
                    _ => 1.0,
                };
                assert_eq!(rule.effect, A2Effect::Stock(crate::stock_special::StockSpecial::Clairvoyance));
                assert_eq!(rule.duration, sta_core::seconds_to_ticks(seconds), "{profile:?} {value}");
            }
        }
    }

    /// No game reads `duration` for the borg bore: without a life span its flight stays zero.
    #[test]
    fn borg_bore_flight_reads_no_duration() {
        let launcher = sta_odf::resolve("bore", &mut |_| Some("classLabel = \"toggleweapon\"\nspecial = 1\nordName = \"bore_shot\"\n".to_owned())).unwrap();
        for (lifespan, flight) in [(None, 0), (Some(2.0), sta_core::seconds_to_ticks(2.0))] {
            let text = format!("classLabel = \"borgbore\"\nduration = 9\nspecialValue = 1\n{}", lifespan.map_or(String::new(), |s| format!("lifeSpan = {s}\n")));
            let ordnance = sta_odf::resolve("bore_shot", &mut |_| Some(text.clone())).unwrap();
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo4] {
                let (weapon, _) = weapon_def_for_profile("bore", &launcher, Some(&ordnance), profile, false, &mut Vec::new());
                let rule = weapon.a2_special.unwrap();
                assert!(matches!(rule.effect, A2Effect::AutoAssimilator { .. }), "{profile:?}");
                assert_eq!(rule.flight, flight, "{profile:?} lifeSpan {lifespan:?}");
            }
        }
    }

    /// `targetRange` has no effect on any stock beam class: the tech assimilation class reads it and never
    /// uses it, the others never read it (read from the executable, static). No beam keeps a reach of it.
    #[test]
    fn no_stock_beam_takes_target_range() {
        use crate::stock_special::StockSpecial;
        for (launcher, ord_class) in [
            ("toggleweapon", "tech_assim_beam"),
            ("toggleweapon", "shield_disruptor"),
            ("toggleweapon", "cvoyantlink"),
            ("toggleweapon", "psidisrupt"),
            ("toggleweapon", "accelcannon"),
            ("toggleweapon", "resourceextractionbeam"),
            ("cannon", "colonybm"),
        ] {
            let gun = sta_odf::resolve("gun", &mut |_| Some(format!("classLabel = \"{launcher}\"\nspecial = 1\nordName = \"ray\"\nrange = 300\n"))).unwrap();
            let ray = sta_odf::resolve("ray", &mut |_| Some(format!("classLabel = \"{ord_class}\"\ntargetRange = 250\nlifeSpan = 1\n"))).unwrap();
            for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                let (weapon, _) = weapon_def_for_profile("gun", &gun, Some(&ray), profile, false, &mut Vec::new());
                let Some(A2Effect::Stock(StockSpecial::Beam { reach, .. })) = weapon.a2_special.map(|rule| rule.effect) else {
                    panic!("{profile:?} {ord_class}: no stock beam");
                };
                assert_eq!(reach, Fixed::ZERO, "{profile:?} {ord_class}");
            }
        }
    }

    /// The Armada II family's launchers take the ordnance's cost and never their own key; an ordnance without the key
    /// costs nothing. A generator pays its own, and Armada I keeps the launcher's key first.
    #[test]
    fn a_launched_special_costs_what_its_ordnance_names() {
        let resolve = |text: String| sta_odf::resolve("w", &mut |_| Some(text.clone())).unwrap();
        let cost = |profile, class: &str, ord_class: &str, own: &str, ord: &str| {
            let gun = resolve(format!("classLabel = \"{class}\"\nspecial = 1\nordName = \"o\"\nrange = 300\n{own}"));
            let shot = resolve(format!("classLabel = \"{ord_class}\"\nlifeSpan = 1\n{ord}"));
            let w = weapon_def_for_profile("w", &gun, Some(&shot), profile, false, &mut Vec::new()).0;
            assert!(w.a1_special.is_some() || w.a2_special.is_some(), "{profile:?} {class} {ord_class}: no special");
            w.energy_cost
        };
        let (own, ord) = ("specialEnergyCost = 30\n", "specialEnergyCost = 20\n");
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            for (class, ord_class) in [("toggleweapon", "psidisrupt"), ("areamissile", "myotron"), ("cannon", "nanitesordnance"),
                ("transriftweapon", "trans_rift"), ("transwarpconduit", "transwarpdrive")] {
                assert_eq!(cost(profile, class, ord_class, own, ord), Fixed::from_int(20), "{profile:?} {class}");
                assert_eq!(cost(profile, class, ord_class, "specialEnergyCost = 0\n", ord), Fixed::from_int(20), "{profile:?} {class}: own zero");
                assert_eq!(cost(profile, class, ord_class, own, ""), Fixed::ZERO, "{profile:?} {class}: free ordnance");
            }
            assert_eq!(cost(profile, "nebgeneration", "nebcreator", own, ord), Fixed::from_int(30), "{profile:?}: a generator");
        }
        assert_eq!(cost(crate::Profile::Sta1Classic, "cannon", "nanitesordnance", own, ord), Fixed::from_int(30), "Armada I");
    }

    /// With both keys set a colonizing beam and a cannon that fires at terrain only take the ordnance's cost.
    #[test]
    fn a_colonizing_beam_and_a_terrain_cannon_cost_what_their_ordnance_names() {
        let resolve = |text: &str| sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
        let read = |profile, gun: &str, shot: &str| weapon_def_for_profile("w", &resolve(gun), Some(&resolve(shot)), profile, false, &mut Vec::new()).0;
        let beam = "classLabel = \"launcher\"\nspecialEnergyCost = 30\n";
        let colony = "classLabel = \"colonybm\"\nlifeSpan = 3\ntransferTime = 2\nspecialEnergyCost = 40\n";
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            assert_eq!(read(profile, beam, colony).colonize_beam.unwrap().energy_cost, Fixed::from_int(40), "{profile:?}");
        }
        let cannon = "classLabel = \"cannonimp\"\ntargetTerrainOnly = 1\nspecialEnergyCost = 30\n";
        for profile in [crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            for (key, cost) in [("specialEnergyCost = 40\n", 40), ("", 0)] {
                let def = read(profile, cannon, &format!("classLabel = \"artillery\"\nlifeSpan = 1\n{key}"));
                assert!(def.fleet_policy.terrain_only && def.ground_ordnance.is_some(), "{profile:?}");
                assert_eq!(def.energy_cost, Fixed::from_int(cost), "{profile:?} {key}");
            }
        }
    }

    #[test]
    fn stock_a2_federation_class_pairs_use_shared_special_payload() {
        let launcher = sta_odf::resolve("gwcover", &mut |_| Some(
            "classLabel = \"areacannon\"\nspecial = 1\nordName = \"wcover\"\nmaxTargets = 4\nhitCondition = 2\n".to_owned()
        )).unwrap();
        let ordnance = sta_odf::resolve("wcover", &mut |_| Some(
            "classLabel = \"warpcoreoverload\"\nspecialEnergyCost = 600\nspecialValue = 25\n".to_owned()
        )).unwrap();
        let weapon = weapon_def_for_profile("gwcover", &launcher, Some(&ordnance), crate::Profile::Sta2Classic, false, &mut Vec::new()).0;
        assert_eq!(weapon.a1_special.map(|s| s.kind), Some(A1SpecialKind::EngineOverload));
        assert_eq!(weapon.energy_cost, Fixed::from_int(600));
    }

    fn special_for(profile: crate::Profile, launcher: &str, ordnance: &str) -> (WeaponDef, A2SpecialDef) {
        let launcher = sta_odf::resolve("w", &mut |_| Some(launcher.to_owned())).unwrap();
        let ordnance = sta_odf::resolve("o", &mut |_| Some(ordnance.to_owned())).unwrap();
        let weapon = weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0;
        let rule = weapon.a2_special.expect("special rule");
        (weapon, rule)
    }

    /// Only the Roots engine compares the key, and only with exactly 99 (read from the executables, static).
    #[test]
    fn a_turn_modifier_of_99_puts_out_the_chant_glow_in_roots_only() {
        use crate::Profile;
        let off = |profile, key: &str| {
            let launcher = sta_odf::resolve("w", &mut |_| Some("classLabel = \"areamissile\"\nordName = \"o\"\n".to_owned())).unwrap();
            let ordnance = sta_odf::resolve("o", &mut |_| Some(format!("classLabel = \"deathchant\"\nspecialValue = 10\n{key}"))).unwrap();
            weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.look.chant_glow_off
        };
        assert!(off(Profile::Fo4, "TurnModifier = 99.0\n") && off(Profile::Fo4, "turnModifier = 99\n"));
        for key in ["", "TurnModifier = 1\n", "TurnModifier = 98.5\n", "TurnModifier = 100\n"] {
            assert!(!off(Profile::Fo4, key), "{key}");
        }
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
            assert!(!off(profile, "TurnModifier = 99\n"), "{profile:?}");
        }
    }

    #[test]
    fn a_chant_ignores_the_turn_and_hit_modifiers_and_armada_one_also_the_speed_modifier() {
        let launcher = "classLabel = \"launcher\"\nspecial = 1\nordName = \"o\"\n";
        let ordnance = "classLabel = \"deathchant\"\nFireModifier = 2\nRepairModifier = 3\nDamageModifier = 4\n\
                        SpeedModifier = 5\nTurnModifier = 6\nHitModifier = 7\nspecialValue = 10\n";
        let effect = |profile| special_for(profile, launcher, ordnance).1.effect;
        let chant = |speed| A2Effect::DeathChant {
            fire: Fixed::from_int(2), repair: Fixed::from_int(3), damage: Fixed::from_int(4), speed: Fixed::from_int(speed),
        };
        assert_eq!(effect(crate::Profile::Sta2Classic), chant(5));
        assert_eq!(effect(crate::Profile::Fo4), chant(5));
        assert_eq!(effect(crate::Profile::Sta1Classic), chant(1));
    }

    /// The drones' damage keys are the launcher's own, with rows per target class, and `numDrones` is no factor.
    #[test]
    fn a_drones_weapon_reads_its_damage_and_time_from_the_launcher() {
        use crate::stock_special::StockSpecial;
        let read = |profile, keys: &str| {
            let odf = sta_odf::resolve("w", &mut |_| Some(format!("classLabel = \"drones_weapon\"\nspecial = 1\nneedTarget = 1\n{keys}"))).unwrap();
            let mut warnings = Vec::new();
            let weapon = weapon_def_for_profile("w", &odf, None, profile, false, &mut warnings).0;
            assert!(warnings.is_empty(), "{warnings:?}");
            weapon
        };
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let w = read(profile, "numDrones = 7\ndamageBase = 3\n\"hulk\" 9\ndamageVariance = 2\nduration = 4.9\nhullCrewModifier = 0.5\n");
            let rule = w.a2_special.unwrap();
            assert_eq!(rule.effect, A2Effect::Stock(StockSpecial::Drones), "{profile:?}");
            assert_eq!(rule.duration, sta_core::seconds_to_ticks(4.0), "whole seconds");
            let drones = w.drones.unwrap();
            let law = crate::OrdnanceCrewLoss { hull: Fixed::from_f64(0.5), ..Default::default() };
            assert_eq!(drones.against("tug"), (Fixed::from_int(3), Fixed::from_int(2), law));
            assert_eq!(drones.against("hulk"), (Fixed::from_int(9), Fixed::from_int(2), law));
            assert_eq!(read(profile, "").a2_special.unwrap().duration, sta_core::seconds_to_ticks(crate::stock_special::DRONES_SECONDS), "{profile:?}: the engine's own time");
        }
        assert!(read(crate::Profile::Sta1Classic, "").drones.is_none(), "Armada I has no such class");
    }

    #[test]
    fn specials_without_their_keys_take_the_engine_defaults() {
        use super::specials::{CHAIN_PULSAR_HITS, SELF_DESTRUCT_RADIUS, SELF_DESTRUCT_SECONDS};
        use crate::stock_special::{ASSIMILATION_SECONDS, Beam, StockSpecial};
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let (_, destruct) = special_for(profile, "classLabel = \"selfdestruct\"\nspecial = 1\n", "classLabel = \"phaser\"\n");
            assert_eq!((destruct.effect, destruct.duration), (A2Effect::SelfDestruct(Fixed::from_f64(SELF_DESTRUCT_RADIUS)), sta_core::seconds_to_ticks(SELF_DESTRUCT_SECONDS)));
            let (_, set) = special_for(profile, "classLabel = \"selfdestruct\"\nspecial = 1\nradius = 0\ntimer = 0\n", "classLabel = \"phaser\"\n");
            assert_eq!((set.effect, set.duration), (A2Effect::SelfDestruct(Fixed::ZERO), 0), "zero is a value");
            let (_, beam) = special_for(profile, "classLabel = \"toggleweapon\"\nspecial = 1\n", "classLabel = \"tech_assim_beam\"\n");
            let A2Effect::Stock(StockSpecial::Beam { effect: Beam::TechAssimilation { time }, .. }) = beam.effect else { panic!("{beam:?}") };
            assert_eq!(time, sta_core::seconds_to_ticks(ASSIMILATION_SECONDS));
        }
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo4] {
            let limit = |keys: &str| {
                let gun = sta_odf::resolve("w", &mut |_| Some("classLabel = \"minelayer\"\nspecial = 1\nordName = \"o\"\n".to_owned())).unwrap();
                let shot = sta_odf::resolve("o", &mut |_| Some(format!("classLabel = \"chainpulsar\"\n{keys}"))).unwrap();
                weapon_def_for_profile("w", &gun, Some(&shot), profile, false, &mut Vec::new()).0.a1_special.unwrap().limit
            };
            assert_eq!((limit(""), limit("maxHits = 0\n")), (CHAIN_PULSAR_HITS, 0), "{profile:?}");
        }
    }

    #[test]
    fn stock_gates_ignore_lifetime_and_drain_while_a1_compat_keeps_its_timer() {
        let launcher = "classLabel = \"wormholegen\"\nspecial = 1\nwormholeID = \"portal\"\nlifetime = 7\ndrainRate = 25\n";
        use crate::Profile::*;
        for profile in [Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4] {
            let (weapon, rule) = special_for(profile, launcher, "classLabel = \"phaser\"\n");
            assert_eq!(rule.duration, sta_core::Tick::MAX, "{profile:?}");
            assert_eq!(weapon.federation, Some(crate::def::FederationWeaponDef::Gate { portal: "portal".into(), drain: Fixed::from_int(25) }));
        }
        let odf = sta_odf::resolve("w", &mut |_| Some(launcher.to_owned())).unwrap();
        let weapon = weapon_def_for_profile("w", &odf, None, Sta2Classic, true, &mut Vec::new()).0;
        let rule = weapon.a2_special.unwrap();
        assert_eq!(rule.duration, sta_core::seconds_to_ticks(7.0));
        assert_eq!(weapon.federation, Some(crate::def::FederationWeaponDef::Gate { portal: "portal".into(), drain: Fixed::ZERO }));
    }

    #[test]
    fn armada_one_gate_digest_tracks_the_rate_but_not_the_unused_timer() {
        let digest = |keys: &str| {
            let launcher = format!("classLabel = wormholegen\nwormholeID = portal\nspecial = 1\n{keys}");
            let profile = crate::Profile::Sta1Classic;
            let (weapon, rule) = special_for(profile, &launcher, "classLabel = phaser\n");
            assert_eq!(rule.duration, sta_core::Tick::MAX);
            crate::ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon).build().unwrap().hash()
        };
        assert_eq!(digest(""), digest("lifetime = 2\ndrainRate = 0"));
        assert_eq!(digest("drainRate = 13"), digest("lifetime = 9\ndrainRate = 13"));
        assert_ne!(digest(""), digest("drainRate = 13"));
    }

    #[test]
    fn armada_two_black_holes_and_flux_waves_hold_full_size_for_the_engine_default() {
        let hole = "classLabel = \"blackholecreator\"\nexpansionTime = 2\nretractionTime = 3\ntimeAtMaxSize = 20\n";
        let flux = "classLabel = \"fluxwave\"\nexpansionTime = 2\nretractionTime = 3\ntimeAtMaxSize = 20\n";
        let launcher = "classLabel = \"toggleweapon\"\nspecial = 1\nordName = \"o\"\n";
        let held = |profile, ordnance| special_for(profile, launcher, ordnance).1.duration;
        let seconds = sta_core::seconds_to_ticks;
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::Fo4] {
            assert_eq!(held(profile, hole), seconds(2.0) + seconds(5.0) + seconds(3.0), "{profile:?}");
            assert_eq!(held(profile, flux), seconds(2.0) + seconds(5.0) + seconds(3.0), "{profile:?}");
        }
        assert_eq!(held(crate::Profile::Sta1Classic, hole), seconds(2.0) + seconds(20.0) + seconds(3.0));
    }

    /// Without `expansionTime` and `retractionTime` a flux wave grows and shrinks as long as the black hole
    /// creator does (before: zero).
    #[test]
    fn a_flux_wave_without_its_times_takes_the_black_hole_creators_defaults() {
        let launcher = "classLabel = \"toggleweapon\"\nspecial = 1\nordName = \"o\"\n";
        let seconds = sta_core::seconds_to_ticks;
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let held = |class: &str| special_for(profile, launcher, &format!("classLabel = \"{class}\"\n")).1.duration;
            assert_eq!(held("fluxwave"), seconds(10.0) + seconds(5.0) + seconds(5.0), "{profile:?}");
            assert_eq!(held("fluxwave"), held("blackholecreator"), "{profile:?}");
        }
    }

    /// Any `omegaType` but zero makes the tractor one for the omega object (read from the executables, static). Before:
    /// only 1 did.
    #[test]
    fn any_omega_type_but_zero_makes_an_omega_tractor() {
        let launcher = "classLabel = \"toggleweapon\"\nspecial = 1\nneedTarget = 1\nordName = \"o\"\n";
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            for (keys, omega) in [("", false), ("omegaType = 0\n", false), ("omegaType = 1\n", true), ("omegaType = 2\n", true), ("omegaType = -1\n", true)] {
                let federation = special_for(profile, launcher, &format!("classLabel = \"tractor_bm\"\n{keys}")).0.federation;
                assert_eq!(federation == Some(crate::def::FederationWeaponDef::OmegaTractor), omega, "{profile:?} {keys}");
            }
        }
    }

    /// Absent, `targetRange` is the tractor class's tow distance, not one (dormant in shipped data).
    #[test]
    fn a_tractor_without_target_range_tows_at_the_class_distance() {
        let launcher = "classLabel = \"toggleweapon\"\nspecial = 1\nneedTarget = 1\nordName = \"o\"\n";
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let tow = |keys: &str| special_for(profile, launcher, &format!("classLabel = \"tractor_bm\"\n{keys}")).1.effect;
            assert_eq!(tow(""), A2Effect::TractorBeam(Fixed::from_int(60)), "{profile:?}");
            assert_eq!(tow("targetRange = 25\n"), A2Effect::TractorBeam(Fixed::from_int(25)), "{profile:?}");
        }
    }

    /// The Uni drain rates keep their sign: a negative rate gives back (before: read as zero).
    #[test]
    fn uni_drain_rates_keep_their_sign() {
        let launcher = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nordName = \"o\"\n".to_owned())).unwrap();
        let ordnance = sta_odf::resolve("o", &mut |_| Some(
            "classLabel = \"unibeam\"\naffectedSystems = 1\ndrainShieldRate = -20\ndrainHullRate = -5\ndrainCrewRate = 3\n".to_owned())).unwrap();
        for profile in [crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let w = weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0;
            assert_eq!(w.uni_ordnance.unwrap().drain_rates,
                [Fixed::from_int(3), Fixed::from_int(-20), Fixed::ZERO, Fixed::from_int(-5)], "{profile:?}");
        }
    }

    /// The black hole belongs to the ordnance: a special cannon launching one opens it as the toggle does in the
    /// Armada II family (Armada I keeps the toggle alone).
    #[test]
    fn a_cannon_launching_a_black_hole_casts_it_outside_armada_one() {
        use crate::stock_special::StockSpecial;
        let ordnance = sta_odf::resolve("o", &mut |_| Some("classLabel = \"blackholecreator\"\nRadius = 20\n".to_owned())).unwrap();
        let launcher = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nspecial = 1\nneedTarget = 1\nordName = \"o\"\n".to_owned())).unwrap();
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let rule = weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.a2_special;
            let hole = rule.is_some_and(|r| matches!(r.effect, A2Effect::Stock(StockSpecial::Singularity { .. })));
            assert_eq!(hole, profile != crate::Profile::Sta1Classic, "{profile:?}");
        }
    }

    /// #1989: the reach starts at `Radius` x `initialScale` (default 0.1), the model scale is read, and only the
    /// Armada II family reads `centerEffectOnTarget`.
    #[test]
    fn black_holes_and_flux_waves_start_at_their_initial_scale_and_only_armada_two_centres_them() {
        use crate::stock_special::{ModelScale, StockSpecial};
        let launcher = "classLabel = \"toggleweapon\"\nspecial = 1\nordName = \"o\"\n";
        let keys = "Radius = 20\nmaxScale = 10\ninitialScale = 0.5\nvisualFactor = 2\ncenterEffectOnTarget = 1\n";
        let effect = |profile, class: &str, keys: &str| special_for(profile, launcher, &format!("classLabel = \"{class}\"\n{keys}")).1.effect;
        let model = ModelScale { initial: Fixed::from_f64(0.5), max: Fixed::from_int(10), visual: Fixed::from_int(2) };
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            match effect(profile, "blackholecreator", keys) {
                A2Effect::Stock(StockSpecial::Singularity { radius, start, centred, model: m, .. }) => {
                    assert_eq!((radius, start, centred, m), (Fixed::from_int(200), Fixed::from_int(10), true, model), "{profile:?}");
                }
                other => panic!("{other:?}"),
            }
            match effect(profile, "fluxwave", keys) {
                A2Effect::Stock(StockSpecial::FluxWave { radius, start, model: m, .. }) => {
                    assert_eq!((radius, start, m), (Fixed::from_int(200), Fixed::from_int(10), model), "{profile:?}");
                }
                other => panic!("{other:?}"),
            }
        }
        match effect(crate::Profile::Sta1Classic, "blackholecreator", keys) {
            A2Effect::Stock(StockSpecial::Singularity { start, centred, .. }) => assert_eq!((start, centred), (Fixed::from_int(10), false)),
            other => panic!("{other:?}"),
        }
        match effect(crate::Profile::Sta2Classic, "blackholecreator", "Radius = 20\nmaxScale = 10\n") {
            A2Effect::Stock(StockSpecial::Singularity { start, centred, model, .. }) => {
                assert_eq!((start, centred, model.visual), (Fixed::from_int(20) * Fixed::from_f64(0.1), false, Fixed::ONE));
            }
            other => panic!("{other:?}"),
        }
        // Without `maxScale` a flux wave grows to the class default, 10.1, from `initialScale`.
        match effect(crate::Profile::Sta2Classic, "fluxwave", "Radius = 20\n") {
            A2Effect::Stock(StockSpecial::FluxWave { radius, start, model, .. }) => {
                let max = Fixed::from_f64(10.1);
                assert_eq!((radius, start, model.max), (Fixed::from_int(20) * max, Fixed::from_int(20) * Fixed::from_f64(0.1), max));
            }
            other => panic!("{other:?}"),
        }
        // Drawn from a scale of a hundredth on, at `visualFactor` times the scale.
        assert_eq!(model.drawn(0.0), Some(1.0));
        assert_eq!(model.drawn(1.0), Some(20.0));
        let tiny = ModelScale { initial: Fixed::ZERO, ..model };
        assert_eq!(tiny.drawn(0.0), None);
    }

    #[test]
    fn armada_two_utritium_fields_and_extraction_beams_ignore_their_dead_keys() {
        use crate::stock_special::{Beam, FieldKind, StockSpecial};
        let beam = "classLabel = \"cannon\"\nspecial = 1\nordName = \"o\"\n";
        let field = |profile, count| match special_for(profile, beam,
            &format!("classLabel = \"utribeam\"\nscaleValue = 0.5\nscaleCount = {count}\n")).1.effect
        {
            A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, scale, .. }) => scale,
            other => panic!("{other:?}"),
        };
        // scale = 1 + scaleValue × the constructor default count of five.
        assert_eq!(field(crate::Profile::Sta2Classic, 2), Fixed::from_f64(3.5));
        assert_eq!(field(crate::Profile::Sta2Classic, 9), Fixed::from_f64(3.5));
        assert_eq!(field(crate::Profile::Sta1Classic, 2), Fixed::from_int(2));
        // The Fleet Operations cannon makes the field too, at its ordnance's cost; the stock engine has no such class.
        let cannon = "classLabel = \"cannonimp\"\nspecial = 1\ntargetLocation = 1\nneedTarget = 1\nAItargetLocation = 1\nordName = \"o\"\n";
        for profile in [crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let (w, rule) = special_for(profile, cannon, "classLabel = \"utribeam\"\nobjectName = \"thing\"\nspecialEnergyCost = 40\n");
            assert!(matches!(rule.effect, A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, .. })), "{profile:?}");
            assert_eq!((rule.target, w.stock_object.as_deref(), w.energy_cost), (A2Target::Point, Some("thing"), Fixed::from_int(40)), "{profile:?}");
        }
        let resolve = |text: &str| sta_odf::resolve("w", &mut |_| Some(text.to_owned())).unwrap();
        let stock = weapon_def_for_profile("w", &resolve(cannon), Some(&resolve("classLabel = \"utribeam\"\nobjectName = \"thing\"\n")), crate::Profile::Sta2Classic, false, &mut Vec::new()).0;
        assert_eq!(stock.a2_special, None);
        let toggle = "classLabel = \"toggleweapon\"\nspecial = 1\nordName = \"o\"\n";
        let ordnance = "classLabel = \"resourceextractionbeam\"\ndrainRate = 4\nextractionInterval = 3\n";
        match special_for(crate::Profile::Sta2Classic, toggle, ordnance).1.effect {
            A2Effect::Stock(StockSpecial::Beam { effect: Beam::ResourceExtraction { interval, .. }, .. }) => assert_eq!(interval, 1),
            other => panic!("{other:?}"),
        }
    }

    /// #1770: a shield-inversion ordnance with no `drainRate` drains at the engines' default
    /// rate; an authored zero stays zero. Invented values.
    #[test]
    fn shield_inversion_drain_defaults_when_absent() {
        let toggle = "classLabel = \"toggleweapon\"\nspecial = 1\nordName = \"o\"\n";
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let rate = |ordnance: &str| match special_for(profile, toggle, ordnance).1.effect {
                A2Effect::ShieldInversion(rate) => rate,
                other => panic!("{profile:?}: {other:?}"),
            };
            assert_eq!(rate("classLabel = \"shieldinv\"\n"), Fixed::from_int(10), "{profile:?}");
            assert_eq!(rate("classLabel = \"shieldinv\"\ndrainRate = 0\n"), Fixed::ZERO, "{profile:?}");
            assert_eq!(rate("classLabel = \"shieldinv\"\ndrainRate = 3\n"), Fixed::from_int(3), "{profile:?}");
        }
    }

    #[test]
    fn bio_pulses_wait_main_delay_only_and_take_the_constructor_defaults() {
        use crate::stock_special::{Beam, StockSpecial};
        let group = "classLabel = \"biopulse\"\nspecial = 1\nmultiReqClass0 = \"f\"\nmultiReqMin0 = 1\nmultiReqClass1 = \"b\"\nmultiReqMin1 = 2\n";
        let pulse = |profile, keys: &str| match special_for(profile, &format!("{group}{keys}"), "") {
            (w, A2SpecialDef { effect: A2Effect::Stock(StockSpecial::Beam { effect: Beam::BioPulse { charge, rate, .. }, drain, .. }), duration, .. }) =>
                (charge, rate, drain, duration, w.duration),
            other => panic!("{other:?}"),
        };
        let seconds = sta_core::seconds_to_ticks;
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            // chargeDelay has no effect; mainDelay alone counts.
            let (charge, rate, drain, duration, beam) = pulse(profile, "chargeDelay = 5\nmainDelay = 2\ndamageRate = 30\nspecialEnergyLossRate = 7\n");
            assert_eq!((charge, rate, drain), (seconds(2.0), Fixed::from_int(30), Fixed::from_int(7)), "{profile:?}");
            // No time limit: the special energy ends the pulse.
            assert_eq!((duration, beam), (sta_core::Tick::MAX, sta_core::Tick::MAX), "{profile:?}");
            let (charge, rate, drain, ..) = pulse(profile, "");
            assert_eq!((charge, rate, drain), (seconds(1.0), Fixed::from_int(100), Fixed::from_int(100)), "{profile:?}");
        }
    }

    #[test]
    fn only_armada_ii_plasma_cannons_delay_a_caster_weapon() {
        let launch = sta_odf::resolve("w", &mut |_| Some(
            "classLabel = \"launcher\"\nspecial = 1\nneedTarget = 1\nordName = \"o\"\n".to_owned()
        )).unwrap();
        let ordnance = sta_odf::resolve("o", &mut |_| Some(
            "classLabel = \"plasmacannon\"\ndisableWeapon = 2\ndisableTime = 3\n".to_owned()
        )).unwrap();
        let effect = |profile| weapon_def_for_profile("w", &launch, Some(&ordnance), profile, false, &mut Vec::new())
            .0.a2_special.map(|s| s.effect);
        assert_eq!(effect(crate::Profile::Sta2Classic), Some(A2Effect::PlasmaOverload { mount: 1, delay: sta_core::seconds_to_ticks(3.0) }));
        assert_eq!(effect(crate::Profile::Sta1Classic), Some(A2Effect::Plasma));
    }

    /// #2387: the repulsion field's push belongs to its ordnance, so a plain launcher firing it pushes as a
    /// cannon does, flying to its target first; so does the Fleet Operations 4 and Roots hooks' own cannon.
    #[test]
    fn any_launcher_class_firing_a_repulsion_field_pushes() {
        use crate::stock_special::StockSpecial;
        let ordnance = sta_odf::resolve("o", &mut |_| Some("classLabel = \"rfield\"\nrepulsionForce = 7\n".to_owned())).unwrap();
        let (roots, fo4, fo3) = (crate::Profile::Fo4, crate::Profile::FleetOps4, crate::Profile::Fo3);
        let all = [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, fo3, fo4, roots];
        for (class, profiles, flies) in [
            ("cannon", &all[..], &[][..]), ("launcher", &all[..], &all[..]), ("cannonimp", &[fo3, fo4, roots][..], &[fo4, roots][..]),
        ] {
            let launch = sta_odf::resolve("w", &mut |_| Some(
                format!("classLabel = \"{class}\"\nspecial = 1\nneedTarget = 1\nordName = \"o\"\n")
            )).unwrap();
            for &profile in profiles {
                let special = weapon_def_for_profile("w", &launch, Some(&ordnance), profile, false, &mut Vec::new())
                    .0.a2_special.unwrap_or_else(|| panic!("{class} {profile:?}"));
                assert_eq!(special.effect, A2Effect::Stock(StockSpecial::Repulsion { force: Fixed::from_int(7), wave: None }), "{class} {profile:?}");
                assert_eq!(special.projectile, flies.contains(&profile), "{class} {profile:?}");
            }
        }
    }

    /// A commando team's `timeDelay` becomes the special's duration, in Armada I and the Armada II family.
    #[test]
    fn a_commando_team_reads_its_time_delay() {
        let launch = sta_odf::resolve("w", &mut |_| Some(
            "classLabel = \"launcher\"\nspecial = 1\nordName = \"o\"\n".to_owned()
        )).unwrap();
        for (text, seconds) in [("partySize = 4\ntimeDelay = 5\n", 5.0), ("partySize = 4\n", 0.0)] {
            let ordnance = sta_odf::resolve("o", &mut |_| Some(format!("classLabel = \"klingoncommandoteam\"\n{text}"))).unwrap();
            for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
                let special = weapon_def_for_profile("w", &launch, Some(&ordnance), profile, false, &mut Vec::new())
                    .0.a2_special.expect("a commando special");
                assert_eq!(special.effect, A2Effect::Commando(Fixed::from_int(4)), "{profile:?}");
                assert_eq!(special.duration, sta_core::seconds_to_ticks(seconds), "{profile:?}");
            }
        }
    }

    fn probe_in(profile: crate::Profile, launcher: &str, ordnance: &str) -> Option<crate::def::ProbeDef> {
        let w = sta_odf::resolve("w", &mut |_| Some(format!("classLabel = \"areacannon\"\nordName = \"o\"\nrange = 400\n{launcher}"))).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some(format!("classLabel = \"probetorpedo\"\n{ordnance}"))).unwrap();
        weapon_def_for_profile("w", &w, Some(&o), profile, false, &mut Vec::new()).0.probe
    }

    /// The probe torpedo behind a non-special area launcher, in every Armada II family game: its scan reach, its
    /// life (none: for ever) and the launcher's target cap and filter; `detectCloak` counts in Roots only.
    #[test]
    fn an_area_launcher_fires_probes_in_the_armada_two_family() {
        let ord = "rangeScan = 650\nlifeSpan = 3\ndetectCloak = 1\n";
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let probe = probe_in(profile, "maxTargets = 2\nhitCondition = 1\n", ord).expect("a probe launcher");
            assert_eq!(probe.scan, Fixed::from_int(650), "{profile:?}");
            assert_eq!(probe.life, Some(sta_core::seconds_to_ticks(3.0)), "{profile:?}");
            assert_eq!((probe.max_targets, probe.hit_condition), (2, 1), "{profile:?}");
            assert_eq!(probe.sees_cloaked, profile == crate::Profile::Fo4, "{profile:?}");
        }
        let defaults = probe_in(crate::Profile::Fo4, "", "").unwrap();
        assert_eq!((defaults.scan, defaults.life, defaults.sees_cloaked), (Fixed::from_int(200), None, false));
        assert_eq!(defaults.max_targets, AREA_LAUNCHER_TARGETS);
        // Armada I, Native, a special launcher and another launcher class fire no probe.
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Native] {
            assert_eq!(probe_in(profile, "", ord), None, "{profile:?}");
        }
        assert_eq!(probe_in(crate::Profile::Fo4, "special = 1\n", ord), None);
        let w = sta_odf::resolve("w", &mut |_| Some("classLabel = \"cannon\"\nordName = \"o\"\n".to_owned())).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some("classLabel = \"probetorpedo\"\n".to_owned())).unwrap();
        assert_eq!(weapon_def_for_profile("w", &w, Some(&o), crate::Profile::Fo4, false, &mut Vec::new()).0.probe, None);
    }

    /// A special `minelayer` with a probe releases one at the press, in every Armada II family game: it has the probe's
    /// keys and its cost, and no target.
    #[test]
    fn a_special_minelayer_releases_a_probe_in_the_armada_two_family() {
        use crate::stock_special::StockSpecial;
        let w = sta_odf::resolve("w", &mut |_| Some("classLabel = \"minelayer\"\nspecial = 1\nneedTarget = 0\nmaxTargets = 3\nordName = \"o\"\n".to_owned())).unwrap();
        let o = sta_odf::resolve("o", &mut |_| Some("classLabel = \"probetorpedo\"\nrangeScan = 650\nlifeSpan = 3\nshotSpeed = 50\nspecialEnergyCost = 7\n".to_owned())).unwrap();
        for profile in crate::Profile::ALL {
            let d = weapon_def_for_profile("w", &w, Some(&o), profile, false, &mut Vec::new()).0;
            if !profile.is_armada2() {
                assert_eq!((d.probe, d.a2_special), (None, None), "{profile:?}");
                continue;
            }
            let special = d.a2_special.expect("a special");
            assert_eq!((special.effect, special.target), (A2Effect::Stock(StockSpecial::Probe), A2Target::Immediate), "{profile:?}");
            let probe = d.probe.expect("its probe");
            assert_eq!((probe.scan, probe.life, probe.max_targets), (Fixed::from_int(650), Some(sta_core::seconds_to_ticks(3.0)), 0), "{profile:?}");
            assert_eq!((d.energy_cost, d.shot_speed), (Fixed::from_int(7), Fixed::from_int(50)), "{profile:?}");
        }
    }

    /// The hooks' torpedo class runs the stock missile routine: its `lifeSpan` is read for the flight
    /// where a Fleet Operations hook defines the class, and nowhere else.
    #[test]
    fn uni_torpedo_life_is_read_where_a_hook_defines_the_class() {
        for profile in crate::Profile::ALL {
            let d = def_in(profile, "unitorpedo", "lifeSpan = 3\n");
            assert_eq!(d.kind, WeaponKind::Projectile, "{profile:?}");
            let read = profile.has_fo_hook();
            assert_eq!(d.base.life_span, read.then(|| Fixed::from_int(3)), "{profile:?}");
            assert_eq!(flies_as_torpedo(profile, "unitorpedo"), read, "{profile:?}");
            assert!(flies_as_torpedo(profile, "photontorpedo"), "{profile:?}");
        }
    }

    /// The Armada II engine's plain missile class runs its torpedoes' missile routine: its `lifeSpan`
    /// is read for the flight in every Armada II game, not in Armada I or Native.
    #[test]
    fn missile_life_is_read_in_the_armada2_family() {
        for profile in crate::Profile::ALL {
            let d = def_in(profile, "missile", "lifeSpan = 3\n");
            assert_eq!(d.kind, WeaponKind::Projectile, "{profile:?}");
            let read = profile.is_armada2();
            assert_eq!(d.base.life_span, read.then(|| Fixed::from_int(3)), "{profile:?}");
            assert_eq!(flies_as_torpedo(profile, "missile"), read, "{profile:?}");
        }
    }
}
