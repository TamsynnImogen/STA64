//! Start the two stock Armada II Defend Planet maps and lose an assigned colony.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, MapObjective, OdfIndex, Profile, Races};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

#[test]
fn stock_defenders_start_with_the_nearest_colony_and_lose_their_fleet_when_it_falls() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    assert!(!races.can_play_objective("species8472", &MapObjective::DefendPlanet));
    for (stem, seats) in [("mp04defplan", 4), ("mp08defplan", 8)] {
        let bytes = vfs.read(&format!("bzn/{stem}.bzn")).unwrap().unwrap();
        let source = sta_bzn::parse(&bytes).unwrap();
        let converted = MapDef::convert_bzn_named_in(&source, stem, &db, &vfs, &index);
        assert_eq!(converted.map.objective, MapObjective::DefendPlanet);
        assert_eq!(converted.map.starts.len(), seats);
        let mut setup = GameSetup {
            seed: 5,
            map: Arc::new(converted.map),
            content: db.clone(),
            players: (0..seats as u8).map(|id| PlayerSetup {
                id: PlayerId(id), team: TeamId(id), race: "federation".into(), control: Control::Human,
            }).collect(),
            options: GameOptions::default(),
        };
        let full = Sim::from_setup_with_starts(&setup, &races).0;
        let initial = full.view();
        assert_eq!(initial.defended_planets.len(), seats);
        for &(owner, planet) in &initial.defended_planets {
            let colony = initial.unit(planet.unwrap()).unwrap();
            let start = setup.map.start_for(owner.0).unwrap().pos;
            let squared = |pos: Vec3| {
                let start = start.to_f32();
                pos.to_f32().into_iter().zip(start).map(|(a, b)| {
                    let delta = a - b;
                    delta * delta
                }).sum::<f32>()
            };
            assert!(initial.units.iter().filter(|unit| db.unit(unit.def).unwrap().planet_colonizable)
                .all(|candidate| squared(colony.pos) <= squared(candidate.pos)));
            assert_eq!(colony.owner, owner, "{stem} player {}", owner.0);
            assert_eq!(full.planet_population(colony.id), Some(Fixed::from_int(3000)));
            assert_eq!(colony.crew.unwrap()[0], Fixed::from_int(100));
        }
        setup.players.truncate(2);
        let mut sim = Sim::from_setup_with_starts(&setup, &races).0;
        assert_eq!(sim.winners(), None);
        let defender = PlayerId(1);
        let planet = sim.view().defended_planets[1].1.unwrap();
        let transfer = Command {
            player: PlayerId::BENCH, seq: 0,
            kind: CommandKind::Edit(Edit::Team(planet, PlayerId(0))),
        };
        let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let commands = std::slice::from_ref(&transfer);
        let lost = sim.step(commands);
        let restored = back.step(commands);
        assert_eq!(lost.view.digest, restored.view.digest);
        assert_eq!(lost.events, restored.events);
        assert!(lost.events.contains(&SimEvent::DefendedPlanetLost { owner: defender }));
        assert!(lost.events.contains(&SimEvent::PlayerEliminated { player: defender }));
        assert!(!lost.view.units.iter().any(|u| u.owner == defender));
        assert_eq!(sim.winners(), Some(vec![PlayerId(0)]));
        println!("{stem}: {seats} verified colonies, loss of ownership eliminates the defender");
    }
}
