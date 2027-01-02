//! SIM-78 (ADR 0011 G7): group pace rules (Armada II family).
//!
//! Authored data only (`fake::db_with_formations()`, synthetic fast/slow
//! units, and authored `RTS_CFG.h` keys; no game files, ADR 0003). Evidence
//! grade: read from the executable, static; `FORMATION_LEADER_SLOWDOWN` read
//! from data (CON-59); not measured (TOOL-26).

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, Rules, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, MoveMode, Order};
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

fn authored_db(slowdown_cfg: Option<&str>) -> Arc<ContentDb> {
    let base = sta_content::fake::db_with_formations();
    let mut b = ContentDb::builder()
        .profile(Profile::Sta2Classic)
        .features(Profile::Sta2Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }

    let mut fast = UnitDef::new("fx_fast", "craft");
    fast.race = "fx".into();
    fast.movement = MoveStats::from_f32(240.0, 2.0, 2.0, 1.5, 0.3);
    fast.hull = fx(300);
    fast.radius = fx(30);
    fast.stats.ship_type = Some("b".into());

    let mut slow = UnitDef::new("fx_slow", "craft");
    slow.race = "fx".into();
    slow.movement = MoveStats::from_f32(100.0, 2.0, 2.0, 1.5, 0.3);
    slow.hull = fx(800);
    slow.radius = fx(50);
    slow.stats.ship_type = Some("a".into());

    let mut warp_fast = fast.clone();
    warp_fast.odf = "fx_warp_fast".into();
    warp_fast.movement.warp_speed = fx(600);
    warp_fast.stats.ship_type = Some("a".into());

    let mut warp_slow = slow.clone();
    warp_slow.odf = "fx_warp_slow".into();
    warp_slow.movement.warp_speed = fx(400);
    warp_slow.stats.ship_type = Some("b".into());

    let mut db = b.unit(fast).unit(slow).unit(warp_fast).unit(warp_slow).build().expect("builds");
    db = db.with_formations(base.formations().clone());
    let mut header = String::new();
    if let Some(val) = slowdown_cfg {
        header.push_str(&format!("float FORMATION_LEADER_SLOWDOWN = {val};\n"));
    }
    let (rules, warnings) = Rules::from_header(&header);
    assert!(warnings.is_empty(), "{warnings:?}");
    db = db.with_rules(rules);
    Arc::new(db)
}

fn sim_with(db: Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 23,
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

fn spawn(sim: &mut Sim, odf: &str, pos: Vec3) -> EntityId {
    let key = sim.content().expect("content").key(odf).expect("unit defined");
    sim.spawn_def(key, PlayerId(0), pos, (Fixed::ZERO, Fixed::ONE)).expect("spawns")
}

#[test]
fn leader_never_exceeds_slowest_member_times_key_and_half_key_halves_it() {
    // Default key = 1.0: fast leader (240) with slow follower (100) is capped at 100.
    let mut sim = sim_with(authored_db(None));
    let leader = spawn(&mut sim, "fx_fast", v(-30, 0));
    let slow = spawn(&mut sim, "fx_slow", v(30, 0));
    sim.step(&[
        order(0, Order::Formation { units: vec![leader, slow], kind: FORM_LINE }),
        mv(1, &[leader, slow], v(0, 4000), Some(MoveMode::Formation)),
    ]);
    assert_eq!(sim.group_of(leader).unwrap().leader, leader);
    for _ in 0..180 {
        sim.step(&[]);
        let spd = sim.unit(leader).unwrap().speed;
        assert!(spd <= fx(100), "leader speed {spd:?} exceeded slow minimum 100");
    }
    assert!(sim.unit(leader).unwrap().speed >= fx(99), "leader should cruise at ~100");

    // Authored key = 0.5: leader is capped at 100 * 0.5 = 50.
    let mut sim_half = sim_with(authored_db(Some("0.5")));
    let leader_h = spawn(&mut sim_half, "fx_fast", v(-30, 0));
    let slow_h = spawn(&mut sim_half, "fx_slow", v(30, 0));
    sim_half.step(&[
        order(0, Order::Formation { units: vec![leader_h, slow_h], kind: FORM_LINE }),
        mv(1, &[leader_h, slow_h], v(0, 4000), Some(MoveMode::Formation)),
    ]);
    for _ in 0..180 {
        sim_half.step(&[]);
        let spd = sim_half.unit(leader_h).unwrap().speed;
        assert!(spd <= fx(50), "leader speed {spd:?} exceeded halved cap 50");
    }
    assert!(sim_half.unit(leader_h).unwrap().speed >= fx(49), "leader should cruise at ~50");
}

#[test]
fn follower_on_slot_matches_leader_ahead_clamps_to_fifth_behind_flies_own_speed() {
    let mut sim = sim_with(authored_db(None));
    // Leader (240, capped to 100 by slow) at z = 0.
    // f_on_slot (240) at z = 0 (on its slot).
    // f_ahead (240) at z = 400 (more than path_lead=150 ahead of slot -> 0.2 * 100 = 20).
    // f_behind (240) at z = -400 (behind slot -> uncapped 240).
    let leader = spawn(&mut sim, "fx_fast", v(-90, 0));
    let f_on = spawn(&mut sim, "fx_fast", v(-30, 0));
    let f_ahead = spawn(&mut sim, "fx_fast", v(30, 400));
    let f_behind = spawn(&mut sim, "fx_fast", v(90, -400));
    let slow = spawn(&mut sim, "fx_slow", v(150, 0));

    sim.step(&[
        order(0, Order::Formation { units: vec![leader, f_on, f_ahead, f_behind, slow], kind: FORM_LINE }),
        mv(1, &[leader, f_on, f_ahead, f_behind, slow], v(0, 5000), Some(MoveMode::Formation)),
    ]);

    // After acceleration settles (say 60 ticks):
    // - f_behind is still catching up and exceeds leader speed 100 (flies up to 240).
    // - f_ahead is decelerated toward 0.2 * 100 = 20 and never falls below 20 once settled.
    let mut behind_exceeded = false;
    for _ in 0..90 {
        sim.step(&[]);
        if sim.unit(f_behind).unwrap().speed > fx(120) {
            behind_exceeded = true;
        }
    }
    assert!(behind_exceeded, "behind follower should fly above leader speed to catch up");

    let on_spd = sim.unit(f_on).unwrap().speed;
    let leader_spd = sim.unit(leader).unwrap().speed;
    assert!((on_spd - leader_spd).abs() <= fx(5), "on-slot follower {on_spd:?} vs leader {leader_spd:?}");

    let ahead_spd = sim.unit(f_ahead).unwrap().speed;
    assert!(ahead_spd <= fx(30) && ahead_spd >= fx(19), "ahead follower {ahead_spd:?} should be ~20 (1/5 of 100)");
}

#[test]
fn member_leaving_raises_minimum_and_group_move_followers_are_uncapped() {
    // 1. Member leaving raises minimum from 100 to 240.
    let mut sim = sim_with(authored_db(None));
    let leader = spawn(&mut sim, "fx_fast", v(-30, 0));
    let f_fast = spawn(&mut sim, "fx_fast", v(30, 0));
    let slow = spawn(&mut sim, "fx_slow", v(90, 0));
    sim.step(&[
        order(0, Order::Formation { units: vec![leader, f_fast, slow], kind: FORM_LINE }),
        mv(1, &[leader, f_fast, slow], v(0, 5000), Some(MoveMode::Formation)),
    ]);
    for _ in 0..60 {
        sim.step(&[]);
    }
    assert!(sim.unit(leader).unwrap().speed <= fx(100));

    // Slow leaves via Stop -> minimum rises to 240.
    sim.step(&[order(2, Order::Stop { units: vec![slow] })]);
    assert_eq!(sim.group_of(leader).unwrap().min_cruise_speed, fx(240));
    for _ in 0..90 {
        sim.step(&[]);
    }
    assert!(sim.unit(leader).unwrap().speed > fx(200), "leader should speed up after slow left");

    // 2. Group move: leader is capped at 100, fast follower is NOT capped (flies > 100).
    let mut sim_gm = sim_with(authored_db(None));
    let l_gm = spawn(&mut sim_gm, "fx_fast", v(-30, 0));
    let f_gm = spawn(&mut sim_gm, "fx_fast", v(30, 0));
    let s_gm = spawn(&mut sim_gm, "fx_slow", v(90, 0));
    sim_gm.step(&[
        order(0, Order::Formation { units: vec![l_gm, f_gm, s_gm], kind: FORM_LINE }),
        mv(1, &[l_gm, f_gm, s_gm], v(0, 4000), Some(MoveMode::Group)),
    ]);
    for _ in 0..90 {
        sim_gm.step(&[]);
    }
    assert!(sim_gm.unit(l_gm).unwrap().speed <= fx(100), "group-move leader capped at 100");
    assert!(sim_gm.unit(f_gm).unwrap().speed > fx(200), "group-move follower uncapped");
}

#[test]
fn mixed_group_spread_in_formation_move_is_bounded_compared_to_unpaced_group_move() {
    let run_spread = |mode: MoveMode| {
        let mut sim = sim_with(authored_db(None));
        let slow = spawn(&mut sim, "fx_slow", v(-30, 0));
        let fast = spawn(&mut sim, "fx_fast", v(30, 0));
        sim.step(&[
            order(0, Order::Formation { units: vec![slow, fast], kind: FORM_LINE }),
            mv(1, &[slow, fast], v(0, 3000), Some(mode)),
        ]);
        // Measure spread mid-trip (tick 360: fast unpaced follower races ahead of slow leader).
        for _ in 0..360 {
            sim.step(&[]);
        }
        dist_xz(sim.unit(fast).unwrap().pos, sim.unit(slow).unwrap().pos)
    };
    let formation_spread = run_spread(MoveMode::Formation);
    let unpaced_spread = run_spread(MoveMode::Group);
    assert!(formation_spread < 120.0, "paced spread {formation_spread} should stay tight");
    assert!(unpaced_spread > 500.0, "unpaced spread {unpaced_spread} strings out");
}

#[test]
fn pace_simulation_is_deterministic_across_runs_and_snapshot() {
    let db = authored_db(None);
    let mut a = sim_with(Arc::clone(&db));
    let mut b = sim_with(Arc::clone(&db));
    for s in [&mut a, &mut b] {
        let fast = spawn(s, "fx_fast", v(-30, 0));
        let slow = spawn(s, "fx_slow", v(30, 0));
        s.step(&[
            order(0, Order::Formation { units: vec![fast, slow], kind: FORM_LINE }),
            mv(1, &[fast, slow], v(0, 3000), Some(MoveMode::Formation)),
        ]);
    }
    for _ in 0..100 {
        a.step(&[]);
        b.step(&[]);
    }
    assert_eq!(a.digest(), b.digest());
    let snap = a.snapshot();
    let mut restored = Sim::from_snapshot(&snap, Some(db)).expect("snapshot loads");
    assert_eq!(restored.digest(), a.digest());
    for tick in 0..60 {
        let x = a.step(&[]);
        let y = restored.step(&[]);
        assert_eq!(x.view.digest, y.view.digest, "tick {tick}");
    }
}

#[test]
fn multi_craft_move_warp_enters_warp_together_and_travels_together() {
    let mut sim = sim_with(authored_db(None));
    let leader = spawn(&mut sim, "fx_warp_fast", v(-60, 0));
    let ahead = spawn(&mut sim, "fx_warp_fast", v(60, 80));
    let slow = spawn(&mut sim, "fx_warp_slow", v(0, -60));
    let members = [leader, ahead, slow];

    sim.step(&[order(
        0,
        Order::MoveWarp { units: members.to_vec(), to: v(0, 12000), queue: false, mode: None },
    )]);
    assert_eq!(sim.group_of(leader).unwrap().leader, leader);

    let mut first_warp_tick = [None; 3];
    let mut all_at_warp_together = false;
    for tick in 1..=160 {
        sim.step(&[]);
        let mut all_warping = true;
        for (i, &id) in members.iter().enumerate() {
            let u = sim.unit(id).unwrap();
            if u.speed > u.stats.max_speed {
                first_warp_tick[i].get_or_insert(tick);
            } else {
                all_warping = false;
            }
        }
        if all_warping {
            all_at_warp_together = true;
        }
    }

    let entries: Vec<u32> = first_warp_tick
        .into_iter()
        .map(|t| t.expect("every warp-capable member must enter warp"))
        .collect();
    let spread_ticks = entries.iter().max().unwrap() - entries.iter().min().unwrap();
    assert!(
        spread_ticks <= 40,
        "group members should enter warp together, entry ticks: {entries:?}"
    );
    assert!(all_at_warp_together, "all members should be at warp simultaneously mid-trip");

    let leader_pos = sim.unit(leader).unwrap().pos;
    for &id in &members {
        let pos = sim.unit(id).unwrap().pos;
        let d = dist_xz(pos, leader_pos);
        assert!(d < 500.0, "member {id:?} drifted too far from leader during warp: {d}");
    }
}
