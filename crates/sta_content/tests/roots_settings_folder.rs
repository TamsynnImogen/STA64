//! The Roots settings folder joins the mount only in the Roots profile, and
//! only a mod's content copy: never saves, logs or the folder's own root.
//! Authored files only, under cargo's target directory.

use std::path::{Path, PathBuf};

use sta_content::Profile;

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("roots-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Tmp(dir)
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An install with one mod and a settings folder holding a mod copy, saves and logs.
fn install(name: &str, mod_name: &str) -> Tmp {
    let t = Tmp::new(name);
    t.write("Data/odf/fx_base.odf", "classLabel = \"craft\"\n");
    t.write(&format!("Data/Mods/{mod_name}/info.ini"), &format!("[mod]\nName = {mod_name}\n"));
    t.write(&format!("Data/Mods/{mod_name}/odf/fx_mod.odf"), "classLabel = \"craft\"\n");
    let app = "Data/settings_saves_logs";
    t.write(&format!("{app}/Settings.xml"), "<settings/>");
    t.write(&format!("{app}/save/slot1.sav"), "a save");
    t.write(&format!("{app}/session.log"), "a log");
    t.write(&format!("{app}/odf/fx_root_copy.odf"), "classLabel = \"craft\"\n");
    t.write(&format!("{app}/mods/{mod_name}/odf/fx_app_copy.odf"), "classLabel = \"craft\"\n");
    t.write(&format!("{app}/mods/{mod_name}/save/slot2.sav"), "a mod save");
    t.write(&format!("{app}/mods/{mod_name}/mod.log"), "a mod log");
    t
}

fn not_content(path: &str) -> bool {
    path.ends_with(".sav") || path.ends_with(".log") || path.ends_with("settings.xml") || path.contains("settings_saves_logs")
}

fn mounted(root: &Path, mod_name: &str) -> (sta_vfs::Vfs, Profile) {
    sta_content::profile::mount_install(root, Some(mod_name)).unwrap()
}

#[test]
fn a_stock_armada_two_install_ignores_the_settings_folder() {
    let t = install("a2", "Plain");
    let (vfs, profile) = mounted(&t.0, "Plain");
    assert_eq!(profile, Profile::Sta2Classic);
    assert!(vfs.read("odf/fx_mod.odf").is_some());
    assert!(vfs.read("odf/fx_app_copy.odf").is_none() && vfs.read("odf/fx_root_copy.odf").is_none());
    assert!(vfs.list("").iter().all(|p| !not_content(p)), "{:?}", vfs.list(""));
}

#[test]
fn a_roots_install_mounts_a_mods_content_copy_but_no_saves_or_logs() {
    let t = install("roots", "Fleet Ops Fx");
    let (vfs, profile) = mounted(&t.0, "Fleet Ops Fx");
    assert_eq!(profile, Profile::Fo4);
    assert!(vfs.read("odf/fx_app_copy.odf").is_some(), "the mod's copy is content");
    assert!(vfs.read("odf/fx_root_copy.odf").is_none(), "the folder's root is no copy");
    assert!(vfs.list("").iter().all(|p| !not_content(p)), "{:?}", vfs.list(""));
}
