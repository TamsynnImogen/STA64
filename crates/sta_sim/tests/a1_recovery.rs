use std::sync::Arc;

use sta_content::{ContentDb, InitialState, MapDef, MapObject, Profile, RaceRepair, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, TICK_HZ, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Subsystem};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

fn scenario(profile: Profile, class: &str, crew: i32, repair_time: i32, strength: i32) -> GameSetup {
    let mut ship = UnitDef::new("fixture", class);
    ship.race = "fixture".into();
    ship.hull = Fixed::from_int(250);
    ship.crew = Fixed::from_int(100);
    ship.system_hit_points[0] = Fixed::from_int(4);
    ship.repair.system_times[0] = Some(Fixed::from_int(repair_time));
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(ship).build().unwrap();
    let rules = Rules::default().with_race_repairs(vec![("fixture".into(), RaceRepair {
        strength: Some(Fixed::from_int(strength)), ..RaceRepair::default()
    })]);
    let objects = vec![MapObject {
        odf: "fixture".into(), owner: Some(0), pos: Vec3::from_f32([500.0, 0.0, 500.0]),
        heading: (Fixed::ZERO, Fixed::ONE), label: None,
        initial: Some(InitialState { crew: Fixed::from_int(crew), hull: Fixed::from_int(250), max_hull: Fixed::from_int(250) }),
    }];
    GameSetup {
        seed: 7, map: Arc::new(MapDef { objects, ..MapDef::empty() }), content: Arc::new(db.with_rules(rules)),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fixture".into(), control: Control::Human }],
        options: Default::default(),
    }
}

fn edit(edit: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(edit) }
}

fn id(sim: &Sim) -> EntityId {
    sim.view().units[0].id
}

fn engine(sim: &Sim) -> (bool, Fixed) {
    sim.subsystem_state(id(sim), Subsystem::Engines).unwrap()
}

fn advance(sim: &mut Sim, ticks: u64) {
    for _ in 0..ticks { sim.step(&[]); }
}

fn check(sim: &Sim, online: bool, damage: i32) {
    assert_eq!(engine(sim), (online, Fixed::from_int(damage)));
}

#[test]
fn partial_damage_repairs_in_whole_points_and_uses_the_authored_interval() {
    let mut sim = Sim::from_setup(&scenario(Profile::Sta1Classic, "craft", 100, 4, 1));
    sim.step(&[edit(Edit::SubsystemDamage(id(&sim), Subsystem::Engines, Fixed::from_int(3)))]);
    check(&sim, true, 2);
    advance(&mut sim, TICK_HZ as u64 / 2);
    check(&sim, true, 2);
    advance(&mut sim, TICK_HZ as u64 / 2);
    check(&sim, true, 1);
    advance(&mut sim, TICK_HZ as u64);
    check(&sim, true, 0);
}

#[test]
fn destroyed_system_repairs_but_stays_offline_until_full() {
    for class in ["craft", "starbase"] {
        let mut sim = Sim::from_setup(&scenario(Profile::Sta1Classic, class, 100, 4, 1));
        sim.step(&[edit(Edit::A1Destroy { id: id(&sim), system: Some(Subsystem::Engines) })]);
        check(&sim, false, 4);
        assert_eq!(sim.view().units[0].crew.unwrap()[0], Fixed::from_int(99));
        advance(&mut sim, TICK_HZ as u64);
        check(&sim, false, 3);
        advance(&mut sim, TICK_HZ as u64 * 2);
        check(&sim, false, 1);
        advance(&mut sim, TICK_HZ as u64);
        check(&sim, true, 0);
    }
}

#[test]
fn crew_bands_and_race_strength_scale_repair_and_derelicts_do_not_recover() {
    for (crew, strength, ticks_until_point) in [(100, 2, 2), (50, 1, 2), (25, 1, 4)] {
        let mut sim = Sim::from_setup(&scenario(Profile::Sta1Classic, "craft", crew, 4, strength));
        sim.step(&[edit(Edit::A1Destroy { id: id(&sim), system: Some(Subsystem::Engines) })]);
        advance(&mut sim, TICK_HZ as u64 * ticks_until_point - 2);
        check(&sim, false, 4);
        advance(&mut sim, 3);
        check(&sim, false, 3);
    }

    let mut sim = Sim::from_setup(&scenario(Profile::Sta1Classic, "craft", 1, 4, 1));
    sim.step(&[edit(Edit::A1Destroy { id: id(&sim), system: Some(Subsystem::Engines) })]);
    advance(&mut sim, TICK_HZ as u64 * 20);
    check(&sim, false, 4);
}

#[test]
fn recovery_progress_roundtrips_and_does_not_apply_to_armada_two() {
    let setup = scenario(Profile::Sta1Classic, "craft", 100, 4, 1);
    let mut rec = Recorder::with_interval(&setup, 1);
    rec.step(&[edit(Edit::A1Destroy { id: id(rec.sim()), system: Some(Subsystem::Engines) })]);
    for _ in 0..TICK_HZ / 2 { rec.step(&[]); }
    let mut restored = Sim::from_snapshot(&rec.sim().snapshot(), Some(setup.content.clone())).unwrap();
    check(&restored, false, 4);
    for _ in 0..TICK_HZ * 4 {
        assert_eq!(restored.step(&[]).view.digest, rec.step(&[]).view.digest);
    }
    check(&restored, true, 0);
    let replay = Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(replay.play(setup.content).unwrap().view().digest, restored.view().digest);

    let mut a2 = Sim::from_setup(&scenario(Profile::Sta2Classic, "craft", 100, 4, 1));
    a2.step(&[edit(Edit::SubsystemDamage(id(&a2), Subsystem::Engines, Fixed::from_int(3)))]);
    advance(&mut a2, TICK_HZ as u64 * 5);
    check(&a2, true, 3);
}

#[test]
fn a_mounted_stock_armada_one_craft_restores_its_authored_subsystem() {
    let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::FirstGame) else { return };
    let vfs = found.mount().expect("configured install mounts");
    let (index, _) = sta_content::OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), Profile::Sta1Classic);
    let def = db.unit(db.key("fscout").expect("Federation scout")).unwrap();
    let authored = def.repair.system_times[0].expect("stock scout's authored engines repair time");
    assert!(authored > Fixed::ZERO && def.system_hit_points[0] > Fixed::ZERO);
    let scout = def.key;
    let player = PlayerId(0);
    let setup = GameSetup {
        seed: 11, map: Arc::new(MapDef::empty()), content: Arc::new(db),
        players: vec![PlayerSetup { id: player, team: TeamId(0), race: "federation".into(), control: Control::Human }],
        options: Default::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let id = sim.spawn_def(scout, player, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[edit(Edit::A1Destroy { id, system: Some(Subsystem::Engines) })]);
    assert!(!engine(&sim).0);
    let deadline = (authored.to_f32().ceil() as u64 + 1) * TICK_HZ as u64 * 4;
    for _ in 0..deadline {
        if engine(&sim).0 { break; }
        sim.step(&[]);
    }
    check(&sim, true, 0);
    eprintln!("mounted Armada I scout restored its destroyed engines");
}
