//! Synthetic Armada I setup. A control's key, its caption, the ODF stem
//! and the unit race key are distinct inputs.
use sta_content::{ContentDb, OdfIndex, Profile, Races, race::skirmish_races};
use sta_vfs::Vfs;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

const LABELS: &str = "other {\n+ klingon {Wrong section}\n}\nMultiplayer_Setup {\n\
    + Federation {First}\n+ borg {Second}\n+ romulan {Third}\n\
    + Klingon {Fourth}\n+ klingon {Duplicate}\n+ Random {Any}\n}\n";

fn catalogue(labels: &str, module: bool, fourth: &str) -> (ContentDb, Races) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("sta64-sides-{}-{id}", std::process::id()));
    let path = root.join("Data/Mods/Trial");
    fs::create_dir_all(path.join("odf")).unwrap();
    let required = if module {
        "[Modules]\nrequired0=A1Compat\n"
    } else {
        ""
    };
    fs::write(
        path.join("info.ini"),
        format!("[Mod]\nStandalone=1\nAssetVersion=10000\n{required}"),
    )
    .unwrap();
    fs::write(path.join("label.map"), labels).unwrap();
    fs::write(
        path.join("odf/races.odf"),
        "numberOfRaces=6\nrace0=extra\nrace1=green\n\
        race2=four\nrace3=klingon\nrace4=one\nrace5=two\n",
    )
    .unwrap();
    for (stem, name) in [
        ("extra", "other"),
        ("green", "romulan"),
        ("one", "federation"),
        ("two", "borg"),
    ] {
        fs::write(
            path.join(format!("odf/{stem}.odf")),
            format!("name={name}\ninterfaceConfiguration=main.cfg\n"),
        )
        .unwrap();
    }
    fs::write(path.join("odf/klingon.odf"), "name=neutral\n").unwrap();
    fs::write(
        path.join("odf/four.odf"),
        format!("name={fourth}\ndisplayName=Different\nstandardUnits1=station\n"),
    )
    .unwrap();
    let vfs = Vfs::mount_install(&root, Some("Trial")).unwrap();
    let index = OdfIndex::build(&vfs).0;
    let db = ContentDb::load(&vfs, &index).unwrap().0;
    let races = Races::load(&vfs, &index).0;
    fs::remove_dir_all(root).unwrap();
    (db, races)
}

#[test]
fn ordered_controls_match_by_name_even_without_an_interface() {
    let (db, races) = catalogue(LABELS, false, "Klingon");
    assert_eq!(db.profile(), Profile::Sta1Classic);
    assert_eq!(
        skirmish_races(&races, &db),
        ["federation", "borg", "romulan", "klingon"]
    );
    assert_eq!(races.original_side_caption("KLINGON"), Some("Fourth"));
    assert_eq!(races.original_side_caption("other"), None);
    assert_eq!(races.original_random_caption(), Some("Any"));
    let selected = races.get_playable("KLINGON").unwrap();
    assert_eq!(selected.stem, "four");
    assert_eq!(selected.display_key.as_deref(), Some("Different"));
    assert_eq!(races.get("klingon").unwrap().name, "neutral");
    assert!(races.get_playable("other").is_some());
    assert!(races.get_playable("neutral").is_none());
}

#[test]
fn a_required_bridge_or_an_incomplete_custom_roster_keeps_extended_choices() {
    for (table, compat, name) in [
        (LABELS, true, "klingon"),
        ("", false, "klingon"),
        (LABELS, false, "other_faction"),
    ] {
        let (db, races) = catalogue(table, compat, name);
        assert_eq!(
            skirmish_races(&races, &db),
            ["other", "romulan", "federation", "borg"]
        );
        assert_eq!(races.original_random_caption(), None);
    }
}

#[test]
fn omitted_and_blank_controls_keep_their_distinct_positions() {
    let table = "multiplayer_setup {\n+ kick {Prior}\n+ borg {}\n+ klingon {Last}\n}\n";
    let (db, races) = catalogue(table, false, "klingon");
    assert_eq!(
        skirmish_races(&races, &db),
        ["federation", "borg", "romulan", "klingon"]
    );
    assert_eq!(races.original_side_caption("federation"), Some("Prior"));
    assert_eq!(races.original_side_caption("borg"), Some(""));
    assert_eq!(races.original_side_caption("romulan"), Some(""));
    assert_eq!(races.original_side_caption("klingon"), Some("Last"));
    assert_eq!(races.original_random_caption(), Some("Last"));
    assert!(
        sta_content::LabelMap::parse(table)
            .get_in("multiplayer_setup", "borg")
            .is_empty()
    );
}
