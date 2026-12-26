//! Craft pass behind moving asteroid fields, or wait for them (`avoid::moving`).

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, MapDef, Profile, Region, RegionKind, RegionShape};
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
    let mut map = MapDef::empty();
    add_belt(&mut map, z, 1, speed, radius, xs);
    map.regions.extend(extra);
    map
}

/// Add a belt along X at `z` moving at `speed` units a second toward +X (`sense` 1) or -X (-1),
/// with fields of `radius` whose centres start at `xs`.
fn add_belt(map: &mut MapDef, z: i32, sense: i32, speed: i32, radius: i32, xs: &[i32]) {
    let path = map.belt_paths.len() as u32;
    let points = (0..41).map(|i| v(sense * (START + i * STEP), z)).collect();
    map.belt_paths.push(BeltPath::new(points, Fixed::from_int(speed) / Fixed::from_int(STEP)));
    for &x in xs {
        map.belts.push(AsteroidBelt { region: map.regions.len() as u32, path, offset: Vec3::ZERO, t: Fixed::from_int(sense * x - START) / Fixed::from_int(STEP) });
        map.regions.push(field(v(x, z), radius));
    }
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

/// Armada II family: a craft lifted over another keeps the height of the straight way while it passes
/// behind a moving field, instead of dropping to the far goal's height at the near point it aims for.
#[test]
fn a_lifted_craft_passes_behind_a_moving_field_on_the_straight_way_in_height() {
    let xs = [-1150, -850, -550, -250];
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let map = Arc::new(belt_map(0, 60, 220, &xs, Vec::new()));
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map, content: content_in(Profile::Sta2Classic), players: vec![seat], options: GameOptions::default() });
    let ship = put(&mut s, Vec3 { y: Fixed::from_int(100), ..v(0, -1500) });
    go(&mut s, &[ship], v(0, 8500));
    let mut aside = 0.0f64;
    for _ in 0..2400 {
        s.step(&[]);
        let at = s.unit(ship).unwrap().pos.to_f32().map(f64::from);
        if at[2] > 200.0 {
            break;
        }
        aside = aside.max(at[0].abs());
        let line = 100.0 * (1.0 - (at[2] + 1500.0) / 10_000.0);
        assert!((at[1] - line).abs() < 10.0, "at {at:?}, the straight way is at {line}");
    }
    assert!(s.unit(ship).unwrap().pos.z > Fixed::ZERO && aside > 100.0, "it passes behind the belt: {aside}");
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
    // The same map with its belt moving and with the belt at rest: a craft going round a static
    // field elsewhere flies the same track tick for tick, while the craft crossing the moving belt
    // passes behind its field.
    let map = |speed| belt_map(-6000, speed, 220, &[-500], vec![field(v(0, 0), 300)]);
    let (mut with, mut without) = (sim(map(60)), sim(map(0)));
    let order = |id, to| Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![id], to, queue: false, mode: None }) };
    let start = |s: &mut Sim| {
        let a = put(s, v(0, -1500));
        let crosser = put(s, v(0, -7500));
        s.step(&[order(a, v(0, 1500)), order(crosser, v(0, -4500))]);
        (a, crosser)
    };
    let (a, crosser) = start(&mut with);
    let (b, _) = start(&mut without);
    let mut crossed = None;
    let mut worst = f64::MIN;
    for _ in 0..1500 {
        with.step(&[]);
        without.step(&[]);
        worst = worst.max(depth(&with, crosser, 1, 220));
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

/// Run `s` until every craft of `ships` is past `z` or `ticks` run out; the deepest any came into
/// the first `n` regions (fields of `radius`).
fn cross_all(s: &mut Sim, ships: &[EntityId], n: usize, radius: i32, z: i32, ticks: u32) -> f64 {
    let mut worst = f64::MIN;
    for _ in 0..ticks {
        s.step(&[]);
        for &id in ships {
            worst = worst.max(depth(s, id, n, radius));
        }
        if ships.iter().all(|&id| s.unit(id).unwrap().pos.z > Fixed::from_int(z)) {
            break;
        }
    }
    for &id in ships {
        let at = s.unit(id).unwrap().pos;
        assert!(at.z > Fixed::from_int(z), "{at:?} did not get across");
    }
    worst
}

#[test]
fn a_craft_crosses_a_sparse_belt_without_touching_a_field() {
    // Fields with gaps about one field wide: going behind one must not run into the next.
    let xs = [-2400, -1800, -1200, -600, 0, 600];
    let mut s = sim(belt_map(0, 60, 150, &xs, Vec::new()));
    let ship = put(&mut s, v(0, -1500));
    go(&mut s, &[ship], v(0, 1500));
    let worst = cross_all(&mut s, &[ship], xs.len(), 150, 1000, 2400);
    assert!(worst < TOUCH, "touched a field ({worst})");
}

#[test]
fn a_craft_crosses_two_belts_moving_opposite_ways() {
    let mut map = MapDef::empty();
    add_belt(&mut map, 0, 1, 60, 200, &[-900, -500]);
    add_belt(&mut map, 900, -1, 60, 200, &[900, 500]);
    let mut s = sim(map);
    let ship = put(&mut s, v(0, -1500));
    go(&mut s, &[ship], v(0, 2500));
    let worst = cross_all(&mut s, &[ship], 4, 200, 2000, 3000);
    assert!(worst < TOUCH, "touched a field ({worst})");
}

/// [`content`] in another profile.
fn content_in(profile: Profile) -> Arc<ContentDb> {
    let base = content();
    let mut b = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        b = b.unit(u.clone());
    }
    Arc::new(b.build().unwrap())
}

/// Two cruisers sent across in formation on `map` under Armada I rules.
fn formation(map: MapDef, from: [Vec3; 2], to: Vec3) -> (Sim, [EntityId; 2]) {
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let db = content_in(Profile::Sta1Classic);
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let key = db.key("fx_cruiser").unwrap();
    let ids = from.map(|at| s.spawn_def(key, PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap());
    let kind = CommandKind::Order(Order::Move { units: ids.to_vec(), to, queue: false, mode: Some(crate::command::MoveMode::Formation) });
    s.step(&[Command { player: PlayerId(1), seq: 0, kind }]);
    assert!(s.groups().of_entity(ids[0]).is_some_and(|g| g.members.len() == 2), "one formation");
    (s, ids)
}

#[test]
fn an_armada_one_formation_crosses_a_belt_behind_it_at_its_own_pace() {
    let xs = [-1150, -850, -550, -250];
    let (mut s, ships) = formation(belt_map(0, 60, 220, &xs, Vec::new()), [v(-100, -1500), v(100, -1500)], v(0, 1500));
    let worst = cross_all(&mut s, &ships, xs.len(), 220, 1000, 3000);
    assert!(worst < TOUCH, "touched a field ({worst})");
}

#[test]
fn an_armada_one_follower_held_to_its_accelerating_leader_never_flies_into_the_belt() {
    // Both start at rest just short of the belt: the follower may fly no faster than its leader
    // as it gathers speed, and still goes round behind the fields with it rather than straight on.
    let xs = [-1000, -700, -400, -100];
    let (mut s, ships) = formation(belt_map(0, 60, 220, &xs, Vec::new()), [v(-60, -650), v(60, -800)], v(0, 1500));
    let worst = cross_all(&mut s, &ships, xs.len(), 220, 1000, 3000);
    assert!(worst < TOUCH, "touched a field ({worst})");
}

#[test]
fn a_formation_waits_with_its_leader() {
    // The tiny gap of the single-craft test, met by a formation: the leader waits and so does the
    // follower, though the field is no danger to it.
    let (mut s, ships) = formation(belt_map(-1309, 120, 100, &[-75], Vec::new()), [v(0, -1500), v(0, -1800)], v(0, 1000));
    let starts: Vec<Vec3> = ships.iter().map(|&id| s.unit(id).unwrap().pos).collect();
    for _ in 0..30 {
        s.step(&[]);
    }
    for (&id, &at) in ships.iter().zip(&starts) {
        let now = s.unit(id).unwrap().pos;
        assert!(gap(now, at) < 20.0, "{id:?} went from {at:?} to {now:?}");
    }
    let worst = cross_all(&mut s, &ships, 1, 100, 0, 1800);
    assert!(worst < TOUCH, "touched the field ({worst})");
}

fn judge_at(pos: Vec3, target: Vec3, fields: &[MovingField]) -> Way {
    let turn = || Fixed::ONE;
    let craft = Craft { pos, target, speed: Fixed::from_int(140), moving: Fixed::ZERO, body: Fixed::from_int(75), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
    judge(&craft, Fixed::from_int(12), fields, None).way
}

/// As [`judge_at`], for a craft already at its cruise speed on its course.
fn judge_cruising(pos: Vec3, target: Vec3, fields: &[MovingField]) -> Way {
    let turn = || Fixed::ONE;
    let heading = super::unit((target.x - pos.x, target.z - pos.z)).unwrap().1;
    let craft = Craft { pos, target, speed: Fixed::from_int(140), moving: Fixed::from_int(140), body: Fixed::from_int(75), heading, turn_rate: &turn };
    judge(&craft, Fixed::from_int(12), fields, None).way
}

fn moving(x: i32, z: i32, radius: i32, vx: i32) -> MovingField {
    MovingField { centre: v(x, z), radius: Fixed::from_int(radius), velocity: (Fixed::from_int(vx), Fixed::ZERO) }
}

#[test]
fn the_side_comes_from_the_fields_motion_not_from_the_craft() {
    // Craft either side of the field's line: both aim to its trailing (-X) side.
    for x in [-150, 150] {
        let way = judge_at(v(x, -1000), v(x, 1500), &[moving(-400, 0, 220, 60)]);
        let Way::Pass(aim) = way else {
            panic!("{way:?} from {x}");
        };
        assert!(aim.x < Fixed::from_int(x), "from {x} aimed at {aim:?}");
    }
    // Reversed motion: the other side.
    let Way::Pass(aim) = judge_at(v(0, -1000), v(0, 1500), &[moving(400, 0, 220, -60)]) else { panic!() };
    assert!(aim.x > Fixed::ZERO, "{aim:?}");
    // A field that has gone by, or is far off: clear.
    assert_eq!(judge_at(v(0, -1000), v(0, 1500), &[moving(800, 0, 220, 60)]), Way::Clear);
    assert_eq!(judge_at(v(0, -1000), v(0, 1500), &[moving(-4000, 0, 220, 60)]), Way::Clear);
    // Just in front and almost off the course: it waits.
    assert_eq!(judge_at(v(0, -1500), v(0, 1000), &[moving(-75, -1309, 100, 120)]), Way::Wait);
}

#[test]
fn a_craft_chasing_a_field_does_not_aim_past_the_horizon() {
    // A field ahead moving the craft's way almost as fast: the craft could hardly gain on it, so
    // it does not try to pass; any aim stays within what it can fly in the horizon.
    let field = MovingField { centre: v(0, 0), radius: Fixed::from_int(200), velocity: (Fixed::ZERO, Fixed::from_int(136)) };
    for x in [-120, 0, 120] {
        match judge_at(v(x, -600), v(x, 20_000), &[field]) {
            Way::Pass(aim) => assert!(gap(aim, v(x, -600)) <= 20.0 * 140.0 + 1.0, "aimed at {aim:?}"),
            Way::Wait | Way::Clear => {}
        }
    }
}

#[test]
fn a_field_on_the_way_behind_another_is_gone_round_too() {
    // A field of another belt, off the straight course but on the way behind the first field: the
    // craft goes round it too, or waits.
    let (p, t) = (v(0, -1000), v(0, 1500));
    let first = moving(-400, 0, 220, 60);
    let Way::Pass(aim) = judge_at(p, t, &[first]) else { panic!("no pass behind the first field") };
    let half = Vec3 { x: (p.x + aim.x) / Fixed::from_int(2), y: Fixed::ZERO, z: (p.z + aim.z) / Fixed::from_int(2) };
    let other = MovingField { centre: half, radius: Fixed::from_int(60), velocity: (Fixed::from_int(-5), Fixed::ZERO) };
    assert_eq!(judge_at(p, t, &[other]), Way::Clear, "the second field alone is off the course");
    match judge_at(p, t, &[first, other]) {
        Way::Pass(aim) => {
            // The leg to the new aim keeps clear of the second field as it moves meanwhile.
            let off = nearest_on_the_way(p, aim, &other);
            assert!(off >= 60.0 + BODY, "the new aim {aim:?} still runs through the second field ({off})");
        }
        // Or it waits for the first field to go by.
        Way::Wait => {}
        Way::Clear => panic!("flies on into the first field"),
    }
}

#[test]
fn a_follower_on_its_leaders_side_never_flies_straight_on_into_a_field() {
    // Fields faster than the craft: no pass exists. With the leader's side forced, the follower
    // waits where that is safe, and otherwise heads for the tangent point on that side.
    let turn = || Fixed::ONE;
    let at = |pos: Vec3| Craft { pos, target: v(pos.x.to_f32() as i32, 1500), speed: Fixed::from_int(140), moving: Fixed::from_int(140), body: Fixed::from_int(75), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
    let margin = Fixed::from_int(12);
    let fast = |x, z| MovingField { centre: v(x, z), radius: Fixed::from_int(220), velocity: (Fixed::from_int(400), Fixed::ZERO) };
    let lead = Some((-Fixed::ONE, (Fixed::from_int(400), Fixed::ZERO)));
    // Off its course for now: it waits.
    let safe = at(v(0, -1000));
    let fields = [fast(-2000, 0)];
    assert!(super::safe_to_wait(&safe, margin, &fields));
    assert_eq!(judge(&safe, margin, &fields, lead).way, Way::Wait);
    // About to be run over where it stands: it goes for the tangent point instead.
    let fields = [fast(-900, -900)];
    let exposed = at(v(0, -1000));
    assert!(!super::safe_to_wait(&exposed, margin, &fields));
    let j = judge(&exposed, margin, &fields, lead);
    assert!(matches!(j.way, Way::Pass(_)), "{j:?}");
}

#[test]
fn the_speed_judged_is_the_one_allowed_now() {
    use crate::group::pace::PaceCap;
    let mut s = sim(MapDef::empty());
    let id = put(&mut s, v(0, 0));
    let u = s.unit(id).unwrap().clone();
    let full = super::allowed_speed(&u, false, &[], &[], &[]);
    assert_eq!(full, u.stats.max_speed);
    assert_eq!(super::allowed_speed(&u, false, &[(id, (Fixed::from_int(50), Fixed::from_int(900)))], &[], &[]), Fixed::from_int(50), "nebula cap");
    assert_eq!(super::allowed_speed(&u, false, &[], &[(id, Fixed::from_int(70))], &[]), Fixed::from_int(70), "combat speed");
    assert_eq!(super::allowed_speed(&u, false, &[], &[], &[(id, PaceCap::A1FollowerSpeed(Fixed::from_int(30)))]), Fixed::from_int(30), "held to the leader");
    let share = Fixed::from_f64(0.9);
    assert_eq!(super::allowed_speed(&u, false, &[], &[], &[(id, PaceCap::A1LeaderThrottle(share))]), full * share, "leader throttle");
}

/// A belt of four overlapping fields moving +X at 60 a second whose head is at X -250.
fn train() -> Vec<MovingField> {
    [-1150, -850, -550, -250].iter().map(|&x| moving(x, 0, 220, 60)).collect()
}

/// Where a craft flying from `p` at the aim point `aim` at 140 a second comes nearest the field `f`
/// (moving on at its velocity) before it gets there: the gap between craft and field centre.
fn nearest_on_the_way(p: Vec3, aim: Vec3, f: &MovingField) -> f64 {
    let (len, dir) = super::unit((aim.x - p.x, aim.z - p.z)).unwrap();
    let s = Fixed::from_int(140);
    (0..=100)
        .map(|i| {
            let t = len / s * Fixed::from_int(i) / Fixed::from_int(100);
            let at = Vec3 { x: p.x + dir.0 * s * t, y: Fixed::ZERO, z: p.z + dir.1 * s * t };
            let centre = Vec3 { x: f.centre.x + f.velocity.0 * t, y: Fixed::ZERO, z: f.centre.z + f.velocity.1 * t };
            gap(at, centre)
        })
        .fold(f64::MAX, f64::min)
}

#[test]
fn a_course_well_ahead_of_an_approaching_field_goes_straight() {
    // The field is far up the belt: by the time it reaches the course the craft has long crossed.
    for x in [-1600, -1200] {
        assert_eq!(judge_at(v(0, -600), v(0, 1500), &[moving(x, 0, 220, 60)]), Way::Clear, "field at {x}");
    }
    // A belt's head well up the course: straight on too.
    let head: Vec<MovingField> = train().iter().map(|f| moving(f.centre.x.to_f32() as i32 - 600, 0, 220, 60)).collect();
    assert_eq!(judge_at(v(0, -600), v(0, 1500), &head), Way::Clear);
}

#[test]
fn a_craft_in_front_of_a_belts_head_passes_ahead_of_it() {
    // The course grazes the head of the belt coming at it: going ahead of the head is a small
    // turn, going behind the belt a long way back down it.
    let p = v(250, -500);
    match judge_cruising(p, v(250, 1500), &train()) {
        Way::Clear => panic!("flies straight on into the belt's head"),
        Way::Pass(aim) => assert!(aim.x > Fixed::from_int(250), "swung back to the belt's rear: {aim:?}"),
        Way::Wait => panic!("waits in front of the belt"),
    }
}

#[test]
fn a_craft_ahead_of_a_field_moving_its_way_does_not_swing_to_its_rear() {
    // The craft is at the field's front edge and moves away from it along X a little faster than
    // the field does, but its course cuts close in front of it.
    let f = moving(-300, 0, 220, 60);
    let (p, t) = (v(-80, -300), v(1120, 1550));
    let (_, dir) = super::unit((t.x - p.x, t.z - p.z)).unwrap();
    let reach = Fixed::from_int(220 + 75 + 6);
    assert!(super::meets(p, dir, Fixed::from_int(140), Fixed::from_int(20), &f, reach).is_some(), "the straight course meets the field");
    match judge_cruising(p, t, &[f]) {
        Way::Clear => panic!("flies straight on into the field"),
        Way::Pass(aim) => {
            assert!(aim.x > p.x, "turned back behind the field: {aim:?}");
            assert!(nearest_on_the_way(p, aim, &f) >= 220.0 + BODY, "the way ahead runs into the field");
        }
        Way::Wait => panic!("waits ahead of the field"),
    }
}

#[test]
fn a_course_the_field_will_have_left_goes_straight() {
    // The field sits on the course now, but it will be well past by the time the craft gets there.
    assert_eq!(judge_at(v(0, -1500), v(0, 1500), &[moving(0, 0, 220, 200)]), Way::Clear);
    assert_eq!(judge_at(v(0, -1500), v(0, 1500), &[moving(-150, 1200, 150, 120)]), Way::Clear);
}

#[test]
fn a_real_meeting_passes_behind_where_the_field_will_be() {
    // The craft would meet the field: it passes behind the field's trailing edge as it will be
    // when the craft gets there, not as it is now.
    let f = moving(-400, 0, 220, 60);
    let p = v(0, -1000);
    let Way::Pass(aim) = judge_at(p, v(0, 1500), &[f]) else { panic!("no pass") };
    let now_trailing = -400.0 - 220.0 - BODY;
    assert!((aim.x.to_f32() as f64) > now_trailing, "aims behind the field's present place: {aim:?}");
    assert!(nearest_on_the_way(p, aim, &f) >= 220.0 + BODY, "the way behind runs into the field");
}

/// An Armada I cruiser flying from `from` to `to` on `map`: its lowest speed while it is more than
/// `clear` from the belt's track (Z 0) and has been under way for three seconds, the tick it
/// arrived, how far it strayed from the straight line, and whether it touched one of the first `n`
/// fields (of `radius`).
fn a1_flight(map: MapDef, from: Vec3, to: Vec3, clear: f64, n: usize, radius: i32) -> (f64, Option<u32>, f64, bool) {
    let _g = crate::kinematics::a1::seam::set(crate::kinematics::a1_tests::params());
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: content_in(Profile::Sta1Classic), players: vec![seat], options: GameOptions::default() });
    let ship = put(&mut s, from);
    go(&mut s, &[ship], to);
    let (dx, dz) = ((to.x - from.x).to_f32() as f64, (to.z - from.z).to_f32() as f64);
    let l = gap(from, to);
    let (mut lowest, mut aside, mut touched) = (f64::MAX, 0.0f64, false);
    for tick in 0..3000 {
        s.step(&[]);
        let u = s.unit(ship).unwrap();
        let (px, pz) = ((u.pos.x - from.x).to_f32() as f64, (u.pos.z - from.z).to_f32() as f64);
        aside = aside.max(((px * dz - pz * dx) / l).abs());
        touched |= n > 0 && depth(&s, ship, n, radius) > TOUCH;
        if tick > 90 && (u.pos.z.to_f32() as f64).abs() > clear && gap(u.pos, to) > 400.0 {
            lowest = lowest.min(u.speed.to_f32() as f64);
        }
        if gap(u.pos, to) < 200.0 {
            return (lowest, Some(tick), aside, touched);
        }
    }
    (lowest, None, aside, touched)
}

#[test]
fn an_armada_one_craft_passing_a_field_keeps_its_speed() {
    // Passing behind a field off the belt's track: no braking onto the aim point.
    let (lowest, arrived, _, touched) = a1_flight(belt_map(0, 60, 200, &[-800], Vec::new()), v(0, -1500), v(0, 1500), 250.0, 1, 200);
    assert!(arrived.is_some() && !touched);
    assert!(lowest >= 0.9 * 140.0, "slowed to {lowest}");
}

#[test]
fn an_armada_one_craft_flying_alongside_a_field_keeps_its_speed() {
    let (lowest, arrived, _, touched) = a1_flight(belt_map(0, 60, 200, &[-600], Vec::new()), v(-1500, 330), v(3000, 330), 0.0, 1, 200);
    assert!(arrived.is_some() && !touched);
    assert!(lowest >= 0.9 * 140.0, "slowed to {lowest}");
}

#[test]
fn an_armada_one_craft_in_front_of_a_belts_head_crosses_ahead_of_it() {
    // The belt's head reaches the course about when the craft does, just behind it: the craft
    // crosses ahead of the head instead of turning back down the whole belt, and keeps its speed.
    let xs = [-1150, -850, -550, -250];
    let (from, to) = (v(650, -1500), v(650, 1500));
    let (_, open, _, _) = a1_flight(belt_map(0, 60, 220, &[-9000], Vec::new()), from, to, 250.0, 0, 220);
    let (lowest, arrived, aside, touched) = a1_flight(belt_map(0, 60, 220, &xs, Vec::new()), from, to, 250.0, 4, 220);
    let (open, arrived) = (open.unwrap(), arrived.expect("arrives"));
    assert!(!touched, "touched the belt");
    assert!(arrived <= open + 60, "took {arrived} ticks against {open} on an open course");
    assert!(aside < 400.0, "strayed {aside} from the course");
    assert!(lowest >= 0.9 * 140.0, "slowed to {lowest}");
}

/// The whole flight from `p` by `aim` to `target` at 140 a second: how near it comes to `f`
/// (moving on at its velocity).
fn nearest_to_the_point(p: Vec3, aim: Vec3, target: Vec3, f: &MovingField) -> f64 {
    let s = Fixed::from_int(140);
    let (first, _) = super::unit((aim.x - p.x, aim.z - p.z)).unwrap();
    let late = first / s;
    let moved = MovingField { centre: Vec3 { x: f.centre.x + f.velocity.0 * late, y: Fixed::ZERO, z: f.centre.z + f.velocity.1 * late }, ..*f };
    nearest_on_the_way(p, aim, f).min(nearest_on_the_way(aim, target, &moved))
}

#[test]
fn a_field_coming_head_on_slightly_off_the_line_is_gone_round_from_rest() {
    // A craft at rest, a field coming straight down its course a little to either side: it goes
    // round the fixed side, never straight on.
    for off in [-30, 30] {
        let f = MovingField { centre: v(off, 1000), radius: Fixed::from_int(220), velocity: (Fixed::ZERO, Fixed::from_int(-60)) };
        let way = judge_at(v(0, -1000), v(0, 1500), &[f]);
        assert!(matches!(way, Way::Pass(_)), "offset {off}: {way:?}");
    }
}

#[test]
fn a_craft_with_no_way_past_and_no_safe_wait_never_flies_straight_on() {
    // A field far faster than the craft, about to run over it: no way round and no safe wait.
    let fast = MovingField { centre: v(-900, -900), radius: Fixed::from_int(220), velocity: (Fixed::from_int(400), Fixed::ZERO) };
    let way = judge_cruising(v(0, -1000), v(0, 1500), &[fast]);
    assert!(matches!(way, Way::Pass(_)), "{way:?}");
}

#[test]
fn a_way_round_a_field_beside_the_course_does_not_lead_into_the_one_ahead() {
    // A small field just beside the course near the craft, the field it would meet further on.
    let (p, t) = (v(0, 0), v(0, 2500));
    let beside = MovingField { centre: v(170, 300), radius: Fixed::from_int(60), velocity: (Fixed::from_int(-5), Fixed::ZERO) };
    let ahead = moving(-500, 1000, 220, 60);
    assert_eq!(judge_cruising(p, t, &[beside]), Way::Clear, "the small field alone is off the course");
    let Way::Pass(aim) = judge_cruising(p, t, &[beside, ahead]) else { panic!("no pass") };
    // The leg to the aim keeps clear of the field ahead; the straight line on from there to the
    // point (judged afresh each tick in flight) at least never crosses the field itself.
    let leg = nearest_on_the_way(p, aim, &ahead);
    assert!(leg >= 220.0 + BODY, "the leg to {aim:?} runs into the field ahead ({leg})");
    let near = nearest_to_the_point(p, aim, t, &ahead);
    assert!(near >= 220.0, "the way by {aim:?} leads through the field ahead ({near})");
}

#[test]
fn a_follower_never_takes_its_leaders_side_ahead_of_its_own_field_unchecked() {
    // Fields faster than the craft, about to run over it: whichever side the leader went, the
    // follower does not head off unchecked in front of its own field.
    let turn = || Fixed::ONE;
    let p = v(0, -1000);
    let craft = Craft { pos: p, target: v(0, 1500), speed: Fixed::from_int(140), moving: Fixed::from_int(140), body: Fixed::from_int(75), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
    let fast = MovingField { centre: v(-900, -900), radius: Fixed::from_int(220), velocity: (Fixed::from_int(400), Fixed::ZERO) };
    for sign in [Fixed::ONE, -Fixed::ONE] {
        let j = judge(&craft, Fixed::from_int(12), &[fast], Some((sign, fast.velocity)));
        if let Way::Pass(aim) = j.way {
            assert!(aim.x <= p.x, "side {sign:?}: heads in front of the field at {aim:?}");
        }
    }
}

#[test]
fn an_armada_one_craft_crossing_ahead_of_a_belts_head_keeps_to_that_side() {
    // Judged afresh each tick as it flies, the craft never swings from ahead of the head to
    // behind it, or back.
    let _g = crate::kinematics::a1::seam::set(crate::kinematics::a1_tests::params());
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let xs = [-1150, -850, -550, -250];
    let map = belt_map(0, 60, 220, &xs, Vec::new());
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: content_in(Profile::Sta1Classic), players: vec![seat], options: GameOptions::default() });
    let (from, to) = (v(650, -1500), v(650, 1500));
    let ship = put(&mut s, from);
    go(&mut s, &[ship], to);
    let model = crate::kinematics::Model::for_content(s.content().unwrap());
    let mut sides = Vec::new();
    for _ in 0..900 {
        s.step(&[]);
        let u = s.unit(ship).unwrap().clone();
        if gap(u.pos, to) < 200.0 {
            break;
        }
        let turn = || crate::kinematics::cruise_turn_rate(s.content().map(|c| &**c), &u, model);
        let craft = Craft { pos: u.pos, target: to, speed: u.stats.max_speed, moving: u.speed, body: s.body_radius(u.def), heading: u.heading, turn_rate: &turn };
        let j = judge(&craft, Fixed::from_int(12), &s.moving_fields(), None);
        if let Way::Pass(_) = j.way {
            sides.push(j.side);
        }
    }
    assert!(!sides.is_empty(), "never passed");
    assert!(sides.iter().all(|&x| x == sides[0]), "switched sides: {sides:?}");
}

#[test]
fn a_course_clear_only_at_the_crafts_present_higher_speed_is_not_flown_straight() {
    // The craft flies at twice the speed it may keep (slowing to a cap): at its present speed it
    // would cross before the field comes, at the speed allowed the field would be there.
    let turn = || Fixed::ONE;
    let (p, t) = (v(0, -1000), v(0, 1500));
    let fast = Craft { pos: p, target: t, speed: Fixed::from_int(140), moving: Fixed::from_int(280), body: Fixed::from_int(75), heading: (Fixed::ZERO, Fixed::ONE), turn_rate: &turn };
    let f = moving(-650, 0, 220, 60);
    let reach = Fixed::from_int(220 + 75 + 6);
    assert!(super::meets(p, (Fixed::ZERO, Fixed::ONE), Fixed::from_int(280), Fixed::from_int(20), &f, reach).is_none(), "clear at the higher speed");
    let way = judge(&fast, Fixed::from_int(12), &[f], None).way;
    assert_ne!(way, Way::Clear);
}

#[test]
fn a_craft_at_rest_heading_along_a_way_ahead_takes_it_only_where_it_gets_clear() {
    // Craft at rest at many places in front of a belt's head, each pointed along the way ahead it
    // would take at cruise speed. Where it still goes ahead, flying that way while speeding up
    // (from rest to cruise in two seconds) keeps clear of every field.
    let turn = || Fixed::ONE;
    let fields = train();
    let mut ahead = 0;
    for z in [-450, -350, -250] {
        for x in (0..=450).step_by(25) {
            let (p, t) = (v(x, z), v(x, 1500));
            let Way::Pass(cruising) = judge_cruising(p, t, &fields) else { continue };
            if cruising.x <= p.x {
                continue;
            }
            let (_, heading) = super::unit((cruising.x - p.x, cruising.z - p.z)).unwrap();
            let rest = Craft { pos: p, target: t, speed: Fixed::from_int(140), moving: Fixed::ZERO, body: Fixed::from_int(75), heading, turn_rate: &turn };
            let Way::Pass(aim) = judge(&rest, Fixed::from_int(12), &fields, None).way else { continue };
            if aim.x <= p.x {
                continue;
            }
            ahead += 1;
            let (len, dir) = super::unit((aim.x - p.x, aim.z - p.z)).unwrap();
            let (len, dx, dz) = (len.to_f32() as f64, dir.0.to_f32() as f64, dir.1.to_f32() as f64);
            for i in 0..=400 {
                let time = (len / 140.0 + 1.0) * i as f64 / 400.0;
                let flown = if time < 2.0 { 35.0 * time * time } else { 140.0 * (time - 1.0) };
                let (px, pz) = (x as f64 + dx * flown, z as f64 + dz * flown);
                for f in &fields {
                    let (cx, cz) = (f.centre.x.to_f32() as f64 + 60.0 * time, 0.0);
                    let square = (px - cx) * (px - cx) + (pz - cz) * (pz - cz);
                    assert!(square >= (220.0 + BODY) * (220.0 + BODY), "from rest at ({x}, {z}) ahead by {aim:?}: into a field after {time:.1} s");
                }
            }
        }
    }
    assert!(ahead > 0, "never goes ahead from rest");
}

#[test]
fn an_armada_one_craft_is_judged_at_the_warp_it_cruises_at_under_its_caps() {
    let mut s = sim(MapDef::empty());
    let id = put(&mut s, v(0, 0));
    let mut u = s.unit(id).unwrap().clone();
    u.stats.warp_speed = Fixed::from_int(500);
    assert_eq!(super::allowed_speed(&u, true, &[], &[], &[]), Fixed::from_int(500), "at warp");
    assert_eq!(super::allowed_speed(&u, false, &[], &[], &[]), u.stats.max_speed, "on impulse");
    let nebula = [(id, (Fixed::from_int(50), Fixed::from_int(200)))];
    assert_eq!(super::allowed_speed(&u, true, &nebula, &[], &[]), Fixed::from_int(200), "warp under a nebula's warp cap");
    assert_eq!(super::allowed_speed(&u, false, &nebula, &[], &[]), Fixed::from_int(50), "impulse under its impulse cap");
    assert_eq!(super::allowed_speed(&u, true, &[], &[(id, Fixed::from_int(70))], &[]), Fixed::from_int(70), "combat speed");
}

#[test]
fn a_field_behind_the_craft_and_slower_along_its_course_is_clear() {
    // Coming up from behind and across, but slower along the course than the craft: it is
    // outrun, so no turning for it.
    let f = MovingField { centre: v(-250, -1250), radius: Fixed::from_int(240), velocity: (Fixed::from_int(120), Fixed::from_int(100)) };
    assert_eq!(judge_cruising(v(0, -1000), v(0, 1500), &[f]), Way::Clear);
}

/// The judgement for a craft judged at `speed` while it flies at `moving`, heading for its point.
fn judge_flying(pos: Vec3, target: Vec3, speed: i32, moving: i32, fields: &[MovingField]) -> Way {
    let turn = || Fixed::ONE;
    let heading = super::unit((target.x - pos.x, target.z - pos.z)).unwrap().1;
    let craft = Craft { pos, target, speed: Fixed::from_int(speed), moving: Fixed::from_int(moving), body: Fixed::from_int(75), heading, turn_rate: &turn };
    judge(&craft, Fixed::from_int(12), fields, None).way
}

#[test]
fn a_field_behind_that_would_still_reach_the_craft_is_not_clear() {
    // At rest on a belt's line, ordered on along it: the field behind comes on faster than the
    // craft flies now, and runs into it while it gets up to speed.
    let f = moving(0, -1350, 220, 0);
    let f = MovingField { velocity: (Fixed::ZERO, Fixed::from_int(80)), ..f };
    assert_ne!(judge_flying(v(0, -1000), v(0, 1500), 140, 0, &[f]), Way::Clear);
    // Under way, a field behind that is slower along the course but sweeps across it fast
    // enough to cross the craft's body is not outrun either.
    let f = MovingField { centre: v(-400, -1100), radius: Fixed::from_int(220), velocity: (Fixed::from_int(400), Fixed::from_int(50)) };
    assert_ne!(judge_cruising(v(0, -1000), v(0, 1500), &[f]), Way::Clear);
}

#[test]
fn a_craft_at_rest_is_judged_getting_up_to_speed() {
    // Judged at a warp five times its impulse, but at rest: a field that crosses its line just
    // after a craft already cruising would have gone by meets it while it gets up to speed.
    let f = moving(-480, 600, 200, 100);
    assert_eq!(judge_flying(v(0, 0), v(0, 3000), 500, 500, &[f]), Way::Clear, "the craft at speed passes first");
    assert_ne!(judge_flying(v(0, 0), v(0, 3000), 500, 0, &[f]), Way::Clear);
}

#[test]
fn a_way_round_wraps_only_the_fields_it_crosses() {
    // A belt of fields far apart: only the first crosses the course; the way goes round it, not
    // round the belt's tail.
    let fields: Vec<MovingField> = [-400, -1400, -2400, -3400].iter().map(|&x| moving(x, 0, 220, 60)).collect();
    let p = v(0, -1000);
    let Way::Pass(aim) = judge_cruising(p, v(0, 1500), &fields) else { panic!("no pass") };
    assert!(aim.x.to_f32() > -1000.0, "wraps the belt's tail: {aim:?}");
    assert!(aim.z > p.z, "aims back: {aim:?}");
}

/// Armada I content whose cruiser flies impulse 20 and warp 100, warping on legs over `nearest`.
fn armada_one_warp(nearest: i32) -> Arc<ContentDb> {
    let base = content_in(Profile::Sta1Classic);
    let mut b = ContentDb::builder().profile(sta_content::Profile::Sta1Classic).features(sta_content::Profile::Sta1Classic.features());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_cruiser" {
            u.movement.max_speed = Fixed::from_int(20);
            u.movement.warp_speed = Fixed::from_int(100);
            u.movement.too_close_for_warp = Fixed::from_int(nearest);
            u.movement.heading_close_for_warp = Fixed::from_int(15);
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap())
}

/// An Armada I warp cruiser from `from` to `to` on `map`: the tick it arrives, and the most it
/// lost of its progress toward the point at any time.
fn a1_warp_flight(map: MapDef, from: Vec3, to: Vec3) -> (Option<u32>, f64) {
    let _g = crate::kinematics::a1::seam::set(crate::kinematics::a1_tests::params());
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map), content: armada_one_warp(100), players: vec![seat], options: GameOptions::default() });
    let ship = put(&mut s, from);
    go(&mut s, &[ship], to);
    let (mut nearest, mut lost) = (gap(from, to), 0.0f64);
    for tick in 0..3000 {
        s.step(&[]);
        let at = s.unit(ship).unwrap().pos;
        let left = gap(at, to);
        nearest = nearest.min(left);
        lost = lost.max(left - nearest);
        if left < 150.0 {
            return (Some(tick), lost);
        }
    }
    (None, lost)
}

/// The top speed of an Armada I warp cruiser, from rest, on its way to a point nearer than its warp
/// distance with a far leg queued behind it.
fn a1_top_speed_with_a_far_leg_queued(attacks: bool) -> f32 {
    let _g = crate::kinematics::a1::seam::set(crate::kinematics::a1_tests::params());
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    let mut s = Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: armada_one_warp(1000), players: vec![seat], options: GameOptions::default() });
    let ship = put(&mut s, v(0, 0));
    let enemy = put(&mut s, v(1500, 0));
    s.movement.set_waypoints(ship, vec![v(4000, 0)]);
    if attacks {
        s.weapons.set_attack(ship, enemy);
    }
    let u = s.units.get_mut(ship).unwrap();
    (u.heading, u.target) = ((Fixed::ONE, Fixed::ZERO), Some(v(900, 0)));
    let mut top = 0.0f32;
    for _ in 0..600 {
        s.step_kinematics(&[], &[], &[], &[]);
        top = top.max(s.unit(ship).unwrap().speed.to_f32());
    }
    top
}

/// A leg queued behind an attack does not let the attacker go to warp near its target.
#[test]
fn an_armada_one_attacker_near_its_target_does_not_warp_for_a_queued_leg() {
    let (attacker, mover) = (a1_top_speed_with_a_far_leg_queued(true), a1_top_speed_with_a_far_leg_queued(false));
    assert!(attacker <= 21.0, "the attacker reached {attacker}, its impulse speed is 20");
    assert!(mover > 30.0, "a craft on a long course flies it at warp, this one reached {mover}");
}

#[test]
fn an_armada_one_craft_at_warp_outruns_a_field_coming_up_behind_it() {
    // At warp the craft flies a long leg across a belt; a field of the belt comes up behind it
    // and to its side, slower than the craft's warp but faster than its impulse. The craft flies
    // on: no turning back, and it gets there in the time of an open course.
    let (from, to) = (v(0, -200), v(2800, 900));
    let (open, _) = a1_warp_flight(belt_map(150, 80, 200, &[-9000], Vec::new()), from, to);
    let (arrived, lost) = a1_warp_flight(belt_map(150, 80, 200, &[-600], Vec::new()), from, to);
    let (open, arrived) = (open.expect("arrives on the open course"), arrived.expect("arrives"));
    assert!(lost < 20.0, "turned back: lost {lost:.0} of its way");
    assert!(arrived <= open + 30, "took {arrived} ticks against {open} on an open course");
}
