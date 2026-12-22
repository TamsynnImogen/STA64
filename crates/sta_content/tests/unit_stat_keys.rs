//! CON-55: the craft and object stat keys are typed on `UnitDef::stats`
//! through the normal content load. The digest includes the keys the sim
//! consumes. Authored fixtures and an install-gated check cover the loader.

use std::path::Path;

use sta_content::{ContentDb, Fixed, OdfIndex, Overrides, Profile, UnitStatsDef, odf::load_with};
use sta_vfs::Vfs;

fn load(files: &[(&str, &str)]) -> ContentDb {
    let names: Vec<String> = files.iter().filter(|f| f.0.starts_with("u_")).map(|f| f.0.trim_end_matches(".odf").to_owned()).collect();
    load_with(Profile::Sta2Classic, &Overrides::default(), &names, &mut |name, version| {
        files.iter().find(|f| f.0.eq_ignore_ascii_case(name) && version == 0).map(|f| f.1.to_owned())
    })
    .unwrap()
    .0
}

fn stats<'a>(db: &'a ContentDb, name: &str) -> &'a UnitStatsDef {
    &db.unit(db.key(name).unwrap()).unwrap().stats
}

const PLAIN: &str = "unitName = \"x\"\nclassLabel = \"craft\"\nmaxHealth = 100\n";

#[test]
fn keys_reach_the_loaded_definition_through_includes() {
    let db = load(&[
        ("u_base.odf", "unitName = \"x\"\nclassLabel = \"craft\"\nintrinsicValue = 0.5\nhullTargetHardpoints = \"hp01\" \"hp02\"\nisHero = 1\n"),
        ("u_child.odf", "#include \"u_base.odf\"\nisHero = 0\nenginesTargetHardpoints = \"hp05\"\n"),
        ("u_none.odf", PLAIN),
    ]);
    assert_eq!(*stats(&db, "u_none"), UnitStatsDef::default());
    let child = stats(&db, "u_child");
    assert_eq!(child.intrinsic_value, Some(Fixed::from_f64(0.5)));
    assert_eq!(child.hull_target_hardpoints, ["hp01", "hp02"]);
    assert_eq!(child.is_hero, Some(false), "an explicit zero is kept, not absent");
    assert_eq!(child.system_target_hardpoints[0], ["hp05"]);
}

#[test]
fn formation_digest_uses_the_effective_first_letter() {
    let with = |kind: &str| load(&[("u_a.odf", &format!("{PLAIN}shipType = \"{kind}\"\n"))]);
    let escort = with("escort");
    assert_eq!(escort.digest(), with("E").digest());
    let other = with("scout");
    let diff = escort.digest().first_difference(other.digest()).unwrap();
    assert_eq!(diff.key, "unit:u_a");
    assert_eq!(diff.field().unwrap().0, "ship_type");
    assert_ne!(escort.hash(), load(&[("u_a.odf", PLAIN)]).hash());
}

#[test]
fn stat_keys_are_hashed_when_the_stock_sim_reads_them() {
    let plain = load(&[("u_a.odf", PLAIN)]).hash();
    let with = |key: &str| load(&[("u_a.odf", &format!("{PLAIN}{key}\n"))]).hash();
    for key in ["hullTargetHardpoints = \"hp01\"", "avoidanceClass = 2"] {
        assert_eq!(plain, with(key), "typed-only key {key}");
    }
    for key in ["intrinsicValue = 0.5", "isHero = 1", "alwaysUseSpecialWeapons = 1"] {
        assert_ne!(plain, with(key), "stock gameplay key {key}");
    }
    assert_eq!(sta_content::fake::db().hash(), 0xfa43_a218_4cb5_05ab);
}

#[test]
fn every_new_key_is_counted_as_read_by_the_coverage_list() {
    for k in [
        "intrinsicValue", "criticalHitPercent", "hullTargetHardpoints", "criticalTargetHardpoints", "enginesTargetHardpoints",
        "weaponsTargetHardpoints", "shieldGeneratorTargetHardpoints", "lifeSupportTargetHardpoints", "sensorsTargetHardpoints",
        "enginesSparkTime", "weaponsSparkTime", "shieldGeneratorSparkTime", "lifeSupportSparkTime", "sensorsSparkTime", "shipType", "isHero",
        "selfDestruct", "missileDetonator", "defaultGreenAlert", "alwaysUseSpecialWeapons", "damagedScan", "avoidanceClass", "collisionRadius",
        "shieldPad", "maxExtraWeapons", "canAttack", "canAttackPlanets", "canOnlyAttackPlanets", "recyclesInPlace", "shipIsBuiltByEvolution",
        "shipIsBuiltByShips", "healthRate", "percentNebulaWarn", "dockingSpeedFactor", "decommissionValue", "aiName",
    ] {
        assert!(sta_content::coverage::READ_ODF_KEYS.contains(&k.to_ascii_lowercase().as_str()), "{k}");
    }
}

/// Reads the install named by `STA64_TEST_INSTALL` (and `STA64_TEST_MOD`, empty
/// for none) at run time and asserts rules that hold for any install; skipped
/// without it. Counts are printed with `--nocapture`.
#[test]
fn installed_units_obey_the_key_rules() {
    let Ok(root) = std::env::var("STA64_TEST_INSTALL") else { return };
    let m = std::env::var("STA64_TEST_MOD").unwrap_or_default();
    let vfs = Vfs::mount_install(Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    let (mut units, mut with_stats, mut value, mut hull_hp, mut system_hp, mut hero, mut ship_type, mut avoidance, mut self_destruct) = (0, 0, 0, 0, 0, 0, 0, 0, 0);
    for u in db.units() {
        let s = &u.stats;
        units += 1;
        with_stats += usize::from(*s != UnitStatsDef::default());
        value += usize::from(s.intrinsic_value.is_some());
        hull_hp += usize::from(!s.hull_target_hardpoints.is_empty());
        system_hp += usize::from(s.system_target_hardpoints.iter().any(|l| !l.is_empty()));
        hero += usize::from(s.is_hero == Some(true));
        ship_type += usize::from(s.ship_type.is_some());
        avoidance += usize::from(s.avoidance_class.is_some());
        self_destruct += usize::from(s.self_destruct.is_some());
        // An absent key reads as absent, never as a made-up value.
        assert_eq!(s.hull_target_hardpoints.is_empty(), u.raw.str("hullTargetHardpoints").is_none_or(|t| t.trim().is_empty()), "{}", u.odf);
        if u.raw.raw("intrinsicValue").is_none() {
            assert_eq!(s.intrinsic_value, None, "{}", u.odf);
        }
        if u.raw.raw("isHero").is_none() {
            assert_eq!(s.is_hero, None, "{}", u.odf);
        }
    }
    println!(
        "units {units}: {with_stats} set a stat key; intrinsicValue {value}; hull target hardpoints {hull_hp}; system target hardpoints {system_hp}; heroes {hero}; shipType {ship_type}; avoidanceClass {avoidance}; selfDestruct {self_destruct}"
    );
}

/// Roots: only a `percentNebulaWarn` equal to the engine's sentinel float marks an officer-cap
/// carrier, with its `maxExtraWeapons` (zero when absent); other values and other games do not.
#[test]
fn the_roots_officer_cap_sentinel_is_read_bit_for_bit_and_only_under_roots() {
    let sentinel = sta_content::unit::ROOTS_OFFICER_CAP_SENTINEL;
    let carrier = format!("unitName = \"x\"\nclassLabel = \"craft\"\npercentNebulaWarn = {sentinel}\nmaxExtraWeapons = 7\n");
    let bare = format!("unitName = \"x\"\nclassLabel = \"craft\"\npercentNebulaWarn = {sentinel}\n");
    let near = format!("unitName = \"x\"\nclassLabel = \"craft\"\npercentNebulaWarn = {}\nmaxExtraWeapons = 7\n", f32::from_bits(sentinel.to_bits() + 1));
    let files: [(&str, &str); 4] = [("u_carrier.odf", &carrier), ("u_bare.odf", &bare), ("u_near.odf", &near), ("u_plain.odf", PLAIN)];
    let load_as = |profile| {
        let names: Vec<String> = files.iter().map(|f| f.0.trim_end_matches(".odf").to_owned()).collect();
        load_with(profile, &Overrides::default(), &names, &mut |name, version| {
            files.iter().find(|f| f.0.eq_ignore_ascii_case(name) && version == 0).map(|f| f.1.to_owned())
        })
        .unwrap()
        .0
    };
    let roots = load_as(Profile::Fo4);
    assert_eq!(stats(&roots, "u_carrier").officer_cap_bonus, Some(7));
    assert_eq!(stats(&roots, "u_bare").officer_cap_bonus, Some(0));
    assert_eq!(stats(&roots, "u_near").officer_cap_bonus, None);
    assert_eq!(stats(&roots, "u_plain").officer_cap_bonus, None);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert_eq!(stats(&load_as(profile), "u_carrier").officer_cap_bonus, None, "{profile:?}");
    }
}

/// Roots: a `percentNebulaWarn` that parses to exactly +0.0, own or inherited, keeps the builder card's race icon at a
/// full queue and refuses the class automatic ways through wormhole gates; a negative zero, any other value, an absent
/// key and the other games do neither.
#[test]
fn a_roots_class_with_a_zero_nebula_warning_keeps_its_race_icon_at_a_full_queue() {
    let with = |value: &str| format!("unitName = \"x\"\nclassLabel = \"shipyard\"\npercentNebulaWarn = {value}\n");
    let (zero, negative, small) = (with("0"), with("-0"), with("0.0001"));
    let child = "#include \"u_zero.odf\"\nmaxHealth = 5\n";
    let files: [(&str, &str); 5] = [("u_zero.odf", &zero), ("u_negative.odf", &negative), ("u_small.odf", &small), ("u_child.odf", child), ("u_plain.odf", PLAIN)];
    let load_as = |profile| {
        let names: Vec<String> = files.iter().map(|f| f.0.trim_end_matches(".odf").to_owned()).collect();
        load_with(profile, &Overrides::default(), &names, &mut |name, version| {
            files.iter().find(|f| f.0.eq_ignore_ascii_case(name) && version == 0).map(|f| f.1.to_owned())
        })
        .unwrap()
        .0
    };
    let roots = load_as(Profile::Fo4);
    for (name, keeps) in [("u_zero", true), ("u_child", true), ("u_negative", false), ("u_small", false), ("u_plain", false)] {
        assert_eq!(stats(&roots, name).race_icon_at_full_queue, keeps, "{name}");
        assert_eq!(stats(&roots, name).gate_routes_refused, keeps, "{name}");
    }
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        assert!(!stats(&load_as(profile), "u_zero").race_icon_at_full_queue, "{profile:?}");
        assert!(!stats(&load_as(profile), "u_zero").gate_routes_refused, "{profile:?}");
    }
}
