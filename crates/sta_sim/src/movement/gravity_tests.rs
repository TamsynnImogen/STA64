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
                mode: None,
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

fn a1_black_hole_fixture(force: i32) -> (Sim, Arc<ContentDb>) {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.radius = n(2);
    craft.movement = MoveStats::from_f32(30.0, 1.0, 1.0, 1.0, 1.0);
    craft.movement.warp_speed = n(60);
    let mut well = UnitDef::new("well", "blackhole_obj");
    well.black_hole = Some(sta_content::def::BlackHoleDef { radius: n(50), event_radius: n(10), force: n(force) });
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta1Classic).unit(craft).unit(well).build().unwrap());
    let player = PlayerId(1);
    let sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: Arc::clone(&db),
        players: vec![PlayerSetup { id: player, team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    (sim, db)
}

#[test]
fn armada_one_black_hole_pulls_a_disabled_craft_and_captures_at_the_event_radius() {
    use crate::view::UnitFlags;

    let (mut sim, db) = a1_black_hole_fixture(50);
    let player = PlayerId(1);
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let key = db.key("craft").unwrap();
    let active = sim.spawn_def(key, player, at(30, 0, 0), heading).unwrap();
    let repelled = sim.spawn_def(key, player, at(0, 300, 16), heading).unwrap();
    let disabled_inside_shell = sim.spawn_def(key, player, at(-16, 0, 0), heading).unwrap();
    let disabled = sim.spawn_def(key, player, at(-30, 0, 0), heading).unwrap();
    let coasting = sim.spawn_def(key, player, at(0, 0, -20), heading).unwrap();
    let captured = sim.spawn_def(key, player, at(0, 300, 10), heading).unwrap();
    for id in [disabled, disabled_inside_shell] {
        let flags = &mut sim.units.get_mut(id).unwrap().flags;
        *flags = flags.with(UnitFlags::ENGINES_OFF, true);
    }
    let coasting_unit = sim.units.get_mut(coasting).unwrap();
    coasting_unit.flags = coasting_unit.flags.with(UnitFlags::ENGINES_OFF, true);
    coasting_unit.speed = n(50);

    assert_eq!(sim.step_black_holes(), vec![player]);
    assert!(sim.units.get(captured).is_none());
    assert!(sim.events.iter().any(|event| matches!(event,
        crate::SimEvent::Destroyed { id, cause: crate::event::Removal::BlackHole { .. }, .. } if *id == captured)));
    assert_eq!(sim.units.get(active).unwrap().pos, at(30, 0, 0));
    assert_eq!(sim.units.get(repelled).unwrap().pos, at(0, 300, 17));
    assert_eq!(sim.units.get(disabled_inside_shell).unwrap().pos, at(-16, 0, 0));
    let pulled = sim.unit(disabled).unwrap();
    assert_eq!(pulled.pos, at(-30, 0, 0));
    let velocity = sim.black_hole_drift.velocity(pulled);
    let hz = n(TICK_HZ as i32);
    assert!((velocity.x - n(50) / hz * (n(50) / n(30)) * (n(50) / n(30))).abs() < Fixed::from_f64(0.001));
    assert_eq!((velocity.y, velocity.z), (Fixed::ZERO, Fixed::ZERO));
    let warp_speed = sim.black_hole_drift.velocity(sim.unit(coasting).unwrap()).z;
    assert!((warp_speed - n(60)).abs() < Fixed::from_f64(0.001), "{warp_speed:?}");
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    sim.step_kinematics(&[], &[], &[], &[]);
    restored.step_kinematics(&[], &[], &[], &[]);
    let advance = sim.unit(disabled).unwrap().pos.x - n(-30);
    assert!((advance - (velocity.x - Fixed::ONE / hz) / hz).abs() < Fixed::from_f64(0.001));
    assert_eq!(restored.snapshot(), sim.snapshot());
}

#[test]
fn armada_one_black_hole_drift_at_warp_speed_survives_restore() {
    use crate::view::UnitFlags;

    let (mut sim, db) = a1_black_hole_fixture(2500);
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let craft = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(-30, 20, 0), heading).unwrap();
    let unit = sim.units.get_mut(craft).unwrap();
    unit.flags = unit.flags.with(UnitFlags::ENGINES_OFF, true);
    assert!(sim.edit_warp_speed(craft, Some(n(100))));

    assert!(sim.step_black_holes().is_empty());
    let unit = sim.unit(craft).unwrap();
    let initial_velocity = sim.black_hole_drift.velocity(unit);
    assert_eq!(unit.pos, at(-30, 20, 0));
    assert!((unit.speed - n(100)).abs() < Fixed::from_f64(0.001));
    assert!(initial_velocity.x > n(80) && initial_velocity.y < n(-50));
    let before_reset = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    assert_eq!(before_reset.digest(), sim.digest());

    // The script can reset warp speed while a velocity from the last tick is still held.
    assert!(sim.edit_warp_speed(craft, None));
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    for _ in 0..8 {
        sim.step_kinematics(&[], &[], &[], &[]);
        restored.step_kinematics(&[], &[], &[], &[]);
        assert_eq!(sim.step_black_holes(), restored.step_black_holes());
        assert_eq!(sim.snapshot(), restored.snapshot());
    }
}

#[test]
fn armada_one_engine_shutdown_keeps_momentum_and_resumes_the_order() {
    use crate::command::Edit;

    let (mut sim, db) = a1_black_hole_fixture(0);
    let heading = (Fixed::ZERO, Fixed::ONE);
    let key = db.key("craft").unwrap();
    let craft = sim.spawn_def(key, PlayerId(1), Vec3::ZERO, heading).unwrap();
    let destination = at(0, 0, 1000);
    move_warp(&mut sim, craft, destination);
    let unit = sim.units.get_mut(craft).unwrap();
    unit.speed = n(55);
    let origin = unit.pos;
    let toggle = |on| Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Engines(craft, on)) };
    sim.step(&[toggle(false)]);
    for _ in 1..TICK_HZ {
        sim.step(&[]);
    }
    let unit = sim.unit(craft).unwrap();
    let tolerance = Fixed::from_f64(0.001);
    assert_eq!(unit.target, Some(destination));
    assert!((unit.speed - n(53)).abs() < tolerance, "{:?}", unit.speed);
    assert!((unit.pos.z - origin.z - n(54)).abs() < tolerance, "{:?}", unit.pos);

    // An unpowered craft can spin without steering its existing velocity.
    let lurch = unit.pos;
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::AngularVelocity(craft, n(2))) }]);
    let unit = sim.unit(craft).unwrap();
    assert_ne!(unit.heading, heading);
    assert_eq!(unit.pos.x, lurch.x);
    assert!(unit.pos.z > lurch.z);
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    sim.step(&[toggle(true)]);
    restored.step(&[toggle(true)]);
    assert_eq!(sim.snapshot(), restored.snapshot());
    assert_eq!(sim.unit(craft).unwrap().target, Some(destination));
}

#[test]
fn armada_one_black_hole_uses_the_authored_safety_radius_for_powered_ships() {
    let (mut sim, db) = a1_black_hole_fixture(0);
    let (rules, warnings) = sta_content::Rules::from_header("float BLACKHOLE_PATHING_SAFETY_COEFFICIENT = 2.5;");
    assert!(warnings.is_empty());
    let configured = Arc::new((*db).clone().with_rules(rules));
    assert_ne!(db.hash(), configured.hash());
    let previous = crate::snapshot::chain::legacy(&sim.snapshot(), crate::snapshot::chain::A1_ALLIED_VICTORY,
        crate::snapshot::PRE_A1_BLACK_HOLE_PATHING_FORMAT);
    sim = Sim::from_snapshot(&previous, Some(configured)).unwrap();
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let craft = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(0, 20, 18), heading).unwrap();

    assert!(sim.step_black_holes().is_empty());
    assert_eq!(sim.unit(craft).unwrap().pos, at(0, 20, 27));
    assert!(matches!(sim.black_hole_navigation().next().map(|o| o.solid),
        Some(crate::spatial::Solid::Sphere { radius, .. }) if radius == n(25)));
}

fn a2_black_hole_fixture(hole: bool) -> Arc<ContentDb> {
    black_hole_fixture(Profile::Sta2Classic, hole)
}

fn black_hole_fixture(profile: Profile, hole: bool) -> Arc<ContentDb> {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = n(100);
    craft.movement = MoveStats::from_f32(60.0, 1.0, 1.0, 1.0, 1.0);
    let mut well = UnitDef::new("well", "blackhole_obj");
    well.black_hole = hole.then_some(sta_content::def::BlackHoleDef { radius: n(100), event_radius: n(10), force: n(50) });
    Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .unit(craft).unit(well).build().unwrap())
}

#[test]
fn fleet_operations_black_holes_capture_like_armada_two() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = black_hole_fixture(profile, true);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
            players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
            options: GameOptions::default(),
        });
        let heading = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
        let captured = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(0, 400, 10), heading).unwrap();
        assert_eq!(sim.step_black_holes(), vec![PlayerId(1)], "{profile:?}");
        assert!(sim.unit(captured).is_none(), "{profile:?}");
    }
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
    assert!(matches!(sim.events.iter().rev().find(|e| !matches!(e, SimEvent::Lost { .. })), Some(SimEvent::Destroyed {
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

/// The invincible flag is no black hole rule: the well destroys an invincible craft and only
/// `CraftCannotDie` spares one (read from the executable, static).
#[test]
fn an_invincible_craft_is_still_destroyed_by_a_black_hole() {
    use crate::command::Edit;
    use crate::view::UnitFlags;
    let db = a2_black_hole_fixture(true);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let invincible = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(0, 400, 10), heading).unwrap();
    let immortal = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(0, 80, -5), heading).unwrap();
    sim.units.get_mut(immortal).unwrap().flags = sim.units.get(immortal).unwrap().flags.with(UnitFlags::IMMORTAL, true);
    sim.apply_edit(PlayerId::SCRIPT, &Edit::Invincible(invincible, true));
    sim.apply_edit(PlayerId::SCRIPT, &Edit::Invincible(immortal, true));
    assert!(sim.view().script_reads.is_invincible(invincible));
    sim.step_black_holes();
    assert!(sim.unit(invincible).is_none(), "destroyed");
    assert!(sim.unit(immortal).is_some(), "CraftCannotDie spares it");
}

/// A black-hole loss reaches the hooks' destroy routine, so the owner pays the class's
/// `destroyed*Cost` (here a refund) as for any other destroy, class-invincible or not; a unit
/// already in its dying phase paid at its start and pays nothing more (read from the hooks and
/// the executable, static). The key is read under the hooks only (`sta_content::freight`).
#[test]
fn a_black_hole_loss_charges_the_destroyed_cost_once() {
    use crate::view::UnitFlags;
    use sta_content::resources::METAL;
    let refund = |metal: i32| sta_content::DestroyedCost {
        resources: [Fixed::ZERO, Fixed::ZERO, n(metal), Fixed::ZERO], crew: Fixed::ZERO,
    };
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut craft = UnitDef::new("craft", "craft");
        craft.hull = n(100);
        craft.movement = MoveStats::from_f32(60.0, 1.0, 1.0, 1.0, 1.0);
        craft.fleet_policy.invincible = true;
        craft.destroyed_cost = Some(refund(-50));
        let mut well = UnitDef::new("well", "blackhole_obj");
        well.black_hole = Some(sta_content::def::BlackHoleDef { radius: n(100), event_radius: n(10), force: n(50) });
        let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
            .unit(craft).unit(well).build().unwrap());
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
            players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
            options: GameOptions::default(),
        });
        let heading = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
        let lost = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(0, 400, 10), heading).unwrap();
        sim.economy.set_stock(PlayerId(1), [n(100), Fixed::ZERO, n(100), Fixed::ZERO]);
        let metal = |sim: &Sim| sim.economy.stock_of(PlayerId(1))[METAL];
        let before = metal(&sim);
        assert_eq!(sim.step_black_holes(), vec![PlayerId(1)], "{profile:?}");
        assert!(sim.unit(lost).is_none(), "{profile:?}: the invincible flag does not spare it");
        assert_eq!(metal(&sim), before + n(50), "{profile:?}: the owner is refunded");

        let dying = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(0, 400, 10), heading).unwrap();
        let unit = sim.units.get_mut(dying).unwrap();
        unit.flags = unit.flags.with(UnitFlags::DYING, true);
        let before = metal(&sim);
        assert!(sim.despawn_into_black_hole(dying, Vec3::ZERO));
        assert_eq!(metal(&sim), before, "{profile:?}: paid when its dying phase started");
    }
}

/// Stock Armada II reads no `destroyed*Cost`: the same black-hole loss, loaded from an ODF that
/// sets the key, charges nothing (read from the executable, static).
#[test]
fn a_stock_black_hole_loss_charges_nothing() {
    use sta_content::resources::METAL;
    // The craft as the stock loader reads it from an ODF that sets the key.
    let files = [("boat", "classLabel = \"wingman\"\nmaxHealth = 100\ndestroyedMetalCost = -50\n")];
    let stems: Vec<String> = files.iter().map(|(n, _)| (*n).to_owned()).collect();
    let mut read = |name: &str, _| files.iter().find(|(f, _)| format!("{f}.odf") == name).map(|(_, t)| (*t).to_owned());
    let loaded = sta_content::odf::load_with(Profile::Sta2Classic, &Default::default(), &stems, &mut read).unwrap().0;
    let mut boat = loaded.unit(loaded.key("boat").unwrap()).unwrap().clone();
    assert_eq!(boat.destroyed_cost, None);
    boat.movement = MoveStats::from_f32(60.0, 1.0, 1.0, 1.0, 1.0);
    let mut hole = UnitDef::new("hole", "blackhole_obj");
    hole.black_hole = Some(sta_content::def::BlackHoleDef { radius: n(100), event_radius: n(10), force: n(50) });
    let db = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features())
        .unit(boat).unit(hole).build().unwrap());
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
        players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    let heading = (Fixed::ZERO, Fixed::ONE);
    sim.spawn_def(db.key("hole").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
    let lost = sim.spawn_def(db.key("boat").unwrap(), PlayerId(1), at(0, 400, 10), heading).unwrap();
    sim.economy.set_stock(PlayerId(1), [n(100), Fixed::ZERO, n(100), Fixed::ZERO]);
    assert_eq!(sim.step_black_holes(), vec![PlayerId(1)]);
    assert!(sim.unit(lost).is_none());
    assert_eq!(sim.economy.stock_of(PlayerId(1))[METAL], n(100));
}

/// A craft that cannot die survives the event horizon of every Armada II engine: the kill is refused at each update and
/// nothing else is done to it. Without engines it is pulled in like any craft and hangs about the centre; once they run
/// again it flies out (read from the executable, static).
#[test]
fn a_craft_that_cannot_die_hangs_in_a_black_hole_and_flies_out_again() {
    use crate::view::UnitFlags;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = black_hole_fixture(profile, true);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 5, map: Arc::new(sta_content::MapDef::empty()), content: db.clone(),
            players: vec![PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "st".into(), control: Control::Idle }],
            options: GameOptions::default(),
        });
        let heading = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(db.key("well").unwrap(), PlayerId::BENCH, Vec3::ZERO, heading).unwrap();
        let craft = sim.spawn_def(db.key("craft").unwrap(), PlayerId(1), at(-60, 0, 0), heading).unwrap();
        let hull = sim.unit(craft).unwrap().hull;
        let flag = |sim: &mut Sim, flag: UnitFlags, on: bool| {
            let unit = sim.units.get_mut(craft).unwrap();
            unit.flags = unit.flags.with(flag, on);
        };
        flag(&mut sim, UnitFlags::IMMORTAL, true);
        flag(&mut sim, UnitFlags::ENGINES_OFF, true);
        let mut inside = false;
        for step in 0..3000 {
            assert!(sim.step_black_holes().is_empty(), "{profile:?}: nothing is lost");
            let unit = sim.unit(craft).unwrap();
            let pos = unit.pos;
            inside |= pos.x.abs() <= n(10);
            // Never flung out of the hole's reach, however close to the centre it passes.
            assert!(pos.x.abs() <= n(100) && pos.y == Fixed::ZERO && pos.z == Fixed::ZERO, "{profile:?}, step {step}: {pos:?}");
        }
        assert!(inside, "{profile:?}: pulled over the event horizon");
        assert_eq!(sim.unit(craft).unwrap().hull, hull, "{profile:?}: unhurt");
        // Inside the horizon with its engines back, an ordinary order takes it out.
        sim.units.get_mut(craft).unwrap().pos = at(-5, 0, 0);
        flag(&mut sim, UnitFlags::ENGINES_OFF, false);
        let to = at(-600, 0, 0);
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::move_to(vec![craft], to, false)) }]);
        for _ in 0..1800 {
            sim.step(&[]);
        }
        let x = sim.unit(craft).unwrap().pos.x;
        assert!(x < n(-500), "{profile:?}: flew out to {x:?}");
    }
}
