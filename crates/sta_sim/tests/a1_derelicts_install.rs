//! Install-gated (STA64_TEST_DIR, the stock Armada I folder; skipped when unset), #1484:
//! every craft an Armada I map stores with no crew spawns derelict (weapons and engines off)
//! at health 0, and every other stored craft keeps its crew. The stock campaign has such
//! derelicts; their number is not asserted.

use std::path::Path;
use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex};
use sta_core::{Fixed, PlayerId, TeamId};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::UnitFlags;
use sta_sim::{Sim, WorldSource};
use sta_vfs::Vfs;

#[test]
fn stored_crewless_crafts_spawn_derelict_at_health_zero() {
    let Ok(dir) = std::env::var("STA64_TEST_DIR") else {
        eprintln!("SKIP: set STA64_TEST_DIR to the stock Armada I folder");
        return;
    };
    let vfs = Vfs::mount_install(Path::new(&dir), None).expect("mount the Armada I folder");
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).expect("load the install");
    let db = Arc::new(db);
    let (mut derelicts, mut problems) = (0, Vec::new());
    for path in vfs.list("bzn").into_iter().filter(|p| p.to_ascii_lowercase().ends_with(".bzn")) {
        let Some(Ok(data)) = vfs.read(&path) else { continue };
        let Ok(bzn) = sta_bzn::parse(&data) else { continue };
        let map = MapDef::convert_bzn_in(&bzn, &db, &vfs, &index).map;
        // Only map objects that are unit definitions spawn (the rule in `Sim::from_setup`).
        let spawns = |odf: &str| db.key(odf).and_then(|k| db.unit(k)).is_some_and(|d| d.a1_officer_upgrade_gain.is_none());
        let stored: Vec<_> = map.objects.iter().filter(|o| spawns(&o.odf)).map(|o| o.initial).collect();
        let players = (0..9).map(|i| PlayerSetup { id: PlayerId(i), team: TeamId(i), race: String::new(), control: Control::Idle }).collect();
        let setup = GameSetup { seed: 1, map: Arc::new(map), content: Arc::clone(&db), players, options: GameOptions::default() };
        let sim = Sim::from_setup(&setup);
        let view = sim.view();
        // Map objects spawn in order, one entity each, before anything else.
        for (unit, initial) in view.units.iter().zip(&stored) {
            let Some(initial) = initial else { continue };
            let off = unit.flags.contains(UnitFlags::WEAPONS_OFF) && unit.flags.contains(UnitFlags::ENGINES_OFF);
            let crewless = initial.crew < Fixed::ONE && unit.crew.is_some_and(|c| c[1] > Fixed::ZERO);
            if crewless {
                derelicts += 1;
                if !off || unit.hull[0] > Fixed::from_bits(1) {
                    problems.push(format!("{path}: entity {:?} stored without crew is not a derelict at health 0", unit.id));
                }
            } else if off || unit.crew.is_some_and(|c| c[0] != initial.crew.min(c[1])) {
                problems.push(format!("{path}: entity {:?} lost its stored crew", unit.id));
            }
        }
    }
    assert!(problems.is_empty(), "{problems:?}");
    assert!(derelicts > 0, "the stock campaign has stored derelicts");
}
