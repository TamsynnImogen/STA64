//! The stuck-order watch's windows, replan and exemptions.

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::{GIVE_UP, JUMPS, KeepOut, Look, Looked, REPLAN, REPLANS, Row, UNSET, Watchdog};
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
    plugged_walls(db, half, &[500])
}

/// [`plugged_wall`] at each of the given z.
fn plugged_walls(db: Arc<ContentDb>, half: i32, walls: &[i32]) -> Sim {
    walls_of(db, half, 800, walls)
}

/// The same with a field every `step`: at 800 they touch, below that they overlap and no craft slips between two.
fn walls_of(db: Arc<ContentDb>, half: i32, step: i32, walls: &[i32]) -> Sim {
    let mut regions: Vec<Region> = walls.iter().flat_map(|&z| (-half / step..=half / step).filter(|i| *i != 0).map(move |i| field(i * step, z, 400))).collect();
    let first = regions.len();
    regions.extend(walls.iter().map(|&z| field(0, z, 400)));
    let mut sim = sim_with(regions, db);
    let plugs: Vec<AsteroidBelt> = walls.iter().enumerate().map(|(i, &z)| AsteroidBelt { region: (first + i) as u32, path: 0, offset: v(0, z), t: Fixed::ZERO }).collect();
    sim.belts = crate::belts::Belts::of_map(&[BeltPath::new(vec![v(0, 0), v(0, 1)], Fixed::from_bits(1))], &plugs, &sim.regions);
    assert!((first..first + walls.len()).all(|i| sim.belts.moving(i)));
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

/// How often the player was told that an order ended short of its goal.
fn fell_short(events: &[SimEvent]) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::OrderFellShort { .. })).count()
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

/// A craft pinned at a second place after it got past the first replans there too, and arrives.
/// (Its order ended at the second place: one replan per order.)
#[test]
fn a_craft_pinned_a_second_time_replans_again_and_arrives() {
    let mut sim = plugged_walls(content(100, 120), 2400, &[500, 4500]);
    let ship = put(&mut sim, v(0, 0));
    let goal = v(0, 6500);
    go(&mut sim, &[ship], goal, None);
    let mut events = Vec::new();
    let mut replans = 0;
    for _ in 0..20_000 {
        events.extend(sim.step(&[]).events);
        let Some(row) = sim.watchdog.row(ship) else { break };
        replans = replans.max(row.replans);
    }
    let end = sim.unit(ship).unwrap().pos;
    assert_eq!(abandoned(&events), 0, "ended as stuck at {end:?} after {replans} replans");
    assert!(gap(end, goal) < 200.0, "ended at {end:?} after {replans} replans");
    assert_eq!(replans, 2, "the scene should pin the craft twice");
}

/// A craft with a goal at the edge of the map replans round what pins it. (The centre of the
/// goal's cell is off the map there, so the goal counted as cut off by the keep-out, which was
/// dropped, and the craft stayed where it was until its order ended.)
#[test]
fn a_pinned_craft_with_a_goal_at_the_edge_of_the_map_gets_past() {
    let mut sim = plugged_wall(content(100, 120), 2400);
    let ship = put(&mut sim, v(0, 0));
    go(&mut sim, &[ship], v(0, 10_000), None);
    let goal = sim.unit(ship).unwrap().target.unwrap();
    let (ticks, events) = run(&mut sim, ship, 20_000);
    let end = sim.unit(ship).unwrap().pos;
    assert_eq!(abandoned(&events), 0, "ended as stuck at {end:?} after {ticks} ticks");
    assert!(gap(end, goal) < 200.0, "ended at {end:?}, goal {goal:?}");
}

/// Two craft at a blocked place on their way to `target`, the first with a keep-out planned from
/// `at`; and the keep-out the second would take at a position of its own.
fn two_held_up(at: Vec3, target: Vec3) -> (Watchdog, [EntityId; 2], (Vec3, Fixed)) {
    let mut w = Watchdog::default();
    let ids = [EntityId(1), EntityId(2)];
    for id in ids {
        w.rows.insert(id, Row { target, best: UNSET, since: 1, reported: false, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: 1, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Look::default() });
    }
    let first = own_keep_out(at, target);
    let taken = w.shared_keep_out(ids[0], at, target, first, CELL);
    assert_eq!(taken, KeepOut { centre: first.0, radius: first.1, own: first.0 }, "nobody else is there");
    w.replan(ids[0], 700, Some(taken));
    (w, ids, first)
}

const CELL: Fixed = Fixed::from_int(50);

fn own_keep_out(pos: Vec3, target: Vec3) -> (Vec3, Fixed) {
    super::keep_out(pos, target, target, Fixed::from_int(75), CELL).unwrap()
}

/// Craft held up at one place plan round one keep-out, if it lies within a quarter of its radius
/// of the craft's own and does not cover the craft.
#[test]
fn craft_at_the_same_place_share_a_keep_out() {
    let target = v(0, 5000);
    let (w, [_, second], first) = two_held_up(v(0, 0), target);
    let taken = |pos: Vec3| w.shared_keep_out(second, pos, target, own_keep_out(pos, target), CELL).centre;
    let quarter = (first.1 / Fixed::from_int(4)).to_f32() as i32;
    assert_eq!(taken(v(quarter - 5, 0)), first.0, "beside the first");
    for (pos, why) in [(v(quarter + 20, 0), "too far off to cover the same place"), (v(2000, 0), "at another place"), (v(0, quarter - 5), "the first one is nearer than its own place allows")] {
        assert_eq!(taken(pos), own_keep_out(pos, target).0, "{why}");
    }
}

/// A shared keep-out that closes the only way gives way to the craft's own, and only that one to
/// none.
#[test]
fn a_dropped_shared_keep_out_falls_back_to_the_crafts_own() {
    let target = v(0, 5000);
    let (mut w, [_, second], first) = two_held_up(v(0, 0), target);
    let own = own_keep_out(v(60, 0), target);
    let taken = w.shared_keep_out(second, v(60, 0), target, own, CELL);
    w.replan(second, 701, Some(taken));
    assert_eq!(w.keep_out(second), Some(first));
    w.drop_keep_out(second);
    assert_eq!(w.keep_out(second), Some(own));
    w.drop_keep_out(second);
    assert_eq!(w.keep_out(second), None);
}

/// A craft held up again at the same place does not plan round the keep-out it already had, which
/// others there may still have.
#[test]
fn a_second_replan_does_not_take_the_same_shared_keep_out_again() {
    let target = v(0, 5000);
    let (mut w, [_, second], first) = two_held_up(v(0, 0), target);
    let own = own_keep_out(v(60, 0), target);
    let taken = w.shared_keep_out(second, v(60, 0), target, own, CELL);
    assert_eq!(taken.centre, first.0);
    w.replan(second, 701, Some(taken));
    assert_eq!(w.shared_keep_out(second, v(60, 0), target, own, CELL).centre, own.0);
}

/// The replans of one order are bounded: the first stall gives one, a second one only after
/// headway since, and a third stall none, so the order's end comes.
#[test]
fn an_order_replans_twice_at_most_and_only_after_headway() {
    let mut w = Watchdog::default();
    let id = EntityId(1);
    let target = v(0, 9000);
    w.rows.insert(id, Row { target, best: UNSET, since: 1, reported: false, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: 1, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Look::default() });
    let mut tick = 1;
    // Whether the craft, `way` units from its goal and standing there, gets a replan within `ticks`.
    let mut stall = |w: &mut Watchdog, way: i32, ticks: u64| {
        for _ in 0..ticks {
            tick += 1;
            if w.progress(id, target, i64::from(way), Fixed::from_int(100), tick) {
                w.replan(id, tick, None);
                return true;
            }
        }
        false
    };
    assert!(stall(&mut w, 8000, REPLAN + 1), "pinned at a first place");
    assert!(!stall(&mut w, 8000, 3 * REPLAN), "no headway since: no second replan");
    // A wait that is excused is no headway either.
    let since = w.row(id).unwrap().since;
    w.excuse(id, since + 1);
    assert!(!stall(&mut w, 8000, 3 * REPLAN), "only excused since: no second replan");
    assert!(stall(&mut w, 5000, REPLAN + 1), "pinned at a second place");
    assert!(!stall(&mut w, 2000, 3 * REPLAN), "pinned at a third place: no more");
    assert_eq!(w.row(id).unwrap().replans, REPLANS);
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
    assert_eq!(fell_short(&events), 1, "the player is told once");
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

/// A formation flies on its leader's order: when the watch ends that one, it says so for every member.
#[test]
fn the_end_of_a_formation_leaders_order_is_reported_for_every_member() {
    for (mode, reported) in [(MoveMode::Formation, 3), (MoveMode::Group, 1)] {
        let mut sim = sim_with(Vec::new(), content(100, 40));
        let ships = [put(&mut sim, v(0, 0)), put(&mut sim, v(250, -100)), put(&mut sim, v(-250, -100))];
        go(&mut sim, &ships, v(0, 6000), Some(mode));
        let leader = sim.groups.of_entity(ships[0]).expect("a group").leader;
        sim.events.clear();
        sim.end_order(leader, false);
        let mut ended: Vec<EntityId> = sim.events.iter().filter_map(|e| match e { SimEvent::OrderAbandoned { id } => Some(*id), _ => None }).collect();
        ended.sort_unstable();
        assert_eq!(ended.len(), reported, "{mode:?}: {ended:?}");
        assert!(ended.contains(&leader));
        assert_eq!(sim.events.iter().filter(|e| matches!(e, SimEvent::OrderBlocked { .. })).count(), 1, "{mode:?}: one report for the player");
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

/// A ship on its way to a clear place ringed by harmful nebulae: crossing the ring costs billions of units.
fn to_a_place_ringed_by_harmful_nebulae() -> (Sim, EntityId) {
    let text = "classLabel = \"nebula_obj\"\nunitName = \"fx_burn\"\ndamageValue = 0.0001\n".to_owned();
    let stems = ["fx_burn".to_owned()];
    let (neb_db, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &stems, &mut |_, version| (version == 0).then(|| text.clone())).unwrap();
    let nebula = |x, z| Region { kind: RegionKind::Nebula, odf: "fx_burn".into(), shape: RegionShape::Sphere { centre: v(x, z), radius: Fixed::from_int(1500) } };
    let ring = [(3000, 0), (2100, 2100), (0, 3000), (-2100, 2100), (-3000, 0), (-2100, -2100), (0, -3000), (2100, -2100)].map(|(x, z)| nebula(x, z));
    let mut sim = sim_with(ring.to_vec(), fake_content(vec![neb_db.units().next().unwrap().clone()]));
    let ship = put(&mut sim, v(0, -14_000));
    go(&mut sim, &[ship], v(0, 0), None);
    (sim, ship)
}

/// Counted in [`Fixed`], such a way read as the end of the range until the ship had nearly arrived: no
/// progress, so it replanned and its order ended on the way.
#[test]
fn a_long_way_through_a_harmful_nebula_is_progress() {
    let (mut sim, ship) = to_a_place_ringed_by_harmful_nebulae();
    let mut far = 0;
    for _ in 0..2 * REPLAN {
        sim.step(&[]);
        let row = sim.watchdog.row(ship).expect("under way");
        far = far.max(if row.best == UNSET { 0 } else { row.best });
        assert_eq!(row.replans, 0, "tick {}: at {:?}", sim.clock, sim.unit(ship).unwrap().pos);
    }
    assert!(far > 1 << 31, "the way costs only {far}, which a Fixed holds");
}

/// One that does not get on before such a way is noticed all the same.
#[test]
fn a_ship_held_up_before_a_harmful_nebula_replans_and_then_ends() {
    let (mut sim, ship) = to_a_place_ringed_by_harmful_nebulae();
    let mut events = Vec::new();
    let mut replans = 0;
    for _ in 0..REPLAN + GIVE_UP + 10 {
        events.extend(sim.step(&[]).events);
        replans = replans.max(sim.watchdog.row(ship).map_or(0, |r| r.replans));
        sim.unit_mut(ship).unwrap().pos = v(0, -14_000);
    }
    assert_eq!((replans, abandoned(&events)), (1, 1));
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
            let mut sim = walls_of(Arc::new(crate::movement::approach_tests::db(profile, Some(1100))), 2400, 400, &[500]);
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

/// An attacker that cannot close the last of its way, but whose guns reach the target from where it stands, keeps its
/// order; held out of reach, the order ends. (The guns reach 400 between the edges, the ship wants to get within 350.)
#[test]
fn an_attacker_held_within_its_reach_is_not_stuck() {
    for profile in ARMADA_TWO {
        for (between_edges, ends) in [(375, false), (425, true)] {
            let mut sim = crate::movement::approach_tests::sim(crate::movement::approach_tests::db(profile, Some(1100)));
            let db = Arc::clone(sim.content.as_ref().unwrap());
            let ahead = (Fixed::ZERO, Fixed::ONE);
            let (held, place) = (v(0, 0), v(0, 12 + 12 + between_edges));
            let ship = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), held, ahead).unwrap();
            let enemy = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), place, ahead).unwrap();
            sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: enemy }) }]);
            let mut events = Vec::new();
            for _ in 0..2 * (REPLAN + GIVE_UP) {
                // Its neighbours give it no room.
                sim.units.get_mut(ship).unwrap().pos = held;
                sim.units.get_mut(enemy).unwrap().pos = place;
                events.extend(sim.step(&[]).events);
            }
            let what = format!("{profile:?}, {between_edges} between the edges");
            assert_eq!(abandoned(&events) > 0, ends, "{what}");
            assert_eq!(events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == ship)), !ends, "{what}");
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

/// An ordered attack that cannot get at its target goes on, also when a way point of it times out, and the player hears
/// nothing of that. (At the wall its way point moves with the ship and starts the watch over, so one is set here.)
#[test]
fn an_ordered_attack_whose_way_point_times_out_goes_on_without_a_word() {
    for profile in ARMADA_TWO {
        let db = Arc::new(crate::movement::approach_tests::db(profile, Some(1100)));
        let mut sim = walls_of(Arc::clone(&db), 2400, 400, &[500]);
        sim.mission_switches.path_planning = Some(false);
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let ship = sim.spawn_def(db.key("st_destroy").unwrap(), PlayerId(1), v(0, 0), ahead).unwrap();
        let enemy = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v(0, 1000), ahead).unwrap();
        let u = sim.units.get_mut(enemy).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: enemy }) }]);
        let limit = 5 * (REPLAN + GIVE_UP) / 2;
        let (ticks, events) = chase(&mut sim, ship, enemy, limit, |_, _| v(0, 1000));
        assert_eq!(ticks, limit, "{profile:?}: the attack stands");
        assert_eq!(fell_short(&events), 0, "{profile:?}");
        let from = sim.unit(ship).unwrap().pos;
        let target = Vec3 { x: from.x + Fixed::from_int(900), ..from };
        sim.units.get_mut(ship).unwrap().target = Some(target);
        let row = Row { target, best: 0, since: 0, reported: false, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: 0, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Look::default() };
        sim.watchdog.rows.insert(ship, row);
        let events = sim.step(&[]).events;
        assert_eq!(abandoned(&events), 1, "{profile:?}: its way point timed out");
        assert_eq!(sim.weapons.attack_of(ship), Some(enemy), "{profile:?}: the attack stands");
        assert_eq!(fell_short(&events), 0, "{profile:?}");
    }
}

/// A goal that moves a little every tick, as a formation slot does, stays the order that was reported; one
/// farther off is another.
#[test]
fn an_order_whose_goal_creeps_is_reported_once() {
    let mut sim = sim_with(Vec::new(), content(100, 120));
    let ship = put(&mut sim, v(0, 0));
    go(&mut sim, &[ship], v(0, 9000), None);
    sim.step(&[]);
    assert!(sim.watchdog.report(ship), "the first time");
    for i in 1..=10 {
        sim.units.get_mut(ship).unwrap().target = Some(v(i * 5, 9000));
        sim.step(&[]);
        assert!(!sim.watchdog.report(ship), "again after {i} steps of the goal");
    }
    sim.units.get_mut(ship).unwrap().target = Some(v(2000, 9000));
    sim.step(&[]);
    assert!(sim.watchdog.report(ship), "another goal");
}

/// The player hears of an order that ends far from its goal, not of one that ends just short of it.
#[test]
fn an_order_that_ends_just_short_of_its_goal_is_no_news() {
    for (z, news) in [(9000, true), (290, false)] {
        let mut sim = sim_with(Vec::new(), content(100, 120));
        let ship = put(&mut sim, v(0, 0));
        go(&mut sim, &[ship], v(0, 9000), None);
        let from = sim.unit(ship).unwrap().pos;
        sim.units.get_mut(ship).unwrap().target = Some(Vec3 { z: from.z + Fixed::from_int(z), ..from });
        assert_eq!(sim.end_is_news(ship), news, "{z} units to go");
        sim.end_order(ship, false);
        assert!(sim.events.iter().any(|e| matches!(e, SimEvent::OrderFellShort { .. })) == news, "{z} units to go");
    }
}

/// An own pick that answers an attacker stays that when only the craft's way point timed out: it is no free pick,
/// which the marks of its side could move to another enemy.
#[test]
fn an_answer_to_an_attacker_stays_one_when_only_the_way_point_timed_out() {
    let mut sim = sim_with(Vec::new(), content(100, 120));
    let ship = put(&mut sim, v(0, 0));
    let enemy = EntityId(999);
    sim.watchdog.picked(ship, crate::watchdog::OwnPick { enemy, named: true });
    assert_eq!(sim.watchdog.free_picks().count(), 0);
    sim.end_order(ship, false);
    assert!(sim.watchdog.is_own_pick(ship, enemy), "the pick is kept");
    assert_eq!(sim.watchdog.own_picks_rec(), [(ship, crate::watchdog::OwnPick { enemy, named: true })], "and so is its answer");
    assert_eq!(sim.watchdog.free_picks().count(), 0);
}

/// A computer's ship at red picks its enemies itself: it leaves out the one it could not get at,
/// also after a snapshot, until its guns reach it.
#[test]
fn a_computers_ship_does_not_take_up_again_the_enemy_it_gave_up() {
    for profile in ARMADA_TWO {
        let mut sim = walls_of(Arc::new(crate::movement::approach_tests::db(profile, Some(1100))), 2400, 400, &[500]);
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
            assert!(gone.watchdog.given_up.is_empty(), "{profile:?}: no row is left behind {edit:?}");
        }
        // It takes the enemy up again out of reach when that one has come out of where it was, or hits it.
        let place = |sim: &Sim, dz: i32| { let pos = sim.unit(ship).unwrap().pos; Vec3 { z: pos.z + Fixed::from_int(dz), ..pos } };
        let mut out = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        out.units.get_mut(enemy).unwrap().pos = v(100, 1000);
        out.step(&[]);
        assert_eq!(out.weapons.attack_of(ship), None, "{profile:?}: a small move is none");
        let at = place(&out, -700);
        out.units.get_mut(enemy).unwrap().pos = at;
        out.step(&[]);
        out.step(&[]);
        assert_eq!(out.weapons.attack_of(ship), Some(enemy), "{profile:?}: it came out");
        assert!(out.attack_is_watched(ship), "{profile:?}: watched again");
        let mut hit = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        let shot = SimEvent::Hit { target: ship, by: enemy, weapon: sta_content::ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO };
        let content = hit.content.clone();
        hit.engagement.record(content.as_deref(), hit.clock, &[shot]);
        hit.step(&[]);
        assert_eq!(hit.weapons.attack_of(ship), Some(enemy), "{profile:?}: it hits the ship");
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

/// Two enemies it cannot get at: a computer's ship gives up one after the other, its own pick as well,
/// and does not go back and forth between them.
#[test]
fn a_ship_gives_up_the_next_enemy_it_picks_itself_too() {
    for profile in ARMADA_TWO {
        let mut sim = walls_of(Arc::new(crate::movement::approach_tests::db(profile, Some(1100))), 2400, 400, &[500]);
        sim.mission_switches.path_planning = Some(false);
        sim.idle_seats.retain(|seat| *seat != PlayerId(1));
        sim.ai_seats = vec![PlayerId(1)];
        let (ship, enemy) = chaser(&mut sim, 1000);
        chase(&mut sim, ship, enemy, 4 * (REPLAN + GIVE_UP), |_, _| v(0, 1000));
        let def = sim.unit(enemy).unwrap().def;
        let other = sim.spawn_def(def, PlayerId(2), v(200, 1000), (Fixed::ZERO, Fixed::ONE)).unwrap();
        let u = sim.units.get_mut(other).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
        sim.step(&[]);
        sim.step(&[]);
        assert_eq!(sim.weapons.attack_of(ship), Some(other), "{profile:?}: picks the other");
        assert!(sim.scripted.job(ship).is_none() && sim.attack_is_watched(ship), "{profile:?}: its own pick");
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for sim in [&mut sim, &mut back] {
            let mut last = 0;
            for tick in 0..5 * (REPLAN + GIVE_UP) {
                let events = sim.step(&[]).events;
                assert!(!events.iter().any(|e| matches!(e, SimEvent::OrderFellShort { id } if *id == ship)), "{profile:?}: nobody ordered it");
                if sim.weapons.attack_of(ship).is_some() {
                    last = tick;
                }
            }
            assert!(last < 2 * (REPLAN + GIVE_UP), "{profile:?}: still attacks at {last}");
            assert!(sim.watchdog.given_up(ship, enemy) && sim.watchdog.given_up(ship, other), "{profile:?}: both");
        }
    }
}

/// A way point that times out while the guns reach the enemy leaves the attack the ship's own: when the
/// enemy then gets out of reach, the chase still ends.
#[test]
fn an_own_pick_stays_watched_when_only_its_way_point_times_out() {
    for profile in ARMADA_TWO {
        let mut sim = walls_of(Arc::new(crate::movement::approach_tests::db(profile, Some(1100))), 2400, 400, &[500]);
        sim.mission_switches.path_planning = Some(false);
        sim.idle_seats.retain(|seat| *seat != PlayerId(1));
        sim.ai_seats = vec![PlayerId(1)];
        let (ship, enemy) = chaser(&mut sim, 1000);
        chase(&mut sim, ship, enemy, 4 * (REPLAN + GIVE_UP), |_, _| v(0, 1000));
        let pos = sim.unit(ship).unwrap().pos;
        sim.units.get_mut(enemy).unwrap().pos = Vec3 { z: pos.z - Fixed::from_int(200), ..pos };
        for _ in 0..crate::TICK_HZ {
            sim.step(&[]);
        }
        assert!(sim.weapons.attack_of(ship) == Some(enemy) && sim.attack_is_watched(ship), "{profile:?}: its own pick");
        assert!(sim.watchdog.closing.get(ship).is_none(), "{profile:?}: in reach");
        let target = v(900, 0);
        sim.units.get_mut(ship).unwrap().target = Some(target);
        let row = Row { target, best: 0, since: 0, reported: false, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: 0, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Look::default() };
        sim.watchdog.rows.insert(ship, row);
        let events = sim.step(&[]).events;
        assert_eq!(abandoned(&events), 1, "{profile:?}: the way point timed out");
        assert!(sim.weapons.attack_of(ship) == Some(enemy) && sim.attack_is_watched(ship), "{profile:?}: still its own pick");
        let (ticks, _) = chase(&mut sim, ship, enemy, 6 * (REPLAN + GIVE_UP), |_, _| v(0, 1000));
        assert!(ticks < 3 * (REPLAN + GIVE_UP), "{profile:?}: {ticks}");
        assert!(sim.watchdog.given_up(ship, enemy), "{profile:?}: given up");
    }
}

/// A goal moved off a stopped craft every tick is still the goal of the same order: big craft
/// sent between two parked ones, which hand the goal to and fro, end their orders in time.
#[test]
fn a_goal_handed_to_and_fro_between_parked_craft_does_not_restart_the_watch() {
    let mut sim = sim_with(Vec::new(), content(200, 60));
    for x in [-200, 200] {
        put(&mut sim, v(x, 3000));
    }
    let ids: Vec<EntityId> = (0..3).map(|i| put(&mut sim, v(i * 450 - 450, 1800))).collect();
    let orders: Vec<Command> = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| Command { player: PlayerId(1), seq: i as u32, kind: CommandKind::Order(Order::Move { units: vec![id], to: v(0, 3100), queue: false, mode: None }) })
        .collect();
    sim.step(&orders);
    let mut goals = 0;
    for _ in 0..4500 {
        let before = sim.unit(ids[1]).unwrap().target;
        sim.step(&[]);
        goals += u32::from(sim.unit(ids[1]).unwrap().target != before);
    }
    assert!(goals > 100, "the goal should keep moving: {goals}");
    for &id in &ids {
        assert!(sim.unit(id).unwrap().target.is_none(), "{id:?} still has its order at {:?}", sim.unit(id).unwrap().pos.to_f32());
    }
}

/// A stopped craft at the map's edge pushes the goal of another off the map and the map's limits put
/// it back, every tick: still the same order, so the watch on it runs on.
#[test]
fn a_goal_pushed_off_the_map_and_put_back_does_not_restart_the_watch() {
    let mut sim = sim_with(Vec::new(), content(200, 60));
    let edge = sim.bounds.unwrap().1.x.to_f32() as i32 - 100;
    put(&mut sim, v(edge - 150, 0));
    let ship = put(&mut sim, v(edge - 100, -480));
    go(&mut sim, &[ship], v(edge, 100), None);
    sim.step(&[]);
    let row = |sim: &Sim| sim.watchdog.row(ship).map(|r| (r.born, r.target));
    let first = row(&sim).unwrap();
    for _ in 0..10 {
        sim.step(&[]);
        let now = row(&sim).unwrap();
        assert_eq!(now.0, first.0, "the watch started over");
        assert!(now.1.x <= first.1.x, "the goal is off the map");
    }
    assert_ne!(row(&sim).unwrap().1, first.1, "the parked craft should push the goal");
}

/// An order given while the old goal is being moved starts a watch of its own.
#[test]
fn a_new_order_does_not_take_over_the_row_of_a_displaced_goal() {
    let mut watch = Watchdog::default();
    let id = EntityId(1);
    let old = Row { target: v(0, 100), best: 0, since: 5, reported: false, keep_out: Vec3::ZERO, replanned: 7, keep_out_radius: Fixed::ZERO, born: 1, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Look::default() };
    watch.rows.insert(id, old);
    watch.goal_displaced(id, v(0, 900), v(0, 1000));
    assert_eq!(watch.row(id), Some(old), "the displaced goal is another order's");
    watch.goal_displaced(id, v(0, 100), v(0, 200));
    assert_eq!(watch.row(id), Some(Row { target: v(0, 200), ..old }));
}

/// Waiting for the first look for a narrow way is excused; waiting for another one after a failed
/// look is not, so an unreachable goal ends its order however many craft look at the same time.
#[test]
fn only_the_wait_for_the_first_look_stops_the_clock() {
    let mut watch = Watchdog::default();
    let (id, goal) = (EntityId(1), v(0, 1000));
    watch.rows.insert(id, Row { target: goal, best: 0, since: 1, reported: false, keep_out: Vec3::ZERO, replanned: 0, keep_out_radius: Fixed::ZERO, born: 1, replans: 0, own_keep_out: Vec3::ZERO, headway: false, look: Look::default() });
    watch.note_look(id, goal, 50, Looked::Waits);
    assert_eq!(watch.row(id).unwrap().since, 50);
    watch.note_look(id, goal, 60, Looked::Failed);
    watch.note_look(id, goal, 300, Looked::Waits);
    let row = watch.row(id).unwrap();
    assert_eq!((row.since, row.look.asked, row.look.failed), (50, 300, 1));
}
