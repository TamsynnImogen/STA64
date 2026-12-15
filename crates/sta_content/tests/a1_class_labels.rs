//! Armada I creates objects only from the class labels it registers; any other label creates no object, with or
//! without `unitName` (read from the executable, static). The other profiles keep STA64's own classification.

use sta_content::{ContentDb, Overrides, Profile, Warning, odf::load_with};

fn load_as(profile: Profile, text: &str) -> (ContentDb, Vec<Warning>) {
    load_with(profile, &Overrides::default(), &["ship".into()], &mut |name, version| {
        (name == "ship.odf" && version == 0).then(|| text.to_owned())
    })
    .unwrap()
}

const INVENTED_WITH_NAME: &str = "classLabel = \"skimmer\"\nunitName = \"Skimmer\"\nmaxHealth = 100\n";
const INVENTED_WITHOUT_NAME: &str = "classLabel = \"skimmer\"\nmaxHealth = 100\n";

#[test]
fn armada_one_skips_a_label_it_has_no_class_for() {
    for text in [INVENTED_WITH_NAME, "classLabel = \"craft\"\nunitName = \"Skimmer\"\n", "classLabel = \"craft\"\n"] {
        let (db, warnings) = load_as(Profile::Sta1Classic, text);
        assert!(db.key("ship").is_none(), "{text:?} creates no object in Armada I");
        assert!(
            warnings.iter().any(|w| w.file == "ship" && w.message.contains("does not exist in Armada I")),
            "{text:?}: {warnings:?}"
        );
    }
    let (db, _) = load_as(Profile::Sta1Classic, INVENTED_WITHOUT_NAME);
    assert!(db.key("ship").is_none());
}

#[test]
fn armada_one_loads_a_label_it_registers() {
    for label in ["wingman", "WingMan", "starbase", "planet_obj"] {
        let (db, warnings) = load_as(Profile::Sta1Classic, &format!("classLabel = \"{label}\"\nunitName = \"Known\"\n"));
        assert!(db.key("ship").is_some_and(|key| db.unit(key).is_some()), "{label}");
        assert!(!warnings.iter().any(|w| w.message.contains("does not exist in Armada I")), "{label}: {warnings:?}");
    }
}

#[test]
fn other_profiles_keep_unknown_labels_with_a_unit_name() {
    for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::Sta1Classic) {
        let (db, warnings) = load_as(profile, INVENTED_WITH_NAME);
        assert!(db.key("ship").is_some_and(|key| db.unit(key).is_some()), "{profile:?}");
        assert!(!warnings.iter().any(|w| w.message.contains("does not exist in Armada I")), "{profile:?}");
        let (db, _) = load_as(profile, "classLabel = \"craft\"\n");
        assert!(db.key("ship").is_some_and(|key| db.unit(key).is_some()), "{profile:?}: craft");
        let (db, _) = load_as(profile, INVENTED_WITHOUT_NAME);
        assert!(db.key("ship").is_none(), "{profile:?}: an unknown label without unitName stays no unit");
    }
}
