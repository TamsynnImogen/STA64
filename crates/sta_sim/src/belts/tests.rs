//! #1482: Armada I asteroid belts, on authored data only.

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, MapDef, Region, RegionKind, RegionShape};
use sta_core::{Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

fn field(at: Vec3) -> Region {
    Region { kind: RegionKind::AsteroidField, odf: "fx_asteroids".into(), shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(100) } }
}

fn close(a: Vec3, b: Vec3) -> bool {
    [a.x - b.x, a.y - b.y, a.z - b.z].iter().all(|d| d.abs() < Fixed::from_f64(0.01))
}

/// A map with a belt path along x (points `step` apart) at `speed` points per second, one field on it at
/// `t` with offset (0, 0, 50), and a static field far off.
fn map(points: i32, step: i32, speed: f64, t: f64) -> MapDef {
    let path = BeltPath::new((0..points).map(|i| v(1000 + i * step, 1000)).collect(), Fixed::from_f64(speed));
    let mut map = MapDef::empty();
    let start = path.at(Fixed::from_f64(t));
    map.regions = vec![field(Vec3 { z: start.z + Fixed::from_int(50), ..start }), field(v(-5000, -5000))];
    map.belt_paths = vec![path];
    map.belts = vec![AsteroidBelt { region: 0, path: 0, offset: v(0, 50), t: Fixed::from_f64(t) }];
    map
}

fn sim(map: MapDef) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: Arc::new(sta_content::fake::db()), players: vec![seat(1)], options: GameOptions::default() })
}

fn centre(sim: &Sim, region: usize) -> Vec3 {
    match sim.regions()[region].shape {
        RegionShape::Sphere { centre, .. } => centre,
        _ => unreachable!(),
    }
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

#[test]
fn a_field_moves_along_its_belt_at_the_path_speed_with_its_offset() {
    // 0.5 points per second on segments 200 long: 100 units a second.
    let mut s = sim(map(3, 200, 0.5, 0.0));
    run(&mut s, 1);
    assert!(close(centre(&s, 0), v(1000, 1050)), "{:?}", centre(&s, 0));
    run(&mut s, TICK_HZ);
    assert!(close(centre(&s, 0), v(1100, 1050)), "one second on: {:?}", centre(&s, 0));
    assert_eq!(centre(&s, 1), v(-5000, -5000), "a field on no belt stays");
    assert_eq!(s.view().field_centres, [(0, centre(&s, 0))]);
}

#[test]
fn a_belt_jumps_back_to_its_start_after_its_end() {
    // Two segments at one point per second: the end after 2 s, then back at the start (not reversed).
    let mut s = sim(map(3, 200, 1.0, 1.5));
    run(&mut s, 1);
    assert!(close(centre(&s, 0), v(1300, 1050)));
    run(&mut s, TICK_HZ / 2);
    assert!(close(centre(&s, 0), v(1400, 1050)), "at the end: {:?}", centre(&s, 0));
    run(&mut s, TICK_HZ / 2);
    // Half a second after the end: the jump takes it to the start, then on by half a segment.
    assert!(close(centre(&s, 0), v(1100, 1050)), "jumped back by the path's length: {:?}", centre(&s, 0));
}

#[test]
fn a_moving_field_pushes_a_unit_out_without_harm_and_is_no_planner_obstacle() {
    // The field comes down the path onto an idle cruiser standing on its course.
    let mut s = sim(map(3, 400, 0.5, 0.0));
    let cruiser = s.content().unwrap().key("fx_cruiser").unwrap();
    let id = s.spawn_def(cruiser, PlayerId(1), v(1300, 1050), (Fixed::ONE, Fixed::ZERO)).unwrap();
    let hull = s.unit(id).unwrap().hull[0];
    let radius = Fixed::from_int(100) + s.body_radius(cruiser);
    for _ in 0..(3 * TICK_HZ) {
        s.step(&[]);
        let (c, p) = (centre(&s, 0), s.unit(id).unwrap().pos);
        let (dx, dz) = (p.x - c.x, p.z - c.z);
        assert!((dx * dx + dz * dz).sqrt() >= radius - Fixed::from_f64(0.5), "pushed out of the field");
    }
    assert!(s.unit(id).unwrap().pos.x > Fixed::from_int(1300), "shoved along the belt");
    assert_eq!(s.unit(id).unwrap().hull[0], hull, "no damage");
    // Steering and route planning see the static field only.
    assert_eq!(s.obstacles().len(), 1);
}

#[test]
fn belts_are_saved_and_hashed() {
    let mut s = sim(map(3, 200, 0.5, 0.25));
    run(&mut s, 7);
    let restored = Sim::from_snapshot(&s.snapshot(), Some(Arc::new(sta_content::fake::db()))).unwrap();
    assert_eq!(restored.belts, s.belts);
    assert_eq!(restored.digest(), s.digest());
    let (mut a, mut b) = (s, restored);
    run(&mut a, 30);
    run(&mut b, 30);
    assert_eq!(a.digest(), b.digest());
    assert_eq!(centre(&a, 0), centre(&b, 0));
    // The place on the path is in the digest.
    let mut c = Sim::from_snapshot(&a.snapshot(), Some(Arc::new(sta_content::fake::db()))).unwrap();
    c.belts.rows[0].t = c.belts.rows[0].t + Fixed::from_f64(0.01);
    assert_ne!(c.digest(), a.digest());
    // Format 71 has no record: it loads with none.
    let old = Sim::from_snapshot(&crate::snapshot::without_belts(&a.snapshot()), Some(Arc::new(sta_content::fake::db()))).unwrap();
    assert!(old.belts.is_empty());
}

#[test]
fn a_replay_of_a_belt_map_plays_back_alike() {
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(map(4, 300, 0.3, 0.0)), content: Arc::new(sta_content::fake::db()), players: vec![seat], options: GameOptions::default() };
    let mut rec = crate::replay::Recorder::new(&setup);
    for _ in 0..90 {
        rec.step(&[]);
    }
    let digest = rec.sim().digest();
    let replay = crate::replay::Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(replay.map.belts.len(), 1);
    assert_eq!(replay.play(Arc::new(sta_content::fake::db())).unwrap().digest(), digest);
}
