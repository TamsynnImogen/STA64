//! Which launcher and ordnance make which special weapon, and what the special reads.

use super::*;

pub(super) fn fleet_special(r: &mut Reader, class: &str, profile: crate::Profile) -> Option<A2SpecialDef> {
    use crate::def::{FleetSpecial, FleetSpecialKind as Kind};
    let default = |r: &mut Reader, key, value| r.num(key).map_or_else(|| Fixed::from_f64(value), Fixed::from_f64);
    let (kind, target, duration) = match class {
        "sleeperagent" => (Kind::Sleeper { award_xp: r.flag("ownerGainsXP").unwrap_or(false) }, A2Target::Immediate,
            r.num("duration").map_or(sta_core::TICK_HZ as u64, sta_core::seconds_to_ticks)),
        "agentsaboteur" => (Kind::Sabotage { probability: default(r, "destructionProbability", 1.0),
            award_xp: r.flag("ownerGainsXP").unwrap_or(false) }, A2Target::Immediate, 0),
        "ramweapon" => (Kind::Ram { probability: default(r, "successChance", 1.0) }, A2Target::Entity, 0),
        "detectorweapon" => {
            let mut color = r.odf.list("MarkColor").into_iter().map(|value| value.parse::<f64>().ok()
                .filter(|value| value.is_finite()).map_or(Fixed::ONE, |value| Fixed::from_f64(value.clamp(0.0, 1.0))));
            let color = std::array::from_fn(|_| color.next().unwrap_or(Fixed::ONE));
            (Kind::Detector { radius: default(r, "MarkRadius", 20.0), shrink: default(r, "MarkShrink", 0.05), color },
                A2Target::Immediate, r.num("MarkTime").map_or(5 * sta_core::TICK_HZ as u64, sta_core::seconds_to_ticks))
        }
        "repairweapon" => (Kind::Repair, A2Target::Immediate, r.ticks("standbyTime")),
        "cloakingdevicecontrol" => {
            let mut control = fleet_cloak(r);
            // The 3.x hook's control never reads `initialCloak`; Evolution's and Roots' do (read
            // from the hook DLLs, static).
            control.initial &= profile != crate::Profile::Fo3;
            (Kind::CloakControl(control), A2Target::Immediate, 0)
        }
        _ => return None,
    };
    // These two hook classes have no resource or crew use-cost readers
    // (static, #1786). Special energy remains a separate weapon rule.
    let (cost, crew_cost) = match kind {
        Kind::Ram { .. } | Kind::CloakControl(_) => {
            ([Fixed::ZERO; crate::resources::SLOTS], Fixed::ZERO)
        }
        _ => (
            crate::resources::KEYS.map(|key| r.fixed(&format!("{key}Cost"))),
            r.fixed("crewCost"),
        ),
    };
    Some(A2SpecialDef {
        target,
        effect: A2Effect::FleetOps(FleetSpecial {
            kind,
            cost,
            crew_cost,
        }),
        duration,
        flight: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    })
}

pub(super) fn fleet_cloak(r: &mut Reader) -> crate::def::FleetCloak {
    crate::def::FleetCloak { initial: r.flag("initialCloak").unwrap_or(false), phase: r.flag("phaseCloak").unwrap_or(false),
        disable_shields: r.flag("disableShield").unwrap_or(true), shield_delay: r.ticks("decloakShieldDelay"),
        disable_weapons: r.flag("disableWeapons").unwrap_or(true), drain: r.fixed("energyDrainRate") }
}

/// An area launcher's `hitCondition`. A negative one names no value: the area cannon keeps it as one no table knows,
/// for the area missile it stands for 0.
pub(super) fn hit_condition(l: &mut Reader, own: &str) -> u32 {
    match l.num("hitCondition") {
        Some(n) if n < 0.0 => if own == "areacannon" { u32::MAX } else { 0 },
        n => n.map_or(0, |n| n.min(u32::MAX as f64) as u32),
    }
}

/// The area cannon and area missile launcher classes: the only classes that read `maxTargets` and
/// `hitCondition`, in every game (read from the executables, static; the hooks add no reader).
pub(super) fn is_area_launcher(class: &str) -> bool {
    matches!(class, "areacannon" | "areamissile")
}

/// Rule: an area launcher with no `maxTargets` hits at most this many targets a shot; both area
/// classes start with it in every game (read from the executables, static).
pub(super) const AREA_LAUNCHER_TARGETS: u32 = 20;

/// Rule: a tractor beam's tow distance when its ordnance has no `targetRange`; the tractor class starts
/// with it in every game (read from the executables, static).
const TRACTOR_TOW_DISTANCE: f64 = 60.0;

/// `radius` of an Armada II family self-destruct whose ODF has none (read from the executable, static).
pub(super) const SELF_DESTRUCT_RADIUS: f64 = 200.0;
/// `timer` of the same, in seconds (read from the executable, static). Armada I's two are not read: STA64 takes zero.
pub(super) const SELF_DESTRUCT_SECONDS: f64 = 5.0;

/// `maxHits` of a chain pulsar whose ODF has none, in every game (read from the executables, static).
pub(super) const CHAIN_PULSAR_HITS: u32 = 6;

/// A regeneration weapon's `regenModifier`: hull and shield points a second.
pub(super) fn regeneration_rate(r: &mut Reader) -> Fixed {
    Fixed::from_f64(r.num("regenModifier").unwrap_or(10.0).max(0.0))
}

/// The `multiReqClass#` rows of a multi-ship weapon, read until the first number without a class, ten at most.
/// `multiReqMin#` is 0 when absent and `multiReqMax#` the minimum (Armada II family; read from the executable, static).
pub(crate) fn multi_ship_rows(odf: &Odf) -> Vec<crate::def::MultiShipRow> {
    let count = |key: String| odf.i64(&key).map(|n| usize::try_from(n.clamp(0, 32)).unwrap_or(0));
    (0..10).map_while(|n| {
        let class = stem(odf.str(&format!("multiReqClass{n}")).filter(|class| !class.trim().is_empty())?);
        let min = count(format!("multiReqMin{n}")).unwrap_or(0);
        let max = count(format!("multiReqMax{n}")).unwrap_or(min).max(min);
        Some(crate::def::MultiShipRow { class, min, max })
    }).collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn a2_special(
    launch: &Odf, ordnance: Option<&Odf>, own: &str, ord_class: Option<&str>, a1: bool, profile: crate::Profile, file: &str,
    warnings: &mut Vec<Warning>,
) -> Option<A2SpecialDef> {
    let armada2 = profile.is_armada2();
    let mut l = Reader { odf: launch, file, warnings };
    if l.flag("special") != Some(true) {
        return None;
    }
    let mut duration = 0;
    let effect = match (own, ord_class) {
        ("wormholegen", _) if launch.str("wormholeID").is_some() => A2Effect::TranswarpGate,
        ("transwarpconduit", Some("transwarpdrive")) => A2Effect::TranswarpDrive { initial: Fixed::ZERO },
        ("separatingweapon", _) if !a1 => A2Effect::GalaxySeparate,
        // The defaults are the class's own (read from the executable, static).
        ("fusingweapon", _) if !a1 && launch.str("fusedClass").is_some()
            && multi_ship_rows(launch).iter().any(|row| row.min > 0) =>
        {
            let mut number = |key, default: f64| l.num(key).unwrap_or(default).clamp(0.0, 1_000_000.0);
            A2Effect::Fuse {
                initial: Fixed::from_f64(number("initialDistance", 1.0)),
                final_distance: Fixed::from_f64(number("finalDistance", 0.0)),
                gather: sta_core::seconds_to_ticks(number("disbandTime", 45.0)),
                metal: Fixed::from_f64(number("fusingMetalCost", 0.0)),
                saucer: l.flag("saucerFormation") == Some(true),
            }
        }
        ("hologen_weapon", Some("hologenerator")) if !a1 => A2Effect::HoloGenerator,
        ("toggleweapon", Some("tractor_bm")) => A2Effect::TractorBeam(Fixed::ZERO),
        ("selfdestruct", _) => {
            let absent = if a1 { 0.0 } else { SELF_DESTRUCT_RADIUS };
            A2Effect::SelfDestruct(Fixed::from_f64(l.num("radius").unwrap_or(absent).max(0.0)))
        }
        ("regeneration", _) => A2Effect::Regeneration(regeneration_rate(&mut l)),
        (_, Some("klingoncommandoteam")) => A2Effect::Commando(Fixed::ZERO),
        (_, Some("plasmacannon")) => A2Effect::Plasma,
        ("cannon", Some("phaser")) if l.flag("needTarget") == Some(true) => A2Effect::Damage,
        ("toggleweapon", Some("holding_bm")) => A2Effect::HoldingBeam { delay: 0, interval: 0, party: Fixed::ZERO },
        ("toggleweapon", Some("borgbore")) => A2Effect::AutoAssimilator { rate: Fixed::ZERO, attack_range: Fixed::ZERO },
        ("toggleweapon", Some("esconverter")) => A2Effect::ShieldProjector(Fixed::ZERO),
        ("toggleweapon", Some("shieldinv")) => A2Effect::ShieldInversion(Fixed::ZERO),
        (_, Some("deathchant")) => {
            let o = ordnance?;
            let mut o = Reader { odf: o, file, warnings: l.warnings };
            let [fire, repair, damage, speed] = super::ordnance_effect::chant_factors(&mut o);
            // `SpeedModifier` has no effect in Armada I (read from the executable, static).
            A2Effect::DeathChant { fire, repair, damage, speed: if a1 { Fixed::ONE } else { speed } }
        }
        (_, Some("myotron")) => A2Effect::Myotron,
        (_, Some("posijammer")) => A2Effect::SensorJammer,
        // The containment breach is an ordnance class: on its first update with a target it disables that
        // target's life support for `specialValue` seconds, whatever launched it, in the Armada II family as in
        // Armada I (read from the executables, static; Roots and the hooks unchanged). Armada I keeps its area
        // cannon launch.
        ("areacannon", Some("containbreach")) if a1 => A2Effect::ContainmentBreach,
        (_, Some("containbreach")) if !a1 => A2Effect::ContainmentBreach,
        (_, Some("polerontorpedo")) => A2Effect::Polaron,
        (_, Some("fedshieldemitter")) if !a1 => A2Effect::RestoreShields(Fixed::from_int(100)),
        (_, Some("borgenergyemitter")) if !a1 => A2Effect::RestoreEnergy(Fixed::ZERO),
        (_, Some("remodulation")) => A2Effect::Remodulate,
        (_, Some("psychonicblast")) => A2Effect::PsychonicBlast(Fixed::ZERO),
        (_, Some("micro")) => A2Effect::MicroDrain { system: 0, per_second: Fixed::ZERO },
        _ => {
            let (stock, ticks) = crate::stock_special::parse(&mut l, ordnance, own, ord_class, a1, profile)?;
            duration = ticks;
            A2Effect::Stock(stock)
        }
    };
    let target = if l.flag("targetLocation") == Some(true) {
        A2Target::Point
    } else if l.flag("needTarget") == Some(true) {
        A2Target::Entity
    } else {
        A2Target::Immediate
    };
    // Only the area launchers read `maxTargets` (absent: their built-in cap) and `hitCondition`; every other
    // launcher takes all it finds and filters no relation (read from the executables, static).
    let area = is_area_launcher(own);
    let max_targets = if area {
        l.num("maxTargets").map_or(AREA_LAUNCHER_TARGETS, |n| n.clamp(0.0, i32::MAX as f64) as u32)
    } else {
        u32::MAX
    };
    let hit_condition = if area {
        hit_condition(&mut l, own)
    } else {
        0
    };
    // The containment breach and the hologram emitter act on their first update with a target, not when they reach
    // it (read from the executables, static), so they never fly as projectiles.
    let at_once = matches!(effect, A2Effect::ContainmentBreach | A2Effect::Stock(crate::stock_special::StockSpecial::HoloEmitter));
    let projectile = matches!(own, "launcher" | "areamissile") && !at_once || matches!(effect,
        A2Effect::Stock(crate::stock_special::StockSpecial::GravityMine { .. }
            | crate::stock_special::StockSpecial::ComputerOverride
            | crate::stock_special::StockSpecial::Nanites { .. }));
    let mut data = A2SpecialDef { target, effect, duration, flight: 0, max_targets, hit_condition, projectile };
    if matches!(effect, A2Effect::SelfDestruct(_)) {
        let absent = if a1 { 0.0 } else { SELF_DESTRUCT_SECONDS };
        data.duration = sta_core::seconds_to_ticks(l.num("timer").unwrap_or(absent).max(0.0));
    }
    if let Some(ord) = ordnance {
        let mut o = Reader { odf: ord, file, warnings };
        data.flight = o.ticks("lifeSpan");
        match effect {
            A2Effect::Myotron | A2Effect::SensorJammer | A2Effect::ContainmentBreach | A2Effect::Polaron | A2Effect::Remodulate |
            A2Effect::DeathChant { .. } => {
                data.duration = o.ticks("specialValue");
            }
            A2Effect::RestoreEnergy(_) => data.effect = A2Effect::RestoreEnergy(o.fixed("specialValue")),
            A2Effect::PsychonicBlast(_) => data.effect = A2Effect::PsychonicBlast(
                o.fixed("percentage").max(Fixed::ZERO).min(Fixed::ONE),
            ),
            A2Effect::Commando(_) => {
                data.effect = A2Effect::Commando(o.fixed("partySize").max(Fixed::ZERO));
                // The team boards `timeDelay` seconds after the hit (Armada I and II alike, read from
                // the executable, static); absent, it boards at once (default not read).
                data.duration = o.ticks("timeDelay");
            }
            A2Effect::Plasma if !a1 => {
                // The ordnance initializer adds disableTime to the caster's
                // weapon timer. disableWeapon is the one-based weapon slot.
                // The Armada I executable reads neither key, so its plasma
                // cannon only does ordnance damage. Read from the
                // executables, static.
                let mount = ord.i64("disableWeapon").and_then(|n| u32::try_from(n).ok())
                    .and_then(|n| n.checked_sub(1));
                let delay = o.ticks("disableTime");
                if let Some(mount) = mount.filter(|_| delay > 0) {
                    data.effect = A2Effect::PlasmaOverload { mount, delay };
                }
            }
            // The drive class reads `initialDistance` with a literal default (the caster stays put), not the parent's (Armada II family,
            // read from the executables, static; the Fleet Operations hooks leave the reader alone). Armada I (not yet
            // applied) and Native keep the stop.
            A2Effect::TranswarpDrive { .. } if armada2 => {
                // Taken as read: a negative distance puts the point behind the caster.
                let initial = o.num("initialDistance").filter(|v| v.is_finite()).unwrap_or(0.0);
                data.effect = A2Effect::TranswarpDrive { initial: Fixed::from_f64(initial) };
            }
            A2Effect::HoldingBeam { .. } => {
                data.effect = A2Effect::HoldingBeam {
                    delay: o.ticks("boardingDelay"), interval: o.ticks("boardingInterval").max(1),
                    party: o.fixed("boardingSize").max(Fixed::ZERO),
                };
            }
            A2Effect::AutoAssimilator { .. } => {
                data.effect = A2Effect::AutoAssimilator {
                    rate: o.fixed("specialValue").max(Fixed::ZERO),
                    attack_range: o.fixed("attackRange"),
                };
            }
            A2Effect::ShieldProjector(_) => data.effect = A2Effect::ShieldProjector(o.fixed("specialValue").max(Fixed::ZERO)),
            A2Effect::ShieldInversion(_) => {
                let rate = o.num("drainRate").unwrap_or(SHIELD_INVERSION_DRAIN_DEFAULT).max(0.0);
                data.effect = A2Effect::ShieldInversion(Fixed::from_f64(rate));
            }
            A2Effect::MicroDrain { .. } => {
                // Armada I passes special energy as the system and reads its
                // own duration and total. Armada II chooses the system in ODF.
                // Read from data and the executables, static.
                let (time_key, total_key) = if a1 {
                    ("specialEnergyDelay", "specialEnergyDrainRate")
                } else {
                    ("DrainTime", "DrainRate")
                };
                let seconds = o.num(time_key).filter(|s| *s > 0.0).unwrap_or(0.0);
                data.duration = sta_core::seconds_to_ticks(seconds);
                let total = o.num(total_key).unwrap_or(0.0).max(0.0);
                // Armada II family: 0 hurts the hull, 1 drains special energy, and any other value
                // takes the parent class's choice, special energy (read from the executable, static).
                let system = if a1 { 9 } else {
                    match o.num("affectedSystem").map(f64::trunc) {
                        None | Some(0.0) => 0,
                        Some(_) => 1,
                    }
                };
                data.effect = A2Effect::MicroDrain {
                    system,
                    // TimedDrain divides the authored total by its duration.
                    per_second: Fixed::from_f64(if seconds > 0.0 { total / seconds } else { 0.0 }),
                };
                // The Armada II family's ordnance class defaults `lifeSpan` to a time no match reaches: a micro drain
                // without the key flies until it hits (read from the executable, static; the Fleet Operations engines
                // and hooks leave it alone). A `lifeSpan` of no tick expires it at its first update (the sim).
                if armada2 && o.odf.raw("lifeSpan").is_none() {
                    data.flight = sta_core::Tick::MAX;
                }
            }
            // Absent, `targetRange` takes the tractor class's built-in tow distance (read from the executables,
            // static; dormant: every shipped tractor sets it).
            A2Effect::TractorBeam(_) => data.effect = A2Effect::TractorBeam(
                Fixed::from_f64(o.num("targetRange").unwrap_or(TRACTOR_TOW_DISTANCE).max(1.0))),
            A2Effect::SelfDestruct(_) | A2Effect::RestoreShields(_) | A2Effect::Regeneration(_)
            | A2Effect::Plasma | A2Effect::PlasmaOverload { .. } | A2Effect::Damage
            | A2Effect::TranswarpGate | A2Effect::TranswarpDrive { .. } | A2Effect::GalaxySeparate | A2Effect::Fuse { .. }
            | A2Effect::HoloGenerator | A2Effect::Stock(_) | A2Effect::FleetOps(_) => {}
        }
    }
    if matches!(effect, A2Effect::Stock(crate::stock_special::StockSpecial::Beam { .. })) {
        data.flight = data.duration.max(1);
    }
    Some(data)
}

/// The ten A1 Federation special forms, including campaign launch aliases.
/// Key locations are read from the A1 ODF data; zero means a key is absent.
pub(super) fn a1_special(launch: &Odf, ordnance: Option<&Odf>, own: &str, ord_class: Option<&str>, file: &str, warnings: &mut Vec<Warning>) -> Option<A1SpecialDef> {
    fn ticks(r: &mut Reader<'_>, key: &str) -> u32 {
        r.ticks(key).min(u32::MAX as u64) as u32
    }
    let kind = match (own, ord_class) {
        (_, Some("antimine")) => A1SpecialKind::Mines,
        (_, Some("chainpulsar")) => A1SpecialKind::ChainPulsar,
        (_, Some("warpcoreoverload")) => A1SpecialKind::EngineOverload,
        ("reflectweapon", _) => A1SpecialKind::Reflector,
        ("detectcloak", _) => A1SpecialKind::DetectCloak,
        (_, Some("manheimeffect")) => A1SpecialKind::Gemini,
        (_, Some("shieldh")) => A1SpecialKind::ShieldDisruptor,
        (_, Some("fedrepairteam")) => A1SpecialKind::EngineeringTeam,
        ("pointdefenselaser", _) => A1SpecialKind::PointDefense,
        (_, Some("temporal")) => A1SpecialKind::Stasis,
        _ => return None,
    };
    let mut s = A1SpecialDef::new(kind);
    let mut l = Reader { odf: launch, file, warnings };
    // Only the area cannon and area missile classes read `maxTargets` (with their built-in cap when absent)
    // and `hitCondition` (read from the executable, static); any other launcher takes every target it finds.
    if is_area_launcher(own) {
        s.limit = l.num("maxTargets").filter(|n| *n >= 0.0).map_or(AREA_LAUNCHER_TARGETS, |n| n.min(u32::MAX as f64) as u32);
        s.hit_condition = hit_condition(&mut l, own);
    } else {
        s.limit = u32::MAX;
    }
    s.reflect_missile = l.flag("reflectMissile").unwrap_or(false);
    s.reflect_beam = l.flag("reflectBeam").unwrap_or(false);
    s.detect_class = l.num("detectClass").filter(|n| *n >= 0.0).map_or(0, |n| n.min(u32::MAX as f64) as u32);
    // `detectTimer` has no effect in any game: the engines copy and save it but never read it
    // (read from the executable, static); the detector is passive.
    if let Some(ord) = ordnance {
        let mut o = Reader { odf: ord, file, warnings };
        s.flight_ticks = ticks(&mut o, "lifeSpan");
        match kind {
            A1SpecialKind::Mines => s.radius = o.fixed("detectRadius"),
            A1SpecialKind::ChainPulsar => {
                s.radius = o.fixed("chainRadius");
                s.limit = o.num("maxHits").map_or(CHAIN_PULSAR_HITS, |n| n.clamp(0.0, f64::from(u32::MAX)) as u32);
                s.bonus_damage = o.fixed("chainDamageModifier");
            }
            A1SpecialKind::EngineOverload | A1SpecialKind::ShieldDisruptor => s.duration_ticks = ticks(&mut o, "specialValue"),
            A1SpecialKind::Gemini => s.duration_ticks = ticks(&mut o, "effectTimer"),
            A1SpecialKind::EngineeringTeam => {
                s.shields_returned = o.num("shieldsReturned").map_or(Fixed::from_f64(SHIELDS_RETURNED_DEFAULT), Fixed::from_f64);
            }
            A1SpecialKind::Stasis => { s.duration_ticks = ticks(&mut o, "lifeSpan"); s.radius = o.fixed("Radius"); }
            A1SpecialKind::Reflector | A1SpecialKind::DetectCloak | A1SpecialKind::PointDefense => {}
        }
    }
    Some(s)
}

/// `shieldsReturned` when the repair team's ordnance does not set it: every game's class
/// constructor stores one half (read from the executables, static).
const SHIELDS_RETURNED_DEFAULT: f64 = 0.5;
