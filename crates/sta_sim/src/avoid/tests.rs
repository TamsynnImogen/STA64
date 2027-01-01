use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::ZERO,
        z: Fixed::from_int(z),
    }
}

/// Fake content with bodies: cruiser circle 100 (body 75), moon 400 (body
/// 300, a planet-class resource with no node), station 200 (body 150).
fn content() -> Arc<ContentDb> {
    content_with(|_| {})
}

/// [`content`] with `tweak` applied to every definition.
fn content_with(tweak: impl Fn(&mut sta_content::UnitDef)) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder()
        .profile(fake.profile())
        .features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        u.radius = Fixed::from_int(match u.odf.as_str() {
            "fx_cruiser" => 100,
            "fx_moon" => 400,
            "fx_station" => 200,
            _ => 0,
        });
        tweak(&mut u);
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

fn sim(regions: Vec<Region>) -> Sim {
    sim_with(regions, content())
}

fn sim_with(regions: Vec<Region>, content: Arc<ContentDb>) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    let seat = |id| PlayerSetup {
        id: PlayerId(id),
        team: TeamId(id),
        race: "fx".into(),
        control: Control::Idle,
    };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(map),
        content,
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    })
}

fn put(sim: &mut Sim, odf: &str, owner: u8, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, PlayerId(owner), at, (Fixed::ZERO, Fixed::ONE))
        .unwrap()
}

fn go(sim: &mut Sim, owner: u8, ids: &[EntityId], to: Vec3) {
    let kind = CommandKind::Order(Order::Move {
        units: ids.to_vec(),
        to,
        queue: false,
        mode: None,
    });
    sim.step(&[Command {
        player: PlayerId(owner),
        seq: 0,
        kind,
    }]);
}

fn gap(a: Vec3, b: Vec3) -> f64 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt().to_f32() as f64
}

/// Overlap allowed between two bodies (units): a tenth of the radii's sum.
const TOLERANCE: f64 = 15.0;

fn crossing(owner_b: u8) -> f64 {
    let mut sim = sim(Vec::new());
    let zs = [-200, 0, 200];
    let a: Vec<_> = zs
        .iter()
        .map(|&z| put(&mut sim, "fx_cruiser", 1, v(-1500, z)))
        .collect();
    let b: Vec<_> = zs
        .iter()
        .map(|&x| put(&mut sim, "fx_cruiser", owner_b, v(x, -1500)))
        .collect();
    for (i, id) in a.iter().enumerate() {
        go(&mut sim, 1, &[*id], v(1500, zs[i]));
    }
    for (i, id) in b.iter().enumerate() {
        go(&mut sim, owner_b, &[*id], v(zs[i], 1500));
    }
    let all: Vec<_> = a.iter().chain(&b).copied().collect();
    let mut worst = 0.0f64;
    for _ in 0..1800 {
        sim.step(&[]);
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                if let (Some(p), Some(q)) = (sim.unit(*x), sim.unit(*y)) {
                    worst = worst.max(150.0 - gap(p.pos, q.pos));
                }
            }
        }
    }
    // Everyone made it to its own point.
    for (i, id) in a.iter().enumerate() {
        let at = sim.unit(*id).unwrap().pos;
        assert!(gap(at, v(1500, zs[i])) < 10.0, "{at:?}");
    }
    worst
}

#[test]
fn groups_crossing_do_not_overlap_beyond_tolerance() {
    let own = crossing(1);
    let enemy = crossing(2);
    assert!(own <= TOLERANCE, "own groups overlapped by {own}");
    assert!(enemy <= TOLERANCE, "enemy groups overlapped by {enemy}");
}

#[test]
fn a_ship_touching_a_large_station_can_leave_on_a_grazing_course() {
    let db = content_with(|u| {
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(400);
        }
    });
    // The 300-unit station and 75-unit ship start exactly in contact.
    // A small inward component requires a detour before the ship can pass.
    for side in [-1, 1] {
        let mut sim = sim_with(Vec::new(), db.clone());
        let centre = v(0, 0);
        put(&mut sim, "fx_station", 0, centre);
        let ship = put(&mut sim, "fx_cruiser", 1, v(-375, 0));
        let goal = v(-330, side * 850);
        go(&mut sim, 1, &[ship], goal);
        for _ in 0..1200 {
            let pos = sim.unit(ship).unwrap().pos;
            assert!(gap(pos, centre) >= 375.0 - TOLERANCE);
            if gap(pos, goal) < 1.0 {
                break;
            }
            sim.step(&[]);
        }
        let end = sim.unit(ship).unwrap().pos;
        assert!(gap(end, goal) < 1.0, "stalled at {end:?} going to {goal:?}");
    }
}

#[test]
fn a_ship_ordered_through_a_planet_flies_round_it() {
    let mut sim = sim(Vec::new());
    let planet = put(&mut sim, "fx_moon", 0, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(0, -1500));
    go(&mut sim, 1, &[ship], v(0, 1500));
    let mut closest = f64::MAX;
    for _ in 0..2400 {
        sim.step(&[]);
        closest = closest.min(gap(
            sim.unit(ship).unwrap().pos,
            sim.unit(planet).unwrap().pos,
        ));
    }
    assert!(closest >= 300.0 + 75.0 - TOLERANCE, "came within {closest}");
    assert!(
        gap(sim.unit(ship).unwrap().pos, v(0, 1500)) < 1.0,
        "ended at {:?}",
        sim.unit(ship).unwrap().pos
    );
}

#[test]
fn a_ship_ordered_through_an_asteroid_field_flies_round_it() {
    let shape = RegionShape::Sphere {
        centre: v(0, 1500),
        radius: Fixed::from_int(300),
    };
    let field = Region {
        kind: RegionKind::AsteroidField,
        odf: "fx_asteroids".into(),
        shape,
    };
    let mut sim = sim(vec![field]);
    let ship = put(&mut sim, "fx_cruiser", 1, v(0, 0));
    go(&mut sim, 1, &[ship], v(0, 3000));
    let mut closest = f64::MAX;
    for _ in 0..2400 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, v(0, 1500)));
    }
    assert!(closest >= 300.0 + 75.0 - TOLERANCE, "came within {closest}");
    assert!(gap(sim.unit(ship).unwrap().pos, v(0, 3000)) < 1.0);
}

#[test]
fn a_destination_inside_a_planet_ends_at_its_edge() {
    let mut sim = sim(Vec::new());
    put(&mut sim, "fx_moon", 0, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(-1500, 0));
    go(&mut sim, 1, &[ship], v(50, 0));
    for _ in 0..1200 {
        sim.step(&[]);
    }
    let d = gap(sim.unit(ship).unwrap().pos, v(0, 0));
    assert!((370.0..=400.0).contains(&d), "stopped {d} from the centre");
    assert_eq!(sim.unit(ship).unwrap().speed, Fixed::ZERO);
}

#[test]
fn ships_route_around_stations_regardless_of_owner() {
    for station_owner in [1, 2] {
        let mut sim = sim(Vec::new());
        let s = put(&mut sim, "fx_station", station_owner, v(0, 0));
        let ship = put(&mut sim, "fx_cruiser", 1, v(0, -1000));
        go(&mut sim, 1, &[ship], v(0, 1000));
        let mut closest = f64::MAX;
        for _ in 0..1200 {
            sim.step(&[]);
            closest = closest.min(gap(sim.unit(ship).unwrap().pos, v(0, 0)));
        }
        assert_eq!(sim.unit(s).unwrap().pos, v(0, 0), "stations never move");
        assert!(closest >= 225.0 - TOLERANCE, "closest {closest}");
        assert!(gap(sim.unit(ship).unwrap().pos, v(0, 1000)) < 1.0);
    }
}

#[test]
fn a_single_fast_movement_step_cannot_cross_a_station() {
    let mut sim = sim(Vec::new());
    put(&mut sim, "fx_station", 1, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(0, -300));
    let unit = sim.units.get_mut(ship).unwrap();
    unit.stats.max_speed = Fixed::from_int(30_000);
    unit.speed = unit.stats.max_speed;
    unit.target = Some(v(0, 650));

    // Exercise the actual motion even when a steering aim still points
    // through a station, as can happen after overshooting or during warp.
    let obstacles = sim.obstacles();
    sim.step_kinematics(&[], &[], &[], &obstacles);
    let unit = sim.unit(ship).unwrap();
    assert!((Fixed::from_f64(-225.01)..=Fixed::from_int(-225)).contains(&unit.pos.z), "stopped at z={:?}", unit.pos.z);
    assert_eq!(unit.target, Some(v(0, 650)));
}

// A craft confined to the map (Fleet Operations' `forceOntoMap`) that rests
// against one of the border asteroid fields used to be held still with its
// order kept: the field counted as "on the leg" although the leg led away from
// it, and when no checked detour existed `steer_around` froze the craft, so
// every later order was accepted and never moved. Authored layout, no game data.

fn fo4_content() -> Arc<ContentDb> {
    let mut craft = sta_content::UnitDef::new("craft", "craft");
    craft.hull = Fixed::from_int(100);
    craft.radius = Fixed::from_int(100);
    // Invented slow-turning craft. Its short arrival radius leaves room
    // to exercise the escape leg while the hull touches the field.
    craft.movement = sta_content::MoveStats::from_f32(152.0, 0.625, 0.15625, 0.375, 1.0);
    craft.movement.too_close_to_turn = Fixed::from_int(96);
    craft.movement.path_lead = Fixed::from_int(256);
    craft.movement.turn_control_angle = Fixed::from_int(24);
    craft.movement.forward_control_distance = Fixed::from_int(64);
    Arc::new(
        ContentDb::builder()
            .profile(sta_content::Profile::Fo4)
            .unit(craft)
            .build()
            .unwrap(),
    )
}

fn field(x: i32, z: i32) -> Region {
    Region {
        kind: RegionKind::AsteroidField,
        odf: "fx_rockwall".into(),
        shape: RegionShape::Sphere {
            centre: v(x, z),
            radius: Fixed::from_int(400),
        },
    }
}

/// A ring of overlapping fields round the east edge of a 6200-unit map.
fn confined_sim(extra: Vec<Region>) -> Sim {
    let mut map = MapDef::empty();
    map.bounds = (v(100, 100), v(6300, 6300));
    map.bounds.0.y = Fixed::from_int(-10);
    map.bounds.1.y = Fixed::from_int(10);
    map.regions = vec![field(4590, 2541), field(4530, 2009), field(4049, 1756)];
    map.regions.extend(extra);
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: fo4_content(),
        players: vec![PlayerSetup {
            id: PlayerId(1),
            team: TeamId(1),
            race: "fx".into(),
            control: Control::Idle,
        }],
        options: GameOptions::default(),
    })
}

#[test]
fn a_confined_craft_resting_on_a_border_field_leaves_it() {
    let mut sim = confined_sim(Vec::new());
    // Resting at contact distance (400 + 75) from the first field.
    let id = put(&mut sim, "craft", 1, v(4159, 2354));
    assert_eq!(sim.force_onto_map(id), Some(true));
    let start = sim.unit(id).unwrap().pos;
    go(&mut sim, 1, &[id], v(3799, 2921));
    for _ in 0..600 {
        sim.step(&[]);
    }
    let end = sim.unit(id).unwrap();
    assert!(
        gap(start, end.pos) > 100.0 || end.target.is_none(),
        "frozen at {:?} with order {:?}",
        end.pos,
        end.target
    );
    assert!(gap(end.pos, v(3799, 2921)) < 60.0, "ended at {:?}", end.pos);
}

/// Fly a craft from rest at 131 distances round a large field to the far side, with `legs` queued
/// behind that. Each tick the way it is given must keep clear of the field, and the craft must have
/// a way, stay out of the field and on one side. The ticks each flight took to `reach` of the target.
fn flights_round_a_field(legs: &[Vec3], reach: f64) -> Vec<u32> {
    let (centre, contact) = (v(2000, 3000), 475.0);
    let mut sim = confined_sim(vec![field(2000, 3000)]);
    let id = put(&mut sim, "craft", 1, v(1000, 3000));
    assert_eq!(sim.force_onto_map(id), Some(true));
    let obstacles = sim.obstacles();
    let field = obstacles.iter().find(|o| gap(o.circle.0, centre) < 1.0).unwrap().shape();
    // Off the middle, so the leg passes the centre on a clear side.
    let to = v(3000, 3150);
    let mut fly = |start: i32| {
        sim.movement.set_waypoints(id, legs.to_vec());
        let u = sim.units.get_mut(id).unwrap();
        (u.pos, u.speed, u.omega, u.heading, u.target) = (v(2000 - start, 3000), Fixed::ZERO, Fixed::ZERO, (Fixed::ONE, Fixed::ZERO), Some(to));
        for tick in 0..3000 {
            let held = sim.steer_around(&obstacles, &[], &[], &[]);
            let u = sim.unit(id).unwrap();
            let Some(aim) = u.target else { panic!("from {start}, tick {tick}: stands at {:?}", u.pos) };
            // From outside the steering margin the way it is given stays out of the field.
            if gap(u.pos, centre) >= contact + 12.0 {
                assert!(crate::boundary::contact::leg_keeps_clear(u.pos, aim, &field, Fixed::from_int(75)), "from {start}, tick {tick}: sent into the field from {:?} to {aim:?}", u.pos);
            }
            sim.step_kinematics(&[], &[], &held, &obstacles);
            sim.restore_targets(held);
            sim.push_out_of_fields();
            let u = sim.unit(id).unwrap();
            assert!(gap(u.pos, centre) >= contact - 1.0, "from {start}, tick {tick}: in the field at {:?}", u.pos);
            if (1700.0..2300.0).contains(&u.pos.x.to_f32()) {
                assert!(u.pos.z > centre.z, "from {start}, tick {tick}: changed sides at {:?}", u.pos);
            }
            if gap(u.pos, to) < reach {
                return tick;
            }
        }
        panic!("from {start}: ended at {:?}", sim.unit(id).unwrap().pos)
    };
    (476..1000).step_by(4).map(&mut fly).collect()
}

/// A craft with a large field across its leg goes round it from wherever it is, also where the way
/// to the point past the tangent point would graze the field: it never stands still for that.
#[test]
fn a_craft_going_round_a_field_never_stands_because_its_way_grazes_it() {
    flights_round_a_field(&[], 150.0);
}

/// A craft with another leg queued, which leads through the field until it is at its waypoint, goes
/// round the field as well, and no slower than one without.
#[test]
fn a_craft_with_a_leg_queued_goes_round_a_field_before_it_turns_to_that_leg() {
    // It turns to the leg a lead distance before the waypoint.
    let (alone, queued) = (flights_round_a_field(&[], 300.0), flights_round_a_field(&[v(2600, 2300)], 300.0));
    for (i, (alone, queued)) in alone.iter().zip(&queued).enumerate() {
        assert!(queued <= alone, "flight {i}: {queued} ticks with a leg queued, {alone} without");
    }
}

/// Slow ships, wider than their path lead distance is long, whose bodies push each other apart.
fn wide_ships() -> Arc<ContentDb> {
    let mut craft = sta_content::UnitDef::new("craft", "craft");
    craft.hull = Fixed::from_int(100);
    craft.radius = Fixed::from_int(300);
    craft.movement = sta_content::MoveStats::from_f32(80.0, 1.0, 1.0, 1.0, 1.0);
    craft.movement.too_close_to_turn = Fixed::from_int(50);
    craft.movement.path_lead = Fixed::from_int(150);
    Arc::new(ContentDb::builder().profile(sta_content::Profile::Sta2Classic).unit(craft).build().unwrap())
}

/// Eight wide ships on one patrol push each other off its points. Each counts a point as reached
/// from its own radius away, so the patrol goes on and no order is ended.
#[test]
fn wide_ships_on_one_patrol_do_not_jam_at_its_points() {
    let mut sim = sim_with(Vec::new(), wide_ships());
    let ids: Vec<EntityId> = (0..8).map(|i| put(&mut sim, "craft", 1, v(i % 3 * 586, -(i / 3) * 586))).collect();
    let points = vec![v(0, 1800), v(1500, 1800), v(0, 0)];
    let order = Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Patrol { units: ids.clone(), points }) };
    let mut legs = [0; 8];
    let mut last = [0; 8];
    for tick in 0..6000 {
        let out = WorldSource::step(&mut sim, if tick == 0 { std::slice::from_ref(&order) } else { &[] });
        assert!(!out.events.iter().any(|e| matches!(e, crate::SimEvent::OrderAbandoned { .. })), "tick {tick}: an order was ended");
        for (i, &id) in ids.iter().enumerate() {
            let Some(crate::orders::Job::Patrol { leg, .. }) = sim.scripted.job(id) else { panic!("tick {tick}: ship {i} has no patrol") };
            legs[i] += usize::from(*leg != last[i]);
            last[i] = *leg;
        }
    }
    assert!(legs.iter().all(|&n| n >= 3), "points passed: {legs:?}");
}

/// A wide ship turns at a waypoint from its own radius away. Where that is a sharp corner round a
/// solid, it still goes round the solid and never into it.
#[test]
fn a_wide_ship_does_not_cut_a_sharp_corner_into_a_field() {
    let mut sim = sim_with(vec![field(0, 0)], wide_ships());
    let id = put(&mut sim, "craft", 1, v(-750, -2000));
    let to = v(750, -1500);
    // Up one side of the field, then back down on the other: the last leg crosses it.
    for (seq, to) in [v(-700, 700), to].into_iter().enumerate() {
        let kind = CommandKind::Order(Order::Move { units: vec![id], to, queue: seq > 0, mode: None });
        sim.step(&[Command { player: PlayerId(1), seq: seq as u32, kind }]);
    }
    for tick in 0..6000 {
        sim.step(&[]);
        let u = sim.unit(id).unwrap();
        // The field's radius and the body: three quarters of the ship's own.
        assert!(gap(u.pos, v(0, 0)) >= 625.0 - 1.0, "tick {tick}: in the field at {:?}", u.pos);
        if u.target.is_none() {
            assert!(gap(u.pos, to) < 60.0, "ended at {:?}", u.pos);
            return;
        }
    }
    panic!("stands at {:?}", sim.unit(id).unwrap().pos);
}

/// Order a craft that stops far from its point (`tooCloseToTurn` above the rigs' reach) to a point
/// at the edge of a field from (`from`, 3000), with `legs` queued behind it, or as an attacker. Its speed when the point counted as reached.
fn speed_at_a_point_at_a_field(from: i32, legs: &[Vec3], attacks: bool) -> f64 {
    let mut sim = confined_sim(vec![field(2000, 3000)]);
    let id = put(&mut sim, "craft", 1, v(from, 3000));
    assert_eq!(sim.force_onto_map(id), Some(true));
    let obstacles = sim.obstacles();
    sim.movement.set_waypoints(id, legs.to_vec());
    if attacks {
        let enemy = put(&mut sim, "craft", 1, v(2000, 4500));
        sim.weapons.set_attack(id, enemy);
        assert_eq!(sim.weapons.attack_of(id), Some(enemy));
    }
    let u = sim.units.get_mut(id).unwrap();
    u.stats.too_close_to_turn = Fixed::from_int(200);
    // It turns fast, so the rigs' reach is short: shorter than where it is slow enough to stop.
    u.stats.turn_omega = Fixed::from_int(2);
    assert!(crate::production::deploy_reach(&u.stats, crate::kinematics::Model::Smooth) < Fixed::from_int(20));
    // Clear of the hull (475 from the centre), within the steering margin of it.
    (u.heading, u.target) = ((Fixed::ONE, Fixed::ZERO), Some(v(1519, 3000)));
    for _ in 0..1000 {
        let held = sim.steer_around(&obstacles, &[], &[], &[]);
        let u = sim.unit(id).unwrap();
        if u.target.is_none() {
            return f64::from(u.speed.to_f32());
        }
        sim.step_kinematics(&[], &[], &held, &obstacles);
        sim.restore_targets(held);
    }
    panic!("stands at {:?} with its order kept", sim.unit(id).unwrap().pos)
}

/// The flight model stops a craft within `tooCloseToTurn` of its point once it is below half its
/// combat speed; at the edge of a solid that is an arrival as well, and no sooner.
#[test]
fn a_craft_that_stops_short_of_a_point_at_a_field_has_arrived() {
    assert!(speed_at_a_point_at_a_field(600, &[], false) < 76.0);
    // At rest and already that near: the model does not move it at all.
    assert_eq!(speed_at_a_point_at_a_field(1400, &[], false), 0.0);
}

/// A waypoint at the edge of a solid is flown through at cruise speed, like any other.
#[test]
fn a_waypoint_at_a_field_is_flown_through() {
    assert!(speed_at_a_point_at_a_field(600, &[v(1500, 4500)], false) > 140.0);
}

/// The queued legs of an attacker wait for the end of its attack: it flies on to its approach point.
#[test]
fn an_attacker_with_legs_queued_does_not_pass_its_approach_point() {
    assert!(speed_at_a_point_at_a_field(600, &[v(1500, 4500)], true) < 76.0);
}

/// In open space too: an attacker does not turn to a queued leg near its approach point, it flies
/// straight there and stops.
#[test]
fn an_attacker_with_legs_queued_stops_at_its_approach_point() {
    let mut sim = sim_with(Vec::new(), wide_ships());
    let id = put(&mut sim, "craft", 1, v(0, 0));
    let enemy = put(&mut sim, "craft", 1, v(3000, 0));
    sim.movement.set_waypoints(id, vec![v(1500, 3000)]);
    sim.weapons.set_attack(id, enemy);
    let point = v(1500, 0);
    let u = sim.units.get_mut(id).unwrap();
    (u.heading, u.target) = ((Fixed::ONE, Fixed::ZERO), Some(point));
    for tick in 0..2000 {
        sim.step_kinematics(&[], &[], &[], &[]);
        let u = sim.unit(id).unwrap();
        assert!(u.pos.z.abs() < Fixed::from_int(5), "tick {tick}: turned to its queued leg at {:?}", u.pos);
    }
    let u = sim.unit(id).unwrap();
    assert!(gap(u.pos, point) <= 60.0 && u.speed < Fixed::ONE, "at {:?}, speed {:?}", u.pos, u.speed);
}

/// Whatever a player orders across and into a field of obstacles, the order
/// ends (arrival, or the sim ending it) within a bound: a craft never keeps a
/// move order it makes no progress on. Own deterministic generator, so the
/// layout and orders are the same on every run.
#[test]
fn random_orders_across_a_field_of_obstacles_always_end() {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 33) as i32 % n
    };
    // A ring of fields round the map (16 at 2900 from its middle) and some
    // scattered ones, with passable gaps between all of them.
    let regions: Vec<Region> = [(6100, 3200), (5879, 4310), (5251, 5251), (4310, 5879), (3200, 6100), (2090, 5879), (1149, 5251), (521, 4310), (300, 3200), (521, 2090), (1149, 1149), (2090, 521), (3200, 300), (4310, 521), (5251, 1149), (5879, 2090), (2000, 2000), (4400, 4300), (1800, 4300), (4300, 1700)]
        .into_iter()
        .map(|(x, z)| field(x, z))
        .collect();
    for confined in [true, false] {
        let mut sim = confined_sim(Vec::new());
        sim.regions = regions.clone();
        let id = put(&mut sim, "craft", 1, v(3200, 3200));
        if !confined {
            sim.step(&[Command {
                player: PlayerId::SCRIPT,
                seq: 0,
                kind: CommandKind::Edit(crate::command::Edit::ForceOntoMap { id, enabled: false }),
            }]);
        }
        for order in 0..40 {
            // Targets anywhere in the map, inside fields and just past their
            // edges as well (a destination the craft cannot settle on ends by
            // the stuck-order watch).
            let to = v(150 + next(6000), 150 + next(6000));
            go(&mut sim, 1, &[id], to);
            let mut ticks = 0;
            while sim.unit(id).unwrap().target.is_some() && ticks < 12_000 {
                sim.step(&[]);
                ticks += 1;
                            }
            let u = sim.unit(id).unwrap();
            assert!(
                u.target.is_none(),
                "confined={confined} order {order} to {:?} still alive at {:?} after {ticks} ticks",
                to,
                u.pos
            );
        }
    }
}

fn overlapping_pair(prevention: bool) -> f64 {
    let mut sim = sim(Vec::new());
    let a = put(&mut sim, "fx_cruiser", 1, v(0, 0));
    let b = put(&mut sim, "fx_cruiser", 1, v(20, 0));
    if !prevention {
        let c = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::MissionSwitch(crate::command::MissionSwitch::CollisionPrevention, false)) };
        sim.step(&[c]);
    }
    for _ in 0..120 {
        sim.step(&[]);
    }
    gap(sim.unit(a).unwrap().pos, sim.unit(b).unwrap().pos)
}

#[test]
fn collision_prevention_off_leaves_craft_overlapped() {
    // LUA-41: authored numbers; two idle cruisers (bodies 75) 20 apart.
    assert!(overlapping_pair(true) > 140.0, "control: pushed apart");
    assert!(overlapping_pair(false) < 21.0, "pushed apart with prevention off");
}

#[test]
fn collision_prevention_off_still_pushes_a_craft_out_of_a_solid() {
    let mut sim = sim(Vec::new());
    let planet = put(&mut sim, "fx_moon", 0, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(50, 0));
    let c = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(crate::command::Edit::MissionSwitch(crate::command::MissionSwitch::CollisionPrevention, false)) };
    sim.step(&[c]);
    for _ in 0..60 {
        sim.step(&[]);
    }
    assert!(gap(sim.unit(ship).unwrap().pos, sim.unit(planet).unwrap().pos) >= 375.0 - TOLERANCE);
}

/// #1598: a planet whose definition carries a resource node is still a planet.
fn with_node(class: &str) -> Arc<ContentDb> {
    content_with(|u| {
        if u.odf == "fx_moon" {
            u.class = sta_content::ClassLabel(class.into());
            u.resource = Some(1);
        }
    })
}

fn closest_pass(content: Arc<ContentDb>) -> f64 {
    let mut sim = sim_with(Vec::new(), content);
    let planet = put(&mut sim, "fx_moon", 0, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(0, -1500));
    go(&mut sim, 1, &[ship], v(0, 1500));
    let mut closest = f64::MAX;
    for _ in 0..2400 {
        sim.step(&[]);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, sim.unit(planet).unwrap().pos));
    }
    closest
}

#[test]
fn a_planet_with_a_resource_node_still_keeps_ships_out() {
    let closest = closest_pass(with_node("planet"));
    assert!(closest >= 300.0 + 75.0 - TOLERANCE, "came within {closest}");
}

#[test]
fn a_mining_node_moon_stays_non_solid() {
    let closest = closest_pass(with_node("moon"));
    assert!(closest < 100.0, "a moon node blocked the way at {closest}");
}

/// #1598: orders at impulse and at warp, to a point inside a planet and straight through one,
/// leave the craft outside the planet's solid (its definition carries a resource node).
fn warp_to(sim: &mut Sim, ids: &[EntityId], to: Vec3) {
    sim.step(&[Command {
        player: PlayerId(1),
        seq: 0,
        kind: CommandKind::Order(Order::MoveWarp { units: ids.to_vec(), to, queue: false, mode: None }),
    }]);
}

fn ends_clear_of_planet(warp: bool, to: Vec3) -> f64 {
    let content = content_with(|u| {
        if u.odf == "fx_moon" {
            u.class = sta_content::ClassLabel("planet".into());
            u.resource = Some(1);
        }
        if u.odf == "fx_cruiser" {
            u.movement.warp_speed = Fixed::from_int(400);
        }
    });
    let mut sim = sim_with(Vec::new(), content);
    let planet = put(&mut sim, "fx_moon", 0, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(0, -4000));
    let mut warped = false;
    if warp {
        warp_to(&mut sim, &[ship], to);
    } else {
        go(&mut sim, 1, &[ship], to);
    }
    let mut closest = f64::MAX;
    for _ in 0..3600 {
        sim.step(&[]);
        warped |= sim.approach_warp.contains(ship);
        closest = closest.min(gap(sim.unit(ship).unwrap().pos, sim.unit(planet).unwrap().pos));
    }
    assert_eq!(warped, warp, "the craft's warp state does not match the order");
    let end = gap(sim.unit(ship).unwrap().pos, sim.unit(planet).unwrap().pos);
    assert!(end >= 300.0 + 75.0 - TOLERANCE, "ended {end} from the planet's centre (warp: {warp})");
    closest
}

#[test]
fn a_move_to_a_point_inside_a_planet_ends_outside_it_at_impulse_and_warp() {
    for warp in [false, true] {
        ends_clear_of_planet(warp, v(0, 0));
        ends_clear_of_planet(warp, v(0, 100));
    }
}

#[test]
fn a_move_through_a_planet_never_enters_it_at_impulse_and_warp() {
    for warp in [false, true] {
        let closest = ends_clear_of_planet(warp, v(0, 4000));
        assert!(closest >= 300.0 + 75.0 - TOLERANCE, "came within {closest} (warp: {warp})");
    }
}

// With station rotation on, a station is a box obstacle (#1655). Leg steering
// used to go round the box's bounding circle: two long boxes with a wide gap
// but overlapping circles trapped a craft between them in an endless loop
// (#1865). Invented layout: two 1200 x 120 boxes, 480 apart, under the Fo4
// profile (station rotation and the Armada II family flight model, as in play).

fn box_content() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let profile = sta_content::Profile::Fo4;
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        u.radius = Fixed::from_int(match u.odf.as_str() {
            "fx_cruiser" => 100,
            "fx_station" => 200,
            _ => 0,
        });
        if u.odf == "fx_station" {
            u.scale = Fixed::ONE;
            u.repair_bounds = Some(sta_content::repair_geometry::RepairBounds {
                min: Vec3::from_f32([-600.0, -50.0, -60.0]),
                max: Vec3::from_f32([600.0, 50.0, 60.0]),
            });
        }
        b = b.unit(u);
    }
    let base = b.build().unwrap();
    let rules = base.rules().clone().with_a2fo_station_rotation(true);
    Arc::new(base.with_rules(rules))
}

fn box_pair() -> Sim {
    let mut sim = sim_with(Vec::new(), box_content());
    put(&mut sim, "fx_station", 1, v(0, -300));
    put(&mut sim, "fx_station", 1, v(0, 300));
    sim
}

#[test]
fn a_ship_between_two_station_boxes_with_overlapping_circles_crosses_the_gap() {
    let mut sim = box_pair();
    let boxes: Vec<_> = sim.obstacles().into_iter().map(|o| o.solid).collect();
    assert!(boxes.iter().all(|s| matches!(s, crate::spatial::Solid::Box { .. })));
    let ship = put(&mut sim, "fx_cruiser", 1, v(-500, 0));
    go(&mut sim, 1, &[ship], v(900, 0));
    for _ in 0..600 {
        sim.step(&[]);
    }
    let u = sim.unit(ship).unwrap();
    assert!(u.target.is_none() && gap(u.pos, v(900, 0)) < 25.0, "ended at {:?}, target {:?}", u.pos, u.target);
}

#[test]
fn a_leg_that_truly_crosses_a_station_box_goes_round_it() {
    let mut sim = box_pair();
    let ship = put(&mut sim, "fx_cruiser", 1, v(0, -1000));
    go(&mut sim, 1, &[ship], v(0, 1000));
    for _ in 0..2400 {
        sim.step(&[]);
        let p = sim.unit(ship).unwrap().pos;
        for zc in [-300, 300] {
            let inside = p.x.abs() < Fixed::from_int(600 + 75 - 15) && (p.z - Fixed::from_int(zc)).abs() < Fixed::from_int(60 + 75 - 15);
            assert!(!inside, "inside a box at {p:?}");
        }
    }
    let u = sim.unit(ship).unwrap();
    assert!(u.target.is_none() && gap(u.pos, v(0, 1000)) < 25.0, "ended at {:?}, target {:?}", u.pos, u.target);
}

#[test]
fn a_craft_resting_against_a_box_is_still_blocked_by_a_leg_through_it() {
    let (min, max) = (Vec3::from_f32([-600.0, -50.0, -60.0]), Vec3::from_f32([600.0, 50.0, 60.0]));
    let grow = Fixed::from_int(81);
    // 75 from the south face: inside the grown box, as separation leaves a
    // craft of radius 75 that was pushed against it.
    let p = v(0, -135);
    let north = (Fixed::ZERO, Fixed::ONE);
    assert!(super::leg_hits_box(p, v(0, 400), north, min, max, grow), "through the box");
    assert!(!super::leg_hits_box(p, v(0, -600), (Fixed::ZERO, -Fixed::ONE), min, max, grow), "away from it");
    assert!(!super::leg_hits_box(p, v(900, -135), (Fixed::ONE, Fixed::ZERO), min, max, grow), "along the face");
    // Inside the box itself: separation moves it out, steering does not hold it.
    assert!(!super::leg_hits_box(v(0, -30), v(0, 400), north, min, max, grow));
}

/// [`content`] under `profile`, plus an `avoidMe = 1` prop and a latinum field (radius 200 each).
fn fixtures_under(profile: sta_content::Profile) -> Arc<ContentDb> {
    let base = content();
    let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    let mut prop = sta_content::UnitDef::new("fx_rock", "terrain_obj");
    prop.radius = Fixed::from_int(200);
    prop.avoid_me = true;
    let mut field = sta_content::UnitDef::new("fx_field", "latinum");
    field.radius = Fixed::from_int(200);
    Arc::new(b.unit(prop).unit(field).build().unwrap())
}

/// Which of the prop, the latinum field and the planet `fx_moon` are solids under `profile`.
fn solids_under(profile: sta_content::Profile) -> [bool; 3] {
    let mut sim = sim_with(Vec::new(), fixtures_under(profile));
    let ids = [put(&mut sim, "fx_rock", 0, v(0, 0)), put(&mut sim, "fx_field", 0, v(2000, 0)), put(&mut sim, "fx_moon", 0, v(-2000, 0))];
    let planned = sim.obstacles_with_planner_bounds(true);
    let solid = |id| sim.obstacles().iter().chain(&planned).any(|o| o.source == Some(id));
    ids.map(solid)
}

/// The Armada II family reads `avoidMe` for craft only, so a prop is never solid by it, and a latinum
/// field is in no planner and pushes nobody (read from the executables, static). The planet still is.
#[test]
fn avoid_me_props_and_latinum_fields_are_not_solid_in_the_armada_two_family() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(solids_under(profile), [false, false, true], "{profile:?}");
    }
    // Native keeps the prop rule and follows the Armada II family for latinum fields. Armada I
    // has no latinum class: a def with that label keeps STA64's resource rule there.
    assert_eq!(solids_under(Profile::Native), [true, false, true]);
    assert_eq!(solids_under(Profile::Sta1Classic), [true, true, true]);
}

// Station shield outlines (Armada II family). Invented station: model circle 200 (sphere body
// 150 round the model origin), shield semi-axes 300 along the model's x and 120 along its z,
// centred 100 units along the model's x from its origin. Cruiser body 75.

fn outline_content(profile: sta_content::Profile) -> Arc<ContentDb> {
    let base = content();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.shield_geometry = Some(sta_content::def::ShieldGeometry {
                centre: Vec3::from_f32([100.0, 0.0, 0.0]),
                axes: Vec3::from_f32([300.0, 80.0, 120.0]),
            });
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// Where separation leaves a resting cruiser set down at `at` beside a station at the origin
/// facing `heading`.
fn rest_beside_station(profile: sta_content::Profile, heading: (Fixed, Fixed), at: Vec3) -> Vec3 {
    let mut sim = sim_with(Vec::new(), outline_content(profile));
    let key = sim.content().unwrap().key("fx_station").unwrap();
    sim.spawn_def(key, PlayerId(1), v(0, 0), heading).unwrap();
    let ship = put(&mut sim, "fx_cruiser", 2, at);
    sim.separate_units();
    sim.unit(ship).unwrap().pos
}

fn near(p: Vec3, x: f64, z: f64) -> bool {
    (p.x.to_f32() as f64 - x).abs() < 0.01 && (p.z.to_f32() as f64 - z).abs() < 0.01
}

/// Contact is the outline grown by the body, from the outline's own centre (off the model
/// origin), along both semi-axes, in every Armada II family profile.
#[test]
fn a_craft_rests_against_a_stations_shield_outline_in_the_armada_two_family() {
    use sta_content::Profile;
    let ahead = (Fixed::ZERO, Fixed::ONE);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        // Along the long semi-axis, both sides of the off-centre outline.
        let p = rest_beside_station(profile, ahead, v(150, 0));
        assert!(near(p, 475.0, 0.0), "{profile:?}: +x at {p:?}");
        let p = rest_beside_station(profile, ahead, v(50, 0));
        assert!(near(p, -275.0, 0.0), "{profile:?}: -x at {p:?}");
        // Along the short one.
        let p = rest_beside_station(profile, ahead, v(100, 30));
        assert!(near(p, 100.0, 195.0), "{profile:?}: +z at {p:?}");
        // Outside the outline grown by the body nothing moves, though the old circle round
        // the model origin would have reached it.
        let p = rest_beside_station(profile, ahead, v(-100, 180));
        assert!(near(p, -100.0, 180.0), "{profile:?}: clear at {p:?}");
    }
}

/// The outline turns with the station: facing +x, the model's x runs along the world's -z.
#[test]
fn a_stations_shield_outline_turns_with_it() {
    let east = (Fixed::ONE, Fixed::ZERO);
    let p = rest_beside_station(sta_content::Profile::Fo4, east, v(0, -150));
    assert!(near(p, 0.0, -475.0), "at {p:?}");
    let p = rest_beside_station(sta_content::Profile::Fo4, east, v(30, -100));
    assert!(near(p, 195.0, -100.0), "at {p:?}");
}

/// Armada I and Native keep the circle round the model origin (three quarters of the model
/// circle) whatever shield the model has.
#[test]
fn armada_one_and_native_stations_keep_their_circle() {
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let p = rest_beside_station(profile, (Fixed::ZERO, Fixed::ONE), v(150, 0));
        assert!(near(p, 225.0, 0.0), "{profile:?} at {p:?}");
        let p = rest_beside_station(profile, (Fixed::ZERO, Fixed::ONE), v(-100, 180));
        assert!(gap(p, v(0, 0)) >= 224.99, "{profile:?} at {p:?}");
    }
}

/// A craft ordered straight through the station steers round its outline and never enters it.
#[test]
fn a_ship_ordered_through_a_stations_outline_goes_round_it() {
    let mut sim = sim_with(Vec::new(), outline_content(sta_content::Profile::Sta2Classic));
    put(&mut sim, "fx_station", 1, v(0, 0));
    let ship = put(&mut sim, "fx_cruiser", 1, v(100, -900));
    go(&mut sim, 1, &[ship], v(100, 900));
    let inside = |p: Vec3| {
        let (x, z) = ((p.x.to_f32() - 100.0) / (300.0 + 75.0 - 15.0), p.z.to_f32() / (120.0 + 75.0 - 15.0));
        x * x + z * z < 1.0
    };
    for _ in 0..2400 {
        sim.step(&[]);
        let p = sim.unit(ship).unwrap().pos;
        assert!(!inside(p), "inside the outline at {p:?}");
    }
    let u = sim.unit(ship).unwrap();
    assert!(u.target.is_none() && gap(u.pos, v(100, 900)) < 25.0, "ended at {:?}, target {:?}", u.pos, u.target);
}

/// Pinned: a craft ordered through a stock Armada II station's shield outline and one placed
/// inside it off its axes, a few hundred ticks. Any change to the outline's contact, push, leg
/// tests or detours moves this digest; update it only for a deliberate rule change.
#[test]
fn the_shield_outline_scenario_keeps_its_digest() {
    const OUTLINE_DIGEST: u64 = 0xf883_7062_9bbb_43e8;
    let mut sim = sim_with(Vec::new(), outline_content(sta_content::Profile::Sta2Classic));
    put(&mut sim, "fx_station", 1, v(0, 0));
    let through = put(&mut sim, "fx_cruiser", 1, v(100, -900));
    put(&mut sim, "fx_cruiser", 1, v(300, 90));
    go(&mut sim, 1, &[through], v(150, 900));
    for _ in 0..900 {
        sim.step(&[]);
    }
    assert_eq!(sim.digest(), OUTLINE_DIGEST, "{:#018x}", sim.digest());
}

/// The Armada II family's push off a planet counts height on the deep map depth only: a cruiser
/// (body 75) 400 above a moon (body 300) is outside its sphere, so it stays where it is; on the other
/// depths and in other profiles the push is flat and moves it out sideways all the same.
#[test]
fn the_push_off_a_planet_counts_height_on_the_deep_map_depth_only() {
    use sta_content::{MapDepth, Profile};
    let run = |profile: Profile, depth: MapDepth, y: i32| {
        let fake = sta_content::fake::db();
        let mut b = ContentDb::builder().profile(profile).features(profile.features());
        for w in fake.weapons() {
            b = b.weapon(w.clone());
        }
        for u in fake.units() {
            let mut u = u.clone();
            u.radius = Fixed::from_int(match u.odf.as_str() { "fx_cruiser" => 100, "fx_moon" => 400, _ => 0 });
            b = b.unit(u);
        }
        let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3,
            map: Arc::new(MapDef::empty()),
            content: Arc::new(b.build().unwrap()),
            players: vec![seat(1), seat(2)],
            options: GameOptions { map_depth: depth, ..GameOptions::default() },
        });
        let planet = put(&mut sim, "fx_moon", 0, v(0, 0));
        let ship = put(&mut sim, "fx_cruiser", 1, Vec3 { y: Fixed::from_int(y), ..v(50, 0) });
        for _ in 0..30 {
            sim.step(&[]);
        }
        let (s, p) = (sim.unit(ship).unwrap().pos, sim.unit(planet).unwrap().pos);
        let d = |a: Fixed, b: Fixed| (a - b).to_f32() as f64;
        let (dx, dy, dz) = (s.x - p.x, s.y - p.y, s.z - p.z);
        (d(s.x, p.x), d(s.y, p.y), (dx * dx + dy * dy + dz * dz).sqrt().to_f32() as f64)
    };
    // Deep, above the sphere's reach: untouched.
    let (x, y, _) = run(Profile::Sta2Classic, MapDepth::Deep, 400);
    assert!((x - 50.0).abs() < 0.01 && (y - 400.0).abs() < 0.01, "deep, clear above: stays at x {x} y {y}");
    // Deep, inside the sphere: pushed out along the line between the centres, upward too.
    let (_, y, dist) = run(Profile::Sta2Classic, MapDepth::Deep, 300);
    assert!(dist >= 375.0 - 1.0 && y > 300.0, "deep, inside: out in space (dist {dist}, y {y})");
    // The normal and skinny depths and other profiles push in the plane, whatever the height.
    for (profile, depth) in [(Profile::Sta2Classic, MapDepth::Normal), (Profile::Sta2Classic, MapDepth::Skinny), (Profile::Sta1Classic, MapDepth::Deep)] {
        let (x, y, _) = run(profile, depth, 400);
        assert!(x >= 375.0 - 1.0 && (y - 400.0).abs() < 0.01, "{profile:?} {depth:?}: flat push, x {x} y {y}");
    }
}

/// Cruisers that do not turn toward a point nearer than 120, with the body `ship`, and stations of several sizes.
fn close_quarters(profile: sta_content::Profile, ship: f64) -> Arc<ContentDb> {
    let base = content();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            u.radius = Fixed::from_f64(ship * 4.0 / 3.0);
            u.movement = sta_content::MoveStats::from_f32(120.0, 1.0, 1.0, 1.0, 1.0);
            u.movement.too_close_to_turn = Fixed::from_int(120);
        }
        if u.odf == "fx_station" {
            for (odf, x, z) in [("fx_long", 40, 60), ("fx_base", 200, 200), ("fx_post", 40, 40), ("fx_tower", 50, 50)] {
                let mut s = u.clone();
                s.odf = odf.into();
                s.radius = Fixed::from_int(x.max(z) * 4 / 3);
                s.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3 { y: Fixed::from_int(60), ..v(x, z) } });
                b = b.unit(s);
            }
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// How far from `to` a cruiser ends that sets off at full speed from `from`, heading `heading`, among `stations`.
fn flies_among(content: Arc<ContentDb>, stations: &[(&str, i32, i32)], from: Vec3, heading: (f64, f64), to: Vec3) -> f64 {
    let mut map = MapDef::empty();
    map.bounds = (v(-2000, -2000), v(2000, 2000));
    map.bounds.0.y = Fixed::from_int(-10);
    map.bounds.1.y = Fixed::from_int(10);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(map),
        content,
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    });
    for &(odf, x, z) in stations {
        put(&mut sim, odf, 2, v(x, z));
    }
    let ship = put(&mut sim, "fx_cruiser", 1, from);
    sim.separate_units();
    let u = sim.units.get_mut(ship).unwrap();
    u.heading = (Fixed::from_f64(heading.0), Fixed::from_f64(heading.1));
    u.speed = u.stats.max_speed;
    go(&mut sim, 1, &[ship], to);
    for _ in 0..1500 {
        sim.step(&[]);
    }
    gap(sim.unit(ship).unwrap().pos, to)
}

/// A craft at full speed that a station stops on its heading, with little room beside it, turns and flies on. The
/// point it steers for beside the station lies too near for it to turn to: it pressed on into the station until its
/// order ended.
#[test]
fn a_craft_flying_into_a_station_turns_away_between_others() {
    use sta_content::Profile;
    let left = [("fx_long", 0, 0), ("fx_long", -140, -160), ("fx_long", -190, 70)];
    let right = [("fx_long", 0, 0), ("fx_long", 185, 0), ("fx_long", 90, -215)];
    // Every way round the tower is stopped, by the base or by the post.
    let corner = |x| [("fx_base", -235, 0), ("fx_post", x, 75), ("fx_tower", 87, -60)];
    let scenes = [
        (45.0, left, v(-80, -34), (0.92, 0.39), v(0, 1000)),
        (45.0, right, v(80, -34), (-0.92, 0.39), v(0, 1000)),
        (45.0, right, v(80, -34), (-0.92, 0.39), v(0, -1000)),
        (35.0, corner(-5), v(0, 0), (0.0, 1.0), v(230, -380)),
        (35.0, corner(5), v(0, 0), (0.0, 1.0), v(230, -380)),
    ];
    let mut stuck = Vec::new();
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (n, &(ship, stations, from, heading, to)) in scenes.iter().enumerate() {
            // Armada I and Native, whose stations are round to collision, can still stand in the corner.
            if n > 2 && matches!(profile, Profile::Native | Profile::Sta1Classic) {
                continue;
            }
            let left = flies_among(close_quarters(profile, ship), &stations, from, heading, to);
            // An order ends within the craft's turning distance of the goal.
            if left > 150.0 {
                stuck.push(format!("{profile:?}, scene {n}: {left:.0} short"));
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}

/// [`close_quarters`] with cruisers that glide without turning first (`physics` borg).
fn gliding(content: &ContentDb) -> Arc<ContentDb> {
    use sta_content::def::{BorgFlight, BorgLinear};
    let n = Fixed::from_int;
    let mut b = ContentDb::builder().profile(content.profile()).features(content.features().clone());
    for w in content.weapons() {
        b = b.weapon(w.clone());
    }
    for u in content.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            let linear = BorgLinear { braccel_control_stiffness: n(4), front_back_inertia: n(5), too_slow_to_turn: n(4) };
            u.movement.control = sta_content::FlightControl::Borg;
            u.movement.borg = Some(BorgFlight { sets: [linear; 2], max_rotation_speed: n(1), rotation_acceleration: n(2), rotation_stiffness: n(2) });
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// A gap round the origin, between a large station and `small`, that leaves a cruiser with the body 37 `spare` units; the
/// scene is turned by `turn` (cosine, sine). With `shut`, a station is placed in the gap once the cruiser is that near to it. At
/// `walls` stand more large stations.
struct Gap<'a> {
    content: &'a Arc<ContentDb>,
    small: (&'a str, f64),
    spare: f64,
    turn: (f64, f64),
    shut: Option<f64>,
    walls: &'a [(f64, f64)],
}

/// A cruiser flies from `from` to `to`: the ticks until its order ended and how far from `to` it is.
fn through_gap(scene: Gap, from: (f64, f64), to: (f64, f64)) -> (u32, f64) {
    let Gap { content, small, spare, turn: (cos, sin), mut shut, walls } = scene;
    let at = |x: f64, z: f64| Vec3 { x: Fixed::from_f64(x * cos - z * sin), y: Fixed::ZERO, z: Fixed::from_f64(x * sin + z * cos) };
    let half = 37.0 + spare / 2.0;
    let mut map = MapDef::empty();
    map.bounds = (v(-2500, -2500), v(2500, 2500));
    map.bounds.0.y = Fixed::from_int(-10);
    map.bounds.1.y = Fixed::from_int(10);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: content.clone(),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    });
    put(&mut sim, "fx_base", 1, at(half + 200.0, 0.0));
    put(&mut sim, small.0, 1, at(-half - small.1, 0.0));
    for &(x, z) in walls {
        put(&mut sim, "fx_base", 1, at(x, z));
    }
    let ship = put(&mut sim, "fx_cruiser", 1, at(from.0, from.1));
    let to = at(to.0, to.1);
    go(&mut sim, 1, &[ship], to);
    let mut ticks = 0;
    while sim.unit(ship).unwrap().target.is_some() && ticks < 5000 {
        if shut.is_some_and(|near| gap(sim.unit(ship).unwrap().pos, Vec3::ZERO) < near) {
            put(&mut sim, "fx_post", 1, at(0.0, -60.0));
            shut = None;
        }
        sim.step(&[]);
        ticks += 1;
    }
    assert!(shut.is_none(), "the cruiser never came near the gap");
    (ticks, gap(sim.unit(ship).unwrap().pos, to))
}

const PROFILES: [sta_content::Profile; 6] = {
    use sta_content::Profile::*;
    [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4]
};

/// In a gap that leaves a craft little room, the way on round a station can miss the full distance by a hair. It flew
/// back round the other side, found the way on clear a little farther out, and so to and fro until its order ended.
/// Native and Armada I never did so in any scene tried; they only have to stay that way.
#[test]
fn a_craft_on_a_planned_way_does_not_turn_back_in_a_tight_gap() {
    let mut stuck = Vec::new();
    for profile in PROFILES {
        let smooth = close_quarters(profile, 37.0);
        let glides = gliding(&smooth);
        for (content, small, turn, from, to) in [
            (&smooth, ("fx_base", 200.0), (1.0, 0.0), (-40.0, 260.0), (300.0, -500.0)),
            (&smooth, ("fx_base", 200.0), (1.0, 0.0), (100.0, 300.0), (-60.0, -600.0)),
            (&smooth, ("fx_base", 200.0), (0.0, 1.0), (100.0, 300.0), (-60.0, -600.0)),
            (&glides, ("fx_tower", 50.0), (0.0, 1.0), (100.0, 300.0), (-60.0, -600.0)),
            (&glides, ("fx_post", 40.0), (0.0, 1.0), (150.0, 160.0), (-200.0, -700.0)),
            (&glides, ("fx_base", 200.0), (1.0, 0.0), (-40.0, 260.0), (300.0, -500.0)),
        ] {
            let (ticks, left) = through_gap(Gap { content, small, spare: 18.0, turn, shut: None, walls: &[] }, from, to);
            if ticks > 500 || left > 150.0 {
                stuck.push(format!("{profile:?}, {small:?}, {turn:?}, {from:?}: {left:.0} short after {ticks}"));
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}

/// A craft too wide for a gap goes round it, and one before whose bow a station shuts the gap turns back.
#[test]
fn a_craft_that_cannot_pass_a_gap_finds_the_way_round() {
    let mut stuck = Vec::new();
    for profile in PROFILES {
        let smooth = close_quarters(profile, 37.0);
        for content in [&smooth, &gliding(&smooth)] {
            for small in [("fx_tower", 50.0), ("fx_base", 200.0)] {
                // On the slant the planner goes round the gap from the start.
                for turn in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)] {
                    for (spare, shut) in [(-6.0, None), (18.0, Some(200.0)), (18.0, Some(80.0)), (18.0, Some(40.0))] {
                        let (ticks, left) = through_gap(Gap { content, small, spare, turn, shut, walls: &[] }, (100.0, 300.0), (-60.0, -600.0));
                        if left > 150.0 {
                            stuck.push(format!("{profile:?}, {small:?}, {turn:?}, {spare}, {shut:?}: {left:.0} short after {ticks}"));
                        }
                    }
                }
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}

/// Out of a base whose only exit lies away from the goal, the planned way leads away from it at first.
#[test]
fn a_craft_leaves_a_base_through_a_tight_gap_away_from_its_goal() {
    let mut stuck = Vec::new();
    for profile in PROFILES {
        let smooth = close_quarters(profile, 37.0);
        let glides = gliding(&smooth);
        for (content, small, spare, turn, from, to) in [
            (&smooth, ("fx_tower", 50.0), 14.0, (-0.8192, -0.5736), (100.0, 300.0), (0.0, 1500.0)),
            (&smooth, ("fx_tower", 50.0), 14.0, (-0.8192, -0.5736), (-120.0, 330.0), (1200.0, 100.0)),
            (&glides, ("fx_tower", 50.0), 18.0, (0.0, 1.0), (30.0, 60.0), (-900.0, 1200.0)),
            (&glides, ("fx_base", 200.0), 24.0, (-0.8192, -0.5736), (100.0, 300.0), (900.0, 1200.0)),
        ] {
            let mut walls = vec![(420.0, 380.0), (-430.0, 390.0), (210.0, 720.0), (-210.0, 720.0)];
            // Beside a small station the wall goes on.
            if small.1 < 100.0 {
                walls.push((-357.0, 60.0));
            }
            let (ticks, left) = through_gap(Gap { content, small, spare, turn, shut: None, walls: &walls }, from, to);
            if left > 150.0 {
                stuck.push(format!("{profile:?}, {small:?}, {turn:?}, {from:?}: {left:.0} short after {ticks}"));
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}

/// Where two stations overlap, the ways round the one on the leg can both press a craft into the other: it stood there
/// until its order ended.
#[test]
fn a_craft_touching_one_of_two_overlapping_stations_gets_off_it() {
    use sta_content::Profile::*;
    let mut stuck = Vec::new();
    for profile in [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4] {
        for (odf, from, to) in [("fx_tower", v(115, 20), v(-771, -136)), ("fx_post", v(-105, -19), v(781, 138))] {
            let left = flies_among(close_quarters(profile, 37.0), &[(odf, 0, 0), (odf, 0, 16)], from, (0.0, 1.0), to);
            if left > 150.0 {
                stuck.push(format!("{profile:?}, {odf}: {left:.0} short"));
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}
