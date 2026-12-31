//! `ContentDb::load` mounts the skirmish tech tree (`tech1`) of a layered
//! vfs built in a temp dir: the top-most layer's file wins (a mod's `.tt`
//! over the base's `.xml`), includes resolve, and a missing or empty tree
//! leaves building ungated with a warning.

use std::fs;
use std::path::{Path, PathBuf};

use sta_content::{Availability, ContentDb, OdfIndex, Owned, Profile, Warning};
use sta_vfs::Vfs;

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sta64-techtree-load-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

const ODFS: &[(&str, &str)] = &[
    ("fbase", "[GameObjectClass]\nclassLabel = \"shipyard\"\nunitName = \"Starbase\"\nbuilditem1 = \"fyard\"\nbuilditem2 = \"fcruiser\"\n"),
    ("fyard", "[GameObjectClass]\nclassLabel = \"shipyard\"\nunitName = \"Yard\"\nbuilditem1 = \"fcruiser\"\n"),
    ("fcruiser", "[GameObjectClass]\nclassLabel = \"craft\"\nunitName = \"Cruiser\"\n"),
];

fn layer(tag: &str, files: &[(&str, &str)], odfs: bool) -> PathBuf {
    let d = scratch(tag);
    if odfs {
        for (n, t) in ODFS {
            put(&d, &format!("odf/{n}.odf"), t);
        }
    }
    for (p, t) in files {
        put(&d, p, t);
    }
    d
}

fn load(layers: &[(&str, &PathBuf)]) -> (ContentDb, Vec<Warning>) {
    let mut vfs = Vfs::default();
    for (n, d) in layers {
        vfs.push_dir((*n).to_owned(), (*d).clone()).unwrap();
    }
    let (index, _) = OdfIndex::build(&vfs);
    ContentDb::load_as(&vfs, Profile::Fo4, &index).unwrap()
}

fn start_options(db: &ContentDb) -> Vec<(String, bool)> {
    let tree = db.tech_tree().unwrap();
    let owned = Owned::new("unitedfederation").with("fbase", 1);
    tree.build_options(db, "fbase", &owned, false).into_iter().map(|o| (o.def.odf.clone(), matches!(o.availability, Availability::Available))).collect()
}

#[test]
fn a_tt_with_an_include_gates_the_start_station() {
    let base = layer(
        "tt",
        &[
            ("techtree/tech1.tt", "#include base.tt\nfcruiser 1 fyard\n"),
            ("techtree/base.tt", "fbase 0\nfyard 1 fbase\nfcruiser 1 fyard\n"),
        ],
        true,
    );
    let (db, warnings) = load(&[("base", &base)]);
    let tree = db.tech_tree().expect("tech1.tt loaded");
    assert_eq!(tree.files().len(), 2, "tech1.tt and its include");
    assert!(warnings.iter().all(|w| !w.message.contains("not gated")), "{warnings:?}");
    assert_eq!(start_options(&db), [("fyard".to_owned(), true), ("fcruiser".to_owned(), false)]);
    // The tree is part of the hash.
    let (bare, _) = load(&[("base", &layer("tt-bare", &[], true))]);
    assert_ne!(db.hash(), bare.hash());
}

#[test]
fn the_topmost_layer_decides_and_xml_beats_tt_within_a_layer() {
    let base = layer(
        "base",
        &[
            ("techtree/tech1.xml", "<techtree><object ODF=\"fbase.odf\"/><object ODF=\"fyard.odf\"/></techtree>"),
            ("techtree/tech1.tt", "fcruiser 0\n"),
        ],
        true,
    );
    let (db, _) = load(&[("base", &base)]);
    assert!(db.tech_tree().unwrap().entry("fyard").is_some(), "the .xml, not the .tt");
    assert!(db.tech_tree().unwrap().entry("fcruiser").is_none());

    let modl = layer("mod", &[("techtree/tech1.tt", "fcruiser 0\n")], false);
    let (db, _) = load(&[("mod", &modl), ("base", &base)]);
    let tree = db.tech_tree().unwrap();
    assert!(tree.entry("fcruiser").is_some() && tree.entry("fyard").is_none(), "the mod's .tt over the base's .xml");
}

#[test]
fn no_tree_means_no_gating_and_a_warning() {
    let base = layer("none", &[], true);
    let (db, warnings) = load(&[("base", &base)]);
    assert!(db.tech_tree().is_none());
    assert!(warnings.iter().any(|w| w.message.contains("no tech tree found")), "{warnings:?}");
}

#[test]
fn an_empty_or_malformed_tree_is_dropped_with_warnings() {
    let base = layer("bad", &[("techtree/tech1.xml", "<techtree><object ODF=")], true);
    let (db, warnings) = load(&[("base", &base)]);
    assert!(db.tech_tree().is_none());
    assert!(warnings.iter().any(|w| w.message.contains("not gated")), "{warnings:?}");
}

#[test]
fn a_malformed_include_leaves_no_partial_default_tree() {
    let base = layer(
        "bad-include",
        &[
            ("techtree/tech1.xml", "<techtree><object ODF='fyard'/><include File='broken.xml'/></techtree>"),
            ("techtree/broken.xml", "<techtree><object ODF='fcruiser'></techtree>"),
        ],
        true,
    );
    let (db, warnings) = load(&[("base", &base)]);
    assert!(db.tech_tree().is_none());
    assert!(warnings.iter().any(|w| w.file == "broken.xml" && w.message.contains("malformed xml")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.message.contains("not gated")), "{warnings:?}");
}

#[test]
fn bad_xml_attribute_identifies_the_source_and_preserves_the_actual_rules() {
    let root = layer("attribute", &[
        ("techtree/tech1.xml", "<techtree>\n<object ODF='fcruiser>\n<requirement race='test'/></object></techtree>"),
        ("techtree/outer.xml", "<techtree><object ODF='fcruiser'/><include File='tech1.xml'/></techtree>"),
        ("techtree/valid.tt", "fbase 0\nfyard 1 fbase\nfcruiser 1 fyard\n"),
    ], true);
    let mut vfs = Vfs::default();
    vfs.push_dir("fixture".into(), root).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (db, warnings) = ContentDb::load_as(&vfs, profile, &index).unwrap();
        assert!(db.tech_tree().is_none());
        assert!(warnings.iter().any(|w| w.file == "tech1.xml"
            && w.message.contains("line 2:") && w.message.contains("ODF")), "{warnings:?}");
        let (next, w) = db.with_map_tech_tree(&vfs, "tech1.xml");
        assert!(next.is_none());
        assert!(w[0].message.contains("no tech tree is active"), "{w:?}");
        let select = || db.with_map_tech_tree(&vfs, "valid.tt").0.expect("valid alternate");
        let active = select();
        let (next, w) = active.with_map_tech_tree(&vfs, "outer.xml");
        if profile == Profile::Fo3 {
            assert!(next.is_none());
            assert_eq!(w[0].file, "outer.xml");
            for part in ["tech1.xml", "line 2:", "ODF", "current tree stays"] {
                assert!(w[0].message.contains(part), "{w:?}");
            }
        } else {
            let kept = next.expect("the caller had a complete rule before its include");
            assert_eq!(kept.tech_tree().unwrap().len(), 1);
            assert!(kept.tech_tree().unwrap().entry("fcruiser").is_some());
            assert!(w.iter().any(|w| w.file == "tech1.xml" && w.message.contains("line 2:")
                && w.message.contains("stopped")), "{w:?}");
        }
        assert_ne!(db.digest(), active.digest());
        assert_eq!(active.digest(), select().digest());
        let tree = active.tech_tree().unwrap();
        let base = Owned::new("test").with("fbase", 1);
        for (owned, allowed) in [(base.clone(), false), (base.with("fyard", 1), true)] {
            assert_eq!(tree.availability_for_builder(&active, "fcruiser", "fbase", &owned, false).is_available(), allowed);
            assert_eq!(tree.allows_ai_build(&active, "fcruiser", "fbase", &owned, false), allowed);
        }
    }
}

#[test]
fn hook_keeps_complete_rules_before_an_unclosed_xml_object_attribute() {
    let complete = "<object ODF='fbase'/><object ODF='fyard'><requirement><obj>fbase</obj></requirement></object>";
    let broken = "<object ODF='fcruiser>\n<requirement race='test'/></object>";
    let later = "<object ODF='fcruiser'/>";
    let root = layer("prefix", &[
        ("techtree/tech1.xml", &format!("<techtree>{complete}\n{broken}\n{later}</techtree>")),
        ("techtree/expected.xml", &format!("<techtree>{complete}</techtree>")),
        ("techtree/part.xml", &format!("<techtree>{complete}\n{broken}</techtree>")),
        ("techtree/outer.xml", &format!("<techtree><include File='part.xml'/>{later}</techtree>")),
        ("techtree/whole.xml", &format!("<techtree>{complete}{later}</techtree>")),
        ("techtree/wrong.xml", &format!("<techtree>{complete}<object ODF='fcruiser'></techtree>")),
        ("techtree/nested.xml", &format!("<techtree>{complete}<object ODF='fcruiser'><requirement race='test>\n<obj id='x'/></requirement></object></techtree>")),
    ], true);
    let mut vfs = Vfs::default();
    vfs.push_dir("fixture".into(), root).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    for profile in Profile::ALL {
        let (db, warnings) = ContentDb::load_as(&vfs, profile, &index).unwrap();
        if !matches!(profile, Profile::FleetOps4 | Profile::Fo4) {
            assert!(db.tech_tree().is_none(), "{profile:?}");
            continue;
        }
        let tree = db.tech_tree().expect("complete rules in this document");
        assert!(warnings.iter().any(|w| w.file == "tech1.xml" && w.message.contains("line 2:")
            && w.message.contains("ODF") && w.message.contains("stopped")), "{warnings:?}");
        let owning = Owned::new("test").with("fbase", 1);
        for (item, stock, permitted) in [
            ("fyard", Owned::new("test"), false),
            ("fyard", owning.clone(), true),
            ("fcruiser", owning.clone(), false),
        ] {
            assert_eq!(tree.availability_for_builder(&db, item, "fbase", &stock, false).is_available(), permitted);
            assert_eq!(tree.allows_ai_build(&db, item, "fbase", &stock, false), permitted);
        }
        let select = |file| db.with_map_tech_tree(&vfs, file).0.expect("well-formed reference tree");
        assert_eq!(db.digest(), select("expected.xml").digest());
        let (outer, w) = db.with_map_tech_tree(&vfs, "outer.xml");
        let outer = outer.expect("resume the including file");
        assert!(w.iter().any(|w| w.file == "part.xml" && w.message.contains("stopped")), "{w:?}");
        assert_eq!(outer.digest(), select("whole.xml").digest());
        assert_ne!(db.digest(), outer.digest());
        assert!(outer.tech_tree().unwrap().allows_ai_build(&outer, "fcruiser", "fbase", &owning, false));
        for file in ["wrong.xml", "nested.xml"] {
            let (next, w) = db.with_map_tech_tree(&vfs, file);
            assert!(next.is_none() && w[0].message.contains("current tree stays"), "{profile:?} {file}: {w:?}");
        }
    }
}

#[test]
fn commented_prerequisites_gate_player_and_ai_identically_to_plain_text() {
    let plain = layer("plain-rows", &[("techtree/tech1.tt", "fbase 0\nfyard 1 fbase\nfcruiser 2 fbase fyard\n")], true);
    let annotated = layer("hash-rows", &[("techtree/tech1.tt",
        "fbase 0#start\r\nfyard 1 fbase # build at home\r\nfcruiser 2 fbase fyard # includes a fake.odf\r\n")], true);
    for profile in Profile::ALL {
        let read = |dir: &Path| {
            let mut vfs = Vfs::default();
            vfs.push_dir("fixture".into(), dir.to_owned()).unwrap();
            let (index, _) = OdfIndex::build(&vfs);
            ContentDb::load_as(&vfs, profile, &index).unwrap().0
        };
        let db = read(&annotated);
        let tree = db.tech_tree().unwrap();
        assert_eq!(tree.prerequisites("fcruiser"), ["fbase", "fyard"], "{profile:?}");
        let reference = read(&plain);
        // A profile can omit an unavailable option or show it disabled.
        assert_eq!(start_options(&db), start_options(&reference), "{profile:?}");
        let base = Owned::new("unitedfederation").with("fbase", 1);
        assert!(!tree.availability_for_builder(&db, "fcruiser", "fbase", &base, false).is_available());
        assert!(!tree.allows_ai_build(&db, "fcruiser", "fbase", &base, false));
        let ready = base.with("fyard", 1);
        assert!(tree.allows_ai_build(&db, "fcruiser", "fbase", &ready, false));
        assert!(tree.availability_for_builder(&db, "fcruiser", "fbase", &ready, false).is_available());
        assert_eq!(db.digest(), reference.digest(), "{profile:?}");
    }
}

#[test]
fn commented_self_include_keeps_parent_and_child_rows() {
    let child = layer("hash-child", &[("techtree/tech1.tt",
        include_str!("../../../tools/testbed/fixtures/technology/STA64Testbed_TextTree/techtree/tech1.tt"))], false);
    let parent = layer("hash-parent", &[("techtree/tech1.tt", "fbase 0\nfyard 1 fbase\n")], true);
    let (db, warnings) = load(&[("child", &child), ("parent", &parent)]);
    let tree = db.tech_tree().unwrap();
    assert!(tree.entry("fyard").is_some(), "{warnings:?}");
    assert_eq!(tree.prerequisites("tb_t_titan"), ["tb_t_yard2", "tb_t_research"]);
}
