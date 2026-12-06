//! Authored `RTS_CFG.h` dewarp fields suppress warp for planets and
//! black holes while a craft is inside the field plus its own bounding radius.

use std::sync::Arc;

use sta_content::{ContentDb, MoveStats, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::movement::approach::{ENTERING, IN_WARP, WARP_OUT};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 {
        x: n(x),
        y: n(y),
        z: n(z),
    }
}

fn authored_fixture(well_class: &str) -> (Sim, EntityId) {
    let (rules, warnings) = Rules::from_header(
        "int cfgPLANET_DEWARP_RADIUS_MULTIPLIER = 3;\n\
         int cfgBLACKHOLE_DEWARP_RADIUS_MULTIPLIER = 3;\n",
    );
    assert!(warnings.is_empty());

    let mut craft = UnitDef::new("gravity_test_craft", "craft");
    craft.race = "st".into();
    craft.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    craft.movement.warp_speed = n(400);
    craft.radius = n(12);
    craft.hull = n(1000);

    // These authored ODF class labels and positive bounds are the inputs used
    // by Rules::warp_suppression_radius (planet radius 100 * cfg 3).
    let well = UnitDef {
        raw: Arc::new(
            sta_odf::resolve("gravity_test_well", &mut |_| {
                Some(format!("classLabel = \"{well_class}\"\n"))
            })
            .unwrap(),
        ),
        radius: n(100),
        hull: n(1000),
        ..UnitDef::new("gravity_test_well", well_class)
    };

    let db = Arc::new(
        ContentDb::builder()
            .profile(Profile::Sta2Classic)
            // These tests are about the gate: what a craft does that reaches a field. With
            // `warp_routing` (#1148) the planner would lead it round the field instead.
            .features({
                let mut features = Profile::Sta2Classic.features();
                features.warp_routing = false;
                features
            })
            .unit(craft)
            .unit(well)
            .build()
            .expect("gravity fixture content")
            .with_rules(rules),
    );
    let seat = |id| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "st".into(),
        control: Control::Idle,
    };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    });
    sim.spawn_def(
        db.key("gravity_test_well").unwrap(),
        PlayerId::BENCH,
        at(0, 0, 0),
        (Fixed::ZERO, Fixed::ONE),
    )
    .unwrap();
    // A 200-unit lateral offset clears the well's physical 100-unit body,
    // while remaining within the 312-unit dewarp radius around its centre.
    let craft_id = sim
        .spawn_def(
            db.key("gravity_test_craft").unwrap(),
            PlayerId(1),
            at(200, 0, -1600),
            (Fixed::ZERO, Fixed::ONE),
        )
        .unwrap();
    (sim, craft_id)
}

fn move_warp(sim: &mut Sim, craft: EntityId, to: Vec3) {
    WorldSource::step(
        sim,
        &[Command {
            player: PlayerId(1),
            seq: 0,
            kind: CommandKind::Order(Order::MoveWarp {
                units: vec![craft],
                to,
                queue: false,
            }),
        }],
    );
}

fn assert_warp_is_suppressed_inside_authored_field(well_class: &str) {
    let (mut sim, craft) = authored_fixture(well_class);
    move_warp(&mut sim, craft, at(200, 0, 1600));

    let mut transitions = Vec::new();
    let mut previous_phase = None;
    let mut reached_impulse_inside = false;
    for _ in 0..30 * 30 {
        let position = sim.unit(craft).unwrap().pos;
        let centre_distance =
            ((position.x * position.x) + (position.y * position.y) + (position.z * position.z))
                .sqrt();
        // Steering samples the pre-step position.
        let inside = centre_distance < n(312);
        WorldSource::step(&mut sim, &[]);
        let unit = sim.unit(craft).unwrap();
        let phase = sim.approach_warp.phase(craft);
        if phase != previous_phase {
            transitions.extend(phase);
            previous_phase = phase;
        }
        if inside {
            assert!(
                !sim.approach_warp.contains(craft),
                "at warp or entering it inside {well_class} at {position:?}"
            );
            reached_impulse_inside |= unit.speed <= unit.stats.max_speed;
        }
        if unit.target.is_none() && unit.speed == Fixed::ZERO {
            break;
        }
    }
    assert!(
        reached_impulse_inside,
        "craft never reached impulse inside {well_class}"
    );
    assert_eq!(transitions, [ENTERING, IN_WARP, WARP_OUT, ENTERING, IN_WARP, WARP_OUT]);
}

#[test]
fn planet_field_suppresses_move_warp_and_allows_reentry_after_exit() {
    assert_warp_is_suppressed_inside_authored_field("planet");
}

#[test]
fn black_hole_field_suppresses_move_warp_and_allows_reentry_after_exit() {
    assert_warp_is_suppressed_inside_authored_field("blackhole_obj");
}

#[test]
fn armada_one_black_hole_pulls_a_disabled_craft_and_captures_at_the_event_radius() {
    use crate::view::UnitFlags;

    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.radius = n(2);
    craft.movement = MoveStats::from_f32(30.0, 1.0, 1.0, 1.0, 1.0);
    craft.movement.warp_speed = n(60);
    let mut well = UnitDef::new("well", "blackhole_obj");
    well.black_hole = Some(sta_content::def::BlackHoleDef { radius: n(50), event_radius: n(10), force: n(50) });
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(craft).unit(well).build().unwrap());
    let player = PlayerId(1);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: player, team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let key = db.key("craft").unwrap();
    let active = sim.spawn_def(key, player, at(30, 0, 0), heading).unwrap();
    let disabled = sim.spawn_def(key, player, at(-30, 0, 0), heading).unwrap();
    let coasting = sim.spawn_def(key, player, at(0, 0, -20), heading).unwrap();
    let captured = sim.spawn_def(key, player, at(0, 300, 16), heading).unwrap();
    let flags = &mut sim.units.get_mut(disabled).unwrap().flags;
    *flags = flags.with(UnitFlags::ENGINES_OFF, true);
    let coasting_unit = sim.units.get_mut(coasting).unwrap();
    coasting_unit.flags = coasting_unit.flags.with(UnitFlags::ENGINES_OFF, true);
    coasting_unit.speed = n(50);

    assert_eq!(sim.step_black_holes(), vec![player]);
    assert!(sim.units.get(captured).is_none());
    assert!(sim.events.iter().any(|event| matches!(event,
        crate::SimEvent::Destroyed { id, cause: crate::event::Removal::BlackHole { .. }, .. } if *id == captured)));
    assert_eq!(sim.units.get(active).unwrap().pos, at(30, 0, 0));
    let first = sim.units.get(disabled).unwrap().pos.x;
    let advance = first - n(-30);
    assert!(advance > Fixed::from_f64(0.1) && advance < Fixed::from_f64(0.2), "{advance:?}");
    let warp_pull = sim.units.get(coasting).unwrap().pos.z - n(-20);
    assert!((warp_pull - n(10) / n(TICK_HZ as i32)).abs() < Fixed::from_f64(0.001), "{warp_pull:?}");
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    sim.step_black_holes();
    restored.step_black_holes();
    assert!(sim.units.get(disabled).unwrap().pos.x - first > advance);
    assert_eq!(restored.digest(), sim.digest());
}

fn a2_black_hole_fixture(hole: bool) -> Arc<ContentDb> {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.movement = MoveStats::from_f32(60.0, 1.0, 1.0, 1.0, 1.0);
    let mut well = UnitDef::new("well", "blackhole_obj");
    well.black_hole = hole.then_some(sta_content::def::BlackHoleDef { radius: n(100), event_radius: n(10), force: n(50) });
    Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features())
        .unit(craft).unit(well).build().unwrap())
}

#[test]
fn armada_two_black_holes_capture_in_the_horizontal_horizon_and_pull_in_three_dimensions() {
    use crate::{Removal, SimEvent};
    use crate::view::UnitFlags;

    let db = a2_black_hole_fixture(true);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let mut spawn = |x, y, z| sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(x, y, z), heading).unwrap();
    let active = spawn(60, 20, 0);
    let disabled = spawn(-60, 20, 0);
    let captured = spawn(0, 400, 10);
    let protected = spawn(0, 80, -5);
    let derelict = sim.units.get_mut(disabled).unwrap();
    derelict.flags = derelict.flags.with(UnitFlags::ENGINES_OFF, true);
    let immortal = sim.units.get_mut(protected).unwrap();
    immortal.flags = immortal.flags.with(UnitFlags::IMMORTAL, true);

    assert_eq!(sim.step_black_holes(), vec![PlayerId(1)]);
    assert!(matches!(sim.events.last(), Some(SimEvent::Destroyed {
        id, by: None, cause: Removal::BlackHole { centre: Vec3::ZERO },
    }) if *id == captured));
    assert!(sim.unit(captured).is_none());
    assert!(sim.unit(protected).is_some());
    assert_eq!(sim.unit(active).unwrap().pos, at(60, 20, 0));
    let drifted = sim.unit(disabled).unwrap().pos;
    assert!(drifted.x > n(-60) && drifted.y < n(20));
    assert_eq!(sim.black_hole_navigation().count(), 1);

    let bytes = sim.snapshot();
    let mut restored = Sim::from_snapshot(&bytes, Some(db)).unwrap();
    for _ in 0..8 {
        assert_eq!(sim.step_black_holes(), restored.step_black_holes());
        assert_eq!(sim.snapshot(), restored.snapshot());
    }
    assert!(sim.unit(disabled).unwrap().pos.x > drifted.x);
}

#[test]
fn a_save_from_before_armada_two_black_hole_gravity_loads_with_the_new_rules() {
    let before = a2_black_hole_fixture(false);
    let after = a2_black_hole_fixture(true);
    assert_ne!(before.hash(), after.hash());
    let game = Sim::from_setup(&GameSetup {
        seed: 7, map: Arc::new(sta_content::MapDef::empty()), content: before,
        players: Vec::new(), options: GameOptions::default(),
    });
    let profile_93 = crate::snapshot::chain::legacy(&game.snapshot(), crate::snapshot::chain::BLACK_HOLE_DRIFT, 93);
    Sim::from_snapshot(&profile_93, Some(after)).expect("v93 stock content hash");
}

#[test]
fn warp_entry_checks_altitude_and_hull_overlap() {
    // (120, 288, 0) lies exactly 312 units from the well's centre.
    for (height, expected_phase) in [(287, None), (288, Some(ENTERING))] {
        let (mut sim, craft) = authored_fixture("planet");
        let ship = sim.units.get_mut(craft).unwrap();
        ship.pos = at(120, height, 0);
        ship.speed = ship.stats.max_speed;

        move_warp(&mut sim, craft, at(120, height, 1600));
        assert_eq!(
            sim.approach_warp.phase(craft),
            expected_phase,
            "height {height}"
        );
    }
}
