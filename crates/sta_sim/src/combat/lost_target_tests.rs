//! What an attack does once its target is gone (`rules::an_attack_outlives_its_target`). Invented classes: the
//! shooter's guns reach 400 and its sensors 1200, unless a test says otherwise.

use std::sync::Arc;

use sta_content::{ContentDb, Profile};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};

use crate::command::{AlertState, Command, CommandKind, Edit, Order};
use crate::event::SimEvent;
use crate::movement::approach_tests;
use crate::orders::Job;
use crate::view::{Relation, UnitFlags};
use crate::{Sim, WorldSource};

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const ME: PlayerId = PlayerId(1);
const FOE: PlayerId = PlayerId(2);

fn n(i: i32) -> Fixed {
    Fixed::from_int(i)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

struct Scene {
    sim: Sim,
    ship: EntityId,
    first: EntityId,
    second: EntityId,
}

/// The ship attacks the first enemy, beside it; the second stands `distance` ahead.
fn scene_with(db: ContentDb, distance: i32, level: AlertState) -> Scene {
    let mut sim = approach_tests::sim(db);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let ship = sim.spawn_def(db.key("st_destroy").unwrap(), ME, v(0, 0), AHEAD).unwrap();
    let target = db.key("st_target").unwrap();
    let first = sim.spawn_def(target, FOE, v(200, 0), AHEAD).unwrap();
    let second = sim.spawn_def(target, FOE, v(0, distance), AHEAD).unwrap();
    for id in [first, second] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(UnitFlags::ENGINES_OFF, true);
    }
    sim.edit_alert(ship, level);
    let attack = Command { player: ME, seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target: first }) };
    WorldSource::step(&mut sim, &[attack]);
    assert_eq!(sim.weapons.attack_of(ship), Some(first));
    Scene { sim, ship, first, second }
}

fn scene(profile: Profile, distance: i32, level: AlertState) -> Scene {
    scene_with(approach_tests::db(profile, Some(1100)), distance, level)
}

fn script(edit: Edit) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(edit) }
}

impl Scene {
    /// Runs `ticks` ticks, the first with `commands`; the shots of the ship.
    fn run(&mut self, commands: &[Command], ticks: u32) -> usize {
        let mut shots = 0;
        for tick in 0..ticks {
            let events = WorldSource::step(&mut self.sim, if tick == 0 { commands } else { &[] }).events;
            shots += events.iter().filter(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == self.ship)).count();
        }
        shots
    }

    fn first_dies(&mut self) {
        let gone = script(Edit::Remove(self.first));
        self.run(&[gone], 3);
    }

    fn goes_on(&self) -> bool {
        matches!(self.sim.scripted.job(self.ship), Some(Job::AttackAny))
    }

    fn distance(&self) -> Fixed {
        let (a, b) = (self.sim.unit(self.ship).unwrap().pos, self.sim.unit(self.second).unwrap().pos);
        let (dx, dz) = (a.x - b.x, a.z - b.z);
        (dx * dx + dz * dz).sqrt()
    }
}

#[test]
fn an_attack_goes_over_to_an_enemy_the_ship_sees_and_ends_without_one() {
    for profile in ARMADA_TWO {
        // Seen but out of gun reach: the ship closes in and fires.
        let mut s = scene(profile, 1000, AlertState::Red);
        s.first_dies();
        assert!(s.goes_on(), "{profile:?}");
        assert_eq!(s.sim.weapons.attack_of(s.ship), Some(s.second), "{profile:?}");
        assert!(s.run(&[], 30 * 20) > 0, "{profile:?}: fires");
        assert!(s.distance() < n(500), "{profile:?}: closed in to {:?}", s.distance());
        // That one gone too, the attack ends.
        let gone = script(Edit::Remove(s.second));
        s.run(&[gone], 3);
        assert!(!s.goes_on() && s.sim.weapons.attack_of(s.ship).is_none(), "{profile:?}: ends");

        // Out of sensor reach: it ends and the ship stays.
        let mut s = scene(profile, 1500, AlertState::Red);
        s.first_dies();
        assert!(!s.goes_on(), "{profile:?}: too far");
        s.run(&[], 30 * 5);
        assert!(s.sim.weapons.attack_of(s.ship).is_none() && s.distance() > n(1400), "{profile:?}: stays");
    }
}

/// The reach is the larger one of sensors and guns, for an enemy the ship's side sees.
#[test]
fn guns_that_outreach_the_sensors_decide_the_reach() {
    for profile in ARMADA_TWO {
        for (distance, on) in [(350, true), (450, false)] {
            let base = approach_tests::db(profile, Some(1100));
            let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
            for w in base.weapons() {
                b = b.weapon(w.clone());
            }
            for u in base.units() {
                let mut u = u.clone();
                if u.odf == "st_destroy" {
                    u.sensor = n(100);
                }
                b = b.unit(u);
            }
            let mut s = scene_with(b.build().unwrap().with_rules(base.rules().clone()), distance, AlertState::Red);
            // An own ship with long sensors shows it the enemies; its weapons are off.
            let seer = s.sim.content.as_ref().unwrap().key("st_seer").unwrap();
            let seer = s.sim.spawn_def(seer, ME, v(0, -1000), AHEAD).unwrap();
            let u = s.sim.units.get_mut(seer).unwrap();
            u.flags = u.flags.with(UnitFlags::WEAPONS_OFF, true).with(UnitFlags::ENGINES_OFF, true);
            s.first_dies();
            assert_eq!(s.goes_on(), on, "{profile:?}: {distance}");
        }
    }
}

#[test]
fn an_attack_whose_target_changes_sides_goes_over_too() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, 1000, AlertState::Red);
        assert!(s.sim.transfer_owner(PlayerId::SCRIPT, s.first, ME) && s.sim.set_perceived_owner(s.first, ME));
        s.run(&[], 2);
        assert!(s.goes_on(), "{profile:?}");
        assert_eq!(s.sim.weapons.attack_of(s.ship), Some(s.second), "{profile:?}: captured");

        // Both become allies: there is nobody left to attack.
        let mut s = scene(profile, 1000, AlertState::Red);
        assert!(s.sim.set_relation(ME, FOE, Relation::Ally));
        s.run(&[], 2);
        assert!(!s.goes_on() && s.sim.weapons.attack_of(s.ship).is_none(), "{profile:?}: allied");
    }
}

/// At yellow alert the ship closes in on the next enemy but fires only after a hit on itself.
#[test]
fn at_yellow_alert_the_ship_holds_its_fire_at_the_next_enemy_until_it_is_hit() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, 1000, AlertState::Yellow);
        s.first_dies();
        assert!(s.goes_on(), "{profile:?}");
        assert_eq!(s.run(&[], 30 * 20), 0, "{profile:?}: holds its fire");
        assert!(s.goes_on() && s.distance() < n(500), "{profile:?}: closed in to {:?}", s.distance());
        s.sim.alerts.stamp(s.ship, s.sim.clock);
        assert!(s.run(&[], 30 * 5) > 0, "{profile:?}: answers");
    }
}

#[test]
fn at_green_alert_the_attack_ends_with_its_target() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, 300, AlertState::Green);
        s.first_dies();
        assert!(!s.goes_on() && s.sim.weapons.attack_of(s.ship).is_none(), "{profile:?}");
        assert_eq!(s.run(&[], 30 * 5), 0, "{profile:?}");
    }
}

/// A queued course is flown when the target is gone, whoever else is in sight (STA64's choice).
#[test]
fn a_queued_move_follows_the_attack() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, 1000, AlertState::Red);
        let on = Command { player: ME, seq: 1, kind: CommandKind::Order(Order::move_to(vec![s.ship], v(0, -900), true)) };
        s.run(&[on], 1);
        s.first_dies();
        assert!(!s.goes_on(), "{profile:?}");
        s.run(&[], 30 * 20);
        assert!(s.sim.unit(s.ship).unwrap().pos.z < n(-700), "{profile:?}: {:?}", s.sim.unit(s.ship).unwrap().pos);
    }
}

#[test]
fn an_attack_still_ends_with_its_target_outside_the_armada_two_family() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let mut s = scene(profile, 1000, AlertState::Red);
        s.first_dies();
        assert!(!s.goes_on(), "{profile:?}");
    }
}

/// A queued move given after the ship went over to another enemy waits for that one only.
#[test]
fn a_move_queued_during_the_next_fight_follows_that_enemy() {
    for profile in ARMADA_TWO {
        let mut s = scene(profile, 1000, AlertState::Red);
        let third = s.sim.content.as_ref().unwrap().key("st_target").unwrap();
        s.sim.spawn_def(third, FOE, v(300, 1000), AHEAD).unwrap();
        s.first_dies();
        let on = Command { player: ME, seq: 1, kind: CommandKind::Order(Order::move_to(vec![s.ship], v(0, -900), true)) };
        s.run(&[on], 2);
        let enemy = s.sim.weapons.attack_of(s.ship).expect("fights on");
        s.run(&[script(Edit::Remove(enemy))], 3);
        assert!(!s.goes_on() && s.sim.weapons.attack_of(s.ship).is_none(), "{profile:?}: no further enemy");
        s.run(&[], 30 * 25);
        assert!(s.sim.unit(s.ship).unwrap().pos.z < n(-700), "{profile:?}: {:?}", s.sim.unit(s.ship).unwrap().pos);
    }
}

/// A human's attack leaves a target that has lost its crew for the living enemy near it.
#[test]
fn a_humans_attack_goes_over_when_its_target_loses_its_crew() {
    for profile in ARMADA_TWO {
        let base = approach_tests::db(profile, Some(1100));
        let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
        for w in base.weapons() {
            b = b.weapon(w.clone());
        }
        for u in base.units() {
            let mut u = u.clone();
            u.crew = n(100);
            b = b.unit(u);
        }
        let mut s = scene_with(b.build().unwrap().with_rules(base.rules().clone()), 1000, AlertState::Red);
        let lost = script(Edit::UnitCrew(s.first, Fixed::ZERO));
        s.run(&[lost], 2);
        assert!(s.sim.subsystems.get(s.first).is_some_and(|r| r.derelict), "{profile:?}: derelict");
        assert!(s.goes_on(), "{profile:?}");
        assert_eq!(s.sim.weapons.attack_of(s.ship), Some(s.second), "{profile:?}");
    }
}

/// An attack that has gone over to another enemy is saved and restored.
#[test]
fn it_survives_a_snapshot() {
    let mut s = scene(Profile::Fo4, 1000, AlertState::Yellow);
    s.first_dies();
    let db = Arc::clone(s.sim.content.as_ref().unwrap());
    let mut back = Sim::from_snapshot(&s.sim.snapshot(), Some(db)).unwrap();
    for _ in 0..60 {
        WorldSource::step(&mut s.sim, &[]);
        WorldSource::step(&mut back, &[]);
    }
    assert_eq!(back.digest(), s.sim.digest());
}
