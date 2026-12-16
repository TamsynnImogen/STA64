//! Armada II family map-object and producer keys that Armada I has no string for: the Armada I profile
//! takes nothing from them (read from the executables, static). Invented fixtures only.

use std::collections::BTreeMap;

use sta_content::{ContentDb, Fixed, Overrides, Profile, UnitDef, odf::load_with};

fn load(profile: Profile, files: &[(&str, &str)]) -> ContentDb {
    let files: BTreeMap<String, String> = files.iter().map(|(name, text)| (format!("{name}.odf"), (*text).to_owned())).collect();
    let stems = files.keys().map(|s| s.trim_end_matches(".odf").to_owned()).collect::<Vec<_>>();
    load_with(profile, &Overrides::default(), &stems, &mut |name, version| (version == 0).then(|| files.get(name).cloned()).flatten())
        .unwrap()
        .0
}

fn unit<'a>(db: &'a ContentDb, name: &str) -> &'a UnitDef {
    db.unit(db.key(name).unwrap()).unwrap()
}

const GAMES: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

#[test]
fn armada_one_plans_every_nebula_and_reads_no_speed_fraction() {
    let fog = "classLabel = \"nebula_obj\"\nunitName = \"Fog\"\naddToPathPlanner = 0\ncraft_max_speed_fraction = 0.5\n";
    for profile in GAMES {
        let db = load(profile, &[("fog", fog)]);
        let fog = unit(&db, "fog");
        let a1 = profile == Profile::Sta1Classic;
        assert_eq!(fog.nebula_pathing.as_ref().unwrap().planned, a1, "{profile:?}");
        let fraction = fog.nebula_effects.as_ref().unwrap().max_speed_fraction;
        assert_eq!(fraction, (!a1).then(|| Fixed::from_f64(0.5)), "{profile:?}");
    }
}

#[test]
fn armada_one_reads_no_crew_gain_or_recycling_in_place() {
    let depot = "classLabel = \"starbase\"\nunitName = \"Depot\"\nmaxCrewGain = 300\n";
    let tug = "classLabel = \"wingman\"\nunitName = \"Tug\"\nrecyclesInPlace = 1\n";
    let world = "classLabel = \"planet_obj\"\nunitName = \"World\"\nSTA64_planetRole = \"producer\"\nmaxCrewGain = 300\n";
    for profile in GAMES {
        let db = load(profile, &[("depot", depot), ("tug", tug), ("world", world)]);
        let a1 = profile == Profile::Sta1Classic;
        let depot = unit(&db, "depot");
        assert_eq!(depot.crew_gain, if a1 { Fixed::ZERO } else { Fixed::from_int(300) }, "{profile:?}");
        let tug = unit(&db, "tug");
        assert_eq!(tug.repair.recycles_in_place, (!a1).then_some(true), "{profile:?}");
        assert_eq!(tug.stats.recycles_in_place, (!a1).then_some(true), "{profile:?}");
        assert_eq!(unit(&db, "world").planet_crew_gain, if a1 { 0 } else { 300 }, "{profile:?}");
    }
}

#[test]
fn armada_one_reserves_no_research_slot_and_reads_no_secondary_items() {
    let lab = "classLabel = \"research\"\nunitName = \"Lab\"\npodHardpoints = \"hp_a hp_b\"\n\
        buildItem0 = \"first\"\nreserveItem0 = 1\nsecondaryBuildItem0 = \"second\"\n";
    let pod = |level| format!("classLabel = \"pod\"\nunitName = \"Pod\"\nisShipUpgrade = 1\nupgradeSystem = \"engines\"\nupgradeLevel = {level}\nupgradeMultiplier = 1.5\n");
    let (first, second) = (pod(2), pod(3));
    for profile in GAMES {
        let db = load(profile, &[("lab", lab), ("first", &first), ("second", &second)]);
        let a1 = profile == Profile::Sta1Classic;
        let lab = unit(&db, "lab");
        let reserved = lab.research_slots.first().and_then(|slot| slot.reserved_for.as_deref());
        assert_eq!(reserved, (!a1).then_some("first"), "{profile:?}");
        let successors: Vec<_> = lab.research_build.iter().flat_map(|slot| slot.successors.iter().copied()).collect();
        let expected = if a1 { vec![] } else { vec![db.key("second").unwrap()] };
        assert_eq!(successors, expected, "{profile:?}");
    }
}

/// `maxCrewGain` in the Armada II family: only the starbase class reads it, with its built-in default
/// when absent; a shipyard (and every other station class) ignores it. Native keeps it on every station.
#[test]
fn only_a_starbase_adds_crew_capacity_in_the_armada_ii_family() {
    let depot = "classLabel = \"starbase\"\nunitName = \"Depot\"\nmaxCrewGain = 300\n";
    let bare = "classLabel = \"starbase\"\nunitName = \"Bare\"\n";
    let yard = "classLabel = \"shipyard\"\nunitName = \"Yard\"\nmaxCrewGain = 300\n";
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let db = load(profile, &[("depot", depot), ("bare", bare), ("yard", yard)]);
        let native = profile == Profile::Native;
        assert_eq!(unit(&db, "depot").crew_gain, Fixed::from_int(300), "{profile:?}");
        assert_eq!(unit(&db, "yard").crew_gain, if native { Fixed::from_int(300) } else { Fixed::ZERO }, "{profile:?}");
        let bare = unit(&db, "bare").crew_gain;
        assert_eq!(bare > Fixed::ZERO, !native, "{profile:?}: absent takes the built-in default ({bare:?})");
    }
}
