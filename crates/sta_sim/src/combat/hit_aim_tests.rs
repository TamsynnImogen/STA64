//! An Armada II family shot fires from its mount's listed node nearest the target, chooses the
//! rolled location's aim node nearest that, and flies to that node (read from the executable,
//! static).

use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{DefRef, Hardpoint, MapDef, Profile, Rules, UnitDef};
use std::sync::Arc;

fn v3(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// A shooter whose one mount lists a node far from the target first and a near one second, and
/// a target whose every hit rolls to the engines, with an engines node on each side.
fn duel() -> (Sim, EntityId, EntityId) {
    let mut features = Profile::Sta2Classic.features();
    features.crew_loss_on_hit = true;
    let mut u = UnitDef::new("ship", "craft");
    u.hull = Fixed::from_int(100_000);
    u.system_hit_points = [Fixed::from_int(1000); 5];
    u.casualty.system_hit_percent[0] = Fixed::from_int(100);
    u.casualty.hull_hit_percent = Some(Fixed::ZERO);
    u.hardpoints = vec![Hardpoint { weapon: DefRef::new("bolt"), node: "far".into(), arc: None }];
    u.hit_hardpoints.origins = vec![(0, vec![v3(100, 0), v3(-50, 150)])];
    u.hit_hardpoints.locations[0] = vec![v3(40, 0), v3(-40, 0)];
    u.sensor = Fixed::from_int(2000);
    u.radius = Fixed::from_int(12);
    // The same hull with its engine nodes listed the other way round, and one without any.
    let mut mirrored = UnitDef { odf: "mirrored".into(), ..u.clone() };
    mirrored.hit_hardpoints.locations[0].reverse();
    let mut plain = UnitDef { odf: "plain".into(), ..u.clone() };
    plain.hit_hardpoints.locations[0].clear();
    let mut w = WeaponDef::new("bolt", "pulse", WeaponKind::Projectile);
    w.damage = Fixed::from_int(5);
    w.range = Fixed::from_int(1000);
    w.shot_speed = Fixed::from_int(300);
    w.refire = 30;
    let mut rules = Rules::default();
    rules.cfg.shield_damage_protection = Some(Fixed::ONE);
    let d = Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(features).unit(u).unit(mirrored).unit(plain).weapon(w).build().unwrap().with_rules(rules));
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let ship = d.key("ship").unwrap();
    let a = sim.spawn_def(ship, PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let b = sim.spawn_def(ship, PlayerId(1), v3(0, 200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, a, b)
}

#[test]
fn a_shot_flies_to_the_aim_node_nearest_the_mount_s_node_nearest_the_target() {
    let (mut sim, a, b) = duel();
    let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![a], target: b }) };
    let mut node = None;
    for tick in 0..300 {
        let cmds = if tick == 0 { vec![order.clone()] } else { Vec::new() };
        let events = sim.step(&cmds).events;
        if node.is_none() {
            node = sim.weapons.shots.iter().find(|s| s.shooter == a).map(|s| s.aim_node);
        }
        let centre = sim.unit(b).unwrap().pos;
        if let Some(at) = events.iter().find_map(|e| match e {
            SimEvent::Hit { target, by, at, .. } if *target == b && *by == a => Some(*at),
            _ => None,
        }) {
            // The mount's second node is the one near the target; from it the engines node on
            // the left is the nearer. The mount's first node would have chosen the right one.
            assert_eq!(node, Some(Some(1)), "the aim node is chosen when the shot is made");
            assert_eq!(at, Vec3 { x: centre.x - Fixed::from_int(40), ..centre }, "the shot lands on that node, not the centre");
            return;
        }
    }
    panic!("no hit landed");
}

/// A shot whose target is replaced on its way picks its node again on the new unit's list, and goes to the centre of a
/// unit that lists none. Before: it kept the old list's index.
#[test]
fn a_shot_at_a_replaced_target_picks_its_node_on_the_new_unit() {
    for (class, expected) in [("ship", Some(1)), ("mirrored", Some(0)), ("plain", None)] {
        let (mut sim, a, b) = duel();
        let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![a], target: b }) };
        sim.step(&[order]);
        for _ in 0..300 {
            if sim.weapons.shots.iter().any(|s| s.shooter == a) {
                break;
            }
            sim.step(&[]);
        }
        let node = |sim: &Sim| sim.weapons.shots.iter().find(|s| s.shooter == a).map(|s| (s.target, s.aim_node));
        assert_eq!(node(&sim), Some((b, Some(1))), "the left node of the first target");
        let db = Arc::clone(sim.content().unwrap());
        let new = sim.spawn_def(db.key(class).unwrap(), PlayerId(1), v3(0, 200), (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.weapons.retarget_replacement_shots(&db, &sim.units, b, new);
        assert_eq!(node(&sim), Some((new, expected)), "{class}");
    }
}
