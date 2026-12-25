//! Install-gated: under Fleet Operations 4 and Roots a special weapon has a palette button only when the team's tech
//! tree lists it as an object of its own and not as not buildable (the hooks' tree lookup, static; the rule
//! `sta64_ui::ui::hud::commands::specials::possible` applies). On a real install most specials that the buildable units carry
//! and that would take a list place keep their button: losing most of them would mean the rule or STA64's tree reading
//! is wrong for that game. Prints the specials that lose it, for a check by eye; nothing from the install is kept.
//!
//! - `STA64_TEST_EVOLUTION_INSTALL`: a Fleet Operations 4 (Evolution) root.
//! - `STA64_TEST_ROOTS_INSTALL`: a Roots root.
//!
//! Each skips when its variable is not set.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sta_content::{ContentDb, OdfIndex, Profile};
use sta_vfs::Vfs;

#[test]
fn most_specials_of_buildable_units_keep_their_button_under_the_hook_tree_rule() {
    for (var, profile) in [("STA64_TEST_EVOLUTION_INSTALL", Profile::FleetOps4), ("STA64_TEST_ROOTS_INSTALL", Profile::Fo4)] {
        let Some(root) = std::env::var_os(var).map(PathBuf::from) else {
            eprintln!("SKIP: {var} not set");
            continue;
        };
        let vfs = Vfs::mount_install(&root, None).unwrap_or_else(|e| panic!("{var}: {e}"));
        let (index, _) = OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile, "{var}");
        let tree = db.tech_tree().unwrap_or_else(|| panic!("{var}: no tech tree"));
        // Specials with a list place carried by units the tree lets a player build.
        let mut kept = BTreeSet::new();
        let mut lost = BTreeSet::new();
        for unit in db.units().filter(|u| tree.entry(&u.odf).is_some_and(|e| !e.withheld)) {
            for hp in &unit.hardpoints {
                let Some(weapon) = db.weapon(hp.weapon.key) else { continue };
                if weapon.base.special != Some(true) || weapon.raw.i64("buttonSlot").unwrap_or(1) <= 0 {
                    continue;
                }
                if tree.entry(&weapon.odf).is_some_and(|e| !e.withheld) {
                    kept.insert(weapon.odf.clone());
                } else {
                    lost.insert((unit.odf.clone(), weapon.odf.clone()));
                }
            }
        }
        let lost_weapons: BTreeSet<&String> = lost.iter().map(|(_, w)| w).collect();
        eprintln!("{var}: {} specials keep their button, {} lose it", kept.len(), lost_weapons.len());
        for (unit, weapon) in &lost {
            eprintln!("  {unit}: {weapon}");
        }
        assert!(kept.len() > lost_weapons.len(), "{var}: most specials of buildable units lose their button");
    }
}
