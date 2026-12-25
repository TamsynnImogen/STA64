//! #2004: Armada II family mine arrays chase, blow up and go home, on authored data only.

use std::sync::Arc;

use sta_content::{ContentDb, Controller, MapDef, MineArray, MoveStats, Profile, SelfDestructBlast, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::{Sim, WorldSource};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

fn f(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

fn at(x: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }
}

fn keys() -> MineArray {
    MineArray {
        detect_range: f(100.0),
        acceleration: f(1000.0),
        accel_cont: f(25.0),
        drag: f(1.0),
        destruct_radius: f(60.0),
        return_speed: f(30.0),
        slowdown_dist: f(20.0),
    }
}

fn content(profile: Profile, mine: MineArray) -> ContentDb {
    content_with(profile, mine, Some(Controller::Mine))
}

fn content_with(profile: Profile, mine: MineArray, controller: Option<Controller>) -> ContentDb {
    let mut m = UnitDef::new("mine", "minearray");
    m.controller = controller;
    m.hull = f(50.0);
    m.radius = f(20.0);
    m.mine_array = Some(mine);
    m.self_destruct_blast = Some(SelfDestructBlast { damage: f(40.0), radius_factor: Fixed::ONE, rate: f(300.0), variance: Fixed::ZERO, crew_loss: Default::default(), rows: None });
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = f(500.0);
    ship.radius = f(20.0);
    ship.movement = MoveStats::from_f32(50.0, 1.0, 1.0, 1.0, 0.3);
    ContentDb::builder().profile(profile).features(profile.features()).unit(m).unit(ship).build().unwrap()
}

fn world(profile: Profile, mine: MineArray) -> Sim {
    world_of(content(profile, mine))
}

fn world_of(content: ContentDb) -> Sim {
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3,
        content: Arc::new(content),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

fn spawn(sim: &mut Sim, name: &str, player: u8, pos: Vec3) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(player), pos, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn x(sim: &Sim, id: EntityId) -> Fixed {
    sim.units.get(id).unwrap().pos.x
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

#[test]
fn a_mine_with_nothing_in_range_stays_where_it_was_made() {
    let mut sim = world(Profile::Sta2Classic, keys());
    let mine = spawn(&mut sim, "mine", 0, at(0));
    // Both radii are 20: the reach is 120, one short of the ship.
    spawn(&mut sim, "ship", 1, at(121));
    spawn(&mut sim, "ship", 0, at(30));
    run(&mut sim, 30);
    assert_eq!(sim.units.get(mine).unwrap().pos, at(0));
}

/// The first tick's chase step from rest: `(acceleration / d + accelCont) dt^2 / 2` toward the
/// target, `d` the distance less half the target's radius.
#[test]
fn a_mine_accelerates_by_the_distance_and_the_constant_term() {
    let mut sim = world(Profile::Sta2Classic, keys());
    let mine = spawn(&mut sim, "mine", 0, at(0));
    spawn(&mut sim, "ship", 1, at(110));
    sim.step(&[]);
    let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
    let a = f(1000.0) / f(100.0) + f(25.0);
    let expected = a * dt * dt / Fixed::from_int(2);
    assert!((x(&sim, mine) - expected).abs() <= Fixed::from_bits(1 << 12), "{:?} {:?}", x(&sim, mine), expected);
    // Next tick the speed term enters, less `drag` per unit of speed.
    let before = x(&sim, mine);
    sim.step(&[]);
    assert!(x(&sim, mine) - before > expected * Fixed::from_int(2), "it speeds up");
}

/// `drag` brakes in proportion to speed: with more of it, the mine covers less ground.
#[test]
fn drag_slows_the_chase() {
    let travel = |drag| {
        let mut sim = world(Profile::Fo3, MineArray { drag: f(drag), ..keys() });
        let mine = spawn(&mut sim, "mine", 0, at(0));
        spawn(&mut sim, "ship", 1, at(110));
        run(&mut sim, 20);
        x(&sim, mine)
    };
    assert!(travel(0.0) > travel(5.0));
}

/// It reaches the craft, is removed, and its self-destruct explosion hurts the craft.
#[test]
fn a_mine_blows_up_on_its_target_and_is_gone() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world(profile, keys());
        let mine = spawn(&mut sim, "mine", 0, at(0));
        let ship = spawn(&mut sim, "ship", 1, at(110));
        let mut ticks = 0;
        while sim.units.get(mine).is_some() {
            sim.step(&[]);
            ticks += 1;
            assert!(ticks < 10 * TICK_HZ, "{profile:?}: the mine never got there");
        }
        run(&mut sim, 10);
        assert!(sim.units.get(ship).unwrap().hull[0] < f(500.0), "{profile:?}: the blast hurt the craft");
        assert!(sim.mine_arrays.is_empty());
    }
}

/// A mine array's ring carries no damage source, so a craft it kills names no killer (read from the
/// executables, static). Before: the mine was named.
#[test]
fn a_mine_blast_kill_names_no_killer() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world(profile, keys());
        spawn(&mut sim, "mine", 0, at(0));
        let ship = spawn(&mut sim, "ship", 1, at(110));
        sim.units.get_mut(ship).unwrap().hull[0] = f(1.0);
        let mut killer = None;
        for _ in 0..(10 * TICK_HZ) {
            let out = sim.step(&[]);
            killer = out.events.iter().find_map(|e| match *e {
                crate::SimEvent::Destroyed { id, by, .. } if id == ship => Some(by),
                _ => None,
            });
            if killer.is_some() {
                break;
            }
        }
        assert_eq!(killer, Some(None), "{profile:?}");
    }
}

/// A mine notices a unit when their squared distance is at most the product of both class radii, each widened by
/// `detectRange`; the hull circle has no part in it.
#[test]
fn a_mine_notices_by_the_product_of_the_widened_class_radii() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for hull in [5.0, 300.0] {
            // The root of (30 + 100) * (80 + 100) is just under 153.
            for (away, seen) in [(152, true), (154, false)] {
                let base = content(profile, keys());
                let mut b = ContentDb::builder().profile(profile).features(profile.features());
                for mut u in base.units().cloned() {
                    (u.radius, u.build_radius) = (f(hull), f(if u.odf == "mine" { 30.0 } else { 80.0 }));
                    b = b.unit(u);
                }
                let mut sim = world_of(b.build().unwrap());
                let mine = spawn(&mut sim, "mine", 0, at(0));
                spawn(&mut sim, "ship", 1, at(away));
                run(&mut sim, 1);
                assert_eq!(matches!(sim.mine_arrays.rows()[0].1.mode, super::Mode::Chase(_)), seen, "{profile:?}, hull {hull}, {away} away");
                assert!(sim.units.contains(mine));
            }
        }
    }
}

/// A target that goes away sends the mine home at `returnSpeed`, slower within `slowdownDist`.
#[test]
fn without_a_target_the_mine_goes_home_and_slows_near_it() {
    let mut sim = world(Profile::Sta2Classic, keys());
    let mine = spawn(&mut sim, "mine", 0, at(0));
    let ship = spawn(&mut sim, "ship", 1, at(110));
    run(&mut sim, 2 * TICK_HZ);
    let out = x(&sim, mine);
    assert!(out > Fixed::from_int(25), "{out:?}");
    sim.despawn_removed(ship);
    sim.step(&[]);
    let step = out - x(&sim, mine);
    let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
    assert!((step - f(30.0) * dt).abs() <= Fixed::from_bits(1 << 12), "full return speed far out: {step:?}");
    while x(&sim, mine) > Fixed::from_int(10) {
        sim.step(&[]);
    }
    let before = x(&sim, mine);
    sim.step(&[]);
    assert!(before - x(&sim, mine) < f(30.0) * dt / Fixed::from_int(2), "slower within the slow-down distance");
    run(&mut sim, 20 * TICK_HZ);
    assert!(x(&sim, mine).abs() < f(0.01), "home: {:?}", x(&sim, mine));
}

#[test]
fn friends_and_armada_one_leave_a_mine_still() {
    let mut sim = world(Profile::Sta2Classic, keys());
    let mine = spawn(&mut sim, "mine", 0, at(0));
    spawn(&mut sim, "ship", 0, at(40));
    run(&mut sim, 30);
    assert_eq!(sim.units.get(mine).unwrap().pos, at(0));
    let mut a1 = world(Profile::Sta1Classic, keys());
    let mine = spawn(&mut a1, "mine", 0, at(0));
    spawn(&mut a1, "ship", 1, at(40));
    run(&mut a1, 30);
    assert_eq!(a1.units.get(mine).unwrap().pos, at(0));
}

#[test]
fn a_chasing_mine_survives_a_save() {
    let mut sim = world(Profile::Sta2Classic, keys());
    spawn(&mut sim, "mine", 0, at(0));
    spawn(&mut sim, "ship", 1, at(110));
    run(&mut sim, 5);
    assert!(!sim.mine_arrays.is_empty());
    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(restored.mine_arrays, sim.mine_arrays);
    for _ in 0..60 {
        let a = sim.step(&[]);
        let b = restored.step(&[]);
        assert_eq!(a.view.digest, b.view.digest);
        assert_eq!(a.events, b.events);
    }
}

/// A save taken while a mine's blast is still growing loads: that blast has no weapon, only the
/// mine's own self-destruct explosion rule.
#[test]
fn a_save_during_a_mine_blast_loads() {
    let mut sim = world(Profile::Sta2Classic, keys());
    let mine = spawn(&mut sim, "mine", 0, at(0));
    spawn(&mut sim, "ship", 1, at(110));
    for _ in 0..10 * TICK_HZ {
        if sim.units.get(mine).is_none() {
            break;
        }
        sim.step(&[]);
    }
    assert!(sim.units.get(mine).is_none(), "the mine never got there");
    assert!(sim.specials.a2.growing_blasts() > 0, "the blast is still growing");
    let mut restored = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    for _ in 0..30 {
        assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest);
    }
}

/// A save from before the mine arrays loads with none: the mine takes the place it stands as home.
#[test]
fn a_snapshot_from_before_the_mine_arrays_loads_and_the_mine_starts_over() {
    let mut sim = world(Profile::Sta2Classic, keys());
    let mine = spawn(&mut sim, "mine", 0, at(0));
    let ship = spawn(&mut sim, "ship", 1, at(110));
    run(&mut sim, 10);
    let old = crate::snapshot::chain::legacy(&sim.snapshot(), crate::snapshot::chain::MINE_ARRAYS, 126);
    let mut loaded = Sim::from_snapshot(&old, sim.content.clone()).unwrap();
    assert!(loaded.mine_arrays.is_empty());
    let place = x(&loaded, mine);
    loaded.despawn_removed(ship);
    loaded.step(&[]);
    assert_eq!(loaded.mine_arrays.rows()[0].1.home, Vec3 { x: place, ..Vec3::ZERO });
}

/// A mine array row must name a mine array.
#[test]
fn a_mine_row_of_another_unit_is_refused() {
    let mut sim = world(Profile::Sta2Classic, keys());
    spawn(&mut sim, "mine", 0, at(0));
    let ship = spawn(&mut sim, "ship", 1, at(110));
    sim.step(&[]);
    let row = sim.mine_arrays.rows()[0].1;
    sim.mine_arrays = crate::mine_array::MineArrays::restore(vec![(ship, row)]).unwrap();
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_err());
}

/// The chase is the mine controller's, not the class's: a mine array that names another controller
/// stays where it was made with an enemy in reach (Armada II family; read from the executable,
/// static). Before: every mine array chased.
#[test]
fn a_mine_array_naming_another_controller_does_not_chase() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = world_of(content_with(profile, keys(), Some(Controller::Craft)));
        let mine = spawn(&mut sim, "mine", 0, at(0));
        spawn(&mut sim, "ship", 1, at(110));
        run(&mut sim, 30);
        assert_eq!(sim.units.get(mine).unwrap().pos, at(0), "{profile:?}");
        assert!(sim.mine_arrays.is_empty(), "{profile:?}");
    }
}

/// The snapshot check asks the same question as the step: a row of a mine array that names another
/// controller is refused, while one of a mine controller's loads.
#[test]
fn a_mine_row_of_a_mine_array_naming_another_controller_is_refused() {
    let mut chasing = world(Profile::Fo4, keys());
    spawn(&mut chasing, "mine", 0, at(0));
    chasing.step(&[]);
    let row = chasing.mine_arrays.rows()[0].1;
    assert!(Sim::from_snapshot(&chasing.snapshot(), chasing.content.clone()).is_ok());
    let mut sim = world_of(content_with(Profile::Fo4, keys(), Some(Controller::Craft)));
    let mine = spawn(&mut sim, "mine", 0, at(0));
    sim.step(&[]);
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_ok(), "without the row");
    sim.mine_arrays = crate::mine_array::MineArrays::restore(vec![(mine, row)]).unwrap();
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_err());
}
