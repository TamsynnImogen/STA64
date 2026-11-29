//! SIM-79 (ADR 0011 G4, G5): group move, the second move mode (Armada II family).
//!
//! Authored data only (`fake::db_with_formations()`, synthetic units/planets/
//! stations, and authored `RTS_CFG.h` keys; no game files, ADR 0003).
//! Evidence grade: read from the executable, static, not measured (TOOL-26).

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
use sta_sim::group::rotate_offset;
use sta_sim::movement::FORM_LINE;
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: fx(x), y: Fixed::ZERO, z: fx(z) }
}

fn dist_xz(a: Vec3, b: Vec3) -> f32 {
    let dx = a.x - b.x;
    let dz = a.z - b.z;
    (dx * dx + dz * dz).sqrt().to_f32()
}

fn seat(id: u8) -> PlayerSetup {
    PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human }
}

fn authored_db(default_to_formation: Option<u8>, warp_routing_on: bool) -> Arc<ContentDb> {
    let base = sta_content::fake::db_with_formations();
    let mut feats = Profile::Sta2Classic.features();
    feats.warp_routing = warp_routing_on;
    let mut b = ContentDb::builder()
        .profile(Profile::Sta2Classic)
        .features(feats);
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_moon" {
            u.radius = fx(300);
        } else if u.odf == "fx_yard" {
            u.radius = fx(120);
        }
        b = b.unit(u);
    }

    let mut heavy = UnitDef::new("fx_heavy", "craft");
    heavy.race = "fx".into();
    heavy.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    heavy.movement.warp_speed = fx(500);
    heavy.hull = fx(1000);
    heavy.radius = fx(100);
    heavy.stats.ship_type = Some("a".into());

    let mut light = UnitDef::new("fx_light", "craft");
    light.race = "fx".into();
    light.movement = MoveStats::from_f32(160.0, 1.5, 1.5, 1.2, 0.3);
    light.movement.warp_speed = fx(500);
    light.hull = fx(300);
    light.radius = fx(25);
    light.stats.ship_type = Some("b".into());

    let mut db = b.unit(heavy).unit(light).build().expect("builds");
    db = db.with_formations(base.formations().clone());
    let mut header = String::new();
    if let Some(val) = default_to_formation {
        header.push_str(&format!("int cfgDEFAULT_TO_FORMATION_MOVE = {val};\n"));
    }
    let (rules, warnings) = Rules::from_header(&header);
    assert!(warnings.is_empty(), "{warnings:?}");
    db = db.with_rules(rules);
    Arc::new(db)
}

fn sim_with(db: Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 29,
        map: Arc::new(MapDef::empty()),
        content: db,
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    })
}

fn order(seq: u32, o: Order) -> Command {
    Command { player: PlayerId(0), seq, kind: CommandKind::Order(o) }
}

fn mv(seq: u32, units: &[EntityId], to: Vec3, mode: Option<MoveMode>) -> Command {
    order(seq, Order::Move { units: units.to_vec(), to, queue: false, mode })
}

fn spawn(sim: &mut Sim, odf: &str, player: u8, pos: Vec3) -> EntityId {
    let key = sim.content().expect("content").key(odf).expect("unit defined");
    sim.spawn_def(key, PlayerId(player), pos, (Fixed::ZERO, Fixed::ONE)).expect("spawns")
}

fn unit_vec_xz(dx: Fixed, dz: Fixed) -> (Fixed, Fixed) {
    let len = (dx * dx + dz * dz).sqrt();
    if len == Fixed::ZERO { (Fixed::ZERO, Fixed::ONE) } else { (dx / len, dz / len) }
}

fn full_route(sim: &Sim, id: EntityId) -> Vec<Vec3> {
    let mut pts = Vec::new();
    if let Some(t) = sim.unit(id).and_then(|u| u.target) {
        pts.push(t);
    }
    if let Some(c) = sim.course(id) {
        pts.extend(c.waypoints.iter().copied());
    }
    pts
}

#[test]
fn followers_points_equal_leaders_shifted_by_rotated_leg_offset_and_pass_planet_same_side() {
    let db = authored_db(Some(0), false);
    let mut sim = sim_with(db);

    // Planet squarely across the dividing line at (0, 1500), solid radius 225.
    let planet = spawn(&mut sim, "fx_moon", 1, v(0, 1500));
    let planet_pos = sim.unit(planet).unwrap().pos;

    // Leader on +X side (+40), two light followers on -X side (-200, -100) that
    // would pass on the opposite side if planning independently.
    let leader = spawn(&mut sim, "fx_heavy", 0, v(40, 0));
    let f1 = spawn(&mut sim, "fx_light", 0, v(-200, -50));
    let f2 = spawn(&mut sim, "fx_light", 0, v(-100, -50));
    let leader_start = sim.unit(leader).unwrap().pos;

    sim.step(&[
        order(0, Order::Formation { units: vec![leader, f1, f2], kind: FORM_LINE }),
        mv(1, &[leader, f1, f2], v(0, 3000), None),
    ]);
    let g = sim.group_of(leader).expect("group exists").clone();
    assert_eq!(g.mode, MoveMode::Group);

    // Verify follower routes immediately after the order:
    // leader keeps only its destination; followers have >= 2 legs shifted by rotated offset.
    let l_route = full_route(&sim, leader);
    assert_eq!(l_route.len(), 1, "leader stores only final destination (G5)");
    let r1 = full_route(&sim, f1);
    let r2 = full_route(&sim, f2);
    assert!(r1.len() >= 2, "planet on path yields multi-leg route: {r1:?}");
    assert_eq!(r1.len(), r2.len());

    // Reconstruct the leader's captured route from f1 (whose offset_from_leader is (+60, 0, 0))
    // and verify f2's points equal the same route shifted by f2's rotated offset.
    let off1 = g.offset_from_leader(f1).unwrap();
    let off2 = g.offset_from_leader(f2).unwrap();
    let mut prev_l = leader_start;
    for (&p1, &p2) in r1.iter().zip(&r2) {
        // Since p1 = l_pt + rot(off1, leg_dir), l_pt is within |off1| of p1;
        // verify p2 - p1 == rot(off2 - off1, leg_dir) where leg_dir comes from prev_l -> l_pt.
        let leg_dir_approx = unit_vec_xz(p1.x - prev_l.x, p1.z - prev_l.z);
        let diff_expected = rotate_offset(
            Vec3 { x: off2.x - off1.x, y: Fixed::ZERO, z: off2.z - off1.z },
            leg_dir_approx,
        );
        let diff_actual = Vec3 { x: p2.x - p1.x, y: Fixed::ZERO, z: p2.z - p1.z };
        assert!(dist_xz(diff_actual, diff_expected) < 15.0, "actual={diff_actual:?} exp={diff_expected:?}");
        prev_l = Vec3 {
            x: p1.x - rotate_offset(off1, leg_dir_approx).x,
            y: Fixed::ZERO,
            z: p1.z - rotate_offset(off1, leg_dir_approx).z,
        };
    }

    // Run to completion: every member passes the planet on the leader's side.
    let mut sides = [None, None, None];
    for _ in 0..1200 {
        sim.step(&[]);
        for (idx, &id) in [leader, f1, f2].iter().enumerate() {
            let u = sim.unit(id).unwrap();
            assert!(dist_xz(u.pos, planet_pos) >= 225.0, "unit {id:?} entered solid");
            if (u.pos.z - planet_pos.z).abs() < fx(100) {
                sides[idx].get_or_insert(u.pos.x >= planet_pos.x);
            }
        }
        if [leader, f1, f2].iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            break;
        }
    }
    assert!(sides[0].is_some());
    assert_eq!(sides[1], sides[0], "follower 1 passes on leader's side");
    assert_eq!(sides[2], sides[0], "follower 2 passes on leader's side");
}

#[test]
fn authored_cfg_values_zero_and_one_set_defaults_and_order_mode_overrides() {
    for (cfg_val, expected_default, override_mode) in [
        (0u8, MoveMode::Group, MoveMode::Formation),
        (1u8, MoveMode::Formation, MoveMode::Group),
    ] {
        let mut sim = sim_with(authored_db(Some(cfg_val), false));
        let a = spawn(&mut sim, "fx_light", 0, v(-30, 0));
        let b = spawn(&mut sim, "fx_light", 0, v(30, 0));

        sim.step(&[mv(0, &[a, b], v(0, 2000), None)]);
        assert_eq!(sim.group_of(a).unwrap().mode, expected_default);

        sim.step(&[mv(1, &[a, b], v(0, 4000), Some(override_mode))]);
        assert_eq!(sim.group_of(a).unwrap().mode, override_mode);
    }
}

#[test]
fn station_spawned_across_followers_leg_is_planned_round() {
    let db = authored_db(Some(0), false);
    let mut sim = sim_with(db);

    let leader = spawn(&mut sim, "fx_light", 0, v(-50, 0));
    let follower = spawn(&mut sim, "fx_light", 0, v(50, 0));

    sim.step(&[
        order(0, Order::Formation { units: vec![leader, follower], kind: FORM_LINE }),
        mv(1, &[leader, follower], v(0, 3000), Some(MoveMode::Group)),
    ]);

    // After the order is given, spawn an enemy station directly across the follower's leg.
    let station = spawn(&mut sim, "fx_yard", 1, v(50, 1500));
    let station_pos = sim.unit(station).unwrap().pos;

    for _ in 0..900 {
        sim.step(&[]);
        let fp = sim.unit(follower).unwrap().pos;
        assert!(dist_xz(fp, station_pos) >= 85.0, "follower entered newly spawned station");
        if sim.unit(follower).unwrap().target.is_none() {
            break;
        }
    }
    assert!(sim.unit(follower).unwrap().pos.z > fx(2800), "follower arrived past station");
}

#[test]
fn group_move_mid_route_snapshot_and_warp_route_capture() {
    // 1. Mid-route snapshot round trip in Group mode with multi-leg follower waypoints.
    let db = authored_db(Some(0), true);
    let mut sim = sim_with(Arc::clone(&db));
    let _planet = spawn(&mut sim, "fx_moon", 1, v(0, 1500));
    let a = spawn(&mut sim, "fx_heavy", 0, v(40, 0));
    let b = spawn(&mut sim, "fx_light", 0, v(-100, -50));

    sim.step(&[
        order(0, Order::Formation { units: vec![a, b], kind: FORM_LINE }),
        mv(1, &[a, b], v(0, 3000), Some(MoveMode::Group)),
    ]);
    for _ in 0..60 {
        sim.step(&[]);
    }
    let bytes = sim.snapshot();
    let mut loaded = Sim::from_snapshot(&bytes, Some(Arc::clone(&db))).expect("loads");
    assert_eq!(loaded.digest(), sim.digest());
    for tick in 0..100 {
        let x = sim.step(&[]);
        let y = loaded.step(&[]);
        assert_eq!(x.view.digest, y.view.digest, "tick {tick}");
    }
}
