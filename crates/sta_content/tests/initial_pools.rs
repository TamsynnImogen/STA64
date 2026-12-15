use std::sync::Arc;

use sta_content::{ContentDb, Fixed, Overrides, Profile, UnitDef, Warning, odf::load_with};

const CRAFT: &str = "classLabel = \"wingman\"\nunitName = \"Ship\"\n";

fn load(profile: Profile, child: &str, parent: Option<&str>) -> (ContentDb, Vec<Warning>) {
    let stems = vec!["ship".to_owned()];
    load_with(
        profile,
        &Overrides::default(),
        &stems,
        &mut |name, version| match (name.to_ascii_lowercase().as_str(), version) {
            ("ship.odf", 0) => Some(child.to_owned()),
            ("ship.odf", 1) => parent.map(str::to_owned),
            _ => None,
        },
    )
    .unwrap()
}

fn ship(db: &ContentDb) -> &UnitDef {
    db.unit(db.key("ship").unwrap()).unwrap()
}

fn f(value: i32) -> Fixed {
    Fixed::from_int(value)
}

fn pools(db: &ContentDb) -> (Fixed, Fixed, Fixed, Fixed) {
    let unit = ship(db);
    (
        unit.hull,
        unit.initial_hull.unwrap_or(unit.hull),
        unit.shields.max,
        unit.initial_shields.unwrap_or(unit.shields.max),
    )
}

/// `curHealth` is a save-file label no game reads from an ODF: every profile, STA64's own included,
/// starts the hull at `maxHealth` (read from the executables and hooks, static).
#[test]
fn no_profile_reads_cur_health() {
    for profile in Profile::ALL {
        let (db, warnings) = load(profile, &format!("{CRAFT}maxHealth = 120\ncurHealth = 35\n"), None);
        assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
        assert_eq!((ship(&db).hull, ship(&db).initial_hull), (f(120), None), "{profile:?}");
        let (full, _) = load(profile, &format!("{CRAFT}maxHealth = 120\n"), None);
        assert_eq!(db.hash(), full.hash(), "{profile:?}: an ignored key stays out of the digest");
    }
}

#[test]
fn explicit_and_partial_shield_currents_resolve_in_the_native_profile() {
    let profile = Profile::Native;
    let (db, warnings) = load(
        profile,
        &format!("{CRAFT}maxHealth = 120\ncurHealth = 35\nmaxShields = 90\ncurShields = 20\n"),
        None,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&db), (f(120), f(120), f(90), f(20)));

    let (db, warnings) = load(
        profile,
        &format!("{CRAFT}maxHealth = 120\nmaxShields = 90\ncurShield = 0\n"),
        None,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&db), (f(120), f(120), f(90), f(0)));

    let (db, warnings) = load(profile, &format!("{CRAFT}maxHealth = 120\ncurShields = 17\n"), None);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&db), (f(120), f(120), f(17), f(17)));
}

/// No game reads a current hull or shield strength from an ODF: every unit starts full. The
/// Armada II family's shield strength defaults to the hull; Armada I has no shield strength keys.
#[test]
fn the_games_ignore_authored_currents_and_start_full() {
    let odfs = [
        format!("{CRAFT}maxHealth = 120\ncurHealth = 35\nmaxShields = 90\ncurShields = 20\n"),
        format!("{CRAFT}maxHealth = 120\nmaxShields = 90\ncurShield = 0\n"),
        format!("{CRAFT}maxHealth = 120\ncurShields = 17\n"),
    ];
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let expected = [(f(120), f(120), f(90), f(90)), (f(120), f(120), f(90), f(90)), (f(120), f(120), f(120), f(120))];
        for (odf, expected) in odfs.iter().zip(expected) {
            let (db, warnings) = load(profile, odf, None);
            assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
            assert_eq!(pools(&db), expected, "{profile:?}: {odf}");
            assert_eq!((ship(&db).initial_hull, ship(&db).initial_shields), (None, None), "{profile:?}");
        }
    }
    for odf in &odfs {
        let (db, warnings) = load(Profile::Sta1Classic, odf, None);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(pools(&db), (f(120), f(120), f(0), f(0)), "{odf}");
    }
}

/// `curShield` (STA64's own profile only) outranks `curShields`; no game reads the singular `maxShield`, so it
/// never counts in any profile (read from the executables and hooks, static).
#[test]
fn singular_max_shield_is_read_in_no_profile() {
    let odf = format!("{CRAFT}maxHealth = 100\nmaxShield = 80\nmaxShields = 90\ncurShield = 0\ncurShields = 30\n");
    let (db, warnings) = load(Profile::Native, &odf, None);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&db), (f(100), f(100), f(90), f(0)));
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (db, warnings) = load(profile, &format!("{CRAFT}maxHealth = 100\nmaxShield = 80\n"), None);
        assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
        let expected = if profile == Profile::Native { f(0) } else { f(100) };
        assert_eq!(pools(&db), (f(100), f(100), expected, expected), "{profile:?}");
        let (db, _) = load(profile, &format!("{CRAFT}maxHealth = 100\nmaxShield = 80\nmaxShields = 90\n"), None);
        assert_eq!(ship(&db).shields.max, f(90), "{profile:?}");
    }
}

#[test]
fn absent_shields_follow_profile_even_when_recharge_is_authored() {
    let odf = format!("{CRAFT}maxHealth = 120\ncurHealth = 35\nshieldRate = 8\n");
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let (db, warnings) = load(profile, &odf, None);
        assert!(warnings.is_empty(), "{profile:?}: {warnings:?}");
        assert_eq!(pools(&db), (f(120), f(120), f(120), f(120)), "{profile:?}");
        assert!(ship(&db).shields.recharge > Fixed::ZERO);
    }
    let (db, warnings) = load(Profile::Native, &odf, None);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&db), (f(120), f(120), f(0), f(0)));
    let (db, warnings) = load(Profile::Sta1Classic, &odf, None);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&db), (f(120), f(120), f(0), f(0)));
}

#[test]
fn inherited_currents_and_explicit_zero_override_resolve_before_loading() {
    let parent =
        format!("{CRAFT}maxHealth = 120\ncurHealth = 35\nmaxShields = 90\ncurShield = 25\n");
    let (inherited, warnings) = load(Profile::Native, "#include \"ship.odf\"\n", Some(&parent));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&inherited), (f(120), f(120), f(90), f(25)));

    let (overridden, warnings) = load(
        Profile::Native,
        "#include \"ship.odf\"\ncurHealth = 0\ncurShield = 0\n",
        Some(&parent),
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&overridden), (f(120), f(120), f(90), f(0)));
    assert_ne!(inherited.hash(), overridden.hash());
}

#[test]
fn malformed_selected_numbers_keep_reader_warnings() {
    let (db, warnings) = load(
        Profile::Native,
        &format!(
            "{CRAFT}maxHealth = 100\ncurHealth = broken\nmaxShields = invalid\ncurShield = nope\ncurShields = 20\n"
        ),
        None,
    );
    assert_eq!(pools(&db), (f(100), f(100), f(0), f(0)));
    assert!(!warnings.iter().any(|w| w.message.contains("curHealth")), "an unread key does not warn: {warnings:?}");
    for key in ["maxShields", "curShield"] {
        assert!(
            warnings.iter().any(|w| w.file == "ship.odf"
                && w.message.contains(key)
                && w.message.contains("is not a number")),
            "missing {key} warning: {warnings:?}"
        );
    }
}

#[test]
fn digest_uses_effective_initial_values_and_aliases() {
    let base = format!("{CRAFT}maxHealth = 120\nmaxShields = 90\n");
    let (omitted, warnings) = load(Profile::Native, &base, None);
    assert!(warnings.is_empty(), "{warnings:?}");
    let (full, warnings) = load(
        Profile::Native,
        &format!("{base}curHealth = 120\ncurShield = 90\n"),
        None,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(omitted.hash(), full.hash());

    let (partial, warnings) = load(
        Profile::Native,
        &format!("{base}curHealth = 35\ncurShield = 20\n"),
        None,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_ne!(omitted.hash(), partial.hash());
    let (other_hull, _) = load(
        Profile::Native,
        &format!("{base}curHealth = 34\ncurShield = 20\n"),
        None,
    );
    let (other_shields, _) = load(
        Profile::Native,
        &format!("{base}curHealth = 35\ncurShield = 19\n"),
        None,
    );
    assert_eq!(partial.hash(), other_hull.hash(), "`curHealth` is read in no profile");
    assert_ne!(partial.hash(), other_shields.hash());

    let (plural, warnings) = load(
        Profile::Native,
        &format!("{CRAFT}maxHealth = 120\nmaxShields = 90\ncurHealth = 35\ncurShields = 20\n"),
        None,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pools(&partial), pools(&plural));
    assert_eq!(partial.hash(), plural.hash());

    // A game profile ignores the currents, so they do not reach the digest there.
    let (game_full, _) = load(Profile::Fo4, &base, None);
    let (game_partial, warnings) = load(Profile::Fo4, &format!("{base}curHealth = 35\ncurShield = 20\n"), None);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(game_full.hash(), game_partial.hash());
}

#[test]
fn cloned_definition_raw_metadata_is_not_a_digest_input() {
    let (loaded, warnings) = load(
        Profile::Native,
        &format!("{CRAFT}maxHealth = 120\ncurHealth = 35\nmaxShields = 90\ncurShield = 20\n"),
        None,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let original = ship(&loaded).clone();
    let mut changed_raw = original.clone();
    changed_raw.raw = Arc::new(
        sta_odf::resolve("ship", &mut |_| {
            Some("classLabel = \"wingman\"\nunitName = \"Different raw only\"\n".to_owned())
        })
        .unwrap(),
    );
    let a = ContentDb::builder().unit(original).build().unwrap();
    let b = ContentDb::builder().unit(changed_raw).build().unwrap();
    assert_eq!(a.hash(), b.hash());
}
