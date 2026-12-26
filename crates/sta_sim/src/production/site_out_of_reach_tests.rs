//! A builder that cannot get to its site gives the station up (the stuck-order watch).

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, DefRef, MapDef, MoveStats, Profile, Region, RegionKind, RegionShape, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::tests::{build, key, spawn, v};
use crate::command::{Command, CommandKind, Edit};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const COST: i32 = 100;
const FUNDS: i32 = 250;
/// Longer than the watch's windows together.
const LONG: u64 = 100 * TICK_HZ as u64;

fn game(profile: Profile, pay_on_queue: bool, regions: Vec<Region>, build_ticks: u64) -> Sim {
    game_at_speed(profile, pay_on_queue, regions, build_ticks, 100.0)
}

fn game_at_speed(profile: Profile, pay_on_queue: bool, regions: Vec<Region>, build_ticks: u64, speed: f32) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    game_on(profile, pay_on_queue, map, build_ticks, speed, Vec::new())
}

fn game_on(profile: Profile, pay_on_queue: bool, map: MapDef, build_ticks: u64, speed: f32, others: Vec<UnitDef>) -> Sim {
    let mut rig = UnitDef::new("fx_rig", "constructionrig");
    rig.race = "fx".into();
    rig.hull = Fixed::from_int(100);
    rig.radius = Fixed::from_int(25);
    rig.movement = MoveStats::from_f32(speed, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("fx_yard")];
    let mut yard = UnitDef::new("fx_yard", "shipyard");
    yard.hull = Fixed::from_int(100);
    yard.radius = Fixed::from_int(60);
    yard.build.ticks = build_ticks;
    yard.build.cost = vec![Fixed::from_int(COST)];
    let mut features = profile.features();
    features.pay_on_queue = pay_on_queue;
    let mut db = ContentDb::builder().profile(profile).features(features).unit(rig).unit(yard);
    for other in others {
        db = db.unit(other);
    }
    let content = Arc::new(db.build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content, players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let funds = Edit::Cargo(PlayerId(0), 0, Fixed::from_int(FUNDS));
    sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(funds) }]);
    sim
}

/// Asteroid fields that overlap in a square round the origin.
fn ring() -> Vec<Region> {
    (-3..=3).flat_map(|i| [v(i * 400, 1200), v(i * 400, -1200), v(1200, i * 400), v(-1200, i * 400)]).map(|centre| {
        Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre, radius: Fixed::from_int(400) } }
    }).collect()
}

fn stock(sim: &Sim) -> Fixed {
    sim.economy.stock_of(PlayerId(0))[0]
}

fn yards(sim: &Sim) -> usize {
    let def = key(sim, "fx_yard");
    sim.view().units.iter().filter(|u| u.def == def).count()
}

fn run(sim: &mut Sim, ticks: u64) -> Vec<SimEvent> {
    (0..ticks).flat_map(|_| sim.step(&[]).events).collect()
}

fn ended(events: &[SimEvent], rig: EntityId) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { id } if *id == rig)).count()
}

#[test]
fn a_builder_that_cannot_get_to_its_site_is_free_again_and_paid_back() {
    for profile in Profile::ALL {
        // Armada I plans round squares of a set width, smaller than these fields, and so takes the ring for open:
        // the watch ends the order.
        let at_once = profile != Profile::Sta1Classic;
        for paid_first in [false, true] {
            for (x, z) in [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)] {
                let case = format!("{profile:?}, paid first {paid_first}, from {x},{z}");
                let mut sim = game(profile, paid_first, ring(), 12);
                let rig = spawn(&mut sim, "fx_rig", v(x * 2000, z * 2000));
                assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{case}: the site itself is free");
                assert_eq!(stock(&sim), Fixed::from_int(if paid_first { FUNDS - COST } else { FUNDS }), "{case}");
                let mut events = Vec::new();
                // The flight is over within 30 s. The order ends there without the watch's minute, but one the planner
                // stopped while still flying has it look again first, up to 5 s later.
                // Each replan of the watch may take the builder a long way round the ring first.
                let limit = if at_once { 40 * u64::from(TICK_HZ) } else { 4 * LONG };
                while sim.production.is_deploying(rig) && sim.tick < limit {
                    events.extend(run(&mut sim, 1));
                }
                let out_of_reach = events.iter().filter(|e| matches!(e, SimEvent::SiteOutOfReach { builder, site, .. } if *builder == rig && *site == Vec3::ZERO)).count();
                assert_eq!(out_of_reach, usize::from(at_once), "{case}");
                assert_eq!(yards(&sim), 0, "{case}: the setting tests nothing");
                assert_eq!(ended(&events, rig), 1, "{case}");
                assert!(!sim.production.is_deploying(rig) && sim.unit(rig).unwrap().target.is_none(), "{case}");
                assert_eq!(stock(&sim), Fixed::from_int(FUNDS), "{case}");
                // The next station is built as ever.
                let beside = v(x * 2600, z * 2600);
                assert!(build(&mut sim, rig, "fx_yard", Some(beside)), "{case}");
                run(&mut sim, LONG / 2);
                assert_eq!(yards(&sim), 1, "{case}");
                assert_eq!(stock(&sim), Fixed::from_int(FUNDS - COST), "{case}");
            }
        }
    }
}

/// What closed the way moves on while the builder stands before it: it goes on and builds. Without the planner nobody
/// can say that the way is closed for good, so the order stands until the watch ends it.
#[test]
fn a_builder_goes_on_once_the_way_is_open_again() {
    for profile in Profile::ALL {
        let mut sim = game(profile, true, ring(), 12);
        sim.mission_switches.path_planning = Some(false);
        let rig = spawn(&mut sim, "fx_rig", v(2000, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}");
        run(&mut sim, 30 * TICK_HZ as u64);
        assert!(sim.production.is_deploying(rig), "{profile:?}: it waits before the ring");
        for region in &mut sim.regions {
            region.shape = RegionShape::Sphere { centre: v(9000, 9000), radius: Fixed::from_int(400) };
        }
        let events = run(&mut sim, LONG);
        assert_eq!((ended(&events, rig), yards(&sim)), (0, 1), "{profile:?}");
    }
}

/// Ships that stand side by side in the only gap in the ring do not close the way for good: the builder gets past them
/// and builds.
#[test]
fn ships_in_the_gap_do_not_end_the_order() {
    // Three fields left out: a gap of twice 400.
    let near = |centre: Vec3| centre.x == Fixed::from_int(1200) && centre.z.abs() <= Fixed::from_int(400);
    let gap: Vec<Region> = ring().into_iter().filter(|r| !matches!(r.shape, RegionShape::Sphere { centre, .. } if near(centre))).collect();
    for profile in Profile::ALL {
        let mut sim = game(profile, true, gap.clone(), 12);
        for z in -7..=7 {
            spawn(&mut sim, "fx_rig", v(1200, z * 55));
        }
        let rig = spawn(&mut sim, "fx_rig", v(2000, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}");
        let events = run(&mut sim, LONG);
        assert_eq!((ended(&events, rig), yards(&sim)), (0, 1), "{profile:?}");
    }
}

/// The planner stops a fast builder while it still flies; braking, it coasts into reach of the site and builds.
/// (Armada I's craft coast farthest: for the other models no such site was found.)
#[test]
fn a_builder_that_coasts_into_reach_builds() {
    // A thin ring, so that sites just inside it lie at the edge of the builder's reach.
    let sides = |i: i32| [v(i * 60, 300), v(i * 60, -300), v(300, i * 60), v(-300, i * 60)];
    let ring: Vec<Region> = (-5..=5).flat_map(sides).map(|centre| Region {
        kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre, radius: Fixed::from_int(50) },
    }).collect();
    for x in [206, 212] {
        let mut sim = game_at_speed(Profile::Sta1Classic, false, ring.clone(), 12, 300.0);
        let rig = spawn(&mut sim, "fx_rig", v(2500, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(v(x, 0))), "{x}");
        let events = run(&mut sim, LONG);
        assert_eq!((ended(&events, rig), yards(&sim)), (0, 1), "{x}");
    }
}

/// Fields that move close the way for now, however they lie at the moment: the builder waits, and goes on once they are
/// gone.
#[test]
fn a_builder_goes_on_once_moving_fields_are_gone() {
    for profile in Profile::ALL {
        let mut sim = game(profile, true, ring(), 12);
        let belts: Vec<AsteroidBelt> = (0..).zip(&sim.regions).map(|(region, r)| {
            let RegionShape::Sphere { centre, .. } = r.shape else { unreachable!() };
            AsteroidBelt { region, path: 0, offset: centre, t: Fixed::ZERO }
        }).collect();
        sim.belts = crate::belts::Belts::of_map(&[BeltPath::new(vec![v(0, 0), v(0, 1)], Fixed::from_bits(1))], &belts, &sim.regions);
        assert!((0..belts.len()).all(|i| sim.belts.moving(i)));
        let rig = spawn(&mut sim, "fx_rig", v(2000, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}");
        run(&mut sim, 30 * TICK_HZ as u64);
        assert!(sim.production.is_deploying(rig), "{profile:?}: it waits before the ring");
        sim.belts = Default::default();
        sim.regions.clear();
        let events = run(&mut sim, LONG);
        assert_eq!((ended(&events, rig), yards(&sim)), (0, 1), "{profile:?}");
    }
}

/// An order given again counts anew, to the same site as well.
#[test]
fn the_same_order_again_has_its_full_time() {
    for profile in Profile::ALL {
        let mut sim = game(profile, true, ring(), 12);
        sim.mission_switches.path_planning = Some(false);
        let rig = spawn(&mut sim, "fx_rig", v(2000, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}");
        run(&mut sim, 30 * TICK_HZ as u64);
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}: again");
        let row = sim.watchdog.row(rig);
        assert!(row.is_none_or(|r| r.born + 1 >= sim.tick && r.replans == 0), "{profile:?}: {row:?}");
        assert!(sim.production.is_deploying(rig), "{profile:?}");
    }
}

/// Neither a long way nor a long build counts as no headway.
#[test]
fn a_long_way_and_a_long_build_do_not_end_the_order() {
    for profile in Profile::ALL {
        let mut sim = game(profile, false, Vec::new(), LONG);
        let rig = spawn(&mut sim, "fx_rig", v(-9000, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}");
        let events = run(&mut sim, LONG * 3);
        assert_eq!(ended(&events, rig), 0, "{profile:?}");
        assert_eq!(events.iter().filter(|e| matches!(e, SimEvent::Built { .. })).count(), 1, "{profile:?}");
    }
}

/// Headway is judged by what the craft can fly, as for a move.
#[test]
fn a_slow_builder_keeps_its_order_on_a_long_way() {
    for profile in Profile::ALL {
        let mut sim = game_at_speed(profile, false, Vec::new(), 12, 8.0);
        let rig = spawn(&mut sim, "fx_rig", v(-3000, 0));
        assert!(build(&mut sim, rig, "fx_yard", Some(Vec3::ZERO)), "{profile:?}");
        let events = run(&mut sim, LONG);
        assert!(sim.production.is_deploying(rig), "{profile:?}: still on its way");
        assert_eq!(ended(&events, rig), 0, "{profile:?}");
        let events = run(&mut sim, LONG * 4);
        assert_eq!((ended(&events, rig), yards(&sim)), (0, 1), "{profile:?}");
    }
}

/// Builders sent at once through the one gap in a wall take their turns there; each gets to its site.
#[test]
fn builders_that_queue_at_a_gap_all_build() {
    for profile in Profile::ALL {
        let wall = (-6..=6).filter(|i| *i != 0).map(|i: i32| Region {
            kind: RegionKind::AsteroidField, odf: "fx_rocks".into(),
            shape: RegionShape::Sphere { centre: v(i * 480 + i.signum() * 10, 0), radius: Fixed::from_int(400) },
        }).collect();
        let mut sim = game_at_speed(profile, false, wall, 12, 30.0);
        sim.step(&[Command { player: PlayerId::BENCH, seq: 2, kind: CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(COST * 12))) }]);
        let rigs: Vec<EntityId> = (0..12).map(|i| spawn(&mut sim, "fx_rig", v((i % 4) * 70 - 105, -700 - (i / 4) * 70))).collect();
        for (i, &rig) in (0..).zip(&rigs) {
            assert!(build(&mut sim, rig, "fx_yard", Some(v((i % 4) * 400 - 600, 900 + (i / 4) * 400))), "{profile:?}: {i}");
        }
        let events = run(&mut sim, LONG * 3);
        let lost = rigs.iter().filter(|&&rig| ended(&events, rig) > 0).count();
        assert_eq!((lost, yards(&sim)), (0, 12), "{profile:?}");
    }
}

/// A builder that put up a row of stations between itself and its next site, with the edge of the map behind it, gets
/// out before the watch ends its order. (Only the Armada II family holds craft in at the edge.)
#[test]
fn a_builder_behind_its_own_row_of_stations_gets_to_the_next_site() {
    const EDGE: i32 = 3000;
    // What is left of a hull circle as body: three quarters.
    let circle = |body: i32| Fixed::from_int(body * 4) / Fixed::from_int(3);
    for profile in Profile::ALL {
        for quarters in 0..4 {
            let at = |x: i32, z: i32| { let (x, z) = (0..quarters).fold((x, z), |(x, z), _| (-z, x)); v(x, z) };
            for x in [80, 100] {
                let mut map = MapDef::empty();
                // Craft are held a hundred inside the bounds.
                let corner = |side: i32| Vec3 { y: Fixed::from_int(side * 500), ..v(side * (EDGE + 100), side * (EDGE + 100)) };
                map.bounds = (corner(-1), corner(1));
                let mut turret = UnitDef::new("fx_turret", "sensor");
                turret.hull = Fixed::from_int(100);
                turret.radius = circle(47);
                turret.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([47.0, 80.0, 47.0]) });
                let mut sim = game_on(profile, false, map, 12, 50.0, vec![turret]);
                for i in -3..=3 {
                    spawn(&mut sim, "fx_turret", at(i * 130, EDGE - 80));
                }
                let rig = spawn(&mut sim, "fx_rig", at(x, EDGE - 19));
                assert!(build(&mut sim, rig, "fx_yard", Some(at(0, 1000))), "{profile:?}, side {quarters}, {x}");
                let events = run(&mut sim, LONG * 2);
                assert_eq!((ended(&events, rig), yards(&sim)), (0, 1), "{profile:?}, side {quarters}, {x}");
            }
        }
    }
}
