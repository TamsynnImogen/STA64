//! Install-gated: every Armada II family install mounts a base plan for the computer player and
//! sets all five strategic map cell widths and the spread pair. Values are printed
//! (`-- --nocapture`), not asserted.
//!
//! - `STA64_TEST_A2_STOCK_INSTALL`: a stock Armada II root.
//! - `STA64_TEST_FO327_INSTALL`: a Fleet Operations 3.2.7 root.
//! - `STA64_TEST_EVOLUTION_INSTALL`: a Fleet Operations 4 (Evolution) root.
//! - `STA64_TEST_ROOTS_INSTALL`: a Roots root.

use std::path::PathBuf;

use sta_content::{ContentDb, OdfIndex};
use sta_vfs::Vfs;

#[test]
fn armada_ii_family_installs_carry_a_base_plan_and_every_map_setting() {
    for var in ["STA64_TEST_A2_STOCK_INSTALL", "STA64_TEST_FO327_INSTALL", "STA64_TEST_EVOLUTION_INSTALL", "STA64_TEST_ROOTS_INSTALL"] {
        let Some(root) = std::env::var_os(var).map(PathBuf::from) else { continue };
        let vfs = Vfs::mount_install(&root, None).unwrap_or_else(|e| panic!("{var}: {e}"));
        let (index, _) = OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert!(db.profile().is_armada2(), "{var}");
        let base = db.base_plan().unwrap_or_else(|| panic!("{var}: no base plan"));
        assert!(base.int("recompute_strategy_period").is_some_and(|v| v > 0), "{var}: base plan without a period");
        let m = db.strategic_map();
        let cells = [m.threat_map_resolution, m.death_map_resolution, m.empire_map_resolution, m.exploration_map_resolution, m.goal_map_resolution];
        eprintln!("{var} ({:?}): cells {cells:?}, spread {:?} x {:?}", db.profile(), m.relaxation_coefficient.map(|v| v.to_f32()), m.relaxation_cycles);
        assert!(cells.iter().all(|c| c.is_some_and(|c| c > 0)), "{var}: a cell width is missing");
        assert!(m.relaxation_coefficient.is_some() && m.relaxation_cycles.is_some(), "{var}: the spread pair is missing");
    }
}
