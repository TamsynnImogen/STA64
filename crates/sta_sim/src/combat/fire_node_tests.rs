//! An Armada II family shot leaves from its weapon's usable node nearest the target; a planet
//! across a node's line of fire makes that node unusable; a weapon with no usable node does not
//! fire and keeps its reload (read from the executable, static). Armada I and Native keep the
//! unit's centre.

use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{DefRef, Hardpoint, MapDef, Profile, UnitDef};
use std::sync::Arc;

fn v3(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

const FAR: Vec3 = Vec3 { x: Fixed::from_int(100), y: Fixed::ZERO, z: Fixed::ZERO };
const NEAR: Vec3 = Vec3 { x: Fixed::from_int(-50), y: Fixed::ZERO, z: Fixed::from_int(150) };

struct Duel {
    db: Arc<ContentDb>,
    sim: Sim,
    shooter: EntityId,
    target: EntityId,
}

/// A shooter at the origin facing +z whose one mount lists a node far from the target first
/// and a near one second (`nodes`), and an unarmed target 200 ahead. `resolved`: the lists were
/// read from a model.
fn duel(profile: Profile, nodes: Vec<Vec3>, resolved: bool) -> Duel {
    let mut u = UnitDef::new("ship", "craft");
    u.hull = Fixed::from_int(100_000);
    u.hardpoints = vec![Hardpoint { weapon: DefRef::new("bolt"), node: "fx_mount".into(), arc: None }];
    if !nodes.is_empty() {
        u.hit_hardpoints.origins = vec![(0, nodes)];
    }
    u.hit_hardpoints.resolved = resolved;
    u.sensor = Fixed::from_int(2000);
    u.radius = Fixed::from_int(12);
    let mut hulk = UnitDef::new("hulk", "craft");
    hulk.hull = Fixed::from_int(100_000);
    hulk.radius = Fixed::from_int(12);
    let mut planet = UnitDef::new("fx_world", "planet");
    planet.planet_role = Some(sta_content::PlanetRole::Producer);
    planet.radius = Fixed::from_int(25);
    let mut w = WeaponDef::new("bolt", "pulse", WeaponKind::Projectile);
    w.damage = Fixed::from_int(5);
    w.range = Fixed::from_int(1000);
    w.shot_speed = Fixed::from_int(30);
    w.refire = 30;
    let d = Arc::new(ContentDb::builder().profile(profile).features(profile.features()).unit(u).unit(hulk).unit(planet).weapon(w).build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&d), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let shooter = sim.spawn_def(d.key("ship").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let target = sim.spawn_def(d.key("hulk").unwrap(), PlayerId(1), v3(0, 200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    Duel { db: d, sim, shooter, target }
}

impl Duel {
    fn planet(&mut self, at: Vec3) -> EntityId {
        let key = self.db.key("fx_world").unwrap();
        self.sim.spawn_def(key, crate::world::NEUTRAL, at, (Fixed::ZERO, Fixed::ONE)).unwrap()
    }

    /// Run with an attack order until the shooter fires: the shot's start and its `ShotNodes`
    /// firing index. `None`: nothing fired within `ticks`.
    fn first_shot(&mut self, ticks: u64) -> Option<(Vec3, Option<u16>)> {
        let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![self.shooter], target: self.target }) };
        for tick in 0..ticks {
            let cmds = if tick == 0 { vec![order.clone()] } else { Vec::new() };
            let events = self.sim.step(&cmds).events;
            if !events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == self.shooter)) {
                continue;
            }
            let start = self.sim.weapons.shots.iter().find(|s| s.shooter == self.shooter).map(|s| s.pos).expect("a flown shot");
            let firing = events.iter().find_map(|e| match e {
                SimEvent::ShotNodes { shooter, firing, .. } if *shooter == self.shooter => Some(*firing),
                _ => None,
            }).flatten();
            return Some((start, firing));
        }
        None
    }

    fn at(&self, local: Vec3) -> Vec3 {
        crate::combat::fire_node::on_unit(self.sim.unit(self.shooter).unwrap(), local)
    }
}

const A2: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

#[test]
fn a_shot_leaves_from_the_listed_node_nearest_the_target() {
    for profile in A2 {
        let mut duel = duel(profile, vec![FAR, NEAR], true);
        let (start, firing) = duel.first_shot(200).expect("fired");
        assert_eq!(start, duel.at(NEAR), "{profile:?}: the second listed node is nearer the target");
        assert_eq!(firing, Some(1), "{profile:?}: the client is told which node");
    }
}

#[test]
fn the_first_listed_node_wins_a_tie() {
    let mirror = Vec3 { x: -FAR.x, ..FAR };
    let mut duel = duel(Profile::Fo4, vec![FAR, mirror], true);
    let (start, firing) = duel.first_shot(200).expect("fired");
    assert_eq!((start, firing), (duel.at(FAR), Some(0)));
}

#[test]
fn a_planet_across_the_nearest_node_s_line_moves_the_shot_to_another_node() {
    for profile in A2 {
        let mut duel = duel(profile, vec![FAR, NEAR], true);
        // Across the line from the near node to the target, clear of the far node's line.
        duel.planet(v3(-30, 172));
        let (start, firing) = duel.first_shot(200).expect("fired");
        assert_eq!((start, firing), (duel.at(FAR), Some(0)), "{profile:?}");
    }
}

#[test]
fn a_planet_across_every_node_s_line_stops_the_weapon_without_a_reload() {
    for profile in A2 {
        let mut duel = duel(profile, vec![FAR, NEAR], true);
        let planet = duel.planet(v3(0, 170));
        assert_eq!(duel.first_shot(120), None, "{profile:?}: no node can fire");
        let tick = duel.sim.clock;
        assert!(duel.sim.weapons.mount_ready(duel.shooter, 0).is_none_or(|ready| ready <= tick), "{profile:?}: the mount stays ready");
        // The planet leaves the line: the weapon fires on the next tick.
        duel.sim.units.get_mut(planet).unwrap().pos = v3(5000, 5000);
        let fired_at = duel.sim.clock;
        assert!(duel.first_shot(1).is_some(), "{profile:?}: fires at once, at {fired_at}");
    }
}

#[test]
fn a_planet_does_not_block_the_line_to_itself() {
    let mut duel = duel(Profile::Sta2Classic, vec![FAR, NEAR], true);
    let world = duel.planet(v3(0, 200));
    let planets = crate::combat::fire_node::Planets::of(&duel.db, &duel.sim.units);
    assert!(!planets.block(Vec3::ZERO, v3(0, 200), world), "the target itself");
    assert!(planets.block(Vec3::ZERO, v3(0, 400), duel.target), "another planet's sphere");
    assert!(!planets.block(Vec3::ZERO, v3(0, 170), duel.target), "the segment ends short of the sphere");
}

#[test]
fn a_weapon_without_a_usable_node_never_fires_in_the_armada_two_family() {
    for profile in A2 {
        assert_eq!(duel(profile, Vec::new(), true).first_shot(200), None, "{profile:?}: an empty or all-unknown list");
    }
    // Without a model STA64 has no nodes to choose from: the centre stands in.
    let mut duel = duel(Profile::Sta2Classic, Vec::new(), false);
    let (start, firing) = duel.first_shot(200).expect("fired");
    assert_eq!((start, firing), (Vec3::ZERO, None));
}

#[test]
fn native_keeps_the_unit_s_centre_and_ignores_planets() {
    let mut duel = duel(Profile::Native, Vec::new(), true);
    duel.planet(v3(0, 100));
    let (start, firing) = duel.first_shot(200).expect("Native fires without a node and through a planet");
    assert_eq!((start, firing), (Vec3::ZERO, None));
}

#[test]
fn armada_one_and_native_choose_no_node() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let duel = duel(profile, vec![FAR, NEAR], true);
        let sim = &duel.sim;
        let (u, t) = (sim.unit(duel.shooter).unwrap(), sim.unit(duel.target).unwrap());
        let def = duel.db.unit(u.def).unwrap();
        let planets = crate::combat::fire_node::Planets::of(&duel.db, &sim.units);
        assert_eq!(crate::combat::fire_node::choose(&duel.db, def, 0, u, t, &planets), Some(crate::combat::fire_node::Muzzle::Centre), "{profile:?}");
    }
}
