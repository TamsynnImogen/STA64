use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::{Asked, clear_of, nearest_clear, solids_without_room};
use crate::avoid::{Obstacle, clearance_margin};
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::spatial::{Shape, Solid};
use crate::{Sim, SimEvent, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn field(x: i32, z: i32) -> Region {
    Region { kind: RegionKind::AsteroidField, odf: "fx_rockwall".into(), shape: RegionShape::Sphere { centre: v(x, z), radius: Fixed::from_int(400) } }
}

/// An invented craft of `radius` (body three quarters of it).
fn content(radius: i32) -> Arc<ContentDb> {
    let mut craft = sta_content::UnitDef::new("craft", "craft");
    craft.hull = Fixed::from_int(100);
    craft.radius = Fixed::from_int(radius);
    craft.movement = sta_content::MoveStats::from_f32(120.0, 0.6, 0.3, 0.375, 1.0);
    craft.movement.too_close_to_turn = Fixed::from_int(60);
    craft.movement.path_lead = Fixed::from_int(200);
    craft.movement.turn_control_angle = Fixed::from_int(24);
    craft.movement.forward_control_distance = Fixed::from_int(64);
    Arc::new(ContentDb::builder().profile(sta_content::Profile::Fo4).unit(craft).build().unwrap())
}

/// Send one craft from `from` to `to` on a map with `regions`: where its order ended, unless the stuck-order watch
/// ended it or it goes on after 6000 ticks.
fn flown(content: Arc<ContentDb>, regions: Vec<Region>, from: Vec3, to: Vec3) -> Option<Vec3> {
    flown_on(content, regions, from, to, false)
}

/// [`flown`], on a warp order when `warp`.
fn flown_on(content: Arc<ContentDb>, regions: Vec<Region>, from: Vec3, to: Vec3, warp: bool) -> Option<Vec3> {
    let mut map = MapDef::empty();
    map.bounds = (v(-4000, -4000), v(4000, 4000));
    map.regions = regions;
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let key = content.key("craft").unwrap();
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content, players: vec![seat], options: GameOptions::default() });
    let id: EntityId = sim.spawn_def(key, PlayerId(1), from, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let units = vec![id];
    let order = if warp { Order::MoveWarp { units, to, queue: false, mode: None } } else { Order::Move { units, to, queue: false, mode: None } };
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
    for _ in 0..6000 {
        if sim.unit(id).unwrap().target.is_none() {
            return Some(sim.unit(id).unwrap().pos);
        }
        if sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::OrderAbandoned { .. })) {
            return None;
        }
    }
    None
}

fn pair(gap: i32) -> [Obstacle; 2] {
    let solid = |x: i32| Obstacle::of(Shape::Solid(Solid::Sphere { centre: v(x, 0), radius: Fixed::from_int(400) }), None, false);
    [solid(-400 - gap / 2), solid(400 + gap / 2)]
}

fn place_for(solids: &[Obstacle], goal: Vec3, body: Fixed, on_map: impl Fn(Vec3) -> bool) -> Option<Vec3> {
    let solids = solids_without_room(solids.iter(), goal, body)?;
    nearest_clear(&Asked { goal, body, solids, limits: [None, None] }, on_map)
}

/// Pushed out of one solid the goal would lie in the next: the place is clear of both, on the nearer side.
#[test]
fn a_goal_covered_by_two_solids_gets_a_place_clear_of_both() {
    let body = Fixed::from_int(75);
    for gap in [0, 50, 100, 140] {
        for goal in [v(0, 0), v(0, 50), v(0, -50), v(-gap / 2 - 50, 0), v(gap / 2 + 50, 20)] {
            let place = place_for(&pair(gap), goal, body, |_| true).unwrap_or_else(|| panic!("gap {gap}, {:?}: no place", goal.to_f32()));
            assert!(clear_of(pair(gap).iter(), place, body), "gap {gap}, {:?}: {:?} is covered", goal.to_f32(), place.to_f32());
            assert!(goal.z == Fixed::ZERO || (goal.z > Fixed::ZERO) == (place.z > Fixed::ZERO), "gap {gap}, {:?}: {:?} is on the farther side", goal.to_f32(), place.to_f32());
        }
    }
}

/// A craft that fits into the gap stays in it, and one solid alone sends it to its edge: no other place.
#[test]
fn a_goal_with_room_keeps_its_place() {
    let body = Fixed::from_int(75);
    // 2 * (75 + 6) = 162 is all the planner asks for.
    assert!(clearance_margin() == Fixed::from_int(6));
    for goal in [v(0, 0), v(-120, 0), v(130, 0)] {
        assert_eq!(place_for(&pair(164), goal, body, |_| true), None, "{:?}", goal.to_f32());
        assert_eq!(place_for(&pair(0)[..1], goal, body, |_| true), None, "{:?}", goal.to_f32());
    }
}

/// A nearer place off the map is not taken.
#[test]
fn the_place_lies_on_the_map() {
    let goal = v(0, 90);
    let place = place_for(&pair(0), goal, Fixed::from_int(75), |at| at.z < Fixed::from_int(150)).unwrap();
    assert!(place.z < Fixed::ZERO, "{:?}", place.to_f32());
    // The same on a map that ends there: the craft goes round to the open side.
    let end = flown(content(100), vec![field(-400, 3850), field(400, 3850)], v(300, 1500), v(0, 3900)).expect("given up");
    assert!(end.z < Fixed::from_int(3850), "ended at {:?}", end.to_f32());
}

/// Orders to such points end where the craft comes to rest, not when the stuck-order watch gives up.
#[test]
fn an_order_into_a_gap_too_narrow_for_the_craft_ends() {
    for radius in [50, 100, 200] {
        let db = content(radius);
        for to in [v(0, 90), v(-50, 0), v(-320, 40)] {
            for from in [v(0, -2500), v(1800, 1900), v(420, 2300)] {
                for warp in [false, true] {
                    assert!(flown_on(db.clone(), vec![field(-400, 0), field(400, 0)], from, to, warp).is_some(), "radius {radius}, {:?} to {:?}, warp {warp}: given up", from.to_f32(), to.to_f32());
                }
            }
        }
    }
}

/// The fake units with a radius of 100 under `profile`, a repairing yard, a gate and a black hole, on a map with two
/// touching fields; and a cruiser at (0, 3000).
fn beside_two_fields(profile: sta_content::Profile) -> (Sim, EntityId) {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    let mut hole = sta_content::UnitDef::new("fx_hole", "blackhole_obj");
    hole.black_hole = Some(sta_content::def::BlackHoleDef { radius: Fixed::from_int(300), event_radius: Fixed::from_int(100), force: Fixed::ONE });
    for u in fake.units().cloned().chain([sta_content::UnitDef::new("fx_gate", "wormhole_obj"), hole]) {
        let mut u = u;
        if !matches!(u.odf.as_str(), "fx_gate" | "fx_hole") {
            u.radius = Fixed::from_int(100);
        }
        if u.odf == "fx_yard" {
            u.repair.repair_facility = Some(true);
        }
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let mut map = MapDef::empty();
    map.bounds = (v(-4000, -4000), v(4000, 4000));
    map.regions = vec![field(-400, 0), field(400, 0)];
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: db, players: vec![seat], options: GameOptions::default() });
    let id = add(&mut sim, "fx_cruiser", 1, v(0, 3000));
    (sim, id)
}

fn add(sim: &mut Sim, odf: &str, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(sim: &mut Sim, order: Order) {
    let out = sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{:?}", out.events);
}

fn place_of(sim: &Sim, id: EntityId, goal: Vec3) -> Vec3 {
    super::clear_goal_of(&sim.nav.clear_goals, id, goal).expect("no place")
}

/// A kept answer goes with what it was found for: when a station is put on the place, the craft gets another.
#[test]
fn a_place_is_looked_for_again_when_a_solid_comes() {
    let (mut sim, id) = beside_two_fields(sta_content::Profile::Fo4);
    let goal = v(0, 90);
    order(&mut sim, Order::Move { units: vec![id], to: goal, queue: false, mode: None });
    for _ in 0..3 {
        sim.step(&[]);
    }
    let first = place_of(&sim, id, goal);
    sim.step(&[]);
    assert_eq!(place_of(&sim, id, goal), first);
    add(&mut sim, "fx_station", 1, first);
    sim.step(&[]);
    let second = place_of(&sim, id, goal);
    assert!(second != first && clear_of(sim.obstacles().iter(), second, Fixed::from_int(75)), "{:?}", second.to_f32());
}

/// The planner keeps craft out of black holes, so the place lies in none.
#[test]
fn the_place_lies_in_no_black_hole() {
    let (mut sim, id) = beside_two_fields(sta_content::Profile::Fo4);
    let goal = v(0, 90);
    order(&mut sim, Order::Move { units: vec![id], to: goal, queue: false, mode: None });
    for _ in 0..3 {
        sim.step(&[]);
    }
    let first = place_of(&sim, id, goal);
    add(&mut sim, "fx_hole", PlayerId::BENCH.0, first);
    sim.step(&[]);
    let holes: Vec<Obstacle> = sim.black_hole_navigation().collect();
    assert_eq!(holes.len(), 1);
    assert!(clear_of(holes.iter(), place_of(&sim, id, goal), Fixed::from_int(75)));
}

/// A craft bound for a gate goes into it, wherever the gate lies.
#[test]
fn a_gate_between_two_fields_stays_the_goal() {
    let (mut sim, id) = beside_two_fields(sta_content::Profile::Sta1Classic);
    let gate = v(0, 90);
    order(&mut sim, Order::Move { units: vec![id], to: gate, queue: false, mode: None });
    for _ in 0..3 {
        sim.step(&[]);
    }
    assert_eq!(sim.nav.clear_goals.len(), 1, "there is no gate yet");
    add(&mut sim, "fx_gate", 255, gate);
    add(&mut sim, "fx_gate", 255, v(3000, 3000));
    sim.step(&[]);
    assert!(sim.nav.clear_goals.is_empty() && sim.unit(id).unwrap().target == Some(gate));
}

/// A craft sent to a repair yard keeps its way there, also where the yard does not guide it yet.
#[test]
fn a_repair_yard_between_two_fields_stays_the_goal() {
    let (mut sim, id) = beside_two_fields(sta_content::Profile::Native);
    let yard = add(&mut sim, "fx_yard", 1, v(0, 90));
    let u = sim.units.get_mut(id).unwrap();
    u.hull[0] = u.hull[1] / Fixed::from_int(2);
    order(&mut sim, Order::Repair { units: vec![id], yard: Some(yard) });
    let mut queued = 0;
    for _ in 0..300 {
        sim.step(&[]);
        if sim.repairs.yard_of(id).is_some() && sim.unit(id).unwrap().target.is_some() {
            queued += 1;
            assert!(sim.nav.clear_goals.is_empty(), "sent elsewhere");
        }
    }
    assert!(queued > 100, "on its way for {queued} ticks");
}

/// A builder's site in such a gap stays its goal: the station is begun from where the builder gets to, and a place
/// farther away could be out of its reach.
#[test]
fn a_builders_site_in_a_narrow_gap_stays_its_goal() {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(sta_content::Profile::Fo4);
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let mut rig = sta_content::UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.movement = sta_content::MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.hull = Fixed::from_int(100);
    rig.radius = Fixed::from_int(100);
    b = b.unit(rig);
    let db = Arc::new(b.build().unwrap());
    let mut map = MapDef::empty();
    map.bounds = (v(-4000, -4000), v(4000, 4000));
    map.regions = vec![field(-460, 0), field(460, 0)];
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let rig = sim.spawn_def(db.key("fx_rig").unwrap(), PlayerId(1), v(0, 1200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(crate::command::Edit::Cargo(PlayerId(1), 0, Fixed::from_int(5000))) }]);
    let site = v(0, 90);
    let order = Order::Build { builder: rig, what: db.key("fx_station").unwrap(), at: Some(site) };
    let out = sim.step(&[Command { player: PlayerId(1), seq: 1, kind: CommandKind::Order(order) }]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{:?}", out.events);
    let mut ticks = 0;
    while !sim.production.is_welding(rig) && ticks < 3000 {
        sim.step(&[]);
        assert!(sim.nav.clear_goals.is_empty(), "sent elsewhere at {ticks}");
        ticks += 1;
    }
    assert!(sim.production.is_welding(rig), "never begun: at {:?}", sim.unit(rig).unwrap().pos.to_f32());
    // The same craft on a plain order to that point is sent to a place with room.
    let other = sim.spawn_def(db.key("fx_rig").unwrap(), PlayerId(1), v(0, -1200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.step(&[Command { player: PlayerId(1), seq: 2, kind: CommandKind::Order(Order::Move { units: vec![other], to: site, queue: false, mode: None }) }]);
    sim.step(&[]);
    sim.step(&[]);
    assert_eq!(sim.nav.clear_goals.len(), 1);
}

/// Nine craft sent one tick after another to a point between two fields without room for them, until all have come
/// to rest: how many orders the watch ended. `each` sees the simulation after every tick.
fn nine_to_one_gap(mut each: impl FnMut(&Sim)) -> usize {
    let content = content(50);
    let mut map = MapDef::empty();
    map.bounds = (v(-6000, -6000), v(6000, 6000));
    map.regions = vec![field(-430, 0), field(430, 0)];
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let key = content.key("craft").unwrap();
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content, players: vec![seat], options: GameOptions::default() });
    let ids: Vec<_> = (0..9).map(|i| sim.spawn_def(key, PlayerId(1), v((i % 3 - 1) * 130, 2600 + i / 3 * 130), (Fixed::ZERO, Fixed::ONE)).unwrap()).collect();
    let mut ended = 0;
    for tick in 0..6000 {
        let orders: Vec<_> = ids.get(tick).map(|&id| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![id], to: v(0, 0), queue: false, mode: None }) }).into_iter().collect();
        ended += sim.step(&orders).events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { .. })).count();
        each(&sim);
        if tick > 9 && ids.iter().all(|&id| sim.unit(id).unwrap().target.is_none()) {
            return ended;
        }
    }
    panic!("an order goes on");
}

/// The first craft stops at the place with room, the others beside it.
#[test]
fn craft_after_the_first_rest_beside_it_at_the_place() {
    assert_eq!(nine_to_one_gap(|_| {}), 0, "ended by the watch");
}

/// The places are not saved: a game loaded in any tick, also right before a craft comes to rest, goes on as the
/// other does.
#[test]
fn a_loaded_game_rests_its_craft_in_the_same_tick() {
    let mut loaded: Option<Sim> = None;
    nine_to_one_gap(|sim| {
        if let Some(mut back) = loaded.take() {
            back.step(&[]);
            assert_eq!(back.digest(), sim.digest(), "tick {}", sim.tick);
        }
        // The next tick brings no order of its own any more.
        loaded = (sim.tick >= 9).then(|| Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads"));
    });
}
