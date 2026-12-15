//! Armada I passive system repair (bench batch 5, measured on the original).

use std::sync::Arc;

use sta_content::{ContentDb, Profile, RaceRepair, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, TICK_HZ};

use crate::command::Subsystem;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// A craft whose weapons have 10 hit points and whose shield generator has 40, both with a
/// whole-system `RepairTime` of 40; race strength 1.25, `repairYellow` 2 (invented values).
fn game(profile: Profile) -> (Sim, EntityId) {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    let mut craft = UnitDef::new("fx_mender", "craft");
    craft.race = "fx".into();
    craft.hull = Fixed::from_int(1000);
    craft.crew = Fixed::from_int(100);
    craft.maximum_crew = Some(Fixed::from_int(100));
    craft.system_hit_points[1] = Fixed::from_int(10);
    craft.system_hit_points[2] = Fixed::from_int(40);
    craft.repair.system_times[1] = Some(Fixed::from_int(40));
    craft.repair.system_times[2] = Some(Fixed::from_int(40));
    let race = RaceRepair { strength: Some(Fixed::from_f64(1.25)), yellow: Some(Fixed::from_int(2)), ..Default::default() };
    let db = b.unit(craft).build().unwrap();
    let rules = db.rules().clone().with_race_repairs(vec![("fx".into(), race)]);
    let db = Arc::new(db.with_rules(rules));
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(sta_content::MapDef::empty()), content: Arc::clone(&db), players: vec![seat], options: GameOptions::default() });
    let id = sim.spawn_def(db.key("fx_mender").unwrap(), PlayerId(1), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id)
}

fn on(sim: &Sim, id: EntityId, sub: Subsystem) -> bool {
    sim.subsystem_state(id, sub).unwrap().0
}

fn run(sim: &mut Sim, seconds: u32) {
    for _ in 0..seconds * TICK_HZ {
        sim.step(&[]);
    }
}

/// Both destroyed systems come back together after 40 x 1.25 = 50 s, whatever their hit points.
#[test]
fn destroyed_systems_come_back_together_after_the_race_scaled_time() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Shields)));
    assert!(!on(&sim, id, Subsystem::Weapons) && !on(&sim, id, Subsystem::Shields));
    run(&mut sim, 49);
    assert!(!on(&sim, id, Subsystem::Weapons), "weapons still down at 49 s");
    assert!(!on(&sim, id, Subsystem::Shields), "shield generator still down at 49 s");
    run(&mut sim, 2);
    assert!(on(&sim, id, Subsystem::Weapons), "weapons back at 51 s");
    assert!(on(&sim, id, Subsystem::Shields), "shield generator back at 51 s");
    assert_eq!(sim.subsystem_state(id, Subsystem::Shields).unwrap().1, Fixed::ZERO);
}

/// At yellow crew the race's `repairYellow` scales the time too: 40 x 1.25 x 2 = 100 s.
#[test]
fn yellow_crew_slows_the_passive_repair_by_the_race_factor() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    sim.units.get_mut(id).unwrap().crew = Some([Fixed::from_int(30), Fixed::from_int(100)]);
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    run(&mut sim, 99);
    assert!(!on(&sim, id, Subsystem::Weapons), "still down at 99 s");
    run(&mut sim, 2);
    assert!(on(&sim, id, Subsystem::Weapons), "back at 101 s");
}

/// A system a script switched off keeps its switch: the passive repair mends its points but never
/// switches it on; a destroyed one beside it comes back.
#[test]
fn a_damaged_system_a_script_switched_off_stays_off() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Shields, Fixed::from_int(10)));
    assert!(sim.edit_subsystem_switch(id, Subsystem::Shields, false));
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    run(&mut sim, 60);
    assert!(on(&sim, id, Subsystem::Weapons), "the destroyed system is back");
    let (switched_on, damage) = sim.subsystem_state(id, Subsystem::Shields).unwrap();
    assert!(!switched_on && damage == Fixed::ZERO, "mended but still off: {damage:?}");
    assert_eq!(sim.held_system_rows(), vec![(id, 1 << 2)], "and still reported as switched off");
}

/// The Armada II family has no passive repair here (not compared): the damage stays.
#[test]
fn the_armada_ii_family_keeps_its_damage() {
    let (mut sim, id) = game(Profile::Sta2Classic);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
    run(&mut sim, 20);
    assert_eq!(sim.subsystem_state(id, Subsystem::Weapons).unwrap().1, Fixed::from_int(5));
}
