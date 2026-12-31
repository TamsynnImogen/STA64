//! A map's `techTreeFilename` picks the game's tech tree (`ContentDb::with_map_tech_tree`),
//! over a synthetic mount with authored trees.

use std::fs;
use std::path::PathBuf;

use sta_content::{Availability, ContentDb, Owned, Profile, TechTree, UnitDef};
use sta_vfs::Vfs;

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn mount(name: &str) -> (Tmp, Vfs) {
    let d = std::env::temp_dir().join(format!("sta_maptt_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let w = |rel: &str, text: &str| {
        let p = d.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    w("Data/techtree/tech1.tt", "yard.odf 0\nship.odf 1 yard.odf\nbig.odf 1 yard.odf\n");
    w("Data/techtree/small.tt", "#include tech1.tt\nbig.odf -1\n");
    w("Data/techtree/empty.tt", "// nothing\n");
    w("Data/techtree/broken.xml", "<techtree><object ODF='ship'></techtree>");
    w("Data/techtree/partial.xml", "<techtree><object ODF='ship'/><include File='broken.xml'/></techtree>");
    w("Data/techtree/alternates.tt", "#include tech1.tt\nship 2 lab lab\nship 0\nyard -2\nbig -1\n");
    w("Data/techtree/fleet_flags.xml", r#"<techtree>
        <object ODF="off" buildPossible="-0.0"/>
        <object ODF="ship"><requirement><obj mustNotHave="-2.5">yard</obj></requirement></object>
        <object ODF="other" buildPossible="false"/>
        <object ODF="race_tag" race="other"/>
        <object ODF="race_gate" race="other"><requirement race="test"><obj>yard</obj></requirement></object>
        <object ODF="ghost_gate"><requirement><obj>yard</obj><obj>no_such_class</obj></requirement></object>
        </techtree>"#);
    w("Data/techtree/parallel.xml", r#"<techtree><object ODF="ship"/></techtree>"#);
    w("Data/techtree/parallel.tt", "ship.odf -1\n");
    w("Data/techtree/one.xml", r#"<techtree><object ODF="ship"/></techtree>"#);
    w("Data/techtree/two.tt", "ship.odf 0\n");
    w("Data/Mods/M/info.ini", "[mod]\n");
    let vfs = Vfs::mount_install(&d, Some("M")).unwrap();
    (Tmp(d), vfs)
}

fn base(vfs: &Vfs) -> ContentDb {
    let (t, _) = TechTree::from_vfs(vfs, "tech1").unwrap().unwrap();
    let mut b = ContentDb::builder().tech_tree(t);
    for n in ["yard", "ship", "big"] {
        b = b.unit(UnitDef::new(n, "craft"));
    }
    b.build().unwrap()
}

#[test]
fn the_named_tree_replaces_the_default_and_moves_the_digest() {
    let (_t, vfs) = mount("swap");
    let db = base(&vfs);
    assert!(!db.tech_tree().unwrap().entry("big").unwrap().withheld);
    let before = db.digest().clone();
    let (new, w) = db.with_map_tech_tree(&vfs, "small.tt");
    assert!(w.is_empty(), "{w:?}");
    let db = new.expect("swapped");
    assert!(db.tech_tree().unwrap().entry("big").unwrap().withheld);
    assert!(db.tech_tree().unwrap().is_text());
    assert_ne!(&before, db.digest());
}

#[test]
fn the_hook_uses_the_extension_even_when_the_other_tree_is_already_active() {
    let (_t, vfs) = mount("extensions");
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let db = ContentDb::builder().profile(profile).unit(UnitDef::new("ship", "craft")).build().unwrap();
        let load = |db: &ContentDb, file| {
            let (next, warnings) = db.with_map_tech_tree(&vfs, file);
            assert!(warnings.is_empty(), "{file}: {warnings:?}");
            next.unwrap()
        };
        let xml = load(&db, "parallel.xml");
        let text = load(&xml, "TECHTREE\\PARALLEL.TT");
        let state = Owned::new("test");
        assert!(xml.tech_tree().unwrap().availability("ship", &state).is_available());
        assert!(text.tech_tree().unwrap().is_text());
        assert_eq!(text.tech_tree().unwrap().availability("ship", &state), Availability::Withheld);
        assert_ne!(text.digest(), xml.digest());
        assert_eq!(load(&text, "parallel.xml").digest(), xml.digest());
        let (none, warnings) = text.with_map_tech_tree(&vfs, "parallel.TT");
        assert!(none.is_none() && warnings.is_empty());

        for file in ["one.tt", "two.xml", "parallel", "parallel.dat"] {
            let (none, warnings) = db.with_map_tech_tree(&vfs, file);
            assert!(none.is_none(), "{profile:?}: {file}");
            assert_eq!(warnings.len(), 1, "{file}: {warnings:?}");
            assert_eq!(warnings[0].file, file);
        }
    }
}

#[test]
fn the_same_default_empty_or_none_names_change_nothing() {
    let (_t, vfs) = mount("same");
    for name in ["tech1.tt", "TECH1.TT", "", "  ", "none", "None"] {
        let db = base(&vfs);
        let digest = db.digest().clone();
        let (new, w) = db.with_map_tech_tree(&vfs, name);
        assert!(w.is_empty(), "{name}: {w:?}");
        assert!(new.is_none(), "{name}");
        assert_eq!(&digest, base(&vfs).digest(), "{name}");
    }
}

#[test]
fn a_tree_the_install_lacks_or_without_entries_keeps_the_default_and_warns() {
    let (_t, vfs) = mount("missing");
    for name in ["gone.tt", "empty.tt"] {
        let db = base(&vfs);
        let digest = db.digest().clone();
        let (new, w) = db.with_map_tech_tree(&vfs, name);
        assert_eq!(w.len(), 1, "{name}: {w:?}");
        assert!(w[0].message.contains("current tree stays"), "{}", w[0].message);
        assert!(new.is_none(), "{name}");
        assert_eq!(&digest, base(&vfs).digest(), "{name}");
    }
}

#[test]
fn a_malformed_mounted_tree_cannot_publish_partial_build_permissions() {
    let (_tmp, vfs) = mount("broken");
    let error = TechTree::from_vfs(&vfs, "partial").unwrap_err().to_string();
    assert!(error.contains("broken.xml") && error.contains("malformed xml"), "{error}");

    let db = base(&vfs);
    let (overridden, warnings) = db.with_map_tech_tree(&vfs, "partial.xml");
    assert!(overridden.is_none());
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].message.contains("current tree stays"), "{warnings:?}");
    assert!(db.tech_tree().unwrap().entry("big").is_some());
}

/// A mission game's content is rebuilt from the same map name, so its digest is the live game's;
/// the default tree's digest differs, which a snapshot's content check refuses.
#[test]
fn rebuilding_the_content_from_the_map_gives_the_same_digest() {
    let (_t, vfs) = mount("reload");
    let live = base(&vfs).with_map_tech_tree(&vfs, "small.tt").0.unwrap();
    let reloaded = base(&vfs).with_map_tech_tree(&vfs, "small.tt").0.unwrap();
    assert_eq!(live.digest(), reloaded.digest());
    assert_ne!(live.digest(), base(&vfs).digest());
}

#[test]
fn fleet_ops_4_and_roots_text_trees_keep_alternatives_while_other_profiles_keep_the_last_row() {
    let (_tmp, vfs) = mount("alternates");
    let load = |profile| {
        let content = ContentDb::builder().profile(profile).build().unwrap();
        content.with_map_tech_tree(&vfs, "TECHTREE\\ALTERNATES.TT").0.unwrap()
    };
    let empty = Owned::new("test");
    let yard = Owned::new("test").with("yard", 1);
    let lab = Owned::new("test").with("lab", 1);

    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let fleet = load(profile);
        let tree = fleet.tech_tree().unwrap();
        assert_eq!(tree.prerequisites("ship"), ["yard", "lab"], "{profile:?}");
        assert!(!tree.availability("ship", &empty).is_available(), "{profile:?}");
        assert!(tree.availability("ship", &yard).is_available(), "{profile:?}");
        assert!(tree.availability("ship", &lab).is_available(), "{profile:?}");
        assert_eq!(tree.availability("yard", &yard), Availability::Withheld, "{profile:?}");
        assert!(tree.entry("yard").unwrap().dependency_build_possible, "{profile:?}");
        assert_eq!(tree.availability("big", &yard), Availability::Withheld, "{profile:?}");
        assert!(!tree.entry("big").unwrap().dependency_build_possible, "{profile:?}");
    }

    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Native] {
        let legacy = load(profile);
        let tree = legacy.tech_tree().unwrap();
        assert!(tree.prerequisites("ship").is_empty(), "{profile:?}");
        assert!(tree.availability("ship", &empty).is_available(), "{profile:?}");
    }
}

#[test]
fn fleet_ops_4_and_roots_map_xml_use_numeric_flags_requirement_race_and_drop_unknown_objects() {
    let (_tmp, vfs) = mount("fleet_flags");
    let load = |profile| {
        let mut db = ContentDb::builder().profile(profile);
        for n in ["yard", "ship", "off", "other", "race_tag", "race_gate", "ghost_gate"] {
            db = db.unit(UnitDef::new(n, "craft"));
        }
        db.build().unwrap().with_map_tech_tree(&vfs, "fleet_flags.xml").0.unwrap()
    };
    let empty = Owned::new("test");
    let with_yard = Owned::new("test").with("yard", 1);
    let foreign = Owned::new("other").with("yard", 1);
    // Fleet Operations 4 and Roots run the same hook reader (hook, static).
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let fleet = load(profile);
        let tree = fleet.tech_tree().unwrap();
        assert_eq!(tree.availability("off", &empty), Availability::Withheld, "{profile:?}");
        assert!(tree.availability("ship", &empty).is_available(), "{profile:?}");
        assert!(!tree.availability("ship", &with_yard).is_available(), "{profile:?}");
        assert_eq!(tree.availability("other", &empty), Availability::Withheld, "{profile:?}");
        assert!(tree.availability("race_tag", &empty).is_available(), "{profile:?}");
        assert!(tree.availability("race_gate", &with_yard).is_available(), "{profile:?}");
        assert!(!tree.availability("race_gate", &foreign).is_available(), "{profile:?}");
        // A requirement <obj> naming no class is not added to its requirement.
        assert_eq!(tree.prerequisites("ghost_gate"), ["yard"], "{profile:?}");
        assert!(tree.availability("ghost_gate", &with_yard).is_available(), "{profile:?}");
    }

    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::Native] {
        let db = load(profile);
        let tree = db.tech_tree().unwrap();
        assert!(tree.availability("off", &empty).is_available(), "{profile:?}");
        assert!(!tree.availability("ship", &empty).is_available(), "{profile:?}");
        assert!(tree.availability("ship", &with_yard).is_available(), "{profile:?}");
        assert!(!tree.availability("race_tag", &empty).is_available(), "{profile:?}");
        assert!(tree.availability("race_gate", &foreign).is_available(), "{profile:?}");
        assert!(!tree.availability("ghost_gate", &with_yard).is_available(), "{profile:?}");
    }
}
