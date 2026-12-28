//! Profile selection by `AssetVersion` and the legacy install heuristics.
//! Synthetic fixtures only; the installed-content checks are in
//! `profile_install.rs`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sta_content::{ContentDb, DetectStep, Detection, OdfIndex, Profile};
use sta_vfs::{Vfs, zfs};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("sta64-asset-version-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn zfs(&self) {
        let bytes = zfs::write(&[zfs::ZfsFile { name: "a.odf".into(), data: b"x".to_vec(), time: 0 }], 0x9466_279b).unwrap();
        self.file("Data/assets.zfs", bytes);
    }

    fn mount(&self, active_mod: Option<&str>) -> Vfs {
        Vfs::mount_install(&self.0, active_mod).unwrap()
    }

    fn detect(&self, active_mod: Option<&str>) -> Detection {
        Profile::detect_with_source(&self.mount(active_mod))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const ROOTS_BASE: &str = "[mod]\nName=Fleet Operations: Roots\nAssetVersion=50000\nstandalone=1\n";

fn mod_with(t: &Tmp, name: &str, info: &str) {
    t.file(&format!("Data/Mods/{name}/info.ini"), info);
}

fn layer_names(vfs: &Vfs) -> Vec<&str> {
    vfs.layers().iter().map(|l| l.name.as_str()).collect()
}

#[test]
fn asset_version_selects_each_behaviour_range() {
    for (value, expected) in [
        (10_000, Profile::Sta1Classic),
        (19_999, Profile::Sta1Classic),
        (20_000, Profile::Sta2Classic),
        (29_999, Profile::Sta2Classic),
        (30_000, Profile::Fo3),
        (30_205, Profile::Fo3),
        (39_999, Profile::Fo3),
        (40_000, Profile::FleetOps4),
        (49_999, Profile::FleetOps4),
        (50_000, Profile::Fo4),
        (59_999, Profile::Fo4),
        (60_000, Profile::Native),
        (u32::MAX, Profile::Native),
    ] {
        let t = Tmp::new();
        mod_with(&t, "M", &format!("[mod]\nName=Some Mod\nstandalone=1\nAssetVersion={value}\n"));
        let d = t.detect(Some("M"));
        assert_eq!((d.profile, d.step), (expected, DetectStep::AssetVersion), "{value}");
        assert_eq!(d.file.as_deref(), Some(t.0.join("Data/Mods/M/info.ini").as_path()));
        assert_eq!(d.detail, format!("AssetVersion = {value}"));
        assert!(d.warnings.is_empty(), "{value}: {:?}", d.warnings);
    }
}

#[test]
fn values_below_the_first_range_allow_fallback() {
    let t = Tmp::new();
    t.zfs();
    for value in [0, 9999] {
        t.file("Data/info.ini", format!("[mod]\nAssetVersion={value}\n"));
        let d = t.detect(None);
        assert_eq!((d.profile, d.step), (Profile::Sta1Classic, DetectStep::Zfs));
        assert!(d.warnings.is_empty());
    }
}

#[test]
fn asset_version_is_read_with_bom_crlf_quotes_case_and_inline_comments() {
    for body in [
        "\u{feff}[Mod]\r\nName=x\r\nAssetVersion = 50000\r\n",
        "[MOD]\nassetversion=\"50000\"\n",
        "[mod]\nASSETVERSION = ' 50000 '\n",
        "[mod]\nAssetVersion=50000 ; Fleet Ops 5.0\n",
        "[mod]\nAssetVersion=50000\nAssetVersion=30205\n",
    ] {
        let t = Tmp::new();
        t.file("Data/Mods/M/INFO.INI", body);
        let d = t.detect(Some("M"));
        assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::AssetVersion), "{body:?}");
    }
}

#[test]
fn a_child_inherits_the_asset_version_of_its_mod_parent_and_the_top_most_value_decides() {
    let t = Tmp::new();
    t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
    mod_with(&t, "Parent", "[mod]\nName=Parent\nstandalone=1\nAssetVersion=50000\n");
    mod_with(&t, "Child", "[mod]\nName=Child\nParentMod=Parent\n");
    let d = t.detect(Some("Child"));
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::AssetVersion));
    assert!(d.file.unwrap().ends_with("Parent/info.ini"), "the layer that states it");

    mod_with(&t, "Old", "[mod]\nName=Old\nParentMod=Parent\nAssetVersion=30205\n");
    let d = t.detect(Some("Old"));
    assert_eq!((d.profile, d.step), (Profile::Fo3, DetectStep::AssetVersion));
    assert!(d.file.unwrap().ends_with("Old/info.ini"));
    assert!(d.warnings.is_empty());

    mod_with(&t, "Child", "[mod]\nParentMod=Parent\nAssetVersion=broken\n");
    let d = t.detect(Some("Child"));
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::AssetVersion));
    assert_eq!(d.warnings.len(), 1);
}

#[test]
fn explicit_profile_beats_asset_version() {
    for (profile, expected) in [("Native", Profile::Native), ("Sta2Classic", Profile::Sta2Classic), ("Sta1Classic", Profile::Sta1Classic)] {
        let t = Tmp::new();
        mod_with(&t, "M", &format!("[mod]\nstandalone=1\nAssetVersion=50000\nProfile={profile}\n"));
        let d = t.detect(Some("M"));
        assert_eq!((d.profile, d.step), (expected, DetectStep::Explicit), "{profile} in info.ini");

        let t = Tmp::new();
        mod_with(&t, "M", "[mod]\nstandalone=1\nAssetVersion=50000\n");
        t.file("Data/Mods/M/manifest.toml", format!("[mod]\nid = \"m\"\nprofile = \"{profile}\"\n"));
        let d = t.detect(Some("M"));
        assert_eq!((d.profile, d.step), (expected, DetectStep::Explicit), "{profile} in manifest.toml");
        assert!(d.file.unwrap().ends_with("manifest.toml"));
    }
    let t = Tmp::new();
    t.file("Data/info.ini", "[mod]\nProfile=Sta2Classic\n");
    t.file("Data/manifest.toml", "[mod]\nid = \"base\"\nprofile = \"sta2classic\"\n");
    mod_with(&t, "M", "[mod]\nAssetVersion=50000\n");
    let d = t.detect(Some("M"));
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::AssetVersion));
    assert!(d.warnings.is_empty());

    t.file("Data/Mods/M/manifest.toml", "[mod]\nid = \"m\"\nprofile = \"fleetops4\"\n");
    mod_with(&t, "M", "[mod]\nProfile=sta1classic\nAssetVersion=40000\n");
    let d = t.detect(Some("M"));
    assert_eq!((d.profile, d.step), (Profile::FleetOps4, DetectStep::Explicit));
    assert!(d.warnings.is_empty());
}

#[test]
fn zfs_is_a_fallback_when_the_mount_does_not_declare_a_profile() {
    let t = Tmp::new();
    t.zfs();
    t.file("Data/packages.ini", "[FleetOps]\nVersion=3.2.7\n");
    let d = t.detect(None);
    assert_eq!((d.profile, d.step), (Profile::Sta1Classic, DetectStep::Zfs));

    t.file("Data/info.ini", ROOTS_BASE);
    mod_with(&t, "M", "[mod]\nAssetVersion=60000\n");
    let d = t.detect(Some("M"));
    assert_eq!((d.profile, d.step), (Profile::Native, DetectStep::AssetVersion));
}

// Host installation fallbacks.

#[test]
fn host_base_info_names_roots_for_a_mod_without_asset_version_and_is_not_mounted() {
    let t = Tmp::new();
    t.file("Data/info.ini", "[mod]\nName=Fleet Operations: Roots\n[Features]\nextra_resources=0\n");
    t.file("Data/odf/only_in_base.odf", "classLabel=\"wingman\"\n");
    mod_with(&t, "M", "[mod]\nName=Plain Standalone\nstandalone=1\n");

    let vfs = t.mount(Some("M"));
    assert_eq!(layer_names(&vfs), ["M"], "D6: base Data is not mounted under a standalone mod");
    let d = Profile::detect_with_source(&vfs);
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::HostBaseInfo));
    assert_eq!(d.file.as_deref(), Some(t.0.join("Data/info.ini").as_path()));
    assert!(d.warnings.is_empty());
    assert_eq!(layer_names(&vfs), ["M"], "detection did not change the layers");
    let (index, _) = OdfIndex::build(&vfs);
    assert!(index.get("only_in_base").is_none(), "base ODFs did not leak");
    assert!(sta_content::Overrides::from_vfs(&vfs).is_empty(), "base [Features] did not leak");

    // An add-on mod mounts over Data as before and detects the same way.
    mod_with(&t, "Addon", "[mod]\nName=Plain Addon\n");
    let vfs = t.mount(Some("Addon"));
    assert_eq!(layer_names(&vfs), ["Addon", "Data"]);
    assert_eq!(Profile::detect(&vfs), Profile::Fo4);
}

#[test]
fn host_base_info_not_naming_fo_changes_nothing() {
    let t = Tmp::new();
    t.file("Data/info.ini", "[mod]\nName=Stock Armada II\n");
    t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
    mod_with(&t, "Addon", "[mod]\nName=Plain Addon\n");
    let d = t.detect(Some("Addon"));
    assert_eq!((d.profile, d.step), (Profile::Sta2Classic, DetectStep::Heuristic));
}

const FO4_BASE: &str = "[mod]\nName=Some Total Conversion\nAssetVersion=40000\n";

/// Hosts by what their base `Data` declares; the last field is whether the host is Roots.
const HOSTS: [(&str, &str, &str, bool); 6] = [
    ("Roots", "Data/info.ini", ROOTS_BASE, true),
    ("Fleet Operations 4", "Data/info.ini", FO4_BASE, false),
    ("Fleet Operations 3", "Data/packages.ini", "[FleetOps]\nVersion=3.2.7\n", false),
    ("Armada II", "Data/info.ini", "[mod]\nAssetVersion=20101\n", false),
    ("Roots by name only", "Data/info.ini", "[mod]\nName=Fleet Operations: Roots\n", false),
    ("Roots number, other profile", "Data/info.ini", "[mod]\nAssetVersion=50000\nProfile=fleetops4\n", false),
];

#[test]
fn a_roots_host_runs_fleet_operations_ranges_with_its_own_rules() {
    // The profile of the range, and whether a Roots host overrides it.
    let ranges = [
        ([10_000, 19_999], Profile::Sta1Classic, false),
        ([20_000, 29_999], Profile::Sta2Classic, false),
        ([30_000, 39_999], Profile::Fo3, true),
        ([40_000, 49_999], Profile::FleetOps4, true),
        ([50_000, 59_999], Profile::Fo4, false),
        ([60_000, u32::MAX], Profile::Native, false),
    ];
    for (host, file, base, roots) in HOSTS {
        for (versions, declared, hosted) in ranges {
            for (version, standalone) in versions.into_iter().flat_map(|v| [(v, 0), (v, 1)]) {
                let case = format!("{host}, AssetVersion {version}, standalone {standalone}");
                let t = Tmp::new();
                t.file(file, base);
                mod_with(&t, "M", &format!("[mod]\nAssetVersion={version}\nstandalone={standalone}\n"));
                let d = t.detect(Some("M"));
                assert!(d.file.as_ref().is_some_and(|f| f.ends_with("M/info.ini")), "{case}: {d}");
                assert!(d.warnings.is_empty(), "{case}: {:?}", d.warnings);
                if roots && hosted {
                    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::RootsHost), "{case}");
                    assert_eq!(d.detail, format!("AssetVersion = {version}, host is Roots"));
                    let note = d.note.expect("a hint for the modder");
                    assert!(note.contains(&version.to_string()) && note.contains("AssetVersion=50000"), "{note}");
                } else {
                    assert_eq!((d.profile, d.step, d.note), (declared, DetectStep::AssetVersion, None), "{case}");
                }
            }
        }
    }
}

#[test]
fn an_explicit_profile_wins_in_a_roots_host() {
    for (name, expected) in [("fleetops4", Profile::FleetOps4), ("fo3", Profile::Fo3), ("native", Profile::Native)] {
        for version in [30_207, 40_000] {
            let t = Tmp::new();
            t.file("Data/info.ini", ROOTS_BASE);
            mod_with(&t, "M", &format!("[mod]\nProfile={name}\nAssetVersion={version}\n"));
            let d = t.detect(Some("M"));
            assert_eq!((d.profile, d.step, d.note), (expected, DetectStep::Explicit, None), "{name} in info.ini");

            mod_with(&t, "M", &format!("[mod]\nAssetVersion={version}\n"));
            t.file("Data/Mods/M/manifest.toml", format!("[mod]\nid = \"m\"\nprofile = \"{name}\"\n"));
            let d = t.detect(Some("M"));
            assert_eq!((d.profile, d.step, d.note), (expected, DetectStep::Explicit, None), "{name} in manifest.toml");
        }
    }
}

#[test]
fn a_roots_host_with_a_replaced_base_info_is_known_by_its_packages_version() {
    for (version, base, roots) in [
        ("4.0.0", Some(FO4_BASE), true),
        ("4.0.0", Some("[mod]\nName=Some Total Conversion\n"), true),
        ("4.0.0", None, true),
        ("4.0.0", Some("[mod]\nProfile=fleetops4\n"), false),
        ("3.2.7", Some(FO4_BASE), false),
        ("3.2.7", None, false),
    ] {
        for (number, declared) in [(30_207, Profile::Fo3), (40_000, Profile::FleetOps4)] {
            let case = format!("packages.ini {version}, base {base:?}, AssetVersion {number}");
            let t = Tmp::new();
            t.file("Data/packages.ini", format!("[FleetOps]\nVersion={version}\n"));
            if let Some(base) = base {
                t.file("Data/info.ini", base);
            }
            mod_with(&t, "M", &format!("[mod]\nstandalone=1\nAssetVersion={number}\n"));
            let d = t.detect(Some("M"));
            if roots {
                assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::RootsHost), "{case}");
                assert!(d.note.is_some_and(|note| note.contains("AssetVersion=50000")), "{case}");
            } else {
                assert_eq!((d.profile, d.step, d.note), (declared, DetectStep::AssetVersion, None), "{case}");
            }
        }
    }
}

#[test]
fn a_standalone_mod_without_a_number_takes_roots_from_the_hosts_number() {
    for (base, roots) in [
        ("[mod]\nName=Some Total Conversion\nAssetVersion=50000\n", true),
        ("[mod]\nAssetVersion=50000\nProfile=fleetops4\n", false),
        (FO4_BASE, false),
    ] {
        let t = Tmp::new();
        t.file("Data/info.ini", base);
        t.file("Data/Mods/M/odf/x.odf", "classLabel=\"wingman\"\n");
        mod_with(&t, "M", "[mod]\nName=Plain\nstandalone=1\n");
        let vfs = t.mount(Some("M"));
        assert_eq!(layer_names(&vfs), ["M"]);
        let d = Profile::detect_with_source(&vfs);
        assert_eq!((d.profile, d.step) == (Profile::Fo4, DetectStep::HostBaseInfo), roots, "{base:?}: {d}");
    }
}

#[test]
fn an_explicit_roots_profile_with_an_older_number_warns_only_outside_a_roots_host() {
    for (host, file, base, roots) in HOSTS {
        for version in [30_207, 40_000] {
            let t = Tmp::new();
            t.file(file, base);
            mod_with(&t, "M", &format!("[mod]\nProfile=roots\nAssetVersion={version}\n"));
            let d = t.detect(Some("M"));
            assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::Explicit), "{host}");
            assert_eq!(d.warnings.len(), usize::from(!roots), "{host}, {version}: {:?}", d.warnings);
        }
    }
    // Any other disagreement still warns there.
    let t = Tmp::new();
    t.file("Data/info.ini", ROOTS_BASE);
    mod_with(&t, "M", "[mod]\nProfile=roots\nAssetVersion=20101\n");
    assert_eq!(t.detect(Some("M")).warnings.len(), 1);
}

#[test]
fn the_layer_that_decides_in_a_parent_chain_follows_the_roots_host() {
    let t = Tmp::new();
    t.file("Data/info.ini", ROOTS_BASE);
    // The parent's number decides for a child without one, and the child's own before the parent's.
    mod_with(&t, "Parent", "[mod]\nstandalone=1\nAssetVersion=40000\n");
    for (child, decides) in [("", "Parent/info.ini"), ("AssetVersion=40100\n", "Child/info.ini")] {
        mod_with(&t, "Child", &format!("[mod]\nParentMod=Parent\n{child}"));
        let d = t.detect(Some("Child"));
        assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::RootsHost), "{child:?}");
        assert!(d.file.unwrap().ends_with(decides), "{child:?}");
    }
    // A child over a parent that declares other rules, and the reverse.
    mod_with(&t, "Parent", "[mod]\nProfile=native\n");
    assert_eq!(t.detect(Some("Child")).profile, Profile::Fo4);
    mod_with(&t, "Child", "[mod]\nParentMod=Parent\n");
    assert_eq!(t.detect(Some("Child")).profile, Profile::Native);
}

#[test]
fn a_mod_in_a_roots_host_loads_the_same_rules_whichever_number_it_states() {
    let t = Tmp::new();
    t.file("Data/info.ini", ROOTS_BASE);
    mod_with(&t, "M", "");
    t.file("Data/Mods/M/odf/ship.odf", "classLabel=\"wingman\"\nunitName=\"Ship\"\n");
    let load = |declaration: &str| {
        mod_with(&t, "M", &format!("[mod]\nstandalone=1\n{declaration}\n"));
        let vfs = t.mount(Some("M"));
        let (index, _) = OdfIndex::build(&vfs);
        ContentDb::load(&vfs, &index).unwrap().0
    };
    let roots = load("AssetVersion=50000");
    assert_eq!(roots.profile(), Profile::Fo4);
    assert_eq!(load("AssetVersion=40000").hash(), roots.hash());
    // Peers and saves of the other rules differ in the digest and are refused.
    assert_ne!(load("Profile=fleetops4").hash(), roots.hash());
}

#[test]
fn armada_i_can_opt_into_features_at_mod_and_odf_level() {
    let t = Tmp::new();
    mod_with(&t, "M", "[mod]\nAssetVersion=10000\n[Features]\npoint_defense_cycles=1\n");
    t.file("Data/Mods/M/odf/ship.odf", "classLabel=\"wingman\"\nunitName=\"Ship\"\nFeature_directional_shields=1\nFeature_point_defense_cycles=0\n");
    let vfs = t.mount(Some("M"));
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Sta1Classic);
    assert!(db.features().a1_compat && db.features().point_defense_cycles);
    assert!(!db.features().directional_shields);
    let ship = db.unit(db.key("ship").unwrap()).unwrap();
    let features = db.unit_features(ship);
    assert!(features.a1_compat && features.directional_shields);
    assert!(!features.point_defense_cycles);
}

#[test]
fn a_packed_mod_selects_its_profile_and_feature_overrides() {
    use sta_vfs::sta_write::{Compression, Content, pack};

    let t = Tmp::new();
    t.file("Data/info.ini", ROOTS_BASE);
    let archive = pack(
        vec![("info.ini".into(), Content::Data(b"[mod]\nAssetVersion=40000\n[Features]\nwreckage=1\n".to_vec()))],
        Compression::Auto,
    )
    .unwrap();
    t.file("Data/Mods/M/packed.sta", archive);
    let vfs = t.mount(Some("M"));
    let d = Profile::detect_with_source(&vfs);
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::RootsHost));
    assert!(d.file.unwrap().ends_with("M/packed.sta"));
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert!(db.features().wreckage);

    mod_with(&t, "M", "[mod]\nAssetVersion=20000\n");
    assert_eq!(t.detect(Some("M")).profile, Profile::Sta2Classic);
}

#[test]
fn changing_from_fleet_operations_4_to_jan_b_changes_the_content_hash() {
    let t = Tmp::new();
    t.file("Data/odf/ship.odf", "classLabel=\"wingman\"\nunitName=\"Ship\"\n");
    let load = |version| {
        t.file("Data/info.ini", format!("[mod]\nAssetVersion={version}\n"));
        let vfs = t.mount(None);
        let (index, _) = OdfIndex::build(&vfs);
        ContentDb::load(&vfs, &index).unwrap().0
    };
    let fo4 = load(40_000);
    let jan_b = load(50_000);
    assert_eq!((fo4.lineage(), jan_b.lineage()), ("fleetops4", "fo4"));
    assert!(!fo4.features().attack_opportunity_fire && jan_b.features().attack_opportunity_fire);
    assert!(fo4.features().assist_on_ally_fire && !jan_b.features().assist_on_ally_fire);
    assert_ne!(fo4.hash(), jan_b.hash());
    assert_eq!(fo4.hash(), load(40_101).hash());
}

#[test]
fn host_data_is_only_taken_from_a_folder_named_data() {
    let t = Tmp::new();
    t.file("elsewhere/info.ini", "[mod]\nName=Fleet Operations: Roots\n");
    t.file("elsewhere/Mods/M/info.ini", "[mod]\nName=Plain\n");
    let mut vfs = Vfs::default();
    vfs.push_dir("M".into(), t.0.join("elsewhere/Mods/M")).unwrap();
    assert_ne!(Profile::detect(&vfs), Profile::Fo4);
}

#[test]
fn an_older_asset_version_with_an_explicit_roots_profile_warns_but_loads() {
    let t = Tmp::new();
    mod_with(&t, "M", "[mod]\nstandalone=1\nProfile=fo4\nAssetVersion=30205\n");
    let vfs = t.mount(Some("M"));
    let d = Profile::detect_with_source(&vfs);
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::Explicit));
    assert_eq!(d.warnings.len(), 1);
    assert!(d.warnings[0].message.contains("AssetVersion 30205"));
    assert!(d.warnings[0].message.contains("Fleet Operations 3") && d.warnings[0].message.contains("Jan_B"));
    let (index, _) = OdfIndex::build(&vfs);
    let (db, warnings) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Fo4);
    assert!(warnings.iter().any(|w| w.message == d.warnings[0].message));
}

#[test]
fn a_malformed_asset_version_is_ignored_with_a_warning() {
    for bad in ["abc", "-50000", "5.0", "99999999999999999999", "0x50000", "50 000"] {
        let t = Tmp::new();
        t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
        mod_with(&t, "M", &format!("[mod]\nName=Some Mod\nAssetVersion={bad}\n"));
        let d = t.detect(Some("M"));
        assert_eq!((d.profile, d.step), (Profile::Sta2Classic, DetectStep::Heuristic), "{bad}");
        assert_eq!(d.warnings.len(), 1, "{bad}: {:?}", d.warnings);
        assert!(d.warnings[0].message.contains("not a whole number") && d.warnings[0].message.contains(bad), "{bad}");

        // The value is dropped, not fatal: an FO name still decides, as before.
        mod_with(&t, "M", &format!("[mod]\nName=Fleet Operations Addon\nAssetVersion={bad}\n"));
        let d = t.detect(Some("M"));
        assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::Heuristic), "{bad}");
        assert_eq!(d.warnings.len(), 1, "{bad}");
    }
}

// packages.ini (CON-44: a 3.x version selects the FO 3.2.7 lineage).

#[test]
fn packages_ini_version_3_selects_the_fo3_lineage() {
    let t = Tmp::new();
    t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
    t.file("Data/Packages.INI", "[FleetOps]\r\nVersion=3.2.7\r\nMMpack=false\r\n");
    let d = t.detect(None);
    assert_eq!(d.fleetops_version.as_deref(), Some("3.2.7"));
    assert_eq!((d.profile, d.step), (Profile::Fo3, DetectStep::PackagesIni));
    assert!(d.file.as_deref().is_some_and(|p| p.file_name().unwrap().eq_ignore_ascii_case("packages.ini")));
    assert!(d.to_string().contains("Version=3.2.7"), "{d}");

    // A mod of the 3.x install (no info.ini of its own, or one without AssetVersion)
    // runs on the 3.x engine; the host Data carries the version.
    mod_with(&t, "M", "[mod]\nName=Plain\nstandalone=1\n");
    let d = t.detect(Some("M"));
    assert_eq!((d.profile, d.fleetops_version.as_deref()), (Profile::Fo3, Some("3.2.7")));
    // A mod designed for 3.2.5 (AssetVersion 30205) is a 3.x mod too.
    mod_with(&t, "M", "[mod]\nAssetVersion=30205\nstandalone=1\n");
    assert_eq!(t.detect(Some("M")).profile, Profile::Fo3);
}

#[test]
fn only_a_major_of_3_selects_fo3_and_the_steps_before_it_still_win() {
    for (v, want) in [("4.0.0", Profile::Sta2Classic), ("5.1.0", Profile::Sta2Classic), ("30.2", Profile::Sta2Classic), ("3", Profile::Fo3), ("3.0", Profile::Fo3)] {
        let t = Tmp::new();
        t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
        t.file("Data/packages.ini", format!("[FleetOps]\nVersion={v}\n"));
        assert_eq!(t.detect(None).profile, want, "{v}");
    }
    let t = Tmp::new();
    t.file("Data/packages.ini", "[FleetOps]\nVersion=3.2.7\n");
    t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
    // Explicit Profile= wins; a Roots AssetVersion wins; the A1 ZFS rule wins (see above).
    mod_with(&t, "E", "[mod]\nProfile=Sta2Classic\n");
    assert_eq!(t.detect(Some("E")).profile, Profile::Sta2Classic);
    mod_with(&t, "R", "[mod]\nAssetVersion=50000\n");
    assert_eq!(t.detect(Some("R")).profile, Profile::Fo4);
    // The name matcher of the base Data/info.ini is ahead of packages.ini.
    t.file("Data/info.ini", "[mod]\nName=Fleet Operations: Roots\n");
    mod_with(&t, "P", "[mod]\nName=Plain\nstandalone=1\n");
    assert_eq!(t.detect(Some("P")).profile, Profile::Fo4);
}

#[test]
fn missing_or_unparsable_packages_ini_is_ignored() {
    let t = Tmp::new();
    t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
    assert_eq!(t.detect(None).fleetops_version, None, "missing");
    for body in [&b"\xff\xfe\x00garbage"[..], b"[FleetOps]\nVersion=\n", b"[FleetOps]\nVersion=abc\n", b"[Other]\nVersion=3.2.7\n", b"not an ini"] {
        t.file("Data/packages.ini", body);
        let d = t.detect(None);
        assert_eq!(d.fleetops_version, None, "{body:?}");
        assert_eq!(d.profile, Profile::Sta2Classic);
        assert!(d.warnings.is_empty());
    }
}

// `[modules]` is not read.

#[test]
fn a_modules_section_is_ignored_without_warnings() {
    let t = Tmp::new();
    t.file("Data/odf/ship.odf", "classLabel=\"wingman\"\nunitName=\"Ship\"\n");
    mod_with(&t, "M", "[mod]\nName=Fleet Operations\nstandalone=1\nAssetVersion=50000\n[modules]\nactive0=\"A2FOFeaturePack\"\nrequired0=\"Missing\"\n");
    let vfs = t.mount(Some("M"));
    let d = Profile::detect_with_source(&vfs);
    assert_eq!(d.profile, Profile::Fo4);
    assert!(d.warnings.is_empty());
}

// The existing outcomes did not move.

#[test]
fn without_any_new_data_the_old_heuristics_decide_as_before() {
    let t = Tmp::new();
    t.file("Data/odf/x.odf", "classLabel=\"wingman\"\n");
    let d = t.detect(None);
    assert_eq!((d.profile, d.step, d.file), (Profile::Sta2Classic, DetectStep::Heuristic, None));
    let d = Profile::detect_with_source(&Vfs::default());
    assert_eq!((d.profile, d.step), (Profile::Native, DetectStep::Heuristic));

    let t = Tmp::new();
    t.file("Data/info.ini", "[mod]\nName=Fleet Operations: Roots\n");
    let d = t.detect(None);
    assert_eq!((d.profile, d.step), (Profile::Fo4, DetectStep::HostBaseInfo), "a base naming FO is still Roots");
}

#[test]
fn early_host_identity_needs_both_independent_titles() {
    let t = Tmp::new();
    t.file("Data/credits.TXT", "@font=9\nStock fixture\nFleet Operations\n");
    t.file("FoReadme.txt", "___\r\nFleet Operations Version 3.1.2 - fixture\r\n");
    assert_eq!(t.detect(None).profile, Profile::Sta2Classic);
    t.file("Data/credits.TXT", "@font=9\nFleet Operations\n");
    for title in ["3.0 PR", "Beta 2", "4.0", "3.1.bad", "3.10", "3.1.2.3"] {
        t.file("FoReadme.txt", format!("Fleet Operations Version {title} - fixture\n"));
        assert_eq!(t.detect(None).profile, Profile::Sta2Classic, "{title}");
    }
    for title in ["3.0", "3.0.7", "3.1.5"] {
        t.file("FoReadme.txt", format!("\u{feff}___\r\nFleet Operations Version {title} - fixture\r\n"));
        let d = t.detect(None);
        assert_eq!(d.profile, Profile::Fo3, "{title}");
        assert!(d.file.unwrap().ends_with("FoReadme.txt"));
        assert!(d.detail.contains(title));
    }
    t.file("Data/packages.ini", "[FleetOps]\nVersion=4.0\n");
    assert_ne!(t.detect(None).profile, Profile::Fo3);
}

#[test]
fn early_host_identity_preserves_mod_and_host_precedence() {
    let t = Tmp::new();
    t.file("FOreadme.txt", "Fleet Operations Version 3.0 - fixture");
    t.file("Data/Credits.txt", "Fleet Operations");
    mod_with(&t, "Parent", "[mod]\nName=Parent\nstandalone=1");
    mod_with(&t, "Child", "[mod]\nParentMod=Parent");
    assert_eq!(t.detect(Some("Child")).profile, Profile::Fo3);
    mod_with(&t, "Parent", "[mod]\nstandalone=1\nProfile=native");
    assert_eq!(t.detect(Some("Child")).profile, Profile::Native);
    mod_with(&t, "Child", "[mod]\nParentMod=Parent\nAssetVersion=20000");
    assert_eq!(t.detect(Some("Child")).profile, Profile::Sta2Classic);
    t.file("Data/info.ini", ROOTS_BASE);
    mod_with(&t, "Child", "[mod]\nstandalone=1\nAssetVersion=30205");
    assert_eq!(t.detect(Some("Child")).profile, Profile::Fo4);
}
