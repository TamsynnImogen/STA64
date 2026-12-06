//! Mount both stock Armada II Colonize Planets maps and play the ownership rule.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, MapObjective, OdfIndex, Profile, Races};
use sta_core::{PlayerId, TeamId};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

#[test]
fn allied_seats_win_when_they_own_a_majority_of_stock_planets() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    for (stem, seats) in [("mp04colplan", 4), ("mp08colplan", 8)] {
        let bytes = vfs.read(&format!("bzn/{stem}.bzn")).unwrap().unwrap();
        let source = sta_bzn::parse(&bytes).unwrap();
        let converted = MapDef::convert_bzn_named_in(&source, stem, &db, &vfs, &index);
        assert_eq!(converted.map.objective, MapObjective::ColonizePlanets);
        assert_eq!(converted.map.starts.len(), seats);
        let setup = GameSetup {
            seed: 1,
            map: Arc::new(converted.map),
            content: db.clone(),
            players: (0..3).map(|id| PlayerSetup {
                id: PlayerId(id), team: TeamId(u8::from(id == 2)),
                race: "federation".into(), control: Control::Human,
            }).collect(),
            options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup_with_starts(&setup, &races).0;
        let initial = sim.view();
        let planets: Vec<_> = initial.units.iter().filter(|u| db.unit(u.def).unwrap().planet_colonizable).collect();
        let required = initial.planet_majority.as_ref().unwrap().required();
        assert!(planets.len() >= 3, "{stem} only registered {} planets", planets.len());
        assert_eq!(required, planets.len() / 2 + 1);
        assert!(planets.iter().all(|p| initial.players.iter().all(|seat| seat.id != p.owner)));

        let claims: Vec<_> = planets.iter().take(required).enumerate().map(|(i, planet)| Command {
            player: PlayerId::BENCH,
            seq: i as u32,
            kind: CommandKind::Edit(Edit::Team(planet.id, PlayerId((i % 2) as u8))),
        }).collect();
        sim.step(&claims[..required - 1]);
        assert_eq!(sim.winners(), None);
        let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let live = sim.step(&claims[required - 1..]);
        assert_eq!(live.view.digest, back.step(&claims[required - 1..]).view.digest);
        assert_eq!(sim.winners(), Some(vec![PlayerId(0), PlayerId(1)]));
        assert_eq!(back.winners(), sim.winners());
        assert!(live.view.players.iter().all(|p| !p.eliminated));
        assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap().winners(), sim.winners());
        println!("{stem}: {required}/{} planets trigger an allied victory", planets.len());
    }
}
