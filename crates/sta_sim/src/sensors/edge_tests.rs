//! Large objects are seen by their edge ([`edge_radius`]).

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const SENSOR: i32 = 300;

fn fx(n: i32) -> Fixed {
    Fixed::from_int(n)
}

/// The limit on the empty map.
fn limit() -> Fixed {
    edge_limit(MapDef::empty().bounds)
}

/// A scout, two armed ships (one weapon fires at a point) and stations at, just over and far over the limit. Seat 1 is a
/// computer player.
fn game(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for (name, at_point) in [("beam", None), ("mortar", Some(true))] {
        let mut w = WeaponDef::new(name, "phaser", WeaponKind::Beam);
        (w.range, w.damage, w.refire) = (fx(10_000), fx(1), 10);
        w.base.targets.location = at_point;
        b = b.weapon(w);
    }
    for (name, weapon) in [("scout", None), ("gunship", Some("beam")), ("bombard", Some("mortar"))] {
        let mut u = UnitDef::new(name, "craft");
        (u.hull, u.sensor) = (fx(1000), fx(SENSOR));
        u.hardpoints = weapon.map(|w| Hardpoint { weapon: DefRef::new(w), node: "hp01".into(), arc: None }).into_iter().collect();
        b = b.unit(u);
    }
    for (name, radius) in [("at_limit", limit()), ("over", limit() + Fixed::ONE), ("huge", limit() * fx(4))] {
        let mut u = UnitDef::new(name, "starbase");
        (u.hull, u.build_radius) = (fx(100_000), radius);
        b = b.unit(u);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = |n, control| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control };
    let sim = Sim::from_setup(&GameSetup {
        seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(),
        players: vec![seat(0, Control::Human), seat(1, Control::Ai("skirmish".into()))], options: GameOptions::default(),
    });
    (sim, db)
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: Fixed) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), Vec3 { x, y: Fixed::ZERO, z: Fixed::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn sees(sim: &Sim, seat: u8, id: EntityId) -> bool {
    let view = sim.view();
    let seen = view.visible_to(PlayerId(seat)).iter().any(|u| u.id == id);
    assert_eq!(seen, view.scanned_by(PlayerId(seat)).iter().any(|u| u.id == id), "no allies here: the own scan agrees");
    seen
}

fn by_edge(profile: Profile) -> bool {
    profile != Profile::Sta1Classic
}

/// Above the limit any part of the circle in sight shows the object, to a person and to the computer player alike; at
/// the limit its middle decides, as in Armada I for every size.
#[test]
fn an_object_over_the_limit_is_seen_by_its_edge() {
    for profile in Profile::ALL {
        for seat in [0, 1] {
            for (name, radius) in [("at_limit", Fixed::ZERO), ("over", limit() + Fixed::ONE), ("huge", limit() * fx(4))] {
                let reach = fx(SENSOR) + if by_edge(profile) { radius } else { Fixed::ZERO };
                for (x, seen) in [(reach - Fixed::ONE, true), (reach, false), (reach + Fixed::ONE, false)] {
                    let (mut sim, _) = game(profile);
                    spawn(&mut sim, "scout", seat, Fixed::ZERO);
                    let station = spawn(&mut sim, name, 1 - seat, x);
                    assert_eq!(sees(&sim, seat, station), seen, "{profile:?} seat {seat} {name} at {x:?}");
                }
            }
        }
    }
}

/// The spot under its middle stays out of sight, and the view answers for the circle as the pass does.
#[test]
fn the_spot_under_the_middle_stays_out_of_sight() {
    let (mut sim, db) = game(Profile::Sta2Classic);
    spawn(&mut sim, "scout", 0, Fixed::ZERO);
    let x = fx(SENSOR) + limit() * fx(2);
    let station = spawn(&mut sim, "huge", 1, x);
    let view = sim.view();
    let map = view.sight.as_ref().unwrap();
    let radius = edge_radius(&db, db.unit(db.key("huge").unwrap()).unwrap(), MapDef::empty().bounds).unwrap();
    assert!(sees(&sim, 0, station) && map.reaches(PlayerId(0), x, Fixed::ZERO, radius));
    assert!(!map.covers(PlayerId(0), x, Fixed::ZERO));
}

/// Out of sight it is not shown: having been seen, and ground that is only uncovered (`clearsFog = 0`), do not count.
#[test]
fn a_large_object_seen_before_is_not_seen_now() {
    let (mut sim, _) = game(Profile::Sta2Classic);
    let scout = spawn(&mut sim, "scout", 0, Fixed::ZERO);
    let station = spawn(&mut sim, "huge", 1, fx(SENSOR) + limit());
    sim.step(&[]);
    assert!(sees(&sim, 0, station));
    sim.units.get_mut(scout).unwrap().pos.x = fx(-5000);
    sim.step(&[]);
    assert!(!sees(&sim, 0, station));
}

/// A cloaked object stays unseen, large or not, and one shown to a detector goes by its middle.
#[test]
fn a_cloaked_large_object_goes_by_its_middle() {
    for detector in [false, true] {
        for (x, middle) in [(fx(SENSOR) + limit(), false), (fx(SENSOR - 1), true)] {
            let (mut sim, _) = game(Profile::Sta2Classic);
            let scout = spawn(&mut sim, "scout", 0, Fixed::ZERO);
            let station = spawn(&mut sim, "huge", 1, x);
            sim.units.get_mut(station).unwrap().flags.0 |= UnitFlags::CLOAKED.0;
            let mut inputs = Inputs::read(&sim.units, sim.content.as_deref(), Diplomacy::new(&sim.players, &sim.relations), &sim.specials, &sim.subsystems, sim.tick, sim.bounds);
            inputs.seers.iter_mut().find(|s| s.id == scout).unwrap().detector = detector;
            let seen = sight(&inputs).shared.iter().any(|(p, ids)| *p == PlayerId(0) && ids.contains(&station));
            assert_eq!(seen, detector && middle, "detector {detector}, middle in range {middle}");
        }
    }
}

/// A station whose edge is in sight can be shot at, but a weapon that fires at a point (`targetLocation`) waits until
/// the middle is in sight.
#[test]
fn a_weapon_that_fires_at_a_point_waits_for_the_middle() {
    for (ship, x, fires) in [
        ("gunship", fx(SENSOR) + limit(), true),
        ("bombard", fx(SENSOR) + limit(), false),
        ("bombard", fx(SENSOR - 50), true),
    ] {
        let (mut sim, _) = game(Profile::Sta2Classic);
        let id = spawn(&mut sim, ship, 0, Fixed::ZERO);
        let station = spawn(&mut sim, "huge", 1, x);
        let attack = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![id], target: station }) };
        let mut fired = false;
        for t in 0..400 {
            let out = sim.step(if t == 0 { std::slice::from_ref(&attack) } else { &[] });
            fired |= out.events.iter().any(|e| matches!(e, SimEvent::Fired { .. }));
        }
        assert_eq!(fired, fires, "{ship} at {x:?}");
    }
}
