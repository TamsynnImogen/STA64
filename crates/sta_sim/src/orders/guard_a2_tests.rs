//! The Armada II family guard (#2233): the station read in the ward's facing frame, the
//! circled station ward, the far point, the `avoidanceClass` follow branch and Roots' sight
//! rule, on the SIM-36 stand-in ships (`approach_tests::db`). The scenes are authored.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::Job;
use super::guard::{CIRCLE_FACTOR, FAR_MARGIN};
use crate::command::{Command, CommandKind, Order};
use crate::movement::approach_tests;
use crate::world::EntityKind;
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const HZ: u32 = TICK_HZ;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}
fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}
fn flat(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}
fn pos(sim: &Sim, id: EntityId) -> Vec3 {
    sim.unit(id).unwrap().pos
}
fn order(player: PlayerId, seq: u32, o: Order) -> Command {
    Command { player, seq, kind: CommandKind::Order(o) }
}
fn run(sim: &mut Sim, first: Vec<Command>, ticks: u32) {
    for i in 0..ticks {
        let cmds = if i == 0 { first.clone() } else { Vec::new() };
        WorldSource::step(sim, &cmds);
    }
}

/// The stand-in ships (radius 12; `st_target` unarmed, so a guard of that kind has no enemy)
/// and a station `st_base` of radius 60.
fn scene(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let base = approach_tests::db(profile, None);
    let mut builder = ContentDb::builder().profile(profile).features(profile.features());
    for weapon in base.weapons() {
        builder = builder.weapon(weapon.clone());
    }
    for unit in base.units() {
        builder = builder.unit(unit.clone());
    }
    let mut station = UnitDef::new("st_base", "starbase");
    station.radius = n(60);
    station.hull = n(100_000);
    station.sensor = n(6000);
    let mut orbital = UnitDef::new("st_orbital", "p_mining");
    orbital.radius = n(60);
    orbital.hull = n(100_000);
    orbital.sensor = n(6000);
    let db = Arc::new(builder.unit(station).unit(orbital).build().unwrap());
    (approach_tests::sim_with(Arc::clone(&db)), db)
}

fn spawn(sim: &mut Sim, db: &ContentDb, def: &str, player: u8, at: Vec3) -> EntityId {
    sim.spawn_def(db.key(def).unwrap(), PlayerId(player), at, AHEAD).unwrap()
}

/// The station offset's length in these scenes: the larger of the radii term and the spacing.
fn spacing(sim: &Sim) -> Fixed {
    (Fixed::from_bits(5 << 30) * n(24)).max(sim.group_rules().formation_spacing)
}

#[test]
fn the_station_point_turns_with_the_wards_heading_for_a_script_order() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_target", 1, v(250, 0));
    // The mission Lua guard is the script seat's order.
    run(&mut sim, vec![order(PlayerId::SCRIPT, 0, Order::Guard { units: vec![guard], ward })], 1);
    let s = spacing(&sim);
    let Some(Job::Guard { offset, .. }) = sim.scripted.job(guard).cloned() else { panic!("no guard row") };
    assert_eq!(offset, Vec3 { x: s, y: Fixed::ZERO, z: Fixed::ZERO }, "ward to guard, at the spacing");
    // Facing the world's forward axis the station is the side the guard stood on.
    run(&mut sim, vec![], 20 * HZ);
    assert!(flat(pos(&sim, guard), Vec3 { x: s, y: Fixed::ZERO, z: Fixed::ZERO }) < n(20), "{:?}", pos(&sim, guard));
    // The ward turns to face +x: the offset's x is read along its right, now -z.
    sim.unit_mut(ward).unwrap().heading = (Fixed::ONE, Fixed::ZERO);
    run(&mut sim, vec![], 30 * HZ);
    let at = pos(&sim, guard);
    assert!(flat(at, Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: -s }) < n(20), "the station did not turn: {at:?}");
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
}

#[test]
fn a_station_ward_with_no_enemy_is_circled() {
    let (mut sim, db) = scene(Profile::Fo4);
    let base = spawn(&mut sim, &db, "st_base", 1, v(0, 0));
    assert_eq!(sim.unit(base).unwrap().kind, EntityKind::Station);
    let guard = spawn(&mut sim, &db, "st_target", 1, v(400, 0));
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward: base })], 10 * HZ);
    // Three times the far point's distance (the two radii and the margin).
    let circle = n(CIRCLE_FACTOR * (12 + 60 + FAR_MARGIN));
    let (mut north, mut south, mut west) = (false, false, false);
    for _ in 0..(90 * HZ) {
        run(&mut sim, vec![], 1);
        let at = pos(&sim, guard);
        let d = flat(at, v(0, 0));
        assert!(d > circle - n(80) && d < circle + n(80), "off the circle: {d:?}");
        north |= at.z > n(200);
        south |= at.z < n(-200);
        west |= at.x < n(-200);
    }
    assert!(north && south && west, "the guard did not go round the station");
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
}

#[test]
fn a_far_guard_paths_to_the_far_point_beside_the_ward() {
    let (mut sim, db) = scene(Profile::FleetOps4);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_target", 1, v(3000, 0));
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 1);
    // The two radii and the margin from the ward's centre, toward the guard.
    assert_eq!(sim.unit(guard).unwrap().target, Some(v(12 + 12 + FAR_MARGIN, 0)));
    run(&mut sim, vec![], 10 * HZ);
    assert!(pos(&sim, guard).x < n(2500), "the guard did not fly in: {:?}", pos(&sim, guard));
}

#[test]
fn a_station_point_inside_a_stopped_craft_holds_the_guard_while_the_ward_is_idle() {
    let (mut sim, db) = scene(Profile::Fo3);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_target", 1, v(500, 0));
    let s = spacing(&sim);
    // A parked craft right on the station point.
    let parked = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), Vec3 { x: s, y: Fixed::ZERO, z: Fixed::ZERO }, AHEAD).unwrap();
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 10 * HZ);
    assert!(sim.unit(guard).unwrap().target.is_none(), "held: no new steering");
    assert!(flat(pos(&sim, guard), v(500, 0)) < n(5), "the held guard moved: {:?}", pos(&sim, guard));
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
    // The branch itself: displaced while the ward has an order, held while it is idle.
    let obstacles = sim.goal_obstacles(&db);
    let u = sim.unit(guard).unwrap().clone();
    // Off the line through the guard and the parked craft's centre (on it the point is unchanged).
    let station = Vec3 { z: n(10), ..pos(&sim, parked) };
    assert_eq!(crate::avoid::goal::guard_station(&db, &obstacles, &u, None, station, true), None);
    let moved = crate::avoid::goal::guard_station(&db, &obstacles, &u, None, station, false).unwrap();
    assert_ne!(moved, station);
}

#[test]
fn roots_drops_the_guard_of_a_ward_out_of_sight_and_stock_keeps_it() {
    for (profile, kept) in [(Profile::Fo4, false), (Profile::Sta2Classic, true)] {
        let (mut sim, db) = scene(profile);
        // `st_target` sees 1200: the ward is far out of the guard's team's sight.
        let guard = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let ward = spawn(&mut sim, &db, "st_target", 2, v(5000, 0));
        let near = spawn(&mut sim, &db, "st_target", 1, v(-300, 0));
        let mate = spawn(&mut sim, &db, "st_target", 1, v(-600, 0));
        run(&mut sim, vec![
            order(PlayerId::SCRIPT, 0, Order::Guard { units: vec![guard], ward }),
            order(PlayerId(1), 0, Order::Guard { units: vec![mate], ward: near }),
        ], 3);
        assert_eq!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })), kept, "{profile:?}");
        assert!(matches!(sim.scripted.job(mate), Some(Job::Guard { .. })), "{profile:?}: a ward in sight is kept");
    }
}

#[test]
fn a_restored_sim_picks_the_same_attacker_as_the_continuous_one() {
    // The enemy guard fires at our ward through its guard fire, which is no saved state: the
    // attacker our guard picks must come from saved state alone, or a loaded sim diverges.
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_destroy", 1, v(-400, 0));
    let their_ward = spawn(&mut sim, &db, "st_target", 2, v(450, 0));
    let their_guard = spawn(&mut sim, &db, "st_seer", 2, v(350, 0));
    run(&mut sim, vec![
        order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward }),
        order(PlayerId(2), 0, Order::Guard { units: vec![their_guard], ward: their_ward }),
    ], 1);
    let mut hit = false;
    for _ in 0..(15 * HZ) {
        run(&mut sim, vec![], 1);
        hit |= sim.alerts.since_hit(ward, sim.clock).is_some();
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        let mut ahead = sim.clone();
        for _ in 0..3 {
            assert_eq!(WorldSource::step(&mut ahead, &[]).view.digest, WorldSource::step(&mut loaded, &[]).view.digest, "diverged after a load at tick {}", sim.clock);
        }
    }
    assert!(hit, "the enemy guard never hit the ward");
}

#[test]
fn the_wards_attacker_out_of_reach_is_faced_not_chased_and_a_far_guard_flies_toward_it() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_destroy", 1, v(250, 0));
    // The attacker comes from the far side of the ward, out of the guard's reach.
    let foe = spawn(&mut sim, &db, "st_seer", 2, v(-900, 0));
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 5 * HZ);
    let settled = pos(&sim, guard);
    run(&mut sim, vec![order(PlayerId(2), 0, Order::Attack { units: vec![foe], target: ward })], 1);
    let mut faced = false;
    for _ in 0..(20 * HZ) {
        run(&mut sim, vec![], 1);
        faced |= sim.guard_face_plans().iter().any(|(id, plan)| *id == guard && plan.face == Some(pos(&sim, foe)));
        assert!(sim.weapons.attack_of(guard).is_none(), "the guard took an attack order");
    }
    assert!(faced, "the guard never turned toward the attacker");
    assert!(sim.alerts.since_hit(ward, sim.clock).is_some(), "the foe never hit the ward");
    assert!(flat(pos(&sim, guard), settled) < n(60), "the guard left its place: {:?}", pos(&sim, guard));
    assert!(flat(pos(&sim, guard), pos(&sim, foe)) > n(400), "the attacker came into reach");
    // Beyond the planning distance from the far point the guard flies to the point beside the
    // ward toward the enemy. Wait for a fresh hit, then move the guard far away.
    for _ in 0..(10 * HZ) {
        if sim.alerts.since_hit(ward, sim.clock).is_some_and(|age| age <= 10) {
            break;
        }
        run(&mut sim, vec![], 1);
    }
    assert!(sim.alerts.since_hit(ward, sim.clock).is_some_and(|age| age <= 10), "no fresh hit");
    sim.unit_mut(guard).unwrap().pos = v(3000, 0);
    let (w, f) = (pos(&sim, ward), pos(&sim, foe));
    run(&mut sim, vec![], 1);
    use crate::combat::ordnance_motion::{difference, direction, length};
    let d = difference(f, w);
    let dir = direction(d, length(d));
    let reach = n(12 + 12 + FAR_MARGIN);
    let far = Vec3 { x: w.x + dir.x * reach, y: w.y + dir.y * reach, z: w.z + dir.z * reach };
    assert_eq!(sim.unit(guard).unwrap().target, Some(far));
    assert!(sim.weapons.attack_of(guard).is_none());
}

#[test]
fn the_station_is_anchored_on_a_moving_wards_goal() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_target", 1, v(250, 0));
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 1);
    run(&mut sim, vec![order(PlayerId(1), 1, Order::Move { units: vec![ward], to: v(0, 3000), queue: false, mode: None })], 2);
    // The ward faces +z: the station is the offset beside its goal, not beside the ward.
    assert_eq!(sim.unit(guard).unwrap().target, Some(Vec3 { x: spacing(&sim), y: Fixed::ZERO, z: n(3000) }));
}

#[test]
fn an_orbital_mining_station_ward_is_not_circled() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let base = spawn(&mut sim, &db, "st_orbital", 1, v(0, 0));
    assert_eq!(sim.unit(base).unwrap().kind, EntityKind::Station);
    let guard = spawn(&mut sim, &db, "st_target", 1, v(400, 0));
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward: base })], 1);
    // It keeps station on its own side, not a point on the circle ahead of it.
    let s = (Fixed::from_bits(5 << 30) * n(72)).max(sim.group_rules().formation_spacing);
    assert_eq!(sim.unit(guard).unwrap().target, Some(Vec3 { x: s, y: Fixed::ZERO, z: Fixed::ZERO }));
}

/// Radii and distances of a guard are the engine's: the class radius (`shieldPad` included), about the middle of
/// the shape it is measured about, not the hull circle about the model's origin.
#[test]
fn the_station_and_the_far_point_use_the_class_radius_about_the_middle_of_the_shape() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (_, base) = scene(profile);
        let mut wide = base.unit(base.key("st_target").unwrap()).unwrap().clone();
        wide.odf = "st_wide".into();
        wide.build_radius = n(300);
        wide.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: v(0, 40), axes: Vec3 { x: n(80), y: n(80), z: n(300) } });
        let mut builder = ContentDb::builder().profile(profile).features(profile.features());
        for weapon in base.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in base.units() {
            builder = builder.unit(unit.clone());
        }
        let db = Arc::new(builder.unit(wide).build().unwrap());
        let mut sim = approach_tests::sim_with(Arc::clone(&db));
        // Both face the forward axis, so both middles lie 40 ahead of the origins.
        let ward = spawn(&mut sim, &db, "st_wide", 1, v(0, 0));
        let guard = spawn(&mut sim, &db, "st_wide", 1, v(0, -4000));
        run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 1);
        let Some(Job::Guard { offset, .. }) = sim.scripted.job(guard).cloned() else { panic!("no guard row") };
        assert_eq!(offset, v(0, -750), "{profile:?}: 1.25 times the two class radii");
        assert_eq!(sim.unit(guard).unwrap().target, Some(v(0, 40 - 600 - FAR_MARGIN)), "{profile:?}: from the ward's middle");
    }
}

/// The attacker is who hit the ward last, not the enemy nearest to it that aims at it.
#[test]
fn a_guard_answers_who_hit_its_ward_last() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, db) = scene(profile);
        let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let guard = spawn(&mut sim, &db, "st_destroy", 1, v(-100, 0));
        let near = spawn(&mut sim, &db, "st_target", 2, v(150, 0));
        let far = spawn(&mut sim, &db, "st_seer", 2, v(0, 300));
        run(&mut sim, vec![
            order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward }),
            order(PlayerId(2), 0, Order::Attack { units: vec![far], target: ward }),
        ], 1);
        let mut answered = false;
        for _ in 0..10 * HZ {
            run(&mut sim, vec![], 1);
            if sim.engagement.hit_of(ward).is_some() {
                // Aims at the ward without ever hitting it.
                sim.alerts.set_aim(near, ward);
                run(&mut sim, vec![], 1);
                assert_eq!(sim.scripted.guard_tick.fire, [(guard, far)], "{profile:?}");
                answered = true;
                break;
            }
        }
        assert!(answered, "{profile:?}: the ward was never hit");
    }
}

/// It cannot get to the target it has: it rests instead of pressing on, keeps its order, and takes its place once
/// that is free.
#[test]
fn a_held_guard_that_makes_no_headway_rests_until_its_place_is_free() {
    let (mut sim, db) = scene(Profile::Sta2Classic);
    let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
    let guard = spawn(&mut sim, &db, "st_target", 1, v(500, 0));
    let s = spacing(&sim);
    let other = spawn(&mut sim, &db, "st_target", 2, Vec3 { x: s, y: Fixed::ZERO, z: Fixed::ZERO });
    run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 1);
    sim.set_target(guard, Some(v(900, 0)));
    for _ in 0..90 * HZ {
        sim.unit_mut(guard).unwrap().pos = v(500, 0);
        let out = WorldSource::step(&mut sim, &[]);
        assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::OrderAbandoned { id } if *id == guard)));
    }
    assert!(sim.unit(guard).unwrap().target.is_none(), "it presses on");
    assert!(matches!(sim.scripted.job(guard), Some(Job::Guard { .. })));
    sim.despawn_removed(other);
    run(&mut sim, vec![], 1);
    let to = sim.unit(guard).unwrap().target.expect("on its way again");
    assert!(flat(to, v(0, 0)) < s + n(5) && to.x > Fixed::ZERO, "{to:?}");
}

/// A guard ahead of its place beside a ward on its way is slowed to a share of the ward's speed, one behind it is not.
#[test]
fn a_guard_ahead_of_its_ward_falls_back_and_one_behind_catches_up() {
    for (z, slowed) in [(150, true), (-150, false)] {
        let (mut sim, db) = scene(Profile::Sta2Classic);
        let ward = spawn(&mut sim, &db, "st_target", 1, v(0, 0));
        let guard = spawn(&mut sim, &db, "st_target", 1, v(250, 0));
        run(&mut sim, vec![order(PlayerId(1), 0, Order::Guard { units: vec![guard], ward })], 1);
        let side = spacing(&sim);
        sim.unit_mut(guard).unwrap().pos = Vec3 { x: side, y: Fixed::ZERO, z: n(z) };
        run(&mut sim, vec![order(PlayerId(1), 1, Order::Move { units: vec![ward], to: v(0, 900), queue: false, mode: None })], 1);
        let own = sim.unit(ward).unwrap().stats.max_speed;
        let pace = sim.scripted.guard_tick.pace.clone();
        assert_eq!(pace.len(), usize::from(slowed), "{z} ahead: {pace:?}");
        assert!(pace.iter().all(|&(id, speed)| id == guard && speed > Fixed::ZERO && speed < own));
        // Both end up at their place beside the ward.
        run(&mut sim, vec![], 40 * HZ);
        assert!(flat(pos(&sim, guard), pos(&sim, ward)) < side + n(100), "{z} ahead: {:?}", pos(&sim, guard));
    }
}

#[test]
fn a_loader_refuses_a_guard_whose_station_is_out_of_the_world() {
    let row = |x| vec![(EntityId(1), Job::Guard { ward: EntityId(2), offset: v(x, 0) })];
    assert!(super::Scripted::from_rows(row(-500)).is_some());
    assert!(super::Scripted::from_rows(row(2_000_000)).is_none());
    assert!(super::Scripted::from_rows(row(-2_000_000)).is_none());
}
