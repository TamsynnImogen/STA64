//! What an ordnance does when it lands, for the classes whose effect is the ordnance's own: it is the same whatever
//! launcher fired it, `special` or not. An effect object's weapons are such launchers.
//!
//! The classes are identical in every Armada II family game (read from the executables, static); the cloak detector is
//! the Fleet Operations hooks' own (read from the hooks, static).

use sta_core::{Fixed, Tick};
use sta_odf::Odf;

use crate::{Profile, Warning};
use crate::def::A2Effect;
use crate::odf::{Reader, stem};

/// See the module docs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrdnanceEffect {
    /// `deathchant`: the target's factors for `duration` ticks (`specialValue`).
    Chant { fire: Fixed, repair: Fixed, damage: Fixed, speed: Fixed, duration: Tick },
    /// `esconverter`: `rate` (`specialValue`) points a second from the shooter's special energy into the target's
    /// shields. Its `lifeSpan` does not end it.
    ShieldCharge { rate: Fixed },
    /// `temporal`: pauses the craft within `radius` of the place for `duration` ticks (`lifeSpan`).
    Pause { radius: Fixed, duration: Tick },
    /// `utribeam`: makes an object of class `objectName` at the place. Its damage keys do nothing.
    MakeObject { object: String },
    /// `myotron`: a flown shot that switches its target's weapons off for `duration` ticks (`specialValue`) when it
    /// hits. The others act at once, without a flight.
    DisableWeapons { duration: Tick },
    /// `cloakdetector` (Fleet Operations hooks): shows its target to the shooter's team for `duration` ticks
    /// (`specialValue`), also while the target is fully cloaked.
    RevealCloak { duration: Tick },
}

impl OrdnanceEffect {
    pub(super) fn read(profile: Profile, ordnance: &Odf, class: &str, file: &str, warnings: &mut Vec<Warning>) -> Option<OrdnanceEffect> {
        let mut o = Reader { odf: ordnance, file, warnings };
        Some(match class {
            "deathchant" => {
                let [fire, repair, damage, speed] = chant_factors(&mut o);
                OrdnanceEffect::Chant { fire, repair, damage, speed, duration: o.ticks("specialValue") }
            }
            "esconverter" => OrdnanceEffect::ShieldCharge { rate: o.fixed("specialValue").max(Fixed::ZERO) },
            "temporal" => OrdnanceEffect::Pause { radius: o.fixed("Radius").max(Fixed::ZERO), duration: o.ticks("lifeSpan") },
            "utribeam" => OrdnanceEffect::MakeObject { object: ordnance.str("objectName").map(stem).filter(|name| !name.is_empty())? },
            "myotron" => OrdnanceEffect::DisableWeapons { duration: o.ticks("specialValue") },
            "cloakdetector" if profile.has_fo_hook() => OrdnanceEffect::RevealCloak { duration: o.ticks("specialValue") },
            _ => return None,
        })
    }

    /// Does it act in the tick of the shot, and not when the shot hits?
    pub fn at_once(&self) -> bool {
        !matches!(self, OrdnanceEffect::DisableWeapons { .. })
    }

    /// The factors of a chant, as the special weapon's rule has them.
    pub fn chant(&self) -> Option<A2Effect> {
        match *self {
            OrdnanceEffect::Chant { fire, repair, damage, speed, .. } => Some(A2Effect::DeathChant { fire, repair, damage, speed }),
            _ => None,
        }
    }
}

/// `FireModifier`, `RepairModifier`, `DamageModifier` and `SpeedModifier`. `TurnModifier` and `HitModifier` are no
/// factors in any game: the class stores them and no rule applies them (read from the executables, static). Roots
/// takes `TurnModifier` as the switch of the glow (`ShotLook::chant_glow_off`).
pub(super) fn chant_factors(o: &mut Reader<'_>) -> [Fixed; 4] {
    ["FireModifier", "RepairModifier", "DamageModifier", "SpeedModifier"]
        .map(|key| Fixed::from_f64(o.num(key).unwrap_or(1.0).clamp(0.0, 100.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon::weapon_def_for_profile;

    fn effect(profile: Profile, launcher: &str, ordnance: &str) -> Option<OrdnanceEffect> {
        let launcher = sta_odf::resolve("w", &mut |_| Some(format!("{launcher}\nordName = \"o\"\n"))).unwrap();
        let ordnance = sta_odf::resolve("o", &mut |_| Some(ordnance.to_owned())).unwrap();
        weapon_def_for_profile("w", &launcher, Some(&ordnance), profile, false, &mut Vec::new()).0.ordnance_effect
    }

    const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

    #[test]
    fn the_effect_is_the_ordnances_whatever_launched_it() {
        let cases = [
            ("classLabel = \"deathchant\"\nFireModifier = 2\nDamageModifier = 3\nspecialValue = 4\n", OrdnanceEffect::Chant {
                fire: Fixed::from_int(2), repair: Fixed::ONE, damage: Fixed::from_int(3), speed: Fixed::ONE,
                duration: sta_core::seconds_to_ticks(4.0),
            }),
            ("classLabel = \"esconverter\"\nspecialValue = 7\nlifeSpan = 1\n", OrdnanceEffect::ShieldCharge { rate: Fixed::from_int(7) }),
            ("classLabel = \"temporal\"\nRadius = 90\nlifeSpan = 3\n", OrdnanceEffect::Pause {
                radius: Fixed::from_int(90), duration: sta_core::seconds_to_ticks(3.0),
            }),
            ("classLabel = \"utribeam\"\nobjectName = \"thing.odf\"\ndamageBase = 50\n", OrdnanceEffect::MakeObject { object: "thing".into() }),
            ("classLabel = \"myotron\"\nspecialValue = 6\n", OrdnanceEffect::DisableWeapons { duration: sta_core::seconds_to_ticks(6.0) }),
        ];
        for profile in FAMILY {
            for (ordnance, expected) in &cases {
                for launcher in ["cannon", "cannonimp", "areacannon", "areamissile"] {
                    for special in [0, 1] {
                        let read = effect(profile, &format!("classLabel = \"{launcher}\"\nspecial = {special}"), ordnance);
                        assert_eq!(read.as_ref(), Some(expected), "{profile:?} {launcher} special = {special}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_cloak_detector_reveals_for_its_special_value_under_the_hooks_only() {
        let detector = "classLabel = \"CloakDetector\"\nspecialValue = 2.5\n";
        for launcher in ["cannonimp", "areamissile"] {
            let read = |profile| effect(profile, &format!("classLabel = \"{launcher}\""), detector);
            for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
                assert_eq!(read(profile), Some(OrdnanceEffect::RevealCloak { duration: sta_core::seconds_to_ticks(2.5) }), "{profile:?} {launcher}");
            }
            assert_eq!(read(Profile::Sta2Classic), None, "{launcher}: no such class without the hooks");
        }
    }

    #[test]
    fn other_games_and_ordnance_have_none() {
        let chant = "classLabel = \"deathchant\"\nspecialValue = 4\n";
        assert_eq!(effect(Profile::Sta1Classic, "classLabel = \"cannon\"", chant), None);
        assert_eq!(effect(Profile::Native, "classLabel = \"cannon\"", chant), None);
        assert_eq!(effect(Profile::Fo4, "classLabel = \"cannon\"", "classLabel = \"phaser\"\n"), None);
        assert_eq!(effect(Profile::Fo4, "classLabel = \"cannon\"", "classLabel = \"utribeam\"\n"), None, "names no object");
    }
}
