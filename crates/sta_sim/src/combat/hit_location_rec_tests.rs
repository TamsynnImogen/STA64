//! The hit locations shots and beams in flight carry (rolled when they were made) survive a
//! snapshot, and a corrupt record of them is refused.

use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{MapDef, Profile, UnitDef};
use std::sync::Arc;

fn db() -> Arc<ContentDb> {
    let mut u = UnitDef::new("ship", "craft");
    u.hull = Fixed::from_int(1000);
    u.hardpoints = vec![
        sta_content::Hardpoint { weapon: sta_content::DefRef::new("gun"), node: "root".into(), arc: None },
        sta_content::Hardpoint { weapon: sta_content::DefRef::new("torp"), node: "root".into(), arc: None },
    ];
    let mut gun = WeaponDef::new("gun", "phaser", WeaponKind::Beam);
    gun.duration = 20;
    let torp = WeaponDef::new("torp", "torpedo", WeaponKind::Projectile);
    Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features())
        .unit(u).weapon(gun).weapon(torp).build().unwrap())
}

/// Two ships, with a shot and a beam from the first in flight at the second, each carrying a location.
fn scene() -> (Sim, Arc<ContentDb>) {
    let d = db();
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let ship = d.key("ship").unwrap();
    let a = sim.spawn_def(ship, PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let b = sim.spawn_def(ship, PlayerId(1), Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(300) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let w = &mut sim.weapons;
    w.next_shot = 1;
    w.shots.push(Shot {
        id: 1, shooter: a, weapon: d.key("torp").unwrap(), target: b, pos: Vec3::ZERO, step: Fixed::ONE,
        damage: Fixed::ONE, flight: None, location: Some(AimLocation::System(2)), aim_node: Some(1),
    });
    w.beams.push(Beam {
        shooter: a, weapon: d.key("gun").unwrap(), target: b, ends: 500, damage: Fixed::ONE, range: Fixed::from_int(1000),
        a1_aim: None, location: Some(AimLocation::Crew),
    });
    (sim, d)
}

#[test]
fn locations_of_shots_and_beams_in_flight_survive_a_snapshot() {
    let (mut sim, d) = scene();
    let rec = sim.weapons.hit_locations_rec();
    assert_eq!(rec, (vec![(1, AimLocation::System(2).index())], vec![(0, AimLocation::Crew.index())]));
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(d)).unwrap();
    assert_eq!(restored.weapons.hit_locations_rec(), rec);
    assert_eq!(restored.weapons.shots[0].location, Some(AimLocation::System(2)));
    assert_eq!(restored.weapons.beams[0].location, Some(AimLocation::Crew));
    assert_eq!(restored.digest(), sim.digest(), "the carried locations are part of the digest");
    for _ in 0..30 {
        sim.step(&[]);
        restored.step(&[]);
        assert_eq!(restored.digest(), sim.digest(), "both step to the same state");
    }
}

#[test]
fn the_location_is_part_of_the_digest() {
    let (mut sim, _) = scene();
    let before = sim.digest();
    sim.weapons.shots[0].location = Some(AimLocation::Hull);
    assert_ne!(sim.digest(), before);
}

#[test]
fn a_corrupt_hit_location_record_is_refused() {
    let (sim, _) = scene();
    let fresh = || {
        let mut w = sim.weapons.clone();
        for s in &mut w.shots { s.location = None; }
        for b in &mut w.beams { b.location = None; }
        w
    };
    assert!(fresh().restore_hit_locations((vec![(1, 4)], vec![(0, 6)])), "a valid record loads");
    assert!(fresh().restore_hit_locations((Vec::new(), Vec::new())), "an empty record loads");
    assert!(!fresh().restore_hit_locations((vec![(9, 0)], Vec::new())), "a shot that is not in flight");
    assert!(!fresh().restore_hit_locations((Vec::new(), vec![(3, 0)])), "a beam past those in flight");
    assert!(!fresh().restore_hit_locations((vec![(1, 7)], Vec::new())), "a location past the hull");
    assert!(!fresh().restore_hit_locations((Vec::new(), vec![(0, 9)])), "a beam location past the hull");
    assert!(!fresh().restore_hit_locations((vec![(1, 0), (1, 1)], Vec::new())), "shot rows out of order");
    assert!(!fresh().restore_hit_locations((Vec::new(), vec![(0, 0), (0, 1)])), "beam rows out of order");
}

#[test]
fn the_aim_node_of_a_shot_in_flight_survives_a_snapshot_and_is_digested() {
    let (sim, d) = scene();
    assert_eq!(sim.weapons.aim_nodes_rec(), [(1, 1)]);
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(d)).unwrap();
    assert_eq!(restored.weapons.shots[0].aim_node, Some(1));
    let mut other = sim.weapons.clone();
    other.shots[0].aim_node = Some(0);
    let digest = |w: &Weapons| { let mut h = Fnv::new(); w.hash_into(&mut h); h.0 };
    assert_ne!(digest(&other), digest(&sim.weapons), "the aim node is part of the digest");
}

#[test]
fn a_corrupt_aim_node_record_is_refused() {
    let (sim, _) = scene();
    let fresh = || {
        let mut w = sim.weapons.clone();
        for s in &mut w.shots { s.aim_node = None; }
        w
    };
    assert!(fresh().restore_aim_nodes(vec![(1, 3)]), "a valid record loads");
    assert!(fresh().restore_aim_nodes(Vec::new()), "an empty record loads");
    assert!(!fresh().restore_aim_nodes(vec![(9, 0)]), "a shot that is not in flight");
    assert!(!fresh().restore_aim_nodes(vec![(1, 0), (1, 1)]), "rows out of order");
    let mut unrolled = fresh();
    unrolled.shots[0].location = None;
    assert!(!unrolled.restore_aim_nodes(vec![(1, 0)]), "a shot that rolled no location");
}
