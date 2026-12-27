//! List the authored special weapons that still lack an order implementation on a mounted game.
//! Run with the installation variables in docs/GATED_TESTS.md and --ignored --nocapture.

use sta_content::{ContentDb, OdfIndex};
use sta_sim::specials::SpecialKind;
use std::collections::BTreeSet;

#[test]
#[ignore = "requires a mounted game to inventory its special weapons"]
fn mounted_special_weapons_with_a_button_but_no_order() {
    let install = sta_testkit::install_with_mod(sta_testkit::Kind::Any).expect("install required");
    let (vfs, profile) =
        sta_content::profile::mount_install(&install.root, install.active_mod.as_deref()).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, profile, &index).unwrap();
    let mounted: BTreeSet<_> = db
        .units()
        .flat_map(|unit| unit.hardpoints.iter().map(|mount| mount.weapon.key))
        .collect();
    let mut eligible = 0;
    let mut unknown = 0;
    for weapon in db.weapons() {
        if weapon.base.special != Some(true) || weapon.raw.i64("buttonSlot").unwrap_or(1) <= 0 {
            continue;
        }
        eligible += 1;
        if SpecialKind::of(weapon).is_none() {
            unknown += 1;
            eprintln!(
                "{}: {} / {}, mounted={}",
                weapon.odf,
                weapon.launcher.0,
                weapon.class.0,
                mounted.contains(&weapon.key)
            );
        }
    }
    assert!(eligible > 0, "the mount contains no eligible special weapons");
    eprintln!("{profile:?}: {eligible} button candidates; {unknown} without an order");
}
