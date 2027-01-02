//! [`UnitDef`] from a unit's resolved ODF (CON-03). See [`crate::odf`].
//!
//! Keys read (all optional; absent means zero or empty unless noted):
//!
//! | field | key |
//! |---|---|
//! | `class`, `race` | `classLabel`, `race` |
//! | `model`, `scale` | `basename` (else the ODF's own name), `ScaleSOD` |
//! | `hull` | `maxHealth`, also the start hull (`curHealth` is read in no profile; `initial_hull` stays `None`) |
//! | `shields`, `initial_shields` | `maxShields` (not Armada I; the singular `maxShield` is read by no game), `curShield`/`curShields` (Native only), `shieldRate` per second; A2/FO absent strength inherits health |
//! | `crew`, `maximum_crew` | `crewCost` (starting/build amount), optional `maximumCrew` (otherwise `crewCost`) |
//! | `transport` | `transporter`, `assault`, `boardingPartyStrength` (1.0; not Armada I), `disableShieldsOnTransport` (true), `weldingAnimSpeed`, `shieldDelay`, `eventTransport` (SIM-46 P0, typed only) |
//! | `facility`, `has_crew` | optional `facility`, `has_crew` flags for station recrewing; explicit false is preserved |
//! | `sensor` | `rangeScan` |
//! | `attack_power` | `attackPower` (absent: `None`) |
//! | `freighter_size` | `freighterSize` (Fleet Operations hooks only; absent: `None`) |
//! | `movement` | the physics ODF named by `physicsFile`, see [`movement`] |
//! | `hardpoints` | `weapon<n>` with `weaponHardPoints<n>` (first node named); `STA64_fireArc<n>` the slot's own arc half-width in radians |
//! | `build` | `dilithiumCost`, `latinumCost`, `metalCost`, `biomatterCost`, `buildTime` seconds, `officerCost`, `buildItem<n>` |
//! | `repair` | authored `enginesRepairTime`, `weaponsRepairTime`, `shieldGeneratorRepairTime`, `lifeSupportRepairTime`, `sensorsRepairTime` seconds per system hit point before runtime modifiers; `repairFacility`, `repairHardpoint`, `repairSide`, `canShipyardRepair` (metadata only; no effective defaults) |
//! | `sounds` | the unit voice keys of [`crate::VoiceTopic`] (`eventSelect`, `eventMove`, `eventAttack`, ... and the Fleet Operations combat variants), `ambientSound` (event and file names, resolved by the client), `ambientMinimumFactor` / `ambientMaximumFactor` (not Armada I), `constructionVoice` (Fleet Operations hooks only) |
//! | `fx` | `fireball` |
//! | specials, mining | `maxSpecialEnergy`, `specialEnergyRate`, `miner` (`miner = 0` says not a miner even for class `freighter`: [`UnitDef::mines`]), `maxdilithium` (Armada I: `maxScrap`), the Armada II family's per-slot holds `max<slot>` (`holds`), `miningRate` (Native only), `dilithiumTransferRate`, `resource`, `freighterName` (a mining station's free unit, `free_unit`); the latinum freighter and destroyed-cost keys: `crate::freight` |

use sta_core::{Fixed, TICK_HZ};
use sta_odf::Odf;

use crate::def::{BorgFlight, BorgLinear, ClassLabel, Controller, DefRef, FlightControl, Hardpoint, MoveStats, PitchServo, ShieldDef, SmoothAttitude, UnitDef};
use crate::odf::{numbered, stem, words, Reader};
use crate::Warning;

/// Movement limits from a physics ODF: `STATIC` unless `impulseSpeed` is
/// positive. `forwardAccel` is a reciprocal of seconds to full speed: speed
/// changes by `forwardAccel * impulseSpeed` per second (our reading). Missing
/// keys take [`MoveStats::default`]'s values.
pub fn movement(phys: Option<&Odf>, file: &str, warnings: &mut Vec<Warning>) -> MoveStats {
    let Some(ph) = phys else { return MoveStats::STATIC };
    let mut r = Reader { odf: ph, file, warnings };
    movement_from_keys(|key| r.num(key), false)
}

/// `impulseSpeed` of a craft whose physics file has a positive `combatSpeed` and no
/// `impulseSpeed`: the craft root class value (read from the executable, static).
const A2_ROOT_IMPULSE_SPEED: f64 = 30.0;
/// `tooCloseToTurn` when the physics file sets none: the craft root class value (read from the
/// executable, static).
const A2_ROOT_TOO_CLOSE_TO_TURN: f64 = 25.0;
/// The craft root class stores `pathLeadDistance` squared; its root value is this square, so the
/// absent lead is its single-precision square root (read from the executable, static).
const A2_ROOT_PATH_LEAD_SQUARED: f32 = 30.0;

/// Movement under the Armada II engine (Sta2Classic, Fo3, FleetOps4, Fo4):
/// [`movement`] plus the engine's rules for the physics file. `combat` is the
/// ODF the physics file's `combatPhysicsFile` names, where it resolves.
///
/// - The file counts only with `combatSpeed > 0`; otherwise the craft gets no
///   control: it never moves or turns, and the file's other keys are ignored. STA64 makes
///   the unit static, with a load warning only when the file sets a positive `impulseSpeed`.
///   The class then keeps its parent's speeds, `tooCloseToTurn` and `pathLeadDistance`, which nothing
///   that moves or steers a craft without a control reads (read from the executables and
///   the Fleet Operations hooks, static; the same in every Armada II family game).
/// - `physics` picks the control class ([`FlightControl::of_value`]); a Borg
///   craft's keys are read into [`BorgFlight`].
/// - Absent `impulseSpeed`, `tooCloseToTurn` and `pathLeadDistance` take the craft root
///   class's values ([`A2_ROOT_IMPULSE_SPEED`] and the two after it), not STA64's own.
pub(crate) fn a2_movement(phys: Option<&Odf>, combat: Option<&Odf>, file: &str, warnings: &mut Vec<Warning>) -> MoveStats {
    let Some(ph) = phys else { return MoveStats::STATIC };
    // With a positive `combatSpeed` the engine reads the motion keys from the physics file with
    // the craft root class's values as defaults: no craft class overrides them (read from the
    // executable, static).
    let combat_ok = Reader { odf: ph, file, warnings: &mut *warnings }.num("combatSpeed").is_some_and(|v| v > 0.0);
    let mut r = Reader { odf: ph, file, warnings: &mut *warnings };
    let mut m = movement_from_keys(|key| match key {
        "impulseSpeed" if combat_ok => Some(r.num(key).unwrap_or(A2_ROOT_IMPULSE_SPEED)),
        // A Boolean, read below with the engines' Boolean rule.
        "turnControlSquared" => None,
        _ => r.num(key),
    }, false);
    // `tooCloseForWarp` and `headingCloseEnoughForWarp` are ignored on purpose: the Armada II
    // engine and the Fleet Operations hooks have no reader for either (read from the executable
    // and hooks, static), so a plain move never warps here. Armada I and Native keep them.
    (m.too_close_for_warp, m.heading_close_for_warp) = (Fixed::ZERO, Fixed::ZERO);
    if m.max_speed <= Fixed::ZERO {
        // No speed, but a positive `combatSpeed` is still the class's value, as the engine reads
        // it (it also gives the craft its movement control, `UnitDef::movement_control`).
        if combat_ok && let Some(v) = (Reader { odf: ph, file, warnings }).num("combatSpeed") {
            m.combat_speed = Fixed::from_f64(v);
        }
        return m;
    }
    let mut r = Reader { odf: ph, file, warnings };
    if r.num("combatSpeed").is_none_or(|v| v <= 0.0) {
        warnings.push(Warning::new(file, "physics file has no positive combatSpeed; the unit does not move (Armada II engine rule)"));
        return MoveStats::STATIC;
    }
    m.too_close_to_turn = Fixed::from_f64(r.num("tooCloseToTurn").unwrap_or(A2_ROOT_TOO_CLOSE_TO_TURN).max(0.0));
    // The engine keeps the square of `pathLeadDistance`, so a negative value acts as its size.
    m.path_lead = r.num("pathLeadDistance").map_or_else(|| Fixed::from_f64(f64::from(A2_ROOT_PATH_LEAD_SQUARED.sqrt())), |v| Fixed::from_f64(v.abs()));
    // `turnControlSquared` is the engines' Boolean read (`true`, `false`, else the whole-number
    // prefix non-zero), so `0.5` is false and `1.5` true (read from the executable, static).
    if let Some(v) = r.flag("turnControlSquared") {
        m.turn_control_squared = v;
    }
    m.control = FlightControl::of_value(ph.str("physics"));
    if m.control != FlightControl::Borg {
        m.attitude = smooth_attitude(|key| Reader { odf: ph, file, warnings: &mut *warnings }.num(key));
    }
    match m.control {
        FlightControl::Smooth => {}
        FlightControl::Borg => m.borg = Some(borg_flight(ph, combat, file, warnings)),
        // TODO(hover): an Armada II hover model; interim (STA64): flies smooth.
        FlightControl::Hover => warnings.push(Warning::new(file, match ph.str("physics") {
            Some(v) => format!("physics \"{v}\" selects the hover control, which STA64 does not have yet; the unit flies smooth (interim)"),
            None => "physics is absent, which selects the hover control; STA64 does not have it yet and the unit flies smooth (interim)".to_owned(),
        })),
    }
    m
}

/// The smooth control's pitch and roll keys (Armada II engine; Armada I and Native have no
/// reader). `None` when the file sets none of them. Under the original a key the file leaves
/// out is undefined; every shipped smooth file sets them all. STA64's values for an absent key
/// (interim): no `pitchOmega` means no pitch servo (heights move by STA64's straight line), an
/// absent `pitchAlpha` is 1, the two at-rest fractions 1 (no change), `pitchDefault` 0,
/// `pitchDefaultSpeed` 0 (hold the pitch) and `rollCoupling` 0 (no bank). Negative rates and
/// accelerations count as zero; `pitchDefaultSpeed` keeps its sign (zero or less holds).
pub(crate) fn smooth_attitude(mut num: impl FnMut(&str) -> Option<f64>) -> Option<SmoothAttitude> {
    let omega = num("pitchOmega");
    let roll = num("rollCoupling");
    let rest = ["pitchAlpha", "pitchDefault", "pitchDefaultSpeed", "pitchOmegaFractionAtRest", "pitchAlphaFractionAtRest"]
        .map(&mut num);
    if omega.is_none() && roll.is_none() && rest.iter().all(Option::is_none) {
        return None;
    }
    let f = Fixed::from_f64;
    let [alpha, default, default_speed, omega_at_rest, alpha_at_rest] = rest;
    let pitch = omega.map(|omega| PitchServo {
        omega: f(omega.max(0.0)),
        alpha: f(alpha.unwrap_or(1.0).max(0.0)),
        omega_at_rest: f(omega_at_rest.unwrap_or(1.0)),
        alpha_at_rest: f(alpha_at_rest.unwrap_or(1.0)),
        default: f(default.unwrap_or(0.0)),
        default_speed: f(default_speed.unwrap_or(0.0)),
    });
    Some(SmoothAttitude { pitch, roll_coupling: f(roll.unwrap_or(0.0)) })
}

/// Values for Borg keys absent from both files. The original leaves such a
/// field undefined (its parameter set is allocated without initialising it);
/// these are its unused initialiser's values (read from the executable,
/// static). Interim (STA64): a defined value for an undefined one.
const BORG_ABSENT: [(&str, f64); 6] = [
    ("braccelControlStiffness", 10.0),
    ("frontBackInertia", 2.0),
    ("tooSlowToTurn", 1.0),
    ("maxRotationSpeed", 0.25),
    ("rotationAcceleration", 2.0),
    ("rotationStiffness", 1.0),
];

/// A Borg craft's keys: set 0 from `phys`, set 1 from `combat` over `phys`;
/// the spin keys from set 1. A key absent from both files takes
/// [`BORG_ABSENT`] with a warning: every Armada II engine, the Fleet Operations allocators
/// included, leaves it as uninitialised memory (read from the executables and hooks, static).
/// Negative values count as zero (interim, STA64; the originals do not clamp).
pub(crate) fn borg_flight(phys: &Odf, combat: Option<&Odf>, file: &str, warnings: &mut Vec<Warning>) -> BorgFlight {
    let set1: Vec<&Odf> = combat.into_iter().chain([phys]).collect();
    // A key absent from set 1 is absent from set 0 too: warn once, on the set read last.
    let mut read = |odfs: &[&Odf], key: &str, warn: bool| {
        let found = odfs.iter().find_map(|odf| Reader { odf, file, warnings: &mut *warnings }.num(key));
        let value = found.unwrap_or_else(|| {
            let default = BORG_ABSENT.iter().find(|(k, _)| *k == key).map_or(0.0, |(_, v)| *v);
            if warn {
                warnings.push(Warning::new(file, format!(
                    "Borg physics key {key} is absent; the original leaves it undefined, STA64 uses {default} (interim)"
                )));
            }
            default
        });
        // No engine clamps these: a negative stiffness gives a non-number and the others reverse
        // thrust or spin (read from the executable, static). Interim (STA64): zero instead, with a
        // warning; for `tooSlowToTurn` zero behaves exactly as a negative value.
        if value < 0.0 && warn && key != "tooSlowToTurn" {
            warnings.push(Warning::new(file, format!(
                "Borg physics key {key} = {value} is negative; the original does not clamp it and the craft misbehaves, STA64 uses 0 (interim)"
            )));
        }
        Fixed::from_f64(value.max(0.0))
    };
    let mut linear = |odfs: &[&Odf], warn: bool| BorgLinear {
        braccel_control_stiffness: read(odfs, "braccelControlStiffness", warn),
        front_back_inertia: read(odfs, "frontBackInertia", warn),
        too_slow_to_turn: read(odfs, "tooSlowToTurn", warn),
    };
    let sets = [linear(&[phys], true), linear(&set1, false)];
    BorgFlight {
        sets,
        max_rotation_speed: read(&set1, "maxRotationSpeed", true),
        rotation_acceleration: read(&set1, "rotationAcceleration", true),
        rotation_stiffness: read(&set1, "rotationStiffness", true),
    }
}

pub(crate) fn movement_from_keys(mut num: impl FnMut(&str) -> Option<f64>, armada_one: bool) -> MoveStats {
    let mut speed = num("impulseSpeed").unwrap_or(0.0);
    if armada_one && speed <= 0.0 {
        speed = num("maxForwardSpeed").unwrap_or(0.0);
    }
    if speed <= 0.0 {
        return MoveStats::STATIC;
    }
    let m = MoveStats::from_f32(
        speed as f32,
        num("forwardAccel").unwrap_or(1.0) as f32,
        num("turnOmega").unwrap_or(1.0) as f32,
        num("turnAlpha").unwrap_or(1.0) as f32,
        num("turnOmegaFractionAtRest").unwrap_or(0.2) as f32,
    );
    let mut m = with_smooth_keys(m, &mut num);
    // Kept only where the unit's `brake_accel` feature is on (`crate::odf` clears it elsewhere).
    // An explicit zero is kept: the hooks then never accelerate on a zero request.
    if let Some(v) = num("backwardAccel").filter(|v| *v >= 0.0) {
        m.backward_accel = Some(Fixed::from_f64(v));
    }
    if let Some(v) = num("warpSpeed").filter(|v| *v > 0.0) {
        m.warp_speed = Fixed::from_f64(v);
    }
    // Armada I's warp-on-move keys (SIM-64); an ODF without `tooCloseForWarp` never asks.
    if let Some(v) = num("tooCloseForWarp").filter(|v| *v > 0.0) {
        m.too_close_for_warp = Fixed::from_f64(v);
        m.heading_close_for_warp = Fixed::from_f64(num("headingCloseEnoughForWarp").unwrap_or(0.0).clamp(0.0, 180.0));
    }
    m
}

/// A field object's `damageValue`: the Armada II engine stores an ion storm's as a whole number
/// (the fraction dropped toward zero) and deals it only when that is not zero (read from the
/// executable, static; the same in the Fleet Operations engines). Other classes and the other
/// profiles keep the value as written.
fn hazard_damage(class: &str, profile: crate::Profile, value: Fixed) -> Fixed {
    if profile.is_armada2() && class == "ionstorm_obj" {
        // Integer division drops the fraction toward zero, as the engine's whole-number read does.
        Fixed::from_bits(value.to_bits() / Fixed::ONE.to_bits() * Fixed::ONE.to_bits())
    } else {
        value
    }
}

/// `m` with the smooth-physics keys (SIM-15) a physics ODF sets; keys it
/// leaves out keep `m`'s values. `num` reads one key as a number.
pub(crate) fn with_smooth_keys(mut m: MoveStats, mut num: impl FnMut(&str) -> Option<f64>) -> MoveStats {
    let mut get = |key: &str, at_least: f64| num(key).map(|v| Fixed::from_f64(v.max(at_least)));
    if let Some(v) = get("combatSpeed", 0.0).filter(|v| *v > Fixed::ZERO) {
        m.combat_speed = v;
    }
    if let Some(v) = get("turnAlphaFractionAtRest", 0.0) {
        m.turn_alpha_at_rest = v.min(Fixed::ONE);
    }
    if let Some(v) = get("tooCloseToTurn", 0.0) {
        m.too_close_to_turn = v;
    }
    if let Some(v) = get("pathLeadDistance", 0.0) {
        m.path_lead = v;
    }
    if let Some(v) = get("turnControlAngle", 0.0) {
        m.turn_control_angle = v;
    }
    if let Some(v) = get("turnControlSquared", 0.0) {
        m.turn_control_squared = v != Fixed::ZERO;
    }
    if let Some(v) = get("forwardControlDistance", 0.0) {
        m.forward_control_distance = v;
    }
    m
}

/// Resource id for a node's `resource` text when nothing better is known
/// (stock names; [`crate::odf::load_with`] replaces it with the node ODF's
/// `amt<slot>` keys and the profile's own words).
fn resource_id(text: &str) -> u8 {
    crate::ResourceModel::default().slot_of_text(text).unwrap_or(0) as u8
}

/// The definition of the unit `name`; `phys` is its resolved physics ODF.
/// Weapon and build references carry ODF names only; [`crate::odf::load_with`]
/// drops those that are not defined and fills the arcs.
pub fn unit_def(name: &str, odf: &Odf, phys: Option<&Odf>, warnings: &mut Vec<Warning>) -> UnitDef {
    let mut unit = unit_def_for_profile(name, odf, phys, None, crate::Profile::Native, false, warnings);
    if odf.bool("Feature_directional_shields") != Some(false) {
        directional_shields(&mut unit, odf, &format!("{}.odf", stem(name)), warnings);
    }
    unit
}

/// The module opt-in and the unit reader must agree on the same mode.
/// Retain the legacy boolean aliases for quad mode.
pub(crate) fn shield_mode(odf: &Odf) -> Option<i64> {
    let text = odf.str("directionalShields")?.trim().trim_end_matches(';').trim();
    if let Some(value) = crate::profile::parse_bool(text) { return Some(i64::from(value)); }
    // Odf::i64 truncates fractional values, which would silently choose
    // another layout. Keep the common whole-valued float spelling.
    let mode = text.strip_suffix(['f', 'F']).unwrap_or(text).parse::<f64>().ok()?;
    (mode.is_finite() && mode.fract() == 0.0).then_some(mode as i64)
}

/// Only active pools share capacity. Their strictly positive capacities
/// encode the layout in the existing template and content digest, including
/// when a hit has depleted every live pool.
pub(crate) fn directional_shields(def: &mut UnitDef, odf: &Odf, file: &str, warnings: &mut Vec<Warning>) {
    // Forward, aft, port and starboard, in the same order as the unit view.
    let active = match shield_mode(odf) {
        Some(1) => [true; 4],
        Some(2) => [true, false, true, true],
        Some(3) => [false, true, true, true],
        Some(4) => [true, true, false, false],
        Some(5) => [false, false, true, true],
        Some(0) => return,
        None if odf.raw("directionalShields").is_none() => return,
        _ => {
            warnings.push(Warning::new(file, "directionalShields expects a mode from 0 through 5"));
            return;
        }
    };
    let keys = ["forwardShieldStrength", "aftShieldStrength", "portShieldStrength", "starboardShieldStrength"];
    let mut reader = Reader { odf, file, warnings };
    let values: [Option<f64>; 4] = std::array::from_fn(|i| {
        if active[i] { reader.num(keys[i]) } else { Some(0.0) }
    });
    let max = odf.raw("maxShields").map(|_| "maxShields");
    let authored_max = max.and_then(|key| reader.num(key));
    let valid = |n: f64| (0.0..=1_000_000_000.0).contains(&n);
    let invalid = keys.iter().zip(values).any(|(key, n)| odf.raw(key).is_some() && !n.is_some_and(valid))
        || (max.is_some() && !authored_max.is_some_and(valid));
    // An inactive slot reserves zero and never counts as automatic.
    let explicit: [Option<f64>; 4] = std::array::from_fn(|i| values[i].filter(|n| !active[i] || *n > 0.0));
    let allocated = explicit.iter().flatten().sum::<f64>();
    let mut unset = explicit.iter().filter(|n| n.is_none()).count();
    let total = authored_max.or_else(|| (unset == 0).then_some(allocated));
    let Some(total) = total.filter(|&n| !invalid && valid(n) && n > 0.0 && n >= allocated - 1e-6
        && (unset > 0 || (n - allocated).abs() <= 1e-6)) else {
        reader.warnings.push(Warning::new(file, "directional shield strengths do not form a valid maxShields total"));
        return;
    };
    let total = Fixed::from_f64(total);
    let values = explicit.map(|value| value.map(Fixed::from_f64));
    let used = values.iter().flatten().copied().fold(Fixed::ZERO, |sum, value| sum + value);
    let mut remaining = total - used;
    let mut facings = values.map(|value| {
        if let Some(value) = value {
            return value;
        }
        let share = remaining.max(Fixed::ZERO) / Fixed::from_int(unset as i32);
        remaining = remaining - share;
        unset -= 1;
        share
    });
    if let Some(last) = facings.iter().rposition(|&n| n > Fixed::ZERO) {
        facings[last] = facings[last] + remaining;
    }
    if total == Fixed::ZERO || facings.iter().zip(active).any(|(&n, used)| used && n <= Fixed::ZERO) {
        reader.warnings.push(Warning::new(file, "directional shield layout leaves an active facing without capacity"));
        return;
    }
    def.shield_facings = Some(facings);
    def.shields.max = total;
    def.shields_as_armour = odf.bool("STA64_shieldsAsArmour") == Some(true);
    if def.shields_as_armour {
        def.shields.recharge = Fixed::ZERO;
    }
}

/// The sensor range of an Armada II family craft whose ODF has no `rangeScan`: the craft class's
/// built-in root value (read from the executable, static).
const CRAFT_SENSOR_RANGE_DEFAULT: i32 = 200;

/// The crew capacity an Armada II family starbase adds when its ODF has no `maxCrewGain`: the
/// starbase class's built-in default (read from the executable, static).
const STARBASE_CREW_GAIN_DEFAULT: i32 = 3000;

/// The keys that steer how the client shows an object of the class ([`crate::DisplayDef`]).
fn display(odf: &sta_odf::Odf, class: &ClassLabel, profile: crate::Profile) -> crate::DisplayDef {
    use crate::{AvatarDef, DisplayDef, SystemsTip};
    if !profile.has_fo_hook() {
        return DisplayDef::default();
    }
    let text = |key| odf.quoted(key).map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    let fleet_ops4 = profile.is_fleet_ops4_family();
    DisplayDef {
        select_highlight: odf.bool("selectHighlight") == Some(true),
        any_distance: fleet_ops4 && odf.bool("renderIgnoreCameraDistance") == Some(true),
        systems_tip: text("hullTooltip").filter(|_| fleet_ops4).map_or(SystemsTip::Class, SystemsTip::Text),
        avatar: (class.is_craft() || class.is_station())
            .then(|| text("avatarBoxIcon"))
            .flatten()
            .map(|icon| AvatarDef { icon, tooltip: text("avatarBoxTooltip") }),
    }
}

pub(crate) fn unit_def_for_profile(name: &str, odf: &Odf, phys: Option<&Odf>, combat: Option<&Odf>, profile: crate::Profile, a1_compat: bool, warnings: &mut Vec<Warning>) -> UnitDef {
    unit_def_as(name, odf, odf.class_label().unwrap_or(""), (phys, combat), profile, a1_compat, warnings)
}

/// Apply the effective class before reading class-specific slots and stats.
/// Keep the resolved ODF unchanged so an alias remains distinguishable from
/// an ordinary research station when interpreting extension commands.
pub(crate) fn unit_def_as(
    name: &str, odf: &Odf, class: &str, (phys, combat): (Option<&Odf>, Option<&Odf>),
    profile: crate::Profile, a1_compat: bool, warnings: &mut Vec<Warning>,
) -> UnitDef {
    let file = format!("{}.odf", stem(name));
    // Armada I rules, also under the Armada I compatibility feature.
    let armada_one = profile == crate::Profile::Sta1Classic || a1_compat;
    let mut d = UnitDef::new(name.trim().trim_end_matches(".odf"), class);
    d.class = ClassLabel::new(class.trim());
    d.raw = std::sync::Arc::new(odf.clone());
    d.hidden = crate::lifecycle::hidden(odf);
    // Armada I and stock Armada II have no such key: only the Fleet Operations hooks read it
    // (read from the executables and hooks, static). The stock engines' "valid as target" is a
    // mission-set mask, not an ODF key.
    d.invalid_as_target = (profile.has_fo_hook() || profile == crate::Profile::Native)
        && crate::lifecycle::invalid_as_target(odf);
    d.life = if profile == crate::Profile::Fo4 && d.class.0.eq_ignore_ascii_case("latinum") {
        // Roots: a latinum object (a latinum nebula or debris field) expires by its `lifeTimer`
        // (read from the executable, static); the sim runs it under Fo4 only.
        crate::lifecycle::life_timer_ticks(odf)
    } else {
        let hooked = profile.has_fo_hook() || profile == crate::Profile::Native;
        let ball = d.class.0.eq_ignore_ascii_case(crate::lifecycle::U_BALL_CLASS);
        d.auto_expire = hooked && !ball && crate::lifecycle::auto_expire_ticks(odf).is_some();
        crate::lifecycle::life_ticks(odf, &d.class.0, hooked)
    };
    d.scout = odf.bool("scout") == Some(true);
    d.display = display(odf, &d.class, profile);
    d.confinement = crate::confinement::from_odf(odf, &file, warnings);
    let mut r = Reader { odf, file: &file, warnings };

    d.ammunition = crate::ammunition::read_craft(&mut r, &d.class.0);
    d.race = r.text("race").unwrap_or_default();
    // Every Fleet Operations hook build reads these craft keys and the rank keys (string and code
    // reference in each; the Roots rank-up routine is byte-identical to Evolution's, the 3.x one
    // was not compared: read from the hooks, static).
    if profile.has_fo_hook() {
        use crate::def::FleetUnitPolicy;
        let create_footprint = r.flag("createFootprint");
        d.fleet_policy = FleetUnitPolicy {
            ignore_interface: r.flag("ignoreInterface") == Some(true),
            ignored_target: r.flag("ignoredAsTarget") == Some(true),
            neutral_appearance: r.flag("perceivedNeutral") == Some(true),
            excluded_from_victory: r.flag("IamGameToTheDeathCondition") == Some(false),
            // Every hook build stores it in the same field with the same consumers (Roots only reorders
            // two reads; read from the hooks, static).
            keep_research: r.flag("destroyMeWithResearchStation") == Some(false),
            lock_queue: r.flag("allowBuildQueuePop") == Some(false),
            no_footprint: create_footprint == Some(false),
            // Only the presence of `destroyFootprint` counts: the footprint is then released only when
            // `createFootprint = 1`, its own value is never read (read from the hooks, static).
            keep_footprint: odf.raw("destroyFootprint").is_some() && create_footprint != Some(true),
            gift_allowed: r.flag("giveIsAllowed"),
            // Craft class only; default on, the parent's value inherited (read from the hooks, static).
            hold_heading: r.flag("turnToFire") == Some(false),
            ..FleetUnitPolicy::default()
        };
        d.overlay_model = r.text("overlaySod").filter(|model| !model.is_empty() && !model.eq_ignore_ascii_case("null"));
        read_rank(&mut d, &mut r);
    }
    // The colony ship reader is the same in the whole Armada II family (read from the executables, static).
    if profile.is_armada2() && d.class.0 == "colony" {
        d.cleansing_weapon = odf.i64("cleansingWeaponIndex")
            .filter(|&slot| (0..255).contains(&slot))
            .and_then(|slot| r.text(&format!("weapon{}", slot + 1)))
            .map(|name| stem(&name));
    }
    // The Armada II engine's freighters read `weaponIndexForShips` (default -1, none); Armada I
    // reads no such key (read from the executable, static).
    if !armada_one && d.class.0 == "freighter" {
        d.weapon_for_ships = odf.i64("weaponIndexForShips")
            .filter(|&slot| (0..255).contains(&slot))
            .and_then(|slot| r.text(&format!("weapon{}", slot + 1)))
            .map(|name| stem(&name));
    }
    if d.class.0 == "trading_station" {
        // Armada II's executable defaults: 15 units/s and ten percent profit.
        let transfer_rate = r.num("cargoTransferRate").unwrap_or(15.0).max(0.0);
        // Armada I has no trading station and reads no `percentTradeProfit` (read from the
        // executable, static): its default stays.
        let profit = if profile == crate::Profile::Sta1Classic { None } else { r.num("percentTradeProfit") };
        let profit_share = profit.unwrap_or(10.0).clamp(0.0, 100.0) / 100.0;
        let mut goods = Vec::new();
        for index in 1.. {
            let key_name = format!("cargoKey{index}");
            let Some(key) = r.text(&key_name) else { break };
            let value_name = format!("cargoValue{index}");
            let value = r.num(&value_name).unwrap_or(1.0).max(0.0);
            goods.push(crate::TradeGood { key, value: Fixed::from_f64(value) });
        }
        d.trade_station = Some(crate::TradeStationDef {
            transfer_rate: Fixed::from_f64(transfer_rate),
            profit_share: Fixed::from_f64(profit_share),
            goods,
        });
    }
    d.controller = odf.quoted("aiName").and_then(|name| controller(name, profile, armada_one));
    // The neutral trader and scavenger roles: the controller the name attaches, on the class
    // STA64 runs that role for.
    d.ferengi_role = match (d.class.0.as_str(), d.controller) {
        ("cargo_ship", Some(Controller::Trader)) => Some(crate::def::FerengiRole::Trader),
        ("scavenger", Some(Controller::Salvage)) => Some(crate::def::FerengiRole::Scavenger),
        // The Armada II family's salvage controller never reads the class: it tows derelicts for
        // an unowned craft of any class that carries a tractor (executable, static).
        (_, Some(Controller::Salvage)) if profile.is_armada2() => Some(crate::def::FerengiRole::Scavenger),
        _ => None,
    };
    if d.class.0 == "cargo_ship" {
        // The Armada II cargo_ship constructor initializes m_maxResource to 150.
        d.trade_cargo_capacity = Some(Fixed::from_f64(r.num("m_maxResource").unwrap_or(150.0).max(0.0)));
    }
    d.model = r.text("basename").unwrap_or_else(|| stem(name));
    d.scale = match r.num("ScaleSOD") {
        Some(s) if s > 0.0 => Fixed::from_f64(s),
        _ => Fixed::ONE,
    };
    d.hull = r.fixed("maxHealth");
    // No game reads a current hull or shield strength from an ODF: `curHealth` and `curShields` are
    // labels of the save file, and a unit starts with full hull and shields (read from the
    // executables and hooks, static). `curHealth` is read in no profile: the start hull is
    // `maxHealth`. Only STA64's own profile still reads the shield currents as starting values.
    let starting_values = profile == crate::Profile::Native;
    // Test presence, not value: an authored zero must never inherit health. Armada I has a single
    // health pool and no shield strength keys (read from the executable, static); the Armada I
    // compatibility feature keeps its profile's shield rules.
    let single_pool = profile == crate::Profile::Sta1Classic;
    let shield_key = |singular, plural| {
        if single_pool { None }
        else if odf.raw(singular).is_some() { Some(singular) }
        else if odf.raw(plural).is_some() { Some(plural) }
        else { None }
    };
    // No game reads the singular `maxShield` (read from the executables and hooks, static): only `maxShields`.
    let max_key = (!single_pool && odf.raw("maxShields").is_some()).then_some("maxShields");
    let current_key = shield_key("curShield", "curShields").filter(|_| starting_values);
    d.initial_shields = current_key.map(|key| r.fixed(key));
    let max_shields = match max_key {
        Some(key) => r.fixed(key),
        None => d.initial_shields.unwrap_or_default(),
    };
    d.shields = ShieldDef { max: max_shields, recharge: r.fixed("shieldRate") / Fixed::from_int(TICK_HZ as i32) };
    if profile.is_armada2() && max_key.is_none() && current_key.is_none() {
        d.shields.max = d.hull;
    }
    // `crewCost` is a whole number in the Armada II family engines: the fraction is dropped (read
    // from the executables, static; the Fleet Operations engine class is unchanged). Armada I
    // (paused) and Native keep the value as read.
    let crew = r.fixed("crewCost");
    d.crew = if profile.is_armada2() { Fixed::from_bits((crew.to_bits() >> 32) << 32) } else { crew };
    d.maximum_crew = odf.raw("maximumCrew").map(|_| r.fixed("maximumCrew"));
    // Command-palette relay flags: Armada I reads none of them (read from the executable, static),
    // so they stay absent there and recrew follows the class alone.
    if !armada_one {
        d.facility = r.flag("facility");
        d.has_crew = r.flag("has_crew");
    }
    // Planets carry their own typed `planet_crew_gain` and ignore this key here. Armada I has no
    // such key (read from the executable, static). In the Armada II family only the starbase class
    // reads it, with a built-in default when absent (not inherited); every other station class
    // ignores it (read from the executable, static; the Fleet Operations hooks and Roots do not
    // read it). Native keeps it on every station. The exact label is the whole rule: the starbase
    // class is built on the shipyard class and no engine or hook class label is built on the
    // starbase class (read from the executable and hooks, static), so no other label inherits it.
    if profile.is_armada2() {
        if d.class.0 == "starbase" {
            d.crew_gain = if odf.raw("maxCrewGain").is_some() {
                r.fixed("maxCrewGain").min(Fixed::from_int(1_000_000_000))
            } else {
                Fixed::from_int(STARBASE_CREW_GAIN_DEFAULT)
            };
        }
    } else if profile == crate::Profile::Native && !matches!(d.class.0.as_str(), "planet" | "planet_obj" | "moon") {
        d.crew_gain = r.fixed("maxCrewGain").min(Fixed::from_int(1_000_000_000));
    }
    d.sane_crew_loss = r.flag("saneCrewLossMethod").unwrap_or(false);
    // SIM-46 P0: typed, not read by the sim yet. A non-number warns and keeps the default; negatives read as zero.
    d.transport = crate::def::TransportDef {
        transporter: r.flag("transporter"),
        assault: r.flag("assault").unwrap_or(false),
        // Armada I has no such key (read from the executable, static).
        boarding_party_strength: if armada_one { Fixed::ONE } else {
            r.num("boardingPartyStrength").map_or(Fixed::ONE, |v| Fixed::from_f64(v.max(0.0)))
        },
        disable_shields_on_transport: r.flag("disableShieldsOnTransport").unwrap_or(true),
        welding_anim_speed: r.num("weldingAnimSpeed").map(|v| Fixed::from_f64(v.max(0.0))),
        shield_delay: r.num("shieldDelay").map(|v| Fixed::from_f64(v.max(0.0))),
        // Only the hooks of these two read it (static); the games before have no such key.
        health_beam_ratio: if matches!(profile, crate::Profile::FleetOps4 | crate::Profile::Fo4) {
            r.num("healthBeamRatio").map_or(Fixed::ONE, Fixed::from_f64)
        } else {
            Fixed::ONE
        },
        event_transport: r.text("eventTransport"),
    };
    // Every game reads a system's hit points as a whole number: fractions truncate, zero or less
    // is no system, and a craft whose ODF leaves the key out keeps the engine's minimal system
    // (read from the executables, static). STA64's own profile keeps absent as no system.
    let craft_systems = profile.is_original_game() && has_craft_systems_in(profile, class);
    d.system_hit_points = SYSTEM_HIT_POINT_KEYS.map(|key| match r.num(key) {
        // STA64's own profile keeps fractional hit points.
        Some(v) if profile == crate::Profile::Native => Fixed::from_f64(v.max(0.0)),
        Some(v) => Fixed::from_f64(v.trunc().max(0.0)),
        None if craft_systems => Fixed::from_int(ROOT_SYSTEM_HIT_POINTS),
        None => Fixed::ZERO,
    });
    d.shield_generator_absent = profile.is_armada2() && has_craft_systems_in(profile, class) && d.system_hit_points[2] <= Fixed::ZERO;
    d.systems_absent = absent_systems(profile, class, &d.system_hit_points);
    d.casualty = crate::def::CasualtyDef {
        // Armada I has no such key (read from the executable, static).
        shield_protection: r.odf.raw("shieldProtection").filter(|_| !single_pool).map(|_| r.fixed("shieldProtection")),
        system_hit_percent: [
            r.fixed("enginesHitPercent"),
            r.fixed("weaponsHitPercent"),
            r.fixed("shieldGeneratorHitPercent"),
            r.fixed("lifeSupportHitPercent"),
            r.fixed("sensorsHitPercent"),
        ],
        crew_hit_percent: r.fixed("crewHitPercent"),
        hull_hit_percent: r.odf.raw("hullHitPercent").map(|_| r.fixed("hullHitPercent")),
        system_crew_loss: [
            r.fixed("enginesCrewLoss"),
            r.fixed("weaponsCrewLoss"),
            r.fixed("shieldGeneratorCrewLoss"),
            r.fixed("lifeSupportCrewLoss"),
            r.fixed("sensorsCrewLoss"),
        ],
        life_support_loss: r.fixed("lifeSupportLoss"),
        recrew_rate: r.odf.raw("recrewRate").map(|_| r.fixed("recrewRate")),
    };
    for (slot, key) in [
        "enginesRepairTime", "weaponsRepairTime", "shieldGeneratorRepairTime",
        "lifeSupportRepairTime", "sensorsRepairTime",
    ].into_iter().enumerate() {
        d.repair.system_times[slot] = match r.num(key) {
            Some(seconds) if seconds >= 0.0 => Some(Fixed::from_f64(seconds)),
            Some(_) => {
                r.warnings.push(Warning::new(&file, format!("{key} is negative; ignored")));
                None
            }
            None => None,
        };
    }
    d.repair.repair_facility = r.flag("repairFacility");
    d.repair.repair_hardpoint = r.text("repairHardpoint");
    // Parse the authored decimal exactly: Reader::num converts through f32
    // and clamps large values, which would silently change a side number.
    d.repair.repair_side = odf.raw("repairSide").and_then(|_| match odf.str("repairSide").and_then(|s| s.trim().parse::<i32>().ok()) {
        Some(side) => Some(side),
        None => {
            r.warnings.push(Warning::new(&file, "repairSide is not a signed whole number; ignored"));
            None
        }
    });
    // The three FO hooks read the repair-permission keys; Armada I and stock Armada II have no
    // reader for them (static), so they are ignored there.
    if profile.has_fo_hook() || profile == crate::Profile::Native {
        d.repair.can_shipyard_repair = r.flag("canShipyardRepair");
        d.repair.can_repairship_repair = r.flag("canRepairshipRepair");
        d.repair.repairs_shields = r.flag("repairsShields");
    }
    // The Fleet Operations `buildyard` class is built on the shipyard class in all three hooks,
    // shipyard key extension included (read from the hooks, static).
    let fo_buildyard = class.eq_ignore_ascii_case("buildyard") && (profile.has_fo_hook() || profile == crate::Profile::Native);
    if class.eq_ignore_ascii_case("shipyard") || fo_buildyard {
        d.repair.allied_upgrade = r.text("alliedRepairUpgrade").map(|name| crate::odf::stem(&name))
            .filter(|name| !name.is_empty() && name != "null");
    }
    if class.eq_ignore_ascii_case("fighter") {
        d.fighter = Some(crate::def::FighterDef {
            carriers: crate::weapon::lookup(&mut r, "supplyClasses").unwrap_or_default(),
            operation_range: r.num("operationRange").map_or(Fixed::from_int(1_000), Fixed::from_f64).max(Fixed::ZERO),
        });
    }
    if class.eq_ignore_ascii_case("buildyard") {
        d.yard_vanish = odf.i64("vanishEffect").and_then(|mode| u8::try_from(mode).ok()).unwrap_or(0);
    }
    if class.eq_ignore_ascii_case("pod") {
        d.yard_research = r.flag("isResearchedByYard") == Some(true);
    }
    // Game-object keys of the Fleet Operations hooks; Armada I and stock Armada II have no reader
    // (read from the executables and hooks, static). Native keeps them.
    if profile.has_fo_hook() || profile == crate::Profile::Native {
        d.fleet_policy.invincible = r.flag("invincible") == Some(true);
        // The three hooks read only the plural spelling (static).
        d.clears_fog = r.flag("clearsFog")
            .or_else(|| (profile == crate::Profile::Native).then(|| r.flag("clearFog")).flatten())
            .unwrap_or(true);
        d.fleet_policy.priority_build = r.flag("priorityBuild") == Some(true);
        d.original_class = r.text("originalClass").map(|name| stem(&name))
            .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case("null"));
    }
    d.repair.repair_rate = odf.raw("repairRate").map(|_| r.fixed("repairRate").max(Fixed::ZERO).min(Fixed::from_int(1_000)));
    // Armada I has no such key (read from the executable, static).
    if profile != crate::Profile::Sta1Classic {
        d.repair.recycles_in_place = r.flag("recyclesInPlace");
    }
    // Read by the yard loader alone (read from the executable, static); Armada I has no such key.
    d.always_recompute_rally = profile.is_armada2()
        && (matches!(d.class.0.as_str(), "shipyard" | "starbase") || d.class.0 == "buildyard" && profile.has_fo_hook())
        && r.flag("alwaysRecomputeRallyPoint") == Some(true);
    d.repair.decommission_facility = decommission_facility(profile, &d.class.0, r.flag("decommissionFacility"));
    // A negative fraction is the engine's "unset": the yard's race fraction applies
    // (stock Armada II yard loader, root -1; read from the executable, static).
    let fraction = |r: &mut Reader, key: &str| odf.raw(key).and_then(|_| match r.num(key) {
        Some(v) if v < 0.0 => None,
        v => Some(Fixed::from_f64(v.unwrap_or(0.0)).min(Fixed::from_int(1_000))),
    });
    // A command-palette relay flag of the Armada II family; Armada I has no such key (read from the
    // executable, static).
    let combat_enabled = r.flag("combat");
    d.combat_orders_refused = profile.is_armada2() && !armada_one && combat_enabled != Some(true);
    d.attack_modes_off = d.combat_orders_refused || (!armada_one && combat_enabled == Some(false));
    d.repair.dilithium_recycling = fraction(&mut r, "dilithiumRecyclingFraction");
    d.repair.metal_recycling = fraction(&mut r, "metalRecyclingFraction");
    let amount_keys = ["recycleDilithium", "recycleLatinum", "recycleMetal", "recycleBiomatter"];
    // Only the Fleet Operations hooks read the amounts; Armada I and stock Armada II have no such
    // keys (read from the executables and hooks, static).
    let reads_recycle_amounts = profile.has_fo_hook() || profile == crate::Profile::Native;
    if reads_recycle_amounts && amount_keys.iter().any(|k| odf.raw(k).is_some()) {
        let mut a = [Fixed::ZERO; 4];
        for (slot, k) in amount_keys.iter().enumerate() {
            if odf.raw(k).is_some() {
                a[slot] = r.fixed(k).max(Fixed::ZERO).min(Fixed::from_int(1_000_000_000));
            }
        }
        d.repair.recycle_amounts = Some(a);
    }
    if r.flag("recycler") == Some(true) {
        let rate = r.fixed("recycleExchangeRate");
        d.repair.recycle_exchange_rate = (rate > Fixed::ZERO).then_some(rate);
    }
    // Only the Fleet Operations hooks read it; Armada I and stock Armada II have no such key (read
    // from the executables and hooks, static).
    let reads_recycle_time = profile.has_fo_hook() || profile == crate::Profile::Native;
    d.repair.recycle_time = odf.raw("recycleTime").filter(|_| reads_recycle_time).map(|_| r.fixed("recycleTime").max(Fixed::ZERO).min(Fixed::from_int(1_000_000)));
    // A craft without `rangeScan` sees as far as the craft class's built-in root value in the
    // Armada II family (read from the executable, static); Armada I is paused, Native keeps zero.
    d.sensor = if profile.is_armada2() && odf.raw("rangeScan").is_none() && crate::odf::CRAFT_CLASSES.contains(&d.class.0.as_str()) {
        Fixed::from_int(CRAFT_SENSOR_RANGE_DEFAULT)
    } else {
        r.fixed("rangeScan")
    };
    // No Armada II family engine clamps `attackPower`: zero and negative values are kept, and a
    // target scoring -1 or less is never the best-scoring pick (`sta_sim::combat::targeting`; read
    // from the executable, static). Armada I (paused) and Native keep STA64's earlier floor of
    // zero. The magnitude bound of one million is STA64's own, so the score stays inside fixed
    // point.
    let low = if profile.is_armada2() { -1.0e6 } else { 0.0 };
    d.attack_power = odf.raw("attackPower").map(|_| Fixed::from_f64(r.num("attackPower").unwrap_or(0.0).clamp(low, 1.0e6)));
    // Only the Fleet Operations hooks read it (a whole number; read from the hooks, static); the
    // range is STA64's own.
    d.freighter_size = if profile.has_fo_hook() { r.num("freighterSize").map(|v| v.trunc().clamp(-1.0e6, 1.0e6) as i64) } else { None };

    for (n, raw) in crate::odf::weapon_slots(odf, profile) {
        let weapon = raw.trim().trim_matches('"').trim();
        if weapon.is_empty() || weapon.eq_ignore_ascii_case("null") {
            continue;
        }
        let nodes = odf.raw(&format!("weaponHardPoints{n}")).map(words).unwrap_or_default();
        let node = nodes.first().cloned().unwrap_or_else(|| "root".to_owned());
        // Every game keeps a slot's whole list: each shot leaves from one of its nodes (read
        // from the executable, static; `target_hardpoints::weapon_nodes`). The original games
        // have no fallback to the model root: a slot without names keeps its empty list and
        // never fires (read from the executables, static).
        if nodes.len() > 1 || nodes.is_empty() && crate::target_hardpoints::fires_from_listed_nodes(profile) {
            d.mount_nodes.push((n, nodes));
        }
        // `STA64_fireArc<N>`: this slot's own half-width (radians), where stock ODFs
        // only limit a weapon wherever it is mounted (`restrictFireArc`, `fireArc`).
        let arc_key = format!("STA64_fireArc{n}");
        let arc = odf.raw(&arc_key).and_then(|t| {
            // f64, not the ODF number reader's f32: the angle's cosine is hashed.
            let text = t.trim().trim_end_matches([';', 'f', 'F']).trim().trim_matches('"');
            match text.parse::<f64>() {
                Ok(half) if half.is_finite() && half > 0.0 => Some(crate::weapon::fire_arc(half)),
                _ => {
                    r.warnings.push(Warning::new(&file, format!("{arc_key} = {t} is not a positive angle; no arc")));
                    None
                }
            }
        });
        d.hardpoints.push(Hardpoint { weapon: DefRef::new(weapon), node, arc });
    }

    // Armada I has the dilithium cost only: no `latinumCost`, `metalCost` or `biomatterCost` (read
    // from the executable, static).
    let cost_slots = if profile == crate::Profile::Sta1Classic { 1 } else { crate::resources::SLOTS };
    let mut cost: Vec<Fixed> = (0..cost_slots)
        .map(|slot| r.fixed(&crate::resources::odf_key(slot, "", "Cost")))
        .collect();
    while cost.last() == Some(&Fixed::ZERO) {
        cost.pop();
    }
    d.build.cost = cost;
    // `buildTime`, seconds in single precision; absent, the Armada II family's root template
    // gives 5.0 ([`crate::build_time::DEFAULT_SECONDS`]; read from the executables, static).
    let seconds = r.num("buildTime").map(|s| s as f32)
        .or(profile.is_armada2().then_some(crate::build_time::DEFAULT_SECONDS));
    d.build.ticks = sta_core::seconds_to_ticks(f64::from(seconds.unwrap_or(0.0).max(0.0)));
    d.build.seconds_bits = seconds.map(f32::to_bits);
    let flag = |r: &mut Reader<'_>, key| r.flag(key).unwrap_or(false);
    let (ship, evolve, trade_station) = (flag(&mut r, "ship"), flag(&mut r, "evolve"), flag(&mut r, "trade_station"));
    d.build.setup_scale = crate::build_time::SetupScale::of(profile, &file, ship, evolve, trade_station);
    d.build.officers = r.fixed("officerCost");
    d.build.list = root_items(odf, profile).map(|(_, item)| DefRef::new(item)).collect();
    d.build.availability = crate::build_availability::read(odf, profile, &file, r.warnings);
    // Only the Dominion War hook reads these keys. The Armada engines and the Evolution and
    // Roots hooks ignore both (read from the executables and hooks, static). Native keeps them.
    if matches!(profile, crate::Profile::Fo3 | crate::Profile::Native) {
        d.buildable_by_owner_race_only = r.flag("buildableByOwnerRaceOnly").unwrap_or(false);
        // Dominion War resolves the name against the race files when the
        // content loads, case-sensitively ([`crate::Races::allied_race_requirement`]);
        // the written case is kept until then.
        d.required_allied_race = r.text("requiredAlliedRace").map(|race| race.trim().to_owned()).filter(|race| !race.is_empty())
            .map(|race| if profile == crate::Profile::Native { race.to_ascii_lowercase() } else { race });
    }
    // Armada I has no `reserveItem#` (read from the executable, static): no slot is reserved.
    let reads_reserved_slots = profile != crate::Profile::Sta1Classic;
    if d.class.0 == "research" {
        d.research_slots = odf.raw("podHardpoints").map_or_else(Vec::new, words).into_iter().enumerate().map(|(i, node)| {
            let reserved_for = (reads_reserved_slots && odf.bool(&format!("reserveItem{i}")).unwrap_or(false))
                .then(|| odf.str(&format!("buildItem{i}")).map(crate::odf::stem))
                .flatten();
            crate::ResearchSlot { node, reserved_for, pose: None }
        }).collect();
    }
    d.research_station_upgrade = d.class.0 == "pod" && odf.bool("isUpgrade").unwrap_or(false);
    if d.class.0 == "pod" && r.flag("isShipUpgrade") == Some(true) {
        let system = match r.text("upgradeSystem").as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("shield_generator") => Some(crate::UpgradeSystem::Shields),
            Some("engines") => Some(crate::UpgradeSystem::Engines),
            Some("weapon_control") => Some(crate::UpgradeSystem::Weapons),
            Some("life_support") => Some(crate::UpgradeSystem::LifeSupport),
            Some("sensors") => Some(crate::UpgradeSystem::Sensors),
            _ => None,
        };
        // The engines read the level as a whole-number prefix (`atoi`: "2.5" is 2; read from the
        // executable, static). Native keeps whole numbers only.
        let tier = if profile == crate::Profile::Native {
            r.text("upgradeLevel").and_then(|v| v.parse::<u32>().ok())
        } else {
            odf.raw("upgradeLevel").and_then(|v| u32::try_from(crate::odf::atoi(v)).ok())
        }.filter(|v| (2..=16).contains(v));
        let multiplier = r.num("upgradeMultiplier").filter(|v| *v >= 0.0);
        match (system, tier, multiplier) {
            (Some(system), Some(tier), Some(multiplier)) => d.system_upgrade = Some(crate::SystemUpgrade { system, tier, multiplier: Fixed::from_f64(multiplier) }),
            _ => r.warnings.push(Warning::new(&file, "isShipUpgrade pod has invalid upgradeSystem, upgradeLevel, or upgradeMultiplier; ignored")),
        }
    }
    // Armada II checks both craft, default on (executable, static).
    // Keep the independent prop rule opt-in.
    let avoid = odf.bool("avoidMe");
    d.avoid_me = avoid == Some(true);
    d.skip_craft_separation = profile.is_armada2() && avoid == Some(false);
    if d.class.0 == "wormhole_obj" {
        let mut key = |k: &str| r.num(k).filter(|v| *v >= 0.0).map(Fixed::from_f64);
        d.wormhole_transit = crate::WormholeTransitDef {
            animation_time: key("AnimationTime"),
            closed_scale: key("ClosedScale"),
            open_scale: key("OpenScale"),
            speed_effect_range: key("SpeedEffectRange"),
            max_speed_factor: key("MaxSpeedFactor"),
            scale_effect_range: key("ScaleEffectRange"),
            max_scale_factor: key("MaxScaleFactor"),
            move_below_combat_area: r.num("moveBelowCombatArea").map(|v| v != 0.0),
            expire_on_close: profile != crate::Profile::Sta1Classic && r.num("expireOnClose").is_some_and(|v| v != 0.0),
        };
    }

    // Every voice topic key, as written (case kept). Which ones a profile's engine reads is the
    // client's choice (`VoiceTopic::read_in`).
    for topic in crate::VoiceTopic::ALL {
        d.sounds.voice.set(topic, r.text(topic.key()));
    }
    d.sounds.ambient = r.text("ambientSound");
    // Armada I has no ambient factors; only the Fleet Operations hooks read `constructionVoice` (read from the
    // executables and hooks, static).
    if profile != crate::Profile::Sta1Classic {
        d.sounds.ambient_factors = [r.num("ambientMinimumFactor"), r.num("ambientMaximumFactor")].map(|f| f.map(Fixed::from_f64));
    }
    if profile.has_fo_hook() {
        d.sounds.construction_voice = odf.i64("constructionVoice");
    }
    d.fx.explosion = r.text("fireball");
    d.fx.no_explosion_chunks = odf.bool("explosionChunks") == Some(false);

    d.special_energy_max = r.fixed("maxSpecialEnergy");
    d.special_energy_rate = r.fixed("specialEnergyRate");
    let miner_key = r.num("miner");
    d.miner = miner_key.is_some_and(|v| v != 0.0);
    d.miner_off = miner_key == Some(0.0);
    d.max_dilithium = r.fixed("maxdilithium");
    if profile.is_armada2() {
        let mut capacity = |slot| {
            let value = r.fixed(&crate::resources::odf_key(slot, "max", ""));
            (value > Fixed::ZERO).then_some(value)
        };
        d.max_latinum = capacity(crate::resources::LATINUM);
        d.max_metal = capacity(crate::resources::METAL);
        d.max_biomatter = capacity(crate::resources::BIOMATTER);
        // The freighter's hold per slot, `max<slot>`: zero or absent means it cannot carry that
        // resource (Armada II family; read from the executable, static).
        if d.mines() {
            let max = |slot| r.fixed(&crate::resources::odf_key(slot, "max", "")).max(Fixed::ZERO);
            d.holds = Some(std::array::from_fn(max));
        }
    }
    // No original reads a freighter's `miningRate`: the Armada II family's freighters mine at the
    // node's rate and Armada I has no such key (read from the executables, static). Native keeps
    // the unit's own.
    if profile == crate::Profile::Native {
        d.mining_rate = r.fixed("miningRate");
    }
    d.transfer_rate = r.fixed("dilithiumTransferRate");
    crate::freight::read_unit(&mut d, odf, &mut r, profile);
    d.mine_array = crate::mine_array::read(&d.class.0, &mut r, profile);
    d.resource = r.text("resource").map(|t| resource_id(&t));
    // A mining station's free unit (`freighterName`; the engine's default "Unknown" is none).
    d.free_unit = r
        .text("freighterName")
        .map(|t| t.trim().trim_matches('"').trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty() && t != "unknown");
    // SIM-23: a nebula's path-planner cost (`pathing_cost`, a whole number
    // in every stock and FO file; a fraction rounds) and `addToPathPlanner`.
    if d.class.0.eq_ignore_ascii_case("nebula_obj") {
        d.nebula_pathing = Some(crate::NebulaPathing {
            cost: r.num("pathing_cost").map(|v| v.round() as i64),
            // STA64's own key, read in every profile; no original reads it (ADR 0004 D3).
            cost_authoritative: r.num("pathingCostAuthoritative").is_some_and(|v| v != 0.0),
            // Armada I has no such key and plans every nebula (read from the executable, static).
            planned: profile == crate::Profile::Sta1Classic || r.num("addToPathPlanner").is_none_or(|v| v != 0.0),
            // Every Armada II engine reads it; Armada I has no reader (static). Native keeps
            // STA64's own site rule, which has no use for it, so it is not read there either.
            build_inside: profile.is_armada2()
                && r.num("canWeBuildInHere").is_some_and(|v| v != 0.0),
        });
        let mut effects = nebula_effects(&mut r);
        // Armada I has no `craft_max_speed_fraction` (read from the executable, static).
        if profile == crate::Profile::Sta1Classic {
            effects.max_speed_fraction = None;
        }
        d.nebula_effects = Some(effects);
    }
    // Black holes: every game reads the same class keys and runs the same pull, horizon and warp
    // routines; the 3.x, Evolution and Roots engines carry them unchanged (read from the executables,
    // static). Native has no black hole.
    if profile.is_original_game() && d.class.0 == "blackhole_obj" {
        d.black_hole = Some(crate::def::BlackHoleDef {
            radius: Fixed::from_f64(r.num("GravityRadius").unwrap_or(50.0).clamp(0.0, 32_000.0)),
            event_radius: Fixed::from_f64(r.num("EventRadius").unwrap_or(10.0).clamp(0.0, 32_000.0)),
            force: Fixed::from_f64(r.num("GravityForce").unwrap_or(50.0).clamp(0.0, 1_000_000.0)),
        });
    }

    if matches!(d.class.0.as_str(), "ionstorm_obj" | "u_ball_obj" | "nebula_obj") {
        let mut reader = Reader { odf, file: &file, warnings };
        d.special_hazard = Some(crate::stock_special::Hazard {
            // No clamp and no default in the engines: an ion storm's or ball's craft search skips 0
            // (and a chain without the key) (read from the executables, static; the missing default
            // inferred). The upper bound is
            // STA64's own guard; no shipped value comes near it.
            radius: Fixed::from_f64(reader.num("effectRadius").unwrap_or(0.0).clamp(0.0, 100_000.0)),
            damage: hazard_damage(&d.class.0, profile, reader.fixed("damageValue")),
            lifetime: reader.ticks("lifeTimer"),
            // The utritium ball reads `scalingCount` and never uses it; the nebula has neither key (read from the
            // executables, static).
            storm: (d.class.0 == "ionstorm_obj").then(|| crate::stock_special::StormGrowth::new(reader.num("scalingCount"), reader.num("scalingStepSize"))),
        });
    }
    d.stats = stats(odf, &file, warnings);
    if profile == crate::Profile::Sta1Classic {
        // Mining station queue and craft path follower (Armada I executable, static).
        if matches!(d.class.0.as_str(), "mining" | "shipyard") {
            d.stats.docking_buffer = odf.f32("dockingBuffer").filter(|x| x.is_finite()).map(|x| Fixed::from_f64(x.into()));
        }
        if d.class.0 == "freighter" || phys.is_some() {
            let flight = |key| phys.and_then(|p| p.f32(key)).or_else(|| odf.f32(key))
                .filter(|x| x.is_finite()).map(|x| Fixed::from_f64(x.into()));
            d.stats.docking_speed_factor = flight("dockingSpeedFactor");
            d.stats.docking_yaw = flight("yawRotationRate");
        }
    }
    // Roots: a class whose `percentNebulaWarn` parses bit for bit to the engine's sentinel float
    // carries an officer-cap bonus of its `maxExtraWeapons` (read from the executable, static);
    // no other engine or hook has the sentinel.
    if profile == crate::Profile::Fo4
        && odf.f32("percentNebulaWarn").is_some_and(|v| v.to_bits() == ROOTS_OFFICER_CAP_SENTINEL.to_bits())
    {
        d.stats.officer_cap_bonus = Some(odf.i64("maxExtraWeapons").unwrap_or(0).clamp(-1_000_000_000, 1_000_000_000));
    }
    // Roots: a class whose `percentNebulaWarn` parses bit for bit to +0.0 keeps the builder card's race icon at a
    // full build queue, which every other engine hides there (read from the executable, static).
    let warn_is_zero = odf.f32("percentNebulaWarn").is_some_and(|v| v.to_bits() == 0.0f32.to_bits());
    d.stats.race_icon_at_full_queue = profile == crate::Profile::Fo4 && warn_is_zero;
    // Roots: the engine copies the class value onto each craft and its wormhole entry check refuses a craft whose copy
    // is all zero bits, so `-0.0` and an absent key pass (read from the executable, static).
    d.stats.gate_routes_refused = profile == crate::Profile::Fo4 && warn_is_zero;
    if armada_one {
        // Armada II family keys with no string in Armada I (read from the executable, static).
        d.stats.ship_type = None;
        d.stats.add_to_planner = None;
        d.stats.health_rate = None;
    }
    if profile == crate::Profile::Sta1Classic {
        // Armada I has no such key (read from the executable, static); the host engine of the Armada I
        // compatibility feature keeps reading it.
        d.stats.recycles_in_place = None;
    }
    if !reads_push_build_items(profile, &d.class.0) {
        d.stats.push_build_items.clear();
    }
    if !reads_provided_research(profile, &d.class.0) {
        d.stats.provided_research.clear();
    }
    // `defaultSpecialWeaponAutonomy`, `defaultMovementAutonomy` and `defaultAlertStatus`: only the
    // Evolution and Roots hooks read them, in the same creation step; Armada I, stock Armada II and
    // the 3.x hook do not (read from the executable and hooks, static).
    if profile.is_fleet_ops4_family() {
        d.stats.default_special_weapon_autonomy = creation_default(odf, "defaultSpecialWeaponAutonomy", &file, warnings);
        d.stats.default_movement_autonomy = creation_default(odf, "defaultMovementAutonomy", &file, warnings);
        d.stats.default_alert_status = creation_default(odf, "defaultAlertStatus", &file, warnings);
    }
    if profile == crate::Profile::Sta1Classic {
        let (movement, dynamics, borg) = crate::a1_physics::craft_physics(odf, phys, &file, warnings);
        d.movement = movement;
        d.a1_combat_dynamics = dynamics;
        d.a1_borg = borg;
    } else if profile.is_armada2() {
        d.movement = a2_movement(phys, combat, &file, warnings);
        // `a2_movement` has warned about the key already.
        d.movement_control = phys.is_some_and(|ph| Reader { odf: ph, file: &file, warnings: &mut Vec::new() }.num("combatSpeed").is_some_and(|v| v > 0.0));
    } else {
        // Native: STA64's own model reads no control class (`physics`).
        d.movement = movement(phys, &file, warnings);
    }
    // Only objects STA64 gives orders to at all can refuse them: craft and stations (a map
    // object's controller does nothing STA64 models).
    let commandable = d.class.is_craft() || d.class.is_station() || d.movement.max_speed > Fixed::ZERO;
    d.orders_refused = profile.is_original_game() && commandable && d.controller.is_none();
    // Armada II family: such a unit does nothing on its own either (`sta_sim::controller`), so a
    // name the game does not know (often misspelt) is worth a hint to the mod author. An absent
    // name is not warned: many fixture and helper files leave it out.
    if d.orders_refused && profile.is_armada2()
        && let Some(name) = odf.quoted("aiName").filter(|n| !n.is_empty())
    {
        warnings.push(Warning::new(&file, format!(
            "aiName \"{name}\" names no behaviour controller this game knows (names are case sensitive); the unit takes no orders and does nothing on its own"
        )));
    }
    d
}

/// `buildItem#` entries Armada I's producer loader reads (read from the executable, static).
const A1_BUILD_ITEMS: u32 = 11;
/// `buildItem#` entries stock Armada II's producer loader reads (read from the executable, static).
const A2_BUILD_ITEMS: u32 = 14;
/// `buildItem#` entries the Fleet Operations hooks (3.x, Evolution, Roots) read
/// (read from the hook, static).
const FO_HOOK_BUILD_ITEMS: u32 = 57;

/// Preserve the parent slot even when the profile skips holes in the grid.
fn root_items(odf: &Odf, profile: crate::Profile) -> impl Iterator<Item = (u32, &str)> {
    let limit = build_item_limit(profile);
    numbered(odf, "builditem").into_iter().filter_map(move |(slot, raw)| {
        let item = raw.trim().trim_matches('"').trim();
        (limit.is_none_or(|max| slot < max) && !item.is_empty() && !item.eq_ignore_ascii_case("null"))
            .then_some((slot, item))
    })
}

/// An explicit Research palette replaces both fallback tables (guide p. 550).
/// Only an activated alias has both identities. Ordinary research stations
/// keep their native lists even if they inherit extension keys.
pub(crate) fn explicit_research(def: &UnitDef) -> bool {
    def.class.0 == "research" && def.raw.class_label().is_some_and(|c| c.trim().eq_ignore_ascii_case("hybridbuild"))
        && numbered(&def.raw, "researchitem").iter().any(|(slot, _)| *slot < FO_HOOK_BUILD_ITEMS)
}

/// Publish only actual research projects. The synchronized order names
/// a target, so a project shared with another method would be ambiguous.
/// Keep the source index for reserved hardpoints even across sparse rows.
pub(crate) fn resolve_hybrid_research(
    def: &mut UnitDef, pods: &std::collections::BTreeSet<String>, file: &str, warnings: &mut Vec<Warning>,
) {
    let odf = &def.raw;
    let mut other = std::collections::BTreeSet::new();
    for method in ["constructitem", "yarditem", "evolveitem"] {
        for (index, value) in numbered(odf, method) {
            if index < FO_HOOK_BUILD_ITEMS { other.insert(stem(value)); }
        }
    }
    if !explicit_research(def) {
        // Explicit methods take precedence over ordinary buildItem entries.
        def.build.list.retain(|entry| !other.contains(&stem(&entry.odf)));
        return;
    }
    def.build.list.clear();
    for slot in &mut def.research_slots { slot.reserved_for = None; }
    for (index, value) in numbered(odf, "researchitem") {
        let target = stem(value);
        if index >= FO_HOOK_BUILD_ITEMS || target.is_empty() || target == "null" { continue; }
        let problem = if other.contains(&target) {
            Some("also declared for another production method")
        } else if !pods.contains(&target) {
            Some("not a resolved pod")
        } else {
            None
        };
        if let Some(reason) = problem {
            warnings.push(Warning::new(file, format!("researchItem{index}: {target} {reason}, dropped")));
            continue;
        }
        if let Some(slot) = def.research_slots.get_mut(index as usize)
            && odf.bool(&format!("reserveItem{index}")) == Some(true)
        {
            slot.reserved_for = Some(target.clone());
        }
        def.build.list.push(DefRef::new(target));
    }
}

/// Guide p. 549 and A2FOHybridBuild. Validate against the mounted classes
/// before publishing the same products to AI, technology and order admission.
/// Never fall back to purchasing a presentation class on malformed input.
pub(crate) fn resolve_build_pages(
    def: &mut UnitDef, profile: crate::Profile, units: &std::collections::BTreeSet<String>,
    file: &str, warnings: &mut Vec<Warning>,
) {
    if !profile.is_armada2() || !matches!(def.class.0.as_str(), "shipyard" | "starbase") {
        return;
    }
    let pages = build_pages(&def.raw);
    if pages.is_empty() { return; }

    let mut expanded = Vec::new();
    let mut parents = std::collections::BTreeSet::new();
    for (slot, item) in root_items(&def.raw, profile) {
        let parent = stem(item);
        let Some(page) = pages.get(&slot) else {
            // Unknown ordinary items are diagnosed by the normal resolver.
            expanded.push((false, DefRef::new(parent)));
            continue;
        };
        def.build.has_submenus = true;
        if !units.contains(&parent) {
            warnings.push(Warning::new(file, format!("buildItem{slot}: missing submenu parent {parent}")));
            continue;
        }
        if parents.contains(&parent) {
            warnings.push(Warning::new(file, format!("buildItem{slot}: duplicate submenu parent {parent}, later page ignored")));
            continue;
        }
        let start = expanded.len();
        for (index, child) in page {
            if units.contains(child) {
                expanded.push((true, DefRef::new(child.as_str())));
            } else {
                warnings.push(Warning::new(file, format!("buildItem{slot}Refit{index}: missing build item {child}")));
            }
        }
        if expanded.len() > start { parents.insert(parent); }
    }
    // Only resolved targets occupy slots. On overflow reject all pages,
    // retaining plain siblings in their original order, never a prefix.
    let count = expanded.iter().filter(|(_, item)| units.contains(&item.odf)).count();
    if count > FO_HOOK_BUILD_ITEMS as usize {
        warnings.push(Warning::new(file, "expanded build list exceeds 57 targets, submenus rejected"));
        expanded.retain(|(child, _)| !child);
    }
    def.build.list = expanded.into_iter().map(|(_, item)| item).collect();
}

/// Child indices are sparse, numeric and independent of the parent slot.
fn build_pages(odf: &Odf) -> std::collections::BTreeMap<u32, std::collections::BTreeMap<u32, String>> {
    fn slot(index: &str) -> Option<u32> {
        if !index.bytes().all(|b| b.is_ascii_digit()) { return None; }
        index.parse::<u32>().ok().filter(|i| *i < FO_HOOK_BUILD_ITEMS)
    }
    let mut pages = std::collections::BTreeMap::new();
    for key in odf.keys() {
        let Some((prefix, rest)) = key.split_at_checked("builditem".len()) else { continue };
        if !prefix.eq_ignore_ascii_case("builditem") || rest.len() < 7 { continue; }
        let lower = rest.to_ascii_lowercase();
        let Some((parent, child)) = lower.split_once("refit") else { continue };
        let (Some(parent), Some(child), Some(raw)) = (slot(parent), slot(child), odf.str(key)) else { continue };
        let name = crate::techtree::stem(raw.trim_end_matches(';').trim().trim_matches('"'));
        if name.is_empty() || name == "null" { continue; }
        pages.entry(parent).or_insert_with(std::collections::BTreeMap::new).insert(child, name);
    }
    pages
}

/// How many `buildItem#` indexes (from 0) the profile's engine reads; later ones are
/// ignored. Native reads any.
fn build_item_limit(profile: crate::Profile) -> Option<u32> {
    match profile {
        crate::Profile::Sta1Classic => Some(A1_BUILD_ITEMS),
        crate::Profile::Sta2Classic => Some(A2_BUILD_ITEMS),
        crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 => Some(FO_HOOK_BUILD_ITEMS),
        crate::Profile::Native => None,
    }
}

/// `decommissionFacility`. In the Armada II family only the yard loader reads it, and the
/// shipyard and starbase classes are the only ones built on it: a shipyard without the key is
/// a facility, a starbase without it is not (its class template sets it off), and either takes
/// the authored value; every other class ignores the key. Armada I has no such key (read from
/// the executable, static). The Fleet Operations `buildyard` class is built on the shipyard
/// class, so it defaults on too (read from the hooks, static). Native reads the authored flag only.
fn decommission_facility(profile: crate::Profile, class: &str, authored: Option<bool>) -> Option<bool> {
    match profile {
        crate::Profile::Sta1Classic => None,
        crate::Profile::Native => authored,
        _ if class == "starbase" => Some(authored.unwrap_or(false)),
        _ if class == "shipyard" || class == "buildyard" && profile.has_fo_hook() => Some(authored.unwrap_or(true)),
        _ => None,
    }
}

/// `pushBuildItem#`: only the Fleet Operations hooks read it, for the shipyard, starbase
/// and research station classes and the hooks' `buildyard`, which is built on the shipyard
/// class (read from the hook, static); Armada I and stock Armada II have no such key. Native
/// follows the hooks.
fn reads_push_build_items(profile: crate::Profile, class: &str) -> bool {
    matches!(profile, crate::Profile::Fo3 | crate::Profile::FleetOps4 | crate::Profile::Fo4 | crate::Profile::Native)
        && matches!(class, "shipyard" | "starbase" | "research" | "buildyard")
}

/// `buildItem#Provided`: only the Fleet Operations hooks read it, for the research station class
/// alone (read from the hooks, static); Armada I and stock Armada II have no such key. Native
/// follows the hooks.
fn reads_provided_research(profile: crate::Profile, class: &str) -> bool {
    (profile.has_fo_hook() || profile == crate::Profile::Native) && class == "research"
}

/// SIM-75: the effect keys of a `nebula_obj` (names and defaults read from the
/// executable, static). The flags count when non-zero; `regenValue` and
/// `repairValue` are whole numbers (a fraction is cut toward zero).
fn nebula_effects(r: &mut Reader) -> crate::NebulaEffects {
    let on = |r: &mut Reader, key: &str| r.num(key).is_some_and(|v| v != 0.0);
    let real = |r: &mut Reader, key: &str, default: f32| Fixed::from_f64(r.num(key).unwrap_or(default as f64));
    let whole = |r: &mut Reader, key: &str| Fixed::from_f64(r.num(key).unwrap_or(0.0).trunc().max(0.0));
    let limit = real(r, "craft_speed_limit", -1.0);
    let fraction = real(r, "craft_max_speed_fraction", 0.0);
    // The nebula's own holds and its screen are effects it puts on the craft just before it clears them all, so none of
    // these five ever acts beside `clearEffects` (read from the executables, static).
    let clear_effects = on(r, "clearEffects");
    let effect = |r: &mut Reader, key: &str| on(r, key) && !clear_effects;
    crate::NebulaEffects {
        disable_weapons: effect(r, "disableWeapons"),
        disable_shields: effect(r, "disableShields"),
        disable_crew: effect(r, "disableCrew"),
        disable_sensors: effect(r, "disableSensors"),
        disable_cloak: on(r, "disableCloak"),
        hide_contents: effect(r, "hideContents"),
        clear_effects,
        // Not clamped: the engine deals any non-zero value (read from the executable, static).
        damage: real(r, "damageValue", 0.0),
        // A negative variance draws the same spread (`variance x U[-1, 1]`).
        damage_variance: real(r, "damageVariance", 2.0).abs(),
        crew_loss: crate::OrdnanceCrewLoss {
            threshold: real(r, "damageThreshold", 50.0).max(Fixed::ZERO),
            shield: real(r, "damageCrewModifier", 0.2).max(Fixed::ZERO),
            hull: real(r, "damageHullModifier", 0.1).max(Fixed::ZERO),
        },
        regen: whole(r, "regenValue"),
        repair: whole(r, "repairValue"),
        speed_coefficient: real(r, "craft_speed_coefficient", 0.5).max(Fixed::ZERO),
        speed_limit: (limit >= Fixed::ZERO).then_some(limit),
        max_speed_fraction: (fraction > Fixed::ZERO).then_some(fraction),
        kind: r.num("nebulaType").map_or(0, |v| v.trunc() as i32),
        expiry: crate::lifecycle::nebula_expiry(r.num("lifeTimer")),
    }
}

/// The ODF key stems of the five systems, in `system_hit_points` order.
const SYSTEMS: [&str; 5] = ["engines", "weapons", "shieldGenerator", "lifeSupport", "sensors"];

/// The five systems' hit-point keys, in `system_hit_points` order.
const SYSTEM_HIT_POINT_KEYS: [&str; 5] = ["enginesHitPoints", "weaponsHitPoints", "shieldGeneratorHitPoints", "lifeSupportHitPoints", "sensorsHitPoints"];

/// Hit points of a craft system whose ODF key is absent: the engine's root default, a minimal
/// present system (read from the executables, static; every game).
pub const ROOT_SYSTEM_HIT_POINTS: i32 = 1;

/// Whether objects of `class` carry the five systems in the original games: ships and stations
/// (the engines' craft classes), not planets, resources or props.
/// [`has_craft_systems`] in `profile`: the Armada II family's research station is a producer,
/// and so a craft, with the same system set-up (read from the executable, static).
fn has_craft_systems_in(profile: crate::Profile, class: &str) -> bool {
    has_craft_systems(class) || profile.is_armada2() && class.trim().eq_ignore_ascii_case("research")
}

fn has_craft_systems(class: &str) -> bool {
    let class = class.trim().to_ascii_lowercase();
    crate::odf::CRAFT_CLASSES.contains(&class.as_str()) || matches!(class.as_str(), "colony" | "trading_station")
}

/// `SYSTEM_HITPOINTS_BONUS` from `RTS_CFG.h` added to every system with positive hit points:
/// always in the Armada II family, in Armada I only with `USE_SYSTEM_HITPOINTS` on (read from the
/// executables, static). STA64's own profile adds nothing. Run once, when the install is loaded.
pub(crate) fn add_system_hit_point_bonus<'a>(units: impl Iterator<Item = &'a mut UnitDef>, cfg: &crate::rules::CfgRules, profile: crate::Profile) {
    let on = match profile {
        crate::Profile::Sta1Classic => cfg.use_system_hitpoints.is_some_and(|v| v != 0),
        p => p.is_armada2(),
    };
    let bonus = cfg.system_hitpoints_bonus.unwrap_or(0);
    if !on || bonus == 0 {
        return;
    }
    let bonus = Fixed::from_int(bonus.clamp(-1_000_000_000, 1_000_000_000) as i32);
    for unit in units {
        for hp in unit.system_hit_points.iter_mut().filter(|hp| **hp > Fixed::ZERO) {
            *hp = (*hp + bonus).max(Fixed::ZERO);
        }
        unit.shield_generator_absent |= profile.is_armada2() && has_craft_systems_in(profile, unit.class.0.as_str()) && unit.system_hit_points[2] <= Fixed::ZERO;
        unit.systems_absent |= absent_systems(profile, unit.class.0.as_str(), &unit.system_hit_points);
    }
}

/// [`crate::def::UnitDef::systems_absent`]: the Armada II family's craft and stations, one bit
/// per system the ODF gives no hit points.
fn absent_systems(profile: crate::Profile, class: &str, hit_points: &[Fixed; 5]) -> u8 {
    if !profile.is_armada2() || !has_craft_systems_in(profile, class) {
        return 0;
    }
    (0..5).filter(|&n| hit_points[n] <= Fixed::ZERO).fold(0, |bits, n| bits | 1 << n)
}

pub(crate) fn read_rank(d: &mut UnitDef, r: &mut Reader<'_>) {
    use crate::def::{PromotionDef, RankDef};
    let level = r.odf.i64("XPLevel").and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
    let worth_xp = r.fixed("worthXP").max(Fixed::ZERO);
    let required_xp = r.fixed("nextRankXP");
    d.next_rank_class = r.text("nextRankClass").map(|name| stem(&name))
        .filter(|name| !name.is_empty() && name != "null");
    let promotion = r.text("nextRankClass").map(|name| stem(&name))
        .filter(|name| level > 0 && required_xp > Fixed::ZERO && !name.is_empty() && name != "null")
        .map(|odf| PromotionDef {
            odf,
            required_xp,
            stock: crate::resources::KEYS.map(|resource| r.fixed(&format!("rankUp{resource}"))),
            crew: r.fixed("rankUpCrew"),
        });
    if level > 0 || worth_xp > Fixed::ZERO {
        d.rank = Some(RankDef { level, worth_xp, promotion });
    }
}

/// A list of quoted names as written; an empty `""` keeps its place. Text
/// outside quotes (a bare word) is taken as one name.
fn names(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = raw.trim();
    while !rest.is_empty() {
        if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted.find('"').unwrap_or(quoted.len());
            out.push(quoted[..end].trim().to_owned());
            rest = quoted.get(end + 1..).unwrap_or("").trim_start();
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            out.push(rest[..end].trim_end_matches(';').to_owned());
            rest = rest[end..].trim_start();
        }
    }
    out
}

/// One of the hooks' creation defaults (`defaultSpecialWeaponAutonomy`, `defaultMovementAutonomy`,
/// `defaultAlertStatus`): 0, 1 or 2 overrides the new craft's level; -1 is the hook's "no override"
/// (read from the executable, static). Any other value warns and reads as no override (interim:
/// what the hook does with it is not traced).
fn creation_default(odf: &Odf, key: &str, file: &str, warnings: &mut Vec<Warning>) -> Option<u8> {
    let raw = odf.raw(key)?;
    match odf.i64(key) {
        Some(-1) => None,
        Some(level @ 0..=2) => Some(level as u8),
        _ => {
            warnings.push(Warning::new(file, format!("{key} = {raw} is not -1, 0, 1 or 2; treated as unset")));
            None
        }
    }
}

/// The `percentNebulaWarn` value that marks a Roots officer-cap carrier, compared as the parsed
/// 32-bit float (read from the executable, static).
pub const ROOTS_OFFICER_CAP_SENTINEL: f32 = 0.12345;

/// Rule: the `aiName` by which the Armada II family attaches its missile controller to a craft;
/// the lookup compares it case sensitively (read from the executables, static).
const MISSILE_CONTROLLER: &str = "MissileProcess";

/// Rule: the behaviour controllers the classic engines register under a fixed name, which an
/// object's `aiName` selects when it is placed; the lookup compares names exactly, and an empty
/// or unknown name attaches none (read from the executables, static). Armada I registers only
/// the first three; the Armada II family all of [`A2_CONTROLLERS`].
const A2_CONTROLLERS: [(&str, Controller); 9] = [
    ("CraftProcess", Controller::Craft),
    ("StarbaseProcess", Controller::Starbase),
    ("SalvageProcess", Controller::Salvage),
    ("ColonyShipProcess", Controller::ColonyShip),
    ("TraderProcess", Controller::Trader),
    ("RepairShipProcess", Controller::RepairShip),
    ("CargoShipProcess", Controller::CargoShip),
    ("MineProcess", Controller::Mine),
    (MISSILE_CONTROLLER, Controller::Missile),
];

/// Rule: the fighter controller every Fleet Operations hook registers next to the engine's own
/// (read from the hooks' symbol tables, static).
const FIGHTER_CONTROLLER: &str = "FighterProcess";

impl Controller {
    /// The `aiName` that selects this controller, as the engines spell it.
    pub fn ai_name(self) -> &'static str {
        match self {
            Controller::Fighter => FIGHTER_CONTROLLER,
            c => A2_CONTROLLERS.iter().find(|(_, k)| *k == c).map(|(n, _)| *n).expect("every other controller is listed"),
        }
    }
}

/// The controller `name` (as written, without its quotes) selects under `profile`. STA64's own
/// profile knows every name the classic games do.
fn controller(name: &str, profile: crate::Profile, armada_one: bool) -> Option<Controller> {
    let known = if armada_one { &A2_CONTROLLERS[..3] } else { &A2_CONTROLLERS[..] };
    let fighter = (profile.has_fo_hook() || profile == crate::Profile::Native) && !armada_one;
    known.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
        .or_else(|| (fighter && name == FIGHTER_CONTROLLER).then_some(Controller::Fighter))
}

/// The CON-55 stat keys of a unit ODF. A value that does not parse warns and stays unset.
fn stats(odf: &Odf, file: &str, warnings: &mut Vec<Warning>) -> crate::def::UnitStatsDef {
    let mut r = Reader { odf, file, warnings };
    let signed = |r: &mut Reader, key: &str| r.num(key).map(Fixed::from_f64);
    let whole = |r: &mut Reader, key: &str| r.num(key).map(|v| v.round() as i32);
    let name = |r: &mut Reader, key: &str| r.text(key).map(|t| t.to_ascii_lowercase()).filter(|t| !t.eq_ignore_ascii_case("null"));
    let list = |key: &str| odf.raw(key).map(names).unwrap_or_default();
    crate::def::UnitStatsDef {
        intrinsic_value: signed(&mut r, "intrinsicValue"),
        hull_target_hardpoints: list("hullTargetHardpoints"),
        critical_target_hardpoints: list("criticalTargetHardpoints"),
        system_target_hardpoints: SYSTEMS.map(|s| list(&format!("{s}TargetHardpoints"))),
        system_spark_time: SYSTEMS.map(|s| signed(&mut r, &format!("{s}SparkTime"))),
        ship_type: name(&mut r, "shipType"),
        is_hero: r.flag("isHero"),
        possible_craft_names: list("possibleCraftNames"),
        self_destruct: name(&mut r, "selfDestruct"),
        missile_detonator: name(&mut r, "missileDetonator"),
        default_green_alert: r.flag("defaultGreenAlert"),
        always_use_special_weapons: r.flag("alwaysUseSpecialWeapons"),
        default_special_weapon_autonomy: None,
        default_movement_autonomy: None,
        default_alert_status: None,
        damaged_scan: signed(&mut r, "damagedScan"),
        avoidance_class: whole(&mut r, "avoidanceClass"),
        collision_radius: signed(&mut r, "collisionRadius"),
        distance_below_grid: signed(&mut r, "distanceBelowGrid"),
        move_below_combat_area: r.flag("moveBelowCombatArea"),
        shield_pad: signed(&mut r, "shieldPad"),
        shield_scale: signed(&mut r, "shieldScale"),
        max_extra_weapons: whole(&mut r, "maxExtraWeapons"),
        extra_weapon_hardpoints: list("extraWeaponHardpoints"),
        can_attack: r.flag("canAttack"),
        can_attack_planets: r.flag("canAttackPlanets"),
        can_only_attack_planets: r.flag("canOnlyAttackPlanets"),
        recycles_in_place: r.flag("recyclesInPlace"),
        add_to_planner: r.flag("addToPlanner"),
        push_build_items: crate::lifecycle::push_build_items(odf).collect(),
        provided_research: crate::lifecycle::provided_research(odf).collect(),
        label: odf.str("label").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
        built_by_evolution: r.flag("shipIsBuiltByEvolution"),
        built_by_ships: r.flag("shipIsBuiltByShips"),
        health_rate: signed(&mut r, "healthRate"),
        percent_nebula_warn: signed(&mut r, "percentNebulaWarn"),
        docking_buffer: None,
        docking_yaw: None,
        docking_speed_factor: signed(&mut r, "dockingSpeedFactor"),
        decommission_value: whole(&mut r, "decommissionValue"),
        ai_name: name(&mut r, "aiName"),
        missile_controller: odf.quoted("aiName") == Some(MISSILE_CONTROLLER),
        officer_cap_bonus: None,
        race_icon_at_full_queue: false,
        gate_routes_refused: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> Odf {
        let text = text.to_owned();
        sta_odf::resolve("p.odf", &mut |_| Some(text.clone())).unwrap()
    }

    fn unit(text: &str) -> (UnitDef, Vec<Warning>) {
        let mut w = Vec::new();
        let d = unit_def("u", &odf(text), None, &mut w);
        (d, w)
    }

    /// Roots reads a `downBuffer` of exactly zero as "hit effects see full shields"; absent (the engine's non-zero default), any
    /// other value, minus zero and every other game do not. Invented values.
    #[test]
    fn a_zero_down_buffer_shows_full_shields_to_roots_hit_effects() {
        for profile in crate::Profile::ALL {
            let def = |text: &str| unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new());
            let zero = def("classLabel = \"craft\"\ndownBuffer = 0\n").hit_effects_see_full_shields(profile);
            assert_eq!(zero, profile == crate::Profile::Fo4, "{profile:?}");
            for text in ["classLabel = \"craft\"\n", "classLabel = \"craft\"\ndownBuffer = 300\n", "classLabel = \"craft\"\ndownBuffer = -0\n"] {
                assert!(!def(text).hit_effects_see_full_shields(profile), "{profile:?}: {text}");
            }
        }
    }

    /// `footprintAligned` is read by the Fleet Operations 4 and Roots hooks only: `true`/`false`, else a number
    /// other than zero. Invented values.
    #[test]
    fn footprint_aligned_is_read_by_the_fleet_operations_four_hooks_only() {
        for profile in crate::Profile::ALL {
            let def = |text: &str| unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new()).footprint_aligned(profile);
            let hooked = matches!(profile, crate::Profile::FleetOps4 | crate::Profile::Fo4);
            assert_eq!(def("classLabel = \"starbase\"\nfootprintAligned = TRUE\n"), hooked, "{profile:?}");
            assert_eq!(def("classLabel = \"starbase\"\nfootprintAligned = 2\n"), hooked, "{profile:?}");
            assert!(!def("classLabel = \"starbase\"\nfootprintAligned = false\n"), "{profile:?}");
            assert!(!def("classLabel = \"starbase\"\n"), "{profile:?}");
        }
    }

    /// The `beneficialBuild` keys are read by the Fleet Operations hooks only, `beneficialBuildInvert` not by the 3.x
    /// one. A radius that is not set takes the hooks' own, a list without a name switches the rule off. Invented values.
    #[test]
    fn the_beneficial_build_keys_are_read_by_the_fleet_operations_hooks_only() {
        for profile in crate::Profile::ALL {
            let def = |text: &str| unit_def_for_profile("u", &odf(&format!("classLabel = \"starbase\"\n{text}")), None, None, profile, false, &mut Vec::new())
                .beneficial_build(profile);
            let full = def("beneficialBuild = \"Depot relay.odf\"\nbeneficialBuildRadius = 40\nbeneficialBuildForce = 1\nbeneficialBuildInvert = 1\n");
            assert_eq!(full.is_some(), profile.has_fo_hook(), "{profile:?}");
            if let Some(rule) = full {
                assert_eq!((rule.classes, rule.radius, rule.force), (vec!["depot".to_owned(), "relay".to_owned()], Fixed::from_int(40), true), "{profile:?}");
                assert_eq!(rule.invert, profile != crate::Profile::Fo3, "{profile:?}");
                let bare = def("beneficialBuild = \"depot\"\n").unwrap();
                assert_eq!((bare.radius, bare.force, bare.invert), (Fixed::from_f64(crate::def::DEFAULT_BENEFICIAL_BUILD_RADIUS), false, false), "{profile:?}");
            }
            assert_eq!(def("beneficialBuildForce = 1\n"), None, "{profile:?}");
            assert_eq!(def("beneficialBuild = \"\"\nbeneficialBuildForce = 1\n"), None, "{profile:?}");
        }
    }

    /// Every game's engine runs black holes with the same keys, the Fleet Operations engines included;
    /// Native has none. Invented values.
    #[test]
    fn black_holes_and_their_pull_are_read_by_every_game() {
        for profile in crate::Profile::ALL {
            let hole = unit_def_for_profile("u", &odf("classLabel = \"blackhole_obj\"\nGravityForce = 75\n"), None, None, profile, false, &mut Vec::new())
                .black_hole;
            assert_eq!(hole.map(|h| h.force), (profile != crate::Profile::Native).then(|| Fixed::from_int(75)), "{profile:?}");
            if profile != crate::Profile::Native {
                let bare = unit_def_for_profile("u", &odf("classLabel = \"blackhole_obj\"\n"), None, None, profile, false, &mut Vec::new());
                assert_eq!(bare.black_hole.map(|h| h.force), Some(Fixed::from_int(50)), "{profile:?}");
            }
        }
    }

    /// An ion storm with `lifeTimer` 0 or absent holds for no time and ends once grown, not permanent
    /// (read from the executable, static); every other class but a nebula and a utritium ball
    /// gets no life from the key. Invented values.
    #[test]
    fn an_ion_storm_with_life_timer_zero_ends_at_once() {
        for profile in crate::Profile::ALL {
            let def = |text: &str| unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new());
            for text in ["classLabel = \"ionstorm_obj\"\nlifeTimer = 0\n", "classLabel = \"ionstorm_obj\"\n"] {
                let hazard = def(text).special_hazard.unwrap();
                let storm = hazard.storm.unwrap();
                assert_eq!(hazard.lifetime, 0, "{profile:?}");
                assert_eq!(storm.life(hazard.lifetime), 2 * sta_core::Tick::from(storm.steps) + 1, "{profile:?}");
                assert_eq!(storm.count_at(storm.life(0), 0), None, "{profile:?}: gone");
            }
            assert_eq!(def("classLabel = \"pod\"\nhidden = 1\nlifeTimer = 5\n").life, None, "{profile:?}");
            let ball = def("classLabel = \"u_ball_obj\"\nlifeTimer = 0.7\n").life;
            assert_eq!(ball, Some(21), "{profile:?}");
        }
    }

    /// R5: the ion storm reads its growth keys (defaults 2 and 1, every profile); the utritium ball, which reads
    /// `scalingCount` and never uses it, gets none. Invented values.
    #[test]
    fn the_ion_storm_reads_its_growth_and_the_utritium_ball_does_not() {
        use crate::stock_special::StormGrowth;
        for profile in crate::Profile::ALL {
            let def = |text: &str| unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new());
            let storm = def("classLabel = \"ionstorm_obj\"\nscalingCount = 13\nscalingStepSize = 0.25\n").special_hazard.unwrap().storm.unwrap();
            assert_eq!((storm.steps, storm.step_size.to_f32()), (12, 0.25), "{profile:?}");
            let bare = def("classLabel = \"ionstorm_obj\"\n").special_hazard.unwrap().storm.unwrap();
            assert_eq!((bare.steps, bare.step_size.to_f32()), (1, 1.0), "{profile:?}");
            assert_eq!(def("classLabel = \"u_ball_obj\"\nscalingCount = 13\n").special_hazard.unwrap().storm, None, "{profile:?}");
        }
        // A fractional count ends at the first whole count above it.
        assert_eq!(StormGrowth::new(Some(2.5), None).steps, 2);
        assert_eq!(StormGrowth::new(Some(0.5), None).steps, 0);
        let g = StormGrowth::new(Some(3.0), None);
        let counts: Vec<_> = (0..9).map(|age| g.count_at(age, 2)).collect();
        assert_eq!(counts, [Some(1), Some(2), Some(3), Some(3), Some(3), Some(2), Some(1), None, None]);
        assert_eq!(g.life(2), 7);
    }

    #[test]
    fn trade_profit_and_auto_expiry_follow_each_game() {
        let station = odf("classLabel = \"trading_station\"\npercentTradeProfit = 40\nautoExpireTime = 5\n");
        for profile in crate::Profile::ALL {
            let d = unit_def_for_profile("p", &station, None, None, profile, false, &mut Vec::new());
            let share = d.trade_station.unwrap().profit_share;
            let a1 = profile == crate::Profile::Sta1Classic;
            assert_eq!(share, Fixed::from_f64(if a1 { 0.1 } else { 0.4 }), "{profile:?}");
            let fo = profile.has_fo_hook() || profile == crate::Profile::Native;
            assert_eq!(d.life, fo.then(|| sta_core::seconds_to_ticks(5.0)), "{profile:?}");
        }
    }

    #[test]
    fn ambient_factors_and_the_construction_voice_follow_each_engine() {
        let item = odf("classLabel = \"craft\"\nambientSound = \"hum.wav\"\nambientMinimumFactor = 0.25\nambientMaximumFactor = 2\nconstructionVoice = 3\n");
        let read = |profile| {
            let d = unit_def_for_profile("item", &item, None, None, profile, false, &mut Vec::new());
            (d.sounds.ambient, d.sounds.ambient_factors, d.sounds.construction_voice)
        };
        let factors = [Some(Fixed::from_f64(0.25)), Some(Fixed::from_int(2))];
        assert_eq!(read(crate::Profile::Sta1Classic), (Some("hum.wav".to_owned()), [None, None], None));
        assert_eq!(read(crate::Profile::Sta2Classic), (Some("hum.wav".to_owned()), factors, None));
        for fo in [crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            assert_eq!(read(fo), (Some("hum.wav".to_owned()), factors, Some(3)), "{fo:?}");
        }
    }

    #[test]
    fn armada_one_uses_ship_physics_keys_before_the_referenced_file() {
        let ship = odf("classLabel = \"craft\"
physicsFile = \"physics.odf\"
impulseSpeed = 80
warpSpeed = 0
turnRadius = 21
borgPhysics = 1
");
        let physics = odf("impulseSpeed = 160
combatSpeed = 160
physics = \"smooth\"
warpSpeed = 500
turnRadius = 35
frontBackInertia = 5
maxRotationSpeed = 0.5
");
        let one = unit_def_for_profile("ship", &ship, Some(&physics), None, crate::Profile::Sta1Classic, false, &mut Vec::new());
        assert_eq!(one.movement.max_speed, Fixed::from_int(80));
        assert_eq!(one.movement.warp_speed, Fixed::ZERO);
        let dynamics = one.a1_combat_dynamics.unwrap();
        assert_eq!(dynamics.turn_radius, Fixed::from_int(21));
        assert_eq!(dynamics.front_back_inertia, Fixed::from_int(5));
        assert_eq!(one.a1_borg.unwrap().max_rotation_speed, Fixed::from_f64(0.5));
        let two = unit_def_for_profile("ship", &ship, Some(&physics), None, crate::Profile::Sta2Classic, false, &mut Vec::new());
        assert_eq!(two.movement.max_speed, Fixed::from_int(160));
        assert_eq!(two.movement.warp_speed, Fixed::from_int(500));
        assert!(two.a1_combat_dynamics.is_none() && two.a1_borg.is_none());
    }

    #[test]
    fn a_roots_latinum_object_lives_by_its_life_timer_alone() {
        let debris = odf("classLabel = \"latinum\"\nautoExpireTime = 1\nlifeTimer = 2\n");
        let read = |profile| unit_def_for_profile("debris", &debris, None, None, profile, false, &mut Vec::new()).life;
        assert_eq!(read(crate::Profile::Fo4), Some(60), "Roots counts lifeTimer down");
        assert_eq!(read(crate::Profile::FleetOps4), Some(30), "elsewhere the start-helper rule, autoExpireTime first");
        assert_eq!(read(crate::Profile::Sta2Classic), None, "stock Armada II reads neither key on the class");
    }

    #[test]
    fn armada_one_ignores_the_command_palette_relay_flags() {
        let station = odf("classLabel = \"starbase\"\nfacility = 0\nhas_crew = 0\n");
        let read = |profile| unit_def_for_profile("base", &station, None, None, profile, false, &mut Vec::new());
        let one = read(crate::Profile::Sta1Classic);
        assert_eq!((one.facility, one.has_crew), (None, None));
        let two = read(crate::Profile::Sta2Classic);
        assert_eq!((two.facility, two.has_crew), (Some(false), Some(false)));
        // The Armada I compatibility feature reads none of them either, under any profile.
        let compat = unit_def_for_profile("base", &station, None, None, crate::Profile::Sta2Classic, true, &mut Vec::new());
        assert_eq!((compat.facility, compat.has_crew), (None, None));
    }

    #[test]
    fn turn_to_fire_is_read_by_the_fleet_operations_hooks_only() {
        use crate::Profile::*;
        let off = odf("classLabel = \"craft\"\nturnToFire = 0\n");
        let on = odf("classLabel = \"craft\"\nturnToFire = 1\n");
        let bare = odf("classLabel = \"craft\"\n");
        for profile in crate::Profile::ALL {
            let hold = |o: &sta_odf::Odf| unit_def_for_profile("ship", o, None, None, profile, false, &mut Vec::new()).fleet_policy.hold_heading;
            assert_eq!(hold(&off), matches!(profile, Fo3 | FleetOps4 | Fo4), "{profile:?}");
            assert!(!hold(&on) && !hold(&bare), "{profile:?}");
        }
    }

    #[test]
    fn fleet_operations_target_and_decommission_keys_have_no_effect_in_the_stock_games() {
        use crate::Profile::*;
        let ship = odf("classLabel = \"craft\"\ninvalidAsTarget = 1\nrecycleTime = 12\n");
        for profile in crate::Profile::ALL {
            let reads = matches!(profile, Fo3 | FleetOps4 | Fo4 | Native);
            let d = unit_def_for_profile("ship", &ship, None, None, profile, false, &mut Vec::new());
            assert_eq!(d.invalid_as_target, reads, "{profile:?}");
            assert_eq!(d.repair.recycle_time, reads.then(|| Fixed::from_int(12)), "{profile:?}");
        }
    }

    #[test]
    fn the_display_keys_belong_to_the_fleet_operations_hooks() {
        use crate::{AvatarDef, DisplayDef, Profile, SystemsTip};
        let keys = "selectHighlight = 1\nrenderIgnoreCameraDistance = 1\nhullTooltip = \"TIP\"\navatarBoxIcon = \"b_me\"\navatarBoxTooltip = \"ME\"\n";
        let read = |class: &str, keys: &str, profile| {
            let text = format!("classLabel = \"{class}\"\n{keys}");
            let odf = sta_odf::resolve("ship.odf", &mut |_| Some(text.clone())).unwrap();
            unit_def_for_profile("ship", &odf, None, None, profile, false, &mut Vec::new()).display
        };
        for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic] {
            assert_eq!(read("craft", keys, profile), DisplayDef::default(), "{profile:?}: no such keys");
        }
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let four = profile != Profile::Fo3;
            let avatar = Some(AvatarDef { icon: "b_me".into(), tooltip: Some("ME".into()) });
            let tip = if four { SystemsTip::Text("TIP".into()) } else { SystemsTip::Class };
            assert_eq!(read("craft", keys, profile), DisplayDef { select_highlight: true, any_distance: four, systems_tip: tip, avatar }, "{profile:?}");
            let unset = DisplayDef { systems_tip: SystemsTip::Class, ..Default::default() };
            assert_eq!(read("craft", "", profile), unset, "{profile:?}: unset");
            assert_eq!(read("planet", keys, profile).avatar, None, "{profile:?}: craft and stations only");
        }
    }

    #[test]
    fn clears_fog_is_a_key_of_every_object_under_the_hooks_and_only_native_accepts_its_alias() {
        use crate::Profile::*;
        for class in ["fighter", "craft", "starbase"] {
            let clears = |profile, keys| {
                let ship = odf(&format!("classLabel = \"{class}\"\n{keys}"));
                unit_def_for_profile("ship", &ship, None, None, profile, false, &mut Vec::new()).clears_fog
            };
            for profile in [Fo3, FleetOps4, Fo4, Native] {
                assert!(clears(profile, ""));
                assert_eq!(clears(profile, "clearFog = 0"), profile != Native);
                assert!(!clears(profile, "clearsFog = 0\nclearFog = 1"), "{class} {profile:?}");
            }
            for profile in [Sta1Classic, Sta2Classic] {
                assert!(clears(profile, "clearsFog = 0"), "{profile:?} has no such key");
            }
        }
    }

    #[test]
    fn armada_one_ignores_the_armada_two_craft_keys() {
        use crate::Profile::*;
        let ship = odf("classLabel = \"craft\"\nboardingPartyStrength = 3\nshieldProtection = 0.5\ncombat = 0\n\
            shipType = \"Q\"\naddToPlanner = 0\nhealthRate = 4\n");
        let read = |profile, compat| unit_def_for_profile("ship", &ship, None, None, profile, compat, &mut Vec::new());
        for profile in crate::Profile::ALL {
            let d = read(profile, false);
            if profile == Sta1Classic {
                assert_eq!(d.transport.boarding_party_strength, Fixed::ONE);
                assert_eq!(d.casualty.shield_protection, None);
                assert!(!d.attack_modes_off);
                assert_eq!((d.stats.ship_type, d.stats.add_to_planner, d.stats.health_rate), (None, None, None));
            } else {
                assert_eq!(d.stats.health_rate, Some(Fixed::from_int(4)), "{profile:?}");
                assert_eq!(d.transport.boarding_party_strength, Fixed::from_int(3), "{profile:?}");
                assert_eq!(d.casualty.shield_protection, Some(Fixed::from_f64(0.5)), "{profile:?}");
                assert!(d.attack_modes_off, "{profile:?}");
                assert_eq!((d.stats.ship_type.as_deref(), d.stats.add_to_planner), (Some("q"), Some(false)), "{profile:?}");
            }
        }
        // The Armada I compatibility feature follows Armada I.
        let compat = read(Sta2Classic, true);
        assert_eq!((compat.transport.boarding_party_strength, compat.attack_modes_off), (Fixed::ONE, false));
    }

    #[test]
    fn default_special_weapon_autonomy_is_read_only_by_the_evolution_and_roots_hooks() {
        use crate::Profile::*;
        let ship = |value: &str| odf(&format!("classLabel = \"craft\"\ndefaultSpecialWeaponAutonomy = {value}\n"));
        let read = |profile, value: &str| {
            let mut w = Vec::new();
            let d = unit_def_for_profile("ship", &ship(value), None, None, profile, false, &mut w);
            (d.stats.default_special_weapon_autonomy, w.len())
        };
        for profile in [FleetOps4, Fo4] {
            assert_eq!(read(profile, "0"), (Some(0), 0));
            assert_eq!(read(profile, "2"), (Some(2), 0));
            assert_eq!(read(profile, "-1"), (None, 0), "-1 is no override");
            assert_eq!(read(profile, "5"), (None, 1), "an unknown level warns and reads as unset");
        }
        for profile in [Sta1Classic, Sta2Classic, Fo3, Native] {
            assert_eq!(read(profile, "2"), (None, 0), "{profile:?} has no effect");
        }
    }

    /// `defaultMovementAutonomy` and `defaultAlertStatus` are read with `defaultSpecialWeaponAutonomy`, by the
    /// Evolution and Roots hooks only (before: not read).
    #[test]
    fn the_hooks_creation_defaults_for_movement_and_alert_follow_each_game() {
        use crate::Profile::*;
        let ship = odf("classLabel = \"craft\"\ndefaultMovementAutonomy = 1\ndefaultAlertStatus = 2\n");
        let unset = odf("classLabel = \"craft\"\ndefaultMovementAutonomy = -1\ndefaultAlertStatus = -1\n");
        let read = |profile, odf: &Odf| {
            let d = unit_def_for_profile("ship", odf, None, None, profile, false, &mut Vec::new());
            (d.stats.default_movement_autonomy, d.stats.default_alert_status)
        };
        for profile in [FleetOps4, Fo4] {
            assert_eq!(read(profile, &ship), (Some(1), Some(2)), "{profile:?}");
            assert_eq!(read(profile, &unset), (None, None), "{profile:?}: -1 is no override");
        }
        for profile in [Sta1Classic, Sta2Classic, Fo3, Native] {
            assert_eq!(read(profile, &ship), (None, None), "{profile:?} has no effect");
        }
    }

    /// A non-zero `autoExpireTime` marks the unit to expire under the hooks, visible or not; a `lifeTimer`
    /// alone does not.
    #[test]
    fn auto_expire_time_marks_the_unit_under_the_hooks_only() {
        let timed = odf("classLabel = \"craft\"\nautoExpireTime = 4\n");
        let negative = odf("classLabel = \"craft\"\nautoExpireTime = -1\n");
        let life_only = odf("classLabel = \"craft\"\nlifeTimer = 4\n");
        for profile in crate::Profile::ALL {
            let read = |o: &Odf| {
                let d = unit_def_for_profile("ship", o, None, None, profile, false, &mut Vec::new());
                (d.auto_expire, d.life)
            };
            let hooked = profile.has_fo_hook() || profile == crate::Profile::Native;
            assert_eq!(read(&timed), (hooked, hooked.then(|| sta_core::seconds_to_ticks(4.0))), "{profile:?}");
            assert_eq!(read(&negative), (hooked, hooked.then_some(1)), "{profile:?}: expires on the first tick");
            assert!(!read(&life_only).0, "{profile:?}");
        }
    }

    #[test]
    fn fleet_operations_craft_and_rank_keys_apply_under_every_fo_hook() {
        use crate::Profile::*;
        let ship = odf("classLabel = \"craft\"\nignoreInterface = 1\nperceivedNeutral = 1\nallowBuildQueuePop = 0\n\
            giveIsAllowed = 0\nIamGameToTheDeathCondition = 0\ndestroyMeWithResearchStation = 0\noverlaySod = \"halo\"\n\
            XPLevel = 1\nworthXP = 7\nnextrankXP = 30\nnextrankClass = \"better\"\nrankupCrew = 5\n");
        for profile in crate::Profile::ALL {
            let fo = matches!(profile, Fo3 | FleetOps4 | Fo4);
            let d = unit_def_for_profile("ship", &ship, None, None, profile, false, &mut Vec::new());
            let p = d.fleet_policy;
            assert_eq!((p.ignore_interface, p.neutral_appearance, p.lock_queue, p.excluded_from_victory), (fo, fo, fo, fo), "{profile:?}");
            assert_eq!(p.gift_allowed, fo.then_some(false), "{profile:?}");
            assert_eq!(d.overlay_model.as_deref(), fo.then_some("halo"), "{profile:?}");
            let rank = d.rank.as_ref().map(|r| (r.level, r.worth_xp, r.promotion.as_ref().map(|p| (p.odf.clone(), p.required_xp, p.crew))));
            assert_eq!(rank, fo.then(|| (1, Fixed::from_int(7), Some(("better".to_owned(), Fixed::from_int(30), Fixed::from_int(5))))), "{profile:?}");
            assert_eq!(p.keep_research, fo, "{profile:?}");
        }
    }

    #[test]
    fn costs_and_recycle_amounts_are_read_only_where_the_game_has_the_keys() {
        use crate::Profile::*;
        let ship = odf("classLabel = \"craft\"\ndilithiumCost = 40\nlatinumCost = 30\nmetalCost = 20\nbiomatterCost = 10\n\
            recycleDilithium = 4\nrecycleBiomatter = 1\n");
        let n = Fixed::from_int;
        for profile in crate::Profile::ALL {
            let d = unit_def_for_profile("ship", &ship, None, None, profile, false, &mut Vec::new());
            // Armada I has only the dilithium cost.
            let cost = if profile == Sta1Classic { vec![n(40)] } else { vec![n(40), n(30), n(20), n(10)] };
            assert_eq!(d.build.cost, cost, "{profile:?}");
            // Only the Fleet Operations hooks read recycle amounts (and STA64's own profile).
            let amounts = matches!(profile, Fo3 | FleetOps4 | Fo4 | Native).then_some([n(4), Fixed::ZERO, Fixed::ZERO, n(1)]);
            assert_eq!(d.repair.recycle_amounts, amounts, "{profile:?}");
        }
    }

    #[test]
    fn destroy_footprint_counts_by_presence_and_releases_only_with_create_footprint_set() {
        let kept = |body: &str| {
            let ship = odf(&format!("classLabel = \"starbase\"\n{body}"));
            unit_def_for_profile("depot", &ship, None, None, crate::Profile::FleetOps4, false, &mut Vec::new()).fleet_policy.keep_footprint
        };
        assert!(!kept("destroyFootprint = 0\ncreateFootprint = 1\n"), "released");
        assert!(kept("destroyFootprint = 1\n"), "create absent counts as 0: kept");
        assert!(kept("destroyFootprint = 0\n"), "the value of destroyFootprint is never read");
        assert!(!kept("createFootprint = 1\n"), "no destroyFootprint: the stock rule");
        assert!(!kept(""), "no keys: the stock rule");
    }

    #[test]
    fn armada_two_engine_freighters_name_their_weapon_for_ships() {
        let read = |class: &str, index: &str, profile| {
            let text = format!("classLabel = \"{class}\"\nweapon1 = \"mine_a\"\nweapon2 = \"mine_b\"\nweapon3 = \"drain\"\nweaponIndexForShips = {index}\n");
            unit_def_for_profile("f", &odf(&text), None, None, profile, false, &mut Vec::new()).weapon_for_ships
        };
        use crate::Profile::*;
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4, Native] {
            // Zero-based: index 2 is the third weapon.
            assert_eq!(read("freighter", "2", profile).as_deref(), Some("drain"), "{profile:?}");
            assert_eq!(read("freighter", "-1", profile), None, "{profile:?}");
            assert_eq!(read("craft", "2", profile), None, "{profile:?}");
        }
        // Armada I reads no such key, nor does the Armada I compatibility feature (#1738).
        assert_eq!(read("freighter", "2", Sta1Classic), None);
        let text = "classLabel = \"freighter\"\nweapon1 = \"a\"\nweaponIndexForShips = 0\n";
        assert_eq!(unit_def_for_profile("f", &odf(text), None, None, Sta2Classic, true, &mut Vec::new()).weapon_for_ships, None);
    }

    #[test]
    fn an_absent_combat_bit_refuses_the_attack_orders_in_the_armada_two_family_only() {
        use crate::Profile::*;
        let read = |text: &str, profile| unit_def_for_profile("ship", &odf(text), None, None, profile, false, &mut Vec::new()).combat_orders_refused;
        for profile in crate::Profile::ALL {
            let family = profile.is_armada2();
            assert_eq!(read("classLabel = \"craft\"\n", profile), family, "{profile:?} absent");
            assert_eq!(read("classLabel = \"craft\"\ncombat = 0\n", profile), family, "{profile:?} zero");
            assert!(!read("classLabel = \"craft\"\ncombat = 1\n", profile), "{profile:?} set");
        }
        assert!(!read("classLabel = \"craft\"\n", Sta1Classic));
    }

    #[test]
    fn attack_pattern_permission_uses_the_effective_combat_bit_for_each_profile() {
        use crate::Profile::*;
        let resolve = |child: &str, parent: &str| {
            sta_odf::resolve("child.odf", &mut |path| match path {
                "child.odf" => Some(format!("#include \"parent.odf\"\n{child}")),
                "parent.odf" => Some(format!("classLabel = \"craft\"\n{parent}")),
                _ => None,
            }).unwrap()
        };
        for profile in crate::Profile::ALL {
            let read = |child, parent, compat| {
                unit_def_for_profile("probe", &resolve(child, parent), None, None, profile, compat, &mut Vec::new())
                    .attack_modes_off
            };
            assert_eq!(read("", "", false), matches!(profile, Sta2Classic | Fo3 | FleetOps4 | Fo4), "{profile:?} absent");
            assert_eq!(read("combat = 0", "", false), profile != Sta1Classic, "{profile:?} zero");
            assert!(!read("", "combat = 1", false), "{profile:?} inherited");
            assert_eq!(read("combat = 0", "combat = 1", false), profile != Sta1Classic, "{profile:?} override");
            assert!(!read("combat = 0", "", true), "{profile:?} Armada I compatibility");
        }
    }

    #[test]
    fn only_a_zero_combat_key_turns_the_attack_modes_off() {
        assert!(unit("classLabel = \"craft\"\ncombat = 0\n").0.attack_modes_off);
        assert!(!unit("classLabel = \"craft\"\ncombat = 1\n").0.attack_modes_off);
        assert!(!unit("classLabel = \"craft\"\n").0.attack_modes_off);
    }

    #[test]
    fn stat_keys_absent_stay_unset() {
        let (d, w) = unit("classLabel = \"craft\"\nmaxHealth = 100\n");
        assert_eq!(d.stats, crate::def::UnitStatsDef::default());
        assert!(w.is_empty(), "{w:?}");
    }

    /// A nebula with `clearEffects` cancels the holds and the screen it puts on a craft itself.
    #[test]
    fn a_clearing_nebula_keeps_none_of_its_own_holds() {
        let keys = "classLabel = \"nebula_obj\"\ndisableWeapons = 1\ndisableShields = 1\ndisableCrew = 1\ndisableSensors = 1\ndisableCloak = 1\nhideContents = 1\n";
        for (clear, holds) in [("", true), ("clearEffects = 0\n", true), ("clearEffects = 3\n", false)] {
            let n = unit(&format!("{keys}{clear}")).0.nebula_effects.unwrap();
            assert_eq!(n.clear_effects, !holds);
            assert!([n.disable_weapons, n.disable_shields, n.disable_crew, n.disable_sensors, n.hide_contents].iter().all(|on| *on == holds), "{clear}");
            assert!(n.disable_cloak, "the cloak is no effect");
        }
    }

    #[test]
    fn nebula_effect_keys_are_read_with_their_defaults() {
        let (d, w) = unit("classLabel = \"nebula_obj\"\neffectRadius = 300\n");
        assert!(w.is_empty(), "{w:?}");
        let n = d.nebula_effects.expect("a nebula_obj has effects");
        assert!(!(n.disable_weapons || n.disable_shields || n.disable_crew || n.disable_sensors || n.disable_cloak || n.hide_contents));
        assert_eq!((n.damage, n.regen, n.repair), (Fixed::ZERO, Fixed::ZERO, Fixed::ZERO));
        assert_eq!(n.damage_variance, Fixed::from_int(2), "an absent damageVariance is 2");
        assert_eq!(n.crew_loss.threshold, Fixed::from_int(50));
        assert_eq!(n.crew_loss.shield, Fixed::from_f64(0.2f32 as f64));
        assert_eq!(n.crew_loss.hull, Fixed::from_f64(0.1f32 as f64));
        assert_eq!(n.speed_coefficient, Fixed::from_f64(0.5), "an absent coefficient halves the speed");
        assert_eq!((n.speed_limit, n.max_speed_fraction), (None, None));
        assert_eq!((n.kind, n.role()), (0, crate::NebulaKind::Plain), "an absent nebulaType is 0");

        let (d, w) = unit(
            "classLabel = \"nebula_obj\"\ndisableWeapons = 1\ndisableShields = 1\ndisableCrew = 2\ndisableSensors = 1\n\
             disableCloak = 1\nhideContents = 1\ndamageValue = 12\ndamageVariance = -3\ndamageThreshold = 5\ndamageCrewModifier = 0.5\n\
             damageHullModifier = 0.25\nregenValue = 7.9\nrepairValue = 3\ncraft_speed_coefficient = 0.75\n\
             craft_speed_limit = 40\ncraft_max_speed_fraction = 0.6\nnebulaType = 3\n",
        );
        assert!(w.is_empty(), "{w:?}");
        let n = d.nebula_effects.unwrap();
        assert!(n.disable_weapons && n.disable_shields && n.disable_crew && n.disable_sensors && n.disable_cloak && n.hide_contents);
        assert_eq!(n.damage, Fixed::from_int(12));
        assert_eq!(n.damage_variance, Fixed::from_int(3), "a negative variance draws the same spread");
        assert_eq!(n.crew_loss.threshold, Fixed::from_int(5));
        assert_eq!(n.regen, Fixed::from_int(7), "a whole number: the fraction is cut");
        assert_eq!(n.repair, Fixed::from_int(3));
        assert_eq!(n.speed_coefficient, Fixed::from_f64(0.75));
        assert_eq!(n.speed_limit, Some(Fixed::from_int(40)));
        assert_eq!(n.max_speed_fraction, Some(Fixed::from_f64(0.6f32 as f64)));
        assert_eq!(n.role(), crate::NebulaKind::Hiding);
        for (value, role) in [(1, crate::NebulaKind::Danger), (2, crate::NebulaKind::Danger), (4, crate::NebulaKind::Refuge), (5, crate::NebulaKind::Plain), (6, crate::NebulaKind::Blocking), (-1, crate::NebulaKind::Plain)] {
            let (d, _) = unit(&format!("classLabel = \"nebula_obj\"\nnebulaType = {value}\n"));
            assert_eq!(d.nebula_effects.unwrap().role(), role, "nebulaType {value}");
        }

        let (d, _) = unit("classLabel = \"craft\"\n");
        assert!(d.nebula_effects.is_none());
    }

    /// An absent `attackPower` takes the parent ODF's value, a child's own value wins, in every game
    /// (read from the executable and hooks, static). Invented values.
    #[test]
    fn attack_power_is_inherited_from_the_parent_odf() {
        let parent = "classLabel = \"craft\"\nattackPower = 3\n";
        let resolve = |child: &str| {
            let child = child.to_owned();
            sta_odf::resolve("c.odf", &mut |name| Some(if name.eq_ignore_ascii_case("c.odf") { child.clone() } else { parent.to_owned() })).unwrap()
        };
        for profile in crate::Profile::ALL {
            let read = |text: &str| unit_def_for_profile("c", &resolve(text), None, None, profile, false, &mut Vec::new()).attack_power;
            assert_eq!(read("#include \"p.odf\"\n"), Some(Fixed::from_int(3)), "{profile:?}");
            assert_eq!(read("#include \"p.odf\"\nattackPower = 0.25\n"), Some(Fixed::from_f64(0.25)), "{profile:?}");
        }
    }

    /// `attackPower` keeps zero and negative values in the Armada II family (no engine clamps it;
    /// read from the executable, static); only STA64's magnitude bound applies. Armada I (paused)
    /// and Native keep the earlier floor of zero. Absent stays unset, so the sim's class default
    /// applies. Invented values.
    #[test]
    fn attack_power_keeps_negative_values_in_the_armada_two_family_and_stays_unset_when_absent() {
        use crate::Profile::*;
        let read = |profile, text: &str| unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new()).attack_power;
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            assert_eq!(read(profile, "classLabel = \"craft\"\nattackPower = -2.5\n"), Some(Fixed::from_f64(-2.5)), "{profile:?}");
            assert_eq!(read(profile, "classLabel = \"craft\"\nattackPower = 0\n"), Some(Fixed::ZERO), "{profile:?}");
            assert_eq!(read(profile, "classLabel = \"craft\"\nattackPower = -9000000\n"), Some(Fixed::from_int(-1_000_000)), "{profile:?}");
        }
        for profile in [Sta1Classic, Native] {
            assert_eq!(read(profile, "classLabel = \"craft\"\nattackPower = -2.5\n"), Some(Fixed::ZERO), "{profile:?}");
        }
        for profile in crate::Profile::ALL {
            assert_eq!(read(profile, "classLabel = \"craft\"\n"), None, "{profile:?}");
        }
    }

    /// A negative nebula `damageValue` is kept as written: the engine deals any non-zero value.
    #[test]
    fn nebula_damage_keeps_a_negative_value() {
        let (d, _) = unit("classLabel = \"nebula_obj\"\ndamageValue = -4\n");
        assert_eq!(d.nebula_effects.unwrap().damage, Fixed::from_int(-4));
    }

    /// An ion storm's `damageValue` is a whole number in the Armada II engine (the fraction
    /// dropped toward zero); other field classes and the other profiles keep the fraction.
    /// Invented values.
    #[test]
    fn ion_storm_damage_is_a_whole_number_in_the_armada_ii_engine() {
        use crate::Profile::*;
        let damage = |profile, class: &str, value: &str| {
            read_in(profile, &format!("classLabel = \"{class}\"\ndamageValue = {value}\n")).special_hazard.unwrap().damage
        };
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            assert_eq!(damage(profile, "ionstorm_obj", "7.75"), Fixed::from_int(7), "{profile:?}");
            assert_eq!(damage(profile, "ionstorm_obj", "0.5"), Fixed::ZERO, "{profile:?}");
            assert_eq!(damage(profile, "u_ball_obj", "7.75"), Fixed::from_f64(7.75), "{profile:?}");
        }
        for profile in [Sta1Classic, Native] {
            assert_eq!(damage(profile, "ionstorm_obj", "7.75"), Fixed::from_f64(7.75), "{profile:?}");
        }
    }

    #[test]
    fn a_wormhole_gate_s_transit_keys_are_read_and_other_classes_have_none() {
        let (d, w) = unit("classLabel = \"wormhole_obj\"\nAnimationTime = 1.5f\nClosedScale = 0.5\nOpenScale = 3\nSpeedEffectRange = 80\nMaxSpeedFactor = 6\nScaleEffectRange = 70\n");
        assert!(w.is_empty(), "{w:?}");
        let t = d.wormhole_transit;
        assert_eq!((t.animation_time, t.closed_scale, t.open_scale), (Some(Fixed::from_f64(1.5)), Some(Fixed::from_f64(0.5)), Some(Fixed::from_int(3))));
        assert_eq!((t.speed_effect_range, t.max_speed_factor, t.scale_effect_range, t.max_scale_factor), (Some(Fixed::from_int(80)), Some(Fixed::from_int(6)), Some(Fixed::from_int(70)), None));
        let (craft, _) = unit("classLabel = \"craft\"\nAnimationTime = 1.5\n");
        assert_eq!(craft.wormhole_transit, crate::WormholeTransitDef::default());
    }

    /// `expireOnClose` is read by the Armada II family's gate class and not by Armada I's (read from
    /// the executable, static).
    #[test]
    fn expire_on_close_is_read_by_the_armada_two_family_only() {
        let gate = odf("classLabel = \"wormhole_obj\"\nexpireOnClose = 1\n");
        let read = |profile| unit_def_for_profile("g", &gate, None, None, profile, false, &mut Vec::new()).wormhole_transit.expire_on_close;
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4, crate::Profile::Native] {
            assert!(read(profile), "{profile:?}");
        }
        assert!(!read(crate::Profile::Sta1Classic));
        let off = odf("classLabel = \"wormhole_obj\"\nexpireOnClose = 0\n");
        assert!(!unit_def_for_profile("g", &off, None, None, crate::Profile::Sta2Classic, false, &mut Vec::new()).wormhole_transit.expire_on_close);
    }

    /// `criticalHitPercent` has no effect in any game (Armada I reads it but the value cancels out of
    /// its roll; the Armada II family never reads it: read from the executable, static), so it
    /// leaves the unit's typed stats as they are in every profile.
    #[test]
    fn critical_hit_percent_changes_nothing() {
        let base = "classLabel = \"craft\"\nintrinsicValue = 0.5\n";
        let plain = odf(base);
        let with = odf(&format!("{base}criticalHitPercent = 50\n"));
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4, crate::Profile::Native] {
            let read = |o: &Odf| unit_def_for_profile("u", o, None, None, profile, false, &mut Vec::new()).stats;
            assert_eq!(read(&plain), read(&with), "{profile:?}");
        }
    }

    #[test]
    fn stat_keys_are_read() {
        let (d, w) = unit(
            "classLabel = \"craft\"\nintrinsicValue = 0.45f\ncriticalHitPercent = 5\n\
             hullTargetHardpoints = \"hp01\" \"\" \"hp03\"\ncriticalTargetHardpoints = \"hp10\"\n\"hp11\" \"hp12\"\n\
             enginesTargetHardpoints = \"e1\" \"e2\"\nsensorsTargetHardpoints = \"s1\"\nweaponsSparkTime = 1.5\n\
             shipType = \"F\"\nisHero = 1\nselfDestruct = \"GSelfD\"\nmissileDetonator = \"gdeton\"\ndefaultGreenAlert = 0\n\
             alwaysUseSpecialWeapons = 1\ndamagedScan = 250\navoidanceClass = 3\ncollisionRadius = 12.5\ndistanceBelowGrid = 50\nshieldPad = -2\nshieldScale = 1.5\n\
             maxExtraWeapons = 2\ncanAttack = 0\ncanAttackPlanets = 1\ncanOnlyAttackPlanets = 0\nrecyclesInPlace = 1\n\
             shipIsBuiltByEvolution = 1\nshipIsBuiltByShips = 0\nhealthRate = 0.2\npercentNebulaWarn = 0.5\n\
             dockingSpeedFactor = 0.25\ndecommissionValue = 40\naiName = \"Fed_Destroyer\"\n\
             possibleCraftNames = \"Alpha One\" \"\" \"Beta\"\n",
        );
        assert!(w.is_empty(), "{w:?}");
        let s = &d.stats;
        assert_eq!(s.intrinsic_value, Some(Fixed::from_f64(0.45f32 as f64)));
        assert_eq!(s.hull_target_hardpoints, ["hp01", "", "hp03"], "an empty name keeps its place");
        assert_eq!(s.possible_craft_names, ["Alpha One", "", "Beta"], "a craft name keeps its row, so the companion keys line up");
        assert_eq!(s.critical_target_hardpoints, ["hp10", "hp11", "hp12"], "a continued list is one list");
        assert_eq!(s.system_target_hardpoints[0], ["e1", "e2"]);
        assert_eq!(s.system_target_hardpoints[4], ["s1"]);
        assert!(s.system_target_hardpoints[1].is_empty());
        assert_eq!(s.system_spark_time, [None, Some(Fixed::from_f64(1.5)), None, None, None]);
        assert_eq!((s.ship_type.as_deref(), s.self_destruct.as_deref(), s.missile_detonator.as_deref()), (Some("f"), Some("gselfd"), Some("gdeton")));
        assert_eq!((s.is_hero, s.default_green_alert, s.always_use_special_weapons), (Some(true), Some(false), Some(true)));
        assert_eq!((s.damaged_scan, s.avoidance_class, s.max_extra_weapons), (Some(Fixed::from_int(250)), Some(3), Some(2)));
        assert_eq!((s.collision_radius, s.shield_pad), (Some(Fixed::from_f64(12.5)), Some(Fixed::from_int(-2))));
        assert_eq!(s.distance_below_grid, Some(Fixed::from_int(50)));
        assert_eq!(s.shield_scale, Some(Fixed::from_f64(1.5)));
        assert_eq!(d.shield_contact_scale(crate::Profile::Fo4), Some(Fixed::from_f64(1.5)), "Roots reads it");
        assert_eq!(d.shield_contact_scale(crate::Profile::Fo3), None, "no other game does");
        assert_eq!(s.can_attack, Some(false));
        assert_eq!((s.can_attack_planets, s.can_only_attack_planets, s.recycles_in_place), (Some(true), Some(false), Some(true)));
        assert_eq!((s.built_by_evolution, s.built_by_ships), (Some(true), Some(false)));
        assert_eq!((s.health_rate, s.percent_nebula_warn), (Some(Fixed::from_f64(0.2f32 as f64)), Some(Fixed::from_f64(0.5))));
        assert_eq!((s.docking_speed_factor, s.decommission_value, s.ai_name.as_deref()), (Some(Fixed::from_f64(0.25)), Some(40), Some("fed_destroyer")));
    }

    /// The missile controller is attached by its `aiName` written exactly: the engine's lookup is case sensitive.
    #[test]
    fn the_missile_controller_is_named_case_sensitively() {
        for (name, controller) in [(MISSILE_CONTROLLER.to_owned(), true), (MISSILE_CONTROLLER.to_ascii_lowercase(), false), ("craftbrain".to_owned(), false)] {
            let (d, _) = unit(&format!("classLabel = \"craft\"\naiName = \"{name}\"\n"));
            assert_eq!(d.stats.missile_controller, controller, "{name}");
        }
    }

    /// `aiName` selects the behaviour controller from the profile's registry, written exactly;
    /// an empty, unknown or differently cased name selects none, and in a classic profile such
    /// a unit refuses orders. Armada I registers only three controllers; the fighter controller
    /// is the Fleet Operations hooks'.
    #[test]
    fn ai_name_selects_the_controller_from_the_profile_registry() {
        use crate::Profile::*;
        let read = |ai: Option<&str>, profile| {
            let text = match ai {
                Some(name) => format!("classLabel = \"craft\"\naiName = \"{name}\"\n"),
                None => "classLabel = \"craft\"\n".to_owned(),
            };
            let d = unit_def_for_profile("ship", &odf(&text), None, None, profile, false, &mut Vec::new());
            (d.controller, d.orders_refused)
        };
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            for &(name, c) in &A2_CONTROLLERS {
                assert_eq!(read(Some(name), profile), (Some(c), false), "{profile:?} {name}");
                assert_eq!(read(Some(&name.to_ascii_lowercase()), profile), (None, true), "{profile:?} {name} lower case");
            }
            for absent in [None, Some(""), Some("st_no_such_controller")] {
                assert_eq!(read(absent, profile), (None, true), "{profile:?} {absent:?}");
            }
        }
        assert_eq!(read(Some(FIGHTER_CONTROLLER), Sta2Classic), (None, true));
        for profile in [Fo3, FleetOps4, Fo4] {
            assert_eq!(read(Some(FIGHTER_CONTROLLER), profile), (Some(Controller::Fighter), false), "{profile:?}");
        }
        for (i, &(name, c)) in A2_CONTROLLERS.iter().enumerate() {
            let a1 = if i < 3 { (Some(c), false) } else { (None, true) };
            assert_eq!(read(Some(name), Sta1Classic), a1, "Armada I {name}");
        }
        for &(name, c) in &A2_CONTROLLERS {
            assert_eq!(c.ai_name(), name);
        }
        assert_eq!(Controller::Fighter.ai_name(), FIGHTER_CONTROLLER);
        // A map object takes no orders anyway: it has nothing to refuse.
        let moon = unit_def_for_profile("rock", &odf("classLabel = \"moon\"\n"), None, None, Sta2Classic, false, &mut Vec::new());
        assert!(!moon.orders_refused);
        // STA64's own profile knows the names but keeps orders without one.
        assert_eq!(read(None, Native), (None, false));
        assert_eq!(read(Some(FIGHTER_CONTROLLER), Native), (Some(Controller::Fighter), false));
    }

    /// Armada II family: a commandable class whose `aiName` names no controller gets one load-time
    /// warning; a known name, an absent one, a prop, Armada I and Native get none.
    #[test]
    fn an_unknown_controller_name_warns_once_in_the_armada_two_family() {
        let warns = |profile: crate::Profile, class: &str, ai: Option<&str>| {
            let text = format!("classLabel = \"{class}\"\nmaxHealth = 10\n{}", ai.map(|n| format!("aiName = \"{n}\"\n")).unwrap_or_default());
            let mut warnings = Vec::new();
            unit_def_for_profile("st_unit", &odf(&text), None, None, profile, false, &mut warnings);
            warnings.iter().filter(|w| w.message.contains("behaviour controller")).count()
        };
        let craft = crate::Controller::Craft.ai_name();
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            assert_eq!(warns(profile, "craft", None), 0, "{profile:?}: absent");
            assert_eq!(warns(profile, "craft", Some("")), 0, "{profile:?}: empty");
            assert_eq!(warns(profile, "starbase", Some("st_no_such_controller")), 1, "{profile:?}: unknown");
            assert_eq!(warns(profile, "craft", Some(&craft.to_ascii_lowercase())), 1, "{profile:?}: wrong case");
            assert_eq!(warns(profile, "craft", Some(craft)), 0, "{profile:?}: known");
            assert_eq!(warns(profile, "asteroid", None), 0, "{profile:?}: not commandable");
        }
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Native] {
            assert_eq!(warns(profile, "craft", Some("st_no_such_controller")), 0, "{profile:?}");
        }
    }

    /// The neutral trader and scavenger roles follow the controller, so their names are exact too.
    #[test]
    fn ferengi_roles_need_the_controller_written_exactly() {
        use crate::def::FerengiRole::*;
        let (trader, salvage) = (Controller::Trader.ai_name(), Controller::Salvage.ai_name());
        for (class, name, role) in [("cargo_ship", trader.to_owned(), Some(Trader)), ("scavenger", salvage.to_owned(), Some(Scavenger)),
            ("cargo_ship", trader.to_ascii_lowercase(), None), ("scavenger", salvage.to_ascii_uppercase(), None), ("craft", trader.to_owned(), None)] {
            let text = format!("classLabel = \"{class}\"\naiName = \"{name}\"\n");
            let d = unit_def_for_profile("ship", &odf(&text), None, None, crate::Profile::Sta2Classic, false, &mut Vec::new());
            assert_eq!(d.ferengi_role, role, "{class} {name}");
        }
        // The salvage controller does not read the class in the Armada II family; Armada I keeps
        // the scavenger class.
        let text = format!("classLabel = \"craft\"\naiName = \"{salvage}\"\n");
        for (profile, role) in [(crate::Profile::Fo4, Some(Scavenger)), (crate::Profile::Sta2Classic, Some(Scavenger)), (crate::Profile::Sta1Classic, None)] {
            let d = unit_def_for_profile("ship", &odf(&text), None, None, profile, false, &mut Vec::new());
            assert_eq!(d.ferengi_role, role, "{profile:?}");
        }
    }

    #[test]
    fn malformed_stat_values_warn_and_stay_unset() {
        let (d, w) = unit("classLabel = \"craft\"\nintrinsicValue = lots\nisHero = maybe\navoidanceClass = big\nselfDestruct = \"NULL\"\n");
        assert_eq!((d.stats.intrinsic_value, d.stats.is_hero, d.stats.avoidance_class, d.stats.self_destruct.as_deref()), (None, None, None, None));
        assert_eq!(w.len(), 3, "{w:?}");
    }

    #[test]
    fn armada_one_warp_keys_are_read_and_absent_keys_leave_them_zero() {
        let ph = odf("impulseSpeed = 20\nwarpSpeed = 100\ntooCloseForWarp = 10;\nheadingCloseEnoughForWarp = 30;\n");
        let m = movement(Some(&ph), "p.odf", &mut Vec::new());
        assert_eq!((m.too_close_for_warp, m.heading_close_for_warp), (Fixed::from_int(10), Fixed::from_int(30)));
        assert!(m.warp_speed > m.max_speed);
        let none = movement(Some(&odf("impulseSpeed = 20\nwarpSpeed = 100\n")), "p.odf", &mut Vec::new());
        assert_eq!((none.too_close_for_warp, none.heading_close_for_warp), (Fixed::ZERO, Fixed::ZERO));
        // A heading band without a distance asks for nothing.
        let band = movement(Some(&odf("impulseSpeed = 20\nheadingCloseEnoughForWarp = 30\n")), "p.odf", &mut Vec::new());
        assert_eq!(band.heading_close_for_warp, Fixed::ZERO);
    }

    /// Sweep M2 flight: the Armada II engine's smooth control reads the pitch and roll keys; the
    /// Borg control, the Native reader and a file without any of them carry none.
    #[test]
    fn the_smooth_control_reads_the_pitch_and_roll_keys() {
        let keys = "combatSpeed = 10\nimpulseSpeed = 20\npitchOmega = 2\npitchAlpha = 0.5\npitchDefault = -10\npitchDefaultSpeed = 1\npitchOmegaFractionAtRest = 0.25\nrollCoupling = 3\n";
        let ph = odf(&format!("physics = \"smooth\"\n{keys}"));
        let a = a2_movement(Some(&ph), None, "p.odf", &mut Vec::new()).attitude.expect("attitude keys");
        let p = a.pitch.expect("pitch servo");
        let f = Fixed::from_f64;
        assert_eq!((p.omega, p.alpha, p.default, p.default_speed), (f(2.0), f(0.5), f(-10.0), f(1.0)));
        assert_eq!((p.omega_at_rest, p.alpha_at_rest), (f(0.25), Fixed::ONE));
        assert_eq!(a.roll_coupling, f(3.0));
        // Roll alone: no pitch servo.
        let roll = odf("physics = \"smooth\"\ncombatSpeed = 10\nimpulseSpeed = 20\nrollCoupling = 1\n");
        let a = a2_movement(Some(&roll), None, "p.odf", &mut Vec::new()).attitude.unwrap();
        assert_eq!((a.pitch, a.roll_coupling), (None, Fixed::ONE));
        let plain = odf("physics = \"smooth\"\ncombatSpeed = 10\nimpulseSpeed = 20\n");
        assert_eq!(a2_movement(Some(&plain), None, "p.odf", &mut Vec::new()).attitude, None);
        let borg = odf(&format!("physics = \"borg\"\n{keys}"));
        assert_eq!(a2_movement(Some(&borg), None, "p.odf", &mut Vec::new()).attitude, None);
        assert_eq!(movement(Some(&ph), "p.odf", &mut Vec::new()).attitude, None);
    }

    /// `turnControlSquared` is a Boolean under the Armada II engine: `true`/`false`, else the
    /// whole-number prefix, so a fraction below one reads false (read from the executable,
    /// static).
    #[test]
    fn turn_control_squared_takes_the_engine_boolean_read() {
        let read = |value: &str| {
            let ph = odf(&format!("physics = \"smooth\"\ncombatSpeed = 10\nimpulseSpeed = 20\nturnControlSquared = {value}\n"))
                .with_value_rules(sta_odf::ValueRules::Classic);
            let mut w = Vec::new();
            let squared = a2_movement(Some(&ph), None, "p.odf", &mut w).turn_control_squared;
            assert!(w.is_empty(), "{value}: {w:?}");
            squared
        };
        for (value, squared) in [("0.5", false), ("1.5", true), ("2", true), ("-1", true), ("0", false), ("TRUE", true), ("false", false)] {
            assert_eq!(read(value), squared, "{value}");
        }
    }

    /// Sweep M2: the Armada II family reads neither warp-on-move key, so its physics reader drops them; the Native
    /// reader keeps them.
    #[test]
    fn the_armada_two_family_ignores_the_armada_one_warp_keys() {
        let ph = odf("physics = \"smooth\"\ncombatSpeed = 10\nimpulseSpeed = 20\nwarpSpeed = 100\ntooCloseForWarp = 10\nheadingCloseEnoughForWarp = 30\n");
        let m = a2_movement(Some(&ph), None, "p.odf", &mut Vec::new());
        assert!(m.max_speed > Fixed::ZERO && m.warp_speed > m.max_speed);
        assert_eq!((m.too_close_for_warp, m.heading_close_for_warp), (Fixed::ZERO, Fixed::ZERO));
        let native = movement(Some(&ph), "p.odf", &mut Vec::new());
        assert_eq!((native.too_close_for_warp, native.heading_close_for_warp), (Fixed::from_int(10), Fixed::from_int(30)));
    }

    /// The smooth-physics keys of a stock-shaped physics ODF (values and the
    /// trailing `;` as stock `sbattphys.odf` writes them).
    #[test]
    fn smooth_keys_are_read() {
        let ph = odf(
            "physics = \"smooth\"\ncombatSpeed = 40\nimpulseSpeed = 80\ntooCloseToTurn = 50;\npathLeadDistance = 150;\n\
             forwardAccel = 3;\nturnOmega = 1;\nturnAlpha = 1;\nturnOmegaFractionAtRest = .0;\nturnAlphaFractionAtRest = .0;\n\
             turnControlSquared = 1;\nturnControlAngle = 30;\nforwardControlDistance = 100;\n",
        );
        let mut w = Vec::new();
        let m = movement(Some(&ph), "p.odf", &mut w);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(m.combat_speed, Fixed::from_int(40));
        assert_eq!(m.max_speed, Fixed::from_int(80));
        assert_eq!(m.turn_alpha_at_rest, Fixed::ZERO);
        assert_eq!(m.too_close_to_turn, Fixed::from_int(50));
        assert_eq!(m.path_lead, Fixed::from_int(150));
        assert_eq!(m.turn_control_angle, Fixed::from_int(30));
        assert!(m.turn_control_squared);
        assert_eq!(m.forward_control_distance, Fixed::from_int(100));
        assert!(m.has_smooth_keys());
    }

    /// Without the keys, the defaults (and no change to hashes).
    #[test]
    fn smooth_keys_default() {
        let mut w = Vec::new();
        let m = movement(Some(&odf("impulseSpeed = 120\nturnOmegaFractionAtRest = 1\n")), "p.odf", &mut w);
        assert_eq!(m.combat_speed, m.max_speed);
        assert_eq!(m.turn_alpha_at_rest, Fixed::ONE);
        assert!(!m.has_smooth_keys());
        assert!(!MoveStats::default().has_smooth_keys());
    }

    /// The Armada II engine profiles: `physics` picks the control class by a
    /// case-insensitive prefix; absent or unknown is hover (interim: flies
    /// smooth, with a warning). Native and Armada I read no control class.
    /// Invented values.
    #[test]
    fn physics_selects_the_control_class() {
        let file = |physics: &str| odf(&format!("impulseSpeed = 60\ncombatSpeed = 50\n{physics}"));
        let a2 = |ph: &Odf| {
            let mut w = Vec::new();
            (a2_movement(Some(ph), None, "p.odf", &mut w).control, w)
        };
        for (text, want) in [
            ("physics = \"smooth\"\n", FlightControl::Smooth),
            ("physics = \"smoothie\"\n", FlightControl::Smooth),
            ("physics = \"BORG\"\n", FlightControl::Borg),
            ("physics = \"borgish\"\n", FlightControl::Borg),
            ("physics = \"Hover\"\n", FlightControl::Hover),
            ("physics = \"glide\"\n", FlightControl::Hover),
            ("", FlightControl::Hover),
        ] {
            let (got, w) = a2(&file(text));
            assert_eq!(got, want, "{text}");
            assert_eq!(w.iter().any(|w| w.message.contains("hover")), want == FlightControl::Hover, "{text}: {w:?}");
        }
        let borg = file("physics = \"borg\"\n");
        for profile in crate::Profile::ALL {
            let ship = odf("classLabel = \"craft\"\n");
            let d = unit_def_for_profile("ship", &ship, Some(&borg), None, profile, false, &mut Vec::new());
            let want = if profile.is_armada2() { FlightControl::Borg } else { FlightControl::Smooth };
            assert_eq!(d.movement.control, want, "{profile:?}");
            assert_eq!(d.movement.borg.is_some(), profile.is_armada2(), "{profile:?}");
        }
    }

    /// Armada II engine: a physics file counts only with `combatSpeed > 0`;
    /// otherwise the craft never moves or turns, whatever its other keys say. Native
    /// keeps moving at `impulseSpeed`. Invented values.
    #[test]
    fn a2_physics_file_needs_positive_combat_speed() {
        // Absent, zero and negative `combatSpeed`; the last file also sets every motion and turn
        // key, which the engine then ignores: no speed, no turning, no combat speed.
        for text in [
            "impulseSpeed = 60\nphysics = \"smooth\"\n",
            "impulseSpeed = 60\ncombatSpeed = 0\nphysics = \"smooth\"\n",
            "impulseSpeed = 60\ncombatSpeed = -5\nphysics = \"borg\"\nwarpSpeed = 200\nturnOmega = 2\nturnAlpha = 1\n\
             tooCloseToTurn = 12\npathLeadDistance = 90\nbraccelControlStiffness = 3\n",
        ] {
            let ph = odf(text);
            let mut w = Vec::new();
            assert_eq!(a2_movement(Some(&ph), None, "p.odf", &mut w), MoveStats::STATIC, "{text}");
            assert!(w.iter().any(|w| w.message.contains("combatSpeed")), "{w:?}");
            let ship = odf("classLabel = \"craft\"\n");
            for profile in crate::Profile::ALL {
                let d = unit_def_for_profile("ship", &ship, Some(&ph), None, profile, false, &mut Vec::new());
                assert_eq!(d.movement.max_speed > Fixed::ZERO, !profile.is_armada2(), "{profile:?} {text}");
            }
        }
        let ok = odf("impulseSpeed = 60\ncombatSpeed = 50\nphysics = \"smooth\"\n");
        let mut w = Vec::new();
        let m = a2_movement(Some(&ok), None, "p.odf", &mut w);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!((m.max_speed, m.combat_speed, m.control, m.borg), (Fixed::from_int(60), Fixed::from_int(50), FlightControl::Smooth, None));
    }

    /// #1770: with a positive `combatSpeed`, absent `impulseSpeed`, `tooCloseToTurn` and
    /// `pathLeadDistance` take the craft root values in the Armada II family; a negative lead
    /// counts by its size. Native keeps a static unit and its own values. Invented values.
    #[test]
    fn a2_absent_motion_keys_take_the_craft_root_values() {
        let bare = odf("combatSpeed = 40\nphysics = \"smooth\"\n");
        let m = a2_movement(Some(&bare), None, "p.odf", &mut Vec::new());
        assert_eq!(m.max_speed, Fixed::from_int(30));
        assert_eq!(m.too_close_to_turn, Fixed::from_int(25));
        assert_eq!(m.path_lead, Fixed::from_f64(f64::from(30f32.sqrt())));
        assert!((m.path_lead.to_f32() - 5.477).abs() < 1e-3);
        let ship = odf("classLabel = \"craft\"\n");
        for profile in crate::Profile::ALL {
            let d = unit_def_for_profile("ship", &ship, Some(&bare), None, profile, false, &mut Vec::new());
            if profile.is_armada2() {
                assert_eq!((d.movement.max_speed, d.movement.too_close_to_turn), (Fixed::from_int(30), Fixed::from_int(25)), "{profile:?}");
            } else if profile == crate::Profile::Native {
                assert_eq!(d.movement, MoveStats::STATIC, "{profile:?}");
            }
        }
        let native = movement(Some(&odf("impulseSpeed = 40\n")), "p.odf", &mut Vec::new());
        assert_eq!((native.too_close_to_turn, native.path_lead), (Fixed::from_int(50), Fixed::from_int(150)));
        let negative = odf("combatSpeed = 40\nimpulseSpeed = 50\npathLeadDistance = -100\ntooCloseToTurn = 12\n");
        let m = a2_movement(Some(&negative), None, "p.odf", &mut Vec::new());
        assert_eq!((m.max_speed, m.path_lead, m.too_close_to_turn), (Fixed::from_int(50), Fixed::from_int(100), Fixed::from_int(12)));
    }

    /// Borg keys: set 0 from the physics file; set 1 the combat file over the
    /// physics file; the spin keys from set 1. Absent keys take the interim
    /// values with one warning each. Invented values.
    #[test]
    fn borg_keys_read_both_sets() {
        let n = |v: f64| Fixed::from_f64(v);
        let ph = odf(
            "impulseSpeed = 70\ncombatSpeed = 55\nphysics = \"borg\"\nbraccelControlStiffness = 3\nfrontBackInertia = 5\n\
             tooSlowToTurn = 7\nmaxRotationSpeed = 0.5\nrotationAcceleration = 3\nrotationStiffness = 2\n",
        );
        let combat = odf("frontBackInertia = 20\nrotationStiffness = 4\n");
        let mut w = Vec::new();
        let b = a2_movement(Some(&ph), Some(&combat), "p.odf", &mut w).borg.unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(b.sets[0], BorgLinear { braccel_control_stiffness: n(3.0), front_back_inertia: n(5.0), too_slow_to_turn: n(7.0) });
        assert_eq!(b.sets[1], BorgLinear { braccel_control_stiffness: n(3.0), front_back_inertia: n(20.0), too_slow_to_turn: n(7.0) });
        assert_eq!((b.max_rotation_speed, b.rotation_acceleration, b.rotation_stiffness), (n(0.5), n(3.0), n(4.0)));
        // No combat file: set 1 equals set 0.
        let alone = a2_movement(Some(&ph), None, "p.odf", &mut Vec::new()).borg.unwrap();
        assert_eq!(alone.sets[0], alone.sets[1]);
        assert_eq!(alone.rotation_stiffness, n(2.0));
        // Absent keys: interim values, a warning per key.
        let bare = odf("impulseSpeed = 70\ncombatSpeed = 55\nphysics = \"borg\"\n");
        let mut w = Vec::new();
        let b = a2_movement(Some(&bare), Some(&odf("tooSlowToTurn = 9\n")), "p.odf", &mut w).borg.unwrap();
        assert_eq!(b.sets[0], BorgLinear { braccel_control_stiffness: n(10.0), front_back_inertia: n(2.0), too_slow_to_turn: n(1.0) });
        assert_eq!(b.sets[1].too_slow_to_turn, n(9.0));
        assert_eq!((b.max_rotation_speed, b.rotation_acceleration, b.rotation_stiffness), (n(0.25), n(2.0), n(1.0)));
        assert_eq!(w.iter().filter(|w| w.message.contains("Borg physics key")).count(), 6, "{w:?}");
    }

    fn read_in(profile: crate::Profile, text: &str) -> UnitDef {
        unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new())
    }

    /// A craft without `rangeScan` sees as far as the craft class's root value in the Armada II
    /// family; a planet or prop does not, and Native keeps zero.
    #[test]
    fn an_absent_range_scan_takes_the_craft_default_in_the_armada_two_family() {
        use crate::Profile::*;
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            assert_eq!(read_in(profile, "classLabel = \"wingman\"\n").sensor, Fixed::from_int(CRAFT_SENSOR_RANGE_DEFAULT), "{profile:?}");
            assert_eq!(read_in(profile, "classLabel = \"wingman\"\nrangeScan = 650\n").sensor, Fixed::from_int(650), "{profile:?}");
            assert_eq!(read_in(profile, "classLabel = \"planet\"\n").sensor, Fixed::ZERO, "{profile:?}");
        }
        assert_eq!(read_in(Native, "classLabel = \"wingman\"\n").sensor, Fixed::ZERO);
    }

    #[test]
    fn can_we_build_in_here_is_read_by_the_armada_two_engines_only() {
        use crate::Profile::*;
        let inside = |profile, text: &str| read_in(profile, &format!("classLabel = \"nebula_obj\"\n{text}"))
            .nebula_pathing.unwrap().build_inside;
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            assert!(inside(profile, "canWeBuildInHere = 1\n"), "{profile:?}");
            assert!(!inside(profile, "canWeBuildInHere = 0\n"), "{profile:?}");
            assert!(!inside(profile, ""), "{profile:?}");
        }
        // Armada I has no reader; Native's site rule does not use the key (#1968 review).
        for profile in [Sta1Classic, Native] {
            assert!(!inside(profile, "canWeBuildInHere = 1\n"), "{profile:?}");
        }
    }

    #[test]
    fn repair_permission_keys_are_read_only_by_the_fo_hooks() {
        use crate::Profile::*;
        let text = "classLabel = \"repairship\"\ncanShipyardRepair = 0\ncanRepairshipRepair = 0\nrepairsShields = 1\n";
        for profile in [Sta1Classic, Sta2Classic] {
            let r = read_in(profile, text).repair;
            assert_eq!((r.can_shipyard_repair, r.can_repairship_repair, r.repairs_shields), (None, None, None), "{profile:?}");
        }
        for profile in [Fo3, FleetOps4, Fo4, Native] {
            let r = read_in(profile, text).repair;
            assert_eq!((r.can_shipyard_repair, r.can_repairship_repair, r.repairs_shields), (Some(false), Some(false), Some(true)), "{profile:?}");
        }
    }

    #[test]
    fn fleet_operations_object_keys_are_read_only_by_the_hooks_and_native() {
        use crate::Profile::*;
        let text = "classLabel = \"craft\"\ninvincible = 1\npriorityBuild = 1\noriginalClass = \"fx_base.odf\"\n";
        for profile in [Sta1Classic, Sta2Classic] {
            let d = read_in(profile, text);
            assert_eq!((d.fleet_policy.invincible, d.fleet_policy.priority_build, d.original_class), (false, false, None), "{profile:?}");
        }
        for profile in [Fo3, FleetOps4, Fo4, Native] {
            let d = read_in(profile, text);
            assert_eq!((d.fleet_policy.invincible, d.fleet_policy.priority_build, d.original_class.as_deref()), (true, true, Some("fx_base")), "{profile:?}");
        }
        assert_eq!(read_in(Fo4, "classLabel = \"craft\"\noriginalClass = \"\"\n").original_class, None, "an empty value names no class");
    }

    #[test]
    fn decommission_default_follows_each_engines_yard_classes() {
        use crate::Profile::*;
        let yard = "classLabel = \"shipyard\"\n";
        let off_yard = "classLabel = \"shipyard\"\ndecommissionFacility = 0\n";
        let base = "classLabel = \"starbase\"\ndecommissionFacility = 1\n";
        let plain_base = "classLabel = \"starbase\"\n";
        let other = "classLabel = \"research\"\ndecommissionFacility = 1\n";
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            assert_eq!(read_in(profile, yard).repair.decommission_facility, Some(true), "{profile:?}: a yard without the key takes ships");
            assert_eq!(read_in(profile, off_yard).repair.decommission_facility, Some(false), "{profile:?}");
            assert_eq!(read_in(profile, base).repair.decommission_facility, Some(true), "{profile:?}: a starbase takes the authored value");
            assert_eq!(read_in(profile, plain_base).repair.decommission_facility, Some(false), "{profile:?}: a starbase without the key is no facility");
            assert_eq!(read_in(profile, other).repair.decommission_facility, None, "{profile:?}: only the yard classes read the key");
        }
        let plain_build_yard = "classLabel = \"buildyard\"\n";
        assert_eq!(read_in(Sta2Classic, plain_build_yard).repair.decommission_facility, None, "stock Armada II has no build yard class");
        for profile in [Fo3, FleetOps4, Fo4] {
            assert_eq!(read_in(profile, plain_build_yard).repair.decommission_facility, Some(true), "{profile:?}: the build yard defaults on as a shipyard");
        }
        assert_eq!(read_in(Sta1Classic, yard).repair.decommission_facility, None, "Armada I has no decommission yards");
        assert_eq!(read_in(Sta1Classic, base).repair.decommission_facility, None);
        assert_eq!(read_in(Native, yard).repair.decommission_facility, None, "Native reads the authored flag only");
        assert_eq!(read_in(Native, base).repair.decommission_facility, Some(true));
        // #1787: the Fleet Operations build yard is built on the shipyard class: decommission,
        // repair and the allied repair upgrade as a shipyard; stock Armada II has no such class.
        let build_yard = "classLabel = \"buildyard\"\nalliedRepairUpgrade = \"perk\"\n";
        for profile in [Fo3, FleetOps4, Fo4] {
            let d = read_in(profile, build_yard);
            assert_eq!(d.repair.decommission_facility, Some(true), "{profile:?}");
            assert!(d.is_repair_facility(profile), "{profile:?}");
            assert_eq!(d.repair.allied_upgrade.as_deref(), Some("perk"), "{profile:?}");
        }
        let d = read_in(Sta2Classic, build_yard);
        assert_eq!((d.repair.decommission_facility, d.is_repair_facility(Sta2Classic), d.repair.allied_upgrade), (None, false, None));
    }

    /// #1787: the engines read `upgradeLevel` as a whole-number prefix; levels outside the
    /// window (0, 1, absent) leave the pod ignored. Native keeps whole numbers only.
    #[test]
    fn upgrade_level_reads_a_whole_number_prefix() {
        use crate::Profile::*;
        let tier = |level: &str, profile| {
            let text = format!("classLabel = \"pod\"\nisShipUpgrade = 1\nupgradeSystem = \"engines\"\nupgradeMultiplier = 1.5\n{level}");
            read_in(profile, &text).system_upgrade.map(|u| u.tier)
        };
        for profile in [Sta2Classic, Fo3, FleetOps4, Fo4] {
            assert_eq!(tier("upgradeLevel = 2.5\n", profile), Some(2), "{profile:?}");
            assert_eq!(tier("upgradeLevel = 3 // note\n", profile), Some(3), "{profile:?}");
            assert_eq!(tier("upgradeLevel = 0\n", profile), None, "{profile:?}");
            assert_eq!(tier("", profile), None, "{profile:?}");
        }
        assert_eq!(tier("upgradeLevel = 2.5\n", Native), None);
        assert_eq!(tier("upgradeLevel = 2\n", Native), Some(2));
    }

    /// #1787: in Roots a producer class naming a `buildHardpoint` is the repair word and selects
    /// like a ship; without the hardpoint, or in the other engines, a starbase stays a station.
    #[test]
    fn roots_yards_with_a_build_hardpoint_count_as_ships() {
        use crate::admirals_log::individual::ShipClass;
        use crate::Profile::*;
        let base = "classLabel = \"starbase\"\nshipClass = \"station\"\nbuildHardpoint = \"hp_build\"\n";
        let plain = "classLabel = \"starbase\"\n";
        let craft = "classLabel = \"craft\"\nshipClass = \"cruiser\"\nbuildHardpoint = \"hp_build\"\n";
        let d = read_in(Fo4, base);
        assert!(d.roots_yard_as_ship(Fo4));
        assert_eq!(ShipClass::of_def(&d, Fo4, true), ShipClass::Repair);
        assert_eq!(ShipClass::of_def(&read_in(Fo4, plain), Fo4, true), ShipClass::Station);
        assert_eq!(ShipClass::of_def(&read_in(Fo4, craft), Fo4, false), ShipClass::Cruiser, "a craft class is no producer");
        for profile in [Sta2Classic, Fo3, FleetOps4, Native] {
            let d = read_in(profile, base);
            assert!(!d.roots_yard_as_ship(profile), "{profile:?}");
            assert_eq!(ShipClass::of_def(&d, profile, true), ShipClass::Station, "{profile:?}");
        }
    }

    #[test]
    fn negative_recycling_fraction_falls_back_to_the_race() {
        let d = read_in(crate::Profile::Sta2Classic, "classLabel = \"shipyard\"\ndilithiumRecyclingFraction = -0.5\nmetalRecyclingFraction = 0.25\n");
        assert_eq!(d.repair.dilithium_recycling, None, "negative means unset");
        assert_eq!(d.repair.metal_recycling, Some(Fixed::from_f64(0.25)));
        let zero = read_in(crate::Profile::Sta2Classic, "classLabel = \"shipyard\"\ndilithiumRecyclingFraction = 0\n");
        assert_eq!(zero.repair.dilithium_recycling, Some(Fixed::ZERO), "zero is a real fraction");
    }

    #[test]
    fn build_items_past_the_engines_limit_are_ignored() {
        use crate::Profile::*;
        let text: String = std::iter::once("classLabel = \"shipyard\"\n".to_owned())
            .chain((0..60).map(|i| format!("buildItem{i} = \"widget{i}\"\n")))
            .collect();
        let count = |profile| read_in(profile, &text).build.list.len();
        assert_eq!(count(Sta1Classic), A1_BUILD_ITEMS as usize);
        assert_eq!(count(Sta2Classic), A2_BUILD_ITEMS as usize);
        for profile in [Fo3, FleetOps4, Fo4] {
            assert_eq!(count(profile), FO_HOOK_BUILD_ITEMS as usize, "{profile:?}");
        }
        assert_eq!(count(Native), 60, "Native reads every item");
        let last = read_in(Sta2Classic, &text).build.list.last().cloned();
        assert_eq!(last, Some(DefRef::new(format!("widget{}", A2_BUILD_ITEMS - 1))), "the first items are kept");
    }

    #[test]
    fn push_build_items_only_where_a_fleet_operations_hook_reads_them() {
        use crate::Profile::*;
        let with = |class: &str| format!("classLabel = \"{class}\"\npushBuildItem0 = \"gizmo\"\n");
        for profile in [Fo3, FleetOps4, Fo4, Native] {
            // #1787: the hooks' build yard is built on the shipyard class and pushes too.
            for class in ["shipyard", "starbase", "research", "buildyard"] {
                assert_eq!(read_in(profile, &with(class)).stats.push_build_items, vec!["gizmo".to_owned()], "{profile:?} {class}");
            }
            assert!(read_in(profile, &with("mining")).stats.push_build_items.is_empty(), "{profile:?}: other producers do not push");
        }
        for profile in [Sta1Classic, Sta2Classic] {
            assert!(read_in(profile, &with("shipyard")).stats.push_build_items.is_empty(), "{profile:?} has no such key");
        }
    }

    #[test]
    fn select_attached_yards_is_an_explicit_research_root_option() {
        use crate::Profile::*;
        for profile in [Fo3, FleetOps4, Fo4, Native, Sta1Classic, Sta2Classic] {
            for (class, setting) in [("research", ""), ("research", "0"), ("research", "true"),
                ("research", "2"), ("research", "1"), ("shipyard", "1")] {
                let unit = read_in(profile, &format!("classLabel = \"{class}\"\npodHardpoints = \"dock\"\nselectPodsTogether = {setting}\n"));
                let supports = matches!(profile, Fo3 | FleetOps4 | Fo4 | Native) && class == "research";
                assert_eq!(unit.hosts_yards(profile), supports);
                assert_eq!(unit.selects_attached_yards(profile), supports && setting == "1");
            }
        }
    }

    /// `buildItem#Provided`: research stations only, under a Fleet Operations hook (and Native);
    /// 1 grants to every owner, 2 to computer owners, other values nothing (invented names).
    #[test]
    fn provided_research_only_on_research_stations_where_a_hook_reads_it() {
        use crate::Profile::*;
        let with = |class: &str| format!("classLabel = \"{class}\"\nbuildItem0 = \"pod_a\"\nbuildItem0Provided = 2\n\
            buildItem1 = \"pod_b\"\nbuildItem1Provided = 1\nbuildItem2 = \"pod_c\"\nbuildItem2Provided = 3\n\
            buildItem3 = \"pod_d\"\nbuildItem3Provided = 0\nbuildItem4Provided = 1\n");
        let want = vec![
            crate::ProvidedResearch { item: "pod_a".into(), ai_only: true },
            crate::ProvidedResearch { item: "pod_b".into(), ai_only: false },
        ];
        for profile in [Fo3, FleetOps4, Fo4, Native] {
            assert_eq!(read_in(profile, &with("research")).stats.provided_research, want, "{profile:?}");
            assert!(read_in(profile, &with("shipyard")).stats.provided_research.is_empty(), "{profile:?}: research class only");
        }
        for profile in [Sta1Classic, Sta2Classic] {
            assert!(read_in(profile, &with("research")).stats.provided_research.is_empty(), "{profile:?} has no such key");
        }
    }

    /// `label` is read in every profile; an empty value is none (invented names).
    #[test]
    fn class_label_is_read_in_every_profile() {
        for profile in crate::Profile::ALL {
            let def = read_in(profile, "classLabel = \"craft\"\nlabel = \"HeroOne\"\n");
            assert_eq!(def.stats.label.as_deref(), Some("HeroOne"), "{profile:?}");
            assert_eq!(read_in(profile, "classLabel = \"craft\"\nlabel = \"\"\n").stats.label, None, "{profile:?}");
        }
    }

    /// Every game reads system hit points as a whole number: fractions truncate, zero or less is
    /// no system, and a craft without the key keeps the engine's minimal system; a planet has no
    /// systems and STA64's own profile keeps absent as none and keeps fractions.
    #[test]
    fn system_hit_points_truncate_and_absent_keys_leave_a_minimal_system_on_craft() {
        let text = "classLabel = \"craft\"\nenginesHitPoints = 37.9\nweaponsHitPoints = 0\nshieldGeneratorHitPoints = -4\n";
        for profile in [crate::Profile::Sta1Classic, crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            let d = unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new());
            let root = Fixed::from_int(ROOT_SYSTEM_HIT_POINTS);
            assert_eq!(d.system_hit_points, [Fixed::from_int(37), Fixed::ZERO, Fixed::ZERO, root, root], "{profile:?}");
            assert_eq!(d.shield_generator_absent, profile.is_armada2(), "{profile:?}: an authored generator with no hit points");
            assert_eq!(d.systems_absent, if profile.is_armada2() { 0b110 } else { 0 }, "{profile:?}: the weapons and generator start offline");
            let planet = unit_def_for_profile("u", &odf("classLabel = \"planet\"\n"), None, None, profile, false, &mut Vec::new());
            assert_eq!(planet.system_hit_points, [Fixed::ZERO; 5], "{profile:?}: a planet has no systems");
            assert_eq!(planet.systems_absent, 0, "{profile:?}: a planet has no systems to start offline");
            let lab = unit_def_for_profile("u", &odf("classLabel = \"research\"\nweaponsHitPoints = 0\n"), None, None, profile, false, &mut Vec::new());
            if profile.is_armada2() {
                assert_eq!(lab.system_hit_points, [root, Fixed::ZERO, root, root, root], "{profile:?}: a research station has the craft's systems");
            }
            assert_eq!(lab.systems_absent, if profile.is_armada2() { 0b10 } else { 0 }, "{profile:?}");
        }
        let native = unit_def_for_profile("u", &odf(text), None, None, crate::Profile::Native, false, &mut Vec::new());
        assert!((native.system_hit_points[0] - Fixed::from_f64(37.9)).abs() < Fixed::from_f64(0.001), "Native keeps the fraction");
        assert_eq!(native.system_hit_points[1..], [Fixed::ZERO; 4]);
    }

    /// `SYSTEM_HITPOINTS_BONUS` goes onto every present system: always in the Armada II family,
    /// in Armada I only with `USE_SYSTEM_HITPOINTS` on, never in STA64's own profile.
    #[test]
    fn the_system_hit_point_bonus_follows_each_game() {
        let text = "classLabel = \"craft\"\nenginesHitPoints = 13\nweaponsHitPoints = 0\n";
        let run = |profile, header: &str| {
            let mut d = unit_def_for_profile("u", &odf(text), None, None, profile, false, &mut Vec::new());
            let cfg = crate::Rules::from_header(header).0.cfg;
            add_system_hit_point_bonus(std::iter::once(&mut d), &cfg, profile);
            d.system_hit_points
        };
        let bonus = "int SYSTEM_HITPOINTS_BONUS = 6;\nint USE_SYSTEM_HITPOINTS = 0;\n";
        let on = "int SYSTEM_HITPOINTS_BONUS = 6;\nint USE_SYSTEM_HITPOINTS = 1;\n";
        let root = Fixed::from_int(ROOT_SYSTEM_HIT_POINTS);
        let with = |n: i32| [Fixed::from_int(13 + n), Fixed::ZERO, root + Fixed::from_int(n), root + Fixed::from_int(n), root + Fixed::from_int(n)];
        for profile in [crate::Profile::Sta2Classic, crate::Profile::Fo3, crate::Profile::FleetOps4, crate::Profile::Fo4] {
            assert_eq!(run(profile, bonus), with(6), "{profile:?}");
        }
        assert_eq!(run(crate::Profile::Sta1Classic, bonus), with(0), "Armada I: only with the switch on");
        assert_eq!(run(crate::Profile::Sta1Classic, on), with(6));
        assert_eq!(run(crate::Profile::Native, on), [Fixed::from_int(13), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
    }
}

/// Shared marker read from an inherited unit ODF by the selected A2FO module.
pub(crate) fn breeder_mother(odf: &Odf) -> bool {
    odf.str("breederMother").is_some_and(|s| matches!(s.trim().trim_matches(['\'', '"']).to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// The module attaches recipes to ordinary units as well as breeder shipyards.
pub(crate) fn resolve_breeder(def: &mut UnitDef, odf: &Odf, alias: bool) {
    let producer = odf.str("breederClass").map_or(alias, |s|
        matches!(s.trim().trim_matches(['\'', '"']).to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"));
    if alias && def.transport.transporter.is_none() { def.transport.transporter = Some(true); }
    def.breeder_mother = breeder_mother(odf);
    let reference = |key| odf.str(key).map(|s| crate::odf::stem(s.trim_matches('\'')))
        .filter(|s| !s.is_empty()).map(crate::DefRef::new);
    let (seed, result, produces) = (reference("breederSeed"), reference("breederResult"), reference("breederProduces"));
    if producer || def.breeder_mother || seed.is_some() || result.is_some() || produces.is_some() {
        let radius = |key, default| odf.str(key).and_then(|s| s.trim().trim_matches(['\'', '"']).parse::<f32>().ok())
            .filter(|r| r.is_finite() && *r > 0.0)
            .map(|r| Fixed::from_f64(f64::from(r))).unwrap_or_else(|| Fixed::from_int(default));
        def.breeder = Some(crate::def::BreederDef { producer, mother_radius: radius("breederRadius", 600),
            consume_radius: radius("breederConsumeRadius", 40), seed, result, produces });
    }
}
