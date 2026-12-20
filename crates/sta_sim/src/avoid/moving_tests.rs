//! Craft pass behind moving asteroid fields, or wait for them (`avoid::moving`).

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::{Craft, MovingField, Way, judge};
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// Fake content whose cruiser (140 units a second, one radian a second) has a circle of 100: body 75.
fn content() -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        u.radius = Fixed::from_int(if u.odf == "fx_cruiser" { 100 } else { 0 });
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

const BODY: f64 = 75.0;
/// Nearer than this to a field's edge (radius plus body) counts as touching it: the push out of a
/// field leaves a craft that flew in exactly on the edge.
const TOUCH: f64 = -1.0;
/// Belt path points are this far apart along X.
const STEP: i32 = 400;
/// The belt path starts at this X.
const START: i32 = -8000;

fn field(at: Vec3, radius: i32) -> Region {
    Region { kind: RegionKind::AsteroidField, odf: "fx_asteroids".into(), shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(radius) } }
}

/// A belt along X at `z` moving +X at `speed` units a second, with fields of `radius` whose centres
/// start at `xs`, plus the `extra` regions after them.
fn belt_map(z: i32, speed: i32, radius: i32, xs: &[i32], extra: Vec<Region>) -> MapDef {
    let points = (0..41).map(|i| v(START + i * STEP, z)).collect();
    let path = BeltPath::new(points, Fixed::from_int(speed) / Fixed::from_int(STEP));
    let mut map = MapDef::empty();
    map.regions = xs.iter().map(|&x| field(v(x, z), radius)).collect();
    map.belts = xs
        .iter()
        .enumerate()
        .map(|(i, &x)| AsteroidBelt { region: i as u32, path: 0, offset: Vec3::ZERO, t: Fixed::from_int(x - START) / Fixed::from_int(STEP) })
        .collect();
    map.regions.extend(extra);
    map.belt_paths = vec![path];
    map
}

fn sim(map: MapDef) -> Sim {
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: content(), players: vec![seat], options: GameOptions::default() })
}

fn put(sim: &mut Sim, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    sim.spawn_def(key, PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn go(sim: &mut Sim, ids: &[EntityId], to: Vec3) {
    let kind = CommandKind::Order(Order::Move { units: ids.to_vec(), to, queue: false, mode: None });
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind }]);
}

fn gap(a: Vec3, b: Vec3) -> f64 {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt().to_f32() as f64
}

/// The live centres of the map's first `n` regions.
fn centres(sim: &Sim, n: usize) -> Vec<Vec3> {
    sim.regions()[..n]
        .iter()
        .map(|r| match r.shape {
            RegionShape::Sphere { centre, .. } => centre,
            _ => unreachable!(),
        })
        .collect()
}

/// How far inside a field's radius plus its body a craft came (negative: never touched).
fn depth(sim: &Sim, id: EntityId, n: usize, radius: i32) -> f64 {
    let at = sim.unit(id).unwrap().pos;
    centres(sim, n).iter().map(|&c| radius as f64 + BODY - gap(at, c)).fold(f64::MIN, f64::max)
}

#[test]
fn a_craft_crossing_a_dense_moving_belt_passes_behind_it_and_arrives() {
    // Four overlapping fields moving +X at 60 a second across the course; before, the craft flew
    // into them and was carried along the belt.
    let xs = [-1150, -850, -550, -250];
    let mut s = sim(belt_map(0, 60, 220, &xs, Vec::new()));
    let ship = put(&mut s, v(0, -1500));
    let goal = v(0, 1500);
    go(&mut s, &[ship], goal);
    let mut worst = f64::MIN;
    let mut crossed = None;
    for tick in 0..2400 {
        s.step(&[]);
        worst = worst.max(depth(&s, ship, xs.len(), 220));
        let at = s.unit(ship).unwrap().pos;
        if crossed.is_none() && at.z >= Fixed::ZERO {
            let tail = centres(&s, xs.len()).iter().map(|c| c.x).min().unwrap();
            crossed = Some((at.x, tail));
        }
        if gap(at, goal) < 1.0 {
            assert!(tick < 1200, "arrived late, on tick {tick}");
            break;
        }
    }
    assert!(worst < TOUCH, "touched a field ({worst})");
    let (x, tail) = crossed.expect("never crossed the belt");
    assert!(x < tail, "crossed at {x:?}, not behind the last field at {tail:?}");
    let end = s.unit(ship).unwrap().pos;
    assert!(gap(end, goal) < 1.0, "ended at {end:?}");
}

#[test]
fn a_group_goes_round_the_same_side_of_a_moving_field() {
    // Three craft abreast, the fields across all their courses: pushed out, each would leave by the
    // side nearer to it, but all pass behind the fields.
    let xs = [-1150, -850, -550, -250];
    let mut s = sim(belt_map(0, 60, 220, &xs, Vec::new()));
    let ships: Vec<_> = [-400, 0, 400].iter().map(|&x| put(&mut s, v(x, -1500))).collect();
    go(&mut s, &ships, v(0, 1500));
    let mut worst = f64::MIN;
    let mut crossed = vec![None; ships.len()];
    for _ in 0..2400 {
        s.step(&[]);
        let tail = centres(&s, xs.len()).iter().map(|c| c.x).min().unwrap();
        for (i, &id) in ships.iter().enumerate() {
            worst = worst.max(depth(&s, id, xs.len(), 220));
            let at = s.unit(id).unwrap().pos;
            if crossed[i].is_none() && at.z >= Fixed::ZERO {
                crossed[i] = Some(at.x < tail);
            }
        }
    }
    assert!(worst < TOUCH, "touched a field ({worst})");
    assert_eq!(crossed, vec![Some(true); ships.len()], "every craft passes behind the fields");
    for id in ships {
        let u = s.unit(id).unwrap();
        assert!(u.pos.z > Fixed::from_int(1000), "{:?} did not get across", u.pos);
    }
}

#[test]
fn a_craft_waits_for_a_field_about_to_clear_its_way_then_goes() {
    // A field moving +X at 120 a second is just in front and almost off the course: going round
    // behind it means turning nearly square and back, so the craft waits, then flies straight.
    let mut s = sim(belt_map(-1309, 120, 100, &[-75], Vec::new()));
    let ship = put(&mut s, v(0, -1500));
    let goal = v(0, 1000);
    go(&mut s, &[ship], goal);
    let mut worst = f64::MIN;
    let mut most_aside = 0.0f64;
    for _ in 0..30 {
        s.step(&[]);
        worst = worst.max(depth(&s, ship, 1, 100));
    }
    // A second on: it has barely moved.
    assert!(gap(s.unit(ship).unwrap().pos, v(0, -1500)) < 20.0, "went at {:?}", s.unit(ship).unwrap().pos);
    let mut arrived = false;
    for _ in 0..1200 {
        s.step(&[]);
        worst = worst.max(depth(&s, ship, 1, 100));
        let at = s.unit(ship).unwrap().pos;
        most_aside = most_aside.max(at.x.abs().to_f32() as f64);
        if gap(at, goal) < 1.0 {
            arrived = true;
            break;
        }
    }
    assert!(worst < TOUCH, "touched the field ({worst})");
    assert!(arrived, "ended at {:?}", s.unit(ship).unwrap().pos);
    assert!(most_aside < 5.0, "went {most_aside} aside rather than straight");
}

#[test]
fn a_static_field_is_steered_round_as_before() {
    // A craft going round a static field flies the same track tick for tick whether or not another
    // craft is passing behind a moving field elsewhere on the map: the static field is steered
    // round by the old rule, and the moving-field rule touches only the craft that meets one.
    let map = belt_map(-6000, 60, 220, &[-500], vec![field(v(0, 0), 300)]);
    let mut with = sim(map.clone());
    let mut without = sim(map);
    let a = put(&mut with, v(0, -1500));
    let b = put(&mut without, v(0, -1500));
    let crosser = put(&mut with, v(0, -7500));
    let order = |id, to| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![id], to, queue: false, mode: None }) };
    with.step(&[order(a, v(0, 1500)), order(crosser, v(0, -4500))]);
    without.step(&[order(b, v(0, 1500))]);
    let mut crossed = None;
    let mut worst = f64::MIN;
    for _ in 0..1500 {
        with.step(&[]);
        worst = worst.max(depth(&with, crosser, 1, 220));
        without.step(&[]);
        let (p, q) = (with.unit(a).unwrap().pos, without.unit(b).unwrap().pos);
        assert_eq!(p, q, "the craft round the static field went another way");
        let at = with.unit(crosser).unwrap().pos;
        if crossed.is_none() && at.z >= Fixed::from_int(-6000) {
            crossed = Some(at.x < centres(&with, 1)[0].x);
        }
    }
    assert!(gap(with.unit(a).unwrap().pos, v(0, 1500)) < 1.0);
    assert_eq!(crossed, Some(true), "the craft crossing the belt passes behind its field");
    assert!(worst < TOUCH, "the crossing craft touched the moving field ({worst})");
}

fn craft(pos: Vec3, target: Vec3) -> Craft {
    Craft { pos, target, speed: Fixed::from_int(140), body: Fixed::from_int(75), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: Fixed::ONE }
}

fn moving(x: i32, z: i32, radius: i32, vx: i32) -> MovingField {
    MovingField { centre: v(x, z), radius: Fixed::from_int(radius), velocity: (Fixed::from_int(vx), Fixed::ZERO) }
}

#[test]
fn the_side_comes_from_the_fields_motion_not_from_the_craft() {
    let margin = Fixed::from_int(12);
    // Craft either side of the field's line: both aim to its trailing (-X) side.
    for x in [-150, 150] {
        let way = judge(&craft(v(x, -1000), v(x, 1500)), margin, &[moving(-400, 0, 220, 60)]);
        let Way::Pass(aim) = way else {
            panic!("{way:?} from {x}");
        };
        assert!(aim.x < Fixed::from_int(x), "from {x} aimed at {aim:?}");
    }
    // Reversed motion: the other side.
    let Way::Pass(aim) = judge(&craft(v(0, -1000), v(0, 1500)), margin, &[moving(400, 0, 220, -60)]) else { panic!() };
    assert!(aim.x > Fixed::ZERO, "{aim:?}");
    // A field that has gone by, or is far off: clear.
    assert_eq!(judge(&craft(v(0, -1000), v(0, 1500)), margin, &[moving(800, 0, 220, 60)]), Way::Clear);
    assert_eq!(judge(&craft(v(0, -1000), v(0, 1500)), margin, &[moving(-4000, 0, 220, 60)]), Way::Clear);
    // Just in front and almost off the course: it waits.
    assert_eq!(judge(&craft(v(0, -1500), v(0, 1000)), margin, &[moving(-75, -1309, 100, 120)]), Way::Wait);
}
