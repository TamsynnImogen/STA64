//! Mounting by the mods' own rules (CON-33, MODDING_DECISIONS D4 and D6).

use std::fs;
use std::path::{Path, PathBuf};

use super::{Vfs, VfsError};

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("sta_vfs_mount_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("Data/Mods")).unwrap();
        Tmp(d)
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn mount(&self, m: &str) -> Result<Vfs, VfsError> {
        Vfs::mount_install(&self.0, Some(m))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn layers(v: &Vfs) -> Vec<&str> {
    v.layers().iter().map(|l| l.name()).collect()
}

fn text(v: &Vfs, p: &str) -> Option<String> {
    v.read(p).map(|r| String::from_utf8(r.unwrap()).unwrap())
}

/// Base Roots `Data` with ODFs, a tech tree and maps, plus a standalone FO 4.0 over it.
fn fo_install(name: &str) -> Tmp {
    let t = Tmp::new(name);
    t.write("Data/odf/base_only.odf", "base");
    t.write("Data/odf/shared.odf", "base shared");
    t.write("Data/techtree/base.tt", "base tt");
    t.write("Data/bzn/base_map.bzn", "base map");
    t.write("Data/sounds/beep.wav", "beep");
    t.write("Data/Mods/Fleet Ops 4.0/info.ini", "[mod]\nName=Fleet Operations\nstandalone=1\nignoreParentMaps=1\n");
    t.write("Data/Mods/Fleet Ops 4.0/odf/shared.odf", "fo shared");
    t.write("Data/Mods/Fleet Ops 4.0/bzn/fo_map.bzn", "fo map");
    t
}

#[test]
fn standalone_mod_mounts_without_base_data() {
    let t = fo_install("standalone");
    let v = t.mount("Fleet Ops 4.0").unwrap();
    assert_eq!(layers(&v), ["Fleet Ops 4.0"]);
    assert_eq!(text(&v, "odf/shared.odf").as_deref(), Some("fo shared"));
    assert_eq!(text(&v, "odf/base_only.odf"), None, "base ODF must not leak in");
    assert_eq!(text(&v, "techtree/base.tt"), None, "base tech tree must not leak in");
    assert_eq!(text(&v, "bzn/base_map.bzn"), None, "base map must not leak in");
    assert_eq!(v.list("bzn"), ["bzn/fo_map.bzn"]);
}

#[test]
fn non_standalone_mod_still_mounts_over_data() {
    let t = fo_install("addon");
    t.write("Data/Mods/Skin/info.ini", "[mod]\nName=Skin\n");
    t.write("Data/Mods/Skin/odf/shared.odf", "skin shared");
    let v = t.mount("Skin").unwrap();
    assert_eq!(layers(&v), ["Skin", "Data"]);
    assert_eq!(text(&v, "odf/shared.odf").as_deref(), Some("skin shared"));
    assert_eq!(text(&v, "odf/base_only.odf").as_deref(), Some("base"));
    assert_eq!(text(&v, "bzn/base_map.bzn").as_deref(), Some("base map"), "maps stay without ignoreParentMaps");
}

#[test]
fn standalone_parent_ends_the_chain_and_child_keeps_its_parent() {
    let t = fo_install("chain");
    t.write("Data/Mods/Enh/info.ini", "[mod]\nParentMod=\"Fleet Ops 4.0\"\nstandalone=0\nignoreParentMaps=0\n");
    t.write("Data/Mods/Enh/odf/new.odf", "new");
    let v = t.mount("Enh").unwrap();
    assert_eq!(layers(&v), ["Enh", "Fleet Ops 4.0"], "no Data below a standalone ancestor");
    assert_eq!(text(&v, "odf/new.odf").as_deref(), Some("new"));
    assert_eq!(text(&v, "bzn/fo_map.bzn").as_deref(), Some("fo map"), "parent maps stay");
    assert_eq!(text(&v, "odf/base_only.odf"), None);
}

#[test]
fn standalone_mod_does_not_follow_its_own_parent() {
    let t = fo_install("ownparent");
    t.write("Data/Mods/Lone/info.ini", "[mod]\nParentMod=Missing\nstandalone=1\n");
    let v = t.mount("Lone").unwrap();
    assert_eq!(layers(&v), ["Lone"]);
}

#[test]
fn ignore_parent_maps_hides_parent_and_data_maps_only() {
    let t = fo_install("ignoremaps");
    t.write("Data/Mods/Parent/info.ini", "[mod]\n");
    t.write("Data/Mods/Parent/bzn/parent_map.bzn", "parent map");
    t.write("Data/Mods/Parent/odf/parent.odf", "parent odf");
    t.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Parent\nignoreParentMaps=1\n");
    t.write("Data/Mods/Child/bzn/child_map.bzn", "child map");
    let v = t.mount("Child").unwrap();
    assert_eq!(layers(&v), ["Child", "Parent", "Data"]);
    assert_eq!(v.list("bzn"), ["bzn/child_map.bzn"]);
    assert_eq!(text(&v, "odf/parent.odf").as_deref(), Some("parent odf"), "only maps are hidden");
    assert_eq!(text(&v, "odf/base_only.odf").as_deref(), Some("base"));
}

#[test]
fn parent_maps_show_when_a_middle_mod_ignores_only_below_it() {
    let t = fo_install("middle");
    t.write("Data/Mods/Top/info.ini", "[mod]\nParentMod=Mid\n");
    t.write("Data/Mods/Top/bzn/top.bzn", "t");
    t.write("Data/Mods/Mid/info.ini", "[mod]\nParentMod=Low\nignoreParentMaps=1\n");
    t.write("Data/Mods/Mid/bzn/mid.bzn", "m");
    t.write("Data/Mods/Low/info.ini", "[mod]\n");
    t.write("Data/Mods/Low/bzn/low.bzn", "l");
    let v = t.mount("Top").unwrap();
    assert_eq!(v.list("bzn"), ["bzn/mid.bzn", "bzn/top.bzn"]);
}

#[test]
fn no_active_mod_mounts_data_only() {
    let t = fo_install("nomod");
    let v = Vfs::mount_install(&t.0, None).unwrap();
    assert_eq!(layers(&v), ["Data"]);
    assert_eq!(text(&v, "bzn/base_map.bzn").as_deref(), Some("base map"));
}

#[test]
fn manifest_engine_requirement_is_checked_at_mount() {
    let t = fo_install("engine");
    t.write("Data/Mods/Future/info.ini", "[mod]\n");
    t.write("Data/Mods/Future/manifest.toml", "[mod]\nid='future'\nengine='>=99'\n");
    match t.mount("Future") {
        Err(VfsError::Engine { name, requirement, .. }) => assert_eq!((name.as_str(), requirement.as_str()), ("Future", ">=99")),
        other => panic!("{:?}", other.map(|_| ())),
    }
    t.write("Data/Mods/Now/info.ini", "[mod]\n");
    t.write("Data/Mods/Now/manifest.toml", "[mod]\nid='now'\nengine='>=0.1'\n");
    t.mount("Now").unwrap();
    // The release number counts, not the crates' own 0.1.0.
    t.write("Data/Mods/Now/manifest.toml", "[mod]\nid='now'\nengine='1.0.3'\n");
    t.mount("Now").unwrap();
}

#[test]
fn load_order_mount_obeys_the_same_rules() {
    let t = fo_install("order");
    let (mods, _) = crate::mods::list_mods(&t.0.join("Data")).unwrap();
    let order = crate::order::resolve(&mods, "Fleet Ops 4.0").unwrap();
    let v = order.mount(&t.0.join("Data")).unwrap();
    assert_eq!(layers(&v), ["Fleet Ops 4.0"]);
    assert_eq!(text(&v, "odf/base_only.odf"), None);
}

#[test]
fn a_manifest_that_says_standalone_mounts_without_data() {
    let t = fo_install("manifestkind");
    t.write("Data/Mods/Packed/info.ini", "[mod]\nName=Packed\n");
    t.write("Data/Mods/Packed/manifest.toml", "[mod]\nid='packed'\nkind='standalone'\n");
    assert_eq!(layers(&t.mount("Packed").unwrap()), ["Packed"]);
    // A manifest without `kind` and without dependencies is not taken for standalone.
    t.write("Data/Mods/Plain/info.ini", "[mod]\n");
    t.write("Data/Mods/Plain/manifest.toml", "[mod]\nid='plain'\n");
    assert_eq!(layers(&t.mount("Plain").unwrap()), ["Plain", "Data"]);
}

impl Tmp {
    /// A mod folder holding only one authored package with these files (no loose files).
    fn package(&self, folder: &str, file: &str, files: &[(&str, &str)]) {
        use crate::sta_write::{Compression, Content, pack};
        let entries = files.iter().map(|(k, v)| ((*k).to_owned(), Content::Data(v.as_bytes().to_vec()))).collect();
        let bytes = pack(entries, Compression::Auto).unwrap();
        let dir = self.0.join("Data/Mods").join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(file), bytes).unwrap();
    }
}

// Issue #1220: a mod folder that holds only its `.sta` is a complete mod (CON-16, CON-18, D4, D6).

#[test]
fn parent_that_is_only_a_package_is_found() {
    let t = Tmp::new("pkg_parent");
    t.write("Data/odf/base_only.odf", "base");
    t.package("Base", "base.sta", &[("info.ini", "[mod]\nName=Base\n"), ("odf/parent.odf", "parent")]);
    t.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Base\n");
    t.write("Data/Mods/Child/odf/child.odf", "child");
    let v = t.mount("Child").unwrap();
    assert_eq!(layers(&v), ["Child", "Base", "Data"]);
    assert_eq!(text(&v, "odf/parent.odf").as_deref(), Some("parent"));
    assert_eq!(text(&v, "odf/child.odf").as_deref(), Some("child"));
    assert_eq!(text(&v, "odf/base_only.odf").as_deref(), Some("base"));
}

#[test]
fn parent_folder_name_matches_in_any_case_for_a_package() {
    let t = Tmp::new("pkg_case");
    t.package("Base", "BASE.STA", &[("INFO.INI", "[mod]\n"), ("odf/parent.odf", "parent")]);
    t.package("Child", "Child.sta", &[("info.ini", "[mod]\nParentMod=\"bASE\"\n")]);
    let v = t.mount("child").unwrap();
    // Layer names keep the spelling that named them, as for loose mods.
    assert_eq!(layers(&v), ["child", "bASE", "Data"]);
    assert_eq!(text(&v, "odf/parent.odf").as_deref(), Some("parent"));
}

#[test]
fn child_wins_over_a_package_parent() {
    let t = Tmp::new("pkg_order");
    t.package("Base", "base.sta", &[("info.ini", "[mod]\n"), ("odf/shared.odf", "parent"), ("odf/only_parent.odf", "p")]);
    t.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Base\n");
    t.write("Data/Mods/Child/odf/shared.odf", "child");
    let v = t.mount("Child").unwrap();
    assert_eq!(text(&v, "odf/shared.odf").as_deref(), Some("child"));
    assert_eq!(text(&v, "odf/only_parent.odf").as_deref(), Some("p"));
    assert_eq!(v.resolve_all("odf/shared.odf").len(), 2);
}

#[test]
fn grandparent_as_package_and_child_as_package() {
    let t = Tmp::new("pkg_chain");
    t.package("Low", "low.sta", &[("info.ini", "[mod]\n"), ("odf/shared.odf", "low"), ("odf/low.odf", "low only")]);
    t.package("Mid", "mid.sta", &[("info.ini", "[mod]\nParentMod=Low\n"), ("odf/shared.odf", "mid")]);
    t.package("Top", "top.sta", &[("info.ini", "[mod]\nParentMod=Mid\n"), ("odf/top.odf", "top")]);
    let v = t.mount("Top").unwrap();
    assert_eq!(layers(&v), ["Top", "Mid", "Low", "Data"]);
    assert_eq!(text(&v, "odf/shared.odf").as_deref(), Some("mid"));
    assert_eq!(text(&v, "odf/low.odf").as_deref(), Some("low only"));
    assert_eq!(text(&v, "odf/top.odf").as_deref(), Some("top"));
    // A loose child over a package grandparent through a loose middle mod.
    t.write("Data/Mods/Loose/info.ini", "[mod]\nParentMod=Mid\n");
    assert_eq!(layers(&t.mount("Loose").unwrap()), ["Loose", "Mid", "Low", "Data"]);
}

#[test]
fn package_parent_flags_are_read_from_its_info_ini() {
    let t = Tmp::new("pkg_flags");
    t.write("Data/odf/base_only.odf", "base");
    t.write("Data/bzn/base_map.bzn", "base map");
    t.package("Lone", "lone.sta", &[("info.ini", "[mod]\nstandalone=1\n"), ("bzn/lone.bzn", "lone map")]);
    t.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Lone\nignoreParentMaps=1\n");
    let v = t.mount("Child").unwrap();
    assert_eq!(layers(&v), ["Child", "Lone"], "no Data below a standalone package");
    assert_eq!(text(&v, "odf/base_only.odf"), None);
    assert!(v.list("bzn").is_empty(), "the child's ignoreParentMaps hides the package's maps");
}

#[test]
fn loose_info_ini_beats_the_package_one() {
    let t = Tmp::new("pkg_both");
    t.write("Data/Mods/Root/info.ini", "[mod]\n");
    t.write("Data/Mods/Other/info.ini", "[mod]\n");
    t.package("Base", "base.sta", &[("info.ini", "[mod]\nParentMod=Other\n")]);
    t.write("Data/Mods/Base/info.ini", "[mod]\nParentMod=Root\n");
    t.write("Data/Mods/Child/info.ini", "[mod]\nParentMod=Base\n");
    assert_eq!(layers(&t.mount("Child").unwrap()), ["Child", "Base", "Root", "Data"]);
}

#[test]
fn missing_parent_of_a_package_is_reported_as_before() {
    let t = Tmp::new("pkg_missing");
    t.package("Child", "child.sta", &[("info.ini", "[mod]\nParentMod=Gone\n")]);
    assert!(matches!(t.mount("Child"), Err(VfsError::ModNotFound(n)) if n == "Gone"));
    let data = t.0.join("Data");
    assert!(matches!(crate::mod_chain(&data, "Child"), Err(VfsError::ModNotFound(n)) if n == "Gone"));
}

#[test]
fn damaged_packed_info_ini_is_an_error_not_a_silent_no_parent() {
    let t = Tmp::new("pkg_damaged");
    t.write("Data/Mods/Gone/info.ini", "[mod]\n");
    t.package("Child", "child.sta", &[("info.ini", "[mod]\nParentMod=Gone\n"), ("odf/x.odf", "x")]);
    let file = t.0.join("Data/Mods/Child/child.sta");
    let mut bytes = fs::read(&file).unwrap();
    let needle = b"ParentMod=Gone";
    let at = bytes.windows(needle.len()).position(|w| w == needle).expect("entry stored plain");
    bytes[at] ^= 0x01; // one flipped byte inside the entry: it still opens, its hash fails
    fs::write(&file, bytes).unwrap();
    assert!(matches!(t.mount("Child"), Err(VfsError::Sta { path, .. }) if path.ends_with("child.sta")));
    let data = t.0.join("Data");
    assert!(matches!(crate::mod_chain(&data, "Child"), Err(VfsError::Sta { .. })));
    // A package without an info.ini entry stays "no info": the mod mounts over Data.
    t.package("Plain", "plain.sta", &[("odf/y.odf", "y")]);
    assert_eq!(layers(&t.mount("Plain").unwrap()), ["Plain", "Data"]);
}

#[test]
fn several_packages_first_in_byte_order_with_an_info_ini_supplies_it() {
    let t = Tmp::new("pkg_two");
    t.write("Data/Mods/Root/info.ini", "[mod]\n");
    t.write("Data/Mods/Other/info.ini", "[mod]\n");
    // The mount's order is the byte order of the paths: "A.sta" comes before "b.sta".
    t.package("Both", "b.sta", &[("info.ini", "[mod]\nParentMod=Other\n"), ("odf/pick.odf", "from b")]);
    t.package("Both", "A.sta", &[("info.ini", "[mod]\nParentMod=Root\n"), ("odf/pick.odf", "from A")]);
    let v = t.mount("Both").unwrap();
    assert_eq!(layers(&v), ["Both", "Root", "Data"]);
    assert_eq!(text(&v, "odf/pick.odf").as_deref(), Some("from A"), "the mount serves the same package");
    // A package without an info.ini entry earlier in the order is passed over.
    t.package("Skip", "A.sta", &[("odf/z.odf", "z")]);
    t.package("Skip", "b.sta", &[("info.ini", "[mod]\nParentMod=Root\n")]);
    assert_eq!(layers(&t.mount("Skip").unwrap()), ["Skip", "Root", "Data"]);
}

#[test]
fn parent_cycle_through_packages_is_reported() {
    let t = Tmp::new("pkg_cycle");
    t.package("A", "a.sta", &[("info.ini", "[mod]\nParentMod=B\n")]);
    t.package("B", "b.sta", &[("info.ini", "[mod]\nParentMod=A\n")]);
    assert!(matches!(t.mount("A"), Err(VfsError::ParentCycle(_))));
}

#[test]
fn mod_chain_and_load_order_agree_for_packages() {
    let t = Tmp::new("pkg_order_agree");
    t.package("Low", "low.sta", &[("info.ini", "[mod]\n")]);
    t.package("Top", "top.sta", &[("info.ini", "[mod]\nParentMod=Low\n")]);
    let data = t.0.join("Data");
    let chain: Vec<String> = crate::mod_chain(&data, "Top").unwrap().into_iter().map(|(n, _)| n).collect();
    let (mods, _) = crate::mods::list_mods(&data).unwrap();
    let order = crate::order::resolve(&mods, "Top").unwrap();
    assert_eq!(chain, ["Top", "Low"]);
    assert_eq!(order.folders(), chain);
}

/// With STA64_TEST_INSTALL (a Roots install): every installed mod mounts by its own
/// rules; a standalone one has no `Data` layer and no map or ODF of base Data leaks in.
#[test]
fn real_install_if_available() {
    let Ok(root) = std::env::var("STA64_TEST_INSTALL") else { return eprintln!("SKIP: set STA64_TEST_INSTALL (needs an install with mods)") };
    let Some(data) = super::find_child_ci(Path::new(&root), "Data") else { return eprintln!("SKIP: the install has no Data folder, so no mods") };
    let (mods, _) = crate::mods::list_mods(&data).unwrap();
    if !crate::mods::has_mod_folder(&data) {
        return eprintln!("SKIP: the install has no mods");
    }
    for m in &mods {
        let v = Vfs::mount_install(Path::new(&root), Some(&m.folder)).unwrap();
        let names = layers(&v);
        let maps = v.list("bzn");
        eprintln!("{:<36} standalone={} ignoreParentMaps={} layers={names:?} maps={}", m.folder, m.standalone, m.ignore_parent_maps, maps.len());
        if m.standalone {
            assert!(!names.contains(&"Data"), "{}: base Data mounted under a standalone mod", m.folder);
            assert_eq!(names.len(), 1);
        }
        if m.ignore_parent_maps {
            let leaked = maps.iter().filter(|p| !matches!(v.resolve(p), Some((0, _)))).count();
            assert_eq!(leaked, 0, "{}: a parent or base map leaks through ignoreParentMaps", m.folder);
        }
    }
    assert!(!mods.is_empty());
}

#[test]
fn generated_manifest_kind_follows_the_standalone_flag() {
    use crate::manifest::{Manifest, ModKind};
    let t = Tmp::new("kind");
    t.write("Data/Mods/A/info.ini", "[mod]\nstandalone=1\nParentMod=B\nProfile=fo4\n");
    t.write("Data/Mods/B/info.ini", "[mod]\n");
    t.write("Data/Mods/C/info.ini", "[mod]\nParentMod=B\n");
    let (mods, _) = crate::mods::list_mods(&t.0.join("Data")).unwrap();
    let get = |n: &str| Manifest::from_info(crate::mods::find_mod(&mods, n).unwrap());
    assert_eq!(get("A").kind, ModKind::Standalone);
    assert!(get("A").dependencies.is_empty(), "a standalone mod's ParentMod is not a dependency");
    assert_eq!(get("A").profile.as_deref(), Some("fo4"));
    assert_eq!(get("B").kind, ModKind::Addon, "no parent but not standalone: over the game's data");
    assert_eq!(get("C").kind, ModKind::Addon);
}

#[test]
fn worker_mount_reads_the_same_archives_and_keeps_its_layer_snapshot() {
    let t = Tmp::new("worker_snapshot");
    t.package("Packed", "packed.sta", &[("info.ini", "[mod]\n"), ("bzn/a.sol", "archive bytes")]);
    t.write("More/bzn/b.sol", "from a new layer");
    let mut mounted = t.mount("Packed").unwrap();
    let worker = mounted.clone();
    mounted.push_dir("more".into(), t.0.join("More")).unwrap();
    let (map, extra) = std::thread::spawn(move || (text(&worker, "bzn/a.sol"), text(&worker, "bzn/b.sol"))).join().unwrap();
    assert_eq!(map.as_deref(), Some("archive bytes"));
    assert_eq!(extra, None);
    assert_eq!(text(&mounted, "bzn/b.sol").as_deref(), Some("from a new layer"));
}

/// Roots keeps the hook's application folder inside the install: each layer's
/// copy there (the base at its root, a mod under `mods/<name>/`) ranks below
/// that layer's loose files and `odf.fpq` and above the next layer down
/// (hook, static).
#[test]
fn roots_application_folder_copies_rank_last_within_their_layer() {
    let t = Tmp::new("app_folder");
    t.write("Data/odf/base_loose.odf", "base loose");
    t.write("Data/odf/shared.odf", "base shared");
    t.write("Data/Mods/Child/info.ini", "[mod]\n");
    t.write("Data/Mods/Child/odf/child_loose.odf", "child loose");
    let app = "Data/SETTINGS_SAVES_LOGS";
    t.write(&format!("{app}/odf/base_loose.odf"), "folder root");
    t.write(&format!("{app}/save/slot.sav"), "a save");
    t.write(&format!("{app}/game.log"), "a log");
    t.write(&format!("{app}/mods/child/odf/child_loose.odf"), "child app");
    t.write(&format!("{app}/mods/child/odf/shared.odf"), "child app shared");
    t.write(&format!("{app}/mods/child/odf/child_only_app.odf"), "child only app");
    t.write(&format!("{app}/mods/child/Saves/one.sav"), "a mod save");
    t.write(&format!("{app}/mods/child/mod.log"), "a mod log");
    t.write(&format!("{app}/mods/child/odf/notes.log"), "deeper: content");
    t.write(&format!("{app}/mods/child/textures/save/icon.tga"), "deeper: content");

    // Without the Roots call the folder is not content at all.
    let plain = t.mount("Child").unwrap();
    assert!(plain.read("odf/child_only_app.odf").is_none() && plain.read("odf/shared.odf").map(|r| r.unwrap()) == Some(b"base shared".to_vec()));
    assert!(plain.list("").iter().all(|p| !p.contains("settings_saves_logs") && !p.ends_with(".sav") && !p.ends_with(".log")), "{:?}", plain.list(""));

    let mut v = t.mount("Child").unwrap();
    v.mount_roots_app_copies().unwrap();
    assert_eq!(layers(&v), ["Child", "Data"], "the copies join their own layer");
    assert_eq!(text(&v, "odf/child_loose.odf").as_deref(), Some("child loose"), "loose install files first");
    assert_eq!(text(&v, "odf/child_only_app.odf").as_deref(), Some("child only app"));
    assert_eq!(text(&v, "odf/shared.odf").as_deref(), Some("child app shared"), "a mod's copy beats the layer below");
    assert_eq!(text(&v, "odf/base_loose.odf").as_deref(), Some("base loose"), "the folder's root is no copy");
    let shared: Vec<&str> = v.resolve_all("odf/shared.odf").into_iter().map(|(layer, _)| layer).collect();
    assert_eq!(shared, ["Child", "Data"]);
    let all = v.list("");
    assert!(all.iter().all(|p| !p.ends_with(".sav") && p != "mod.log" && !p.contains("settings_saves_logs")), "saves and logs never mount: {all:?}");
    assert_eq!(text(&v, "odf/notes.log").as_deref(), Some("deeper: content"), "only the copy's top level is guarded");
    assert_eq!(text(&v, "textures/save/icon.tga").as_deref(), Some("deeper: content"));
    let mut base = Vfs::mount_install(&t.0, None).unwrap();
    base.mount_roots_app_copies().unwrap();
    assert!(base.read("odf/child_only_app.odf").is_none(), "a mod's copy is mounted only with the mod");
}
