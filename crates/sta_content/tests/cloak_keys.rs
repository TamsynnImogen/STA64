//! Cloaking device keys per profile: the `effectTimer` default, `energyDrainRate` only where
//! the class reads it, and `disableWeapons` only on the Fleet Operations cloak. Invented names.
use sta_content::{ContentDb, Fixed, Overrides, Profile, WeaponDef, odf::load_with};

fn load(profile: Profile, launch: &str) -> ContentDb {
    let launch = format!("wpnName = \"Fixture\"\n{launch}");
    load_with(profile, &Overrides::default(), &["fixture".into()], &mut |name, version| {
        (name.eq_ignore_ascii_case("fixture.odf") && version == 0).then(|| launch.clone())
    })
    .unwrap()
    .0
}

fn weapon(db: &ContentDb) -> &WeaponDef {
    db.weapon(db.key("fixture").unwrap()).unwrap()
}

fn ticks(seconds: f64) -> u64 {
    sta_core::seconds_to_ticks(seconds)
}

#[test]
fn an_absent_effect_timer_is_ten_seconds_on_cloak_classes_only() {
    for profile in Profile::ALL {
        for class in ["cloakingdevice", "phasecloakdevice", "cloakingdeviceimp"] {
            let db = load(profile, &format!("classLabel = \"{class}\"\n"));
            assert_eq!(weapon(&db).effect_ticks, ticks(10.0), "{profile:?} {class}");
            let db = load(profile, &format!("classLabel = \"{class}\"\neffectTimer = 3\n"));
            assert_eq!(weapon(&db).effect_ticks, ticks(3.0), "{profile:?} {class}");
        }
        let db = load(profile, "classLabel = \"detectcloak\"\n");
        assert_eq!(weapon(&db).effect_ticks, 0, "{profile:?}: other classes keep no default");
    }
}

#[test]
fn energy_drain_rate_is_read_by_the_phase_and_fleet_operations_cloaks_only() {
    for profile in Profile::ALL {
        let db = load(profile, "classLabel = \"cloakingdevice\"\nenergyDrainRate = 15\n");
        assert_eq!(weapon(&db).energy_drain, Fixed::ZERO, "{profile:?}: no effect on a plain cloak");
        for class in ["phasecloakdevice", "cloakingdeviceimp"] {
            let db = load(profile, &format!("classLabel = \"{class}\"\nenergyDrainRate = 15\n"));
            assert_eq!(weapon(&db).energy_drain, Fixed::from_int(15), "{profile:?} {class}");
        }
    }
}

#[test]
fn disable_weapons_is_ignored_on_the_stock_cloak_classes() {
    for profile in Profile::ALL {
        for class in ["cloakingdevice", "phasecloakdevice"] {
            let db = load(profile, &format!("classLabel = \"{class}\"\ndisableWeapons = 0\n"));
            assert!(weapon(&db).disable_weapons, "{profile:?} {class}: the stock device always holds weapons");
        }
        let db = load(profile, "classLabel = \"cloakingdeviceimp\"\ndisableWeapons = 0\n");
        assert!(!weapon(&db).disable_weapons, "{profile:?}: the Fleet Operations cloak reads it");
    }
}

#[test]
fn special_energy_cost_is_read_on_every_cloak_class() {
    for profile in Profile::ALL {
        for class in ["cloakingdevice", "phasecloakdevice", "cloakingdeviceimp"] {
            let db = load(profile, &format!("classLabel = \"{class}\"\nspecialEnergyCost = 40\n"));
            assert_eq!(weapon(&db).energy_cost, Fixed::from_int(40), "{profile:?} {class}");
        }
    }
}
