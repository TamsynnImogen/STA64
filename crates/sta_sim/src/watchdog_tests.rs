//! The stuck-order watch's windows, replan and exemptions.

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::{GIVE_UP, REPLAN};
use crate::command::{Command, CommandKind, Edit, MoveMode, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// Smooth-flight content with a craft of the given radius and top speed.
fn content(radius: i32, speed: i32) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Fo4);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            u.radius = Fixed::from_int(radius);
            u.movement.max_speed = Fixed::from_int(speed);
            u.movement.combat_speed = Fixed::from_int(speed);
            u.movement.turn_at_rest = Fixed::ONE;
            u.movement.turn_alpha_at_rest = Fixed::ONE;
            u.movement.forward_accel = Fixed::from_f64(0.5);
            u.movement.turn_omega = Fixed::from_f64(0.125);
            u.movement.turn_alpha = Fixed::from_f64(0.25);
            u.movement.too_close_to_turn = Fixed::from_int(128);
            u.movement.path_lead = Fixed::from_int(256);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn field(x: i32, z: i32, r: i32) -> Region {
    Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: v(x, z), radius: Fixed::from_int(r) } }
}

fn sim_with(regions: Vec<Region>, db: Arc<ContentDb>) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: db, players: vec![seat(1), seat(2)], options: GameOptions::default() })
}

fn put(sim: &mut Sim, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    sim.spawn_def(key, PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn go(sim: &mut Sim, ids: &[EntityId], to: Vec3, mode: Option<MoveMode>) {
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: ids.to_vec(), to, queue: false, mode }) }]);
}

fn gap(a: Vec3, b: Vec3) -> f64 {
    super::flat_dist_xz(a, b).to_f32() as f64
}

/// A wall of touching fields across the way at z = 500 from x = -`half` to `half`, its middle
/// field missing; the gap is plugged by a field neither the planner nor steering sees (a field
/// bound to a belt that does not visibly move), which still pushes craft out.
fn plugged_wall(db: Arc<ContentDb>, half: i32) -> Sim {
    let mut regions: Vec<Region> = (-half / 800..=half / 800).filter(|i| *i != 0).map(|i| field(i * 800, 500, 400)).collect();
    regions.push(field(0, 500, 400));
    let plug = (regions.len() - 1) as u32;
    let mut sim = sim_with(regions, db);
    sim.belts = crate::belts::Belts::of_map(
        &[BeltPath::new(vec![v(0, 0), v(0, 1)], Fixed::from_bits(1))],
        &[AsteroidBelt { region: plug, path: 0, offset: v(0, 500), t: Fixed::ZERO }],
        &sim.regions,
    );
    assert!(sim.belts.moving(plug as usize));
    sim
}

/// Run until `id` has no target or `limit` ticks pass; the ticks run and the events.
fn run(sim: &mut Sim, id: EntityId, limit: u64) -> (u64, Vec<SimEvent>) {
    let mut events = Vec::new();
    let mut ticks = 0;
    while sim.unit(id).unwrap().target.is_some() && ticks < limit {
        events.extend(sim.step(&[]).events);
        ticks += 1;
    }
    (ticks, events)
}

fn abandoned(events: &[SimEvent]) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { .. })).count()
}

/// A craft pinned against an obstacle its planner does not see replans within the first
/// window, round a keep-out, and reaches its goal by the way round the wall's end.
#[test]
fn a_pinned_craft_replans_and_arrives_by_another_route() {
    let mut sim = plugged_wall(content(100, 120), 2400);
    let ship = put(&mut sim, v(0, 0));
    let goal = v(0, 1500);
    go(&mut sim, &[ship], goal, None);
    let replanned = |sim: &Sim| sim.watchdog.to_rec().iter().find(|(id, _)| *id == ship).map(|(_, r)| r.replanned);
    let mut events = Vec::new();
    for _ in 0..REPLAN + 2 * crate::TICK_HZ as u64 {
        events.extend(sim.step(&[]).events);
    }
    let at = replanned(&sim).expect("still on its order");
    assert!(at != 0 && at <= REPLAN + crate::TICK_HZ as u64, "replanned at {at}");
    let (ticks, more) = run(&mut sim, ship, 12_000);
    events.extend(more);
    let end = sim.unit(ship).unwrap().pos;
    assert_eq!(abandoned(&events), 0, "ended as stuck at {end:?} after {ticks} more ticks");
    assert!(gap(end, goal) < 200.0, "ended at {end:?} after {ticks} more ticks");
    assert!(end.z > Fixed::from_int(1000), "{end:?}");
}

/// With no route to try (the planner off), the order ends after both windows, with the
/// blocked-order event, and not before.
#[test]
fn a_craft_with_no_other_route_ends_after_the_second_window() {
    let mut sim = plugged_wall(content(100, 120), 2400);
    sim.mission_switches.path_planning = Some(false);
    let ship = put(&mut sim, v(0, 0));
    go(&mut sim, &[ship], v(0, 1500), None);
    let (ticks, events) = run(&mut sim, ship, 4 * (REPLAN + GIVE_UP));
    assert!(sim.unit(ship).unwrap().target.is_none(), "still on its order after {ticks} ticks");
    assert!(ticks + 1 >= REPLAN + GIVE_UP, "ended early: {ticks}");
    assert!(ticks <= REPLAN + GIVE_UP + 2 * crate::TICK_HZ as u64, "ended late: {ticks}");
    assert_eq!(abandoned(&events), 1);
    assert!(events.iter().any(|e| matches!(e, SimEvent::OrderBlocked { id } if *id == ship)));
}

/// A group paced by a member held still waits with it: its leader keeps its order far past
/// both windows.
#[test]
fn a_group_waiting_for_a_held_member_is_never_ended() {
    let mut sim = sim_with(Vec::new(), content(100, 120));
    let ships = [put(&mut sim, v(0, 0)), put(&mut sim, v(300, 0)), put(&mut sim, v(-300, 0))];
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::MaxSpeed(ships[2], Some(Fixed::ZERO))) }]);
    go(&mut sim, &ships, v(0, 20_000), Some(MoveMode::Formation));
    let mut events = Vec::new();
    for _ in 0..3 * (REPLAN + GIVE_UP) {
        events.extend(sim.step(&[]).events);
    }
    assert_eq!(abandoned(&events), 0);
    let leader = sim.groups.of_entity(ships[0]).expect("still a group").leader;
    assert!(sim.unit(leader).unwrap().target.is_some(), "the leader lost its order");
}

/// A pass that holds a craft back after the planner (a wait for a moving field) excuses it
/// tick by tick, and the watch never ends it.
#[test]
fn an_excused_craft_is_never_ended() {
    let mut sim = plugged_wall(content(100, 120), 2400);
    sim.mission_switches.path_planning = Some(false);
    let ship = put(&mut sim, v(0, 0));
    go(&mut sim, &[ship], v(0, 1500), None);
    let mut events = Vec::new();
    for _ in 0..3 * (REPLAN + GIVE_UP) {
        let tick = sim.clock;
        sim.watchdog.excuse(ship, tick);
        events.extend(sim.step(&[]).events);
    }
    assert_eq!(abandoned(&events), 0);
    assert!(sim.unit(ship).unwrap().target.is_some());
}

/// A slow, large craft flying round a long wall gets no nearer in a straight line for far
/// longer than both windows, but nearer along its route all the time: it arrives.
#[test]
fn a_slow_large_craft_on_a_long_detour_is_never_ended() {
    let wall: Vec<Region> = (-12..=12).map(|i| field(i * 400, 500, 400)).collect();
    let mut sim = sim_with(wall, content(240, 24));
    let ship = put(&mut sim, v(0, 0));
    let goal = v(0, 1700);
    go(&mut sim, &[ship], goal, None);
    let (ticks, events) = run(&mut sim, ship, 40_000);
    let end = sim.unit(ship).unwrap().pos;
    assert_eq!(abandoned(&events), 0, "ended as stuck at {end:?} after {ticks} ticks");
    assert!(gap(end, goal) < 250.0, "ended at {end:?} after {ticks} ticks");
    assert!(ticks > 2 * (REPLAN + GIVE_UP), "the detour should outlast both windows ({ticks} ticks)");
}

/// A formation on a long detour keeps its order: the leader is watched along its route, the
/// followers on their slots.
#[test]
fn a_formation_on_a_long_detour_is_never_ended() {
    let wall: Vec<Region> = (-12..=12).map(|i| field(i * 400, 500, 400)).collect();
    let mut sim = sim_with(wall, content(100, 40));
    let ships = [put(&mut sim, v(0, 0)), put(&mut sim, v(250, -100)), put(&mut sim, v(-250, -100))];
    let goal = v(0, 1700);
    go(&mut sim, &ships, goal, Some(MoveMode::Formation));
    let mut events = Vec::new();
    let mut ticks = 0;
    while ships.iter().any(|s| sim.unit(*s).unwrap().target.is_some()) && ticks < 40_000 {
        events.extend(sim.step(&[]).events);
        ticks += 1;
    }
    assert_eq!(abandoned(&events), 0, "a member was ended as stuck after {ticks} ticks");
    assert!(ticks > REPLAN + GIVE_UP, "the detour should outlast both windows ({ticks} ticks)");
    for s in ships {
        let p = sim.unit(s).unwrap().pos;
        assert!(p.z > Fixed::from_int(1000), "{s:?} ended at {p:?} after {ticks} ticks");
    }
}

#[test]
fn the_keep_out_stays_off_the_craft_and_the_goal() {
    let (pos, body, cell) = (v(0, 0), Fixed::from_int(75), Fixed::from_int(50));
    let (c, r) = super::keep_out(pos, v(0, 1000), v(0, 5000), body, cell).unwrap();
    assert!(super::flat_dist_xz(pos, c) > r + cell, "the craft's own cell stays open");
    assert!(c.z > Fixed::ZERO && c.x == Fixed::ZERO, "ahead, on the way to the aim: {c:?}");
    assert_eq!(super::keep_out(pos, v(0, 1000), v(0, 600), body, cell), None, "the goal is never covered");
    assert_eq!(super::keep_out(pos, pos, pos, body, cell), None, "no heading, no keep-out");
}
