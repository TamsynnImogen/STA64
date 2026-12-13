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

#[test]
fn the_cloak_control_reads_initial_cloak_in_evolution_and_roots_but_not_in_the_three_x_hook() {
    use sta_content::{A2Effect, def::{FleetSpecial, FleetSpecialKind}};
    for profile in Profile::ALL.into_iter().filter(|p| p.has_fo_hook()) {
        let db = load(profile, "classLabel = \"cloakingdevicecontrol\"\nspecial = 1\ninitialCloak = 1\nphaseCloak = 1\ndisableShield = 0\ndisableWeapons = 0\nenergyDrainRate = 7\n");
        let Some(A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::CloakControl(c), .. })) = weapon(&db).a2_special.map(|s| s.effect)
        else { panic!("{profile:?}: not a cloak control") };
        assert_eq!(c.initial, profile != Profile::Fo3, "{profile:?}");
        assert!(c.phase && !c.disable_shields && !c.disable_weapons, "{profile:?}: the other keys are read everywhere");
        assert_eq!(c.drain, Fixed::from_int(7), "{profile:?}");
        let db = load(profile, "classLabel = \"cloakingdevicecontrol\"\nspecial = 1\n");
        let Some(A2Effect::FleetOps(FleetSpecial { kind: FleetSpecialKind::CloakControl(c), .. })) = weapon(&db).a2_special.map(|s| s.effect)
        else { panic!("{profile:?}") };
        assert!(!c.initial && !c.phase && c.disable_shields && c.disable_weapons && c.drain == Fixed::ZERO, "{profile:?}: class defaults");
    }
}

#[test]
fn the_fleet_operations_cloak_reads_its_keys_in_every_hook_profile_with_no_drain_by_default() {
    for profile in Profile::ALL.into_iter().filter(|p| p.has_fo_hook()) {
        let db = load(profile, "classLabel = \"cloakingdeviceimp\"\ninitialCloak = 1\nphaseCloak = 1\ndisableShield = 0\ndecloakShieldDelay = 4\nshotDelay = 6\n");
        let w = weapon(&db);
        let c = w.fleet_cloak.expect("the hook's cloak");
        assert!(c.initial && c.phase && !c.disable_shields, "{profile:?}");
        assert_eq!((c.shield_delay, w.refire), (ticks(4.0), ticks(6.0)), "{profile:?}");
        assert_eq!(w.energy_drain, Fixed::ZERO, "{profile:?}: absent drain is zero");
    }
}
