//! #1484: Armada I derelicts. A map's stored crew and hull (`MapObject::initial`), the derelict
//! latch on a crew write, the emptied health pool, and what a derelict stops doing. Authored
//! numbers, no stock values.

use super::casualty::A1_HEALTH_ZERO;
use crate::command::{Command, CommandKind, Edit};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, InitialState, MapDef, MapObject, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

fn fx(v: f64) -> Fixed {
    Fixed::from_f64(v)
}

fn db(profile: Profile) -> Arc<ContentDb> {
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    let mut ship = UnitDef::new("ship", "craft");
    ship.hull = Fixed::from_int(300);
    ship.shields.recharge = fx(1.5);
    ship.crew = Fixed::from_int(100);
    ship.race = "fx".into();
    b = b.unit(ship);
    Arc::new(b.build().unwrap())
}

fn object(x: i32, initial: Option<InitialState>) -> MapObject {
    MapObject {
        odf: "ship".into(),
        owner: Some(1),
        pos: Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO },
        heading: (Fixed::ZERO, Fixed::ONE),
        label: None,
        initial,
    }
}

fn world(profile: Profile, objects: Vec<MapObject>) -> Sim {
    let d = db(profile);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let map = MapDef { objects, ..MapDef::empty() };
    let setup = GameSetup { seed: 1, map: Arc::new(map), content: d, players: vec![seat(0), seat(1)], options: GameOptions::default() };
    Sim::from_setup(&setup)
}

fn ids(sim: &Sim) -> Vec<EntityId> {
    sim.units.iter().map(|u| u.id).collect()
}

fn script(sim: &mut Sim, e: Edit) {
    sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(e) }]);
}

fn derelict(sim: &Sim, id: EntityId) -> bool {
    sim.subsystems.get(id).is_some_and(|r| r.derelict)
}

fn state(crew: i32, hull: i32, max_hull: i32) -> Option<InitialState> {
    Some(InitialState { crew: Fixed::from_int(crew), hull: Fixed::from_int(hull), max_hull: Fixed::from_int(max_hull) })
}

#[test]
fn a_map_object_spawns_with_its_stored_crew_and_hull() {
    let sim = world(Profile::Sta1Classic, vec![object(0, state(30, 120, 250)), object(500, None)]);
    let [stored, plain] = ids(&sim)[..] else { panic!() };
    let u = sim.units.get(stored).unwrap();
    assert_eq!((u.crew, u.hull), (Some([Fixed::from_int(30), Fixed::from_int(100)]), [Fixed::from_int(120), Fixed::from_int(250)]));
    assert!(!derelict(&sim, stored));
    let u = sim.units.get(plain).unwrap();
    assert_eq!((u.crew, u.hull), (Some([Fixed::from_int(100); 2]), [Fixed::from_int(300); 2]), "no stored state: the definition's");
}

#[test]
fn a_stored_crewless_craft_spawns_derelict_at_health_zero_and_stays_there() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(0, 0, 250))]);
    let id = ids(&sim)[0];
    let u = sim.units.get(id).unwrap();
    assert_eq!(u.crew, Some([Fixed::ZERO, Fixed::from_int(100)]));
    assert_eq!(u.hull, [A1_HEALTH_ZERO, Fixed::from_int(250)], "alive at health 0");
    assert!(derelict(&sim, id));
    assert!(u.flags.contains(UnitFlags::WEAPONS_OFF) && u.flags.contains(UnitFlags::ENGINES_OFF));
    for _ in 0..50 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.get(id).unwrap().hull[0], A1_HEALTH_ZERO, "no regeneration while derelict");
}

#[test]
fn a_derelict_at_health_zero_dies_on_its_first_hit() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(0, 0, 250))]);
    let id = ids(&sim)[0];
    let db = sim.content.clone().unwrap();
    let mut events = vec![crate::SimEvent::Hit {
        target: id,
        by: id,
        weapon: sta_content::ContentKey::NONE,
        facing: 0,
        shield: Fixed::ZERO,
        hull: fx(0.5),
        at: Vec3::ZERO,
    }];
    let mut ctx = super::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies };
    let killed = super::damage::apply(&mut sim.units, &db, &mut events, 0, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[]);
    assert_eq!(killed.len(), 1);
}

#[test]
fn set_crew_latches_and_clears_derelict_on_armada_one() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(100, 150, 300))]);
    let id = ids(&sim)[0];
    script(&mut sim, Edit::UnitCrew(id, Fixed::ZERO));
    let u = sim.units.get(id).unwrap();
    assert!(derelict(&sim, id), "crew 0 latches");
    assert_eq!(u.hull[0], A1_HEALTH_ZERO, "the latch empties the health pool");
    assert!(u.flags.contains(UnitFlags::WEAPONS_OFF), "a derelict does not fire");
    // Health written while derelict stays: no regeneration.
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(150);
    for _ in 0..10 {
        sim.step(&[]);
    }
    assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::from_int(150));
    // Crew of 1 or more clears the latch; the health regenerates from where it is.
    script(&mut sim, Edit::UnitCrew(id, Fixed::from_int(5)));
    let u = sim.units.get(id).unwrap();
    assert!(!derelict(&sim, id));
    assert!(!u.flags.contains(UnitFlags::WEAPONS_OFF));
    assert!(u.hull[0] > Fixed::from_int(150) && u.hull[0] < Fixed::from_int(152), "{:?}", u.hull[0]);
    // Under 1 latches again.
    script(&mut sim, Edit::UnitCrew(id, fx(0.5)));
    assert!(derelict(&sim, id));
    assert_eq!(sim.units.get(id).unwrap().crew.unwrap()[0], Fixed::ZERO);
}

#[test]
fn a_crew_write_on_a_unit_already_derelict_leaves_its_health() {
    let mut sim = world(Profile::Sta1Classic, vec![object(0, state(0, 0, 300))]);
    let id = ids(&sim)[0];
    sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(80);
    script(&mut sim, Edit::UnitCrew(id, Fixed::ZERO));
    assert_eq!(sim.units.get(id).unwrap().hull[0], Fixed::from_int(80));
}

/// The fake content's armed units under the Armada I profile, two cruisers of enemy seats
/// 0 and 1, the first ordered to attack the second.
fn armed_attack() -> (Sim, EntityId, EntityId) {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(Profile::Sta1Classic).features(Profile::Sta1Classic.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        b = b.unit(u.clone());
    }
    let d = Arc::new(b.build().unwrap());
    // Human seats: a computer seat's idle craft would take an attack order of its own (#1483).
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control };
    let setup = GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0, Control::Human), seat(1, Control::Remote)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let key = d.key("fx_cruiser").unwrap();
    let at = |x| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::ZERO };
    let attacker = sim.spawn_def(key, PlayerId(0), at(0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let victim = sim.spawn_def(key, PlayerId(1), at(200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(crate::command::Order::Attack { units: vec![attacker], target: victim }) };
    sim.step(&[order]);
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim));
    (sim, attacker, victim)
}

/// Measured on the original: a unit latched by `SetCrew(0)` keeps its attack order while
/// derelict (without firing); a `SetCrew` that re-crews it leaves its order Stop.
#[test]
fn set_crew_keeps_a_derelicts_attack_order_and_re_crewing_it_stops_the_order() {
    let (mut sim, attacker, victim) = armed_attack();
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::ZERO));
    assert!(derelict(&sim, attacker));
    sim.step(&[]);
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim), "a derelict keeps its order");
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::from_int(30)));
    assert!(!derelict(&sim, attacker));
    assert_eq!(sim.weapons.attack_of(attacker), None, "re-crewed by SetCrew: Stop");
    // A crew write on a unit that is not derelict leaves the order alone.
    let (mut sim, attacker, victim) = armed_attack();
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::from_int(20)));
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim));
}

/// Measured on the original: an own transport that re-crews a derelict keeps its attack order.
#[test]
fn a_transport_that_re_crews_a_derelict_keeps_its_attack_order() {
    let (mut sim, attacker, victim) = armed_attack();
    script(&mut sim, Edit::UnitCrew(attacker, Fixed::ZERO));
    let db = sim.content.clone().unwrap();
    let party = super::boarding::Party { arrive: 0, seq: 0, target: attacker, size: Fixed::from_int(5), strength: Fixed::ONE, race: "fx".into(), team: PlayerId(0), source: attacker };
    sim.resolve_party(&db, party);
    assert!(!derelict(&sim, attacker));
    assert_eq!(sim.weapons.attack_of(attacker), Some(victim));
}
