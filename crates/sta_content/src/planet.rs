//! Immutable planet rule families resolved by the profile-aware ODF loader.
//!
//! Role metadata does not itself grant mining, ownership, production or
//! colonization capabilities. Producer crew gain is a separate resolved input
//! for a derived capacity, not a crew stock or population count.

use sta_core::Fixed;
use sta_odf::Odf;

use crate::{Profile, Warning};

/// A planet's rule family, independent of actor kind and occupied-colony state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlanetRole {
    /// A background object, rather than a producer-backed colony planet.
    Background,
    /// The native producer-backed planet family. This does not imply that a
    /// colony exists, colonization is permitted, or production is active.
    Producer,
}

const ROLE_KEY: &str = "STA64_planetRole";

fn default_role(profile: Profile, class: &str) -> Option<PlanetRole> {
    match class {
        "planet_obj" if profile == Profile::Sta1Classic || profile.is_armada2() => Some(PlanetRole::Background),
        "planet" if profile.is_armada2() => Some(PlanetRole::Producer),
        _ => None,
    }
}

/// Resolve already layered ODF data once; programmatic definitions stay explicit.
pub(crate) fn resolve(file: &str, odf: &Odf, profile: Profile, warnings: &mut Vec<Warning>) -> Option<PlanetRole> {
    let class = odf.class_label().unwrap_or("").trim().to_ascii_lowercase();
    let fallback = default_role(profile, &class);
    let Some(raw) = odf.raw(ROLE_KEY) else { return fallback };
    if !matches!(class.as_str(), "planet_obj" | "planet") {
        warnings.push(Warning::new(
            file,
            format!("{ROLE_KEY} is unsupported for class {class:?}; ignored"),
        ));
        return None;
    }
    match odf.str(ROLE_KEY).unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "none" => None,
        "background" => Some(PlanetRole::Background),
        "producer" => Some(PlanetRole::Producer),
        _ => {
            warnings.push(Warning::new(
                file,
                format!("{ROLE_KEY} = {raw} is not none, background or producer; using profile/class default"),
            ));
            fallback
        }
    }
}

/// Resolve the effective producer contribution after the role is known.
/// Other roles do not read or diagnose an unused `maxCrewGain` key.
pub(crate) fn resolve_crew_gain(
    file: &str,
    odf: &Odf,
    profile: Profile,
    role: Option<PlanetRole>,
    warnings: &mut Vec<Warning>,
) -> i32 {
    if role != Some(PlanetRole::Producer) {
        return 0;
    }
    let fallback = if profile.is_armada2() { 10_000 } else { 0 };
    // Armada I has no such key (read from the executable, static).
    if profile == Profile::Sta1Classic {
        return fallback;
    }
    let Some(raw) = odf.str("maxCrewGain") else { return fallback };
    match raw.trim().parse::<i32>() {
        Ok(value) => value,
        Err(_) => {
            warnings.push(Warning::new(
                file,
                format!("maxCrewGain = {raw} is not a signed 32-bit decimal integer; using profile default {fallback}"),
            ));
            fallback
        }
    }
}

/// Typed `crewModifier` of a Background planet. An authored value (including
/// zero) always wins. Only the Armada I profile has a measured absent-key
/// value, 1.2 (read from the executable, static); for other profiles an
/// absent key stays `None` (not measured), so a consumer cannot mistake it
/// for an authored multiplier. Other roles neither read nor diagnose the key.
pub(crate) fn resolve_crew_modifier(
    file: &str,
    odf: &Odf,
    profile: Profile,
    role: Option<PlanetRole>,
    warnings: &mut Vec<Warning>,
) -> Option<Fixed> {
    if role != Some(PlanetRole::Background) {
        return None;
    }
    let fallback = (profile == Profile::Sta1Classic).then(|| Fixed::from_f64(1.2));
    read_fixed(file, odf, "crewModifier", warnings).or(fallback)
}

/// Typed `civilianPopulationModifier` of a Producer planet; absent is 1 on
/// the Armada II family and zero elsewhere (an explicit Native or Armada I
/// opt-in has no measured native value). Authored zero stays zero.
pub(crate) fn resolve_civilian_population_modifier(
    file: &str,
    odf: &Odf,
    profile: Profile,
    role: Option<PlanetRole>,
    warnings: &mut Vec<Warning>,
) -> Fixed {
    if role != Some(PlanetRole::Producer) {
        return Fixed::ZERO;
    }
    let fallback = if profile.is_armada2() { Fixed::ONE } else { Fixed::ZERO };
    read_fixed(file, odf, "civilianPopulationModifier", warnings).unwrap_or(fallback)
}

/// Typed `isColonizable` of a Producer planet: absent is true on the Armada
/// II family and false elsewhere. An explicit or inherited 0 stays false.
/// Strict flag spelling (`0`/`1`/`true`/`false`/`yes`/`no`); anything else
/// warns and uses the profile fallback.
pub(crate) fn resolve_colonizable(
    file: &str,
    odf: &Odf,
    profile: Profile,
    role: Option<PlanetRole>,
    warnings: &mut Vec<Warning>,
) -> bool {
    if role != Some(PlanetRole::Producer) {
        return false;
    }
    let fallback = profile.is_armada2();
    let Some(raw) = odf.raw("isColonizable") else { return fallback };
    odf.bool("isColonizable").unwrap_or_else(|| {
        warnings.push(Warning::new(
            file,
            format!("isColonizable = {raw} is not a flag; using profile default {fallback}"),
        ));
        fallback
    })
}

/// `maxPopulation` of a Producer planet (SIM-30): the word unpopulated, sparse,
/// light, medium or heavy (case-insensitive) as a level 0..4; absent is
/// unpopulated and an unknown word warns and reads as unpopulated (the
/// executable's own default; read from the executable, static). Other roles
/// neither read nor diagnose the key.
pub(crate) fn resolve_max_population(file: &str, odf: &Odf, role: Option<PlanetRole>, warnings: &mut Vec<Warning>) -> u8 {
    if role != Some(PlanetRole::Producer) {
        return 0;
    }
    let Some(raw) = odf.raw("maxPopulation") else { return 0 };
    let word = odf.str("maxPopulation").unwrap_or("").trim().to_ascii_lowercase();
    match word.as_str() {
        "unpopulated" => 0,
        "sparse" => 1,
        "light" => 2,
        "medium" => 3,
        "heavy" => 4,
        _ => {
            warnings.push(Warning::new(
                file,
                format!("maxPopulation = {raw} is not unpopulated, sparse, light, medium or heavy; using unpopulated"),
            ));
            0
        }
    }
}

/// The orbit time, seconds, of a class `p_mining` station whose ODF has no `orbitTime`: the
/// class's built-in root value, which its children inherit (read from the executable, static).
const ORBIT_TIME_DEFAULT: i32 = 45;

/// `orbitTime` of a class `p_mining` station (SIM-62): seconds per orbit; the class's
/// built-in orbit time when the key is absent (Armada II family; Native keeps no orbit),
/// zero when it is not a number. `None` for any other class.
pub(crate) fn resolve_orbit_time(file: &str, odf: &Odf, class: &str, profile: crate::Profile, warnings: &mut Vec<Warning>) -> Option<Fixed> {
    if class != "p_mining" {
        return None;
    }
    if odf.raw("orbitTime").is_none() && profile.is_armada2() {
        return Some(Fixed::from_int(ORBIT_TIME_DEFAULT));
    }
    Some(read_fixed(file, odf, "orbitTime", warnings).map_or(Fixed::ZERO, |t| t.max(Fixed::ZERO)))
}

/// A finite decimal number (stock files use a trailing `f`), clamped so the
/// fixed-point value cannot overflow; `None` with a warning when malformed.
fn read_fixed(file: &str, odf: &Odf, key: &str, warnings: &mut Vec<Warning>) -> Option<Fixed> {
    let raw = odf.raw(key)?;
    match odf.f32(key) {
        // Through the shortest decimal text so `1.2` is the same fixed value
        // as the literal fallback, not the widened f32 neighbour.
        Some(v) if v.is_finite() => {
            let exact = v.to_string().parse::<f64>().unwrap_or(v as f64);
            Some(Fixed::from_f64(exact.clamp(-1.0e9, 1.0e9)))
        }
        _ => {
            warnings.push(Warning::new(file, format!("{key} = {raw} is not a finite number; using the profile fallback (if any)")));
            None
        }
    }
}
