//! An Armada II family shot leaves from its weapon's usable node nearest the target; a planet
//! across a node's line of fire makes that node unusable; a weapon with no usable node does not
//! fire and keeps its reload (read from the executable, static). Armada I's choice is in
//! `a1_fire_node_tests`; Native keeps the unit's centre.

use super::*;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::combat::fire_node::Asks;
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
fn a_planet_on_the_line_stops_a_shot_that_needs_a_clear_node_and_no_other() {
    use crate::combat::fire_node::{Muzzle, Planets, choose};
    use crate::combat::rules::ShotOrigin;
    for profile in Profile::ALL {
        let mut duel = duel(profile, vec![Vec3::ZERO], true);
        duel.planet(v3(0, 100));
        let sim = &duel.sim;
        let (u, t) = (sim.unit(duel.shooter).unwrap(), sim.unit(duel.target).unwrap());
        let shot = choose(&duel.db, duel.db.unit(u.def).unwrap(), 0, u, t, Asks { planets: &Planets::of(&duel.db, &sim.units), skip: None, range: Fixed::from_int(1000) });
        let expected = match ShotOrigin::of(profile) {
            ShotOrigin::Centre => Some(Muzzle::Centre),
            ShotOrigin::ClearNode => None,
            ShotOrigin::NodeInReach => Some(Muzzle::Node { index: 0, at: Vec3::ZERO }),
        };
        assert_eq!(shot, expected, "{profile:?}");
    }
}

#[test]
fn native_chooses_no_node() {
    let duel = duel(Profile::Native, vec![FAR, NEAR], true);
    let sim = &duel.sim;
    let (u, t) = (sim.unit(duel.shooter).unwrap(), sim.unit(duel.target).unwrap());
    let planets = crate::combat::fire_node::Planets::of(&duel.db, &sim.units);
    let asks = Asks { planets: &planets, skip: None, range: Fixed::from_int(1000) };
    assert_eq!(crate::combat::fire_node::choose(&duel.db, duel.db.unit(u.def).unwrap(), 0, u, t, asks), Some(crate::combat::fire_node::Muzzle::Centre));
}

#[test]
fn a_hardpoint_shift_cannon_alternates_between_its_best_two_usable_nodes() {
    // Three nodes: the near one, the far one, and one nearer still than the far one.
    let middle = v3(30, 120);
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let fired = |shift: bool| {
            let mut duel = duel(profile, vec![FAR, NEAR, middle], true);
            let mut w = duel.db.weapon(duel.db.key("bolt").unwrap()).unwrap().clone();
            w.fleet_policy.shift_hardpoint = shift;
            let rebuilt = rebuild(&duel.db, w);
            duel = Duel { sim: duel_sim(&rebuilt), db: rebuilt, shooter: duel.shooter, target: duel.target };
            let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![duel.shooter], target: duel.target }) };
            let mut nodes = Vec::new();
            for tick in 0..200 {
                let cmds = if tick == 0 { vec![order.clone()] } else { Vec::new() };
                for e in duel.sim.step(&cmds).events {
                    if let SimEvent::ShotNodes { shooter, firing, .. } = e && shooter == duel.shooter {
                        nodes.push(firing);
                    }
                }
            }
            nodes
        };
        let shifted = fired(true);
        assert!(shifted.len() >= 4, "{profile:?}: {shifted:?}");
        assert!(shifted.iter().step_by(2).all(|n| *n == Some(1)) && shifted.iter().skip(1).step_by(2).all(|n| *n == Some(2)),
            "{profile:?}: the best and second best alternate: {shifted:?}");
        let plain = fired(false);
        assert!(!plain.is_empty() && plain.iter().all(|n| *n == Some(1)), "{profile:?}: without the flag the best every time: {plain:?}");
    }
}

#[test]
fn a_hardpoint_shift_cannon_reuses_its_last_node_when_no_other_is_usable() {
    let mut duel = duel(Profile::Fo4, vec![FAR, NEAR], true);
    let (u, t) = (duel.sim.unit(duel.shooter).unwrap().clone(), duel.sim.unit(duel.target).unwrap().clone());
    let def = duel.db.unit(u.def).unwrap().clone();
    let db = Arc::clone(&duel.db);
    let pick = |skip, planets: &crate::combat::fire_node::Planets| crate::combat::fire_node::choose(&db, &def, 0, &u, &t, Asks { planets, skip, range: Fixed::from_int(1000) }).and_then(|m| m.index());
    assert_eq!(pick(Some(1), &crate::combat::fire_node::Planets::of(&db, &duel.sim.units)), Some(0), "the last node is passed over");
    duel.planet(v3(30, 100)); // across the far node's line only
    assert_eq!(pick(Some(1), &crate::combat::fire_node::Planets::of(&db, &duel.sim.units)), Some(1), "no other usable node: the last one fires again");
}

/// An artillery round starts at the listed node nearest the point it is aimed at in the original games, planet or not,
/// so it lands sooner than from the craft's centre; without a node the weapon does not fire. Native keeps the centre.
#[test]
fn an_artillery_round_leaves_from_the_node_nearest_its_point() {
    let near = v3(0, 150);
    for profile in Profile::ALL {
        // `None`: nothing fired; else the ticks from the shot to its landing.
        let flight = |nodes: Vec<Vec3>, at_unit: bool, planet: bool| -> Option<u64> {
            let duel = duel(profile, nodes, true);
            let mut shell = WeaponDef::new("bolt", "artillery", WeaponKind::Projectile);
            shell.base.targets.location = Some(true);
            (shell.range, shell.shot_speed, shell.refire) = (Fixed::from_int(1000), Fixed::from_int(300), 90);
            shell.initial_shot_delay_modifier = Some(Fixed::ZERO);
            shell.ground_ordnance = Some(sta_content::def::GroundOrdnance { explosion: "blast".into(), radius: Fixed::from_int(10), life: 180, blast: None });
            let mut db = rebuild(&duel.db, shell);
            if planet {
                // Only a craft that can move takes the order at the point; the others fire at the enemy they pick,
                // and a planet across that line holds the shot.
                let mut builder = ContentDb::builder().profile(db.profile()).features(db.features().clone());
                for def in db.units() {
                    let mut def = def.clone();
                    if def.odf == "ship" {
                        def.movement.max_speed = Fixed::ONE;
                    }
                    builder = builder.unit(def);
                }
                for def in db.weapons() {
                    builder = builder.weapon(def.clone());
                }
                db = Arc::new(builder.build().unwrap());
            }
            let mut duel = Duel { sim: duel_sim(&db), db, ..duel };
            if planet {
                duel.planet(v3(0, 170));
            }
            use crate::command::{Command, CommandKind, Order};
            let units = vec![duel.shooter];
            let order = if at_unit { Order::Attack { units, target: duel.target } } else { Order::AttackPoint { units, at: v3(0, 200) } };
            let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) };
            let mut fired = None;
            for tick in 0..300 {
                let events = duel.sim.step(if tick == 0 { std::slice::from_ref(&order) } else { &[] }).events;
                if fired.is_none() && events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == duel.shooter)) {
                    fired = Some(tick);
                }
                if let Some(at) = fired.filter(|_| events.iter().any(|e| matches!(e, SimEvent::GroundImpact { .. }))) {
                    return Some(tick - at);
                }
            }
            assert!(fired.is_none(), "{profile:?}: the round never landed");
            None
        };
        let node = profile != Profile::Native;
        for at_unit in [false, true] {
            let (from_node, from_centre) = (flight(vec![FAR, near], at_unit, false), flight(vec![Vec3::ZERO], at_unit, false));
            let saved = from_centre.unwrap() - from_node.unwrap();
            // 150 of the 200 units at ten a tick.
            assert_eq!(saved, if node { 15 } else { 0 }, "{profile:?}, at a unit: {at_unit}");
        }
        assert_eq!(flight(Vec::new(), false, false).is_none(), node, "{profile:?}: no node, no shot");
        assert!(flight(vec![near], false, true).is_some(), "{profile:?}: a planet stops no fire at a point");
    }
}

/// `db` with `weapon` in place of its weapon of the same name.
fn rebuild(db: &ContentDb, weapon: WeaponDef) -> Arc<ContentDb> {
    let mut builder = ContentDb::builder().profile(db.profile()).features(db.features().clone());
    for def in db.units() {
        builder = builder.unit(def.clone());
    }
    for def in db.weapons() {
        builder = builder.weapon(if def.odf == weapon.odf { weapon.clone() } else { def.clone() });
    }
    Arc::new(builder.build().unwrap())
}

/// A sim on `db` with the shooter and target of [`duel`] at their places.
fn duel_sim(db: &Arc<ContentDb>) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(db), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    sim.spawn_def(db.key("ship").unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim.spawn_def(db.key("hulk").unwrap(), PlayerId(1), v3(0, 200), (Fixed::ZERO, Fixed::ONE)).unwrap();
    sim
}

/// The approach scene's content with a planet class added.
fn with_planet(profile: Profile) -> Arc<ContentDb> {
    let base = crate::movement::approach_tests::db(profile, Some(1100));
    let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
    for def in base.units() {
        builder = builder.unit(def.clone());
    }
    for def in base.weapons() {
        builder = builder.weapon(def.clone());
    }
    let mut planet = UnitDef::new("fx_world", "planet");
    planet.planet_role = Some(sta_content::PlanetRole::Producer);
    planet.radius = Fixed::from_int(25);
    Arc::new(builder.unit(planet).build().unwrap().with_rules(base.rules().clone()))
}

#[test]
fn an_ordered_attacker_behind_a_planet_keeps_closing() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let db = with_planet(profile);
        let mut sim = crate::movement::approach_tests::sim_with(Arc::clone(&db));
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let s = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), Vec3::ZERO, ahead).unwrap();
        let t = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v3(0, 300), ahead).unwrap();
        sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, v3(0, 150), ahead).unwrap();
        let order = crate::command::Command { player: PlayerId(1), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![s], target: t }) };
        let mut moved = false;
        for tick in 0..90 {
            let cmds = if tick == 0 { vec![order.clone()] } else { Vec::new() };
            sim.step(&cmds);
            moved |= sim.unit(s).unwrap().speed > Fixed::ZERO;
        }
        // In range (the scene without the planet stands still: `approach_tests`), but the planet
        // is across the line: the attacker keeps closing instead of standing silent.
        assert!(moved, "{profile:?}");
    }
}

#[test]
fn the_best_target_behind_a_planet_holds_the_fire() {
    // The choice does not ask for planets, only the shot does (read from the executable, static).
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = with_planet(profile);
        let mut sim = crate::movement::approach_tests::sim_with(Arc::clone(&db));
        let ahead = (Fixed::ZERO, Fixed::ONE);
        sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), Vec3::ZERO, ahead).unwrap();
        let hidden = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v3(0, 150), ahead).unwrap();
        let clear = sim.spawn_def(db.key("st_target").unwrap(), PlayerId(2), v3(300, 0), ahead).unwrap();
        sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, v3(0, 90), ahead).unwrap();
        let mut fired = Vec::new();
        for _ in 0..200 {
            for e in sim.step(&[]).events {
                if let SimEvent::Fired { shooter: EntityId(1), target: crate::event::Target::Entity(t), .. } = e {
                    fired.push(t);
                }
            }
        }
        assert_eq!(fired, [], "{profile:?}: {hidden:?}, the nearer of two equals, holds the fire at {clear:?}");
    }
}

#[test]
fn a_hardpoint_shift_cannon_s_last_node_survives_a_snapshot() {
    let base = duel(Profile::Fo4, vec![FAR, NEAR], true);
    let mut w = base.db.weapon(base.db.key("bolt").unwrap()).unwrap().clone();
    w.fleet_policy.shift_hardpoint = true;
    let db = rebuild(&base.db, w);
    let mut sim = duel_sim(&db);
    let (s, t) = (base.shooter, base.target);
    let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![s], target: t }) };
    sim.step(&[order]);
    while sim.weapons.shift_nodes_rec().is_empty() {
        sim.step(&[]);
    }
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(restored.weapons.shift_nodes_rec(), sim.weapons.shift_nodes_rec());
    for _ in 0..90 {
        assert_eq!(restored.step(&[]).view.digest, sim.step(&[]).view.digest);
    }
}

#[test]
fn a_mount_whose_weapon_changed_forgets_the_last_node() {
    let base = duel(Profile::Fo4, vec![FAR, NEAR], true);
    let mut w = base.db.weapon(base.db.key("bolt").unwrap()).unwrap().clone();
    w.fleet_policy.shift_hardpoint = true;
    let db = rebuild(&base.db, w);
    let bolt = db.key("bolt").unwrap();
    // The mount last fired the near node: with that weapon still mounted the next shot passes it
    // over; with another weapon there now (gained in play, replaced) the entry is stale.
    for (last_weapon, expected) in [(bolt, Some(0)), (ContentKey(u32::MAX), Some(1))] {
        let mut sim = duel_sim(&db);
        let (s, t) = (base.shooter, base.target);
        sim.weapons.shift_nodes.insert((s, 0), (last_weapon, 1));
        let order = crate::command::Command { player: PlayerId(0), seq: 0, kind: crate::command::CommandKind::Order(crate::command::Order::Attack { units: vec![s], target: t }) };
        let mut first = None;
        for tick in 0..200 {
            let cmds = if tick == 0 { vec![order.clone()] } else { Vec::new() };
            for e in sim.step(&cmds).events {
                if let SimEvent::ShotNodes { shooter, firing, .. } = e && shooter == s {
                    first.get_or_insert(firing);
                }
            }
        }
        assert_eq!(first, Some(expected), "last fired by {last_weapon:?}");
    }
}

/// The planet blocks by its class radius, larger or smaller than the hull circle.
#[test]
fn a_planet_blocks_a_line_by_its_class_radius() {
    for profile in A2 {
        for (hull, class) in [(25, 60), (60, 25)] {
            let mut planet = UnitDef::new("fx_world", "planet");
            planet.planet_role = Some(sta_content::PlanetRole::Producer);
            (planet.radius, planet.build_radius) = (Fixed::from_int(hull), Fixed::from_int(class));
            let db = Arc::new(ContentDb::builder().profile(profile).unit(planet).build().unwrap());
            let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Idle };
            let mut sim = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: Arc::clone(&db), players: vec![seat], options: GameOptions::default() });
            sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, v3(0, 200), (Fixed::ZERO, Fixed::ONE)).unwrap();
            let planets = crate::combat::fire_node::Planets::of(&db, &sim.units);
            // A line that passes the centre at `off`.
            let blocked = |off: i32| planets.block(v3(off, 0), v3(off, 400), EntityId::NONE);
            assert!(blocked(class - 1) && !blocked(class + 1), "{profile:?}: hull {hull}, class {class}");
        }
    }
}
