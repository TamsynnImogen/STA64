//! The two stock Armada II maps carry their Collect Latinum rule in MapDetails.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, MapObjective, OdfIndex, Profile, Races};
use sta_core::{Fixed, PlayerId, TeamId};
use sta_sim::{Sim, WorldSource};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};

#[test]
fn stock_collect_latinum_maps_use_the_authored_goal() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    assert!(!races.can_play_collect_latinum("borg"));
    assert!(!races.can_play_collect_latinum("species8472"));
    assert!(races.can_play_collect_latinum("federation"));
    for (stem, seats) in [("mp04colat", 4), ("mp08colat", 8)] {
        let bytes = vfs.read(&format!("bzn/{stem}.bzn")).unwrap().unwrap();
        let source = sta_bzn::parse(&bytes).unwrap();
        assert_eq!(source.latinum_goal, Some(15_000.0), "{stem}");
        let converted = MapDef::convert_bzn_named_in(&source, stem, &db, &vfs, &index);
        let goal = Fixed::from_int(15_000);
        assert_eq!(converted.map.objective, MapObjective::CollectLatinum { goal });
        assert_eq!(converted.map.starts.len(), seats);
        let owner = PlayerId(0);
        let mut sim = Sim::from_setup_with_starts(&GameSetup {
            seed: 1,
            map: Arc::new(converted.map),
            content: db.clone(),
            players: (0..2).map(|id| PlayerSetup {
                id: PlayerId(id),
                team: TeamId(id),
                race: "federation".into(),
                control: Control::Human,
            }).collect(),
            options: GameOptions::default(),
        }, &races).0;
        assert_eq!(sim.winners(), None);
        let reached = sim.step(&[Command {
            player: PlayerId::BENCH,
            seq: 0,
            kind: CommandKind::Edit(Edit::Cargo(owner, 1, goal)),
        }]);
        assert_eq!(sim.winners(), Some(vec![owner]), "{stem}");
        assert!(reached.view.players.iter().all(|p| !p.eliminated));
        assert_eq!(Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap().digest(), reached.view.digest);
        println!("{stem}: {seats} starts, {} Latinum to win, both fleets intact", goal.to_f32());
    }
}
