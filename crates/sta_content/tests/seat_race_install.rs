//! SIM-54, install-gated: every installed profile loads the race keys the sim
//! reads for a team's race (`maxOfficerMultiplier`, the derived or authored
//! latinum factor) and `MAX_CREW`. Absent installs are skipped. Read from data.

use sta_content::{ContentDb, OdfIndex};
use sta_core::Fixed;
use sta_vfs::Vfs;

const ROOTS: &str = "Star Trek Armada II Fleet Operations Roots";

fn load(dir: &str, modname: Option<&str>) -> Option<ContentDb> {
    let root = sta_testkit::game_root(dir);
    if !root.is_dir() {
        eprintln!("{dir}: skipped, not installed");
        return None;
    }
    let vfs = match Vfs::mount_install(&root, modname) {
        Ok(v) => v,
        Err(_) => {
            let mut v = Vfs::default();
            v.push_dir(dir.into(), root.clone()).ok()?;
            v
        }
    };
    let (index, _) = OdfIndex::build(&vfs);
    ContentDb::load(&vfs, &index).ok().map(|(db, _)| db)
}

#[test]
fn every_installed_profile_loads_the_seat_race_rules() {
    let cases = [
        ("A1", "Star Trek Armada", None),
        ("A2", "Star Trek Armada II (Stock)", None),
        ("Classic", ROOTS, Some("STA2 Classic Mod")),
        ("Classic Enhanced", ROOTS, Some("STA2 Classic Mod Enhanced Gameplay")),
        ("FO 3.2.7", "Star Trek Armada II Fleet Operations", None),
        ("DW", "Star Trek Armada II Dominion War", None),
        ("Roots", ROOTS, None),
    ];
    for (label, dir, modname) in cases {
        let Some(db) = load(dir, modname) else { continue };
        let rules = db.rules();
        let spec = rules.seat_race("species8472");
        let borg = rules.seat_race("borg");
        let max_crew = rules.crew().and_then(|c| c.max_crew);
        eprintln!("{label}: species8472 {spec:?}, borg {borg:?}, MAX_CREW {max_crew:?}");
        match label {
            // Only species8472 sets maxOfficerMultiplier (0.24) in A2 stock and Classic (read from data).
            "A2" | "Classic" | "Classic Enhanced" => {
                assert_eq!(spec.officer_multiplier, Fixed::from_f64(0.24f32 as f64), "{label}");
                assert_eq!(max_crew, Some(99999), "{label}");
            }
            "A1" => assert_eq!(spec.officer_multiplier, Fixed::ONE, "{label}: A1 has no such key"),
            _ => assert_eq!(spec.officer_multiplier, Fixed::ONE, "{label}"),
        }
        // The Borg latinum exemption is stock Armada II's only: Armada I has no latinum, the Fleet
        // Operations hooks remove the name test or replace it with the race `uses<resource>` flags.
        // The Classic mods run on the Roots engine (profile Fo4) and free the race of latinum with
        // the race flag instead (read from data).
        let want = if label == "A2" { Fixed::ZERO } else { Fixed::ONE };
        assert_eq!(borg.latinum_scale, want, "{label}");
        assert_eq!(borg.officer_multiplier, Fixed::ONE, "{label}");
        let unused = matches!(label, "Classic" | "Classic Enhanced");
        assert_eq!(borg.unused, [false, unused, false, false], "{label}");
        // No other race of any install changes the cap or the cost.
        assert_eq!(rules.seat_race("federation").latinum_scale, Fixed::ONE, "{label}");
    }
}
