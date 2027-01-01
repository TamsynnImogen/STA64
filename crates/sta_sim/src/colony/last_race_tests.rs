//! `Planet.oldRace`: the race whose people a planet still shows. Invented names and values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, PlanetRole, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::WorldSource;
use crate::colony::PlanetRow;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};

/// A planet nobody holds, with two seats of the races `zeta` and `eta`.
fn sim(profile: Profile) -> (Sim, EntityId) {
    let mut globe = UnitDef::new("t_globe", "planet");
    globe.planet_role = Some(PlanetRole::Producer);
    globe.hull = Fixed::from_int(100);
    let db = Arc::new(ContentDb::builder().profile(profile).unit(globe).build().unwrap());
    let seat = |id, race: &str| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: race.into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0, "zeta"), seat(1, "eta")],
        options: GameOptions::default(),
    });
    let id = sim.spawn_def(db.key("t_globe").unwrap(), NEUTRAL, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id)
}

fn hold(sim: &mut Sim, id: EntityId, owner: PlayerId, people: i32) {
    sim.units.get_mut(id).unwrap().owner = owner;
    sim.colonies.planets.insert(id, PlanetRow { population: Fixed::from_int(people), colonizer: None });
}

fn race(sim: &Sim, id: EntityId) -> Option<String> {
    sim.view().mission_objects.last_race(id).map(str::to_owned)
}

fn run(sim: &mut Sim, steps: u32) {
    for _ in 0..steps {
        sim.step(&[]);
    }
}

#[test]
fn a_planet_keeps_its_last_holders_race_while_that_ones_people_leave() {
    let (mut sim, id) = sim(Profile::Fo4);
    run(&mut sim, 5);
    assert_eq!(race(&sim, id), None, "nobody ever held it");
    assert!(sim.last_races.is_empty(), "nothing saved or hashed");
    hold(&mut sim, id, PlayerId(0), 400);
    run(&mut sim, 1);
    assert_eq!(race(&sim, id).as_deref(), Some("zeta"), "the first holder's at once");
    // 400 people at 200 a second: all there after two seconds.
    run(&mut sim, 65);
    assert_eq!(sim.last_races.rows()[0].2, Fixed::from_int(400));
    hold(&mut sim, id, PlayerId(1), 400);
    run(&mut sim, 55);
    assert_eq!(race(&sim, id).as_deref(), Some("zeta"), "its people are still leaving");
    // Held by nobody: nothing moves, and a load keeps it.
    hold(&mut sim, id, NEUTRAL, 0);
    run(&mut sim, 30);
    assert_eq!(race(&sim, id).as_deref(), Some("zeta"));
    let mut sim = {
        let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(back.digest(), sim.digest());
        assert_eq!(back.last_races, sim.last_races);
        back
    };
    hold(&mut sim, id, PlayerId(1), 400);
    run(&mut sim, 8);
    assert_eq!(race(&sim, id).as_deref(), Some("eta"), "the people are gone: the new holder's");
}

#[test]
fn a_planet_without_people_takes_the_new_holders_race_in_one_update() {
    let (mut sim, id) = sim(Profile::Fo4);
    hold(&mut sim, id, PlayerId(0), 0);
    run(&mut sim, 3);
    assert_eq!(race(&sim, id).as_deref(), Some("zeta"));
    hold(&mut sim, id, PlayerId(1), 0);
    run(&mut sim, 1);
    assert_eq!(race(&sim, id).as_deref(), Some("eta"));
}

#[test]
fn people_lost_under_the_same_race_go_at_once() {
    let mut row = Row { race: "zeta".into(), people: Fixed::from_int(300) };
    row.step("Zeta", Fixed::from_int(20));
    assert_eq!(row, Row { race: "zeta".into(), people: Fixed::from_int(20) });
}

/// Only the Roots loader reads the race: no other game counts it.
#[test]
fn only_roots_counts_the_last_race() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Native] {
        let (mut sim, id) = sim(profile);
        sim.units.get_mut(id).unwrap().owner = PlayerId(0);
        run(&mut sim, 2);
        assert!(sim.last_races.is_empty(), "{profile:?}");
    }
}

#[test]
fn bad_rows_are_refused_and_a_removed_planet_takes_its_row_along() {
    let (mut sim, id) = sim(Profile::Fo4);
    let row = |id, race: &str, people| (id, race.to_owned(), Fixed::from_int(people));
    assert!(LastRaces::restore(vec![row(id, "zeta", 0)], &sim.units).is_some());
    for bad in [vec![row(id, "", 0)], vec![row(id, "zeta", -1)], vec![row(EntityId(9999), "zeta", 0)], vec![row(id, "zeta", 0), row(id, "eta", 0)]] {
        assert!(LastRaces::restore(bad.clone(), &sim.units).is_none(), "{bad:?}");
    }
    hold(&mut sim, id, PlayerId(0), 0);
    run(&mut sim, 1);
    assert!(!sim.last_races.is_empty());
    let remove = crate::command::Command {
        player: PlayerId::SCRIPT,
        seq: 1,
        kind: crate::command::CommandKind::Edit(crate::command::Edit::Remove(id)),
    };
    sim.step(&[remove]);
    assert!(sim.last_races.is_empty());
}
