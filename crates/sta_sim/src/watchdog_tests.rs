//! The stuck-order watch's windows, replan and exemptions.

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::{GIVE_UP, JUMPS, REPLAN};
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

/// The fake content, its cruiser of radius 100.
fn fake_content(extra: Vec<sta_content::UnitDef>) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units().cloned().chain(extra) {
        let mut u = u;
        if u.odf == "fx_cruiser" {
            u.radius = Fixed::from_int(100);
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
    wall_of(db, half, 800)
}

/// The same with a field every `step`: at 800 they touch, below that they overlap and no craft slips between two.
fn wall_of(db: Arc<ContentDb>, half: i32, step: i32) -> Sim {
    let mut regions: Vec<Region> = (-half / step..=half / step).filter(|i| *i != 0).map(|i| field(i * step, 500, 400)).collect();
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

/// A formation of three wide craft whose leader arrives while a field of radius `r` that neither
/// planner nor steering sees lies on one follower's slot. The formation is too wide to dissolve
/// at its goal (ADR 0011 G10). With `nudged`, the leader is pushed to and fro once it has arrived,
/// and every slot with it. Runs until well after both windows; the follower, the sim and the
/// events of the run.
fn follower_with_a_plugged_slot(r: i32, nudged: bool) -> (EntityId, Sim, Vec<SimEvent>) {
    let goal = v(0, 6000);
    let start = |regions: Vec<Region>, belts: Option<Vec3>| {
        let mut sim = sim_with(regions, content(500, 120));
        if let Some(at) = belts {
            sim.belts = crate::belts::Belts::of_map(
                &[BeltPath::new(vec![v(0, 0), v(0, 1)], Fixed::from_bits(1))],
                &[AsteroidBelt { region: 0, path: 0, offset: at, t: Fixed::ZERO }],
                &sim.regions,
            );
        }
        let ships = [put(&mut sim, v(0, 0)), put(&mut sim, v(1000, 0)), put(&mut sim, v(0, -1000))];
        go(&mut sim, &ships, goal, Some(MoveMode::Formation));
        (sim, ships)
    };
    let (sim, ships) = start(Vec::new(), None);
    let group = sim.groups.of_entity(ships[0]).expect("a group");
    let leader = group.leader;
    let follower = ships.into_iter().find(|s| *s != leader).unwrap();
    let slot = group.member(follower).unwrap().offset;
    let at = Vec3 { x: goal.x + slot.x, y: Fixed::ZERO, z: goal.z + slot.z };
    assert!(gap(at, goal) > 700.0, "the slot must lie outside the dissolve distance: {slot:?}");
    let plug = Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(r) } };
    let (mut sim, _) = start(vec![plug], Some(at));
    let mut events = Vec::new();
    for i in 0..6 * (REPLAN + GIVE_UP) {
        events.extend(sim.step(&[]).events);
        if nudged {
            let u = sim.units.get_mut(leader).unwrap();
            if u.target.is_none() {
                u.pos.x = u.pos.x + Fixed::from_int(if i % 2 == 0 { 2 } else { -2 });
            }
        }
    }
    (follower, sim, events)
}

/// A follower that cannot get to its slot once the leader has arrived leaves the formation and
/// its order ends, reported, like any other craft's. (Nobody watched it before: it kept its order
/// for good.)
#[test]
fn a_follower_stuck_short_of_its_slot_leaves_the_formation_and_its_order_ends() {
    let (follower, sim, events) = follower_with_a_plugged_slot(50, false);
    assert!(sim.unit(follower).unwrap().target.is_none(), "still on its order at {:?}", sim.unit(follower).unwrap().pos);
    assert!(sim.groups.of_entity(follower).is_none(), "still in the formation");
    let ended = events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { id } if *id == follower)).count();
    assert_eq!(ended, 1, "ended and reported once");
    assert!(events.iter().any(|e| matches!(e, SimEvent::OrderBlocked { id } if *id == follower)));
    assert_eq!(abandoned(&events), 1, "the others arrive");
}

/// The same for a follower so far from its slot that it flies its own way back (ADR 0011 G6): its
/// order ends once. (It was given the same point again every time the watch ended it.)
#[test]
fn a_follower_stuck_on_its_own_way_back_to_the_slot_ends_once() {
    let (follower, sim, events) = follower_with_a_plugged_slot(300, false);
    assert!(sim.unit(follower).unwrap().target.is_none(), "still on its order at {:?}", sim.unit(follower).unwrap().pos);
    assert!(sim.groups.of_entity(follower).is_none(), "still in the formation");
    let ended = events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { id } if *id == follower)).count();
    assert_eq!(ended, 1, "ended and reported once");
}

/// The clock runs on while the idle leader is nudged and the slots shift with it: a follower that
/// pushes its leader does not keep its own order alive. (Each shift restarted the row.)
#[test]
fn a_nudged_leader_does_not_keep_a_stuck_followers_order_alive() {
    for r in [50, 300] {
        let (follower, sim, events) = follower_with_a_plugged_slot(r, true);
        assert!(sim.unit(follower).unwrap().target.is_none(), "still on its order at {:?} (field {r})", sim.unit(follower).unwrap().pos);
        let ended = events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { id } if *id == follower)).count();
        assert_eq!(ended, 1, "ended and reported once (field {r})");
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

/// A ring of overlapping fields round the goal with one gap, facing the ship, plugged by a field
/// the planner does not see (its belt can carry it away).
fn ringed_goal(db: Arc<ContentDb>) -> (Sim, u32) {
    // 16 fields of radius 400 on a circle of 2000 round the origin (780 apart) overlap; the
    // one at the bottom (towards the ship) is the plug.
    let ring = [(765, -1848), (1414, -1414), (1848, -765), (2000, 0), (1848, 765), (1414, 1414), (765, 1848), (0, 2000)];
    let mirrored = ring[..7].iter().map(|&(x, z)| (-x, z));
    let mut regions: Vec<Region> = ring.iter().copied().chain(mirrored).map(|(x, z)| field(x, z, 400)).collect();
    regions.push(field(0, -2000, 400));
    let plug = (regions.len() - 1) as u32;
    let mut sim = sim_with(regions, db);
    sim.belts = crate::belts::Belts::of_map(
        &[BeltPath::new(vec![v(0, 0), v(0, 1)], Fixed::from_bits(1))],
        &[AsteroidBelt { region: plug, path: 0, offset: v(0, -2000), t: Fixed::ZERO }],
        &sim.regions,
    );
    (sim, plug)
}

/// A ship stalled in the only gap of a wall round its goal keeps the gap: the replan's keep-out
/// would cut the goal off, so it is dropped, and the ship flies in once the gap clears.
#[test]
fn a_keep_out_that_would_close_the_only_gap_is_dropped() {
    let (mut sim, _) = ringed_goal(content(100, 120));
    let ship = put(&mut sim, v(0, -4000));
    let goal = v(0, 0);
    go(&mut sim, &[ship], goal, None);
    let mut events = Vec::new();
    let row = |sim: &Sim| sim.watchdog.to_rec().into_iter().find(|(id, _)| *id == ship).map(|(_, r)| r).expect("still on its order");
    // Stalled at the plug until the replan, and a moment on.
    for _ in 0..2 * REPLAN {
        events.extend(sim.step(&[]).events);
        if row(&sim).replanned != 0 {
            break;
        }
    }
    for _ in 0..crate::TICK_HZ {
        events.extend(sim.step(&[]).events);
    }
    let row = row(&sim);
    assert!(row.replanned != 0, "no replan: {row:?}");
    assert_eq!(row.keep_out_radius, Fixed::ZERO, "the keep-out closing the only gap stayed");
    // The gap clears: the plug's belt carries it far away.
    sim.belts.rows[0].offset = v(100_000, 100_000);
    let (ticks, more) = run(&mut sim, ship, 6000);
    events.extend(more);
    let end = sim.unit(ship).unwrap().pos;
    assert_eq!(abandoned(&events), 0, "ended at {end:?} after {ticks} more ticks");
    assert!(gap(end, goal) < 200.0, "ended at {end:?} after {ticks} more ticks");
}

/// The wait for a moving field (`avoid::moving`) excuses the ship on every tick it waits.
#[test]
fn the_moving_field_wait_excuses_the_ship() {
    // A field moving +X at 120 a second just in front and almost off the course: the ship
    // waits for it rather than going round behind.
    let mut map = MapDef::empty();
    let points = (0..41).map(|i| v(-8000 + i * 400, -1309)).collect();
    map.belt_paths.push(BeltPath::new(points, Fixed::from_int(120) / Fixed::from_int(400)));
    map.belts.push(AsteroidBelt { region: 0, path: 0, offset: Vec3::ZERO, t: Fixed::from_int(-75 + 8000) / Fixed::from_int(400) });
    map.regions.push(field(-75, -1309, 100));
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: fake_content(Vec::new()), players: vec![seat], options: GameOptions::default() });
    let ship = put(&mut sim, v(0, -1500));
    go(&mut sim, &[ship], v(0, 1000), None);
    let mut excused = 0;
    for _ in 0..30 {
        sim.step(&[]);
        let row = sim.watchdog.to_rec().into_iter().find(|(id, _)| *id == ship).map(|(_, r)| r);
        if row.is_some_and(|r| sim.clock.saturating_sub(r.since) <= 1) && gap(sim.unit(ship).unwrap().pos, v(0, -1500)) < 20.0 {
            excused += 1;
        }
    }
    assert!(excused >= 20, "excused on {excused} of 30 waiting ticks");
}

/// A speed cap that holds a ship still (a nebula whose speed fraction leaves only the held
/// speed) excuses it: the ship keeps its order far past both windows.
#[test]
fn a_ship_a_nebula_holds_still_is_never_ended() {
    let text = "classLabel = \"nebula_obj\"\nunitName = \"fx_stop\"\ncraft_max_speed_fraction = 0.00001\n".to_owned();
    let stems = ["fx_stop".to_owned()];
    let (neb_db, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &stems, &mut |_, version| (version == 0).then(|| text.clone())).unwrap();
    let stop = neb_db.units().next().unwrap().clone();
    let db = fake_content(vec![stop]);
    let nebula = Region { kind: RegionKind::Nebula, odf: "fx_stop".into(), shape: RegionShape::Sphere { centre: v(0, 0), radius: Fixed::from_int(3000) } };
    let mut sim = sim_with(vec![nebula], db);
    sim.mission_switches.path_planning = Some(false);
    let ship = put(&mut sim, v(0, 0));
    go(&mut sim, &[ship], v(0, 6000), None);
    let mut events = Vec::new();
    for _ in 0..3 * (REPLAN + GIVE_UP) {
        events.extend(sim.step(&[]).events);
    }
    let p = sim.unit(ship).unwrap().pos;
    assert!(p.z < Fixed::from_int(100), "the nebula did not hold the ship: {p:?}");
    assert_eq!(abandoned(&events), 0);
    assert!(sim.unit(ship).unwrap().target.is_some());
}

/// The path debug overlay's give-up time is the one the watch ends a replanned order at: the
/// replan restarts the count, so a stall of [`GIVE_UP`] after it ends the order.
#[test]
fn the_path_debug_give_up_time_is_when_a_replanned_order_ends() {
    let mut sim = plugged_wall(content(100, 120), 2400);
    sim.mission_switches.path_planning = Some(false);
    let ship = put(&mut sim, v(0, 0));
    go(&mut sim, &[ship], v(0, 1500), None);
    for _ in 0..crate::TICK_HZ {
        sim.step(&[]);
    }
    // As a replan without a keep-out leaves the row.
    let tick = sim.clock;
    sim.watchdog.replan(ship, tick, None);
    let mut last = None;
    for _ in 0..4 * (REPLAN + GIVE_UP) {
        if sim.unit(ship).and_then(|u| u.target).is_none() {
            break;
        }
        last = sim.path_debug(&[ship], false).units[0].watch;
        sim.step(&[]);
    }
    assert!(sim.unit(ship).unwrap().target.is_none(), "the order never ended");
    let w = last.expect("watched until it ended");
    assert!(w.replanned);
    let tick = Fixed::ONE / Fixed::from_int(crate::TICK_HZ as i32);
    let left = w.give_up_after - w.stalled;
    assert!(left.abs() <= tick, "ended {left:?} s before the give-up time shown ({w:?})");
}

/// A ship (guns to 400, sensors to 1200) whose attack has lost its target, with another enemy at `(0, z)`.
fn chaser(sim: &mut Sim, z: i32) -> (EntityId, EntityId) {
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let ship = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
    let target = db.key("st_target").unwrap();
    let first = sim.spawn_def(target, PlayerId(2), v(200, 0), ahead).unwrap();
    let second = sim.spawn_def(target, PlayerId(2), v(0, z), ahead).unwrap();
    for id in [first, second] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    sim.edit_alert(ship, crate::command::AlertState::Red);
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: first }) }]);
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Remove(first)) }]);
    sim.step(&[]);
    assert!(sim.attacks_without_a_target(ship) && sim.weapons.attack_of(ship) == Some(second), "goes over to the next");
    (ship, second)
}

/// Runs until `ship` attacks no more or `limit` ticks pass, putting the enemy where `at` says each tick.
fn chase(sim: &mut Sim, ship: EntityId, enemy: EntityId, limit: u64, at: impl Fn(u64, Vec3) -> Vec3) -> (u64, Vec<SimEvent>) {
    let mut events = Vec::new();
    let mut ticks = 0;
    while sim.weapons.attack_of(ship).is_some() && ticks < limit {
        let pos = sim.unit(ship).unwrap().pos;
        sim.units.get_mut(enemy).unwrap().pos = at(ticks, pos);
        events.extend(sim.step(&[]).events);
        ticks += 1;
    }
    (ticks, events)
}

const ARMADA_TWO: [sta_content::Profile; 4] =
    [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4];

/// An attack without a target ends when its enemy cannot be reached, whether that one stands or shuffles about.
#[test]
fn an_attack_without_a_target_ends_at_an_enemy_out_of_reach() {
    for profile in ARMADA_TWO {
        for shuffles in [false, true] {
            let mut sim = wall_of(Arc::new(crate::movement::approach_tests::db(profile, Some(1100))), 2400, 400);
            sim.mission_switches.path_planning = Some(false);
            let (ship, enemy) = chaser(&mut sim, 1000);
            let place = |tick: u64, _| v(if shuffles && tick.is_multiple_of(2) { 5 } else { 0 }, 1000);
            let (ticks, events) = chase(&mut sim, ship, enemy, 4 * (REPLAN + GIVE_UP), place);
            let pos = sim.unit(ship).unwrap().pos;
            let what = format!("{profile:?}, shuffles {shuffles}, {ticks} ticks, at {pos:?}");
            assert!(pos.z < Fixed::from_int(500), "{what}: still before the wall");
            assert!(ticks + 5 >= REPLAN + GIVE_UP && ticks < 2 * (REPLAN + GIVE_UP), "{what}");
            assert!(sim.scripted.job(ship).is_none() && sim.unit(ship).unwrap().target.is_none(), "{what}: ended");
            assert_eq!(abandoned(&events), 1, "{what}");
        }
    }
}

/// So does the chase of an enemy as fast as the ship; one it gains on goes on.
#[test]
fn an_attack_without_a_target_ends_when_it_gains_nothing_on_its_enemy() {
    for profile in ARMADA_TWO {
        let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(profile, Some(1100)));
        let (ship, enemy) = chaser(&mut sim, 900);
        let away = |ship: Vec3, by: i32| Vec3 { z: ship.z + Fixed::from_int(by), ..ship };
        for _ in 0..REPLAN {
            let pos = sim.unit(ship).unwrap().pos;
            sim.units.get_mut(enemy).unwrap().pos = away(pos, 900);
            sim.step(&[]);
        }
        // Saved in the middle of it, both go on alike.
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        let (ticks, _) = chase(&mut sim, ship, enemy, 4 * (REPLAN + GIVE_UP), |_, ship| away(ship, 900));
        assert!(ticks + 5 >= GIVE_UP && ticks <= GIVE_UP + crate::TICK_HZ as u64, "{profile:?}: {ticks}");
        assert!(sim.scripted.job(ship).is_none(), "{profile:?}");
        let (again, _) = chase(&mut back, ship, enemy, 4 * (REPLAN + GIVE_UP), |_, ship| away(ship, 900));
        assert_eq!(again, ticks, "{profile:?}: restored");

        // Eight units nearer every second: slow, but it gets there.
        let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(profile, Some(1100)));
        let (ship, enemy) = chaser(&mut sim, 900);
        let limit = REPLAN + GIVE_UP + 10 * crate::TICK_HZ as u64;
        let (ticks, _) = chase(&mut sim, ship, enemy, limit, |tick, ship| away(ship, 900 - (tick * 8 / crate::TICK_HZ as u64).min(600) as i32));
        assert_eq!(ticks, limit, "{profile:?}: goes on");
    }
}

/// An enemy that gets away once, as by slipping behind something, does not hold the craft to the
/// way left before: it goes on while it makes headway from there, and arrives.
#[test]
fn an_attack_without_a_target_goes_on_after_the_way_left_jumps_up() {
    let hz = crate::TICK_HZ as u64;
    for profile in ARMADA_TWO {
        let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(profile, Some(1100)));
        // The enemy flees along +z for as long as the ship follows. At the map's edge it would be held
        // there, the ship would catch up and the attack would rightly not end; so this map is wide.
        sim.bounds = Some((v(-90_000, -90_000), v(90_000, 90_000)));
        let (ship, enemy) = chaser(&mut sim, 600);
        // Five seconds at 600, then 1050 and from there eight units nearer every second: over a
        // minute until it beats the 600.
        let at = |tick: u64, ship: Vec3| {
            let far = if tick < 5 * hz { 600 } else { 1050 - ((tick - 5 * hz) * 8 / hz).min(850) as i32 };
            Vec3 { z: ship.z + Fixed::from_int(far), ..ship }
        };
        let limit = 5 * hz + 110 * hz;
        let (ticks, events) = chase(&mut sim, ship, enemy, limit, at);
        assert_eq!(ticks, limit, "{profile:?}: goes on");
        assert_eq!(abandoned(&events), 0, "{profile:?}");
        assert!(sim.attacks_without_a_target(ship) && sim.watchdog.closing_rec().is_empty(), "{profile:?}: in reach");
    }
}

/// One that keeps getting away ends the attack all the same, also over a snapshot.
#[test]
fn an_attack_without_a_target_ends_at_an_enemy_that_keeps_getting_away() {
    let hz = crate::TICK_HZ as u64;
    for profile in ARMADA_TWO {
        let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(profile, Some(1100)));
        // The enemy flees along +z for as long as the ship follows. At the map's edge it would be held
        // there, the ship would catch up and the attack would rightly not end; so this map is wide.
        sim.bounds = Some((v(-90_000, -90_000), v(90_000, 90_000)));
        let (ship, enemy) = chaser(&mut sim, 600);
        // Between 600 and 1000 every 20 seconds.
        let at = |tick: u64, ship: Vec3| {
            let far = if (tick / (20 * hz)).is_multiple_of(2) { 600 } else { 1000 };
            Vec3 { z: ship.z + Fixed::from_int(far), ..ship }
        };
        let limit = 30 * (REPLAN + GIVE_UP);
        let part = 30 * hz;
        assert_eq!(chase(&mut sim, ship, enemy, part, at).0, part, "{profile:?}: not yet over");
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        let later = |tick: u64, ship: Vec3| at(tick + part, ship);
        let (ticks, _) = chase(&mut sim, ship, enemy, limit, later);
        assert!(ticks + part <= (u64::from(JUMPS) + 1) * (REPLAN + GIVE_UP), "{profile:?}: {ticks}");
        assert!(sim.scripted.job(ship).is_none(), "{profile:?}: over");
        assert_eq!(chase(&mut back, ship, enemy, limit, later).0, ticks, "{profile:?}: restored");
    }
}

/// A computer's ship at red picks its enemies itself: it leaves out the one it could not get at,
/// also after a snapshot, until its guns reach it.
#[test]
fn a_computers_ship_does_not_take_up_again_the_enemy_it_gave_up() {
    for profile in ARMADA_TWO {
        let mut sim = wall_of(Arc::new(crate::movement::approach_tests::db(profile, Some(1100))), 2400, 400);
        sim.mission_switches.path_planning = Some(false);
        sim.idle_seats.retain(|seat| *seat != PlayerId(1));
        sim.ai_seats = vec![PlayerId(1)];
        let (ship, enemy) = chaser(&mut sim, 1000);
        let (ticks, _) = chase(&mut sim, ship, enemy, 4 * (REPLAN + GIVE_UP), |_, _| v(0, 1000));
        assert!(ticks < 2 * (REPLAN + GIVE_UP), "{profile:?}: {ticks}");
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert!(back.a2_computer_seat(PlayerId(1)));
        let mut ordered = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert!(ordered.watchdog.given_up(ship, enemy), "{profile:?}: kept in the snapshot");
        ordered.clear_scripted(PlayerId(1), &[ship]);
        assert!(!ordered.watchdog.given_up(ship, enemy), "{profile:?}: another order lifts it");
        let script = |edit| [Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(edit) }];
        for edit in [Edit::Kill(enemy), Edit::Team(enemy, PlayerId(1))] {
            let mut gone = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            gone.step(&script(edit.clone()));
            gone.step(&[]);
            assert!(!gone.watchdog.any_given_up(), "{profile:?}: no row is left behind {edit:?}");
        }
        for sim in [&mut sim, &mut back] {
            for _ in 0..10 * crate::TICK_HZ {
                sim.step(&[]);
                assert_eq!(sim.weapons.attack_of(ship), None, "{profile:?}: stays off it");
            }
            let pos = sim.unit(ship).unwrap().pos;
            sim.units.get_mut(enemy).unwrap().pos = Vec3 { z: pos.z - Fixed::from_int(200), ..pos };
            for _ in 0..crate::TICK_HZ {
                sim.step(&[]);
            }
            assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{profile:?}: takes it up in reach");
        }
    }
}
