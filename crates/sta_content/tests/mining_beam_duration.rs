//! A mining beam's `lifeSpan` reaches its weapon's `duration` although its ordnance class
//! (`minebm`) is not one of the drawn beam classes. Authored numbers; the install-gated part
//! asserts the rule on real data and no values.

use std::collections::BTreeSet;

use sta_content::{ContentDb, OdfIndex, Overrides, Profile, WeaponKind, odf::load_with};
use sta_vfs::Vfs;

fn db(class: &str) -> ContentDb {
    db_with(Profile::Sta2Classic, class, "")
}

/// `more`: lines added to the ordnance.
fn db_with(profile: Profile, class: &str, more: &str) -> ContentDb {
    let ord = format!("classLabel = \"{class}\"\nlifeSpan = 2.0\nshotSpeed = 1000\n{more}");
    let files = [
        ("w_a", "wpnName = \"a\"\nclassLabel = \"cannon\"\nordName = \"o_a\"\nrange = 150\nshotDelay = 3\n".to_owned()),
        ("o_a", ord),
    ];
    let stems: Vec<String> = files.iter().map(|f| f.0.to_owned()).collect();
    load_with(profile, &Overrides::default(), &stems, &mut |n, v| {
        files.iter().find(|f| f.0 == n.trim_end_matches(".odf") && v == 0).map(|f| f.1.clone())
    })
    .unwrap()
    .0
}

#[test]
fn a_mining_beam_keeps_its_kind_and_takes_the_ordnance_life_span() {
    let d = db("minebm");
    let w = d.weapons().find(|w| w.odf == "w_a").unwrap();
    assert_eq!(w.kind, WeaponKind::Projectile);
    assert_eq!(w.duration, 60);
    // Another projectile class keeps no duration, as before.
    let d = db("torpedo");
    assert_eq!(d.weapons().find(|w| w.odf == "w_a").unwrap().duration, 0);
}

#[test]
fn an_armada_one_mining_beam_moves_the_sixth_damage_value() {
    let lump = |profile, class, value: &str| {
        let d = db_with(profile, class, &format!("damageBase = {value}\n"));
        let w = d.weapons().find(|w| w.odf == "w_a").unwrap();
        (w.damage, w.mining_lump)
    };
    let n = sta_core::Fixed::from_int;
    let list = "3 4 5 6 7 8";
    assert_eq!(lump(Profile::Sta1Classic, "minebm", list), (n(3), Some(n(8))));
    assert_eq!(lump(Profile::Sta1Classic, "minebm", "9"), (n(9), None), "one value stands for the whole list");
    assert_eq!(lump(Profile::Sta1Classic, "torpedo", list).1, None);
    assert_eq!(lump(Profile::Sta2Classic, "minebm", list).1, None);
    let hash = |value: &str| db_with(Profile::Sta1Classic, "minebm", &format!("damageBase = {value}\n")).hash();
    assert_ne!(hash(list), hash("3 4 5 6 7 9"));
}

#[test]
fn install_orbital_stations_with_a_multiplier_have_a_beam_with_a_positive_duration() {
    let roots = "Star Trek Armada II Fleet Operations Roots";
    // The last column: whether the game has such stations.
    for (dir, modname, has) in [
        ("Star Trek Armada II (Stock)", None, true), (roots, Some("STA2 Classic Mod"), true),
        ("Star Trek Armada II Fleet Operations", None, false), (roots, None, false),
    ] {
        let root = sta_testkit::game_root(dir);
        if !root.is_dir() {
            eprintln!("{dir}: skipped, not installed");
            continue;
        }
        let vfs = match Vfs::mount_install(&root, modname) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let (index, _) = OdfIndex::build(&vfs);
        let Ok((db, _)) = ContentDb::load(&vfs, &index) else { continue };
        // A station without `miningMultiplier` takes the engine's one, so a file that others only include has one too,
        // without a weapon: the stations somebody can build count, and those with another multiplier.
        let built: BTreeSet<_> = db.units().flat_map(|u| u.build.list.iter().map(|item| item.key)).collect();
        let mut checked = 0;
        for u in db.units().filter(|u| {
            u.station_mining.and_then(|m| m.multiplier).is_some_and(|m| built.contains(&u.key) || m != sta_core::Fixed::ONE)
        }) {
            let beam = u.hardpoints.iter().filter_map(|h| db.weapon(h.weapon.key)).find(|w| w.class.0 == "minebm");
            let beam = beam.unwrap_or_else(|| panic!("{dir}: {} has no mining beam", u.odf));
            assert!(beam.duration > 0, "{dir}: {} beam duration", u.odf);
            assert!(beam.refire > 0 && beam.duration <= beam.refire, "{dir}: {} pulse fits its period", u.odf);
            checked += 1;
        }
        println!("{dir}: {checked} orbital stations");
        assert!(checked > 0 || !has, "{dir}: no orbital station anybody builds");
    }
}
