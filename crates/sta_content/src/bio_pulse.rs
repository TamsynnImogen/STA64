//! The bio pulse's formation and shots (Armada II family, class `biopulse`; read from the executables, static; no hook
//! of the later games changes the class).
//!
//! - `formationBehind`, `formationRadius`: the supporting ships stand on a circle of that radius around the main unit's
//!   axis, that far behind it. Both are floats; absent they take the class's default.
//! - `battleOrdnance`: what every supporter fires at the main unit once all stand in their places.
//! - `frigateOrdnance`: what the main unit fires at the target `mainDelay` later.
//!
//! The two are real ordnance of whatever class the key names, fired by the pulse's weapon in place of an `ordName`. Each
//! becomes a weapon of its own in the content ([`shots`]). A missing key or file fires nothing.

use sta_core::Fixed;
use sta_odf::Odf;

use crate::odf::{Reader, stem};
use crate::def::MultiShipRow;
use crate::{Profile, WeaponDef};

/// The class's default for `formationBehind` and `formationRadius` (read from the executable, static).
const FORMATION_DEFAULT: f64 = 400.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BioPulseDef {
    /// The ships it takes; the main unit is one of [`crate::def::first_row`].
    pub rows: Vec<MultiShipRow>,
    /// How far behind the main unit the supporters' circle stands.
    pub behind: Fixed,
    /// The circle's radius.
    pub radius: Fixed,
    /// The weapon the supporters fire at the main unit, by its content name.
    pub support_shot: Option<String>,
    /// The weapon the main unit fires at the target.
    pub main_shot: Option<String>,
}

impl BioPulseDef {
    /// Reads the two distances; [`shots`] fills in the shots, whose ordnance has to be loaded.
    pub(crate) fn read(r: &mut Reader<'_>, rows: Vec<MultiShipRow>) -> BioPulseDef {
        let mut distance = |key| Fixed::from_f64(r.num(key).unwrap_or(FORMATION_DEFAULT).clamp(-100_000.0, 100_000.0));
        BioPulseDef { rows, behind: distance("formationBehind"), radius: distance("formationRadius"), support_shot: None, main_shot: None }
    }

    /// The class of the main unit.
    pub fn main_class(&self) -> Option<&str> {
        crate::def::first_row(&self.rows).map(|i| self.rows[i].class.as_str())
    }
}

/// The weapons for the two shots of `def`, which takes their names. They keep the launcher's range and fire sound.
pub(crate) fn shots(
    name: &str,
    launcher: &Odf,
    def: &mut WeaponDef,
    profile: Profile,
    load: &mut dyn FnMut(&str) -> Option<std::sync::Arc<Odf>>,
) -> Vec<WeaponDef> {
    let range = def.range;
    let Some(pulse) = &mut def.bio_pulse else { return Vec::new() };
    let mut shots = Vec::new();
    for (key, tag, slot) in [("battleOrdnance", "support", &mut pulse.support_shot), ("frigateOrdnance", "main", &mut pulse.main_shot)] {
        let Some(ordnance) = launcher.str(key).map(str::trim).filter(|o| !o.is_empty()) else { continue };
        let Some(ordnance) = load(ordnance) else { continue };
        let mut text = String::from("classLabel = \"launcher\"\n");
        if let Some(sound) = launcher.str("fireSound") {
            text.push_str(&format!("fireSound = \"{sound}\"\n"));
        }
        // No file can have this name: `#` starts no ODF name.
        let shot = format!("{}#{tag}", stem(name));
        let Ok(odf) = sta_odf::resolve(&shot, &mut |_| Some(text.clone())) else { continue };
        // The ordnance's own warnings are those of any weapon that fires it.
        let (mut weapon, _) = crate::weapon::weapon_def_for_profile(&shot, &odf, Some(&ordnance), profile, false, &mut Vec::new());
        weapon.bio_pulse_shot = true;
        weapon.range = range;
        *slot = Some(shot);
        shots.push(weapon);
    }
    shots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(profile: Profile, keys: &str) -> crate::ContentDb {
        let pulse = format!("classLabel = \"biopulse\"\nwpnName = \"Pulse\"\nspecial = 1\nrange = 500.0f\nmultiReqClass0 = \"m\"\nmultiReqMin0 = 1\nmultiReqClass1 = \"s\"\nmultiReqMin1 = 2\nmultiReqClass2 = \"t\"\nmultiReqMax2 = 3\n{keys}");
        let files = [("fx_pulse", pulse.as_str()), ("fx_ray", "classLabel = \"phaser\"\nlifeSpan = 4\ndamageBase = 3\n")];
        let stems: Vec<String> = vec!["fx_pulse".into()];
        let mut file = |name: &str, version: usize| files.iter().filter(|_| version == 0).find(|(stem, _)| name.trim_end_matches(".odf").eq_ignore_ascii_case(stem)).map(|(_, text)| (*text).to_owned());
        crate::odf::load_with(profile, &crate::Overrides::default(), &stems, &mut file).unwrap().0
    }

    #[test]
    fn the_circle_and_both_shots_are_read_in_the_armada_two_family() {
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let db = content(profile, "formationBehind = 120.5\nformationRadius = 80\nbattleOrdnance = \"fx_ray\"\nfrigateOrdnance = \"fx_gone\"\n");
            let pulse = db.weapon(db.key("fx_pulse").unwrap()).unwrap().bio_pulse.clone().unwrap();
            assert_eq!((pulse.behind, pulse.radius), (Fixed::from_f64(120.5), Fixed::from_int(80)), "{profile:?}");
            let rows: Vec<_> = pulse.rows.iter().map(|row| (row.class.as_str(), row.min, row.max)).collect();
            assert_eq!((rows, pulse.main_class()), (vec![("m", 1, 1), ("s", 2, 2), ("t", 0, 3)], Some("m")), "{profile:?}: every row, as a fusing weapon reads them");
            assert_eq!(pulse.main_shot, None, "a missing file fires nothing");
            let shot = db.weapon(db.key(pulse.support_shot.as_deref().unwrap()).unwrap()).unwrap();
            assert!(shot.bio_pulse_shot && shot.a2_special.is_none());
            assert_eq!((shot.damage, shot.range), (Fixed::from_int(3), Fixed::from_int(500)), "{profile:?}");
            let plain = content(profile, "");
            let pulse = plain.weapon(plain.key("fx_pulse").unwrap()).unwrap().bio_pulse.clone().unwrap();
            assert_eq!((pulse.behind, pulse.radius), (Fixed::from_int(400), Fixed::from_int(400)), "{profile:?}");
            assert_ne!(db.digest(), plain.digest(), "{profile:?}");
        }
        let first = content(Profile::Sta1Classic, "");
        assert!(first.weapon(first.key("fx_pulse").unwrap()).is_none_or(|w| w.bio_pulse.is_none()), "Armada I has no such class");
    }
}
