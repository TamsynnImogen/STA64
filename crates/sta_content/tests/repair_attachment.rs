//! Authored SOD fixtures for repair attachment geometry; no game files.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sta_content::{ContentDb, Fixed, OdfIndex, Profile, RepairAttachment, UnitDef, Vec3, Warning};
use sta_vfs::Vfs;

static NEXT: AtomicU64 = AtomicU64::new(0);
const GLB: &[u8] = include_bytes!("../../../fixtures/models/fx_cruiser.glb");
const ROOT: [f32; 12] = [
    0.0, 1.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 10.0, 20.0, 30.0,
];
const DOCK: [f32; 12] = [2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 4.0, 1.0, 2.0, 3.0];

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("sta_repair_attachment_{}_{id}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, path: &str, data: &[u8]) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, data).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn text(bytes: &mut Vec<u8>, s: &str) {
    bytes.extend_from_slice(&(s.len() as u16).to_le_bytes());
    bytes.extend_from_slice(s.as_bytes());
}

fn sod(root: [f32; 12], dock: [f32; 12]) -> Vec<u8> {
    let mut bytes = b"Storm3D_SW".to_vec();
    bytes.extend_from_slice(&1.93f32.to_le_bytes());
    bytes.extend_from_slice(&0u16.to_le_bytes()); // lighting materials
    bytes.extend_from_slice(&2u16.to_le_bytes()); // null nodes
    for (name, parent, matrix) in [("root", "", root), ("RepairDock", "root", dock)] {
        bytes.extend_from_slice(&0u16.to_le_bytes());
        text(&mut bytes, name);
        text(&mut bytes, parent);
        for value in matrix {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes.extend_from_slice(&0u16.to_le_bytes()); // channels
    bytes.extend_from_slice(&0u16.to_le_bytes()); // animation references
    bytes
}

fn mount(fixtures: &[&Fixture]) -> Vfs {
    let mut vfs = Vfs::default();
    for (i, fixture) in fixtures.iter().enumerate() {
        vfs.push_dir(format!("layer{i}"), fixture.0.clone())
            .unwrap();
    }
    vfs
}

fn load(vfs: &Vfs) -> (ContentDb, Vec<Warning>) {
    let (index, _) = OdfIndex::build(vfs);
    let (db, warnings) = ContentDb::load_as(vfs, Profile::Native, &index).unwrap();
    // These isolated fixtures intentionally have no skirmish tech tree.
    (
        db,
        warnings.into_iter().filter(|w| w.file != "tech1").collect(),
    )
}

fn unit(db: &ContentDb) -> &UnitDef {
    db.unit(db.key("ship").unwrap()).unwrap()
}

fn fx(n: f64) -> Fixed {
    Fixed::from_f64(n)
}

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 {
        x: fx(x),
        y: fx(y),
        z: fx(z),
    }
}

fn fixture(odf: &str, model: Option<&[u8]>) -> Fixture {
    let f = Fixture::new();
    f.write("odf/ship.odf", odf.as_bytes());
    if let Some(model) = model {
        f.write("sod/fx_ship.sod", model);
    }
    f
}

fn odf(key: &str, scale: f32) -> String {
    format!("classLabel = craft\nunitName = Ship\nbasename = fx_ship\nScaleSOD = {scale}\n{key}")
}

#[test]
fn composed_full_transform_preserves_y_rotation_and_nonuniform_basis() {
    let model = sod(ROOT, DOCK);
    let f = fixture(&odf("repairHardpoint = REPAIRDOCK\n", 7.0), Some(&model));
    let (db, warnings) = load(&mount(&[&f]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(unit(&db).scale, fx(7.0));
    assert_eq!(
        unit(&db).repair_attachment,
        Some(RepairAttachment {
            origin: v(6.0, 21.0, 33.0),
            axes: [v(0.0, 2.0, 0.0), v(-6.0, 0.0, 0.0), v(0.0, 0.0, 4.0)],
        })
    );
    let f2 = fixture(&odf("repairHardpoint = RepairDock\n", 1.0), Some(&model));
    assert_eq!(
        unit(&load(&mount(&[&f2])).0).repair_attachment,
        unit(&db).repair_attachment,
        "external ScaleSOD stays separate"
    );
    let root = fixture(&odf("repairHardpoint = root\n", 1.0), Some(&model));
    assert_eq!(
        unit(&load(&mount(&[&root])).0)
            .repair_attachment
            .unwrap()
            .origin,
        v(10.0, 20.0, 30.0)
    );
}

#[test]
fn missing_node_warns_but_absent_key_or_unreadable_model_stays_quiet() {
    let model = sod(ROOT, DOCK);
    let absent = fixture(&odf("", 1.0), Some(&model));
    let (db, warnings) = load(&mount(&[&absent]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(unit(&db).repair_attachment, None);

    let missing_model = fixture(&odf("repairHardpoint = RepairDock\n", 1.0), None);
    let (db, warnings) = load(&mount(&[&missing_model]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(unit(&db).repair_attachment, None);

    let bad_model = fixture(
        &odf("repairHardpoint = RepairDock\n", 1.0),
        Some(b"not a sod"),
    );
    let (db, warnings) = load(&mount(&[&bad_model]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(unit(&db).repair_attachment, None);

    let missing_node = fixture(&odf("repairHardpoint = absent\n", 1.0), Some(&model));
    let (db, warnings) = load(&mount(&[&missing_node]));
    assert_eq!(unit(&db).repair_attachment, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("repairHardpoint absent"));
}

#[test]
fn invalid_matrix_warns_and_clears_attachment() {
    for value in [f32::INFINITY, 2147483648.0] {
        let mut dock = DOCK;
        dock[10] = value;
        let f = fixture(
            &odf("repairHardpoint = RepairDock\n", 1.0),
            Some(&sod(ROOT, dock)),
        );
        let (db, warnings) = load(&mount(&[&f]));
        assert_eq!(unit(&db).repair_attachment, None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].message.contains("unrepresentable transform"));
    }
    // Both source matrices are individually finite and in Fixed's range;
    // their composed basis exceeds it.
    let mut parent = ROOT;
    parent[0] = 1.0e6;
    let mut child = DOCK;
    child[0] = 1.0e6;
    let f = fixture(
        &odf("repairHardpoint = RepairDock\n", 1.0),
        Some(&sod(parent, child)),
    );
    let (db, warnings) = load(&mount(&[&f]));
    assert_eq!(unit(&db).repair_attachment, None);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("unrepresentable transform"));
}

#[test]
fn finite_degenerate_basis_is_retained_as_authored() {
    let mut dock = [0.0; 12];
    dock[9..12].copy_from_slice(&[1.0, 2.0, 3.0]);
    let f = fixture(
        &odf("repairHardpoint = RepairDock\n", 1.0),
        Some(&sod(ROOT, dock)),
    );
    let (db, warnings) = load(&mount(&[&f]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        unit(&db).repair_attachment,
        Some(RepairAttachment {
            origin: v(6.0, 21.0, 33.0),
            axes: [Vec3::ZERO; 3],
        })
    );
}

#[test]
fn recompute_clears_stale_attachment_and_render_override_cannot_replace_sod() {
    let model = sod(ROOT, DOCK);
    let base = fixture(&odf("repairHardpoint = RepairDock\n", 1.0), Some(&model));
    let (db, warnings) = load(&mount(&[&base]));
    assert!(warnings.is_empty(), "{warnings:?}");
    let initial = unit(&db).repair_attachment;
    let override_layer = Fixture::new();
    override_layer.write("sod/FX_SHIP.GLB", GLB);
    let (with_render, warnings) = load(&mount(&[&override_layer, &base]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(unit(&with_render).repair_attachment, initial);

    let no_model = fixture(&odf("repairHardpoint = RepairDock\n", 1.0), None);
    let (again, warnings) = db.with_launch_points_warned(&mount(&[&no_model]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(unit(&again).repair_attachment, None);
}

#[test]
fn repair_transform_changes_digest_without_radius_change_or_empty_hash_change() {
    assert_eq!(sta_content::fake::db().hash(), 0xfa43_a218_4cb5_05ab);
    let odf = odf("repairHardpoint = RepairDock\n", 1.0);
    let plain = fixture(&odf, None);
    let (empty, _) = load(&mount(&[&plain]));
    let base = fixture(&odf, Some(&sod(ROOT, DOCK)));
    let (first, _) = load(&mount(&[&base]));
    assert_ne!(empty.hash(), first.hash());
    for component in 0..12 {
        let mut changed = DOCK;
        changed[component] += 1.0;
        let variant = fixture(&odf, Some(&sod(ROOT, changed)));
        let (next, warnings) = load(&mount(&[&variant]));
        assert!(warnings.is_empty(), "component {component}: {warnings:?}");
        assert_eq!(
            unit(&first).radius,
            unit(&next).radius,
            "component {component}"
        );
        assert_ne!(first.hash(), next.hash(), "component {component}");
        assert_eq!(
            first.digest().first_difference(next.digest()).unwrap().key,
            "repair-geometry:ship",
            "component {component}"
        );
    }
}

#[test]
fn starbase_freight_dock_uses_the_build_node_only_when_no_dock_is_named() {
    fn station(profile: Profile, class: &str, keys: &str, model: Option<&[u8]>) -> ContentDb {
        let text = format!("classLabel = {class}\nunitName = Transfer\nScaleSOD = 2\n{keys}");
        let f = Fixture::new();
        f.write("odf/ship.odf", text.as_bytes());
        if let Some(model) = model {
            f.write("sod/ship.sod", model);
        }
        let vfs = mount(&[&f]);
        let (index, _) = OdfIndex::build(&vfs);
        ContentDb::load_as(&vfs, profile, &index).unwrap().0
    }

    let model = sod(ROOT, DOCK);
    let build = "buildHardpoint = RepairDock\n";
    for profile in Profile::ALL {
        let load =
            |dock: &str| station(profile, "starbase", &format!("{build}{dock}"), Some(&model));
        let base = load("");
        let explicit = load("dockingHardpoint = RepairDock");
        // A mining station never inherits the build node. Legacy games
        // resolve a missing dock on a readable model to the model origin.
        let mining = station(profile, "mining", build, Some(&model));
        let berth = unit(&mining).dock.as_ref().unwrap();
        let expected = (profile != Profile::Native).then_some("root");
        assert_eq!(berth.node.as_deref(), expected, "{profile:?}");
        assert_eq!(berth.offset, (Fixed::ZERO, Fixed::ZERO));
        assert_eq!(berth.height, Fixed::ZERO);
        let unreadable = station(profile, "mining", build, None);
        assert!(unit(&unreadable).dock.as_ref().unwrap().node.is_none());
        if profile == Profile::Sta1Classic {
            assert!(unit(&base).dock.is_none());
            assert!(unit(&explicit).dock.is_none());
            continue;
        }
        let point = unit(&base).dock.as_ref().unwrap();
        let selected = unit(&explicit).dock.as_ref().unwrap();
        assert_eq!(selected.offset, (fx(12.0), fx(66.0)), "{profile:?}");
        assert_eq!(selected.height, fx(42.0));
        if !profile.is_armada2() {
            assert!(point.node.is_none(), "{profile:?}");
            continue;
        }
        assert_eq!(point.node.as_deref(), Some("RepairDock"), "{profile:?}");
        assert_eq!(point.offset, selected.offset);
        assert_eq!(point.height, selected.height);
        assert_eq!(point.dir, selected.dir);
        assert_eq!(base.hash(), explicit.hash());

        let root = load("dockingHardpoint = root");
        let missing = load("dockingHardpoint = Missing");
        let fallback = unit(&missing).dock.as_ref().unwrap();
        assert_eq!(fallback.node.as_deref(), Some("root"));
        assert_eq!(fallback.offset, (Fixed::ZERO, Fixed::ZERO));
        assert_eq!(fallback.height, Fixed::ZERO);
        assert_eq!(root.hash(), missing.hash());
        assert_ne!(base.hash(), missing.hash());
        let mut rotated = DOCK;
        rotated[8] = 0.0;
        rotated[6] = 4.0;
        rotated[7] = 2.0;
        rotated[11] = -5.0;
        let other = station(profile, "starbase", build, Some(&sod(ROOT, rotated)));
        let other_point = unit(&other).dock.as_ref().unwrap();
        assert_eq!(other_point.offset, (fx(12.0), fx(50.0)));
        assert_eq!(other_point.dir, (fx(-1.0), Fixed::ZERO));
        assert_ne!(base.hash(), other.hash());

        let unreadable = station(profile, "starbase", build, None);
        assert!(unit(&unreadable).dock.as_ref().unwrap().node.is_none());
    }
}
