//! CON-51, install-gated: the income keys of orbital mining parse from the
//! installs without warnings, and the Armada II family's data obeys the
//! general rules. Absent installs are skipped. Key names read from data;
//! `p_mining` eligibility read from the executable, static; the free-unit
//! extension follows #1091's shipped implementation and data, not measured.

use std::path::Path;

use sta_content::{ContentDb, OdfIndex, Profile, Warning};
use sta_vfs::Vfs;

const ROOTS: &str = "Star Trek Armada II Fleet Operations Roots";
const KEYS: [&str; 7] = ["miningMultiplier", "resourcesCanHandle", "miningRate", "trickleAmount", "trickleMiningRateFraction", "isInfinite", "miningRateModifier"];

fn load(root: &Path, modname: Option<&str>, required: bool) -> Option<(ContentDb, Vec<Warning>, Vfs, OdfIndex)> {
    if !root.is_dir() {
        eprintln!("{}: skipped, not installed", root.display());
        return None;
    }
    let vfs = match Vfs::mount_install(root, modname) {
        Ok(v) => v,
        Err(e) if required => panic!("{}: configured install did not mount: {e}", root.display()),
        Err(_) => {
            let mut v = Vfs::default();
            v.push_dir("root".into(), root.to_path_buf()).ok()?;
            v
        }
    };
    let (index, _) = OdfIndex::build(&vfs);
    let (db, w) = match ContentDb::load(&vfs, &index) {
        Ok(loaded) => loaded,
        Err(e) if required => panic!("{}: configured install did not load: {e}", root.display()),
        Err(_) => return None,
    };
    Some((db, w, vfs, index))
}

fn about_keys(w: &[Warning]) -> Vec<String> {
    w.iter().map(|w| format!("{w:?}")).filter(|s| KEYS.iter().any(|k| s.contains(k)) || s.contains("amt")).collect()
}

#[test]
fn installs_parse_the_income_keys_without_warnings() {
    let cases = vec![
        ("A2", sta_testkit::game_root("Star Trek Armada II (Stock)"), None, true, false),
        ("Classic", sta_testkit::game_root(ROOTS), Some("STA2 Classic Mod"), true, false),
        ("Classic Enhanced", sta_testkit::game_root(ROOTS), Some("STA2 Classic Mod Enhanced Gameplay"), true, false),
        ("FO 3.2.7", sta_testkit::game_root("Star Trek Armada II Fleet Operations"), None, false, false),
        ("DW", sta_testkit::game_root("Star Trek Armada II Dominion War"), None, false, false),
        ("Roots", sta_testkit::game_root(ROOTS), None, false, false),
        ("A1", sta_testkit::game_root("Star Trek Armada"), None, false, false),
    ];
    for (label, root, modname, a2_data, required) in cases {
        let Some((db, warnings, vfs, index)) = load(&root, modname, required) else { continue };
        let bad = about_keys(&warnings);
        assert!(bad.is_empty(), "{label}: {bad:?}");
        let mut stations = 0;
        let mut other_stations = 0;
        let mut checked = 0;
        for u in db.units() {
            if let Some(m) = u.station_mining {
                stations += 1;
                // A computer player founds bases for the last three by the resources they declare.
                assert!(matches!(u.class.0.as_str(), "p_mining" | "starbase" | "mining" | "trading_station") || u.free_unit.is_some(), "{label}: {}", u.odf);
                if u.class.0 != "p_mining" {
                    other_stations += 1;
                    assert_eq!(m.multiplier, None, "{label}: {}", u.odf);
                    assert!(m.can_handle.is_some(), "{label}: {}", u.odf);
                }
                // A keyed station has a resource mask or an orbital multiplier.
                assert!(m.can_handle.is_some() || m.multiplier.is_some(), "{label}");
            }
            // The node key rule: a node whose ODF says `isInfinite` 1 is typed infinite, one that
            // says 0 is typed finite, one without the key carries none.
            if u.resource.is_some() {
                let unit = sta_odf::resolve_layered(&u.odf, &mut |n, v| index.load(&vfs, n, v)).ok();
                let node = unit
                    .as_ref()
                    .and_then(|o| o.str("resource").map(|t| t.trim().to_owned()))
                    .and_then(|t| sta_odf::resolve_layered(&t, &mut |n, v| index.load(&vfs, n, v)).ok());
                if let Some(node) = node {
                    checked += 1;
                    assert_eq!(u.node_income.and_then(|n| n.infinite), node.bool("isInfinite"), "{label}: {}", u.odf);
                }
            }
            if let Some(n) = u.node_income {
                assert!(u.resource.is_some(), "{label}: {}", u.odf);
                // Trickle keys come as a pair in the data.
                assert_eq!(n.trickle_amount.is_some(), n.trickle_fraction.is_some(), "{label}: {}", u.odf);
            }
        }
        eprintln!("{label}: {stations} stations with keys ({other_stations} not p_mining), {checked} nodes checked, profile {:?}", db.profile());
        if a2_data && db.profile() == Profile::Sta2Classic {
            // Every planet whose node takes an orbital station carries the rate and amounts.
            for u in db.units().filter(|u| u.can_have_orbital_station) {
                let n = u.node_income.unwrap_or_else(|| panic!("{label}: {} has no node income", u.odf));
                assert!(n.mining_rate.is_some_and(|r| r > sta_core::Fixed::ZERO), "{label}: {}", u.odf);
                assert!(n.amounts.iter().any(Option::is_some), "{label}: {}", u.odf);
            }
            assert!(db.units().any(|u| u.station_mining.is_some_and(|m| m.multiplier.is_some())), "{label}");
        }
    }
}

/// #1786: in every Armada II family install the freighters carry what they have a `max<slot>`
/// hold for, and none keeps a mining rate of its own (the freighter class reads none).
#[test]
fn armada2_family_freighters_hold_by_slot_and_read_no_rate() {
    let cases = vec![
        ("A2", sta_testkit::game_root("Star Trek Armada II (Stock)"), None),
        ("Classic Enhanced", sta_testkit::game_root(ROOTS), Some("STA2 Classic Mod Enhanced Gameplay")),
        ("FO 3.2.7", sta_testkit::game_root("Star Trek Armada II Fleet Operations"), None),
        ("DW", sta_testkit::game_root("Star Trek Armada II Dominion War"), None),
        ("Roots", sta_testkit::game_root(ROOTS), None),
    ];
    for (label, root, modname) in cases {
        let Some((db, ..)) = load(&root, modname, false) else { continue };
        if !db.profile().is_armada2() {
            continue;
        }
        let miners: Vec<_> = db.units().filter(|u| u.mines()).collect();
        assert!(miners.iter().all(|u| u.holds.is_some() && u.mining_rate == sta_core::Fixed::ZERO), "{label}");
        let carrying = miners.iter().filter(|u| u.holds.is_some_and(|h| h.iter().any(|v| *v > sta_core::Fixed::ZERO))).count();
        assert!(carrying > 0, "{label}: no freighter has a hold");
    }
}
