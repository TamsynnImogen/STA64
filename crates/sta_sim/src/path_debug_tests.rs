//! The path debug picture is read-only, and shows the planner, the moving-field judge and the
//! stuck-order watch (`path_debug`).

use std::sync::Arc;

use sta_content::{AsteroidBelt, BeltPath, ContentDb, MapDef, Region, RegionKind, RegionShape};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::MovingDecision;
use crate::command::{Command, CommandKind, MoveMode, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// Fake content whose cruiser has a circle of 100.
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

fn field(at: Vec3, radius: i32) -> Region {
    Region { kind: RegionKind::AsteroidField, odf: "fx_asteroids".into(), shape: RegionShape::Sphere { centre: at, radius: Fixed::from_int(radius) } }
}

/// A belt along X at Z 0 moving +X at 60 a second with fields of radius 220 starting at `xs`,
/// a static field of radius 300 at (2000, 0), and a hazard nebula of radius 400 at (-3000, 0) (a
/// class the content does not know: the rules' default nebula cost).
fn map(xs: &[i32]) -> MapDef {
    let mut map = MapDef::empty();
    let points = (0..41).map(|i| v(-8000 + i * 400, 0)).collect();
    map.belt_paths.push(BeltPath::new(points, Fixed::from_int(60) / Fixed::from_int(400)));
    for &x in xs {
        map.belts.push(AsteroidBelt { region: map.regions.len() as u32, path: 0, offset: Vec3::ZERO, t: Fixed::from_int(x + 8000) / Fixed::from_int(400) });
        map.regions.push(field(v(x, 0), 220));
    }
    map.regions.push(field(v(2000, 0), 300));
    map.regions.push(Region { kind: RegionKind::Nebula, odf: "fx_nebula".into(), shape: RegionShape::Sphere { centre: v(-3000, 0), radius: Fixed::from_int(400) } });
    map
}

fn sim() -> Sim {
    let seat = PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup { seed: 3, map: Arc::new(map(&[-1150, -850, -550, -250])), content: content(), players: vec![seat], options: GameOptions::default() })
}

fn put(sim: &mut Sim, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key("fx_cruiser").unwrap();
    sim.spawn_def(key, PlayerId(1), at, (Fixed::ZERO, Fixed::ONE)).unwrap()
}

fn go(sim: &mut Sim, id: EntityId, to: Vec3, seq: u32) {
    let kind = CommandKind::Order(Order::Move { units: vec![id], to, queue: false, mode: None });
    sim.step(&[Command { player: PlayerId(1), seq, kind }]);
}

/// Two craft: one crossing the moving belt, one crossing the static field.
fn scene() -> (Sim, [EntityId; 2]) {
    let mut s = sim();
    let a = put(&mut s, v(0, -1500));
    let b = put(&mut s, v(2000, -1500));
    go(&mut s, a, v(0, 1500), 0);
    go(&mut s, b, v(2000, 1500), 1);
    (s, [a, b])
}

#[test]
fn asking_for_the_picture_every_tick_changes_no_digest_and_no_snapshot() {
    // Two craft as above, and a formation of two crossing the nebula.
    let wide = || {
        let (mut s, [a, b]) = scene();
        let pair = [put(&mut s, v(-3100, -1500)), put(&mut s, v(-2900, -1500))];
        let kind = CommandKind::Order(Order::Move { units: pair.to_vec(), to: v(-3000, 1500), queue: false, mode: Some(MoveMode::Formation) });
        s.step(&[Command { player: PlayerId(1), seq: 2, kind }]);
        (s, [a, b, pair[0], pair[1]])
    };
    let (mut plain, ids) = wide();
    let (mut asked, _) = wide();
    let mut leaders = 0;
    let mut decisions = Vec::new();
    for _ in 0..600 {
        let before = asked.snapshot();
        let picture = WorldSource::path_debug(&asked, &ids, true).expect("a live sim answers");
        assert_eq!(asked.snapshot(), before, "the picture wrote to the sim");
        decisions.extend(picture.units.iter().filter_map(|u| u.moving.as_ref().map(|m| m.decision)));
        leaders += picture.units.iter().filter(|u| u.leader.is_some()).count();
        assert!(picture.map.as_ref().is_some_and(|m| m.hazards.iter().any(|h| matches!(h.shape, crate::spatial::Solid::Sphere { centre, .. } if centre == v(-3000, 0)))), "the nebula is planned round");
        let (p, q) = (plain.step(&[]), asked.step(&[]));
        assert_eq!(p.view.digest, q.view.digest, "diverged on tick {}", p.view.tick);
    }
    assert_eq!(plain.snapshot(), asked.snapshot());
    assert!(decisions.contains(&MovingDecision::Pass) || decisions.contains(&MovingDecision::Wait), "the judge was never seen deciding: {decisions:?}");
    assert!(leaders > 0, "the formation follower was never seen with its leader");
}

#[test]
fn the_picture_shows_route_judge_watch_and_map() {
    let (mut s, [a, b]) = scene();
    for _ in 0..10 {
        s.step(&[]);
    }
    let picture = s.path_debug(&[a, b, EntityId(9999)], true);
    assert_eq!(picture.units.len(), 2, "an unknown id is left out");
    let (ua, ub) = (&picture.units[0], &picture.units[1]);
    assert_eq!(ua.order, Some(v(0, 1500)));
    let moving = ua.moving.as_ref().expect("the belt crosser is judged");
    assert!(!moving.fields.is_empty(), "the fields ahead are weighed");
    for f in &moving.fields {
        assert_eq!(f.ghost.x, f.centre.x + f.velocity.0 * f.at);
        assert_eq!(f.tangents.len(), 2);
    }
    assert!(ua.steering_aim.is_some() || moving.decision == MovingDecision::Wait);
    assert!(ua.watch.is_some_and(|w| !w.replanned && w.keep_out.is_none() && w.stalled < w.replan_after));
    // The static field crosser's straight leg is blocked: its route goes round and ends at the target.
    assert_eq!(ub.route.last(), Some(&v(2000, 1500)), "route {:?}", ub.route);
    assert!(ub.route.len() >= 2, "route {:?}", ub.route);
    let map = picture.map.expect("asked for the map");
    assert_eq!(map.moving.len(), 4);
    assert!(map.moving.iter().all(|m| m.2.0 > Fixed::ZERO), "the belt moves +X");
    assert!(!map.solids.is_empty() || !map.hazards.is_empty(), "the static field is planned round");
    // Nothing asked: nothing worked out.
    assert_eq!(s.path_debug(&[], false), super::PathDebug::default());
}
