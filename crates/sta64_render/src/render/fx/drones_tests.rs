//! The drones' flight and life with an invented ship, target and weapon (no install).
use std::sync::Arc;
use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use sta_content::{ContentDb, UnitDef, WeaponDef, WeaponKind};
use sta_sim::command::LocalRouter;
use sta_sim::fake::ScriptedSource;
use sta_sim::specials::StatusView;
use sta_sim::{PlayerId, TICK_HZ, TickOutput, WorldSource, WorldView};

use super::*;
use crate::app::{GameSet, configure_sets};
use crate::sim_link::SimLinkPlugin;

const DT: f32 = 1.0 / 30.0;

fn ball(x: f32, radius: f32) -> Body {
    Body { frame: Transform::from_xyz(x, 0.0, 0.0), radius }
}

/// Step `drone` until it is in a phase `done` accepts.
fn until(drone: &mut Drone, home: &Body, target: &Body, nodes: &[Vec<Vec3>], done: impl Fn(Phase) -> bool) -> f32 {
    let mut n = 0;
    while !done(drone.phase) {
        let before = drone.at;
        drone.step(DT, home, target, nodes, 1.0, || 0.6);
        assert!(drone.at.distance(before) <= SPEED * DT + 1e-3, "no faster than its speed");
        n += 1;
        assert!(n < 3000, "stuck in {:?} at {:?}", drone.phase, drone.at);
    }
    n as f32 * DT
}

#[test]
fn a_drone_flies_out_works_beside_the_target_and_comes_home() {
    let (home, target) = (ball(0.0, 20.0), ball(300.0, 40.0));
    let nodes = vec![vec![Vec3::new(0.0, 0.0, 12.0)]; 7];
    let mut drone = Drone::new(&home);
    assert_eq!(drone.at, Vec3::ZERO, "out of the ship's centre");
    let out = until(&mut drone, &home, &target, &nodes, |p| p != Phase::Leaving);
    assert!((out - 260.0 / SPEED).abs() < 0.1, "{out}");
    assert!((drone.at.distance(target.frame.translation) - 40.0).abs() < 1e-2, "on the sphere");
    until(&mut drone, &home, &target, &nodes, |p| matches!(p, Phase::Welding(_)));
    let node = Vec3::new(300.0, 0.0, 12.0);
    assert!((drone.at - Vec3::new(300.0, 0.0, 40.0)).length() < 1e-2, "beside its node: {:?}", drone.at);
    assert_eq!(drone.beam(&target), Some((drone.at, node)));
    let at = drone.at;
    let worked = until(&mut drone, &home, &ball(310.0, 40.0), &nodes, |p| !matches!(p, Phase::Welding(_)));
    assert!((worked - 1.0).abs() < 2.5 * DT, "{worked}");
    assert_eq!(drone.at, at, "it stands still while it works, whatever the target does");
    assert_eq!(drone.beam(&target), None);
    drone.recall();
    until(&mut drone, &home, &target, &nodes, |p| p == Phase::Done);
    assert_eq!(drone.at, Vec3::ZERO);
}

/// A node straight behind the target is reached round it, and a small target is given room.
#[test]
fn a_drone_goes_round_its_target() {
    let (home, target) = (ball(-200.0, 5.0), ball(0.0, 4.0));
    let mut drone = Drone::new(&home);
    // The far side as seen from where it arrives.
    let behind = -(target.on_sphere(home.above()).normalize() * 3.0);
    let nodes = vec![vec![behind]; 7];
    until(&mut drone, &home, &target, &nodes, |p| p == Phase::Travelling);
    while drone.phase == Phase::Travelling {
        drone.step(DT, &home, &target, &nodes, 1.0, || 0.2);
        assert!(drone.at.length() > MIN_SPHERE * 0.8, "not through the target: {:?}", drone.at);
    }
    assert!((drone.at - behind.normalize() * MIN_SPHERE).length() < 1e-2, "{:?}", drone.at);
}

/// Two drones from tick 5 to 60; the ship is gone from tick `gone` on.
struct Script(ScriptedSource, ContentKey, u64);

impl Script {
    fn patch(&self, view: Arc<WorldView>) -> Arc<WorldView> {
        let mut v = (*view).clone();
        if (5..60).contains(&v.tick) {
            v.a1_specials.statuses = vec![StatusView {
                unit: EntityId(2), kind: StatusKind::Drones { source: EntityId(1), weapon: self.1 }, until: Some(60),
            }];
        }
        if v.tick >= self.2 {
            v.units.retain(|u| u.id != EntityId(1));
        }
        Arc::new(v)
    }
}

impl WorldSource for Script {
    sta_sim::stateless_source!();
    fn step(&mut self, c: &[sta_sim::command::Command]) -> TickOutput {
        let mut out = self.0.step(c);
        out.view = self.patch(out.view);
        out
    }
    fn view(&self) -> Arc<WorldView> {
        self.patch(self.0.view())
    }
}

/// Per tick: models, beams, beams that are lit.
fn drawn(gone: u64) -> Vec<(u64, [usize; 3])> {
    let mut swarm = WeaponDef::new("t_swarm", "drones_weapon", WeaponKind::Beam);
    swarm.raw = Arc::new(sta_odf::resolve("t_swarm", &mut |_| Some("numDrones = 2\nworkerBeeName = \"wisp\"\n".to_owned())).unwrap());
    let db = ContentDb::builder().weapon(swarm).unit(UnitDef::new("t_ship", "craft")).build().unwrap();
    let unit = |id: u32, x: i32| format!("{{ id: {id}, def: \"t_ship\", owner: 0, hull: 100, rails: [{{ at: 0, pos: {{ x: {x}, y: 0, z: 0 }} }}] }},");
    let source = ScriptedSource::from_json5(&format!("{{ units: [{}{}], events: [] }}", unit(1, 0), unit(2, 60)), &db).unwrap();
    let source = Script(source, db.key("t_swarm").unwrap(), gone);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ as f64)))
        .add_plugins(SimLinkPlugin)
        .insert_resource(ContentRes(Arc::new(db)))
        .insert_resource(SimLink::new(Box::new(source), Box::new(LocalRouter::new()), PlayerId(0)))
        .init_resource::<Flights>()
        .add_systems(Update, (sync, draw).chain().in_set(GameSet::Interpolate));
    configure_sets(&mut app);
    let mut rows = Vec::new();
    for _ in 0..200 {
        app.update();
        let world = app.world_mut();
        let mut counts = [0; 3];
        for (fx, alpha) in world.query_filtered::<(&SpecialFx, &FxAlpha), With<DroneFx>>().iter(world) {
            match fx.kind {
                SpecialKind::Weld => {
                    counts[1] += 1;
                    counts[2] += usize::from(alpha.0 > 0.0);
                }
                _ => counts[0] += 1,
            }
        }
        rows.push((world.resource::<SimLink>().curr().tick, counts));
    }
    rows
}

#[test]
fn drones_are_drawn_from_the_firing_until_they_are_home() {
    let rows = drawn(u64::MAX);
    assert!(rows.iter().filter(|r| r.0 < 5).all(|r| r.1 == [0; 3]));
    assert!(rows.iter().filter(|r| (8..60).contains(&r.0)).all(|r| r.1[..2] == [2, 2]), "one flight of two: {rows:?}");
    assert!(rows.iter().any(|r| (8..60).contains(&r.0) && r.1[2] > 0), "their beams work: {rows:?}");
    assert!(rows.iter().filter(|r| r.0 > 62).all(|r| r.1[2] == 0), "no beam on the way home");
    let home = rows.iter().find(|r| r.0 > 60 && r.1[0] == 0).expect("they come home").0;
    assert!(home > 70, "they fly there first: {home}");
    assert_eq!(rows.last().unwrap().1, [0; 3]);
}

#[test]
fn drones_vanish_with_their_ship() {
    let rows = drawn(30);
    assert!(rows.iter().any(|r| (8..30).contains(&r.0) && r.1[0] == 2));
    assert!(rows.iter().filter(|r| r.0 > 32).all(|r| r.1 == [0; 3]), "{rows:?}");
}
