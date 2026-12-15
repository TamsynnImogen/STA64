//! Armada I passive system repair (bench batch 5, measured on the original).

use std::sync::Arc;

use sta_content::{ContentDb, Profile, RaceRepair, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3, TICK_HZ};

use crate::command::Subsystem;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// A craft whose weapons have 10 hit points and whose shield generator has 40, both with a
/// whole-system `RepairTime` of 60; race strength 1.5, `repairYellow` 1.5.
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
    craft.repair.system_times[1] = Some(Fixed::from_int(60));
    craft.repair.system_times[2] = Some(Fixed::from_int(60));
    let race = RaceRepair { strength: Some(Fixed::from_f64(1.5)), yellow: Some(Fixed::from_f64(1.5)), ..Default::default() };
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

/// Both destroyed systems come back together after 60 x 1.5 = 90 s, whatever their hit points.
#[test]
fn destroyed_systems_come_back_together_after_the_race_scaled_time() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Shields)));
    assert!(!on(&sim, id, Subsystem::Weapons) && !on(&sim, id, Subsystem::Shields));
    run(&mut sim, 89);
    assert!(!on(&sim, id, Subsystem::Weapons), "weapons still down at 89 s");
    assert!(!on(&sim, id, Subsystem::Shields), "shield generator still down at 89 s");
    run(&mut sim, 2);
    assert!(on(&sim, id, Subsystem::Weapons), "weapons back at 91 s");
    assert!(on(&sim, id, Subsystem::Shields), "shield generator back at 91 s");
    assert_eq!(sim.subsystem_state(id, Subsystem::Shields).unwrap().1, Fixed::ZERO);
}

/// At yellow crew the race's `repairYellow` scales the time too: 60 x 1.5 x 1.5 = 135 s.
#[test]
fn yellow_crew_slows_the_passive_repair_by_the_race_factor() {
    let (mut sim, id) = game(Profile::Sta1Classic);
    sim.units.get_mut(id).unwrap().crew = Some([Fixed::from_int(30), Fixed::from_int(100)]);
    assert!(sim.a1_script_destroy(id, Some(Subsystem::Weapons)));
    run(&mut sim, 133);
    assert!(!on(&sim, id, Subsystem::Weapons), "still down at 133 s");
    run(&mut sim, 3);
    assert!(on(&sim, id, Subsystem::Weapons), "back at 136 s");
}

/// The Armada II family has no passive repair here (not compared): the damage stays.
#[test]
fn the_armada_ii_family_keeps_its_damage() {
    let (mut sim, id) = game(Profile::Sta2Classic);
    assert!(sim.edit_subsystem_damage(id, Subsystem::Weapons, Fixed::from_int(5)));
    run(&mut sim, 20);
    assert_eq!(sim.subsystem_state(id, Subsystem::Weapons).unwrap().1, Fixed::from_int(5));
}
