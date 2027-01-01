//! SIM-36 attack approach, per profile, on a stand-in for the measured
//! Federation destroyer (impulse 140, combat 70, warp 400, range 400).

use std::sync::Arc;

use sta_content::{ApproachRules, ContentDb, MoveStats, Profile, Rules, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// A destroyer like `fdestroy`, its pulse weapon, and an unarmed target.
pub(crate) fn db(profile: Profile, warp_distance: Option<i32>) -> ContentDb {
    let mut gun = WeaponDef::new("st_pulse", "phaser", WeaponKind::Beam);
    gun.range = n(400);
    gun.damage = n(1);
    gun.refire = 60;
    gun.duration = 5;
    let mut ship = UnitDef::new("st_destroy", "craft");
    ship.race = "st".into();
    ship.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    ship.movement.combat_speed = n(70);
    ship.movement.warp_speed = n(400);
    ship.radius = n(12);
    ship.sensor = n(1200);
    ship.hull = n(100_000);
    ship.hardpoints = vec![sta_content::Hardpoint { weapon: sta_content::DefRef::new("st_pulse"), node: "hp01".into(), arc: None }];
    // The same ship seeing the whole stage, as the measured scenes did (`Fog=0`).
    let mut seer = ship.clone();
    seer.odf = "st_seer".into();
    seer.sensor = n(6000);
    let mut target = ship.clone();
    target.odf = "st_target".into();
    target.hardpoints.clear();
    let mut rules = Rules::default();
    if let Some(w) = warp_distance {
        rules = rules.with_approach(ApproachRules { min_move_warp_distance: n(w), ..ApproachRules::default() });
    }
    ContentDb::builder()
        .profile(profile)
        .features(profile.features())
        .weapon(gun)
        .unit(ship)
        .unit(seer)
        .unit(target)
        .build()
        .expect("consistent")
        .with_rules(rules)
}

pub(crate) fn sim(db: ContentDb) -> Sim {
    sim_with(Arc::new(db))
}

pub(crate) fn sim_with(db: Arc<ContentDb>) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db,
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    })
}

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

/// Shooter at the origin facing the target `dist` ahead; attack ordered on
/// tick 0. `(tick, speed, centre distance)` for `ticks` ticks.
pub(crate) fn run(profile: Profile, warp: Option<i32>, dist: i32, ticks: u32) -> (Sim, Vec<(u32, Fixed, Fixed)>) {
    run_in_pattern(profile, warp, dist, ticks, None)
}

/// [`run`] with an attack pattern ordered before the attack.
fn run_in_pattern(profile: Profile, warp: Option<i32>, dist: i32, ticks: u32, mode: Option<crate::command::AttackMode>) -> (Sim, Vec<(u32, Fixed, Fixed)>) {
    let mut sim = sim(db(profile, warp));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let s = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let t = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(0, dist), AHEAD).unwrap();
    if let Some(mode) = mode {
        sim.attack_modes.insert(s, mode);
    }
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![s], target: t }) };
    let mut out = Vec::new();
    for i in 0..ticks {
        let cmds = if i == 0 { vec![order.clone()] } else { Vec::new() };
        WorldSource::step(&mut sim, &cmds);
        let (a, b) = (sim.unit(s).unwrap(), sim.unit(t).unwrap());
        out.push((i, a.speed, b.pos.z - a.pos.z));
    }
    (sim, out)
}

fn top(trace: &[(u32, Fixed, Fixed)]) -> Fixed {
    trace.iter().map(|r| r.1).max().unwrap()
}

/// Highest speed while the target is nearer than `d` (centre distance).
fn top_within(trace: &[(u32, Fixed, Fixed)], d: i32, after_warp: bool) -> Fixed {
    let start = if after_warp { trace.iter().position(|r| r.1 > n(150)).unwrap_or(0) } else { 0 };
    trace[start..].iter().filter(|r| r.2 < n(d) && r.1 <= n(150)).map(|r| r.1).max().unwrap_or(Fixed::ZERO)
}

fn rest(trace: &[(u32, Fixed, Fixed)]) -> Fixed {
    let last = trace.last().unwrap();
    assert_eq!(last.1, Fixed::ZERO, "still moving");
    last.2
}

#[test]
fn stock_far_attack_warps_then_closes_at_combat_speed_and_stops_short_of_range() {
    let (_, tr) = run(Profile::Sta2Classic, Some(1100), 3000, 30 * 40);
    assert!(top(&tr) > n(390), "no warp: {:?}", top(&tr));
    // Out of warp before the target is 1100 + radii away; combat speed after.
    let first_slow = tr.iter().position(|r| r.1 > n(150)).map(|w| tr[w..].iter().find(|r| r.1 <= n(71)).unwrap()).unwrap();
    assert!(first_slow.2 > n(1000) && first_slow.2 < n(1250), "dropped out at {:?}", first_slow.2);
    assert!(top_within(&tr, 1000, true) <= n(71));
    // Stops where `D > W - buffer` turns false (350 + radii), braking from 70.
    let at = rest(&tr);
    assert!(at > n(340) && at < n(380), "stopped at {:?}", at);
}

#[test]
fn stock_near_attack_runs_at_combat_speed_without_warp() {
    let (_, tr) = run(Profile::Sta2Classic, Some(1100), 1000, 30 * 25);
    assert!(top(&tr) > n(69) && top(&tr) <= n(71), "{:?}", top(&tr));
    let at = rest(&tr);
    assert!(at > n(340) && at < n(380), "stopped at {:?}", at);
}

#[test]
fn roots_classic_warps_to_near_range_and_closes_at_impulse_inside_the_warp_distance() {
    // Roots running STA2 Classic: the Fo4 profile with Classic's 1100.
    let (_, far) = run(Profile::Fo4, Some(1100), 3000, 30 * 30);
    assert!(top(&far) > n(390));
    // Still in warp well inside the warp distance (measured: out at about 450 to 500).
    assert!(far.iter().any(|r| r.1 > n(300) && r.2 < n(900)));
    let (_, near) = run(Profile::Fo4, Some(1100), 1000, 30 * 25);
    assert!(top(&near) > n(130) && top(&near) <= n(140), "impulse: {:?}", top(&near));
    // No buffer: stops once in range (measured 312 centre to centre).
    let at = rest(&near);
    assert!(at > n(280) && at < n(424), "stopped at {:?}", at);
}

#[test]
fn fleet_ops_warp_distance_never_warps() {
    let (_, tr) = run(Profile::Fo4, Some(999_999), 3000, 30 * 40);
    assert!(top(&tr) <= n(140));
    assert!(rest(&tr) < n(424));
}

#[test]
fn an_attacker_in_range_does_not_move_and_its_target_moving_away_restarts_the_approach() {
    let (mut sim, tr) = run(Profile::Sta2Classic, Some(1100), 300, 30 * 3);
    assert_eq!(top(&tr), Fixed::ZERO);
    let t = EntityId(2);
    sim.units.get_mut(t).unwrap().pos = v(0, 900);
    WorldSource::step(&mut sim, &[]);
    WorldSource::step(&mut sim, &[]);
    assert!(sim.unit(EntityId(1)).unwrap().speed > Fixed::ZERO);
}

#[test]
fn an_unseen_or_cloaked_target_is_flown_to_without_warp_and_the_order_stands() {
    let mut sim = sim(db(Profile::Sta2Classic, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let s = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let t = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(0, 3000), AHEAD).unwrap();
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![s], target: t }) };
    WorldSource::step(&mut sim, &[order]);
    let mut top = Fixed::ZERO;
    for _ in 0..30 * 10 {
        WorldSource::step(&mut sim, &[]);
        top = top.max(sim.unit(s).unwrap().speed);
    }
    assert!(top <= n(140), "no warp toward an unseen target: {:?}", top);
    assert_eq!(sim.weapons.attack_of(s), Some(t));
    // Close by but cloaked: no homing, the craft holds its last goal.
    let at = sim.unit(s).unwrap().pos;
    sim.units.get_mut(t).unwrap().pos = Vec3 { x: at.x + n(300), y: at.y, z: at.z + n(300) };
    let u = sim.units.get_mut(t).unwrap();
    u.flags = u.flags.with(crate::view::UnitFlags::CLOAKED, true);
    let goal = sim.unit(s).unwrap().target;
    WorldSource::step(&mut sim, &[]);
    assert_eq!(sim.weapons.attack_of(s), Some(t));
    assert_eq!(sim.unit(s).unwrap().target, goal);
}

#[test]
fn a_dead_target_leaves_no_course_and_queued_legs_wait_for_the_attack() {
    let (mut sim, _) = run(Profile::Sta2Classic, Some(1100), 1000, 30 * 5);
    let (s, t) = (EntityId(1), EntityId(2));
    let mv = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![s], to: v(-500, 0), queue: true, mode: None }) };
    for _ in 0..30 * 10 {
        WorldSource::step(&mut sim, &[]);
    }
    WorldSource::step(&mut sim, &[mv]);
    for _ in 0..30 * 2 {
        WorldSource::step(&mut sim, &[]);
    }
    assert_eq!(sim.weapons.attack_of(s), Some(t));
    assert!(sim.movement.course(s).is_some_and(|c| c.waypoints == [v(-500, 0)]), "the leg waits");
    let kill = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Kill(t)) };
    WorldSource::step(&mut sim, &[kill]);
    WorldSource::step(&mut sim, &[]);
    assert_eq!(sim.weapons.attack_of(s), None);
    assert_eq!(sim.unit(s).unwrap().target, Some(v(-500, 0)), "on to the queued leg, not the old goal");
}

#[test]
fn a_move_order_replaces_the_attack() {
    let (mut sim, _) = run(Profile::Sta2Classic, Some(1100), 3000, 30);
    let mv = Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Move { units: vec![EntityId(1)], to: v(-500, 0), queue: false, mode: None }) };
    WorldSource::step(&mut sim, &[mv]);
    assert_eq!(sim.weapons.attack_of(EntityId(1)), None);
    assert_eq!(sim.unit(EntityId(1)).unwrap().target, Some(v(-500, 0)));
}

#[test]
fn warp_state_is_in_the_digest_and_survives_a_snapshot() {
    let (sim, tr) = run(Profile::Sta2Classic, Some(1100), 3000, 30 * 4);
    assert!(tr.last().unwrap().1 > n(390), "in warp at the end");
    assert!(sim.approach_warp.contains(EntityId(1)));
    let mut copy = sim.clone();
    copy.approach_warp.remove(EntityId(1));
    assert_ne!(copy.digest(), sim.digest());
    assert_eq!(copy.section_digests().differing(&sim.section_digests()), ["movement"]);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert!(back.approach_warp.contains(EntityId(1)));
}

/// [`db`] with the feature switch `warp_shape` off: warp as every profile without the measured
/// shape flies it (a speed ramp both ways, straight at warp, braking to turn).
pub(crate) fn db_ramped(profile: Profile, warp_distance: Option<i32>) -> ContentDb {
    let base = db(profile, warp_distance);
    let mut features = base.features().clone();
    features.warp_shape = false;
    let mut b = ContentDb::builder().profile(base.profile()).features(features);
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    b.build().unwrap().with_rules(base.rules().clone())
}

/// Without `warp_shape`: the rows are derived from the speed ramp.
#[test]
fn the_view_carries_warp_rows_for_an_attack_approach_sorted_by_id() {
    use crate::view::{WarpPhase, WarpRow};
    let mut sim = sim(db_ramped(Profile::Sta2Classic, Some(1100)));
    let db = Arc::clone(sim.content.as_ref().unwrap());
    // Spawned high id first, so the order of the rows is not the order of spawning.
    let late = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(60, 0), AHEAD).unwrap();
    let early = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let t = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(0, 3000), AHEAD).unwrap();
    assert!(late < early, "ids follow spawning");
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![early, late], target: t }) };
    assert!(sim.view().warp_rows.is_empty(), "nothing warps before the order");
    let mut seen: Vec<WarpPhase> = Vec::new();
    let mut mid_ramp: Option<(Sim, WarpRow)> = None;
    for i in 0..30 * 12 {
        let view = WorldSource::step(&mut sim, if i == 0 { std::slice::from_ref(&order) } else { &[] }).view;
        assert!(view.warp_rows.windows(2).all(|w| w[0].id < w[1].id), "sorted by id");
        let Some(row) = view.warp_of(early).copied() else { continue };
        assert_eq!(view.warp_of(late).map(|r| r.phase), Some(row.phase), "same course, same phase");
        // 400 - 140 at 2 x 400 per second, 30 ticks a second: 10 ticks.
        assert_eq!(row.ramp_len, 10);
        assert!(row.ramp_start <= view.tick);
        match row.phase {
            WarpPhase::Entering => {
                assert!(view.tick - row.ramp_start <= u64::from(row.ramp_len));
                if mid_ramp.is_none() && row.ramp_start < view.tick {
                    mid_ramp = Some((sim.clone(), row));
                }
            }
            WarpPhase::AtWarp => assert_eq!(row.ramp_start, view.tick - u64::from(row.ramp_len)),
            WarpPhase::Leaving => assert!(view.tick - row.ramp_start <= u64::from(row.ramp_len)),
        }
        if seen.last() != Some(&row.phase) {
            seen.push(row.phase);
        }
    }
    assert_eq!(seen, [WarpPhase::Entering, WarpPhase::AtWarp, WarpPhase::Leaving]);
    assert!(sim.view().warp_rows.is_empty(), "closing in at combat speed is not warp");
    // The rows come from the warp record and the speed alone: a snapshot taken
    // mid-ramp shows the same row, and the view adds nothing to the digest.
    let (sim, row) = mid_ramp.expect("a ramp in progress was seen");
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.view().warp_rows, sim.view().warp_rows);
    assert_eq!(back.view().warp_of(early), Some(&row));
    assert_eq!(back.digest(), sim.digest());
}

#[test]
fn explicit_combat_patterns_steer_and_survive_reload() {
    use crate::command::AttackMode;
    let mut aims = Vec::new();
    for mode in [AttackMode::FlyBy, AttackMode::Circle, AttackMode::Cloverleaf] {
        let mut sim = sim(db(Profile::Sta2Classic, Some(1100)));
        let db = sim.content.clone().unwrap();
        let ship = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let target = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(140, 220), AHEAD).unwrap();
        let cmd = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
        let units = vec![ship];
        let step = sim.step(&[
            cmd(1, Order::AttackMode { units: units.clone(), mode }),
            cmd(2, Order::Attack { units, target }),
        ]);
        assert!(!step.events.iter().any(|event| matches!(event, crate::SimEvent::Rejected { .. })));
        let aim = sim.units.get(ship).unwrap().target.expect("pattern waypoint");
        assert!(!aims.contains(&aim), "{mode:?} takes a distinct path");
        aims.push(aim);
        let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
        assert_eq!(restored.attack_mode(ship), Some(mode));
        for _ in 0..120 {
            sim.step(&[]);
            restored.step(&[]);
        }
        assert_eq!(sim.digest(), restored.digest());
        assert_ne!(sim.units.get(ship).unwrap().pos, Vec3::ZERO);
    }
}

#[test]
fn cloverleaf_uses_target_size_and_attacker_scan_range() {
    use crate::movement::approach::cloverleaf_aim;
    use crate::world::{Entity, EntityKind};

    let db = db(Profile::Sta2Classic, None);
    let def = db.unit(db.key("st_seer").unwrap()).unwrap();
    let ship = Entity::new(EntityKind::Craft, def.key, PlayerId(1), v(-150, 150), AHEAD, def.movement);
    let aim = |radius, scan, modifier| {
        cloverleaf_aim(&ship, Vec3::ZERO, n(radius), n(400), n(scan), n(modifier), None)
    };
    assert_ne!(aim(60, 1200, 1), aim(100, 1200, 1), "target's sphere sets the lobe size");
    assert_ne!(aim(100, 1200, 1), aim(100, 260, 1), "limited sensors shrink the lobe");
    assert_ne!(aim(100, 1200, 1), aim(100, 1200, 2), "the radius multiplier can be tuned");
    assert_eq!(aim(100, 30, 1), aim(100, 150, 1), "small scans hit the same minimum orbit");
}

#[test]
fn cloverleaf_switches_to_a_contained_circle_only_toward_the_map_edge() {
    use crate::movement::approach::cloverleaf_aim;
    use crate::world::{Entity, EntityKind};

    let db = db(Profile::Sta2Classic, None);
    let def = db.unit(db.key("st_seer").unwrap()).unwrap();
    let target = v(200, 0);
    let bounds = Some((v(-500, -500), v(500, 500)));
    let mut ship = Entity::new(EntityKind::Craft, def.key, PlayerId(1), v(335, 100), AHEAD, def.movement);
    let aim = |ship: &Entity, bounds| cloverleaf_aim(ship, target, n(90), n(400), n(1200), Fixed::ONE, bounds);
    let fallback = aim(&ship, bounds);
    assert_ne!(fallback, aim(&ship, None));
    let offset = (90.0 * 1.42 + 90.0 * 1.42) / 1.42;
    let (gap_x, gap_z) = (fallback.x - target.x, fallback.z - target.z);
    let gap = (gap_x * gap_x + gap_z * gap_z).sqrt().to_f32();
    assert!((gap - offset).abs() < 0.1, "near-edge pursuit circles the target");
    assert!(fallback.x <= n(500) && fallback.z <= n(500));

    ship.pos.x = n(60);
    assert_eq!(aim(&ship, bounds), aim(&ship, None), "the farther side still has room for lobes");
}

/// R6 `turnToFire`: a craft whose class sets it off holds its heading while it stands and shoots
/// (the Fleet Operations hooks; read from the hooks, static). The loader reads the key under those
/// profiles only, so the flag stays off elsewhere.
#[test]
fn a_craft_without_turn_to_fire_holds_its_heading_in_range() {
    let heading_after = |hold: bool| {
        let base = db(Profile::Fo4, Some(1100));
        let mut builder = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
        for mut unit in base.units().cloned() {
            unit.fleet_policy.hold_heading = hold && unit.odf == "st_seer";
            builder = builder.unit(unit);
        }
        for weapon in base.weapons().cloned() {
            builder = builder.weapon(weapon);
        }
        let mut sim = sim(builder.build().expect("consistent"));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let t = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(300, 0), AHEAD).unwrap();
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![s], target: t }) };
        WorldSource::step(&mut sim, &[order]);
        for _ in 0..90 {
            WorldSource::step(&mut sim, &[]);
        }
        let u = sim.unit(s).unwrap();
        assert_eq!(u.speed, Fixed::ZERO, "stands in range");
        u.heading
    };
    assert_eq!(heading_after(true), AHEAD, "holds its heading");
    assert!(heading_after(false).0 > Fixed::from_f64(0.9), "turns to the target: {:?}", heading_after(false));
}

/// `turnToFire`: the Fleet Operations hooks also skip the stand-and-shoot turn for every craft
/// while it is fully cloaked by the Fleet Operations cloak, whatever the key says (read from the
/// hooks, static).
#[test]
fn a_craft_fully_cloaked_by_the_fleet_operations_cloak_holds_its_heading_in_range() {
    let heading_after = |cloaked: bool| {
        let base = db(Profile::Fo4, Some(1100));
        let mut builder = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
        for mut unit in base.units().cloned() {
            if unit.odf == "st_seer" {
                unit.hardpoints.push(sta_content::Hardpoint { weapon: sta_content::DefRef::new("st_veil"), node: "hp09".into(), arc: None });
            }
            builder = builder.unit(unit);
        }
        for weapon in base.weapons().cloned() {
            builder = builder.weapon(weapon);
        }
        // An open Fleet Operations cloak (invented values): weapons stay on, so the attack goes on.
        let mut veil = sta_content::WeaponDef::new("st_veil", "cloakingdeviceimp", sta_content::WeaponKind::Beam);
        veil.disable_weapons = false;
        veil.fleet_cloak = Some(sta_content::def::FleetCloak { initial: false, phase: false, disable_shields: false, shield_delay: 0, disable_weapons: false, drain: Fixed::ZERO });
        let mut sim = sim(builder.weapon(veil).build().expect("consistent"));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let s = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let t = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(300, 0), AHEAD).unwrap();
        let mut first = vec![Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![s], target: t }) }];
        if cloaked {
            first.push(Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(crate::command::Edit::ImmediateCloak(s)) });
        }
        WorldSource::step(&mut sim, &first);
        for _ in 0..90 {
            WorldSource::step(&mut sim, &[]);
        }
        let u = sim.unit(s).unwrap();
        assert_eq!(u.speed, Fixed::ZERO, "stands in range");
        u.heading
    };
    assert_eq!(heading_after(true), AHEAD, "holds its heading");
    assert!(heading_after(false).0 > Fixed::from_f64(0.9), "turns to the target: {:?}", heading_after(false));
}

/// Roots leaves a weapon whose `buttonSlot` is the range-skip value out of the engagement range, wherever it
/// is mounted; other profiles count every weapon. Invented names.
#[test]
fn roots_leaves_a_range_skip_button_slot_weapon_out_of_the_engagement_range() {
    let gun = |name: &str, range: i32, slot: Option<i64>| {
        let mut w = WeaponDef::new(name, "phaser", WeaponKind::Beam);
        w.range = n(range);
        w.damage = n(1);
        w.status_match.button_slot = slot.unwrap_or(0);
        w
    };
    let ship = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.hardpoints = mounts.iter().map(|m| sta_content::Hardpoint { weapon: sta_content::DefRef::new(*m), node: String::new(), arc: None }).collect();
        u
    };
    for profile in Profile::ALL {
        let db = ContentDb::builder()
            .profile(profile)
            .features(profile.features())
            .weapon(gun("rs_short", 300, None))
            .weapon(gun("rs_long", 900, Some(9999)))
            .unit(ship("rs_second", &["rs_short", "rs_long"]))
            .unit(ship("rs_first", &["rs_long", "rs_short"]))
            .unit(ship("rs_only", &["rs_long"]))
            .build()
            .unwrap();
        let range = |odf: &str| super::approach::attack_range(&db, db.unit(db.key(odf).unwrap()).unwrap());
        let roots = profile == Profile::Fo4;
        let skipped = if roots { n(300) } else { n(900) };
        assert_eq!(range("rs_second"), Some(skipped), "{profile:?}: a later weapon");
        assert_eq!(range("rs_first"), Some(skipped), "{profile:?}: the first weapon");
        assert_eq!(range("rs_only"), (!roots).then_some(n(900)), "{profile:?}: every weapon skipped, no range");
    }
}

/// The same from the ODF text to the range: a Roots craft leaves the weapon with the range-skip `buttonSlot` out, every
/// other game counts it.
#[test]
fn the_range_skip_button_slot_reaches_the_attack_range_from_an_odf() {
    let files = [
        ("rs_ship.odf", "classLabel = \"CLASS\"\nweapon1 = \"rs_short\"\nweapon2 = \"rs_long\"\n"),
        ("rs_short.odf", "classLabel = \"cannon\"\nwpnName = \"S\"\nrange = 300\nordName = \"rs_ord\"\n"),
        ("rs_long.odf", "classLabel = \"cannon\"\nwpnName = \"L\"\nrange = 900\nbuttonSlot = 9999\nordName = \"rs_ord\"\n"),
        ("rs_ord.odf", "classLabel = \"pulse\"\ndamageBase = 5\nshotSpeed = 500\nlifeSpan = 2\n"),
    ];
    let names: Vec<String> = files.iter().map(|(name, _)| name.trim_end_matches(".odf").to_owned()).collect();
    for profile in Profile::ALL {
        // Each game's own class label of a warship: Armada I makes no object of one it does not have.
        let class = if profile == Profile::Sta1Classic { "wingman" } else { "craft" };
        let (db, _) = sta_content::odf::load_with(profile, &sta_content::Overrides::default(), &names, &mut |name, level| {
            files.iter().find(|(file, _)| level == 0 && *file == name).map(|(_, text)| text.replace("CLASS", class))
        }).unwrap();
        let ship = db.unit(db.key("rs_ship").unwrap()).unwrap();
        let expected = if profile == Profile::Fo4 { 300 } else { 900 };
        assert_eq!(super::approach::attack_range(&db, ship), Some(n(expected)), "{profile:?}");
    }
}

/// A Roots craft class whose buffer slots carry `keys`, attacking from seat 1 under `control`.
fn buffered(profile: Profile, keys: &str, control: Control) -> (Sim, EntityId, EntityId) {
    let base = db(profile, Some(1100));
    let text = format!("classLabel = \"craft\"\n{keys}");
    let ship = UnitDef {
        odf: "st_buffered".into(),
        raw: Arc::new(sta_odf::resolve("st_buffered", &mut |_| Some(text.clone())).unwrap()),
        ..base.unit(base.key("st_seer").unwrap()).unwrap().clone()
    };
    let gun = base.weapons().find(|w| w.odf == ship.hardpoints[0].weapon.odf).unwrap().clone();
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .weapon(gun).unit(ship).unit(base.unit(base.key("st_target").unwrap()).unwrap().clone())
        .build().unwrap();
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control };
    let db = Arc::new(db);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(sta_content::MapDef::empty()),
        content: db.clone(),
        players: vec![seat(1, control), seat(2, Control::Idle)],
        options: GameOptions::default(),
    });
    let ship = sim.spawn_def(db.key("st_buffered").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let target = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(140, 220), AHEAD).unwrap();
    (sim, ship, target)
}

fn pattern(sim: &Sim, id: EntityId) -> Option<crate::command::AttackMode> {
    let db = sim.content.clone().unwrap();
    let unit = sim.units.get(id).unwrap();
    sim.dogfight_pattern(&db, unit, db.unit(unit.def).unwrap())
}

#[test]
fn roots_computer_craft_take_their_dogfight_pattern_from_the_buffer_slots() {
    use crate::command::AttackMode;
    let ai = || Control::Ai("skirmish".into());
    for (keys, expected) in [
        ("", None),
        ("northBuffer = 1\n", Some(AttackMode::Circle)),
        ("westBuffer = 1\n", Some(AttackMode::Cloverleaf)),
        ("eastBuffer = 1\n", Some(AttackMode::FlyBy)),
        // The later test wins: east over west over north.
        ("northBuffer = 1\nwestBuffer = 1\n", Some(AttackMode::Cloverleaf)),
        ("northBuffer = 1\nwestBuffer = 1\neastBuffer = 2\n", Some(AttackMode::FlyBy)),
        // The test is on the raw bits: minus zero counts, zero does not.
        ("northBuffer = -0\n", Some(AttackMode::Circle)),
        ("northBuffer = 0\n", None),
    ] {
        let (sim, ship, _) = buffered(Profile::Fo4, keys, ai());
        assert_eq!(pattern(&sim, ship), expected, "{keys:?}");
    }
    // A human seat's craft keeps the default; an explicit order wins over the slots.
    let (sim, ship, _) = buffered(Profile::Fo4, "northBuffer = 1\n", Control::Human);
    assert_eq!(pattern(&sim, ship), None);
    let (mut sim, ship, _) = buffered(Profile::Fo4, "northBuffer = 1\n", ai());
    sim.attack_modes.insert(ship, AttackMode::FlyBy);
    assert_eq!(pattern(&sim, ship), Some(AttackMode::FlyBy));
    // Every other game reads the slots for station placement only.
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (sim, ship, _) = buffered(profile, "northBuffer = 1\n", ai());
        assert_eq!(pattern(&sim, ship), None, "{profile:?}");
    }
}

#[test]
fn a_roots_computer_craft_flies_its_buffer_pattern_like_an_ordered_one() {
    use crate::command::AttackMode;
    let aim = |keys: &str, ordered: Option<AttackMode>| {
        let (mut sim, ship, target) = buffered(Profile::Fo4, keys, Control::Ai("skirmish".into()));
        let cmd = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
        let mut cmds = Vec::new();
        if let Some(mode) = ordered {
            cmds.push(cmd(1, Order::AttackMode { units: vec![ship], mode }));
        }
        cmds.push(cmd(2, Order::Attack { units: vec![ship], target }));
        sim.step(&cmds);
        sim.units.get(ship).unwrap().target
    };
    let circling = aim("northBuffer = 1\n", None);
    assert_eq!(circling, aim("", Some(AttackMode::Circle)));
    assert_ne!(circling, aim("", None));
}

const PATTERNS: [crate::command::AttackMode; 3] =
    [crate::command::AttackMode::FlyBy, crate::command::AttackMode::Circle, crate::command::AttackMode::Cloverleaf];

/// Stock Armada II flies in at combat speed and without warp once a pattern is ordered; elsewhere the pattern
/// changes nothing until the ship is in reach.
#[test]
fn only_stock_armada_two_closes_in_at_combat_speed_with_an_ordered_pattern() {
    // Out of reach of the guns, where no pattern is flown yet.
    let closing = |(_, trace): (Sim, Vec<(u32, Fixed, Fixed)>)| {
        let way: Vec<_> = trace.iter().copied().take_while(|r| r.2 > n(430)).collect();
        assert!(way.len() < trace.len(), "it gets there");
        way
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let plain = closing(run(profile, Some(1100), 3000, 30 * 50));
        assert!(top(&plain) > n(130), "{profile:?}: impulse speed at least without a pattern");
        for mode in PATTERNS {
            let way = closing(run_in_pattern(profile, Some(1100), 3000, 30 * 50, Some(mode)));
            if profile == Profile::Sta2Classic {
                assert!(top(&way) > n(69) && top(&way) <= n(71), "{mode:?}: {:?}", top(&way));
            } else {
                assert_eq!(way, plain, "{profile:?} {mode:?}");
            }
        }
    }
}

/// The route of such a ship is not planned as one that warps, and a pattern ordered at warp ends the warp.
#[test]
fn a_pattern_ordered_at_warp_ends_the_warp_in_stock_armada_two() {
    for mode in PATTERNS {
        let (mut sim, trace) = run(Profile::Sta2Classic, Some(1100), 5000, 30 * 6);
        let ship = EntityId(1);
        assert!(trace.last().unwrap().1 > n(390) && trace.last().unwrap().2 > n(2500), "at warp and far: {:?}", trace.last());
        let wants_warp = |sim: &mut Sim| {
            let wells = sim.gravity_wells();
            sim.steer_attackers(&wells, &[]).into_iter().find(|p| p.0 == ship).unwrap().1.wants_warp
        };
        assert!(wants_warp(&mut sim));
        sim.attack_modes.insert(ship, mode);
        assert!(!wants_warp(&mut sim), "{mode:?}");
        for _ in 0..30 * 4 {
            sim.step(&[]);
        }
        let speed = sim.unit(ship).unwrap().speed;
        assert!(speed > n(69) && speed <= n(71), "{mode:?}: {speed:?}");
    }
}

/// The long way at combat speed is progress to the stuck-order watch, which ends an attack of the ship's own
/// choice after a minute without any.
#[test]
fn the_long_way_in_at_combat_speed_does_not_count_as_stuck() {
    for mode in PATTERNS {
        let (mut sim, _) = run_in_pattern(Profile::Sta2Classic, Some(1100), 5500, 2, Some(mode));
        let (ship, enemy) = (EntityId(1), EntityId(2));
        sim.watchdog.picked(ship, crate::watchdog::OwnPick { enemy, named: false });
        assert!(sim.attack_is_watched(ship));
        let mut ticks = 0;
        while sim.unit(enemy).unwrap().pos.z - sim.unit(ship).unwrap().pos.z > n(430) {
            let step = sim.step(&[]);
            assert!(!step.events.iter().any(|e| matches!(e, crate::SimEvent::OrderAbandoned { .. } | crate::SimEvent::OrderBlocked { .. })), "{mode:?} at {ticks}");
            assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{mode:?} at {ticks}");
            assert!(sim.watchdog.row(ship).is_none_or(|r| r.replans == 0), "{mode:?} at {ticks}");
            ticks += 1;
            assert!(ticks < 30 * 90, "{mode:?}: gets there");
        }
        assert!(ticks > 30 * 60, "{mode:?}: longer than the watch waits, {ticks}");
    }
}

/// Each ship of the order for itself: the pattern it has already is dropped, another one replaces it.
#[test]
fn ordering_the_pattern_a_ship_has_drops_it() {
    use crate::command::AttackMode;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (mut sim, ship, _) = buffered(profile, "combat = 1\n", Control::Human);
        let wing = sim.spawn_def(sim.units.get(ship).unwrap().def, PlayerId(1), v(-200, 0), AHEAD).unwrap();
        let mut seq = 0;
        let mut order = |sim: &mut Sim, units: Vec<EntityId>, mode| {
            seq += 1;
            let step = sim.step(&[Command { player: PlayerId(1), seq, kind: CommandKind::Order(Order::AttackMode { units, mode }) }]);
            assert!(!step.events.iter().any(|event| matches!(event, crate::SimEvent::Rejected { .. })), "{profile:?}");
        };
        order(&mut sim, vec![ship], AttackMode::Circle);
        assert_eq!(sim.attack_mode(ship), Some(AttackMode::Circle), "{profile:?}");
        order(&mut sim, vec![ship, wing], AttackMode::Circle);
        assert_eq!((sim.attack_mode(ship), sim.attack_mode(wing)), (None, Some(AttackMode::Circle)), "{profile:?}");
        order(&mut sim, vec![ship, wing], AttackMode::FlyBy);
        assert_eq!((sim.attack_mode(ship), sim.attack_mode(wing)), (Some(AttackMode::FlyBy), Some(AttackMode::FlyBy)), "{profile:?}");
    }
}

/// Dropping the pattern in the middle of an attack, by ordering it again or by a formation, hands the ship back to
/// the ordinary attack: in reach it stands and shoots, out of reach it has a goal and gets nearer.
#[test]
fn a_ship_that_drops_its_pattern_attacks_on_without_one() {
    use crate::command::AttackMode;
    let gap = |sim: &Sim, a, b| crate::combat::weapons::flat(sim.units.get(a).unwrap().pos, sim.units.get(b).unwrap().pos).1;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        for mode in [AttackMode::FlyBy, AttackMode::Circle, AttackMode::Cloverleaf] {
            for by_formation in [false, true] {
                for in_reach in [true, false] {
                    let case = format!("{profile:?} {mode:?} formation {by_formation} in reach {in_reach}");
                    let (mut sim, ship, target) = buffered(profile, "combat = 1\n", Control::Human);
                    if !in_reach {
                        sim.units.get_mut(target).unwrap().pos = v(0, 900);
                    }
                    let cmd = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
                    let pattern = || Order::AttackMode { units: vec![ship], mode };
                    sim.step(&[cmd(1, pattern()), cmd(2, Order::Attack { units: vec![ship], target })]);
                    assert!(sim.units.get(ship).unwrap().target.is_some(), "{case}: under way");
                    let drop = if by_formation {
                        Order::Formation { units: vec![ship], kind: crate::movement::FORM_WEDGE }
                    } else {
                        pattern()
                    };
                    sim.step(&[cmd(3, drop)]);
                    assert_eq!(sim.attack_mode(ship), None, "{case}");
                    assert_eq!(sim.weapons.attack_of(ship), Some(target), "{case}: the attack goes on");
                    assert_eq!(sim.units.get(ship).unwrap().target.is_none(), in_reach, "{case}");
                    if !in_reach {
                        let before = gap(&sim, ship, target);
                        for _ in 0..90 {
                            sim.step(&[]);
                        }
                        assert!(gap(&sim, ship, target) < before - n(50), "{case}: gets nearer");
                    }
                }
            }
        }
    }
}

/// Taking up a formation drops the ordered pattern; a computer's Roots ship falls back to its class's slot.
#[test]
fn taking_up_a_formation_drops_the_ordered_pattern() {
    use crate::command::AttackMode;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (mut sim, ship, _) = buffered(profile, "northBuffer = 1\n", Control::Ai("skirmish".into()));
        sim.attack_modes.insert(ship, AttackMode::FlyBy);
        let kind = crate::movement::FORM_WEDGE;
        sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(Order::Formation { units: vec![ship], kind }) }]);
        assert_eq!(sim.attack_mode(ship), None, "{profile:?}");
        let slot = (profile == Profile::Fo4).then_some(AttackMode::Circle);
        assert_eq!(pattern(&sim, ship), slot, "{profile:?}");
    }
}

/// The slots are read from the class a ship has now, so a computer's ship keeps its pattern across a save and
/// a ship that changes hands to a player loses it.
#[test]
fn a_buffer_pattern_survives_a_load_and_ends_with_the_computers_ownership() {
    use crate::command::AttackMode;
    let (mut sim, ship, _) = buffered(Profile::Fo4, "NORTHBUFFER = 1\n", Control::Ai("skirmish".into()));
    let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(pattern(&loaded, ship), Some(AttackMode::Circle));
    sim.units.get_mut(ship).unwrap().owner = crate::world::NEUTRAL;
    assert_eq!(pattern(&sim, ship), Some(AttackMode::Circle), "the neutral side");
    let (mut human, ship, _) = buffered(Profile::Fo4, "northBuffer = 1\n", Control::Human);
    assert_eq!(pattern(&human, ship), None);
    human.units.get_mut(ship).unwrap().owner = PlayerId(2);
    assert_eq!(pattern(&human, ship), Some(AttackMode::Circle), "captured by a seat no human drives");
}

fn close(a: Fixed, b: f64) -> bool {
    (a.to_f32() as f64 - b).abs() < 1e-3
}

/// The Armada II fly-by: the pass point is the target plus the anchor-to-target line turned a
/// quarter turn (one way per side) at the pass radius; the aim runs on along the line from the
/// anchor past it by 0.8 of the longest regular range less that radius (invented numbers).
#[test]
fn flyby_aim_passes_the_target_on_its_side_and_runs_on() {
    use crate::movement::approach::{FlyByRun, flyby_aim};
    let target = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: n(100) };
    let own = Vec3 { x: n(-300), y: Fixed::ZERO, z: n(-300) };
    let expected = |pass_x: f64| {
        let len = f64::from(Fixed::from_f64(pass_x * pass_x + 100.0 * 100.0).sqrt().to_f32());
        let scale = (len + 0.8 * 50.0 - 20.0) / len;
        (pass_x * scale, 100.0 * scale)
    };
    for (side, pass_x) in [(false, 20.0), (true, -20.0)] {
        let mut run = FlyByRun { target: EntityId(9), anchor: Vec3::ZERO, side, last: Vec3::ZERO };
        let aim = flyby_aim(&mut run, own, target, n(20), n(50));
        let (x, z) = expected(pass_x);
        assert!(close(aim.x, x) && close(aim.z, z) && aim.y == Fixed::ZERO, "{side}: {aim:?}");
        assert_eq!((run.anchor, run.side), (Vec3::ZERO, side), "far from the aim the run goes on");
    }
}

#[test]
fn flyby_starts_a_new_run_on_the_other_side_near_its_aim() {
    use crate::movement::approach::{FlyByRun, flyby_aim};
    let target = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: n(100) };
    let mut run = FlyByRun { target: EntityId(9), anchor: Vec3::ZERO, side: false, last: Vec3::ZERO };
    let aim = flyby_aim(&mut run.clone(), Vec3::ZERO, target, n(20), n(50));
    let own = Vec3 { x: aim.x - n(24), y: Fixed::ZERO, z: aim.z };
    assert_eq!(flyby_aim(&mut run, own, target, n(20), n(50)), aim, "this update still flies to the aim found");
    assert_eq!((run.anchor, run.side), (own, true));
    let mut far = FlyByRun { target: EntityId(9), anchor: Vec3::ZERO, side: false, last: Vec3::ZERO };
    flyby_aim(&mut far, Vec3 { x: aim.x - n(26), ..own }, target, n(20), n(50));
    assert_eq!((far.anchor, far.side), (Vec3::ZERO, false));
}

#[test]
fn flyby_radius_is_the_smaller_of_reach_and_twice_both_radii() {
    use crate::movement::approach::{PatternReach, flyby_radius};
    let reach = |all| PatternReach { all: n(all), regular: n(all), point_aimed: false };
    assert_eq!(flyby_radius(reach(400), n(30), n(12)), n(84));
    assert_eq!(flyby_radius(reach(60), n(30), n(12)), n(60));
}

/// The Armada II circle: radius `min(longest range, modifier x target radius)`, raised to the
/// point-aimed minimum; the aim is the pursuit angle ahead on the circle, at the lower of the
/// craft's height and the height at which a point on the circle is at range (invented numbers).
#[test]
fn circle_aim_runs_the_pursuit_angle_ahead_on_its_radius() {
    use crate::movement::approach::{PatternReach, circle_aim};
    use crate::world::{Entity, EntityKind};
    let db = db(Profile::Sta2Classic, None);
    let def = db.unit(db.key("st_seer").unwrap()).unwrap();
    let mut ship = Entity::new(EntityKind::Craft, def.key, PlayerId(1), v(500, 0), AHEAD, def.movement);
    ship.pos.y = n(40);
    let reach = |all, point_aimed: bool| PatternReach { all: n(all), regular: n(all), point_aimed };
    let angle = Fixed::from_f64(std::f64::consts::FRAC_PI_6);
    let radius_of = |aim: Vec3| ((aim.x * aim.x + aim.z * aim.z).sqrt()).to_f32() as f64;
    // modifier x radius below the range
    let aim = circle_aim(&ship, Vec3::ZERO, n(10), reach(400, false), n(3), angle);
    assert!((radius_of(aim) - 30.0).abs() < 1e-2, "{aim:?}");
    let bearing = crate::kinematics::atan2(aim.z, aim.x);
    assert!((bearing + angle).abs() < Fixed::from_f64(1e-3), "the aim runs the angle ahead: {bearing:?}");
    assert_eq!(aim.y, n(40), "the craft's own height is the lower");
    // the range caps it, and the height at range is now the lower
    let aim = circle_aim(&ship, Vec3::ZERO, n(100), reach(50, false), n(3), angle);
    assert!((radius_of(aim) - 50.0).abs() < 1e-2);
    assert_eq!(aim.y, Fixed::ZERO);
    ship.pos.y = n(500);
    let aim = circle_aim(&ship, Vec3::ZERO, n(10), reach(400, false), n(3), angle);
    assert_eq!(aim.y, n(400 * 400 - 30 * 30).sqrt(), "{aim:?}");
    // a point-aimed regular weapon raises the radius to its minimum
    let raised = circle_aim(&ship, Vec3::ZERO, n(10), reach(400, true), n(3), angle);
    assert!((radius_of(raised) - 200.0).abs() < 1e-2);
}

/// Every Armada II game flies the engine cloverleaf for an ordered cloverleaf, and the circle and
/// fly-by by the engine geometry; Native keeps STA64's own steering.
#[test]
fn every_armada_two_game_flies_the_engine_patterns() {
    use crate::command::AttackMode;
    use crate::movement::approach::cloverleaf_aim;
    let first_aim = |profile: Profile, mode| {
        let mut sim = sim(db(profile, Some(1100)));
        let db = sim.content.clone().unwrap();
        let ship = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let target = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(140, 220), AHEAD).unwrap();
        let before = sim.units.get(ship).unwrap().clone();
        let cmd = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
        sim.step(&[cmd(1, Order::AttackMode { units: vec![ship], mode }), cmd(2, Order::Attack { units: vec![ship], target })]);
        let clover = cloverleaf_aim(&before, v(140, 220), n(12), n(400), n(6000), db.rules().cloverleaf_radius_modifier(), sim.bounds);
        (sim.units.get(ship).unwrap().target.unwrap(), clover, sim.flyby_runs.get(ship).copied())
    };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (aim, clover, _) = first_aim(profile, AttackMode::Cloverleaf);
        assert_eq!(aim, clover, "{profile:?}");
        let (_, _, run) = first_aim(profile, AttackMode::FlyBy);
        assert!(run.is_some_and(|run| run.anchor == Vec3::ZERO), "{profile:?}: the run starts where the craft is");
        let (circle, _, run) = first_aim(profile, AttackMode::Circle);
        assert!(run.is_none());
        // the target's radius 12 times the stock-executable multiplier 10 is under the range
        let (gx, gz) = (circle.x - n(140), circle.z - n(220));
        assert!(((gx * gx + gz * gz).sqrt().to_f32() as f64 - 120.0).abs() < 1e-2, "{profile:?}: {circle:?}");
    }
    let (aim, clover, run) = first_aim(Profile::Native, AttackMode::Cloverleaf);
    assert_ne!(aim, clover);
    assert!(run.is_none());
}

/// A fly-by run lasts as long as the attack and survives a reload; a new attack starts a new run.
#[test]
fn a_flyby_run_lasts_its_attack_and_survives_reload() {
    use crate::command::AttackMode;
    let mut sim = sim(db(Profile::Sta2Classic, Some(1100)));
    let db = sim.content.clone().unwrap();
    let ship = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
    let target = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(140, 220), AHEAD).unwrap();
    let cmd = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
    sim.step(&[cmd(1, Order::AttackMode { units: vec![ship], mode: AttackMode::FlyBy }), cmd(2, Order::Attack { units: vec![ship], target })]);
    let run = *sim.flyby_runs.get(ship).expect("a run");
    for _ in 0..30 {
        sim.step(&[]);
    }
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(restored.flyby_runs.get(ship), sim.flyby_runs.get(ship));
    assert_eq!(sim.flyby_runs.get(ship).map(|r| r.target), Some(run.target));
    for _ in 0..60 {
        sim.step(&[]);
        restored.step(&[]);
    }
    assert_eq!(sim.digest(), restored.digest());
    sim.step(&[cmd(3, Order::Stop { units: vec![ship] })]);
    assert!(sim.flyby_runs.get(ship).is_none(), "the attack ended");
}

/// A fly-by run's target taken out of the world after the attack was steered (a kill, or the
/// retirement of a replaced unit, both later in the tick) takes the run with it, so the snapshot
/// of that tick loads.
#[test]
fn a_flyby_run_goes_with_its_target_when_it_is_removed() {
    use crate::command::AttackMode;
    for kill in [true, false] {
        let mut sim = sim(db(Profile::Sta2Classic, Some(1100)));
        let db = sim.content.clone().unwrap();
        let ship = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let target = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(140, 220), AHEAD).unwrap();
        let cmd = |seq, order| Command { player: PlayerId(1), seq, kind: CommandKind::Order(order) };
        sim.step(&[cmd(1, Order::AttackMode { units: vec![ship], mode: AttackMode::FlyBy }), cmd(2, Order::Attack { units: vec![ship], target })]);
        assert!(sim.flyby_runs.get(ship).is_some());
        assert!(if kill { sim.despawn(target, Some(ship)) } else { sim.retire(target) });
        assert!(sim.flyby_runs.get(ship).is_none(), "kill {kill}: the run goes with its target");
        let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).expect("the snapshot of that tick loads");
        assert_eq!(restored.digest(), sim.digest(), "kill {kill}");
    }
}

/// An all-out attack names enemy stations the team saw once and no longer sees: the attacker keeps such an order,
/// flies there and opens fire.
#[test]
fn a_station_out_of_sight_is_flown_to_and_fired_at() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let base = db(profile, Some(1100));
        let mut station = base.unit(base.key("st_target").unwrap()).unwrap().clone();
        station.odf = "st_station".into();
        station.class = sta_content::ClassLabel::new("starbase");
        let mut builder = ContentDb::builder().profile(profile).features(profile.features()).unit(station);
        for w in base.weapons() {
            builder = builder.weapon(w.clone());
        }
        for u in base.units() {
            builder = builder.unit(u.clone());
        }
        let mut sim = sim(builder.build().unwrap().with_rules(base.rules().clone()));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        let ship = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), AHEAD).unwrap();
        let target = sim.spawn_def(db.key("st_station").unwrap(), PlayerId(2), v(0, 3000), AHEAD).unwrap();
        sim.step(&[]);
        assert!(!sim.view().visible_to(PlayerId(1)).iter().any(|u| u.id == target), "{profile:?}: out of sight");
        let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target }) };
        let out = sim.step(&[order]);
        assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::Rejected { .. })), "{profile:?}");
        let fired = (0..30 * 90).any(|_| {
            let out = sim.step(&[]);
            assert_eq!(sim.weapons.attack_of(ship), Some(target), "{profile:?}: the order stands");
            out.events.iter().any(|e| matches!(e, crate::SimEvent::Fired { shooter, .. } if *shooter == ship))
        });
        assert!(fired, "{profile:?}");
    }
}
