//! The Armada II family guard (#2233): the station read in the ward's facing frame, the
//! circled station ward, the far point, the `avoidanceClass` follow branch and Roots' sight
//! rule, on the SIM-36 stand-in ships (`approach_tests::db`). The scenes are authored.

use std::sync::Arc;

use sta_content::{ContentDb, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::Job;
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
    let db = Arc::new(builder.unit(station).build().unwrap());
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
    let circle = n(3 * (12 + 60 + 50));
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
    assert_eq!(sim.unit(guard).unwrap().target, Some(v(12 + 12 + 50, 0)));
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
