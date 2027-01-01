//! A freighter with a mining beam circles its resource for the whole harvest (issue #345).
#![allow(clippy::disallowed_methods)] // measuring floats in a test, not sim state
use super::tests::*;
use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::event::MinerPhase;
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use std::sync::Arc;
use sta_content::{DefRef, Hardpoint, WeaponDef, WeaponKind};

const RANGE: i32 = 180;

/// The fake content plus a freighter with a mining beam (`fx_orbiter`) and a moon with a radius.
fn orbit_game() -> Sim {
    orbit_game_with(None)
}

fn orbit_game_with(profile: Option<sta_content::Profile>) -> Sim {
    orbit_game_tuned(profile, RANGE, None)
}

/// As [`orbit_game_with`], with the beam's range and the freighter's `tooCloseToTurn` set.
fn orbit_game_tuned(profile: Option<sta_content::Profile>, range: i32, too_close: Option<i32>) -> Sim {
    orbit_content(orbit_builder(profile, range, too_close))
}

fn orbit_builder(profile: Option<sta_content::Profile>, range: i32, too_close: Option<i32>) -> sta_content::ContentBuilder {
    orbit_builder_with(profile, range, |movement| {
        if let Some(t) = too_close {
            movement.too_close_to_turn = Fixed::from_int(t);
            movement.path_lead = Fixed::from_int(2 * t);
        }
    })
}

/// [`orbit_builder`], with the freighter's movement changed by `movement`.
fn orbit_builder_with(profile: Option<sta_content::Profile>, range: i32, movement: impl Fn(&mut crate::MoveStats)) -> sta_content::ContentBuilder {
    let base = sta_content::fake::db();
    let mut b = sta_content::ContentDb::builder().profile(profile.unwrap_or(base.profile())).features(base.features().clone());
    for u in base.units().filter(|u| u.odf != "fx_moon") {
        let mut u = u.clone();
        if u.odf == "fx_station" {
            u.radius = Fixed::from_int(150);
        }
        b = b.unit(u);
    }
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    let mut beam = WeaponDef::new("fx_minebeam", "minebm", WeaponKind::Projectile);
    beam.range = Fixed::from_int(range);
    beam.refire = 45;
    // Each shot lives until the next, so the freighter mines every tick (`beam_window`).
    beam.duration = 45;
    // What each shot moves in Armada I.
    beam.damage = Fixed::from_int(15);
    let mut orbiter = base.units().find(|u| u.odf == "fx_miner").unwrap().clone();
    orbiter.odf = "fx_orbiter".into();
    orbiter.radius = Fixed::from_int(10);
    orbiter.hardpoints = vec![Hardpoint { weapon: DefRef::new("fx_minebeam"), node: "hp01".into(), arc: None }];
    movement(&mut orbiter.movement);
    let mut moon = base.units().find(|u| u.odf == "fx_moon").unwrap().clone();
    moon.radius = Fixed::from_int(40);
    b.weapon(beam).unit(orbiter).unit(moon)
}

fn orbit_content(b: sta_content::ContentBuilder) -> Sim {
    game_with_content(b.build().unwrap())
}

/// [`game_with_content`] on a map with these bounds.
fn game_on_a_map(content: sta_content::ContentDb, bounds: (Vec3, Vec3)) -> Sim {
    use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
    let (map, content) = (Arc::new(sta_content::MapDef { bounds, ..sta_content::MapDef::empty() }), Arc::new(content));
    let owner = PlayerSetup { id: PlayerId(0), team: sta_core::TeamId(0), race: "fx".into(), control: Control::Human };
    Sim::from_setup(&GameSetup { seed: 3, map, content, players: vec![owner], options: GameOptions::default() })
}

fn flat(sim: &Sim, id: EntityId, c: Vec3) -> (f32, f32) {
    let p = sim.unit(id).unwrap().pos;
    let (dx, dz) = ((p.x - c.x).to_f32(), (p.z - c.z).to_f32());
    ((dx * dx + dz * dz).sqrt(), dz.atan2(dx))
}

/// Run until `phase` is announced; the tick count.
fn until(sim: &mut Sim, id: EntityId, phase: MinerPhase, max: u32) -> u32 {
    for t in 0..max {
        if sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::MinerPhase { id: i, phase: p, .. } if *i == id && *p == phase)) {
            return t;
        }
    }
    panic!("{phase:?} never announced");
}

#[test]
fn a_miner_circles_the_resource_at_its_weapons_range_for_the_whole_harvest() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(3000, 0));
    let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(600, 0));
    assert!(mine(&mut sim, 0, m, moon));
    until(&mut sim, m, MinerPhase::Mining, 3000);
    let c = sim.unit(moon).unwrap().pos;
    let (mut swept, mut last, mut ticks) = (0.0f32, flat(&sim, m, c).1, 0u32);
    let mut radii = Vec::new();
    loop {
        let out = sim.step(&[]);
        ticks += 1;
        let (r, a) = flat(&sim, m, c);
        let mut d = a - last;
        if d > std::f32::consts::PI { d -= 2.0 * std::f32::consts::PI }
        if d < -std::f32::consts::PI { d += 2.0 * std::f32::consts::PI }
        swept += d;
        last = a;
        if ticks > 150 { radii.push(r); }
        if out.events.iter().any(|e| matches!(e, SimEvent::MinerPhase { phase: MinerPhase::ToDock, .. })) { break; }
        assert!(ticks < 1000);
    }
    // Harvest time unchanged: 150 at 15 a second.
    assert!((290..=310).contains(&ticks), "{ticks} ticks");
    // It starts working just inside the weapon range plus both radii and spirals onto the circle.
    assert!(radii.iter().all(|r| *r < RANGE as f32 + 80.0), "radii {radii:?}");
    assert!((radii[radii.len() - 1] - RANGE as f32).abs() < 10.0, "radii {radii:?}");
    assert!(swept.abs() > 1.0, "swept {swept}");
    // One direction: clockwise (the angle falls).
    assert!(swept < 0.0);
}

#[test]
fn the_trip_is_unchanged_and_repeats() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
    let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(600, 0));
    assert!(mine(&mut sim, 0, m, moon));
    let mut delivered = 0;
    for _ in 0..8000 {
        for e in sim.step(&[]).events {
            if let SimEvent::Delivered { amount, .. } = e {
                assert_eq!(amount, Fixed::from_int(150));
                delivered += 1;
            }
        }
    }
    assert!(delivered >= 3, "{delivered} trips");
}

#[test]
fn one_freighter_at_a_time_mines_a_node_across_repeated_deliveries() {
    let digest = || {
        let mut sim = orbit_game();
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
        let miners = [0, 1, 2].map(|i| spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500 + i * 30, i * 50)));
        let order = Order::Mine { units: miners.to_vec(), node: moon };
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(order) }]);
        let mut delivered = 0;
        let mut took_a_turn = [false; 3];
        for _ in 0..6000 {
            let before = miners.map(|id| sim.economy.cargo(id).unwrap_or(Fixed::ZERO));
            let out = sim.step(&[]);
            let mut active = 0;
            let mut extracting = 0;
            for (index, id) in miners.into_iter().enumerate() {
                let miner = sim.economy.miners.get(id).unwrap();
                active += usize::from(miner.phase == Phase::Mining);
                if miner.cargo > before[index] {
                    extracting += 1;
                    took_a_turn[index] = true;
                }
            }
            assert!(active <= 1, "{active} active miners");
            assert!(extracting <= 1, "{extracting} freighters extracted in one tick");
            delivered += out.events.iter().filter(|e| matches!(e, SimEvent::Delivered { .. })).count();
        }
        assert!(delivered >= 6, "{delivered} deliveries");
        assert!(took_a_turn.into_iter().all(|mined| mined), "miners that extracted: {took_a_turn:?}");
        sim.digest()
    };
    assert_eq!(digest(), digest());
}

#[test]
fn active_higher_id_keeps_the_node_until_cancelled_then_waiter_takes_over() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
    let lower = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 0));
    let incumbent = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 50));
    assert!(mine(&mut sim, 0, incumbent, moon));
    until(&mut sim, incumbent, MinerPhase::Mining, 3000);
    assert!(mine(&mut sim, 0, lower, moon));
    for _ in 0..60 {
        sim.step(&[]);
        assert_eq!(sim.economy.miners.get(incumbent).unwrap().phase, Phase::Mining);
        assert_eq!(sim.economy.cargo(lower), Some(Fixed::ZERO));
        assert_ne!(sim.economy.miners.get(lower).unwrap().phase, Phase::Mining);
    }
    let out = sim.step(&[Command { player: PlayerId(0), seq: 9, kind: CommandKind::Order(Order::Stop { units: vec![incumbent] }) }]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::MinerPhase { id, phase: MinerPhase::Idle, .. } if *id == incumbent)));
    until(&mut sim, lower, MinerPhase::Mining, 3000);
    assert!(sim.economy.cargo(lower).unwrap() > Fixed::ZERO);
}

#[test]
fn duplicate_restored_mining_phases_resolve_before_extraction() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    let first = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 0));
    let second = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 50));
    assert!(mine(&mut sim, 0, first, moon));
    assert!(mine(&mut sim, 0, second, moon));
    until(&mut sim, first, MinerPhase::Mining, 3000);
    let mut duplicate = *sim.economy.miners.get(second).unwrap();
    duplicate.phase = Phase::Mining;
    sim.economy.miners.insert(second, duplicate);
    let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    let before = sim.economy.cargo(first).unwrap();
    sim.step(&[]);
    assert!(sim.economy.cargo(first).unwrap() > before);
    assert_eq!(sim.economy.cargo(second), Some(Fixed::ZERO));
    assert_eq!(sim.economy.miners.get(second).unwrap().phase, Phase::ToNode);
}

#[test]
fn a_resource_that_is_gone_mid_orbit_sends_the_miner_home() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
    let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(600, 0));
    assert!(mine(&mut sim, 0, m, moon));
    until(&mut sim, m, MinerPhase::Mining, 3000);
    for _ in 0..100 { sim.step(&[]); }
    sim.despawn(moon, None);
    let mut seen = Vec::new();
    for _ in 0..2500 {
        for e in sim.step(&[]).events {
            match e {
                SimEvent::MinerPhase { phase, .. } => seen.push(phase),
                SimEvent::Delivered { amount, .. } => assert!(amount > Fixed::ZERO && amount < Fixed::from_int(150)),
                _ => {}
            }
        }
    }
    assert!(seen.contains(&MinerPhase::ToDock) && seen.contains(&MinerPhase::Unloading), "{seen:?}");
}

#[test]
fn a_stop_mid_orbit_is_announced_and_the_miner_stops_circling() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
    let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(600, 0));
    assert!(mine(&mut sim, 0, m, moon));
    until(&mut sim, m, MinerPhase::Mining, 3000);
    for _ in 0..60 { sim.step(&[]); }
    let out = sim.step(&[Command { player: PlayerId(0), seq: 9, kind: CommandKind::Order(Order::Stop { units: vec![m] }) }]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::MinerPhase { id, phase: MinerPhase::Idle, .. } if *id == m)));
    for _ in 0..200 { sim.step(&[]); }
    let p = sim.unit(m).unwrap().pos;
    for _ in 0..60 { sim.step(&[]); }
    assert_eq!(sim.unit(m).unwrap().pos, p, "it kept circling after the stop");
}


/// The first trip (ordered from wherever the freighter stands, arriving with momentum) circles
/// and beams exactly like a later one: from several directions and distances, from inside the
/// work range, and ordered while flying fast.
#[test]
fn the_first_trip_circles_whatever_the_approach() {
    // (start x, start z, a move first so it is flying fast when the mine order comes)
    let starts: [(i32, i32, bool); 7] = [(700, 0, false), (-900, 300, false), (0, 450, false), (0, -1500, false), (100, 0, false), (60, 60, false), (900, 0, true)];
    for (sx, sz, fast) in starts {
        let mut sim = orbit_game();
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
        let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(sx, sz));
        if fast {
            sim.step(&[Command { player: PlayerId(0), seq: 5, kind: CommandKind::Order(Order::Move { units: vec![m], to: v(-2000, 0), queue: false, mode: None }) }]);
            for _ in 0..90 { sim.step(&[]); }
        }
        assert!(mine(&mut sim, 0, m, moon));
        let c = sim.unit(moon).unwrap().pos;
        let (mut mining, mut swept, mut last) = (None::<u32>, 0.0f32, 0.0f32);
        let mut late_radii = Vec::new();
        for t in 0..3000u32 {
            let out = sim.step(&[]);
            let mut harvested = false;
            for e in &out.events {
                if let SimEvent::MinerPhase { phase, .. } = e {
                    if *phase == MinerPhase::Mining { mining = Some(t); last = flat(&sim, m, c).1; }
                    harvested |= *phase == MinerPhase::ToDock && mining.is_some();
                }
            }
            if harvested { break; }
            if let Some(t0) = mining {
                let (r, a) = flat(&sim, m, c);
                let mut d = a - last;
                if d > std::f32::consts::PI { d -= 2.0 * std::f32::consts::PI }
                if d < -std::f32::consts::PI { d += 2.0 * std::f32::consts::PI }
                swept += d;
                last = a;
                if t > t0 + 200 { late_radii.push(r); }
                if t > t0 + 330 { break; }
            }
        }
        assert!(mining.is_some(), "start ({sx},{sz}) never mined");
        assert!(swept < -1.0, "start ({sx},{sz}) swept {swept} rad: it did not circle");
        assert!(late_radii.iter().all(|r| *r > 0.6 * RANGE as f32 && *r < 1.45 * RANGE as f32), "start ({sx},{sz}) radii {late_radii:?}");
    }
}

/// The way back is ordinary movement: never above top speed (a tick's travel), round a solid in
/// the way, and no position jump.
#[test]
fn the_return_leg_is_ordinary_movement_round_obstacles() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    let st = spawn(&mut sim, "fx_station", PlayerId(0), v(2400, 0));
    // An enemy station in the straight line home.
    let wall = spawn(&mut sim, "fx_station", PlayerId(1), v(1200, 0));
    let wall_r = sim.content().unwrap().unit(sim.content().unwrap().key("fx_station").unwrap()).unwrap().radius.to_f32();
    let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 300));
    let max_speed = sim.content().unwrap().unit(sim.content().unwrap().key("fx_orbiter").unwrap()).unwrap().movement.max_speed.to_f32();
    assert!(mine(&mut sim, 0, m, moon));
    let (wc, sc) = (sim.unit(wall).unwrap().pos, sim.unit(st).unwrap().pos);
    let mut prev = sim.unit(m).unwrap().pos;
    let (mut homeward, mut unloading, mut closest) = (false, false, f32::MAX);
    for _ in 0..4000 {
        let out = sim.step(&[]);
        let p = sim.unit(m).unwrap().pos;
        let step = (((p.x - prev.x).to_f32()).powi(2) + ((p.z - prev.z).to_f32()).powi(2)).sqrt();
        assert!(step <= max_speed / 30.0 + 0.05, "moved {step} in a tick (top speed {max_speed})");
        prev = p;
        for e in out.events {
            if let SimEvent::MinerPhase { phase, .. } = e {
                homeward |= phase == MinerPhase::ToDock;
                unloading |= phase == MinerPhase::Unloading;
            }
        }
        if homeward {
            closest = closest.min((((p.x - wc.x).to_f32()).powi(2) + ((p.z - wc.z).to_f32()).powi(2)).sqrt());
        }
        if unloading { break; }
    }
    assert!(unloading, "it never reached the station");
    assert!(closest > wall_r * 0.75, "flew through the enemy station: {closest} from its centre (radius {wall_r}, solid at three quarters)");
    // It docks within the last short stretch of the station's origin.
    let p = sim.unit(m).unwrap().pos;
    assert!((((p.x - sc.x).to_f32()).powi(2) + ((p.z - sc.z).to_f32()).powi(2)).sqrt() < 120.0);
}

/// A full hold keeps the freighter circling while the station is on its inner side, and it
/// leaves only once the station is on the outer side.
#[test]
fn it_peels_off_the_orbit_when_the_station_is_on_its_outer_side() {
    let mut tried = 0;
    for (sx, sz) in [(-500, 0), (0, 500), (0, -500), (500, 300), (-300, -400), (-400, 300), (300, -450)] {
        let mut sim = orbit_game();
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        spawn(&mut sim, "fx_station", PlayerId(0), v(2000, 0));
        let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(sx, sz));
        assert!(mine(&mut sim, 0, m, moon));
        until(&mut sim, m, MinerPhase::ToDock, 3000);
        let c = sim.unit(moon).unwrap().pos;
        let outer = |sim: &Sim| {
            let p = sim.unit(m).unwrap().pos;
            (2000.0 - p.x.to_f32()) * p.x.to_f32() - p.z.to_f32() * p.z.to_f32() + 0.0 > 0.0
        };
        // Only a start whose hold filled with the station on the inner side tells us anything.
        if outer(&sim) {
            continue;
        }
        tried += 1;
        let (mut waited, mut left_with_outer) = (0, None);
        for _ in 0..900u32 {
            sim.step(&[]);
            if flat(&sim, m, c).0 > 1.5 * RANGE as f32 {
                left_with_outer = Some(outer(&sim));
                break;
            }
            waited += 1;
        }
        assert!(waited > 15, "start ({sx},{sz}): it left at once ({waited} ticks) with the station on its inner side");
        assert_eq!(left_with_outer, Some(true), "start ({sx},{sz}): it left with the station on the inner side");
    }
    assert!(tried > 0, "no start filled its hold with the station on the inner side");
}

/// A station inside the orbit band cannot be waited for: no endless orbit.
#[test]
fn a_station_inside_the_orbit_band_does_not_trap_a_full_freighter() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(0, 150));
    let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 0));
    assert!(mine(&mut sim, 0, m, moon));
    let mut delivered = false;
    for _ in 0..3000 {
        delivered |= sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Delivered { .. }));
    }
    assert!(delivered);
}

/// On the smooth movement model of the real profiles (a craft nearly at its point stops: "too
/// close to turn"), several freighters on one station all get to unload.
#[test]
fn several_freighters_unload_at_one_station_on_the_smooth_model() {
    let mut sim = orbit_game_with(Some(sta_content::Profile::Sta2Classic));
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_station", PlayerId(0), v(1500, 0));
    let ms: Vec<_> = (0..4).map(|i| spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500 + i * 30, i * 50))).collect();
    sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Mine { units: ms, node: moon }) }]);
    let mut delivered = 0;
    for _ in 0..9000 {
        delivered += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::Delivered { .. })).count();
    }
    assert!(delivered >= 8, "{delivered} deliveries: some freighter never unloaded");
}
/// A freighter without a mining beam whose station is destroyed on the way back keeps its target
/// (as on main: no rule measured); only beam-armed miners drop theirs with the work.
#[test]
fn a_beamless_freighter_keeps_its_target_when_the_station_is_destroyed_on_the_way_back() {
    let mut sim = orbit_game();
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    let st = spawn(&mut sim, "fx_station", PlayerId(0), v(3000, 0));
    let m = spawn(&mut sim, "fx_miner", PlayerId(0), v(100, 0));
    assert!(mine(&mut sim, 0, m, moon));
    until(&mut sim, m, MinerPhase::ToDock, 3000);
    for _ in 0..3 { sim.step(&[]); }
    assert_eq!(sim.unit(m).unwrap().target, Some(v(3000, 0)));
    sim.despawn(st, None);
    for _ in 0..5 {
        sim.step(&[]);
        assert_eq!(sim.unit(m).unwrap().target, Some(v(3000, 0)), "the target was cleared");
    }
}

/// SIM-65: the only station is an orbital facility that circles its planet (about 15 units a
/// second on a 120 s orbit). Freighters steer at the station's place every tick, so they follow it
/// round and still dock: with and without a mining beam.
#[test]
fn freighters_still_dock_at_an_orbital_station_that_circles_its_planet() {
    let mut orbital = sta_content::UnitDef::new("fx_orbital", "p_mining");
    orbital.race = "fx".into();
    orbital.hull = Fixed::from_int(200);
    orbital.orbit_time = Some(Fixed::from_int(120));
    let mut world = sta_content::UnitDef::new("fx_world", "planet");
    world.radius = Fixed::from_int(200);
    world.resource = Some(2);
    world.can_have_orbital_station = true;
    let mut sim = orbit_content(orbit_builder(None, RANGE, None).unit(orbital).unit(world));
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut sim, "fx_world", NEUTRAL, v(1500, 0));
    let station = spawn(&mut sim, "fx_orbital", PlayerId(0), v(1500, 275));
    let ms = vec![spawn(&mut sim, "fx_orbiter", PlayerId(0), v(500, 0)), spawn(&mut sim, "fx_miner", PlayerId(0), v(500, 60))];
    let at = sim.unit(station).unwrap().pos;
    sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Mine { units: ms.clone(), node: moon }) }]);
    let mut delivered = 0;
    // Unloads per freighter: each one docks, not just one of the two.
    let mut unloads = [0usize; 2];
    for _ in 0..9000 {
        for e in sim.step(&[]).events {
            match e {
                SimEvent::Delivered { .. } => delivered += 1,
                SimEvent::MinerPhase { id, phase: MinerPhase::Unloading, .. } => {
                    if let Some(i) = ms.iter().position(|m| *m == id) {
                        unloads[i] += 1;
                    }
                }
                _ => {}
            }
        }
    }
    assert!(sim.unit(station).unwrap().pos != at, "the station circled meanwhile");
    assert!(delivered >= 4, "{delivered} deliveries at a circling station");
    assert!(unloads.iter().all(|&n| n >= 2), "unloads per freighter (beam-armed, beamless): {unloads:?}");
}

/// A miner whose `tooCloseToTurn` is large against its beam's range: the pursuit point, 30 degrees
/// ahead on the circle of the range, lies about half the range away, inside `tooCloseToTurn`, so
/// the smooth model would halt the miner and it would sit still, beam on, instead of circling. The
/// point is pushed out to `tooCloseToTurn + 10` from the miner. Pure pursuit of that point settles
/// on a circle of about 0.87 of the range (the cosine of the 30 degrees).
#[test]
fn a_miner_with_a_large_too_close_to_turn_still_circles_at_the_beams_range() {
    // Authored for this test: any pair with `too_close` above half of `range` meets the rule.
    let (range, too_close) = (200, 140);
    let circle = 0.87 * range as f32;
    // Start far away flying in, and start at rest inside the circle.
    for (start, at_rest) in [(v(900, 100), false), (v(120, 0), true), (v(0, -140), true)] {
        let mut sim = orbit_game_tuned(Some(sta_content::Profile::Fo4), range, Some(too_close));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        spawn(&mut sim, "fx_station", PlayerId(0), v(3000, 0));
        let m = spawn(&mut sim, "fx_orbiter", PlayerId(0), start);
        assert!(mine(&mut sim, 0, m, moon));
        if !at_rest { until(&mut sim, m, MinerPhase::Mining, 3000); }
        let c = sim.unit(moon).unwrap().pos;
        let (mut swept, mut last) = (0.0f32, flat(&sim, m, c).1);
        let mut late = Vec::new();
        for t in 0..250u32 {
            sim.step(&[]);
            let (r, a) = flat(&sim, m, c);
            let mut d = a - last;
            if d > std::f32::consts::PI { d -= 2.0 * std::f32::consts::PI }
            if d < -std::f32::consts::PI { d += 2.0 * std::f32::consts::PI }
            swept += d;
            last = a;
            if t >= 150 { late.push((r, sim.unit(m).unwrap().speed.to_f32())); }
        }
        // Moving at more than half the combat speed (the stop threshold), clockwise, on the circle.
        assert!(swept < -3.0, "start {start:?}: swept {swept} rad, the miner did not circle");
        assert!(late.iter().all(|(r, v)| (*r - circle).abs() < 0.1 * range as f32 && *v > 50.0), "start {start:?}: {late:?}");
    }
}

/// A miner with two mining beams of different range: its range follows the resource it mines, as the
/// renderer's beam does (`sta_content::weapon::mining_hardpoint`), also on a node whose own resource is another one.
#[test]
fn the_working_range_follows_the_weapon_the_resource_picks() {
    let b = orbit_builder(None, 100, None);
    let base = sta_content::fake::db();
    let mut far = WeaponDef::new("fx_minebeam_far", "minebm", WeaponKind::Projectile);
    far.range = Fixed::from_int(240);
    let mut two = base.units().find(|u| u.odf == "fx_miner").unwrap().clone();
    two.odf = "fx_two_beams".into();
    two.hardpoints = vec![
        Hardpoint { weapon: DefRef::new("fx_minebeam"), node: "hp01".into(), arc: None },
        Hardpoint { weapon: DefRef::new("fx_minebeam_far"), node: "hp02".into(), arc: None },
    ];
    // It carries only metal, which the dilithium moon holds beside its own.
    let n = Fixed::from_int;
    two.holds = Some([n(0), n(0), n(900), n(0)]);
    let mut shared = base.units().find(|u| u.odf == "fx_moon").unwrap().clone();
    shared.odf = "fx_shared_moon".into();
    shared.radius = n(40);
    shared.node_income = Some(sta_content::NodeIncome { amounts: [Some(n(900)), None, Some(n(900)), None], ..Default::default() });
    let db = b.weapon(far).unit(two).unit(shared).build().unwrap();
    let miner = db.key("fx_two_beams").unwrap();
    assert_eq!(mining_range(&db, miner, 0), Some(Fixed::from_int(100)));
    assert_eq!(mining_range(&db, miner, 2), Some(Fixed::from_int(240)));
    let one = db.key("fx_orbiter").unwrap();
    assert_eq!(mining_range(&db, one, 2), Some(Fixed::from_int(100)), "one beam serves every resource");

    let mut sim = game_with_content(db);
    let moon = spawn(&mut sim, "fx_shared_moon", NEUTRAL, v(0, 0));
    let miner = spawn(&mut sim, "fx_two_beams", PlayerId(0), v(220, 0));
    assert!(mine(&mut sim, 0, miner, moon));
    sim.step(&[]);
    let row = sim.economy.miners.get(miner).unwrap();
    assert_eq!((row.res, row.phase), (2, Phase::Mining), "in reach of the metal beam, out of the dilithium one's");
}

#[test]
fn saved_mining_and_unloading_expose_their_effects_without_changing_ticks() {
    let mut live = orbit_game();
    let moon = spawn(&mut live, "fx_moon", NEUTRAL, v(0, 0));
    spawn(&mut live, "fx_station", PlayerId(0), v(1500, 0));
    let miner = spawn(&mut live, "fx_orbiter", PlayerId(0), v(600, 0));
    assert!(mine(&mut live, 0, miner, moon));

    for phase in [MinerPhase::Mining, MinerPhase::Unloading] {
        until(&mut live, miner, phase, 4000);
        let mut restored = Sim::from_snapshot(&live.snapshot(), live.content().cloned()).unwrap();
        let effects = restored.active_mining_effects();
        match effects.as_slice() {
            [SimEvent::MinerPhase { id, phase: saved_phase, node, dock }] => {
                assert_eq!((*id, *saved_phase, *node), (miner, phase, moon));
                assert_eq!(dock.is_some(), phase == MinerPhase::Unloading);
            }
            _ => panic!("unexpected mining effects: {effects:?}"),
        }
        assert_eq!(restored.snapshot(), live.snapshot());

        for _ in 0..32 {
            let expected = live.step(&[]);
            let actual = restored.step(&[]);
            assert_eq!(actual.events, expected.events);
            assert_eq!(restored.digest(), live.digest());
        }
    }
}

#[test]
fn guided_freighters_share_a_rotated_berth_and_leave_before_navigation_resumes() {
    use crate::repair::dock::DockMotion;
    use sta_content::Profile;
    for (profile, heading) in [
        (Profile::Sta1Classic, (Fixed::ONE, Fixed::ZERO)),
        (Profile::Sta2Classic, (Fixed::ZERO, Fixed::ONE)),
        (Profile::Fo4, (-Fixed::ONE, Fixed::ZERO)),
    ] {
        let mut port = sta_content::UnitDef::new("refinery", "mining");
        port.radius = Fixed::from_int(110);
        port.hull = Fixed::from_int(500);
        port.dock = Some(sta_content::def::LaunchPoint {
            offset: (Fixed::from_int(18), Fixed::ZERO), height: Fixed::from_int(4),
            dir: (Fixed::ZERO, Fixed::ONE), clear: port.radius, node: Some("bay".into()),
        });
        let mut sim = orbit_content(orbit_builder(Some(profile), RANGE, Some(25)).unit(port));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        let station = spawn(&mut sim, "refinery", PlayerId(0), v(900, 0));
        sim.units.get_mut(station).unwrap().heading = heading;
        let miners = [0, 1, 2].map(|i| spawn(&mut sim, "fx_orbiter", PlayerId(0), v(250, 120 * i)));
        sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Mine { units: miners.to_vec(), node: moon }) }]);
        let mut cleared = std::collections::BTreeSet::new();
        let mut saved = [false; 3];
        let mut replay: Option<(Sim, usize)> = None;
        for _ in 0..8000 {
            let before = miners.map(|id| sim.units.get(id).unwrap().pos);
            sim.step(&[]);
            if let Some((copy, remaining)) = &mut replay {
                copy.step(&[]);
                assert_eq!(sim.digest(), copy.digest());
                *remaining -= 1;
                if *remaining == 0 { replay = None; }
            }
            let mut active = 0;
            for (id, from) in miners.into_iter().zip(before) {
                let Some(motion) = sim.economy.docks.get(id).and_then(|t| t.motion) else { continue };
                active += 1;
                let ship = sim.units.get(id).unwrap();
                assert!(dist(from, ship.pos) < Fixed::from_int(25), "{profile:?}: jump during {motion:?}");
                let index = match motion {
                    DockMotion::Launching { .. } => unreachable!(),
                    DockMotion::Aligning { .. } => 0,
                    DockMotion::Docked => {
                        assert_eq!(ship.heading, heading);
                        assert_eq!(ship.pos.y, Fixed::from_int(4));
                        1
                    }
                    DockMotion::Leaving => {
                        if dist(ship.pos, v(900, 0)) > Fixed::from_int(140) { cleared.insert(id); }
                        2
                    }
                };
                if !saved[index] {
                    let resumed = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
                    assert_eq!(resumed.digest(), sim.digest());
                    replay = Some((resumed, 16));
                    saved[index] = true;
                }
            }
            assert!(active <= 1);
            if cleared.len() == miners.len() { break; }
        }
        assert_eq!(cleared.len(), miners.len(), "{profile:?} {saved:?}, {:?}", sim.economy.freight_motions());
        assert!(saved.into_iter().all(|s| s));
    }
}

/// A freighter flying over stations (`avoid::over_stations`) unloads at the berth's height: the dock's guide alone sets
/// it, also while another station reaches over the berth.
#[test]
fn a_freighter_over_stations_unloads_at_the_height_of_the_berth() {
    use crate::repair::dock::DockMotion;
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo4] {
        let mut port = sta_content::UnitDef::new("refinery", "mining");
        port.radius = Fixed::from_int(110);
        port.hull = Fixed::from_int(500);
        port.dock = Some(sta_content::def::LaunchPoint {
            offset: (Fixed::from_int(18), Fixed::ZERO), height: Fixed::from_int(4),
            dir: (Fixed::ZERO, Fixed::ONE), clear: port.radius, node: Some("bay".into()),
        });
        let mut post = sta_content::UnitDef::new("post", "mining");
        (post.radius, post.hull) = (Fixed::from_int(110), Fixed::from_int(500));
        let mut sim = orbit_content(orbit_builder(Some(profile), RANGE, Some(25)).unit(port).unit(post));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        spawn(&mut sim, "refinery", PlayerId(0), v(900, 0));
        let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(250, 0));
        assert!(mine(&mut sim, 0, miner, moon));
        let motion = |sim: &Sim| sim.economy.docks.get(miner).and_then(|t| t.motion);
        for _ in 0..8000 {
            sim.step(&[]);
            if motion(&sim) == Some(DockMotion::Docked) { break; }
        }
        assert_eq!(motion(&sim), Some(DockMotion::Docked), "{profile:?}");
        spawn(&mut sim, "post", PlayerId(0), v(960, 0));
        sim.over_stations.insert(miner);
        let mut docked = 0;
        while motion(&sim) == Some(DockMotion::Docked) {
            assert!(sim.over_stations.contains(miner), "{profile:?}");
            assert_eq!(sim.units.get(miner).unwrap().pos.y, Fixed::from_int(4), "{profile:?}");
            sim.step(&[]);
            docked += 1;
            assert!(docked < 3000, "{profile:?}: never unloaded");
        }
        assert!(docked > 1, "{profile:?}");
        assert_eq!(motion(&sim), Some(DockMotion::Leaving), "{profile:?}");
    }
}

/// A rotated refinery can be well outside the orbit while its approach lies
/// inside. A ship already there must not be steered back around the moon.
#[test]
fn the_guided_entry_inside_the_orbit_takes_over_from_mining() {
    let mut port = sta_content::UnitDef::new("close_port", "mining");
    port.radius = Fixed::from_int(100);
    port.hull = Fixed::from_int(500);
    port.dock = Some(sta_content::def::LaunchPoint {
        offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO,
        dir: (Fixed::ZERO, Fixed::ONE), clear: port.radius, node: Some("bay".into()),
    });
    let mut sim = orbit_content(orbit_builder(Some(sta_content::Profile::Sta1Classic), 120, Some(25)).unit(port));
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    let station = spawn(&mut sim, "close_port", PlayerId(0), v(40, 280));
    sim.units.get_mut(station).unwrap().heading = (Fixed::from_int(3) / Fixed::from_int(5), Fixed::from_int(4) / Fixed::from_int(5));
    let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(-450, 0));
    assert!(mine(&mut sim, 0, miner, moon));
    until(&mut sim, miner, MinerPhase::ToDock, 3000);
    let entry = v(-152, 24);
    sim.units.get_mut(miner).unwrap().pos = entry;
    sim.step(&[]);
    assert!(sim.economy.guiding_miner(miner), "the miner at the entry returned to orbit");
    until(&mut sim, miner, MinerPhase::Unloading, 3000);
}

/// Armada II family: a freighter unloads at a refinery whose shield outline lies off its origin, its class radius above
/// and below the hull circle, whichever side of it the moon is on. The far offset puts the approach behind the berth
/// inside the outline unless it is moved clear.
#[test]
fn a_refinery_with_an_offset_outline_is_unloaded_at_from_every_side() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for (hull, offset) in [(260, -60), (110, -60), (110, -260)] {
            for (x, z) in [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)] {
                let mut port = sta_content::UnitDef::new("refinery", "mining");
                (port.radius, port.build_radius) = (Fixed::from_int(hull), Fixed::from_int(200));
                port.hull = Fixed::from_int(500);
                port.shield_geometry = Some(sta_content::def::ShieldGeometry {
                    centre: Vec3 { x: Fixed::from_int(40), y: Fixed::ZERO, z: Fixed::from_int(offset) },
                    axes: Vec3 { x: Fixed::from_int(90), y: Fixed::from_int(60), z: Fixed::from_int(200) },
                });
                port.dock = Some(sta_content::def::LaunchPoint {
                    offset: (Fixed::from_int(18), Fixed::ZERO), height: Fixed::from_int(4),
                    dir: (Fixed::ZERO, Fixed::ONE), clear: port.radius, node: Some("bay".into()),
                });
                let mut sim = orbit_content(orbit_builder(Some(profile), RANGE, Some(25)).unit(port));
                let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(1200 * x, 1200 * z));
                spawn(&mut sim, "refinery", PlayerId(0), v(0, 0));
                let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(1200 * x + 200, 1200 * z));
                sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Mine { units: vec![miner], node: moon }) }]);
                let delivered = (0..6000).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e, crate::SimEvent::Delivered { .. })));
                assert!(delivered, "{profile:?}, hull {hull}, offset {offset}, moon at ({x}, {z})");
            }
        }
    }
}

/// The look along the circle sees a small yard at any angle of it, and one outside the circle where only the point a
/// freighter that turns wide flies to lies; for a freighter that turns tightly the way past that one is free.
#[test]
fn the_look_along_the_circle_misses_no_yard() {
    let ahead = |pos: Vec3, range: i32, degrees: i32| {
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        let fixed = |x: f64| Fixed::from_bits((x * 4_294_967_296.0) as i64);
        super::point_ahead(pos, v(0, 0), Fixed::from_int(range), (fixed(cos), fixed(sin))).unwrap()
    };
    let blocked = |too_close: i32, range: i32, degrees: i32| {
        let mut yard = sta_content::UnitDef::new("yard", "shipyard");
        (yard.radius, yard.hull) = (Fixed::from_int(20), Fixed::from_int(500));
        let mut sim = orbit_content(orbit_builder(Some(sta_content::Profile::Sta2Classic), RANGE, Some(too_close)).unit(yard));
        let from = v(RANGE, 0);
        spawn(&mut sim, "yard", PlayerId(0), ahead(from, range, degrees));
        let db = sim.content.clone().unwrap();
        let (solids, miner) = (sim.obstacles(), db.key("fx_orbiter").unwrap());
        let covers = |p| crate::avoid::solid_covers(&db, &solids, miner, p, EntityId::NONE);
        super::circle_blocked(&db, covers, miner, v(0, 0), Fixed::from_int(RANGE), from, v(-1200, 0))
    };
    for degrees in (10..=90).step_by(5) {
        assert!(blocked(25, RANGE, degrees), "a yard on the circle, {degrees} degrees ahead");
    }
    for degrees in (45..=90).step_by(5) {
        assert!(blocked(140, RANGE + 46, degrees), "a yard outside the circle, {degrees} degrees ahead");
        assert!(!blocked(25, RANGE + 46, degrees), "a tight turn passes the yard {degrees} degrees ahead");
    }
}

/// A yard on the circle a freighter flies round its moon: loaded, it does not stop at the yard for ever, wherever on the
/// circle the yard stands and in whatever direction the dock lies.
#[test]
fn a_freighter_leaves_a_moon_with_a_yard_on_its_circle() {
    use sta_content::Profile;
    let sides = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];
    let mut stuck = Vec::new();
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut yard = sta_content::UnitDef::new("yard", "shipyard");
        (yard.radius, yard.hull) = (Fixed::from_int(100), Fixed::from_int(500));
        let mut port = sta_content::UnitDef::new("refinery", "mining");
        (port.radius, port.hull) = (Fixed::from_int(110), Fixed::from_int(500));
        port.dock = Some(sta_content::def::LaunchPoint {
            offset: (Fixed::ZERO, Fixed::ZERO), height: Fixed::ZERO,
            dir: (Fixed::ZERO, Fixed::ONE), clear: port.radius, node: Some("bay".into()),
        });
        let builder = orbit_builder(Some(profile), RANGE, Some(25)).unit(yard).unit(port);
        for (yard, dock) in sides.into_iter().flat_map(|y| [(0, 1), (1, 0), (0, -1), (-1, 0)].map(|d| (y, d))) {
            let mut sim = orbit_content(builder.clone());
            let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
            spawn(&mut sim, "refinery", PlayerId(0), v(1200 * dock.0, 1200 * dock.1));
            let at = if yard.0 * yard.1 == 0 { RANGE } else { RANGE * 7 / 10 };
            spawn(&mut sim, "yard", PlayerId(0), v(at * yard.0, at * yard.1));
            let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(1200 * dock.0 + 300, 1200 * dock.1 + 300));
            assert!(mine(&mut sim, 0, miner, moon));
            let mut trips = 0;
            for _ in 0..12_000 {
                trips += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::MinerPhase { phase: MinerPhase::Unloading, .. })).count();
                if trips == 3 { break; }
            }
            if trips < 3 { stuck.push((profile, yard, dock, trips)); }
        }
    }
    assert!(stuck.is_empty(), "{stuck:?}");
}

/// The point at `r` from the moon, `degrees` clockwise seen from above, the way a freighter circles.
fn round_the_moon(r: i32, degrees: i32) -> Vec3 {
    let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
    v((f64::from(r) * cos) as i32, (f64::from(-r) * sin) as i32)
}

/// A moon, a freighter `from` degrees round it that has stopped just out of reach of it, and a yard over the point of
/// the waiting circle that this one flies to.
fn waiter_beside_a_yard(profile: sta_content::Profile, from: i32) -> (Sim, EntityId, EntityId) {
    let mut yard = sta_content::UnitDef::new("yard", "shipyard");
    (yard.radius, yard.hull) = (Fixed::from_int(110), Fixed::from_int(500));
    let mut sim = orbit_content(orbit_builder(Some(profile), RANGE, Some(120)).unit(yard));
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
    // The lower id waits: entity order must not decide.
    let waiter = spawn(&mut sim, "fx_orbiter", PlayerId(0), round_the_moon(235, from));
    spawn(&mut sim, "yard", PlayerId(0), round_the_moon(240, from + 45));
    (sim, moon, waiter)
}

const WAITING_PROFILES: [sta_content::Profile; 4] = {
    use sta_content::Profile;
    [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4]
};

/// A yard over the circle on which freighters wait for a busy moon: the freighter beside the yard gets its turn too,
/// from every side.
#[test]
fn a_freighter_waiting_beside_a_yard_gets_its_turn() {
    let mut starved = Vec::new();
    for profile in WAITING_PROFILES {
        for from in (0..360).step_by(45) {
            let (mut sim, moon, waiter) = waiter_beside_a_yard(profile, from);
            spawn(&mut sim, "fx_station", PlayerId(0), round_the_moon(650, from + 180));
            let others = [100, 130, 230, 260].map(|a| spawn(&mut sim, "fx_orbiter", PlayerId(0), round_the_moon(300, from + a)));
            for miner in others { assert!(mine(&mut sim, 0, miner, moon)); }
            for _ in 0..300 { sim.step(&[]); }
            assert!(mine(&mut sim, 0, waiter, moon));
            let mut loads = 0;
            for _ in 0..6000 {
                loads += sim.step(&[]).events.iter().filter(|e| matches!(e, SimEvent::MinerPhase { id, phase: MinerPhase::Unloading, .. } if *id == waiter)).count();
            }
            if loads == 0 { starved.push((profile, from)); }
        }
    }
    assert!(starved.is_empty(), "{starved:?}");
}

/// A mining station stands between the dock side and a busy moon, close to the circle the freighters wait on. The one that
/// leaves the dock flies round the station and onto the circle, wherever the station stands across its way, and mines as
/// soon as the moon is free.
#[test]
fn a_freighter_waiting_behind_the_station_goes_round_it_onto_the_circle() {
    let (moon_radius, body) = (200, 50);
    let mut looped = Vec::new();
    for profile in WAITING_PROFILES {
        for aside in (-120..=120).step_by(30) {
            let mut builder = sta_content::ContentDb::builder();
            let base = orbit_builder(Some(profile), 500, Some(25)).build().unwrap();
            builder = builder.profile(profile).features(base.features().clone());
            for w in base.weapons() {
                builder = builder.weapon(w.clone());
            }
            for mut u in base.units().cloned() {
                match u.odf.as_str() {
                    "fx_moon" => u.radius = Fixed::from_int(moon_radius),
                    "fx_station" => u.radius = Fixed::from_int(110),
                    // A hold that is not full before the test ends.
                    "fx_orbiter" => (u.radius, u.max_dilithium) = (Fixed::from_int(body), Fixed::from_int(1_000_000)),
                    _ => {}
                }
                builder = builder.unit(u);
            }
            let mut sim = orbit_content(builder);
            let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
            spawn(&mut sim, "fx_station", PlayerId(0), v(aside, 660));
            let first = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(0, -1500));
            assert!(mine(&mut sim, 0, first, moon));
            until(&mut sim, first, MinerPhase::Mining, 3000);
            let waiter = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(0, 900));
            assert!(mine(&mut sim, 0, waiter, moon));
            // Once round a quarter of the circle it is past the station.
            let past = (0..1200).find(|_| {
                sim.step(&[]);
                let (_, angle) = flat(&sim, waiter, Vec3::ZERO);
                (angle - std::f32::consts::FRAC_PI_2).abs() > 1.2
            });
            if past.is_none() {
                looped.push((profile, aside));
                continue;
            }
            assert!(sim.unit(first).is_some());
            sim.retire(first);
            let turn = (0..300).find(|_| sim.step(&[]).events.iter()
                .any(|e| matches!(e, SimEvent::MinerPhase { id, phase: MinerPhase::Mining, .. } if *id == waiter)));
            assert!(turn.is_some(), "{profile:?}, {aside}: its turn");
        }
    }
    assert!(looped.is_empty(), "{looped:?}");
}

/// A freighter takes to the waiting circle at one distance and leaves it only a quarter farther out, so that going round
/// something beyond that distance does not turn it back to the node.
#[test]
fn a_waiting_freighter_leaves_the_circle_farther_out_than_it_takes_to_it() {
    for profile in WAITING_PROFILES {
        let mut sim = orbit_content(orbit_builder(Some(profile), 500, None));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        let first = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(0, -1500));
        assert!(mine(&mut sim, 0, first, moon));
        until(&mut sim, first, MinerPhase::Mining, 3000);
        let waiter = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(0, 2000));
        assert!(mine(&mut sim, 0, waiter, moon));
        let to_node = |sim: &Sim| sim.unit(waiter).unwrap().target.is_some_and(|to| to.x == Fixed::ZERO && to.z == Fixed::ZERO);
        sim.step(&[]);
        assert!(to_node(&sim), "{profile:?}: from afar it flies at the node");
        assert!((0..3000).any(|_| { sim.step(&[]); !to_node(&sim) }), "{profile:?}: near the node it takes to the circle");
        let near = flat(&sim, waiter, Vec3::ZERO).0;
        let mut aims_at_node_from = |times: f32| {
            sim.units.get_mut(waiter).unwrap().pos = v(0, (near * times) as i32);
            sim.step(&[]);
            to_node(&sim)
        };
        assert!(!aims_at_node_from(1.15), "{profile:?}: a little farther out it stays with the circle");
        assert!(aims_at_node_from(1.35), "{profile:?}: far out it flies at the node again");
        assert!(aims_at_node_from(1.15), "{profile:?}: and takes to the circle no sooner than before");
    }
}

/// Rocks of the radius a station of radius `r` has for the flight, at `at`.
fn rocks(at: Vec3, r: i32) -> sta_content::Region {
    sta_content::Region {
        kind: sta_content::RegionKind::AsteroidField, odf: "fx_rocks".into(),
        shape: sta_content::RegionShape::Sphere { centre: at, radius: Fixed::from_int(r * 3 / 4) },
    }
}

/// Rocks in place of the yard on the waiting circle change nothing for the freighter beside them.
#[test]
fn a_freighter_waiting_beside_rocks_gets_its_turn() {
    let mut starved = Vec::new();
    for profile in WAITING_PROFILES {
        for from in (0..360).step_by(45) {
            let (mut sim, moon, waiter) = waiter_beside_a_yard(profile, from);
            let yard = sim.units.iter().find(|u| u.kind == EntityKind::Station).unwrap().id;
            sim.retire(yard);
            sim.regions.push(rocks(round_the_moon(240, from + 45), 110));
            spawn(&mut sim, "fx_station", PlayerId(0), round_the_moon(650, from + 180));
            let others = [100, 130, 230, 260].map(|a| spawn(&mut sim, "fx_orbiter", PlayerId(0), round_the_moon(300, from + a)));
            for miner in others { assert!(mine(&mut sim, 0, miner, moon)); }
            for _ in 0..300 { sim.step(&[]); }
            assert!(mine(&mut sim, 0, waiter, moon));
            let served = (0..6000).any(|_| sim.step(&[]).events.iter()
                .any(|e| matches!(e, SimEvent::MinerPhase { id, phase: MinerPhase::Unloading, .. } if *id == waiter)));
            if !served { starved.push((profile, from)); }
        }
    }
    assert!(starved.is_empty(), "{starved:?}");
}

/// The look along the circle sees rocks and other planets, not the node itself.
#[test]
fn the_look_along_the_circle_sees_rocks_and_planets() {
    let blocked = |place: fn(&mut Sim)| {
        let mut planet = sta_content::UnitDef::new("other", "planet");
        planet.radius = Fixed::from_int(60);
        let mut sim = orbit_content(orbit_builder(Some(sta_content::Profile::Sta2Classic), RANGE, Some(25)).unit(planet));
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 0));
        place(&mut sim);
        let db = sim.content.clone().unwrap();
        let (solids, miner) = (sim.obstacles(), db.key("fx_orbiter").unwrap());
        let covers = |p| crate::avoid::solid_covers(&db, &solids, miner, p, moon);
        super::circle_blocked(&db, covers, miner, v(0, 0), Fixed::from_int(RANGE), v(RANGE, 0), v(-1200, 0))
    };
    assert!(!blocked(|_| {}));
    assert!(blocked(|sim| sim.regions.push(rocks(round_the_moon(RANGE, 45), 40))));
    assert!(blocked(|sim| { spawn(sim, "other", NEUTRAL, round_the_moon(RANGE, 45)); }));
}

/// The freighter beside the yard waits where it can start to work, leaves the working place to the one that mines, and
/// takes it over at once when that one leaves with a full hold.
#[test]
fn a_freighter_waiting_beside_a_yard_takes_over_only_when_the_place_is_free() {
    for profile in WAITING_PROFILES {
        for from in (0..360).step_by(45) {
            let what = format!("{profile:?}, from {from} degrees");
            let (mut sim, moon, waiter) = waiter_beside_a_yard(profile, from);
            spawn(&mut sim, "fx_station", PlayerId(0), round_the_moon(1500, from + 180));
            let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), round_the_moon(700, from + 180));
            assert!(mine(&mut sim, 0, miner, moon));
            until(&mut sim, miner, MinerPhase::Mining, 3000);
            assert!(mine(&mut sim, 0, waiter, moon));
            let phase = |sim: &Sim, id| sim.economy.miners.get(id).unwrap().phase;
            let mut ticks = 0;
            while phase(&sim, miner) == Phase::Mining {
                assert_ne!(phase(&sim, waiter), Phase::Mining, "{what}");
                assert_eq!(sim.economy.cargo(waiter), Some(Fixed::ZERO), "{what}");
                sim.step(&[]);
                ticks += 1;
                assert!(ticks < 3000, "{what}: the miner fills its hold");
            }
            assert_eq!(phase(&sim, miner), Phase::ToDock, "{what}: left because it is full");
            let db = sim.content.clone().unwrap();
            let reach = super::work_distance(&db, db.key("fx_orbiter").unwrap(), db.key("fx_moon").unwrap(), 0);
            let at = super::dist(sim.unit(waiter).unwrap().pos, v(0, 0));
            assert!(at <= reach, "{what}: waits at {}, reach {}", at.to_f32(), reach.to_f32());
            sim.step(&[]);
            assert_eq!(phase(&sim, waiter), Phase::Mining, "{what}: takes over at once");
        }
    }
}

/// The Armada II family starts mining at the beam's range from the node's and the freighter's class radius, and puts the
/// freighter's height layer by the node's; Armada I and Native by the hull circles, whatever the class radius says.
/// From every side, with a class radius above and below the hull circle, and a nebula without a mesh, the node is mined.
#[test]
fn a_node_is_mined_by_its_class_radius_from_every_side() {
    use sta_content::Profile;
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let family = !matches!(profile, Profile::Native | Profile::Sta1Classic);
        for (class, hull, build) in [("planet", 40, 100), ("planet", 60, 20), ("latinum", 0, 230)] {
            // Only the content of the Armada II family sets a class radius.
            let build = if family { build } else { 0 };
            let mut builder = orbit_builder(Some(profile), RANGE, Some(25));
            let base = sta_content::fake::db();
            let mut node = base.units().find(|u| u.odf == "fx_moon").unwrap().clone();
            (node.odf, node.radius, node.build_radius) = ("fx_node".into(), Fixed::from_int(hull), Fixed::from_int(build));
            node.class = sta_content::def::ClassLabel::new(class);
            node.resource = Some(sta_content::resources::DILITHIUM as u8);
            builder = builder.unit(node);
            let radius = if build > 0 { build } else { hull };
            for (x, z) in SIDES {
                let mut sim = orbit_content(builder.clone());
                spawn(&mut sim, "fx_station", PlayerId(0), v(2500 * -x, 2500 * -z));
                let node = spawn(&mut sim, "fx_node", NEUTRAL, v(0, 0));
                let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(900 * x, 900 * z));
                assert!(mine(&mut sim, 0, miner, node));
                let what = format!("{profile:?}, {class}, hull {hull}, class {build}, from ({x}, {z})");
                until(&mut sim, miner, MinerPhase::Mining, 3000);
                let c = sim.unit(node).unwrap().pos;
                // The freighter's own radius is 10; it starts within a few ticks' flight of the edge of its reach.
                let (at, reach) = (flat(&sim, miner, c).0, (RANGE - 15 + radius + 10) as f32);
                assert!(at <= reach && at > reach - 20.0, "{what}: starts at {at}, reach {reach}");
                let layer = ((miner.0 & 15) as f32 - 7.5) * LAYER_STEP.to_f32() * radius as f32 * if class == "latinum" { K_NEBULA } else { K_MOON }.to_f32();
                sim.step(&[]);
                let y = sim.unit(miner).unwrap().target.unwrap().y.to_f32();
                assert!((y - c.y.to_f32() - layer).abs() < 0.1, "{what}: height {y}, layer {layer}");
                until(&mut sim, miner, MinerPhase::ToDock, 1000);
            }
        }
    }
}

/// The tight case of the Armada II family: the class radius lies below the hull circle on both sides, and the freighter
/// is large and comes to rest far from its point. It still starts to mine from every side, also with ships parked on
/// the edge of its reach, one of them in its way.
#[test]
fn a_large_freighter_with_a_small_class_radius_still_reaches_its_node() {
    use sta_content::Profile;
    const HULL: i32 = 60;
    const CLASS: i32 = 40;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut builder = orbit_builder(Some(profile), 200, Some(140));
        let db = builder.clone().build().unwrap();
        for (odf, name) in [("fx_moon", "fx_node"), ("fx_orbiter", "fx_large")] {
            let mut def = db.units().find(|u| u.odf == odf).unwrap().clone();
            (def.odf, def.radius, def.build_radius) = (name.into(), Fixed::from_int(HULL), Fixed::from_int(CLASS));
            builder = builder.unit(def);
        }
        let reach = 200 - 15 + 2 * CLASS;
        for (parked, (x, z)) in [false, true].into_iter().flat_map(|p| SIDES.map(|side| (p, side))) {
            let mut sim = orbit_content(builder.clone());
            spawn(&mut sim, "fx_station", PlayerId(0), v(2500 * -x, 2500 * -z));
            let node = spawn(&mut sim, "fx_node", NEUTRAL, v(0, 0));
            if parked {
                for (x, z) in SIDES {
                    let at = if x * z == 0 { reach } else { reach * 7 / 10 };
                    spawn(&mut sim, "fx_orbiter", PlayerId(0), v(at * x, at * z));
                }
            }
            let miner = spawn(&mut sim, "fx_large", PlayerId(0), v(900 * x, 900 * z));
            assert!(mine(&mut sim, 0, miner, node));
            let started = (0..3000).any(|_| {
                sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::MinerPhase { id, phase: MinerPhase::Mining, .. } if *id == miner))
            });
            let at = flat(&sim, miner, sim.unit(node).unwrap().pos).0;
            assert!(started && at <= reach as f32, "{profile:?}, ships parked {parked}, from ({x}, {z}): at {at}, reach {reach}");
        }
    }
}

/// What stands at the dock, and which freighters come to it, in [`trips_under_a_yard`].
#[derive(Debug, Clone, Copy)]
struct Yard {
    /// The freighters' `tooCloseToTurn`, top speed and turn rate.
    craft: (i32, f32, f32),
    /// Semi-axes along the model's x and z of the shield outline of the yard over the entry; without one it is round.
    outline: Option<(i32, i32)>,
    /// A second yard, this far from the first.
    second: Option<(i32, i32)>,
    /// The map ends this far beyond the entry, unless the moon lies beyond it, instead of far away.
    edge: Option<i32>,
}

const PLAIN: Yard = Yard { craft: (25, 110.0, 0.8), outline: None, second: None, edge: None };
const AXES: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];
const SIDES: [(i32, i32); 8] = [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)];

/// How often each of three freighters unloaded, with their moon on side `(x, z)` of a dock that has a yard over its
/// entry; ends when each did twice, so that one that waits for ever is seen.
fn trips_under_a_yard(profile: sta_content::Profile, (x, z): (i32, i32), yard: Yard) -> Vec<u32> {
    let mut sim = orbit_content(line_builder(profile, yard));
    let port = spawn(&mut sim, "refinery", PlayerId(0), v(0, 0));
    let db = Arc::clone(sim.content().unwrap());
    let entry = super::dock::Berth::of(&db, sim.units.get(port).unwrap()).corridor(&db, db.key("fx_orbiter").unwrap(), sim.units.get(port).unwrap()).expect("a guided dock").entry;
    if let Some(edge) = yard.edge {
        let half = |at: Fixed, moon: i32| at.abs().max(Fixed::from_int(1500 * moon.abs())) + Fixed::from_int(edge);
        let end = Vec3 { x: half(Fixed::from_int(300), x), y: Fixed::from_int(500), z: half(entry.z, z) };
        sim = game_on_a_map(line_builder(profile, yard).build().unwrap(), (Vec3 { x: -end.x, y: -end.y, z: -end.z }, end));
        assert_eq!(spawn(&mut sim, "refinery", PlayerId(0), v(0, 0)), port);
    }
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(1200 * x, 1200 * z));
    let miners = [0, 1, 2].map(|i| spawn(&mut sim, "fx_orbiter", PlayerId(0), v(1200 * x + 200, 1200 * z + 60 * i)));
    assert!(miners.iter().all(|&id| sim.confinement.active_volume(sim.units.get(id).unwrap()).is_some()), "{profile:?}: every map has an edge");
    let over = Vec3 { y: Fixed::ZERO, ..entry };
    spawn(&mut sim, "cover", PlayerId(0), over);
    if let Some((dx, dz)) = yard.second {
        spawn(&mut sim, "second", PlayerId(0), Vec3 { x: over.x + Fixed::from_int(dx), z: over.z + Fixed::from_int(dz), ..over });
    }
    sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Mine { units: miners.to_vec(), node: moon }) }]);
    let mut trips = vec![0; miners.len()];
    for _ in 0..40_000 {
        for event in sim.step(&[]).events {
            if let SimEvent::MinerPhase { id, phase: MinerPhase::Unloading, .. } = event {
                trips[miners.iter().position(|&m| m == id).unwrap()] += 1;
            }
        }
        if trips.iter().all(|&n| n >= 2) {
            break;
        }
    }
    trips
}

/// One game per way stations and flight models work.
const GAMES: [sta_content::Profile; 3] = [sta_content::Profile::Sta1Classic, sta_content::Profile::Sta2Classic, sta_content::Profile::Fo4];

/// A field over the place where the way into the berth starts, or across the way out of it, keeps no freighter there.
#[test]
fn freighters_unload_at_a_dock_beside_a_field() {
    use sta_content::{Region, RegionKind, RegionShape};
    let n = Fixed::from_int;
    for profile in GAMES {
        for at_the_exit in [false, true] {
            let mut sim = orbit_content(line_builder(profile, PLAIN));
            let port = spawn(&mut sim, "refinery", PlayerId(0), v(0, 0));
            let db = Arc::clone(sim.content().unwrap());
            let station = sim.units.get(port).unwrap();
            let frame = super::dock::Berth::of(&db, station).corridor(&db, db.key("fx_orbiter").unwrap(), station).expect("a guided dock");
            let (point, ahead) = if at_the_exit { (frame.exit, 100) } else { (frame.entry, -100) };
            let centre = Vec3 { x: point.x + frame.heading.0 * n(ahead), y: Fixed::ZERO, z: point.z + frame.heading.1 * n(ahead) };
            let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(1200, 0));
            let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(1400, 0));
            sim.regions = vec![Region { kind: RegionKind::AsteroidField, odf: String::new(), shape: RegionShape::Sphere { centre, radius: n(130) } }];
            sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Mine { units: vec![miner], node: moon }) }]);
            let trips = (0..20_000).filter(|_| {
                sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::MinerPhase { phase: MinerPhase::Unloading, .. }))
            }).take(3).count();
            assert_eq!(trips, 3, "{profile:?}, at the exit {at_the_exit}");
        }
    }
}

fn unload_under(yard: Yard, profiles: &[sta_content::Profile], sides: &[(i32, i32)]) {
    let mut stuck = Vec::new();
    for &profile in profiles {
        for &side in sides {
            let trips = trips_under_a_yard(profile, side, yard);
            if trips.iter().any(|&n| n < 2) {
                stuck.push((profile, side, trips));
            }
        }
    }
    assert!(stuck.is_empty(), "{yard:?}: {stuck:?}");
}

/// A loaded freighter whose dock entry, or whose place in the line, another station covers still unloads, from
/// eight sides, and unloads again on the next trips.
#[test]
fn freighters_unload_with_a_yard_over_their_place_in_the_dock_line() {
    use sta_content::Profile;
    unload_under(PLAIN, &[Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4], &SIDES);
}

#[test]
fn freighters_that_stop_early_unload_with_a_yard_over_their_place() {
    unload_under(Yard { craft: (50, 110.0, 0.8), ..PLAIN }, &GAMES, &AXES);
}

#[test]
fn slow_freighters_unload_with_a_yard_over_their_place() {
    unload_under(Yard { craft: (50, 30.0, 0.5), ..PLAIN }, &GAMES, &AXES);
}

#[test]
fn freighters_unload_with_a_long_yard_over_their_place() {
    for outline in [(40, 300), (300, 40)] {
        unload_under(Yard { craft: (50, 110.0, 0.8), outline: Some(outline), ..PLAIN }, &GAMES, &AXES);
    }
}

/// A second yard stands so close to the first that the way round the first is shut on that side.
#[test]
fn freighters_unload_with_two_yards_side_by_side_over_their_place() {
    for second in [(150, 0), (-150, 0), (0, -150)] {
        unload_under(Yard { craft: (50, 110.0, 0.8), second: Some(second), ..PLAIN }, &GAMES, &AXES);
    }
}

/// Little room between the yard and the edge of the map, or none.
#[test]
fn freighters_unload_with_a_yard_over_their_place_at_the_edge_of_the_map() {
    for edge in [130, 60] {
        unload_under(Yard { craft: (50, 110.0, 0.8), edge: Some(edge), ..PLAIN }, &GAMES, &AXES);
    }
}

/// Nowhere between where the flight model leaves a freighter at rest and the station is it taken for one still on its
/// way: `tooCloseToTurn` may be far more than the reach its turning circle asks for.
#[test]
fn a_freighter_that_stopped_short_of_the_station_over_its_place_has_arrived() {
    for profile in GAMES {
        for craft in [(50, 110.0, 0.8), (50, 30.0, 0.5), (90, 110.0, 0.8)] {
            let mut sim = orbit_content(line_builder(profile, Yard { craft, ..PLAIN }));
            let port = spawn(&mut sim, "refinery", PlayerId(0), v(0, 0));
            spawn(&mut sim, "cover", PlayerId(0), v(500, -400));
            let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(1500, -400));
            let db = Arc::clone(sim.content().unwrap());
            // Three quarters of both radii and the margin steering keeps.
            let beside = Fixed::from_int(500 + 75 + 12) + Fixed::from_int(15) / Fixed::from_int(2);
            for (short, there) in [(0, true), (craft.0 / 2, true), (craft.0 - 1, true), (craft.0 + 20, false)] {
                sim.units.get_mut(miner).unwrap().pos.x = beside + Fixed::from_int(short);
                let ship = sim.units.get(miner).unwrap();
                let arrive = super::dock::arrival(&db, ship.def, true);
                assert_eq!(crate::avoid::stopped_at_station_over(&db, &sim.units, ship, v(500, -400), port, arrive), there, "{profile:?}, {craft:?}: {short} short");
            }
        }
    }
}

/// Beside an open dock line a station changes nothing: a craft that touches it has not arrived.
#[test]
fn a_station_beside_an_open_dock_line_is_no_place_to_wait() {
    use sta_content::Profile;
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut sim = orbit_content(line_builder(profile, PLAIN));
        let port = spawn(&mut sim, "refinery", PlayerId(0), v(0, 0));
        let miner = spawn(&mut sim, "fx_orbiter", PlayerId(0), v(590, -400));
        spawn(&mut sim, "cover", PlayerId(0), v(500, -400));
        let db = Arc::clone(sim.content().unwrap());
        let ship = sim.units.get(miner).unwrap();
        let stopped = |place, own| crate::avoid::stopped_at_station_over(&db, &sim.units, ship, place, own, Fixed::from_int(35));
        assert!(stopped(v(500, -400), port), "{profile:?}: the covered place");
        assert!(!stopped(v(0, -400), port), "{profile:?}: the open place");
        assert!(!stopped(v(0, 0), port), "{profile:?}: its own dock never covers a place");
    }
}

fn line_builder(profile: sta_content::Profile, yard: Yard) -> sta_content::ContentBuilder {
    let mut port = sta_content::UnitDef::new("refinery", "mining");
    port.radius = Fixed::from_int(110);
    port.hull = Fixed::from_int(500);
    port.dock = Some(sta_content::def::LaunchPoint {
        offset: (Fixed::from_int(18), Fixed::ZERO), height: Fixed::from_int(4),
        dir: (Fixed::ZERO, Fixed::ONE), clear: port.radius, node: Some("bay".into()),
    });
    let mut cover = sta_content::UnitDef::new("cover", "shipyard");
    cover.radius = Fixed::from_int(100);
    cover.hull = Fixed::from_int(500);
    let second = sta_content::UnitDef { odf: "second".into(), ..cover.clone() };
    cover.shield_geometry = yard.outline.map(|(x, z)| sta_content::def::ShieldGeometry { centre: Vec3::ZERO, axes: Vec3 { y: Fixed::from_int(60), ..v(x, z) } });
    let (too_close, speed, turn) = yard.craft;
    orbit_builder_with(Some(profile), RANGE, |m| {
        *m = crate::MoveStats::from_f32(speed, 0.8, turn, 0.8, 0.2);
        (m.too_close_to_turn, m.path_lead) = (Fixed::from_int(too_close), Fixed::from_int(2 * too_close));
    }).unit(port).unit(cover).unit(second)
}
