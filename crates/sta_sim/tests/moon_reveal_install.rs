//! The start of a Roots match shows each seat the map's moons: the weapons that do it look for the hidden craft that
//! stands on every moon. See docs/GATED_TESTS.md.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex, Profile, Races};
use sta_core::{PlayerId, TeamId, Vec3};
use sta_sim::{Sim, WorldSource};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_testkit::Kind;

#[test]
fn an_installed_match_starts_with_its_moons_explored() {
    let Some(vfs) = sta_testkit::install_with_mod(Kind::ModFamily).and_then(|install| install.mount()) else { return };
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Fo4);
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    let names = sta_content::race::skirmish_races(&races, &db);
    let mut paths: Vec<_> = vfs.list("bzn").into_iter().filter(|p| p.ends_with(".bzn")).collect();
    paths.sort();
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
        let start = [0, 1, 2].map(|seat| seen(&sim, seat));
        let mut explored = start.clone();
        for _ in 0..150 {
            sim.step(&[]);
            for (seat, explored) in explored.iter_mut().enumerate() {
                explored.iter_mut().zip(seen(&sim, seat as u8)).for_each(|(e, now)| *e |= now);
            }
        }
        let count = |v: &[bool]| v.iter().filter(|&&e| e).count();
        for seat in 0..3 {
            println!("map {maps} seat {seat}: {} of {} moons seen at the start, {} within five seconds", count(&start[seat]), marked.len(), count(&explored[seat]));
        }
        assert!(explored.iter().flatten().all(|&e| e), "map {maps}: every marked moon, for the human, the computer and the idle seat");
        maps += 1;
        if maps == 3 {
            break;
        }
    }
    assert!(maps > 0, "no skirmish map with marked moons");
}
