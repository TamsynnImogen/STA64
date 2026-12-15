//! The shockwave ring a special weapon builds (#1989): which shockwave ODF, at what radius, where and
//! when. Presentation only: the rings carry no sim state here (the effects of the specials are the
//! simulation's own rules).
//!
//! Per class (read from the executables, static; Armada II, and the engine every Fleet Operations build
//! runs; Armada I where it is named):
//!
//! - **Area-effect cannon** (`areacannon`, Armada I and the Armada II family): when it fires and
//!   `waveEffect` is not zero, it builds the shockwave `waveName` at its owner with the radius
//!   `waveRange`, which falls back to the weapon's `range`. Armada I reads `waveEffect` and `waveName`
//!   but no `waveRange`: STA64 takes the weapon's range there (INTERIM: Armada I's radius argument is
//!   not traced).
//! - **Ranged object affector** (`rangedobjectaffector`, the Armada II family; Armada I has no such
//!   class): while it is switched on it builds the shockwave `wave_Effect` at its owner with the
//!   weapon's range as radius, at once when switched on and then every `timeBetween` seconds.
//! - **Nebula flux** (ordnance `nebulaflux`, the Armada II family): where it hits it builds the
//!   shockwave `wave_name` (else the engine's default name) with its damage radius `damage_range`.
//! - **Repulsion wave** (ordnance `repulsionwave`, every game): when fired it builds the fixed-name wave
//!   explosion [`crate::stock_special::REPULSION_WAVE_EXPLOSION`] at the launch point, turned to the
//!   fire direction, with the radius `explosionRadius` (default 1000). That explosion is a shockwave
//!   arc ([`crate::ShockwaveDef::arc`]).

use sta_core::{Fixed, Tick};

use crate::odf::Reader;

/// The engine's default for the nebula flux's `wave_name`: a lookup name the original engine selects
/// the wave explosion by, which the player's install defines (read from the executable, static).
const NEBULA_FLUX_WAVE_DEFAULT: &str = "wFluxWav";

/// `explosionRadius` of a repulsion wave when absent (read from the executables, static).
const REPULSION_WAVE_RADIUS_DEFAULT: f64 = 1000.0;

/// `timeBetween` of a ranged object affector when absent, seconds (read from the executable, static).
const AFFECTOR_WAVE_SECONDS_DEFAULT: f64 = 0.5;

/// When and where a special weapon builds its wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveWhen {
    /// When it fires, at the shooter.
    Fire,
    /// When it fires, at the shooter, turned toward its aim (the repulsion wave).
    FireToward,
    /// Where its shot lands, when it lands.
    Impact,
    /// While it is switched on, at the shooter: at once, then every this many ticks.
    Pulse(Tick),
}

/// The shockwave ring a special weapon builds.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecialWave {
    /// The shockwave ODF's name, as the weapon names it.
    pub wave: String,
    /// The radius the wave is built with: the ring ends where its outer edge passes this times the
    /// wave's `radiusFactor`.
    pub radius: Fixed,
    pub when: WaveWhen,
}

/// The wave of a weapon of own class `own` whose ordnance has class `ord_class`, or none. `range` is the
/// weapon's range; `a1`: the Armada I engine reads the keys.
pub(crate) fn special_wave(
    launcher: &mut Reader<'_>,
    mut ordnance: Option<&mut Reader<'_>>,
    own: &str,
    ord_class: Option<&str>,
    range: Fixed,
    a1: bool,
) -> Option<SpecialWave> {
    let nonneg = |v: f64| Fixed::from_f64(v.max(0.0));
    match (own, ord_class) {
        ("areacannon", _) => {
            if launcher.odf.i64("waveEffect").unwrap_or(0) == 0 {
                return None;
            }
            let radius = if a1 { range } else { launcher.num("waveRange").map_or(range, nonneg) };
            Some(SpecialWave { wave: launcher.text("waveName")?, radius, when: WaveWhen::Fire })
        }
        ("rangedobjectaffector", _) if !a1 => {
            let every = launcher.num("timeBetween").unwrap_or(AFFECTOR_WAVE_SECONDS_DEFAULT).max(0.0);
            Some(SpecialWave {
                wave: launcher.text("wave_Effect")?,
                radius: range,
                when: WaveWhen::Pulse(sta_core::seconds_to_ticks(every).max(1)),
            })
        }
        (_, Some("nebulaflux")) if !a1 => {
            let ord = ordnance?;
            Some(SpecialWave {
                wave: ord.text("wave_name").unwrap_or_else(|| NEBULA_FLUX_WAVE_DEFAULT.to_owned()),
                radius: ord.fixed("damage_range"),
                when: WaveWhen::Impact,
            })
        }
        (_, Some("repulsionwave")) => {
            if let Some(o) = ordnance.as_deref_mut() {
                warn_repulsion_divisors(o);
            }
            let radius = ordnance.and_then(|o| o.num("explosionRadius")).unwrap_or(REPULSION_WAVE_RADIUS_DEFAULT);
            Some(SpecialWave {
                wave: crate::stock_special::REPULSION_WAVE_EXPLOSION.to_owned(),
                radius: nonneg(radius),
                when: WaveWhen::FireToward,
            })
        }
        _ => None,
    }
}

/// #883: a repulsion wave's ordnance class divides its `waveLength` by `segments` (absent
/// counts as zero) and its `waveArc` by `rays` minus one, as whole numbers, when a craft carrying
/// it is built (read from the executables, static, every game). Without `segments`, or with
/// `rays = 1`, the original games stop there (measured on stock Armada II); STA64 does not
/// divide and plays on, so the loader warns.
/// The weapon loader gives each warning once per ordnance file, however many launchers share it.
fn warn_repulsion_divisors(o: &mut Reader<'_>) {
    let whole = |o: &Reader<'_>, key: &str| o.odf.raw(key).map(|_| o.odf.i64(key).unwrap_or(0));
    let (segments, rays) = (whole(o, "segments"), whole(o, "rays"));
    let mut warn = |message: &str| o.warnings.push(crate::Warning::new(o.file, message));
    if segments.unwrap_or(0) == 0 {
        warn("segments is absent or zero: the original games divide by it and stop when a craft carrying this repulsion wave is built; STA64 plays on");
    }
    if rays == Some(1) {
        warn("rays = 1: the original games divide by rays minus one and stop when a craft carrying this repulsion wave is built; STA64 plays on");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> sta_odf::Odf {
        sta_odf::resolve("x", &mut |_| Some(text.into())).unwrap()
    }

    fn wave(launch: &str, ord: Option<&str>, own: &str, ord_class: Option<&str>, a1: bool) -> Option<SpecialWave> {
        let mut warnings = Vec::new();
        let mut ord_warnings = Vec::new();
        let (l, o) = (odf(launch), ord.map(odf));
        let mut launcher = Reader { odf: &l, file: "w.odf", warnings: &mut warnings };
        let mut ordnance = o.as_ref().map(|o| Reader { odf: o, file: "o.odf", warnings: &mut ord_warnings });
        special_wave(&mut launcher, ordnance.as_mut(), own, ord_class, Fixed::from_int(700), a1)
    }

    /// #883: a repulsion wave without `segments`, or with `rays = 1`, warns at load (the
    /// originals stop when its carrier is built); a complete one does not, and each still builds
    /// its wave.
    #[test]
    fn a_repulsion_wave_the_originals_cannot_build_warns() {
        let warned = |ord: &str| {
            let mut warnings = Vec::new();
            let mut ord_warnings = Vec::new();
            let (l, o) = (odf(""), odf(ord));
            let mut launcher = Reader { odf: &l, file: "w.odf", warnings: &mut warnings };
            let mut ordnance = Reader { odf: &o, file: "o.odf", warnings: &mut ord_warnings };
            let wave = special_wave(&mut launcher, Some(&mut ordnance), "launcher", Some("repulsionwave"), Fixed::from_int(700), false);
            assert!(wave.is_some(), "{ord}");
            ord_warnings.iter().map(|w| w.message.split(':').next().unwrap_or("").to_owned()).collect::<Vec<_>>()
        };
        assert!(warned("segments = 6\nrays = 5\n").is_empty());
        assert!(warned("segments = 6\n").is_empty(), "rays absent: the engine's own default");
        assert_eq!(warned("rays = 5\n"), ["segments is absent or zero"]);
        assert_eq!(warned("segments = 0\nrays = 5\n"), ["segments is absent or zero"]);
        assert_eq!(warned("segments = 6\nrays = 1\n"), ["rays = 1"]);
    }

    #[test]
    fn an_area_cannon_builds_its_wave_only_with_wave_effect_and_at_wave_range_else_range() {
        let on = "waveEffect = 1\nwaveName = \"ringy\"\n";
        assert_eq!(wave("waveName = \"ringy\"\n", None, "areacannon", None, false), None);
        assert_eq!(wave("waveEffect = 0\nwaveName = \"ringy\"\n", None, "areacannon", None, false), None);
        let fallback = wave(on, None, "areacannon", None, false).unwrap();
        assert_eq!((fallback.wave.as_str(), fallback.radius, fallback.when), ("ringy", Fixed::from_int(700), WaveWhen::Fire));
        let own = wave(&format!("{on}waveRange = 1200.0f\n"), None, "areacannon", None, false).unwrap();
        assert_eq!(own.radius, Fixed::from_int(1200));
        // Armada I reads no waveRange: the range stands.
        assert_eq!(wave(&format!("{on}waveRange = 1200\n"), None, "areacannon", None, true).unwrap().radius, Fixed::from_int(700));
    }

    #[test]
    fn an_affector_pulses_its_wave_every_time_between_at_its_range_and_not_in_armada_one() {
        let w = wave("wave_Effect = \"pulse\"\ntimeBetween = 2\n", None, "rangedobjectaffector", None, false).unwrap();
        assert_eq!((w.wave.as_str(), w.radius, w.when), ("pulse", Fixed::from_int(700), WaveWhen::Pulse(sta_core::seconds_to_ticks(2.0))));
        let default = wave("wave_Effect = \"pulse\"\n", None, "rangedobjectaffector", None, false).unwrap();
        assert_eq!(default.when, WaveWhen::Pulse(sta_core::seconds_to_ticks(AFFECTOR_WAVE_SECONDS_DEFAULT)));
        assert_eq!(wave("wave_Effect = \"pulse\"\n", None, "rangedobjectaffector", None, true), None);
        assert_eq!(wave("timeBetween = 2\n", None, "rangedobjectaffector", None, false), None);
    }

    #[test]
    fn a_nebula_flux_builds_its_wave_where_it_lands_at_its_damage_range() {
        let w = wave("", Some("damage_range = 300\nwave_name = \"fluxy\"\n"), "targneb", Some("nebulaflux"), false).unwrap();
        assert_eq!((w.wave.as_str(), w.radius, w.when), ("fluxy", Fixed::from_int(300), WaveWhen::Impact));
        assert_eq!(wave("", Some("damage_range = 300\n"), "targneb", Some("nebulaflux"), false).unwrap().wave, NEBULA_FLUX_WAVE_DEFAULT);
        assert_eq!(wave("", Some("wave_name = \"fluxy\"\n"), "targneb", Some("nebulaflux"), true), None);
    }

    #[test]
    fn a_repulsion_wave_builds_the_fixed_name_wave_at_explosion_radius() {
        let w = wave("", Some("explosionRadius = 450\n"), "cannon", Some("repulsionwave"), true).unwrap();
        assert_eq!((w.wave.as_str(), w.radius, w.when), (crate::stock_special::REPULSION_WAVE_EXPLOSION, Fixed::from_int(450), WaveWhen::FireToward));
        let default = wave("", Some("repulsionForce = 3\n"), "cannon", Some("repulsionwave"), false).unwrap();
        assert_eq!(default.radius, Fixed::from_int(1000));
    }
}
