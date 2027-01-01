use std::sync::Arc;

use sta_content::def::GroundOrdnance;
use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, SelfDestructBlast, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn point(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

fn game(profile: Profile, scan: i32) -> (Sim, Arc<ContentDb>) {
    let mut artillery = WeaponDef::new("shell", "artillery", WeaponKind::Projectile);
    artillery.base.targets.location = Some(true);
    artillery.range = fx(400);
    artillery.shot_speed = fx(300);
    artillery.refire = 45;
    artillery.ground_ordnance = Some(GroundOrdnance {
        explosion: "blast".into(),
        radius: fx(80),
        life: 180,
        blast: Some(SelfDestructBlast { damage: fx(120), radius_factor: Fixed::ONE, rate: fx(120), variance: Fixed::ZERO, crew_loss: Default::default(), rows: None }),
    });
    let mut beam = WeaponDef::new("beam", "phaser", WeaponKind::Beam);
    beam.range = fx(700);
    beam.damage = fx(8);
    beam.refire = 40;
    let mut ship = UnitDef::new("gunship", "craft");
    ship.hardpoints = ["shell", "beam"].map(|weapon| Hardpoint { weapon: DefRef::new(weapon), node: "hp01".into(), arc: None }).to_vec();
    ship.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
    ship.hull = fx(1000);
    ship.sensor = fx(scan);
    let mut dummy = UnitDef::new("dummy", "craft");
    dummy.hull = fx(1000);
    dummy.sensor = fx(400);
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(artillery).weapon(beam).unit(ship).unit(dummy).build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "test".into(), control: Control::Human };
    let sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(),
        players: vec![seat(0), seat(1)], options: GameOptions::default(),
    });
    (sim, db)
}

fn spawn(sim: &mut Sim, db: &ContentDb, name: &str, owner: u8, at: Vec3) -> EntityId {
    sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(seq: u32, order: Order) -> Command {
    Command { player: PlayerId(0), seq, kind: CommandKind::Order(order) }
}

fn shell_fired(events: &[SimEvent], db: &ContentDb, at: Vec3) -> bool {
    events.iter().any(|e| matches!(e, SimEvent::Fired { weapon, target: Target::Point(p), .. }
        if *weapon == db.key("shell").unwrap() && *p == at))
}

#[test]
fn stock_point_attacks_fire_artillery_repeatedly_and_save_a_shell_in_flight() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let (mut sim, db) = game(profile, 400);
        let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
        let aim = point(0, 250);
        let victim = spawn(&mut sim, &db, "dummy", 1, aim);
        let fire = order(0, Order::AttackPoint { units: vec![ship], at: aim });
        let mut fired = false;
        for i in 0..90 {
            let batch = if i == 0 { std::slice::from_ref(&fire) } else { &[] };
            let out = sim.step(batch);
            if profile == Profile::Sta2Classic {
                assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Fired { weapon, .. }
                    if *weapon == db.key("beam").unwrap())));
            }
            if shell_fired(&out.events, &db, aim) {
                fired = true;
                break;
            }
        }
        assert!(fired, "{profile:?}");
        let snapshot = sim.snapshot();
        let mut loaded = Sim::from_snapshot(&snapshot, Some(db.clone())).unwrap();

        let mut impacts = 0;
        for _ in 0..145 {
            let out = sim.step(&[]);
            let replayed = loaded.step(&[]);
            assert_eq!(out.view.digest, replayed.view.digest);
            impacts += out.events.iter().filter(|event| matches!(event,
                SimEvent::GroundImpact { weapon, at } if *weapon == db.key("shell").unwrap() && *at == aim)).count();
        }
        assert!(impacts >= 2, "{profile:?} {impacts}");
        assert!(sim.unit(victim).unwrap().hull[0] < fx(1000));
    }
}

#[test]
fn stock_artillery_aim_stays_where_the_entity_was_at_fire_time() {
    let (mut sim, db) = game(Profile::Sta2Classic, 400);
    let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
    let aim = point(0, 200);
    let target = spawn(&mut sim, &db, "dummy", 1, aim);
    let bystander = spawn(&mut sim, &db, "dummy", 0, point(0, 230));
    let fire = order(0, Order::Attack { units: vec![ship], target });
    let mut fired = false;
    for i in 0..110 {
        let batch = if i == 0 { std::slice::from_ref(&fire) } else { &[] };
        if shell_fired(&sim.step(batch).events, &db, aim) {
            fired = true;
            break;
        }
    }
    assert!(fired);
    let move_target = Command {
        player: PlayerId::SCRIPT, seq: 0,
        kind: CommandKind::Edit(Edit::Position(target, point(900, 900))),
    };
    sim.step(&[move_target, order(1, Order::Stop { units: vec![ship] })]);
    let hull_after_move = sim.unit(target).unwrap().hull[0];
    for _ in 0..70 {
        sim.step(&[]);
    }
    assert_eq!(sim.unit(target).unwrap().hull[0], hull_after_move);
    assert!(sim.unit(bystander).unwrap().hull[0] < fx(1000));
}

#[test]
fn stock_artillery_waits_until_the_team_can_see_a_point() {
    let (mut sim, db) = game(Profile::Sta2Classic, 90);
    let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
    let aim = point(0, 300);
    let fire = order(0, Order::AttackPoint { units: vec![ship], at: aim });
    for tick in 0..80 {
        let batch = if tick == 0 { std::slice::from_ref(&fire) } else { &[] };
        assert!(!shell_fired(&sim.step(batch).events, &db, aim));
    }
    spawn(&mut sim, &db, "dummy", 0, point(120, 300));
    assert!(shell_fired(&sim.step(&[]).events, &db, aim));
}

#[test]
fn stock_point_order_approaches_past_the_range_of_a_longer_beam() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let (mut sim, db) = game(profile, 400);
        let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
        let aim = point(0, 550);
        let fire = order(0, Order::AttackPoint { units: vec![ship], at: aim });
        let mut fired = false;
        for i in 0..300 {
            let batch = if i == 0 { std::slice::from_ref(&fire) } else { &[] };
            fired |= shell_fired(&sim.step(batch).events, &db, aim);
        }
        assert!(fired, "{profile:?}");
        assert!(sim.unit(ship).unwrap().pos.z >= fx(150), "{profile:?}");
    }
}

// Stock launchers refer to a separate ordnance ODF and a shockwave ODF.
#[test]
fn installed_stock_artillery_fires_its_shockwave() {
    for (variable, profile) in [
        ("STA64_TEST_A1_INSTALL", Profile::Sta1Classic),
        ("STA64_TEST_A2_STOCK_INSTALL", Profile::Sta2Classic),
    ] {
        let Ok(root) = std::env::var(variable) else { continue };
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), None).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile);
        let db = Arc::new(db);
        let (class, weapon) = db.units().filter(|class| class.sensor >= fx(250))
            .find_map(|class| {
                let weapon = class.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key))
                    .find(|weapon| super::weapons::regular_artillery(weapon) && weapon.range >= fx(300))?;
                Some((class, weapon))
            })
            .expect("installed profile has a regular artillery craft");
        assert!(weapon.ground_ordnance.as_ref().unwrap().blast.is_some(), "{}", weapon.odf);
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 11, map: Arc::new(MapDef::empty()), content: db.clone(),
            players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: class.race.clone(), control: Control::Human }],
            options: GameOptions::default(),
        });
        let ship = spawn(&mut sim, &db, &class.odf, 0, point(0, 0));
        let aim = point(0, 200);
        let fire = order(0, Order::AttackPoint { units: vec![ship], at: aim });
        let mut fired = false;
        let mut impact = false;
        for i in 0..720 {
            let batch = if i == 0 { std::slice::from_ref(&fire) } else { &[] };
            for event in sim.step(batch).events.iter() {
                fired |= matches!(event, SimEvent::Fired { weapon: w, target: Target::Point(at), .. } if *w == weapon.key && *at == aim);
                impact |= matches!(event, SimEvent::GroundImpact { weapon: w, at } if *w == weapon.key && *at == aim);
            }
            if impact {
                break;
            }
        }
        assert!(fired && impact, "{profile:?} {} {}", class.odf, weapon.odf);
        eprintln!("{profile:?} {} fired {} and its shockwave arrived", class.odf, weapon.odf);
    }
}

/// The Armada II engines test no arc at a point target: a restricted shell fires at a point
/// behind the gunship. Aimed at a unit there it does not; Armada I keeps its arc for both.
#[test]
fn armada_two_point_fire_ignores_the_restricted_arc() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for at_unit in [false, true] {
            let mut artillery = WeaponDef::new("shell", "artillery", WeaponKind::Projectile);
            artillery.base.targets.location = Some(true);
            artillery.range = fx(400);
            artillery.shot_speed = fx(300);
            artillery.refire = 45;
            artillery.legacy_fire_arcs = Some(true);
            artillery.ground_ordnance = Some(GroundOrdnance {
                explosion: "blast".into(), radius: fx(80), life: 180,
                blast: Some(SelfDestructBlast { damage: fx(120), radius_factor: Fixed::ONE, rate: fx(120), variance: Fixed::ZERO, crew_loss: Default::default(), rows: None }),
            });
            let mut ship = UnitDef::new("gunship", "craft");
            let bow = sta_content::FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot: Fixed::from_f64(0.5) };
            ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("shell"), node: "hp01".into(), arc: Some(bow) }];
            ship.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
            ship.hull = fx(1000);
            ship.sensor = fx(400);
            let mut dummy = UnitDef::new("dummy", "craft");
            dummy.hull = fx(1000);
            dummy.sensor = fx(400);
            let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
                .weapon(artillery).unit(ship).unit(dummy).build().unwrap());
            let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "test".into(), control: Control::Human };
            let mut sim = Sim::from_setup(&GameSetup {
                seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(),
                players: vec![seat(0), seat(1)], options: GameOptions::default(),
            });
            let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
            let aim = point(0, -250);
            let victim = spawn(&mut sim, &db, "dummy", 1, aim);
            let stop = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Engines(ship, false)) };
            let fire = order(1, if at_unit { Order::Attack { units: vec![ship], target: victim } } else { Order::AttackPoint { units: vec![ship], at: aim } });
            let mut fired = false;
            for i in 0..120 {
                let batch = if i == 0 { vec![stop.clone(), fire.clone()] } else { Vec::new() };
                let out = sim.step(&batch);
                fired |= out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == ship));
            }
            assert_eq!(sim.unit(ship).unwrap().heading, (Fixed::ZERO, Fixed::ONE), "{profile:?}");
            assert_eq!(fired, profile != Profile::Sta1Classic && !at_unit, "{profile:?}, at a unit: {at_unit}");
        }
    }
}

/// Fire at a point skips only the Armada II hardpoint arc: a turret's traverse still limits it.
#[test]
fn point_fire_keeps_the_turret_traverse() {
    let (mut sim, db) = game(Profile::Sta2Classic, 400);
    let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
    let entity = sim.unit(ship).unwrap();
    let (unit, weapon) = (db.unit(entity.def).unwrap(), db.weapon(db.key("shell").unwrap()).unwrap());
    let bow = sta_content::FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot: Fixed::from_f64(0.5) };
    let gate = super::weapons::ArcGate::for_unit_mount(&db, unit, weapon, Some(bow));
    let (ahead, astern) = (point(0, 250), point(0, -250));
    assert!(gate.allows_point(entity, astern), "no hardpoint arc at a point");
    assert!(!gate.allows(entity, astern));
    let turret = gate.with_traverse([fx(-45), fx(45)], [fx(-90), fx(90)]);
    assert!(turret.allows_point(entity, ahead));
    assert!(!turret.allows_point(entity, astern), "the traverse still holds");
}

/// A restricted arc on a craft with the Borg flight control is about the side it leads with in the Armada II family.
/// Before: about its nose.
#[test]
fn a_borg_craft_s_arc_is_about_its_leading_side() {
    for profile in Profile::ALL {
        let (mut sim, db) = game(profile, 400);
        let ship = spawn(&mut sim, &db, "gunship", 0, point(0, 0));
        // Under way along +x: that flank leads, and the craft does not turn.
        let mut entity = sim.unit(ship).unwrap().clone();
        entity.borg = Some(crate::kinematics::borg::bound_for(&entity, (Fixed::ONE, Fixed::ZERO)));
        let (unit, weapon) = (db.unit(entity.def).unwrap(), db.weapon(db.key("shell").unwrap()).unwrap());
        let bow = sta_content::FireArc { dir: (Fixed::ZERO, Fixed::ONE), min_dot: Fixed::from_f64(0.9) };
        let gate = super::weapons::ArcGate::for_unit_mount(&db, unit, weapon, Some(bow));
        let family = profile.is_armada2();
        assert_eq!(gate.allows(&entity, point(250, 0)), family, "{profile:?}: the leading flank");
        assert_eq!(gate.allows(&entity, point(0, 250)), !family, "{profile:?}: the nose");
        assert!(!gate.allows(&entity, point(-250, 0)), "{profile:?}: the other flank");
        entity.borg = None;
        assert!(gate.allows(&entity, point(0, 250)), "{profile:?}: every other craft by its nose");
    }
}
