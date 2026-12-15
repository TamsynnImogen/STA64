//! Synthetic profile hand-over tests, independent of installed content.
use sta_content::{Fixed, Overrides, Profile, Races, odf::load_with};

#[test]
fn only_a1_types_first_prefix_values_and_hashes_the_effective_result() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Fo4, Profile::Native] {
        let load = |extra: &str| load_with(profile, &Overrides::default(), &["ship".into()], &mut |name, version| {
            (name == "ship.odf" && version == 0).then(|| format!("classLabel=wingman\nunitName=Test\nmaxHealthExtra={extra}\nmaxHealth=200\nmaxHealth=300\n"))
        }).unwrap().0;
        let db = load("100");
        let def = db.unit(db.key("ship").unwrap()).unwrap();
        assert_eq!(def.hull, Fixed::from_int(match profile { Profile::Sta1Classic => 100, Profile::Sta2Classic => 200, _ => 300 }), "{profile:?}");
        assert_eq!(def.raw.source("maxHealth").unwrap().line, match profile { Profile::Sta1Classic => 3, Profile::Sta2Classic => 4, _ => 5 });
        assert_eq!(db.hash() == load("101").hash(), profile != Profile::Sta1Classic, "{profile:?}");
    }
}

#[test]
fn a2_digest_tracks_first_typed_value_but_ignores_shadowed_duplicate() {
    let load = |first: i32, second: i32| load_with(Profile::Sta2Classic, &Overrides::default(), &["ship".into()], &mut |name, version| {
        (name == "ship.odf" && version == 0).then(|| format!("classLabel=wingman\nunitName=Test\nmaxHealth={first}\nMAXHEALTH={second}\n"))
    }).unwrap().0;
    let original = load(200, 300);
    assert_eq!(original.unit(original.key("ship").unwrap()).unwrap().hull, Fixed::from_int(200));
    assert_eq!(original.hash(), load(200, 301).hash());
    assert_ne!(original.hash(), load(201, 300).hash());
}

#[test]
fn race_catalogue_and_race_odfs_use_the_same_profile_rule() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let (races, warnings) = Races::load_with_profile(profile, &mut |name, version| {
            if version != 0 { return None; }
            match name {
                "races.odf" => Some("numberOfRaces=1\nrace0Extra=first\nrace0=second\n".into()),
                "first.odf" => Some("nameExtra=First\nname=Unused\n".into()),
                "second.odf" => Some("name=Second\n".into()),
                _ => None,
            }
        });
        assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
        assert_eq!(races.iter().next().unwrap().name, if profile == Profile::Sta1Classic { "first" } else { "second" });
    }
}

#[test]
fn a1_alias_only_numbered_keys_are_visited_without_exact_assignments() {
    let (races, warnings) = Races::load_with_profile(Profile::Sta1Classic, &mut |name, _| match name {
        "races.odf" => Some("numberOfRaces=1\nrace0Extra=first\n".into()),
        "first.odf" => Some("name=First\n".into()),
        _ => None,
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(races.iter().next().unwrap().name, "first");
    let (db, warnings) = load_with(Profile::Sta1Classic, &Overrides::default(), &["ship".into(), "built".into()], &mut |name, _| match name {
        "ship.odf" => Some("classLabel=wingman\nunitName=Ship\nbuildItem10Extra=built\n".into()),
        "built.odf" => Some("classLabel=wingman\nunitName=Built\n".into()),
        _ => None,
    }).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let ship = db.unit(db.key("ship").unwrap()).unwrap();
    // buildItem1 and buildItem10 both select the first matching assignment.
    assert_eq!(ship.build.list.len(), 2);
    assert!(ship.build.list.iter().all(|item| item.odf == "built"));
}

