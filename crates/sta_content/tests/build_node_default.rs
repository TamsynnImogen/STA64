//! Build node defaults (every original game): an absent `buildHardpoint` tries the engine's default
//! node, and a node the model lacks (or an empty value) puts new units ahead of the producer,
//! not at its centre. Synthetic fixtures only.

use std::path::PathBuf;

use sta_content::{ContentDb, Fixed, LaunchPoint, OdfIndex, Profile};
use sta_vfs::Vfs;

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const ORIGINALS: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn s(out: &mut Vec<u8>, t: &str) {
    out.extend_from_slice(&(t.len() as u16).to_le_bytes());
    out.extend_from_slice(t.as_bytes());
}
fn f(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn h(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A minimal SOD 1.93: a root node, a one-triangle mesh and one null node per `(name, z)`.
fn sod(nodes: &[(&str, f32)]) -> Vec<u8> {
    let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    let mut d = b"Storm3D_SW".to_vec();
    f(&mut d, 1.93);
    h(&mut d, 1);
    s(&mut d, "team");
    for _ in 0..10 {
        f(&mut d, 0.5);
    }
    d.push(2);
    d.push(1);
    h(&mut d, 2 + nodes.len() as u16);
    h(&mut d, 0);
    s(&mut d, "root");
    s(&mut d, "");
    identity.iter().for_each(|v| f(&mut d, *v));
    for (name, z) in nodes {
        h(&mut d, 0);
        s(&mut d, name);
        s(&mut d, "root");
        let mut m = identity;
        m[11] = *z;
        m.iter().for_each(|v| f(&mut d, *v));
    }
    h(&mut d, 1);
    s(&mut d, "hull");
    s(&mut d, "ROOT");
    identity.iter().for_each(|v| f(&mut d, *v));
    s(&mut d, "opaque");
    d.extend_from_slice(&4u32.to_le_bytes());
    d.extend_from_slice(&1u32.to_le_bytes());
    s(&mut d, "fhull");
    d.extend_from_slice(&0u32.to_le_bytes());
    s(&mut d, "");
    h(&mut d, 0);
    h(&mut d, 3);
    h(&mut d, 2);
    h(&mut d, 1);
    for p in [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]] {
        p.iter().for_each(|c| f(&mut d, *c));
    }
    for t in [[0.0, 0.0], [1.0, 1.0]] {
        t.iter().for_each(|c| f(&mut d, *c));
    }
    h(&mut d, 1);
    s(&mut d, "team");
    for (p, t) in [(0, 0), (1, 1), (2, 0)] {
        h(&mut d, p);
        h(&mut d, t);
    }
    d.push(1);
    h(&mut d, 0);
    h(&mut d, 0);
    h(&mut d, 0);
    d
}

/// The yard's launch point and class radius (the build fallback measures by it), from a yard with `key` (a whole ODF line, or none) and a
/// model with the given null nodes.
fn yard(tag: &str, profile: Profile, key: &str, nodes: &[(&str, f32)]) -> (LaunchPoint, Fixed) {
    let dir: PathBuf = std::env::temp_dir().join(format!("sta_build_node_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("odf")).unwrap();
    std::fs::create_dir_all(dir.join("sod")).unwrap();
    let class = if profile == Profile::Sta1Classic { "starbase" } else { "shipyard" };
    let odf = format!(
        "classLabel = \"{class}\"\nunitName = \"Yard\"\nbasename = \"fx_yard\"\nScaleSOD = 2.0\nbuildItem0 = \"fship\"\n{key}\n"
    );
    std::fs::write(dir.join("odf/yard.odf"), odf).unwrap();
    std::fs::write(dir.join("odf/fship.odf"), format!("classLabel = \"{}\"\nunitName = \"Ship\"\n", if profile == Profile::Sta1Classic { "wingman" } else { "craft" })).unwrap();
    std::fs::write(dir.join("sod/fx_yard.sod"), sod(nodes)).unwrap();
    let mut vfs = Vfs::default();
    vfs.push_dir("l0".into(), dir.clone()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, profile, &index).unwrap();
    let u = db.unit(db.key("yard").unwrap()).unwrap();
    let out = (u.launch.clone().unwrap_or_else(|| panic!("{profile:?}: no launch point, list {:?}", u.build.list)), u.class_radius());
    let _ = std::fs::remove_dir_all(dir);
    out
}

fn ahead(l: &LaunchPoint, radius: Fixed) {
    assert!(radius > Fixed::ZERO);
    assert_eq!(l.node, None);
    assert_eq!(l.offset.0, Fixed::ZERO);
    assert!((l.offset.1.to_f32() - 1.5 * radius.to_f32()).abs() < 0.05, "{l:?} radius {radius:?}");
    assert_eq!(l.dir, (Fixed::ZERO, Fixed::ONE));
    assert!(l.clear >= l.offset.1);
}

fn centre(l: &LaunchPoint) {
    assert_eq!(l.node, None);
    assert_eq!(l.offset, (Fixed::ZERO, Fixed::ZERO));
    assert_eq!(l.dir, (Fixed::ZERO, Fixed::ONE));
}

#[test]
fn absent_key_tries_the_default_node() {
    for p in ORIGINALS {
        let (l, _) = yard("default", p, "", &[("hp01", 50.0), ("hp02", 70.0)]);
        assert_eq!(l.node.as_deref(), Some("hp01"), "{p:?}");
        assert_eq!(l.offset, (Fixed::ZERO, Fixed::from_int(100)), "{p:?}");
    }
}

#[test]
fn a_named_node_still_wins_over_the_default() {
    for p in ORIGINALS {
        let (l, _) = yard("named", p, "buildHardpoint = \"hp02\"", &[("hp01", 50.0), ("hp02", 70.0)]);
        assert_eq!(l.node.as_deref(), Some("hp02"), "{p:?}");
        assert_eq!(l.offset.1, Fixed::from_int(140), "{p:?}");
    }
}

#[test]
fn a_missing_default_node_puts_the_unit_ahead() {
    for p in ORIGINALS {
        let (l, r) = yard("nodefault", p, "", &[("hp02", 70.0)]);
        ahead(&l, r);
    }
}

#[test]
fn a_named_node_the_model_lacks_puts_the_unit_ahead() {
    for p in ORIGINALS {
        let (l, r) = yard("missing", p, "buildHardpoint = \"hp99\"", &[("hp01", 50.0)]);
        ahead(&l, r);
    }
}

#[test]
fn an_empty_value_puts_the_unit_ahead_even_with_the_default_node() {
    for p in ORIGINALS {
        let (l, r) = yard("empty", p, "buildHardpoint = \"\"", &[("hp01", 50.0)]);
        ahead(&l, r);
    }
}

#[test]
fn native_keeps_the_centre_fallback() {
    let p = Profile::Native;
    centre(&yard("n_absent", p, "", &[("hp01", 50.0)]).0);
    centre(&yard("n_missing", p, "buildHardpoint = \"hp99\"", &[("hp01", 50.0)]).0);
    centre(&yard("n_empty", p, "buildHardpoint = \"\"", &[("hp01", 50.0)]).0);
    let (l, _) = yard("n_named", p, "buildHardpoint = \"hp01\"", &[("hp01", 50.0)]);
    assert_eq!(l.node.as_deref(), Some("hp01"));
}

/// The class sphere centre height of a station of `class` with `extra` ODF lines, on the model of
/// [`sod`] (one triangle from height 0 to 10) at `ScaleSOD` 2.
fn sphere_centre_height(tag: &str, profile: Profile, class: &str, extra: &str) -> Option<Fixed> {
    let dir: PathBuf = std::env::temp_dir().join(format!("sta_rally_height_{}_{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("odf")).unwrap();
    std::fs::create_dir_all(dir.join("sod")).unwrap();
    let odf = format!("classLabel = \"{class}\"\nunitName = \"Station\"\nbasename = \"fx_station\"\nScaleSOD = 2.0\n{extra}\n");
    std::fs::write(dir.join("odf/station.odf"), odf).unwrap();
    std::fs::write(dir.join("odf/fship.odf"), "classLabel = \"craft\"\nunitName = \"Ship\"\n").unwrap();
    std::fs::write(dir.join("sod/fx_station.sod"), sod(&[])).unwrap();
    let mut vfs = Vfs::default();
    vfs.push_dir("l0".into(), dir.clone()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, profile, &index).unwrap();
    let out = db.key("station").and_then(|key| db.unit(key)).map(|u| u.sphere_centre_height);
    let _ = std::fs::remove_dir_all(dir);
    out
}

/// Every default rally of the Armada II family, a yard's or a trading station's, starts from the
/// model's sphere centre, so a trading station without a build list rallies at the same height as
/// a yard on the same model (read from the executable, static). Native and Armada I set none.
#[test]
fn a_trading_station_without_a_build_list_rallies_at_its_sphere_centre() {
    for p in A2_FAMILY {
        let yard = sphere_centre_height("yard", p, "shipyard", "buildItem0 = \"fship\"");
        assert_eq!(yard, Some(Fixed::from_int(10)), "{p:?}: a yard");
        assert_eq!(sphere_centre_height("trade", p, "trading_station", ""), yard, "{p:?}: a trading station");
    }
    for p in [Profile::Native, Profile::Sta1Classic] {
        assert_eq!(sphere_centre_height("n_trade", p, "trading_station", "").unwrap_or_default(), Fixed::ZERO, "{p:?}");
    }
}

#[test]
fn refit_policy_follows_mounted_class_inheritance_and_selected_modules() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("sta_refit_mount_{}", std::process::id()));
    let root = dir.join("Data");
    fs::create_dir_all(root.join("odf")).unwrap();
    fs::create_dir_all(root.join("sod")).unwrap();
    for (name, text) in [
        ("frame", "classLabel = \"craft\"\nrefitItem0 = \"other\"\nrefitItem15 = \"last\"\nrefitItem16 = \"other\"\n"),
        ("source", "#include \"frame.odf\"\nrefitItem0 = \"last\"\n"),
        ("other", "classLabel = \"craft\"\n"), ("last", "classLabel = \"craft\"\n"),
        ("works", "classLabel = \"shipyard\"\nbaseName = \"dockmodel\"\nbuildHardpoint = \"berth\"\nrefitHardpoint = \"Berth\"\n"),
        ("wrong", "#include \"works.odf\"\nrefitHardpoint = \"other\"\n"),
    ] { fs::write(root.join("odf").join(format!("{name}.odf")), text).unwrap(); }
    fs::write(root.join("sod/dockmodel.sod"), sod(&[("berth", 22.0)])).unwrap();
    let load = |profile, info: &str| {
        // The Armada I class table uses wingman for a ship.
        if profile == Profile::Sta1Classic {
            let frame = root.join("odf/frame.odf");
            fs::write(&frame, fs::read_to_string(&frame).unwrap().replace("craft", "wingman")).unwrap();
        }
        fs::write(root.join("info.ini"), info).unwrap();
        let vfs = Vfs::mount_install(&dir, None).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        ContentDb::load_as(&vfs, profile, &index).unwrap().0
    };
    let selected = "[modules]\nactive0=A2FORefitYards\nactive1=A2FOHybridBuild\nactive2=A2FOFeaturePack\n";
    let on = load(Profile::Fo4, selected);
    let source = on.unit(on.key("source").unwrap()).unwrap();
    assert_eq!(source.refit_items.iter().map(|i| i.odf.as_str()).collect::<Vec<_>>(), ["last"]);
    let yard = on.unit(on.key("works").unwrap()).unwrap();
    assert!(yard.refit_yard);
    assert_eq!(yard.launch.as_ref().and_then(|p| p.node.as_deref()), Some("berth"));
    assert!(!on.unit(on.key("wrong").unwrap()).unwrap().refit_yard);
    for off in [load(Profile::Fo4, "[modules]\n"), load(Profile::Sta1Classic, selected)] {
        assert!(off.unit(off.key("source").unwrap()).unwrap().refit_items.is_empty());
        assert!(!off.key("works").and_then(|key| off.unit(key)).is_some_and(|u| u.refit_yard));
        assert_ne!(on.digest(), off.digest());
    }
    fs::remove_dir_all(dir).unwrap();
}
