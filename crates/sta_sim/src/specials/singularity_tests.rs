//! The quantum singularity: where its gate opens, and the ship it sends through the gate.

use std::sync::Arc;

use sta_content::repair_geometry::RepairBounds;
use sta_content::stock_special::StockSpecial;
use sta_content::{
    A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Fixed, Hardpoint, MapDef, MoveStats, Profile, UnitDef, Vec3,
    WeaponDef, WeaponKind,
};
use sta_core::{EntityId, PlayerId, TeamId};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::world::NEUTRAL;
use crate::{Sim, SimEvent, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
/// Longer than the gate takes to open and its ship to fly out.
const ALL_OUT: u32 = 900;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn flat(a: Vec3, b: Vec3) -> Fixed {
    ((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)).sqrt()
}

fn boxed(half: i32) -> Option<RepairBounds> {
    Some(RepairBounds { min: Vec3 { x: n(-half), y: n(-half), z: n(-half) }, max: Vec3 { x: n(half), y: n(half), z: n(half) } })
}

fn ship(name: &str, weapon: Option<&str>) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = weapon.iter().map(|&w| Hardpoint { weapon: DefRef::new(w), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = n(200);
    u.crew = n(40);
    u.special_energy_max = n(200);
    u.system_hit_points = [n(100); 5];
    u.sensor = n(210);
    u.radius = n(20);
    u.repair_bounds = boxed(20);
    u
}

/// Rings from 150 while below `max`, 40 apart, sixteen tries each; `expires`: the gate goes once it has closed.
fn db(profile: Profile, max: i32, expires: bool) -> ContentDb {
    let mut w = WeaponDef::new("rift", "quantumeffect", WeaponKind::Beam);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO);
    w.base.special = Some(true);
    w.energy_cost = n(30);
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::QuantumSingularity { min: n(150), max: n(max), step: n(40), sectors: n(16) }),
        target: A2Target::Immediate,
        duration: 0,
        flight: 0,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    w.stock_object = Some("mouth".into());
    w.stock_secondary = Some("visitor".into());
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.range = n(150);
    gun.damage = n(5);
    gun.refire = 10;
    let mut long_gun = gun.clone();
    (long_gun.odf, long_gun.range) = ("long_gun".into(), n(600));
    let mut sniper = ship("sniper", Some("long_gun"));
    sniper.sensor = n(700);
    let mut mouth = UnitDef::new("mouth", "wormhole_obj");
    mouth.repair_bounds = boxed(40);
    mouth.wormhole_transit.expire_on_close = expires;
    let mut rock = UnitDef::new("rock", "asteroid");
    rock.radius = n(60);
    ContentDb::builder().profile(profile).features(profile.features()).weapon(w).weapon(gun).weapon(long_gun)
        .unit(ship("caster", Some("rift"))).unit(ship("other", Some("gun"))).unit(ship("visitor", Some("gun"))).unit(sniper)
        .unit(mouth).unit(rock).build().unwrap()
}

/// An open map of 2000 a side with the caster (player 0) in its middle, or at `x`.
fn world(db: ContentDb, x: i32) -> (Sim, EntityId) {
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: n(0), y: n(-100), z: n(0) }, Vec3 { x: n(2000), y: n(100), z: n(2000) });
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(map), options: GameOptions::default(), players: vec![seat(0), seat(1)],
    });
    let caster = put(&mut sim, "caster", PlayerId(0), at(x, 1000));
    (sim, caster)
}

fn put(sim: &mut Sim, name: &str, owner: PlayerId, pos: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, owner, pos, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn fire(caster: EntityId) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::None }) }
}

fn find(sim: &Sim, name: &str) -> Option<EntityId> {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.units.iter().find(|u| u.def == key && !u.flags.contains(UnitFlags::DYING)).map(|u| u.id)
}

fn place(sim: &Sim, id: EntityId) -> Vec3 {
    sim.units.get(id).unwrap().pos
}

/// Casts and answers `(gate, ship)`.
fn open(sim: &mut Sim, caster: EntityId) -> (EntityId, EntityId) {
    sim.step(&[fire(caster)]);
    (find(sim, "mouth").expect("a gate opened"), find(sim, "visitor").expect("its ship was built"))
}

/// The ship is on the map for good and can fly: nothing holds it any more.
fn is_free(sim: &mut Sim, ship: EntityId) {
    assert!(!sim.wormhole_transit.in_transit(ship));
    let pos = place(sim, ship);
    assert!(pos.x >= n(0) && pos.x <= n(2000) && pos.z >= n(0) && pos.z <= n(2000), "{pos:?}");
    // Nobody left to fight on the way.
    let others: Vec<EntityId> = sim.units.iter().filter(|u| u.owner != NEUTRAL).map(|u| u.id).collect();
    for id in others {
        sim.despawn_removed(id);
    }
    let goal = Vec3 { x: pos.x + n(if pos.x > n(1000) { -150 } else { 150 }), ..pos };
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Order(Order::move_to(vec![ship], goal, false)) }]);
    for _ in 0..300 {
        sim.step(&[]);
    }
    assert!(flat(place(sim, ship), goal) < n(40), "{:?} on its way from {pos:?} to {goal:?}", place(sim, ship));
}

#[test]
fn the_search_starts_anywhere_on_the_first_ring_inside_the_map_margin() {
    let search = |sim: &mut Sim, caster, rule: [i32; 4]| {
        let db = sim.content.clone().unwrap();
        let (caster, gate) = (sim.units.get(caster).unwrap().clone(), db.key("mouth").unwrap());
        sim.singularity_exit(&db, &caster, gate, rule.map(n))
    };
    let (mut sim, caster) = world(db(Profile::Sta2Classic, 300, true), 1000);
    let mut seen = Vec::new();
    for _ in 0..12 {
        let p = search(&mut sim, caster, [200, 300, 40, 16]).expect("open space");
        let r = flat(p, at(1000, 1000));
        assert!(r >= n(199) && r <= n(221), "the first ring starts within half a step past the minimum: {r:?}");
        seen.push((p.x.to_bits() >> 32, p.z.to_bits() >> 32));
    }
    seen.sort();
    seen.dedup();
    assert!(seen.len() > 6, "the start angle is random, not the caster's heading: {seen:?}");
    // The radius must stay below the maximum.
    assert_eq!(search(&mut sim, caster, [200, 200, 40, 16]), None);
    // A caster 50 from the west edge: only points whose box lies 100 inside count.
    let (mut sim, caster) = world(db(Profile::Sta2Classic, 300, true), 50);
    for _ in 0..12 {
        let p = search(&mut sim, caster, [200, 201, 0, 32]).expect("a point east of the caster");
        assert!(p.x > n(140), "{p:?}");
    }
}

/// The gate class's own placement test decides: its model box keeps clear of every object, not only of ships.
#[test]
fn the_gate_keeps_its_model_box_clear_of_other_objects() {
    for profile in FAMILY {
        let (mut sim, caster) = world(db(profile, 400, true), 1000);
        for (x, z) in [(1180, 1000), (820, 1000), (1000, 1180)] {
            put(&mut sim, "rock", NEUTRAL, at(x, z));
        }
        for _ in 0..12 {
            let db = sim.content.clone().unwrap();
            let (caster, gate) = (sim.units.get(caster).unwrap().clone(), db.key("mouth").unwrap());
            let p = sim.singularity_exit(&db, &caster, gate, [n(150), n(400), n(40), n(16)]).expect("the south is open");
            for u in sim.units.iter() {
                let gap = (u.pos.x - p.x).abs().max((u.pos.z - p.z).abs());
                let half = if u.id == caster.id { n(20) } else { n(60) };
                assert!(gap >= half + n(40), "{profile:?}: {p:?} against {:?}", u.pos);
            }
        }
    }
}

#[test]
fn the_ship_comes_out_of_the_gate_and_the_gate_closes_behind_it() {
    for profile in FAMILY {
        let (mut sim, caster) = world(db(profile, 400, true), 1000);
        let events = sim.step(&[fire(caster)]).events;
        let (gate, ship) = (find(&sim, "mouth").unwrap(), find(&sim, "visitor").unwrap());
        assert!(events.iter().any(|e| matches!(e, SimEvent::WormholeOpening { gate: g } if *g == gate)), "{profile:?}");
        assert!(events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, target: Target::Entity(t), .. } if (*shooter, *t) == (caster, gate))),
            "{profile:?}: the shot goes to the gate");
        let mouth = place(&sim, gate);
        assert_eq!(sim.units.get(ship).unwrap().owner, NEUTRAL);
        assert!(sim.wormhole_transit.is_stuffed(ship) && place(&sim, ship).x < n(0), "{profile:?}: inside the gate, off the map");
        // Its own partner, and no player's ship may enter.
        assert!(sim.gate_pairs().contains(&(gate, gate)));
        assert!(!sim.gate_lets_in(gate, PlayerId(0)) && sim.gate_lets_in(gate, NEUTRAL));
        let mut emerged = None;
        for _ in 0..ALL_OUT {
            sim.step(&[]);
            if emerged.is_none() && !sim.wormhole_transit.is_stuffed(ship) {
                emerged = Some(place(&sim, ship));
            }
        }
        let emerged = emerged.expect("the ship came out");
        assert!(flat(emerged, mouth) < n(30), "{profile:?}: out of the gate's mouth {mouth:?}, not beside it: {emerged:?}");
        assert!(sim.units.get(gate).is_none(), "{profile:?}: the gate has closed and is gone");
        is_free(&mut sim, ship);
    }
}

/// A gate whose class does not expire closes and stays, and its ship is out all the same.
#[test]
fn a_gate_that_does_not_expire_stays_closed() {
    let (mut sim, caster) = world(db(Profile::Sta2Classic, 400, false), 1000);
    let (gate, ship) = open(&mut sim, caster);
    for _ in 0..ALL_OUT {
        sim.step(&[]);
    }
    assert!(sim.units.get(gate).is_some());
    assert_eq!(sim.wormhole_transit.gates[&gate].state, crate::wormholes::transit::GateState::Closed);
    is_free(&mut sim, ship);
}

/// Hostile to every other kind whoever owns it, and the others to it. It hunts nobody: it stays by its gate and fires
/// at what comes into its reach.
#[test]
fn the_ship_waits_by_its_gate_and_fights_every_other_kind_in_reach() {
    for profile in FAMILY {
        let (mut sim, caster) = world(db(profile, 400, true), 1000);
        put(&mut sim, "other", PlayerId(1), at(100, 1900));
        let (_, ship) = open(&mut sim, caster);
        sim.despawn_removed(caster);
        for _ in 0..ALL_OUT {
            let inside = sim.wormhole_transit.is_stuffed(ship);
            let events = sim.step(&[]).events;
            assert!(!inside || !events.iter().any(|e| matches!(e, SimEvent::Fired { .. })), "{profile:?}: not from inside the gate");
        }
        let rest = place(&sim, ship);
        for _ in 0..600 {
            sim.step(&[]);
        }
        assert!(flat(place(&sim, ship), rest) < n(5), "{profile:?}: nobody is near, so it stays: {rest:?} -> {:?}", place(&sim, ship));
        let east = if rest.x > n(1000) { -1 } else { 1 };
        let near = |dx: i32, dz: i32| Vec3 { x: rest.x + n(east * dx), z: rest.z + n(dz), ..rest };
        let other = put(&mut sim, "other", PlayerId(1), near(100, 0));
        let kin = put(&mut sim, "visitor", PlayerId(1), near(0, 100));
        let mut shots = std::collections::BTreeSet::new();
        for _ in 0..100 {
            for e in sim.step(&[]).events {
                if let SimEvent::Fired { shooter, target: Target::Entity(target), .. } = e {
                    shots.insert((shooter, target));
                }
            }
        }
        assert!(shots.contains(&(ship, other)) && shots.contains(&(other, ship)), "{profile:?}: {shots:?}");
        assert!(!shots.contains(&(ship, kin)) && !shots.contains(&(kin, ship)), "{profile:?}: {shots:?}");
    }
}

/// Hit from beyond its own reach it goes after the shooter, as an idle craft of a player does; not in Roots, whose idle
/// craft do so at high movement autonomy only.
#[test]
fn the_ship_goes_after_who_hits_it() {
    for (profile, answers) in [(Profile::Sta2Classic, true), (Profile::Fo3, true), (Profile::Fo4, false)] {
        let (mut sim, caster) = world(db(profile, 400, true), 1000);
        let (_, ship) = open(&mut sim, caster);
        sim.despawn_removed(caster);
        for _ in 0..ALL_OUT {
            sim.step(&[]);
        }
        let rest = place(&sim, ship);
        let side = if rest.x > n(1000) { -1 } else { 1 };
        let sniper = put(&mut sim, "sniper", PlayerId(1), Vec3 { x: rest.x + n(side * 400), ..rest });
        for _ in 0..200 {
            sim.step(&[]);
        }
        assert_eq!(sim.weapons.attack_of(ship) == Some(sniper), answers, "{profile:?}");
        assert_eq!(flat(place(&sim, ship), rest) > n(50), answers, "{profile:?}: {rest:?} -> {:?}", place(&sim, ship));
    }
}

/// No clear spot: nothing opens. Stock Armada II spends energy and reload all the same; Roots spends nothing.
#[test]
fn without_a_clear_spot_only_stock_armada_two_spends_the_shot() {
    for (profile, left) in [(Profile::Sta2Classic, 170), (Profile::Fo4, 200)] {
        let (mut sim, caster) = world(db(profile, 150, true), 1000);
        sim.step(&[fire(caster)]);
        assert!(find(&sim, "mouth").is_none() && find(&sim, "visitor").is_none(), "{profile:?}");
        assert_eq!(sim.specials.energy_of(caster).unwrap_or(n(200)), n(left), "{profile:?}");
        // The caster is not held by it.
        sim.set_target(caster, Some(at(1200, 1000)));
        for _ in 0..300 {
            sim.step(&[]);
        }
        assert!(flat(place(&sim, caster), at(1200, 1000)) < n(40), "{profile:?}");
    }
}

/// The gate goes early, at every stage of the way out: the ship is back on the map and flies.
#[test]
fn a_gate_that_goes_early_leaves_its_ship_free() {
    for ticks in [0, 5, 20, 40, 60, 90, 120] {
        let (mut sim, caster) = world(db(Profile::Sta2Classic, 400, true), 1000);
        let (gate, ship) = open(&mut sim, caster);
        let mouth = place(&sim, gate);
        for _ in 0..ticks {
            sim.step(&[]);
        }
        let out = !sim.wormhole_transit.in_transit(ship);
        sim.despawn_removed(gate);
        sim.step(&[]);
        assert!(out || flat(place(&sim, ship), mouth) < n(200), "{ticks}: {:?}", place(&sim, ship));
        is_free(&mut sim, ship);
    }
}

/// The ship is destroyed on its way out: its gate still closes and goes.
#[test]
fn a_gate_whose_ship_is_destroyed_closes() {
    for ticks in [0, 20, 40, 60, 90] {
        let (mut sim, caster) = world(db(Profile::Sta2Classic, 400, true), 1000);
        let (gate, ship) = open(&mut sim, caster);
        for _ in 0..ticks {
            sim.step(&[]);
        }
        sim.despawn_removed(ship);
        for _ in 0..ALL_OUT {
            sim.step(&[]);
        }
        assert!(sim.units.get(gate).is_none(), "{ticks}");
        assert!(!sim.enemy_of_all.contains(ship));
    }
}

/// The caster is lost, or its player beaten, while the gate opens: the ship comes out all the same.
#[test]
fn the_ship_comes_out_when_its_caster_is_gone() {
    let (mut sim, caster) = world(db(Profile::Sta2Classic, 400, true), 1000);
    let (gate, ship) = open(&mut sim, caster);
    sim.despawn_removed(caster);
    assert!(!sim.units.iter().any(|u| u.owner == PlayerId(0)));
    for _ in 0..ALL_OUT {
        sim.step(&[]);
    }
    assert!(sim.units.get(gate).is_none());
    is_free(&mut sim, ship);
}

/// Saved and loaded at every stage, the match goes on as it would have.
#[test]
fn a_save_half_way_goes_on_the_same() {
    for ticks in [0, 20, 40, 60, 90, 200] {
        let (mut sim, caster) = world(db(Profile::Sta2Classic, 400, true), 1000);
        put(&mut sim, "other", PlayerId(1), at(1000, 1400));
        let (_, ship) = open(&mut sim, caster);
        for _ in 0..ticks {
            sim.step(&[]);
        }
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap_or_else(|e| panic!("{ticks}: {e:?}"));
        assert!(loaded.enemy_of_all.contains(ship));
        for t in 0..400 {
            sim.step(&[]);
            loaded.step(&[]);
            assert_eq!(sim.digest(), loaded.digest(), "saved after {ticks}, tick {t}");
        }
    }
}
