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
