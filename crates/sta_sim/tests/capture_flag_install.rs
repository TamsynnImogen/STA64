//! Play an actual stock Capture the Flag map using its mounted flag, ships and tractor beam.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, MapObjective, OdfIndex, Profile, Races, Region, RegionShape};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

/// How the flag's way home ended.
#[derive(Debug, PartialEq)]
enum Way {
    /// Captured at this tick.
    Home(u64),
    /// The beam let go at this tick, with the tug in a nebula that switches weapons off.
    DroppedInNebula(u64),
}

fn switches_weapons_off(db: &ContentDb, region: &Region) -> bool {
    db.key(&region.odf).and_then(|key| db.unit(key)).and_then(|unit| unit.nebula_effects).is_some_and(|effects| effects.disable_weapons)
}

/// An ordinary order home brings the flag home and the opponent is out, on a map with nebulae on the way that switch
/// weapons off too. Ordered into such a nebula, the tug loses the flag there, as in the original (read from the
/// executable, static; measured).
#[test]
fn stock_flags_can_be_towed_to_a_starbase_and_eliminate_the_opponent() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let races = Races::load(&vfs, &index).0;
    assert!(!races.can_play_objective("species8472", &MapObjective::CaptureTheFlag));
    for (stem, starts, into_nebula) in [("mp04ctf", 4, false), ("mp04ctf", 4, true), ("mp08ctf", 8, false)] {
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
        let goal = if into_nebula {
// The nearest one: a long way could pass a neutral starbase, which takes the flag too.
            setup.map.regions.iter().filter(|region| switches_weapons_off(&db, region)).filter_map(|region| match region.shape {
                // Some lie too high or too low to reach the plane the craft fly in.
                RegionShape::Sphere { centre, radius } if centre.y.abs() < radius / Fixed::from_int(2) => Some(Vec3 { y: Fixed::ZERO, ..centre }),
                _ => None,
            }).min_by_key(|at| (at.x - flag_pos.x).abs() + (at.z - flag_pos.z).abs()).expect("the map has such a nebula")
        } else {
            Vec3 { x: base.pos.x + Fixed::from_int(140), ..base.pos }
        };
        let travel = Command {
            player: owner, seq: 1,
            kind: CommandKind::Order(Order::Move { units: vec![tug], to: goal, queue: false, mode: None }),
        };
        let orders = std::slice::from_ref(&travel);
        assert_eq!(sim.step(orders).view.digest, restored.step(orders).view.digest);
        let mut way = None;
        let mut stuck = 0;
        for _ in 0..18_000 {
            let live = sim.step(&[]);
            assert_eq!(live.view.digest, restored.step(&[]).view.digest);
            stuck += live.events.iter().filter(|event| matches!(event, SimEvent::OrderAbandoned { .. })).count();
            if live.events.iter().any(|event| matches!(event, SimEvent::FlagCaptured { owner: lost, by } if *lost == enemy && *by == owner)) {
                way = Some(Way::Home(live.view.tick));
                break;
            }
            if live.events.iter().any(|event| matches!(event, SimEvent::FlagTowChanged { owner: lost, towing: false, .. } if *lost == enemy)) {
                let at = sim.view().unit(tug).unwrap().pos;
                let inside = setup.map.regions.iter().filter(|region| switches_weapons_off(&db, region)).any(|region| match region.shape {
                    RegionShape::Sphere { centre, radius } => {
                        let (dx, dz) = (at.x - centre.x, at.z - centre.z);
                        (dx * dx + dz * dz).sqrt() < radius
                    }
                    _ => false,
                });
                assert!(inside, "{stem}: dropped in open space at {at:?}");
                way = Some(Way::DroppedInNebula(live.view.tick));
                break;
            }
        }
        println!("{stem}: {starts} starts, into a nebula {into_nebula}: {way:?}, {stuck} orders given up");
        assert_eq!(stuck, 0, "{stem}: orders given up");
        if into_nebula {
            assert!(matches!(way, Some(Way::DroppedInNebula(_))), "{stem}: {way:?}");
            continue;
        }
        assert!(matches!(way, Some(Way::Home(_))), "{stem}: {way:?}, tug {:?}, flag {:?}, base {:?}", sim.view().unit(tug).map(|u| u.pos), sim.view().unit(flag).map(|u| u.pos), base.pos);
        assert_eq!(sim.winners(), Some(vec![owner]));
        assert!(!sim.view().units.iter().any(|u| u.owner == enemy));
    }
}
