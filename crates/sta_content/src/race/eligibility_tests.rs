use super::*;

fn load(profile: Profile, files: &[(&str, &str)]) -> (Races, Vec<Warning>) {
    Races::load_with_profile(profile, &mut |name, version| {
        (version == 0)
            .then(|| {
                files
                    .iter()
                    .find(|(key, _)| *key == stem(name))
                    .map(|(_, text)| (*text).into())
            })
            .flatten()
    })
}

#[test]
fn catalogue_slots_include_zero_and_do_not_depend_on_units_or_loadouts() {
    let (races, warnings) = load(
        Profile::Fo4,
        &[
            (
                "races",
                "numberofraces=5\nrace0=late\nrace1=first\nrace2=civilian\nrace3=negative\nrace4=malformed",
            ),
            ("late", "name=late\ninstantActionSlot=3"),
            ("first", "name=first\ninstantActionSlot=0"),
            ("civilian", "name=civilian\ninterfaceConfiguration=gui.cfg"),
            ("negative", "name=negative\ninstantActionSlot=-1"),
            ("malformed", "name=malformed\ninstantActionSlot=NaN"),
            ("unlisted", "name=unlisted\ninstantActionSlot=1"),
        ],
    );
    assert_eq!(warnings.len(), 2);
    let db = crate::fake::db();
    assert!(races.loadout(&db, "first").units.is_empty());
    assert_eq!(skirmish_races(&races, &db), ["first", "late"]);
}

#[test]
fn only_an_absent_catalogue_allows_unit_inference() {
    let db = crate::fake::db();
    let (absent, _) = load(Profile::Native, &[]);
    assert_eq!(skirmish_races(&absent, &db), ["fx"]);
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let (missing, _) = load(profile, &[]);
        assert!(
            skirmish_races(&missing, &db).is_empty(),
            "{profile:?}: missing legacy catalogue must not promote NPCs"
        );
    }
    for files in [
        vec![("races", "numberofraces=0")],
        vec![("races", "#include \"missing\"")],
        vec![("races", "numberofraces=1\nrace0=missing")],
        vec![
            ("races", "numberofraces=1\nrace0=civilian"),
            ("civilian", "name=civilian"),
        ],
    ] {
        let (races, _) = load(Profile::Native, &files);
        assert!(skirmish_races(&races, &db).is_empty(), "{files:?}");
    }
    assert!(skirmish_races(&Races::from_defs(Vec::new()), &db).is_empty());
}

const A1: &[(&str, &str)] = &[
    ("races", "numberofraces=3\nrace0=federation\nrace1=borg\nrace2=civilian"),
    ("federation", "name=federation\ninterfaceConfiguration=gui_fed.cfg"),
    ("borg", "name=borg\ninterfaceConfiguration=gui_borg.cfg"),
    ("civilian", "name=civilian"),
];

#[test]
fn a1_legacy_menu_uses_interface_fields_in_declaration_order() {
    let (races, warnings) = load(Profile::Sta1Classic, A1);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(races.get("federation").unwrap().slot, Some(0));
    assert_eq!(races.get("borg").unwrap().slot, Some(1));
    assert_eq!(races.get("civilian").unwrap().slot, None);
    assert_eq!(skirmish_races(&races, &crate::fake::db()), ["federation", "borg"]);
    for profile in [Profile::Native, Profile::Sta2Classic, Profile::Fo4] {
        let (modern, _) = load(profile, A1);
        assert!(skirmish_races(&modern, &crate::fake::db()).is_empty(), "{profile:?}");
    }
}

#[test]
fn modern_explicit_slots_allow_races_without_authored_interfaces() {
    let files = [
        A1[0],
        (
            "federation",
            "name=federation\ninstantActionSlot=2\ninterfaceConfiguration=gui_fed.cfg",
        ),
        (
            "borg",
            "name=borg\ninstantActionSlot=0\ninterfaceConfiguration=gui_borg.cfg",
        ),
        ("civilian", "name=civilian\ninstantActionSlot=1"),
    ];
    let (races, warnings) = load(Profile::Fo4, &files);
    assert!(warnings.is_empty());
    assert_eq!(
        skirmish_races(&races, &crate::fake::db()),
        ["borg", "civilian", "federation"]
    );
}

#[test]
fn a1_duplicate_or_out_of_range_slots_trigger_the_native_legacy_rule() {
    for second in ["0", "3"] {
        let borg = format!("name=borg\ninstantActionSlot={second}\ninterfaceConfiguration=gui_borg.cfg");
        let files = [
            A1[0],
            (
                "federation",
                "name=federation\ninstantActionSlot=0\ninterfaceConfiguration=gui_fed.cfg",
            ),
            ("borg", borg.as_str()),
            ("civilian", "name=civilian\ninstantActionSlot=2"),
        ];
        let (races, _) = load(Profile::Sta1Classic, &files);
        assert_eq!(skirmish_races(&races, &crate::fake::db()), ["federation", "borg"]);
        assert_eq!(races.get("civilian").unwrap().slot, None);
    }
}

#[test]
fn inherited_slot_and_child_override_keep_layered_odf_precedence() {
    let (races, warnings) = Races::load_with(&mut |name, version| match (stem(name).as_str(), version) {
        ("races", 0) => Some("numberofraces=1\nrace0=chosen".into()),
        ("chosen", 0) => Some("#include \"chosen.odf\"\ninstantActionSlot=0".into()),
        ("chosen", 1) => Some("#include \"base\"\nname=chosen".into()),
        ("base", 0) => Some("instantActionSlot=4\ninterfaceConfiguration=gui.cfg".into()),
        _ => None,
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    let chosen = races.get("chosen").unwrap();
    assert_eq!(chosen.slot, Some(0));
    assert_eq!(chosen.interface.as_deref(), Some("gui.cfg"));
}

#[test]
fn playable_keys_keep_their_own_loadout_when_an_npc_stem_collides() {
    let (races, warnings) = load(
        Profile::Fo4,
        &[
            ("races", "numberofraces=3\nrace0=late\nrace1=fx\nrace2=chosen"),
            ("late", "name=fx\ninstantActionSlot=4\nnormalDilithium=44"),
            ("fx", "name=npc\nnormalDilithium=99\nstandardUnits1=fx_station"),
            (
                "chosen",
                "name=fx\ninstantActionSlot=0\nnormalDilithium=7\nstandardUnits1=fx_yard",
            ),
        ],
    );
    assert!(warnings.is_empty());
    assert_eq!(
        races.get("fx").unwrap().name,
        "npc",
        "general ODF-stem lookup is preserved"
    );
    assert_eq!(races.get_playable("FX").unwrap().stem, "chosen");
    assert_eq!(skirmish_races(&races, &crate::fake::db()), ["fx"]);
    let start = races.loadout(&crate::fake::db(), "fx");
    assert_eq!(start.source, "race chosen");
    assert_eq!(start.stock[0], Fixed::from_int(7));
}

#[test]
fn reduced_declared_count_ignores_inherited_trailing_race_entries() {
    let (races, warnings) = load(
        Profile::Fo4,
        &[
            ("races", "#include \"parent_list\"\nnumberOfRaces=2"),
            ("parent_list", "numberOfRaces=3\nrace0=first\nrace1=second\nrace2=tail"),
            (
                "first",
                "name=first\ninstantActionSlot=1\ninterfaceConfiguration=first.cfg",
            ),
            (
                "second",
                "name=second\ninstantActionSlot=0\ninterfaceConfiguration=second.cfg",
            ),
            ("tail", "name=tail"),
        ],
    );
    assert!(warnings.is_empty());
    assert_eq!(skirmish_races(&races, &crate::fake::db()), ["second", "first"]);
    assert!(races.get("tail").is_none());
}

#[test]
fn sparse_declared_references_are_not_truncated_at_sixty_four() {
    let (races, warnings) = load(
        Profile::Native,
        &[
            ("races", "numberOfRaces=66\nrace0=first\nrace65=last"),
            ("first", "name=first\ninstantActionSlot=2"),
            ("last", "name=last\ninstantActionSlot=0"),
        ],
    );
    assert!(warnings.is_empty());
    assert_eq!(skirmish_races(&races, &crate::fake::db()), ["last", "first"]);
}

#[test]
fn multiplayer_map_types_filter_the_corresponding_races_in_the_armada_two_family() {
    use crate::{MapDef, MapObjective};

    let files = [
        ("races", "numberOfRaces=3\nrace0=sun\nrace1=moon\nrace2=star"),
        ("sun", "name=sun\ncanPlayCollectLatinum=0"),
        ("moon", "name=moon\ncanPlayCaptureTheFlag=0"),
        ("star", "name=star\ncanPlayColonizePlanets=0"),
    ];
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (races, _) = load(profile, &files);
        let db = ContentDb::builder().profile(profile).build().unwrap();
        for (kind, denied) in [
            (" MP-collect_Latinum ", "sun"),
            ("mp-ctf", "moon"),
            ("mp-colonize_planets", "star"),
            ("mp-defend_planet", "star"),
            ("mp-regular", ""),
            ("mp-assault", ""),
        ] {
            let map = sta_bzn::Map { mission_type: kind.into(), ..Default::default() };
            let objective = MapDef::convert_bzn(&map, &db, &mut |_| None).map.objective;
            let restricted = !matches!(profile, Profile::Sta1Classic | Profile::Native);
            for race in ["sun", "moon", "star"] {
                assert_eq!(races.can_play_objective(race, &objective), !restricted || race != denied, "{profile:?} {kind} {race}");
            }
            if kind == "mp-assault" {
                assert_eq!(matches!(objective, MapObjective::Assault { .. }), profile == Profile::Sta2Classic);
            }
        }
    }
}

#[test]
fn setup_uses_the_first_declaration_per_slot_but_maps_keep_the_alias() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = ContentDb::builder().profile(profile).build().unwrap();
        for (first, last) in [("zulu", "alpha"), ("alpha", "zulu")] {
            let list = format!("numberOfRaces=3\nrace0=other\nrace1={first}\nrace2={last}");
            let (races, warnings) = load(profile, &[
                ("races", &list),
                ("other", "name=other\ninstantActionSlot=2\ndisplayKey=Shared"),
                ("zulu", "name=zulu\ninstantActionSlot=0\ndisplayKey=Shared"),
                ("alpha", "#include \"zulu.odf\"\nname=alpha\ndisplayKey=Alternate"),
            ]);
            assert!(warnings.is_empty(), "{profile:?} {warnings:?}");
            assert_eq!(skirmish_races(&races, &db), [first, "other"], "{profile:?}");
            assert_eq!(races.iter().nth(2).unwrap().name, last);
            assert_eq!(races.get_playable(last).unwrap().slot, Some(0));
        }
    }
}
