//! Freighter and economy keys whose reading differs per game (read from the executables and the
//! Fleet Operations hooks, static): the Armada I hold, the Armada II family latinum cargo rules,
//! station resource conversion and the Fleet Operations destroyed-unit costs.

use sta_core::Fixed;
use sta_odf::Odf;

use crate::odf::Reader;
use crate::resources::{KEYS, SLOTS};
use crate::{DestroyedCost, LatinumFreighter, Profile, UnitDef};

/// Armada I freighter hold when `maxScrap` is absent (the engine's default; read from the
/// executable, static).
const A1_HOLD: f64 = 3.0;
/// `explosionUnitsPerLatinum` when absent (the Armada II engine's default; read from the
/// executable, static).
const EXPLOSION_UNITS_PER_LATINUM: f64 = 3.0;
/// `speedFractionCarryingLatinum` when absent (the Armada II engine's default; read from the
/// executable, static).
const SPEED_FRACTION_CARRYING_LATINUM: f64 = 0.33;
/// The value of `explosionUnitsPerLatinum` that the Roots engine tests for, exactly, to send a
/// stopped freighter back to mining (read from the Roots executable, static).
const ROOTS_RESUME_MINING_MARKER: f32 = 0.0123;

/// The freighter keys of `profile` into `d`; called from the unit reader after the mining keys.
pub(crate) fn read_unit(d: &mut UnitDef, odf: &Odf, r: &mut Reader, profile: Profile) {
    if profile == Profile::Sta1Classic && d.mines() {
        // Armada I's freighter hold is `maxScrap`; it has no `maxdilithium` key.
        d.max_dilithium = Fixed::from_f64(r.num("maxScrap").unwrap_or(A1_HOLD).max(0.0));
        // A zero scalar alone asks the simulation for its generic fallback.
        // An explicitly empty hold must also reject resource orders (#1731).
        if d.max_dilithium == Fixed::ZERO {
            d.holds = Some([Fixed::ZERO; SLOTS]);
        }
    }
    if profile.is_armada2() && d.class.0 == "freighter" {
        let units = "explosionUnitsPerLatinum";
        d.latinum_freighter = Some(LatinumFreighter {
            explosion_units: Fixed::from_f64(r.num(units).unwrap_or(EXPLOSION_UNITS_PER_LATINUM)),
            speed_fraction: Fixed::from_f64(r.num("speedFractionCarryingLatinum").unwrap_or(SPEED_FRACTION_CARRYING_LATINUM)),
            stop_resumes_mining: profile == Profile::Fo4 && odf.f32(units) == Some(ROOTS_RESUME_MINING_MARKER),
        });
    }
    if matches!(profile, Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4) {
        let mut signed = |key: &str| Fixed::from_f64(r.num(key).unwrap_or(0.0));
        let cost = DestroyedCost {
            resources: std::array::from_fn(|slot| signed(&format!("destroyed{}Cost", KEYS[slot]))),
            crew: signed("destroyedCrewCost"),
        };
        if cost.crew != Fixed::ZERO || cost.resources.iter().any(|&c| c != Fixed::ZERO) {
            d.destroyed_cost = Some(cost);
        }
    }
}

/// `<slot>ConversionRate` of an Armada II family mining station or starbase (the engine builds the
/// transfer data in those two classes only); `None` when no slot has a rate above zero.
pub(crate) fn conversion(r: &mut Reader, profile: Profile, class: &str) -> Option<[Fixed; SLOTS]> {
    if !profile.is_armada2() || !matches!(class, "mining" | "starbase") {
        return None;
    }
    let rates: [Fixed; SLOTS] = std::array::from_fn(|slot| r.fixed(&format!("{}ConversionRate", KEYS[slot])));
    rates.iter().any(|&rate| rate > Fixed::ZERO).then_some(rates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ContentDb, Overrides};

    fn load(profile: Profile, files: &[(&str, String)]) -> ContentDb {
        let stems: Vec<String> = files.iter().map(|(name, _)| (*name).to_owned()).collect();
        let mut read = |name: &str, _| files.iter().find(|(f, _)| format!("{f}.odf") == name).map(|(_, text)| text.clone());
        crate::odf::load_with(profile, &Overrides::default(), &stems, &mut read).unwrap().0
    }

    fn unit(db: &ContentDb, name: &str) -> UnitDef {
        db.unit(db.key(name).unwrap()).unwrap().clone()
    }

    fn freighter(body: &str) -> (&'static str, String) {
        ("hauler", format!("classLabel = \"freighter\"\n{body}"))
    }

    #[test]
    fn armada_one_holds_max_scrap_and_ignores_maxdilithium() {
        let hold = |profile, body| unit(&load(profile, &[freighter(body)]), "hauler").max_dilithium;
        assert_eq!(hold(Profile::Sta1Classic, ""), Fixed::from_int(3));
        assert_eq!(hold(Profile::Sta1Classic, "maxScrap = 120\n"), Fixed::from_int(120));
        assert_eq!(hold(Profile::Sta1Classic, "maxdilithium = 300\n"), Fixed::from_int(3));
        assert_eq!(hold(Profile::Sta2Classic, "maxdilithium = 300\n"), Fixed::from_int(300));
        assert_eq!(hold(Profile::Sta2Classic, "maxScrap = 120\n"), Fixed::ZERO);
    }

    #[test]
    fn latinum_rules_follow_the_armada_two_family_and_the_roots_marker() {
        let rule = |profile, body| unit(&load(profile, &[freighter(body)]), "hauler").latinum_freighter;
        let defaults = rule(Profile::Sta2Classic, "").unwrap();
        assert_eq!(defaults.explosion_units, Fixed::from_f64(EXPLOSION_UNITS_PER_LATINUM));
        assert_eq!(defaults.speed_fraction, Fixed::from_f64(SPEED_FRACTION_CARRYING_LATINUM));
        assert!(!defaults.stop_resumes_mining);
        let set = rule(Profile::Fo3, "explosionUnitsPerLatinum = 5\nspeedFractionCarryingLatinum = 0.5\n").unwrap();
        assert_eq!((set.explosion_units, set.speed_fraction), (Fixed::from_int(5), Fixed::from_f64(0.5)));
        assert_eq!(rule(Profile::Sta1Classic, "explosionUnitsPerLatinum = 5\n"), None);
        let marker = format!("explosionUnitsPerLatinum = {ROOTS_RESUME_MINING_MARKER}\n");
        assert!(rule(Profile::Fo4, &marker).unwrap().stop_resumes_mining);
        assert!(!rule(Profile::FleetOps4, &marker).unwrap().stop_resumes_mining);
        assert!(!rule(Profile::Fo4, "explosionUnitsPerLatinum = 0.5\n").unwrap().stop_resumes_mining);
        // Not a freighter class: the freighter rules do not apply.
        let ship = load(Profile::Sta2Classic, &[("boat", "classLabel = \"wingman\"\nexplosionUnitsPerLatinum = 5\n".to_owned())]);
        assert_eq!(unit(&ship, "boat").latinum_freighter, None);
    }

    #[test]
    fn conversion_rates_are_read_on_armada_two_stations_only() {
        let files = |class: &str| [("depot", format!("classLabel = \"{class}\"\ndilithiumTransferRate = 10\ndilithiumConversionRate = 0.25\n"))];
        let rates = |profile, class: &str| unit(&load(profile, &files(class)), "depot").freight_conversion;
        let quarter = Some([Fixed::from_f64(0.25), Fixed::ZERO, Fixed::ZERO, Fixed::ZERO]);
        assert_eq!(rates(Profile::Sta2Classic, "mining"), quarter);
        assert_eq!(rates(Profile::Fo4, "starbase"), quarter);
        assert_eq!(rates(Profile::Sta1Classic, "mining"), None);
        assert_eq!(rates(Profile::Sta2Classic, "trading_station"), None);
        let none = [("depot", "classLabel = \"mining\"\ndilithiumTransferRate = 10\n".to_owned())];
        assert_eq!(unit(&load(Profile::Sta2Classic, &none), "depot").freight_conversion, None);
    }

    #[test]
    fn destroyed_costs_are_read_by_fleet_operations_only() {
        let body = "classLabel = \"wingman\"\ndestroyedDilithiumCost = -20\ndestroyedBiomatterCost = 7.5\ndestroyedCrewCost = 3\n";
        let cost = |profile| unit(&load(profile, &[("boat", body.to_owned())]), "boat").destroyed_cost;
        let want = DestroyedCost {
            resources: [Fixed::from_int(-20), Fixed::ZERO, Fixed::ZERO, Fixed::from_f64(7.5)],
            crew: Fixed::from_int(3),
        };
        for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(cost(profile), Some(want), "{profile:?}");
        }
        assert_eq!(cost(Profile::Sta2Classic), None);
        assert_eq!(cost(Profile::Sta1Classic), None);
    }
}
