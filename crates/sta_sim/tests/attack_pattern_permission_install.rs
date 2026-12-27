//! Run with an Armada II family installation selected through sta_testkit.
use sta_content::{ContentDb, OdfIndex};
use sta_sim::movement::approach::can_set_attack_mode;
use sta_testkit::{Kind, install_with_mod};

#[test]
#[ignore = "requires an Armada II family installation"]
fn mounted_ordered_patterns_require_the_combat_bit() {
    let mount = install_with_mod(Kind::Any).expect("set an installation for this check");
    let (vfs, profile) = sta_content::profile::mount_install(&mount.root, mount.active_mod.as_deref()).unwrap();
    assert!(profile.is_armada2());
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, profile, &index).unwrap();
    let mut permitted = 0;
    let mut refused = 0;
    for def in db.units().filter(|u| !u.hardpoints.is_empty()) {
        if def.combat_orders_refused {
            assert!(!can_set_attack_mode(&db, def), "{}", def.odf);
            refused += 1;
        } else if can_set_attack_mode(&db, def) {
            permitted += 1;
        }
    }
    eprintln!("{profile:?}: {permitted} armed definitions offer patterns, {refused} lack the command bit");
    assert!(permitted > 0 && refused > 0, "the mount must exercise both outcomes");
}
