//! Fleet Operations `warpIn` flights (`crate::warp_in`), on invented classes: a caller craft with a
//! replace weapon, the craft it calls in, and an armed craft of another side. Nothing here is game
//! data.

use std::sync::Arc;

use sta_content::{CapacityList, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, TechTree, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::warp_in::{ARRIVAL_HOLD, Phase};
use crate::world::NEUTRAL;
use crate::{Sim, SimEvent, WorldSource};

const OWNER: PlayerId = PlayerId(1);
const ENEMY: PlayerId = PlayerId(2);
/// The map's half width.
const EDGE: i32 = 1500;
const FLEET_OPS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn ship(odf: &str) -> UnitDef {
    let mut def = UnitDef::new(odf, "craft");
    def.race = "test".into();
    def.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    def.movement.warp_speed = n(400);
    def.radius = n(12);
    def.sensor = n(1200);
    def.hull = n(200);
    def
}

/// The content: `wi_caller` carries the replace weapon `wi_call` (`odf` added to its keys), which
/// calls in `wi_called`; `wi_gunship` carries a beam. With `capped`, a tech tree whose fleet cap
/// holds one `wi_called`.
fn content(profile: Profile, odf: &str, capped: bool) -> Arc<ContentDb> {
    let mut caller = ship("wi_caller");
    caller.hardpoints.push(Hardpoint { weapon: DefRef::new("wi_call"), node: "hp01".into(), arc: None });
    let mut called = ship("wi_called");
    if capped {
        called.fleet_cap = Some(Arc::new(CapacityList {
            name: "wi_cap".into(), max: 1, members: vec![("wi_called".into(), 1)], ..Default::default()
        }));
    }
    let mut gunship = ship("wi_gunship");
    gunship.hull = n(100_000);
    gunship.hardpoints.push(Hardpoint { weapon: DefRef::new("wi_beam"), node: "hp01".into(), arc: None });
    let raw = sta_odf::resolve("wi_call", &mut |_| Some(format!(
        "classLabel = replaceweapon\nreplacement0Class0 = wi_called\nreplacementKeepOwner = 1\nwarpIn = 1\n{odf}"
    ))).unwrap();
    let mut call = WeaponDef::new("wi_call", "replaceweapon", WeaponKind::Beam);
    call.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    call.replace = sta_content::lifecycle::replace_def(&raw);
    call.refire = 60;
    let mut beam = WeaponDef::new("wi_beam", "phaser", WeaponKind::Beam);
    beam.range = n(600);
    beam.damage = n(5);
    beam.refire = 6;
    beam.duration = 3;
    let mut builder = ContentDb::builder().profile(profile).features(profile.features())
        .unit(caller).unit(called).unit(gunship).weapon(call).weapon(beam);
    if capped {
        let (tree, warnings) = TechTree::parse("wi.tt", "wi_caller 0\nwi_called 0\nwi_gunship 0\n");
        assert!(warnings.is_empty());
        builder = builder.tech_tree(tree);
    }
    Arc::new(builder.build().unwrap())
}

fn game(profile: Profile, odf: &str, capped: bool) -> Sim {
    game_seeded(profile, odf, capped, 7)
}

fn game_seeded(profile: Profile, odf: &str, capped: bool, seed: u64) -> Sim {
    game_with(profile, odf, capped, seed, Control::Human)
}

fn game_with(profile: Profile, odf: &str, capped: bool, seed: u64, owner: Control) -> Sim {
    game_on(content(profile, odf, capped), seed, owner)
}

/// [`game`] with `MAP_EDGE_BUFFER` set to `buffer` (unset with `None`: the engine's own margin).
fn game_edged(profile: Profile, odf: &str, buffer: Option<f64>, seed: u64) -> Sim {
    let db = content(profile, odf, false);
    let mut rules = db.rules().clone();
    rules.cfg.map_edge_buffer = buffer.map(Fixed::from_f64);
    game_on(Arc::new((*db).clone().with_rules(rules)), seed, Control::Human)
}

fn game_on(content: Arc<ContentDb>, seed: u64, owner: Control) -> Sim {
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: n(-EDGE), y: n(-500), z: n(-EDGE) }, Vec3 { x: n(EDGE), y: n(500), z: n(EDGE) });
    Sim::from_setup(&GameSetup {
        seed,
        content,
        map: Arc::new(map),
        players: vec![
            PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: owner },
            PlayerSetup { id: ENEMY, team: TeamId(2), race: "test".into(), control: Control::Idle },
        ],
        options: GameOptions::default(),
    })
}

fn spawn(sim: &mut Sim, odf: &str, player: PlayerId, at: Vec3) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(odf).unwrap();
    // Facing +X, so a turned offset and one in world axes differ.
    sim.spawn_def(key, player, at, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn call_in(source: EntityId, target: Target) -> Command {
    Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Special { units: vec![source], slot: 0, target }) }
}

/// The units of class `wi_called`, ascending id.
fn called(sim: &Sim) -> Vec<EntityId> {
    let key = sim.content.as_ref().unwrap().key("wi_called").unwrap();
    sim.units.iter().filter(|u| u.def == key).map(|u| u.id).collect()
}

fn off_the_map(p: Vec3) -> bool {
    p.x.abs() > n(EDGE) || p.z.abs() > n(EDGE)
}

/// Steps until `done` holds, at most `ticks` ticks; the events of every step.
fn run_until(sim: &mut Sim, ticks: u32, done: impl Fn(&Sim) -> bool) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        if done(sim) {
            break;
        }
        events.extend(sim.step(&[]).events);
    }
    assert!(done(sim), "not reached in {ticks} ticks");
    events
}

fn phase(sim: &Sim, id: EntityId) -> Option<Phase> {
    sim.warp_ins.get(id).map(|flight| flight.phase)
}

const FLIGHT_TICKS: u32 = 60 * TICK_HZ;

/// Each Fleet Operations hook starts the result off the map without a side, flies it to the
/// target point plus the offset in world axes, waits, and gives it its side back. Before: it started
/// beside its source, kept its side, and its offset was turned with the source's facing.
#[test]
fn a_result_flies_in_from_off_the_map_and_gets_its_side_on_arrival() {
    for profile in FLEET_OPS {
        let mut sim = game(profile, "replacement0Class0Position = 100, 0, 0\nwarpInSpeed = 900\n", false);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        sim.step(&[call_in(source, Target::Point(v(400, 300)))]);
        let [result] = called(&sim)[..] else { panic!("{profile:?}: one result") };
        let unit = sim.units.get(result).unwrap();
        assert!(off_the_map(unit.pos), "{profile:?}: starts off the map at {:?}", unit.pos);
        assert_eq!(unit.owner, NEUTRAL, "{profile:?}: no side in flight");
        assert_eq!(sim.warp_ins.get(result).map(|f| f.owner), Some(OWNER), "{profile:?}");
        run_until(&mut sim, FLIGHT_TICKS, |s| matches!(phase(s, result), Some(Phase::Holding { .. })));
        assert_eq!(sim.units.get(result).unwrap().owner, NEUTRAL, "{profile:?}: still none while it waits");
        let arrived = sim.clock;
        run_until(&mut sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
        assert_eq!(sim.clock - arrived, ARRIVAL_HOLD, "{profile:?}: the wait");
        let unit = sim.units.get(result).unwrap();
        assert_eq!(unit.owner, OWNER, "{profile:?}: admitted");
        let goal = v(500, 300);
        let off = ((unit.pos.x - goal.x).abs(), (unit.pos.z - goal.z).abs());
        assert!(off.0 < n(40) && off.1 < n(40), "{profile:?}: arrives at the point plus the world offset, at {:?}", unit.pos);
    }
}

/// The start off the map is one of the four sides at random: the original's west-east distance
/// beyond the west and east edges, its south-north distance beyond the south and north edges, a
/// whole unit along it, at height zero, with the heading unturned. Before: 1000 beyond every edge, facing the map.
#[test]
fn the_start_off_the_map_follows_the_originals_pick() {
    let mut sim = game(Profile::Fo4, "", false);
    let mut seen = [false; 4];
    for _ in 0..200 {
        let (at, heading) = sim.off_map_pose().expect("the map has bounds");
        assert_eq!(heading, (Fixed::ZERO, Fixed::ONE), "the start's facing is not turned");
        assert_eq!(at.y, Fixed::ZERO);
        let whole = |a: Fixed| a.to_bits() % (1 << 32) == 0;
        assert!(whole(at.x) && whole(at.z), "a whole unit along the side: {at:?}");
        let (we, sn) = (crate::warp_in::OFF_MAP_WEST_EAST, crate::warp_in::OFF_MAP_SOUTH_NORTH);
        let side = if at.x == n(-EDGE - we) { 0 } else if at.z == n(-EDGE - sn) { 1 } else if at.x == n(EDGE + we) { 2 } else if at.z == n(EDGE + sn) { 3 } else { panic!("not on a side: {at:?}") };
        let along = if side % 2 == 0 { at.z } else { at.x };
        assert!(along >= n(-EDGE) && along < n(EDGE), "side {side}: along it, at {at:?}");
        seen[side] = true;
    }
    assert_eq!(seen, [true; 4], "every side comes up");
}

/// The destination is the target object when there is one.
#[test]
fn a_result_flies_to_the_target_object() {
    let mut sim = game(Profile::Fo4, "", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    let mark = spawn(&mut sim, "wi_gunship", ENEMY, v(-600, 500));
    sim.step(&[call_in(source, Target::Entity(mark))]);
    let [result] = called(&sim)[..] else { panic!("one result") };
    run_until(&mut sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
    let at = sim.units.get(result).unwrap().pos;
    // The open-spot search moves it off the target's own spot, one step away.
    let d = ((at.x - n(-600)).abs(), (at.z - n(500)).abs());
    assert!(d.0 <= n(115) && d.1 <= n(115), "beside the target: {at:?}");
}

/// Lets `result` land and tells whether it stands within `reach` of `goal` on both axes.
fn lands_near(sim: &mut Sim, result: EntityId, goal: Vec3, reach: i32) -> bool {
    run_until(sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
    let at = sim.units.get(result).unwrap().pos;
    (at.x - goal.x).abs() <= n(reach) && (at.z - goal.z).abs() <= n(reach)
}

/// Steps until the replace weapon has reloaded.
fn reload(sim: &mut Sim) {
    for _ in 0..61 {
        sim.step(&[]);
    }
}

/// The one result the last call added.
fn newest(sim: &Sim) -> EntityId {
    *called(sim).last().expect("a result")
}

/// A target object that is no enemy of the source is not the destination: with no earlier use at
/// a point the results fly to the owner.
#[test]
fn a_friendly_target_object_with_no_point_sends_the_results_to_the_owner() {
    for profile in FLEET_OPS {
        let mut sim = game(profile, "warpInSpeed = 900\n", false);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(-200, -300));
        let friend = spawn(&mut sim, "wi_gunship", OWNER, v(700, 700));
        sim.step(&[call_in(source, Target::Entity(friend))]);
        let [result] = called(&sim)[..] else { panic!("{profile:?}: one result") };
        assert!(lands_near(&mut sim, result, v(-200, -300), 115), "{profile:?}: beside the owner, not the friend");
    }
}

/// An order at an object leaves the weapon's point of an earlier order at a point: a friendly
/// target object then sends the results to that point. Before: to the owner.
#[test]
fn a_friendly_target_object_sends_the_results_to_the_last_point() {
    for profile in FLEET_OPS {
        let mut sim = game(profile, "warpInSpeed = 900\n", false);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(-200, -300));
        let friend = spawn(&mut sim, "wi_gunship", OWNER, v(700, 700));
        sim.step(&[call_in(source, Target::Point(v(400, -600)))]);
        let first = newest(&sim);
        assert!(lands_near(&mut sim, first, v(400, -600), 40), "{profile:?}: the point");
        reload(&mut sim);
        sim.step(&[call_in(source, Target::Entity(friend))]);
        let second = newest(&sim);
        assert_ne!(first, second, "{profile:?}: a second result");
        // The first result stands on the point, so the open-spot search moves the second one ring out.
        assert!(lands_near(&mut sim, second, v(400, -600), 120), "{profile:?}: the earlier point, not the owner or the friend");
    }
}

/// An order at the zero vector replaces the weapon's point, and the zero vector is no point: the
/// results of a later order at a friend fly to the owner.
#[test]
fn an_order_at_the_zero_vector_forgets_the_point() {
    let mut sim = game(Profile::Fo4, "warpInSpeed = 900\n", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(-200, -300));
    let friend = spawn(&mut sim, "wi_gunship", OWNER, v(700, 700));
    sim.step(&[call_in(source, Target::Point(v(400, -600)))]);
    reload(&mut sim);
    sim.step(&[call_in(source, Target::Point(Vec3::ZERO))]);
    assert!(sim.replacements.point_rows().is_empty());
    reload(&mut sim);
    sim.step(&[call_in(source, Target::Entity(friend))]);
    let result = newest(&sim);
    assert!(lands_near(&mut sim, result, v(-200, -300), 120), "beside the owner");
}

fn computer() -> Control {
    Control::Ai("wi".into())
}

/// A computer player's report of its current base site, with a height the sim must drop.
fn base_site(player: PlayerId, x: i32, z: i32) -> Command {
    Command { player, seq: 1, kind: CommandKind::BaseSite(Vec3 { y: n(90), ..v(x, z) }) }
}

/// Where a result called with a friendly target object (no enemy, no point) is headed.
fn call_at_a_friend(sim: &mut Sim) -> Vec3 {
    let source = spawn(sim, "wi_caller", OWNER, v(-200, -300));
    let friend = spawn(sim, "wi_gunship", OWNER, v(700, 700));
    sim.step(&[call_in(source, Target::Entity(friend))]);
    let result = newest(sim);
    run_until(sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
    sim.units.get(result).unwrap().pos
}

fn beside(at: Vec3, goal: Vec3) -> bool {
    (at.x - goal.x).abs() <= n(40) && (at.z - goal.z).abs() <= n(40)
}

/// A computer owner's results, with no point, fly to its current base site at height zero, plus
/// the offset in world axes. Before: to the owner.
#[test]
fn a_computer_owner_with_no_point_sends_the_results_to_its_base_site() {
    for profile in FLEET_OPS {
        let mut sim = game_with(profile, "replacement0Class0Position = 100, 0, 0\nwarpInSpeed = 900\n", false, 7, computer());
        sim.step(&[base_site(OWNER, 500, -800)]);
        let at = call_at_a_friend(&mut sim);
        assert!(beside(at, v(600, -800)), "{profile:?}: the site plus the world offset, at {at:?}");
        assert!(at.y.abs() <= n(1), "{profile:?}: at height zero, at {at:?}");
    }
}

/// The last reported of two sites is the one that counts.
#[test]
fn the_latest_base_site_wins() {
    let mut sim = game_with(Profile::Fo4, "warpInSpeed = 900\n", false, 7, computer());
    sim.step(&[base_site(OWNER, 500, -800)]);
    sim.step(&[base_site(OWNER, -900, 600)]);
    let at = call_at_a_friend(&mut sim);
    assert!(beside(at, v(-900, 600)), "{at:?}");
}

/// The base site is the last choice: an enemy target object and the weapon's own point go first.
#[test]
fn an_enemy_target_and_the_weapons_point_go_before_the_base_site() {
    let mut sim = game_with(Profile::Fo4, "warpInSpeed = 900\n", false, 7, computer());
    let source = spawn(&mut sim, "wi_caller", OWNER, v(-200, -300));
    let mark = spawn(&mut sim, "wi_gunship", ENEMY, v(-600, 500));
    let friend = spawn(&mut sim, "wi_gunship", OWNER, v(700, 700));
    sim.step(&[base_site(OWNER, 500, -800)]);
    sim.step(&[call_in(source, Target::Entity(mark))]);
    let result = newest(&sim);
    assert!(lands_near(&mut sim, result, v(-600, 500), 115), "the enemy");
    reload(&mut sim);
    sim.step(&[call_in(source, Target::Point(v(400, -600)))]);
    reload(&mut sim);
    sim.step(&[call_in(source, Target::Entity(friend))]);
    let result = newest(&sim);
    assert!(lands_near(&mut sim, result, v(400, -600), 120), "the weapon's point");
}

/// The results fly to the owner for a computer side that has founded no base (another seat's site is
/// not its own), for a human side, whose report is refused, and for a computer seat a mission script
/// made human.
#[test]
fn without_a_base_site_the_results_go_to_the_owner() {
    let owner = v(-200, -300);
    let mut none = game_with(Profile::Fo4, "warpInSpeed = 900\n", false, 7, computer());
    none.step(&[base_site(ENEMY, 500, -800)]);
    let mut human = game(Profile::Fo4, "warpInSpeed = 900\n", false);
    let refused = human.step(&[base_site(OWNER, 500, -800)]);
    assert!(refused.events.iter().any(|e| matches!(e, SimEvent::Rejected { player: OWNER, .. })), "a human seat has no site");
    let mut switched = game_with(Profile::Fo4, "warpInSpeed = 900\n", false, 7, computer());
    switched.step(&[base_site(OWNER, 500, -800)]);
    assert!(switched.edit_ai_team(OWNER, false, true));
    for (name, mut sim) in [("no base", none), ("human", human), ("made human", switched)] {
        let at = call_at_a_friend(&mut sim);
        assert!((at.x - owner.x).abs() <= n(115) && (at.z - owner.z).abs() <= n(115), "{name}: beside the owner, at {at:?}");
    }
}

/// Only the Fleet Operations hooks read the site, so no other game takes a report.
#[test]
fn games_without_the_hooks_refuse_a_base_site() {
    for profile in [Profile::Native, Profile::Sta2Classic] {
        let mut sim = game_with(profile, "", false, 7, computer());
        let out = sim.step(&[base_site(OWNER, 500, -800)]);
        assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { player: OWNER, .. })), "{profile:?}");
        assert!(sim.base_sites.is_empty(), "{profile:?}");
    }
}

/// The site is in the digest, a save keeps it, and the loaded match and one played again from the
/// same commands send the results where the running one does.
#[test]
fn a_base_site_survives_save_and_replay() {
    let play = || {
        let mut sim = game_with(Profile::Fo4, "warpInSpeed = 900\n", false, 7, computer());
        sim.step(&[base_site(OWNER, 500, -800)]);
        sim
    };
    let mut sim = play();
    let mut plain = game_with(Profile::Fo4, "warpInSpeed = 900\n", false, 7, computer());
    plain.step(&[]);
    assert_ne!(sim.digest(), plain.digest(), "in the digest");
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("the site loads");
    assert_eq!((back.digest(), back.snapshot()), (sim.digest(), sim.snapshot()));
    let mut again = play();
    let at = call_at_a_friend(&mut sim);
    assert!(beside(at, v(500, -800)), "{at:?}");
    assert_eq!(call_at_a_friend(&mut back), at, "loaded");
    assert_eq!(call_at_a_friend(&mut again), at, "played again");
    assert_eq!((back.digest(), again.digest()), (sim.digest(), sim.digest()));

    let rows = |rows: &[(PlayerId, Vec3)]| crate::base_sites::BaseSites::from_rows(rows.to_vec(), |p| p == OWNER);
    assert!(rows(&[(OWNER, v(1, 2))]).is_some());
    assert!(rows(&[(ENEMY, v(1, 2))]).is_none(), "not a computer seat");
    assert!(rows(&[(OWNER, v(1, 2)), (OWNER, v(3, 4))]).is_none(), "a repeated seat");
    assert!(rows(&[(OWNER, Vec3 { y: n(5), ..v(1, 2) })]).is_none(), "off height zero");
}

/// The weapon's point survives save and load, digest and all, and outside the Fleet Operations
/// profiles a saved point is refused.
#[test]
fn the_last_point_survives_save_and_load() {
    let mut sim = game(Profile::Fo3, "warpInSpeed = 900\n", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(-200, -300));
    let friend = spawn(&mut sim, "wi_gunship", OWNER, v(700, 700));
    sim.step(&[call_in(source, Target::Point(v(400, -600)))]);
    reload(&mut sim);
    assert_eq!(sim.replacements.point_rows().len(), 1);
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("the point loads");
    assert_eq!(back.replacements.point_rows(), sim.replacements.point_rows());
    assert_eq!(back.digest(), sim.digest());
    let order = [call_in(source, Target::Entity(friend))];
    assert_eq!(back.step(&order).view.digest, sim.step(&order).view.digest);
    let result = newest(&back);
    assert!(lands_near(&mut back, result, v(400, -600), 120), "the loaded point is the destination");

    let mut moved = sim.replacements.clone();
    let rows = moved.point_rows();
    let native = content(Profile::Native, "", false);
    assert!(moved.restore_points(rows.clone(), Some(&native)).is_none(), "no point outside the hooks");
    let zero = rows.iter().map(|&(id, index, _)| (id, index, Vec3::ZERO)).collect();
    assert!(moved.restore_points(zero, sim.content.as_deref()).is_none(), "no zero point");
}

/// Native keeps its own warp move: the result starts beside its source with its side.
#[test]
fn native_keeps_its_own_warp_move() {
    let mut sim = game(Profile::Native, "", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    sim.step(&[call_in(source, Target::Point(v(800, 0)))]);
    let [result] = called(&sim)[..] else { panic!("one result") };
    let unit = sim.units.get(result).unwrap();
    assert!(!off_the_map(unit.pos));
    assert_eq!(unit.owner, OWNER);
    assert!(sim.warp_ins.is_empty());
}

/// `warpInSpeed` replaces the craft's warp speed for the flight, except the value that keeps its
/// own; the arrival gives its own speed back.
#[test]
fn warp_in_speed_sets_the_flight_speed_unless_it_keeps_the_own() {
    for (odf, during) in [("warpInSpeed = 900\n", 900), ("warpInSpeed = -1\n", 400)] {
        let mut sim = game(Profile::FleetOps4, odf, false);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        sim.step(&[call_in(source, Target::Point(v(300, 0)))]);
        let [result] = called(&sim)[..] else { panic!("one result") };
        assert_eq!(sim.units.get(result).unwrap().stats.warp_speed, n(during), "{odf:?}");
        run_until(&mut sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
        assert_eq!(sim.units.get(result).unwrap().stats.warp_speed, n(400), "{odf:?}: its own after arrival");
    }
}

/// With `replacementFindOpenSpot` the open-spot search moves the start off the map into the map
/// (`replacement`'s tests pin the point), so the result starts on the map and still flies in.
/// Before: it started off the map.
#[test]
fn the_open_spot_search_moves_an_off_map_start_onto_the_map() {
    for profile in FLEET_OPS {
        for seed in [3, 7, 11, 19] {
            let mut sim = game_edged(profile, "replacementFindOpenSpot = 1\nwarpInSpeed = 900\n", Some(100.0), seed);
            let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
            sim.step(&[call_in(source, Target::Point(v(400, 300)))]);
            let [result] = called(&sim)[..] else { panic!("{profile:?}: one result") };
            let at = sim.units.get(result).unwrap().pos;
            assert!(!off_the_map(at), "{profile:?} seed {seed}: on the map, at {at:?}");
            assert!(at.x.abs().max(at.z.abs()) > n(EDGE - 300), "{profile:?} seed {seed}: at the edge, at {at:?}");
            assert!(sim.warp_ins.contains(result), "{profile:?}: still a flight");
        }
    }
}

/// The destination's open-spot search keeps it inside the map edge the same way: a target point
/// at the edge sends the result to the first spot the whole craft fits on, one step in from the moved point.
#[test]
fn a_destination_at_the_edge_is_moved_inside_it() {
    for profile in FLEET_OPS {
        for (buffer, margin) in [(None, 120), (Some(0.0), 20)] {
            let mut sim = game_edged(profile, "warpInSpeed = 900\n", buffer, 7);
            let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
            sim.step(&[call_in(source, Target::Point(v(EDGE - 5, 200)))]);
            let [result] = called(&sim)[..] else { panic!("{profile:?}: one result") };
            run_until(&mut sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
            let at = sim.units.get(result).unwrap().pos;
            let goal = v(EDGE - margin - 75, 125);
            let off = ((at.x - goal.x).abs(), (at.z - goal.z).abs());
            assert!(off.0 < n(40) && off.1 < n(40), "{profile:?} {buffer:?}: one step in from the moved point, at {at:?}");
        }
    }
}

/// Over the fleet cap (3.x) or the tech test with its capacity (4.0, Roots) on arrival, the result
/// warps off the map and is removed without a death; each game's bypass key keeps it. The activation
/// itself is not tested.
#[test]
fn a_result_refused_on_arrival_leaves_the_map_without_a_death() {
    for (profile, bypass) in [(Profile::Fo3, "replacementIgnoreFleetCap = 1\n"), (Profile::FleetOps4, "ignoreTechTree = 1\n"), (Profile::Fo4, "ignoreTechTree = 1\n")] {
        for odf in ["", bypass] {
            let mut sim = game(profile, &format!("warpInSpeed = 900\n{odf}"), true);
            let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
            spawn(&mut sim, "wi_called", OWNER, v(-900, -900));
            sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
            let result = *called(&sim).last().unwrap();
            assert_eq!(called(&sim).len(), 2, "{profile:?} {odf:?}: the activation is not tested");
            run_until(&mut sim, FLIGHT_TICKS, |s| !matches!(phase(s, result), Some(Phase::Inbound | Phase::Holding { .. })));
            if odf.is_empty() {
                assert_eq!(phase(&sim, result), Some(Phase::Leaving), "{profile:?}");
                assert_eq!(sim.units.get(result).unwrap().owner, NEUTRAL, "{profile:?}: leaves without a side");
                let events = run_until(&mut sim, FLIGHT_TICKS, |s| s.units.get(result).is_none());
                assert!(!events.iter().any(|e| matches!(e, SimEvent::Destroyed { id, .. } if *id == result)), "{profile:?}: no death");
                assert!(sim.warp_ins.is_empty(), "{profile:?}");
            } else {
                assert_eq!(sim.units.get(result).unwrap().owner, OWNER, "{profile:?} {odf:?}: admitted");
            }
        }
    }
}

/// The 4.0 hook skips the arrival test for a computer owner whose plan skips the tech test, and
/// asks the plan at the launch: a plan the seat loads while the result is in flight changes
/// nothing for it. Roots' hook does not ask the plan (before: both hooks asked the seat race's
/// Instant Action plan, on arrival).
#[test]
fn the_computer_owners_plan_at_the_launch_decides_the_arrival_test() {
    let plan = |skips| Command { player: OWNER, seq: 1, kind: CommandKind::PlanSkipsTech(skips) };
    for (profile, at_launch, admitted) in [
        (Profile::FleetOps4, true, true), (Profile::FleetOps4, false, false),
        (Profile::Fo4, true, false), (Profile::Fo4, false, false),
    ] {
        let mut sim = game_with(profile, "warpInSpeed = 900\n", true, 7, Control::Ai("test".into()));
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        spawn(&mut sim, "wi_called", OWNER, v(-900, -900));
        sim.step(&[plan(at_launch)]);
        sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
        let result = *called(&sim).last().unwrap();
        assert_eq!(called(&sim).len(), 2, "{profile:?}: the activation is not tested");
        // The seat's plan changes while the result is in flight.
        sim.step(&[plan(!at_launch)]);
        run_until(&mut sim, FLIGHT_TICKS, |s| !matches!(phase(s, result), Some(Phase::Inbound | Phase::Holding { .. })));
        let owner = sim.units.get(result).map(|u| u.owner);
        assert_eq!(owner == Some(OWNER), admitted, "{profile:?} plan skips at the launch: {at_launch}");
    }
}

/// An owner no longer in the game fails the arrival test, whatever the keys say.
#[test]
fn a_result_of_an_eliminated_owner_leaves() {
    let mut sim = game(Profile::Fo4, "ignoreTechTree = 1\nwarpInSpeed = 900\n", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
    let [result] = called(&sim)[..] else { panic!("one result") };
    run_until(&mut sim, FLIGHT_TICKS, |s| matches!(phase(s, result), Some(Phase::Holding { .. })));
    sim.players.retain(|(p, _)| *p != OWNER);
    run_until(&mut sim, FLIGHT_TICKS, |s| !matches!(phase(s, result), Some(Phase::Holding { .. })));
    assert_eq!(phase(&sim, result), Some(Phase::Leaving));
}

/// Ordnance passes through a result in flight: a gunship ordered to attack it while it waits on
/// arrival does it no harm, and harms it once it has its side back.
#[test]
fn ordnance_passes_through_a_result_in_flight() {
    let mut sim = game(Profile::Fo4, "warpInSpeed = 900\n", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
    let [result] = called(&sim)[..] else { panic!("one result") };
    run_until(&mut sim, FLIGHT_TICKS, |s| matches!(phase(s, result), Some(Phase::Holding { .. })));
    let gunship = spawn(&mut sim, "wi_gunship", ENEMY, v(300, 0));
    let attack = Command { player: ENEMY, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![gunship], target: result }) };
    sim.step(std::slice::from_ref(&attack));
    let full = sim.units.get(result).unwrap().hull[0];
    run_until(&mut sim, FLIGHT_TICKS, |s| phase(s, result).is_none());
    assert_eq!(sim.units.get(result).unwrap().hull[0], full, "no hit in flight");
    sim.step(&[attack]);
    run_until(&mut sim, 10 * TICK_HZ, |s| s.units.get(result).is_none_or(|u| u.hull[0] < full));
}

/// A craft a result in flight overlaps is not separated from it (the result may still be coasting).
#[test]
fn a_result_in_flight_has_no_collision_avoidance() {
    let mut sim = game(Profile::FleetOps4, "warpInSpeed = 900\n", false);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
    let [result] = called(&sim)[..] else { panic!("one result") };
    run_until(&mut sim, FLIGHT_TICKS, |s| matches!(phase(s, result), Some(Phase::Holding { .. })));
    let at = sim.units.get(result).unwrap().pos;
    let other = spawn(&mut sim, "wi_gunship", ENEMY, Vec3 { x: at.x + n(2), ..at });
    let before = sim.units.get(other).unwrap().pos;
    sim.step(&[]);
    assert_eq!(sim.units.get(other).unwrap().pos, before);
}

/// Without `replacementMaintainOrders` the source is told to stop; with it, it keeps its order.
#[test]
fn the_source_stops_without_maintain_orders() {
    for (odf, stops) in [("", true), ("replacementMaintainOrders = 1\n", false)] {
        let mut sim = game(Profile::FleetOps4, &format!("replacementInstantPlayer = 1\nreplacementInstantDelay = 1\n{odf}"), false);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        let go = Command { player: OWNER, seq: 0, kind: CommandKind::Order(Order::Move { units: vec![source], to: v(-1200, 0), queue: false, mode: None }) };
        sim.step(&[go]);
        run_until(&mut sim, 5 * TICK_HZ, |s| !called(s).is_empty());
        assert_eq!(sim.units.get(source).unwrap().target.is_none(), stops, "{odf:?}");
    }
}

/// A save taken in flight, and one taken while it waits, load to the same digest and go on as
/// the running match does; the same seed picks the same start.
#[test]
fn a_flight_survives_save_and_load_and_is_deterministic() {
    let start = |seed| {
        let mut sim = game_seeded(Profile::Fo3, "warpInSpeed = 900\n", false, seed);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
        sim
    };
    let (sim, again) = (start(7), start(7));
    let result = called(&sim)[0];
    assert_eq!(sim.units.get(result).unwrap().pos, again.units.get(result).unwrap().pos, "same seed, same start");
    assert_eq!(sim.digest(), again.digest());
    let holding = |s: &Sim| matches!(phase(s, result), Some(Phase::Holding { .. }));
    for wait in [false, true] {
        let mut sim = start(7);
        if wait {
            run_until(&mut sim, FLIGHT_TICKS, holding);
        }
        assert!(sim.warp_ins.contains(result));
        let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("a flight loads");
        assert_eq!(back.digest(), sim.digest(), "wait {wait}");
        assert_eq!(back.warp_ins.rows(), sim.warp_ins.rows());
        for _ in 0..FLIGHT_TICKS {
            if !sim.warp_ins.contains(result) {
                break;
            }
            assert_eq!(back.step(&[]).view.digest, sim.step(&[]).view.digest, "wait {wait}");
        }
        assert_eq!(back.units.get(result).map(|u| u.owner), Some(OWNER), "wait {wait}");
    }
}

/// A script gives a result in flight to another side: the flight stops and waits where the craft is,
/// and the side that called it in still gets it. Before: the save was refused while it flew.
#[test]
fn a_result_a_script_gives_away_in_flight_goes_to_its_caller_all_the_same() {
    use crate::command::Edit;
    use crate::snapshot::hand_over::Scene;
    for profile in FLEET_OPS {
        let mut sim = game(profile, "warpInSpeed = 900\n", false);
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
        let result = called(&sim)[0];
        let flying = |s: &Sim| s.warp_ins.contains(result);
        Scene { what: &format!("called in, {profile:?}"), units: &[result, source], state: &flying, ticks: [1, 4], after: 4 }.hand_over(sim.clone());
        let mut waiting = sim.clone();
        run_until(&mut waiting, FLIGHT_TICKS, |s| matches!(phase(s, result), Some(Phase::Holding { .. })));
        let after = ARRIVAL_HOLD as u32 + 2;
        Scene { what: &format!("waiting, {profile:?}"), units: &[result], state: &flying, ticks: [1, 3], after }.hand_over(waiting);

        let give = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Team(result, ENEMY)) };
        sim.step(&[give]);
        let at = sim.unit(result).unwrap().pos;
        assert_eq!(sim.unit(result).unwrap().owner, ENEMY, "{profile:?}: the script's side at first");
        sim.step(&[]);
        assert!(matches!(phase(&sim, result), Some(Phase::Holding { .. })), "{profile:?}: stopped, so it waits");
        run_until(&mut sim, ARRIVAL_HOLD as u32 + 2, |s| !flying(s));
        let unit = sim.unit(result).unwrap();
        assert_eq!((unit.owner, unit.pos), (OWNER, at), "{profile:?}: back with its caller, where it stopped");
        assert_eq!(sim.perceived_owner(result), Some(OWNER), "{profile:?}");
    }
}

/// A result is given to a side that has a class of its own for it: it is exchanged at once, as any other craft,
/// and its flight ends with it, so it stays with that side. Without such a class it goes to its caller.
#[test]
fn a_result_exchanged_for_its_new_sides_class_stays_with_that_side() {
    use crate::command::Edit;
    let given = content(Profile::Fo4, "warpInSpeed = 900\n", false);
    let mut db = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features()).unit(ship("wi_called_x"));
    for weapon in given.weapons() {
        db = db.weapon(weapon.clone());
    }
    for unit in given.units() {
        db = db.unit(unit.clone());
    }
    let db = Arc::new(db.build().unwrap().with_owner_suffixes(&[("other".into(), "_x".into())]));
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: n(-EDGE), y: n(-500), z: n(-EDGE) }, Vec3 { x: n(EDGE), y: n(500), z: n(EDGE) });
    for (race, class, side) in [("other", "wi_called_x", ENEMY), ("test", "wi_called", OWNER)] {
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 7, content: db.clone(), map: Arc::new(map.clone()),
            players: vec![
                PlayerSetup { id: OWNER, team: TeamId(1), race: "test".into(), control: Control::Human },
                PlayerSetup { id: ENEMY, team: TeamId(2), race: race.into(), control: Control::Idle },
            ],
            options: GameOptions::default(),
        });
        let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
        sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
        let result = called(&sim)[0];
        assert!(sim.warp_ins.contains(result));
        let mut commands = vec![Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Team(result, ENEMY)) }];
        for tick in 0..ARRIVAL_HOLD + 5 {
            let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap_or_else(|e| panic!("{race}, tick {tick}: {e}"));
            assert_eq!(back.step(&commands).view.digest, sim.step(&commands).view.digest, "{race}, tick {tick}");
            commands.clear();
        }
        let ship = sim.units.iter().find(|u| u.id != source).expect("still there");
        assert_eq!((ship.def, ship.owner), (db.key(class).unwrap(), side), "{race}");
        assert_eq!(sim.perceived_owner(ship.id), Some(side), "{race}");
        assert_eq!(ship.id == result, side == OWNER, "{race}: exchanged or not");
        assert!(!sim.warp_ins.contains(ship.id), "{race}: no flight left");
    }
}

/// A refused result on its way out changes sides.
#[test]
fn a_refused_result_changes_sides_as_it_leaves() {
    let mut sim = game(Profile::Fo3, "warpInSpeed = 900\n", true);
    spawn(&mut sim, "wi_called", OWNER, v(-300, -300));
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
    let result = *called(&sim).last().unwrap();
    let leaving = |s: &Sim| phase(s, result) == Some(Phase::Leaving);
    crate::snapshot::hand_over::Scene { what: "leaving", units: &[result], state: &leaving, ticks: [FLIGHT_TICKS, 5], after: 5 }.hand_over(sim);
}

/// A class that others see as neutral flies in, and is seen as neutral once it has its side. Before:
/// a save during its flight was refused.
#[test]
fn a_result_seen_as_neutral_loads_in_flight() {
    let mut db = ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features());
    let given = content(Profile::Fo4, "warpInSpeed = 900\n", false);
    for weapon in given.weapons() {
        db = db.weapon(weapon.clone());
    }
    for unit in given.units() {
        let mut unit = unit.clone();
        unit.fleet_policy.neutral_appearance = unit.odf == "wi_called";
        db = db.unit(unit);
    }
    let mut sim = game_on(Arc::new(db.build().unwrap()), 7, Control::Human);
    let source = spawn(&mut sim, "wi_caller", OWNER, v(0, 0));
    sim.step(&[call_in(source, Target::Point(v(300, 300)))]);
    let result = called(&sim)[0];
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads in flight");
    for s in [&mut sim, &mut back] {
        run_until(s, FLIGHT_TICKS, |s| !s.warp_ins.contains(result));
        assert_eq!((s.unit(result).unwrap().owner, s.perceived_owner(result)), (OWNER, Some(NEUTRAL)));
    }
    assert_eq!(back.digest(), sim.digest());
    Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads after it");
}
