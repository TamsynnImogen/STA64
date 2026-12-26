//! The start of a Roots match explores the map's moons for each seat: the weapons that do it look for the hidden craft
//! that stands on every moon. A human or idle seat sees the moon itself for a moment; for a computer seat the mod places
//! craft of its own around the moon instead, which its planner takes for explored ground. See docs/GATED_TESTS.md.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex, Profile, Races};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::{Sim, WorldSource};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_testkit::Kind;

#[test]
fn an_installed_match_starts_with_its_moons_explored() {
    let Some(install) = sta_testkit::install_with_mod(Kind::ModFamily) else { return };
    let vfs = install.mount().expect("the install mounts");
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Fo4);
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    let names = sta_content::race::skirmish_races(&races, &db);
    let mut paths: Vec<_> = vfs.list("bzn").into_iter().filter(|p| p.ends_with(".bzn")).collect();
    paths.sort();
    const COMPUTER: u8 = 1;
    let mut maps = 0;
    for path in paths {
        let Some(Ok(bytes)) = vfs.read(&path) else { continue };
        let Ok(source) = sta_bzn::parse(&bytes) else { continue };
        if !source.mission_type.trim().to_ascii_lowercase().starts_with("mp") {
            continue;
        }
        let map = MapDef::convert_bzn_in(&source, &db, &vfs, &index).map;
        let unit = |odf: &str| db.key(odf).and_then(|k| db.unit(k));
        let moons: Vec<Vec3> = map.objects.iter().filter(|o| unit(&o.odf).is_some_and(|u| u.resource.is_some())).map(|o| o.pos).collect();
        let marked: Vec<Vec3> = map.objects.iter().filter(|o| unit(&o.odf).is_some_and(|u| u.hidden) && moons.contains(&o.pos)).map(|o| o.pos).collect();
        // A start in a corner, so that most moons are out of its ships' own sight.
        if map.starts.len() < 3 || marked.len() < 4 {
            continue;
        }
        // Whether the data places craft around the moons for a computer seat: a ship its race starts with has a
        // replacement weapon that acts for computer players and makes an armed effect object. Not every mod has one.
        let race = &names[usize::from(COMPUTER) % names.len()];
        let armed_effect = |odf: &str| unit(odf).is_some_and(|u| u.hull <= Fixed::ZERO && !u.hardpoints.is_empty());
        let reveals = races.get(race).unwrap().standard_units.iter().filter_map(|odf| unit(odf)).flat_map(|u| &u.hardpoints)
            .filter_map(|h| db.weapon(h.weapon.key)?.replace.as_ref()).filter(|r| r.instant[1])
            .any(|r| r.entries.iter().flat_map(|e| &e.classes).any(|c| armed_effect(&c.odf)));
        assert!(reveals || install.active_mod.is_some(), "map {maps}: without a mod named, the data places craft for a computer seat");
        let players = (0..3).map(|i| PlayerSetup {
            id: PlayerId(i), team: TeamId(i), race: names[usize::from(i) % names.len()].clone(),
            control: [Control::Human, Control::Ai("test".into()), Control::Idle][usize::from(i)].clone(),
        }).collect();
        let mut sim = Sim::from_setup_with_starts(&GameSetup {
            seed: 3, map: Arc::new(map), content: db.clone(), players, options: GameOptions::default(),
        }, &races).0;
        let seen = |sim: &Sim, seat| {
            let view = sim.view();
            let sight = view.sight.as_ref().unwrap();
            marked.iter().map(|m| sight.discs(PlayerId(seat)).chain(sight.exploring_discs(PlayerId(seat))).any(|d| d.covers(m.x, m.z))).collect::<Vec<_>>()
        };
        // How close to its moon a computer seat's craft must stand.
        let near = Fixed::from_int(1000);
        let start = [0, 2].map(|seat| seen(&sim, seat));
        let mut explored = start.clone();
        let mut visited = vec![false; marked.len()];
        for _ in 0..150 {
            sim.step(&[]);
            for (seat, explored) in [0, 2].into_iter().zip(&mut explored) {
                explored.iter_mut().zip(seen(&sim, seat)).for_each(|(e, now)| *e |= now);
            }
            let hidden: Vec<Vec3> = sim.view().units.iter()
                .filter(|u| u.owner == PlayerId(COMPUTER) && db.unit(u.def).is_some_and(|def| def.hidden && sta_sim::controller::pod_runs_controller(&db, def)))
                .map(|u| u.pos).collect();
            for (visited, moon) in visited.iter_mut().zip(&marked) {
                *visited |= hidden.iter().any(|at| (at.x - moon.x).abs() < near && (at.z - moon.z).abs() < near);
            }
        }
        let count = |v: &[bool]| v.iter().filter(|&&e| e).count();
        for (i, seat) in ["human", "idle"].into_iter().enumerate() {
            println!("map {maps}, {seat} seat: {} of {} moons seen at the start, {} within five seconds", count(&start[i]), marked.len(), count(&explored[i]));
        }
        println!("map {maps}, computer seat: its craft at {} of {} moons within five seconds", count(&visited), marked.len());
        assert!(explored.iter().flatten().all(|&e| e), "map {maps}: the human and the idle seat have seen every marked moon");
        assert!(visited.iter().all(|&v| v == reveals), "map {maps}: the computer seat had craft at every marked moon, or at none if the data places none ({reveals})");
        maps += 1;
        if maps == 3 {
            break;
        }
    }
    assert!(maps > 0, "no skirmish map with marked moons");
}
