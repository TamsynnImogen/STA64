//! The match's tech level: which tech tree an instant-action or network game plays with.
//!
//! Armada I and the Armada II family (every Fleet Operations hook included) load, for every
//! game that is not a campaign mission, the file the tech-level ODF names for the chosen level
//! (`techFile<level>`) and replace the map's own tree with it for every team; a campaign mission
//! keeps the tree its map names. Read from the executable, static.

use crate::db::ContentDb;
use crate::index::OdfIndex;
use crate::{Profile, Warning};

/// The ODF that names one tech tree file per tech level, a fixed lookup name the original engine
/// opens (read from the executable, static, Armada I and II). A mod may provide its own.
pub const TECH_LEVEL_ODF: &str = "techlvl";

/// The tree when the tech-level ODF has no entry for the level, in Armada I, stock Armada II and
/// the 3.x hook: the engine's default file name (read from the executable, static).
pub const TECH_LEVEL_DEFAULT_TREE: &str = "tech1.tt";

/// The `RTS_CFG.h` key the Evolution and Roots hooks put in place of that default (read from the
/// hooks, static). The 3.x hook keeps the engine's default.
pub const TECH_TREE_DEFAULT_CFG_KEY: &str = "TECHTREE_DEFAULT_FILE";

/// Tech levels the lobby offers: seven in Armada I, six in the Armada II family (the lobby's
/// fixed tech-level list; read from the executable, static). Native follows Armada II.
pub fn tech_levels(profile: Profile) -> u32 {
    if profile == Profile::Sta1Classic { 7 } else { 6 }
}

/// The tech level a new game starts with: the first entry of the list (the setup's constructor
/// clears the field and the Fleet Operations hooks leave it; read from the executables, static,
/// Armada I and II).
pub const DEFAULT_TECH_LEVEL: u32 = 0;

/// The tree file the tech-level ODF names for `level` (`techFile<level>`), or the profile's
/// default when it names none: `RTS_CFG.h` [`TECH_TREE_DEFAULT_CFG_KEY`] for the Evolution and
/// Roots profiles (when set), else [`TECH_LEVEL_DEFAULT_TREE`]. An empty entry counts as none.
pub fn tree_file(vfs: &sta_vfs::Vfs, index: &OdfIndex, profile: Profile, level: u32) -> String {
    let named = sta_odf::resolve_layered(TECH_LEVEL_ODF, &mut |name, version| index.load(vfs, name, version))
        .ok()
        .and_then(|odf| odf.str(&format!("techFile{level}")).map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty());
    named.unwrap_or_else(|| default_tree_file(profile, || crate::layered::cfg_h(vfs, "RTS_CFG.h")))
}

fn default_tree_file(profile: Profile, cfg: impl FnOnce() -> Option<sta_assets::cfg_h::CfgH>) -> String {
    let configured = matches!(profile, Profile::FleetOps4 | Profile::Fo4)
        .then(cfg)
        .flatten()
        .and_then(|cfg| cfg.raw(TECH_TREE_DEFAULT_CFG_KEY).map(|v| v.trim().trim_matches('"').trim().to_owned()))
        .filter(|s| !s.is_empty());
    configured.unwrap_or_else(|| TECH_LEVEL_DEFAULT_TREE.to_owned())
}

impl ContentDb {
    /// The database gated by the tree of tech level `level` ([`tree_file`]): `Some` when that
    /// swaps the tree, `None` (keep this database) when the tree is already in use or cannot be
    /// loaded (with a warning, as for a map's tree).
    pub fn with_tech_level_tree(&self, vfs: &sta_vfs::Vfs, index: &OdfIndex, level: u32) -> (Option<ContentDb>, Vec<Warning>) {
        self.with_map_tech_tree(vfs, &tree_file(vfs, index, self.profile(), level))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Tmp(std::path::PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mount(name: &str, files: &[(&str, &str)]) -> (Tmp, sta_vfs::Vfs, OdfIndex) {
        let d = std::env::temp_dir().join(format!("sta_tech_level_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for (path, text) in files {
            let p = d.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let vfs = sta_vfs::Vfs::mount_install(&d, None).unwrap();
        let (index, _) = OdfIndex::build(&vfs);
        (Tmp(d), vfs, index)
    }

    const LEVELS: &str = "techFile0 = \"plain.tt\"\ntechFile1 = \"wide.tt\"\ntechFile2 = \"\"\n";
    const CFG: &str = "#define TECHTREE_DEFAULT_FILE \"configured.xml\"\n";

    #[test]
    fn the_level_picks_its_entry() {
        let (_d, vfs, index) = mount("entry", &[("Data/odf/techlvl.odf", LEVELS)]);
        for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(tree_file(&vfs, &index, profile, 0), "plain.tt", "{profile:?}");
            assert_eq!(tree_file(&vfs, &index, profile, 1), "wide.tt", "{profile:?}");
        }
    }

    #[test]
    fn a_missing_entry_falls_back_per_profile() {
        let (_d, vfs, index) = mount("missing", &[("Data/odf/techlvl.odf", LEVELS), ("Data/RTS_CFG.h", CFG)]);
        for (profile, want) in [
            (Profile::Sta1Classic, TECH_LEVEL_DEFAULT_TREE),
            (Profile::Sta2Classic, TECH_LEVEL_DEFAULT_TREE),
            (Profile::Fo3, TECH_LEVEL_DEFAULT_TREE),
            (Profile::FleetOps4, "configured.xml"),
            (Profile::Fo4, "configured.xml"),
        ] {
            assert_eq!(tree_file(&vfs, &index, profile, 5), want, "{profile:?}: no entry");
            assert_eq!(tree_file(&vfs, &index, profile, 2), want, "{profile:?}: empty entry");
        }
    }

    #[test]
    fn without_the_odf_or_the_cfg_key_the_engine_default_stands() {
        let (_d, vfs, index) = mount("bare", &[("Data/RTS_CFG.h", "#define OTHER 1\n")]);
        for profile in [Profile::Sta2Classic, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(tree_file(&vfs, &index, profile, 0), TECH_LEVEL_DEFAULT_TREE, "{profile:?}");
        }
    }

    #[test]
    fn armada_one_offers_seven_levels_and_the_armada_two_family_six() {
        assert_eq!(tech_levels(Profile::Sta1Classic), 7);
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
            assert_eq!(tech_levels(profile), 6);
        }
    }
}
