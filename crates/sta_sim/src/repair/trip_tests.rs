//! The way to a repair yard is watched like any move (`watchdog`): a ship that cannot get there leaves the line, and
//! one that waits its turn does not.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, RaceBoarding, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const SEAT: PlayerId = PlayerId(1);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// A yard with a berth and a cruiser of `radius` whose shields never recharge and whose hull takes `rate` per point to
/// mend.
fn content(profile: Profile, radius: i32, rate: f64) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let boarding = RaceBoarding { retreat_strength: Fixed::from_f64(0.3), ..RaceBoarding::default() };
    let rules = fake.rules().clone().with_race_boarding(vec![("fx".into(), boarding)]);
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        match u.odf.as_str() {
            "fx_yard" => {
                u.repair.repair_facility = Some(true);
                u.radius = Fixed::from_int(120);
            }
            "fx_cruiser" => {
                u.radius = Fixed::from_int(radius);
                u.hull = Fixed::from_int(100);
                u.shields.max = Fixed::from_int(200);
                u.shields.recharge = Fixed::ZERO;
                u.stats.health_rate = Some(Fixed::from_f64(rate));
            }
            _ => {}
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_rules(rules))
}

fn game(content: Arc<ContentDb>, control: Control, regions: Vec<Region>, bounds: Option<(Vec3, Vec3)>) -> Sim {
    let mut map = MapDef::empty();
    map.regions = regions;
    if let Some(bounds) = bounds {
        map.bounds = bounds;
    }
    let seat = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let players = vec![seat(1, control), seat(2, Control::Human)];
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content, players, options: GameOptions::default() })
}

/// Asteroid fields that overlap in a square round the origin.
fn ring() -> Vec<Region> {
    (-3..=3).flat_map(|i| [v(i * 400, 1200), v(i * 400, -1200), v(1200, i * 400), v(-1200, i * 400)]).map(|centre| {
        Region { kind: RegionKind::AsteroidField, odf: "fx_rocks".into(), shape: RegionShape::Sphere { centre, radius: Fixed::from_int(400) } }
    }).collect()
}

fn put(sim: &mut Sim, odf: &str, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    sim.spawn_def(key, SEAT, at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn order(sim: &mut Sim, order: Order) -> Vec<SimEvent> {
    sim.step(&[Command { player: SEAT, seq: 1, kind: CommandKind::Order(order) }]).events
}

/// Step until the ship is in no yard's line, `seconds` at most; the events.
fn until_out_of_line(sim: &mut Sim, ship: EntityId, seconds: u32) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..seconds * TICK_HZ {
        events.extend(sim.step(&[]).events);
        if sim.repairs().yard_of(ship).is_none() {
            break;
        }
    }
    events
}

fn ended(events: &[SimEvent], ship: EntityId) -> usize {
    events.iter().filter(|e| matches!(e, SimEvent::OrderAbandoned { id } if *id == ship)).count()
}

/// The watch may plan the way anew twice, each time a long way round the ring.
const LIMIT: u32 = 400;

#[test]
fn a_players_ship_that_cannot_get_to_its_yard_leaves_the_line_and_is_reported() {
    for profile in Profile::ALL {
        let mut sim = game(content(profile, 60, 2.0), Control::Human, ring(), None);
        let yard = put(&mut sim, "fx_yard", Vec3::ZERO);
        let ship = put(&mut sim, "fx_cruiser", v(2200, 0));
        // Nothing but a yard brings the shields back; the hull mends on the way in some games.
        sim.units.get_mut(ship).unwrap().shields.now = [Fixed::ZERO; 4];
        order(&mut sim, Order::Repair { units: vec![ship], yard: Some(yard) });
        assert_eq!(sim.repairs().yard_of(ship), Some(yard), "{profile:?}");
        let events = until_out_of_line(&mut sim, ship, LIMIT);
        assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: still in line at {:?}", sim.unit(ship).unwrap().pos.to_f32());
        assert_eq!(ended(&events, ship), 1, "{profile:?}");
        assert!(events.iter().any(|e| matches!(e, SimEvent::OrderBlocked { id } if *id == ship)), "{profile:?}");
        for _ in 0..60 * TICK_HZ {
            sim.step(&[]);
            assert!(sim.repairs().yard_of(ship).is_none() && sim.unit(ship).unwrap().target.is_none(), "{profile:?}: it is free");
        }
        // Another order to the same yard is tried again.
        order(&mut sim, Order::Repair { units: vec![ship], yard: Some(yard) });
        assert_eq!(sim.repairs().yard_of(ship), Some(yard), "{profile:?}");
    }
}

/// The games whose idle computer ships go to repair of their own accord.
const RETREATING: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

#[test]
fn a_computers_ship_does_not_come_back_to_a_yard_it_did_not_get_to() {
    for profile in RETREATING {
        let content = content(profile, 60, 2.0);
        let mut sim = game(Arc::clone(&content), Control::Ai(String::new()), ring(), None);
        let yard = put(&mut sim, "fx_yard", Vec3::ZERO);
        let ship = put(&mut sim, "fx_cruiser", v(2200, 0));
        let u = sim.units.get_mut(ship).unwrap();
        (u.hull[0], u.shields.now) = (Fixed::from_int(20), [Fixed::ZERO; 4]);
        sim.step(&[]);
        sim.step(&[]);
        assert_eq!(sim.repairs().yard_of(ship), Some(yard), "{profile:?}: it retreats");
        until_out_of_line(&mut sim, ship, LIMIT);
        assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: still in line");

        // Neither of its own accord nor after another order, and a saved match knows.
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&content))).unwrap();
        assert_eq!(loaded.repairs(), sim.repairs(), "{profile:?}");
        let near = sim.unit(ship).unwrap().pos;
        let go = Order::Move { units: vec![ship], to: Vec3 { z: near.z + Fixed::from_int(100), ..near }, queue: false, mode: None };
        order(&mut sim, go.clone());
        order(&mut loaded, go);
        for _ in 0..90 * TICK_HZ {
            assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest, "{profile:?}");
            assert_eq!(sim.repairs().yard_of(ship), None, "{profile:?}: back in line");
        }

        // Another yard is open to it.
        let mut two = Sim::from_snapshot(&sim.snapshot(), Some(content)).unwrap();
        let open = put(&mut two, "fx_yard", v(3500, 0));
        two.step(&[]);
        two.step(&[]);
        assert_eq!(two.repairs().yard_of(ship), Some(open), "{profile:?}");
        until_out_of_line(&mut two, ship, LIMIT);
        let u = two.unit(ship).unwrap();
        assert!(u.hull[0] == u.hull[1], "{profile:?}: not repaired at the other yard");

        // From elsewhere there may be a way.
        sim.units.get_mut(ship).unwrap().pos = v(-2200, 0);
        sim.step(&[]);
        sim.step(&[]);
        assert_eq!(sim.repairs().yard_of(ship), Some(yard), "{profile:?}: it tries from the other side");
        // Nothing is left behind by a yard or ship that is gone.
        until_out_of_line(&mut sim, ship, LIMIT);
        assert!(!sim.repairs().unreached_rows().is_empty(), "{profile:?}");
        sim.repairs.remove_entity(yard);
        assert!(sim.repairs().unreached_rows().is_empty(), "{profile:?}");
    }
}

/// The first ship's repair takes minutes: those behind it wait, also where the map's edge leaves no room for the line
/// and puts the places of very large ships on one point, so that they push each other about.
#[test]
fn ships_waiting_behind_a_long_repair_keep_their_places() {
    let edge = |z: i32| Some((Vec3 { y: Fixed::from_int(-600), ..v(-8000, z) }, Vec3 { y: Fixed::from_int(600), ..v(8000, 8000) }));
    for profile in Profile::ALL {
        for (count, radius, bounds) in [(5, 60, None), (5, 60, edge(-600)), (9, 240, edge(-900))] {
            let case = format!("{profile:?}, {count} ships of {radius}, at the edge {}", bounds.is_some());
            let mut sim = game(content(profile, radius, 0.002), Control::Human, Vec::new(), bounds);
            let yard = put(&mut sim, "fx_yard", Vec3::ZERO);
            let ships: Vec<EntityId> = (0..count).map(|i| put(&mut sim, "fx_cruiser", v(700 + i % 3 * radius * 5 / 2, i / 3 * radius * 5 / 2 - 400))).collect();
            for &ship in &ships {
                sim.units.get_mut(ship).unwrap().hull[0] = Fixed::from_int(40);
            }
            order(&mut sim, Order::Repair { units: ships.clone(), yard: Some(yard) });
            for _ in 0..240 * TICK_HZ {
                let events = sim.step(&[]).events;
                for &ship in &ships {
                    assert_eq!(ended(&events, ship), 0, "{case}: {ship:?} lost its place at {:?} after {} s, line {:?}", sim.unit(ship).unwrap().pos.to_f32(), sim.tick / u64::from(TICK_HZ), sim.repairs().queue(yard));
                }
            }
            assert_eq!(sim.repairs().queue(yard), &ships[..], "{case}: the setting tests nothing");
        }
    }
}
