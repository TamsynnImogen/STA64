//! Play the stock Armada II Assault deadlines with the authored defending side.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, MapObjective, OdfIndex, Profile, Races};
use sta_core::{Fixed, PlayerId, TICK_HZ, TeamId};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

#[test]
fn stock_assault_defenders_win_at_the_deadline_and_attackers_can_win_early() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    for (stem, seats, seconds, defending_race) in [
        ("mp04assault", 4u8, 1800, "federation"),
        ("mp08assault", 8, 3600, "species8472"),
    ] {
        let bytes = vfs.read(&format!("bzn/{stem}.bzn")).unwrap().unwrap();
        let source = sta_bzn::parse(&bytes).unwrap();
        assert_eq!(source.defend_time, Some(seconds as f32));
        let mut map = MapDef::convert_bzn_named_in(&source, stem, &db, &vfs, &index).map;
        let MapObjective::Assault { duration, starts } = &mut map.objective else {
            panic!("{stem}: wrong objective");
        };
        assert_eq!(*duration, Fixed::from_int(seconds));
        assert_eq!(starts.len(), usize::from(seats));
        for slot in starts.iter() {
            let defending = slot.slot < seats / 2;
            assert_eq!(slot.team, Some(u8::from(!defending)));
            assert_eq!(slot.race.as_deref(), Some(if defending { defending_race } else { "borg" }));
        }

        // A shorter timer exercises the same tick boundary in the regular test run.
        let deadline = if std::env::var_os("STA64_TEST_A2_FULL_ASSAULT_DURATION").is_some() {
            seconds as u64 * u64::from(TICK_HZ)
        } else {
            *duration = Fixed::ONE;
            u64::from(TICK_HZ)
        };
        let defender = PlayerId(0);
        let attacker = PlayerId(seats / 2);
        let players = [defender, attacker].into_iter().map(|id| {
            let lock = map.assault_start(id.0).unwrap();
            PlayerSetup {
                id, race: lock.race.clone().unwrap(), team: TeamId(lock.team.unwrap()),
                control: Control::Human,
            }
        }).collect();
        let setup = GameSetup {
            seed: 2, map: Arc::new(map), content: db.clone(), players, options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup_with_starts(&setup, &races).0;
        for _ in 0..deadline {
            sim.step(&[]);
            assert_eq!(sim.winners(), None);
        }
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
        assert_eq!(sim.winners(), Some(vec![defender]));
        assert_eq!(sim.view().assault.as_ref().unwrap().winners, sim.winners());
        assert!(sim.view().players.iter().all(|p| !p.eliminated));

        let mut defeated = Sim::from_setup_with_starts(&setup, &races).0;
        let destroy: Vec<_> = defeated.view().units.iter().filter(|u| u.owner == defender)
            .enumerate().map(|(i, u)| Command {
                player: PlayerId::BENCH, seq: i as u32, kind: CommandKind::Edit(Edit::Kill(u.id)),
            }).collect();
        defeated.step(&destroy);
        assert_eq!(defeated.winners(), Some(vec![attacker]));
        for _ in 0..=TICK_HZ { defeated.step(&[]); }
        assert_eq!(defeated.winners(), Some(vec![attacker]));
        assert!(defeated.view().assault.as_ref().unwrap().winners.is_none());
        println!("{stem}: {seats} locked starts, {seconds}s authored, defenders won at tick {}", sim.view().tick);
    }
}
