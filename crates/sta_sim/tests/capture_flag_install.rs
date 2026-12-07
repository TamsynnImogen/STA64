//! Play an actual stock Capture the Flag map using its mounted flag, ships and tractor beam.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, MapObjective, OdfIndex, Profile, Races};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

#[test]
fn stock_flags_can_be_towed_to_a_starbase_and_eliminate_the_opponent() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    assert!(!races.can_play_objective("species8472", &MapObjective::CaptureTheFlag));
    for (stem, starts) in [("mp04ctf", 4), ("mp08ctf", 8)] {
        let bytes = vfs.read(&format!("bzn/{stem}.bzn")).unwrap().unwrap();
        let source = sta_bzn::parse(&bytes).unwrap();
        let converted = MapDef::convert_bzn_named_in(&source, stem, &db, &vfs, &index);
        assert_eq!(converted.map.objective, MapObjective::CaptureTheFlag);
        assert_eq!(converted.map.starts.len(), starts);
        let owner = PlayerId(0);
        let enemy = PlayerId(1);
        let setup = GameSetup {
            seed: 6,
            map: Arc::new(converted.map),
            content: db.clone(),
            players: [owner, enemy].into_iter().map(|id| PlayerSetup {
                id, team: TeamId(id.0), race: "federation".into(), control: Control::Human,
            }).collect(),
            options: GameOptions::default(),
        };
        let mut sim = Sim::from_setup_with_starts(&setup, &races).0;
        let view = sim.view();
        assert_eq!(view.match_flags.len(), 2);
        assert_eq!(view.units.iter().filter(|u| u.owner == owner && db.name(u.def) == Some("fconst")).count(), 2);
        let flag = view.match_flags.iter().find(|&&(player, _)| player == enemy).unwrap().1;
        let base = view.units.iter().find(|u| u.owner == owner && db.unit(u.def).unwrap().is_starbase).unwrap();
        let tug = view.units.iter().find(|u| u.owner == owner && db.name(u.def) == Some("fconst")).unwrap().id;
        let flag_pos = view.unit(flag).unwrap().pos;
        assert_eq!(flag_pos, setup.map.start_for(enemy.0).unwrap().pos);
        let beside = Vec3 { x: flag_pos.x + Fixed::from_int(80), ..flag_pos };
        let mut prepare: Vec<_> = view.units.iter().filter(|unit| unit.owner == enemy)
            .enumerate().map(|(seq, unit)| Command {
                player: PlayerId::BENCH, seq: seq as u32,
                kind: CommandKind::Edit(Edit::Weapons(unit.id, false)),
            }).collect();
        prepare.push(Command {
            player: PlayerId::BENCH, seq: u32::MAX,
            kind: CommandKind::Edit(Edit::Position(tug, beside)),
        });
        sim.step(&prepare);
        let target = Target::Entity(flag);
        let slot = (0..8).find(|&slot| sta_sim::specials::a2_special_target_ok(&sim.view(), &db, tug, slot, target))
            .expect("construction ship can target the enemy flag");
        let cast = sim.step(&[Command {
            player: owner, seq: 0,
            kind: CommandKind::Order(Order::Special { units: vec![tug], slot, target }),
        }]);
        assert!(cast.events.iter().any(|event| matches!(event, SimEvent::Fired { shooter, target: Target::Entity(to), .. } if *shooter == tug && *to == flag)));
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let goal = Vec3 { x: base.pos.x + Fixed::from_int(140), ..base.pos };
        let travel = Command {
            player: owner, seq: 1,
            kind: CommandKind::Order(Order::Move { units: vec![tug], to: goal, queue: false, mode: None }),
        };
        let orders = std::slice::from_ref(&travel);
        assert_eq!(sim.step(orders).view.digest, restored.step(orders).view.digest);
        let mut captured = None;
        for _ in 0..18_000 {
            let live = sim.step(&[]);
            assert_eq!(live.view.digest, restored.step(&[]).view.digest);
            if live.events.iter().any(|event| matches!(event, SimEvent::FlagCaptured { owner: lost, by } if *lost == enemy && *by == owner)) {
                captured = Some(live.view.tick);
                break;
            }
        }
        assert!(captured.is_some(), "{stem}: tug {:?}, flag {:?}, base {:?}", sim.view().unit(tug).map(|u| u.pos), sim.view().unit(flag).map(|u| u.pos), base.pos);
        assert_eq!(sim.winners(), Some(vec![owner]));
        assert!(!sim.view().units.iter().any(|u| u.owner == enemy));
        println!("{stem}: {starts} starts, captured the opposing flag at tick {}", captured.unwrap());
    }
}
