//! Move-goal displacement off stopped objects (`avoidanceClass`, Armada II family).
//! Invented definitions and numbers.

use std::sync::Arc;

use sta_content::{BorgFlight, BorgLinear, ContentDb, FlightControl, MoveStats, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::goal::displaced;
use crate::command::{Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn p3(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: n(y), z: n(z) }
}

fn fl(x: Fixed) -> f64 {
    x.to_f32() as f64
}

fn dist(a: Vec3, b: Vec3) -> f64 {
    let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
    fl((x * x + y * y + z * z).sqrt())
}

/// Full radius of every test object: two make a displacement radius of 40.
const RADIUS: i32 = 20;

/// The full radius of one more than five times that.
const GIANT: i32 = 150;

fn ship(name: &str, class: &str, avoidance: Option<i32>) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.race = "tq".into();
    d.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 1.0);
    d.movement.combat_speed = n(70);
    d.radius = n(RADIUS);
    d.hull = n(100_000);
    d.stats.avoidance_class = avoidance;
    d
}

fn still(name: &str, class: &str, avoidance: Option<i32>) -> UnitDef {
    let mut d = ship(name, class, avoidance);
    d.movement = MoveStats::STATIC;
    d
}

fn db(profile: Profile) -> Arc<ContentDb> {
    let mut starbase = ship("tq_mobile_base", "craft", None);
    starbase.is_starbase = true;
    // Borg flight control measures its arrival in height too, so lifted over a parked craft it has
    // not arrived.
    let mut cube = ship("tq_cube", "craft", None);
    let linear = BorgLinear { braccel_control_stiffness: n(4), front_back_inertia: n(5), too_slow_to_turn: n(4) };
    cube.movement.control = FlightControl::Borg;
    cube.movement.borg = Some(BorgFlight { sets: [linear; 2], max_rotation_speed: n(1), rotation_acceleration: n(2), rotation_stiffness: n(2) });
    cube.movement.too_close_to_turn = n(RADIUS);
    let mut giant = ship("tq_giant", "craft", None);
    giant.radius = n(GIANT);
    let mut ghost = ship("tq_ghost", "craft", None);
    ghost.skip_craft_separation = true;
    let mut globe = still("tq_globe", "planet", Some(0));
    globe.radius = n(200);
    Arc::new(
        ContentDb::builder()
            .profile(profile)
            .features(profile.features())
            .unit(ship("tq_cutter", "craft", None))
            .unit(ship("tq_tag_one", "craft", Some(1)))
            .unit(ship("tq_opt_out", "craft", Some(0)))
            .unit(starbase)
            .unit(cube)
            .unit(giant)
            .unit(ghost)
            .unit(UnitDef::new("tq_gate", "wormhole_obj"))
            .unit(globe)
            .unit(still("tq_depot", "starbase", Some(7)))
            .unit(still("tq_world", "planet", None))
            .unit(still("tq_backdrop", "planet_obj", None))
            .unit(still("tq_rock", "moon", Some(10)))
            .unit(still("tq_hole", "blackhole", None))
            .build()
            .expect("consistent"),
    )
}

fn sim(profile: Profile) -> Sim {
    sim_on(profile, sta_content::MapDef::empty())
}

fn sim_on(profile: Profile, map: sta_content::MapDef) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(1), race: "tq".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(map),
        content: db(profile),
        players: vec![seat(1), seat(2)],
        options: GameOptions::default(),
    })
}

fn put(sim: &mut Sim, def: &str, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(def).unwrap();
    sim.spawn_def(key, PlayerId(1), at, (n(1), n(0))).unwrap()
}

fn go(sim: &mut Sim, ids: &[EntityId], to: Vec3) {
    let kind = CommandKind::Order(Order::Move { units: ids.to_vec(), to, queue: false, mode: None });
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind }]);
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

fn pos(sim: &Sim, id: EntityId) -> Vec3 {
    sim.unit(id).unwrap().pos
}

fn target(sim: &Sim, id: EntityId) -> Option<Vec3> {
    sim.unit(id).unwrap().target
}

const DISPLACING: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// A mover at the origin ordered to a goal inside an obstacle 300 away; one application of
/// the rule to the goal the order holds. Returns the target after it and before it.
fn one_tick(profile: Profile, obstacle: &str, mover: &str, goal: Vec3) -> (Option<Vec3>, Vec3) {
    let mut sim = sim(profile);
    put(&mut sim, obstacle, p3(300, 0, 0));
    let m = put(&mut sim, mover, p3(0, 0, 0));
    go(&mut sim, &[m], goal);
    sim.unit_mut(m).unwrap().target = Some(goal);
    sim.displace_move_goals();
    (target(&sim, m), goal)
}

#[test]
fn formula_turns_the_goal_toward_the_edge_at_the_same_distance() {
    let got = displaced(p3(0, 0, 0), p3(100, 0, 0), n(50), p3(100, 0, 10)).unwrap();
    // (100, 0, 50) scaled to |(100, 0, 10)|.
    // |(100, 0, 10)| / |(100, 0, 50)|, worked by hand.
    let scale = 100.498_756 / 111.803_399;
    assert!((fl(got.x) - 100.0 * scale).abs() < 1e-3, "{got:?}");
    assert!((fl(got.z) - 50.0 * scale).abs() < 1e-3, "{got:?}");
    assert_eq!(got.y, Fixed::ZERO);
    // On the line through the centre (beyond or before it): unchanged.
    assert_eq!(displaced(p3(0, 0, 0), p3(100, 0, 0), n(50), p3(110, 0, 0)), None);
    assert_eq!(displaced(p3(0, 0, 0), p3(100, 0, 0), n(50), p3(80, 0, 0)), None);
    // At the centre: STA64 leaves it (undefined in the original).
    assert_eq!(displaced(p3(0, 0, 0), p3(100, 0, 0), n(50), p3(100, 0, 0)), None);
}

#[test]
fn a_parked_craft_displaces_the_goal_in_every_armada2_profile() {
    for profile in DISPLACING {
        let (t, goal) = one_tick(profile, "tq_tag_one", "tq_cutter", p3(300, 0, 10));
        let t = t.expect("still moving");
        assert_ne!(t, goal, "{profile:?}");
        assert_eq!(fl(t.y), 0.0);
        // Same travel distance from the mover's position this tick.
        assert!((dist(t, p3(0, 0, 0)) - dist(goal, p3(0, 0, 0))).abs() < 1.0, "{profile:?} {t:?}");
    }
}

#[test]
fn a_parked_craft_is_no_longer_shoved_and_the_goal_leaves_it_over_ticks() {
    for profile in DISPLACING {
        let mut sim = sim(profile);
        let parked = put(&mut sim, "tq_cutter", p3(300, 0, 0));
        let mover = put(&mut sim, "tq_cutter", p3(0, 0, 0));
        go(&mut sim, &[mover], p3(300, 0, 10));
        // The persisted goal iterates out of the sphere while the craft is still on its way.
        run(&mut sim, 15);
        let t = target(&sim, mover).expect("still on the way");
        assert!(dist(t, p3(300, 0, 0)) >= 40.0 - 1e-3, "{profile:?} goal still inside: {t:?}");
        run(&mut sim, 600);
        assert_eq!(pos(&sim, parked), p3(300, 0, 0), "{profile:?}: the parked craft was shoved");
        assert!(dist(pos(&sim, mover), p3(300, 0, 0)) >= 30.0, "{profile:?}");
    }
}

#[test]
fn class_zero_moons_black_holes_and_background_planets_never_displace() {
    for obstacle in ["tq_opt_out", "tq_rock", "tq_hole", "tq_backdrop"] {
        let (t, goal) = one_tick(Profile::Sta2Classic, obstacle, "tq_cutter", p3(300, 0, 10));
        assert_eq!(t, Some(goal), "{obstacle}");
    }
}

#[test]
fn stations_and_planets_displace() {
    for obstacle in ["tq_depot", "tq_world"] {
        let (t, goal) = one_tick(Profile::Fo4, obstacle, "tq_cutter", p3(300, 0, 10));
        assert_ne!(t, Some(goal), "{obstacle}");
    }
}

#[test]
fn a_starbase_mover_skips_the_rule() {
    let (t, goal) = one_tick(Profile::Sta2Classic, "tq_cutter", "tq_mobile_base", p3(300, 0, 10));
    assert_eq!(t, Some(goal));
}

#[test]
fn a_moving_obstacle_counts_only_at_or_below_the_stopped_speed() {
    for (speed, displaces) in [(6, false), (5, true)] {
        let mut sim = sim(Profile::Sta2Classic);
        let o = put(&mut sim, "tq_cutter", p3(300, 0, 0));
        let m = put(&mut sim, "tq_cutter", p3(0, 0, 0));
        go(&mut sim, &[m], p3(300, 0, 10));
        sim.unit_mut(m).unwrap().target = Some(p3(300, 0, 10));
        sim.unit_mut(o).unwrap().speed = n(speed);
        sim.displace_move_goals();
        assert_eq!(target(&sim, m) != Some(p3(300, 0, 10)), displaces, "speed {speed}");
    }
}

#[test]
fn only_obstacles_near_the_mover_count() {
    let mut sim = sim(Profile::Sta2Classic);
    put(&mut sim, "tq_cutter", p3(600, 0, 0));
    let m = put(&mut sim, "tq_cutter", p3(0, 0, 0));
    go(&mut sim, &[m], p3(600, 0, 10));
    sim.unit_mut(m).unwrap().target = Some(p3(600, 0, 10));
    sim.displace_move_goals();
    assert_eq!(target(&sim, m), Some(p3(600, 0, 10)), "600 away: outside the search box");
    sim.unit_mut(m).unwrap().pos = p3(150, 0, 0);
    sim.displace_move_goals();
    assert_ne!(target(&sim, m), Some(p3(600, 0, 10)), "450 away: inside it");
}

#[test]
fn a_member_of_the_movers_group_never_displaces_its_goal() {
    let mut sim = sim(Profile::Sta2Classic);
    let a = put(&mut sim, "tq_cutter", p3(0, 0, 0));
    let b = put(&mut sim, "tq_cutter", p3(0, 0, 80));
    go(&mut sim, &[a, b], p3(2000, 0, 0));
    let group = sim.group_of(a).map(|g| g.id);
    assert!(group.is_some() && group == sim.group_of(b).map(|g| g.id));
    // B stopped in front of A, A's goal inside it: a group member is skipped.
    sim.unit_mut(b).unwrap().pos = p3(300, 0, 0);
    sim.unit_mut(b).unwrap().speed = Fixed::ZERO;
    sim.unit_mut(a).unwrap().target = Some(p3(300, 0, 10));
    sim.displace_move_goals();
    assert_eq!(target(&sim, a), Some(p3(300, 0, 10)));
}

#[test]
fn a_group_ordered_into_a_parked_craft_stays_together_and_leaves_it_in_place() {
    for profile in DISPLACING {
        let mut sim = sim(profile);
        let parked = put(&mut sim, "tq_cutter", p3(900, 0, 0));
        let ids = [
            put(&mut sim, "tq_cutter", p3(0, 0, -70)),
            put(&mut sim, "tq_cutter", p3(0, 0, 0)),
            put(&mut sim, "tq_cutter", p3(0, 0, 70)),
        ];
        go(&mut sim, &ids, p3(900, 0, 10));
        let group = sim.group_of(ids[0]).map(|g| g.id);
        assert!(group.is_some());
        let mut last = [None; 3];
        for _ in 0..900 {
            sim.step(&[]);
            for (k, id) in ids.into_iter().enumerate() {
                let g = sim.group_of(id).map(|g| g.id);
                assert!(g.is_none() || g == group, "{profile:?}: the group split");
                last[k] = target(&sim, id).or(last[k]);
            }
        }
        assert_eq!(pos(&sim, parked), p3(900, 0, 0), "{profile:?}: the parked craft was shoved");
        for (id, goal) in ids.into_iter().zip(last) {
            let goal = goal.expect("each member had a goal");
            // No member's goal stays inside the parked craft (radius sum 40).
            assert!(dist(goal, p3(900, 0, 0)) >= 40.0 - 1e-3, "{profile:?}: {id:?} aimed into it: {goal:?}");
            assert!(dist(pos(&sim, id), p3(900, 0, 0)) < 400.0, "{profile:?}: a member strayed");
        }
    }
}

#[test]
fn armada1_and_native_keep_their_rules() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (t, goal) = one_tick(profile, "tq_tag_one", "tq_cutter", p3(300, 0, 10));
        assert_eq!(t, Some(goal), "{profile:?}");
    }
}

/// Put `follower` 100 behind `slot` in X, so a point 15 off `slot` in Z lies off its line.
fn beside(sim: &mut Sim, follower: EntityId, slot: Vec3) {
    sim.unit_mut(follower).unwrap().pos = Vec3 { x: slot.x - n(100), ..slot };
}

/// A formation ordered to `to`, one tick later: the sim, the leader and a follower that
/// started near the origin. Two members start behind, so the group (which dissolves once most
/// members are near the destination) stays together.
fn formation(profile: Profile, to: Vec3) -> (Sim, EntityId, EntityId) {
    let mut sim = sim(profile);
    let near = [put(&mut sim, "tq_cutter", p3(0, 0, 0)), put(&mut sim, "tq_cutter", p3(0, 0, 80))];
    let far = [put(&mut sim, "tq_cutter", p3(-600, 0, 0)), put(&mut sim, "tq_cutter", p3(-600, 0, 80))];
    let kind = CommandKind::Order(Order::Move {
        units: [near, far].concat(),
        to,
        queue: false,
        mode: Some(crate::command::MoveMode::Formation),
    });
    sim.step(&[Command { player: PlayerId(1), seq: 0, kind }]);
    let g = sim.group_of(near[0]).expect("a formation group");
    assert_eq!(g.mode, crate::command::MoveMode::Formation);
    let leader = g.leader;
    let follower = near.into_iter().find(|&id| id != leader).unwrap();
    (sim, leader, follower)
}

/// The follow branch, leader on its way: a slot point inside a parked outsider is displaced
/// (turned toward its edge at the same travel distance), afresh every tick.
#[test]
fn a_follower_slot_inside_a_parked_craft_is_displaced_while_the_leader_moves() {
    for profile in DISPLACING {
        let (mut sim, leader, follower) = formation(profile, p3(400, 0, 0));
        let slot = target(&sim, follower).expect("steering at its slot");
        beside(&mut sim, follower, slot);
        let from = pos(&sim, follower);
        put(&mut sim, "tq_tag_one", Vec3 { z: slot.z + n(15), ..slot });
        sim.step(&[]);
        assert!(target(&sim, leader).is_some(), "{profile:?}: the leader is still on its way");
        let got = target(&sim, follower).expect("still steering");
        assert!(dist(got, slot) > 1.0, "{profile:?}: slot point not displaced: {got:?}");
        assert!((dist(got, from) - dist(slot, from)).abs() < 12.0, "{profile:?}: travel distance changed: {got:?}");
        // An outsider of class 0 leaves the slot point alone.
        let (mut sim, _, follower) = formation(profile, p3(400, 0, 0));
        let slot = target(&sim, follower).unwrap();
        beside(&mut sim, follower, slot);
        put(&mut sim, "tq_opt_out", Vec3 { z: slot.z + n(15), ..slot });
        sim.step(&[]);
        assert!(dist(target(&sim, follower).unwrap(), slot) < 1.0, "{profile:?}: class 0 displaced the slot");
    }
}

/// The follow branch, leader idle: a follower whose slot point lies inside a parked outsider
/// is held (keeps the target it had, no new steering), as the original's stop branch does.
#[test]
fn a_follower_slot_inside_a_parked_craft_is_held_while_the_leader_is_idle() {
    let marker = p3(0, 0, -300);
    let held = |profile: Profile, obstacle: &str| {
        let (mut sim, leader, follower) = formation(profile, p3(400, 0, 0));
        sim.unit_mut(leader).unwrap().target = None;
        sim.step(&[]);
        assert!(sim.group_of(follower).is_some(), "{profile:?}: the group is still together");
        let slot = target(&sim, follower).expect("steering at its slot beside the idle leader");
        beside(&mut sim, follower, slot);
        put(&mut sim, obstacle, Vec3 { z: slot.z + n(10), ..slot });
        sim.unit_mut(follower).unwrap().target = Some(marker);
        sim.step(&[]);
        target(&sim, follower) == Some(marker)
    };
    for profile in DISPLACING {
        assert!(held(profile, "tq_tag_one"), "{profile:?}: not held");
        assert!(!held(profile, "tq_opt_out"), "{profile:?}: held by a class-0 craft");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert!(!held(profile, "tq_tag_one"), "{profile:?}: the follow branch is Armada II family only");
    }
}

/// The follow branch's stop test is the leader having no target and no job of its own: a
/// leader on a job without a target (here a scripted order) does not hold its followers.
#[test]
fn a_leader_on_a_job_without_a_target_is_not_idle() {
    let (mut sim, leader, follower) = formation(Profile::Sta2Classic, p3(400, 0, 0));
    sim.unit_mut(leader).unwrap().target = None;
    assert!(sim.leader_idle(leader));
    sim.scripted = crate::orders::Scripted::from_rows(vec![(leader, crate::orders::Job::Guard { ward: follower, offset: Vec3::ZERO })]).unwrap();
    assert!(!sim.leader_idle(leader));
    // A plain move is no job either.
    sim.unit_mut(leader).unwrap().target = Some(p3(400, 0, 0));
    assert!(!sim.leader_idle(leader));
}

/// A formation follower flying its own solo point (STA64's G6 stuck recovery) takes the
/// plain-move rule on that point, and the result stays its solo point.
#[test]
fn a_solo_follower_point_inside_a_parked_craft_is_displaced_and_kept() {
    for profile in DISPLACING {
        let (mut sim, _, follower) = formation(profile, p3(400, 0, 0));
        // Far behind its slot (beyond the distance at which it rejoins the formation).
        let at = p3(-1200, 0, 80);
        sim.unit_mut(follower).unwrap().pos = at;
        let solo = Vec3 { x: at.x + n(300), ..at };
        put(&mut sim, "tq_tag_one", Vec3 { z: solo.z + n(15), ..solo });
        sim.groups.force_solo_target(follower, solo);
        sim.step(&[]);
        let kept = sim.group_of(follower).and_then(|g| g.member(follower)).and_then(|m| m.state.solo_target);
        let kept = kept.expect("still flying its solo point");
        assert!(dist(kept, solo) > 1.0, "{profile:?}: solo point not displaced: {kept:?}");
    }
}

/// A follower whose own point lies inside a solid comes to the solid's edge, takes up its place
/// again there and flies on to it. Nobody else is under way, so a follower without a goal would end
/// the group. (The others lie far from the destination: near it the group ends another way.)
#[test]
fn a_follower_whose_own_point_is_inside_a_solid_flies_on_to_its_place() {
    for profile in DISPLACING.into_iter().chain([Profile::Sta1Classic]) {
        let (mut sim, leader, follower) = formation(profile, p3(6000, 0, 0));
        let point = p3(-800, 0, 1000);
        put(&mut sim, "tq_globe", point);
        sim.unit_mut(follower).unwrap().pos = p3(-1400, 0, 1600);
        for u in sim.group_of(leader).unwrap().members.iter().map(|m| m.entity).filter(|&id| id != follower).collect::<Vec<_>>() {
            sim.unit_mut(u).unwrap().target = None;
        }
        sim.groups.force_solo_target(follower, point);
        run(&mut sim, 1500);
        let off = dist(pos(&sim, follower), pos(&sim, leader));
        assert!(off < 300.0, "{profile:?}: stopped {off} from its leader at {:?}", pos(&sim, follower));
    }
}

/// A goal on a parked craft's very middle is not displaced: the craft comes to rest touching the
/// parked one, well before the stuck-order watch would end its order. The same for a crowd, and for a
/// parked craft so large that its middle is far away.
#[test]
fn a_craft_sent_onto_a_parked_one_has_arrived_when_it_touches_it() {
    for profile in DISPLACING {
        for (parked, count, near) in [("tq_cutter", 1, 6 * RADIUS), ("tq_cutter", 4, 6 * RADIUS), ("tq_giant", 1, GIANT + 2 * RADIUS)] {
            let mut sim = sim(profile);
            put(&mut sim, parked, p3(600, 0, 0));
            let movers: Vec<EntityId> = (0..count).map(|i| put(&mut sim, "tq_cube", p3(0, 0, i * 60))).collect();
            for &m in &movers {
                go(&mut sim, &[m], p3(600, 0, 0));
            }
            run(&mut sim, 1200);
            for &m in &movers {
                assert_eq!(target(&sim, m), None, "{profile:?} {parked} {count}: at {:?}", pos(&sim, m));
                assert!(dist(pos(&sim, m), p3(600, 0, 0)) <= near as f64, "{profile:?} {parked} {count}: {:?}", pos(&sim, m));
            }
        }
    }
}

/// A goal inside a parked craft is moved to its edge on a warp move as on a plain one.
#[test]
fn a_warp_goal_inside_a_parked_craft_is_displaced_too() {
    for profile in DISPLACING {
        let mut sim = sim(profile);
        let m = put(&mut sim, "tq_cutter", p3(0, 0, 0));
        let goal = p3(300, 0, 15);
        put(&mut sim, "tq_cutter", p3(300, 0, 0));
        sim.unit_mut(m).unwrap().target = Some(goal);
        sim.scripted = crate::orders::Scripted::from_rows(vec![(m, crate::orders::Job::Warp)]).unwrap();
        sim.displace_move_goals();
        assert_ne!(target(&sim, m), Some(goal), "{profile:?}");
    }
}

/// Whether the craft `m` rests by the rule after `idle` ticks without headway.
fn rests(sim: &mut Sim, m: EntityId, idle: u64) -> bool {
    sim.watch_orders();
    sim.clock += idle;
    sim.rest_at_taken_goals();
    target(sim, m).is_none()
}

/// Only a taken goal, beside a parked craft, after a wait: a free one, one farther off, an
/// untouched parked craft and a craft that has only just come to a stop leave the order as it is.
#[test]
fn a_craft_rests_early_only_against_a_parked_craft_and_near_a_taken_goal() {
    // The mover at the origin; the parked craft it touches; the goal; another parked craft; the
    // ticks without progress.
    for (touched, goal, other, idle, stops) in [
        (p3(41, 0, 0), p3(80, 0, 0), p3(85, 0, 0), 150, true),
        (p3(41, 0, 0), p3(80, 0, 0), p3(85, 0, 0), 149, false),
        (p3(41, 0, 0), p3(110, 0, 0), p3(300, 0, 0), 150, false),
        (p3(41, 0, 0), p3(130, 0, 0), p3(135, 0, 0), 150, false),
        (p3(60, 0, 0), p3(80, 0, 0), p3(300, 0, 0), 150, false),
    ] {
        let mut sim = sim(Profile::Sta2Classic);
        let m = put(&mut sim, "tq_cutter", p3(0, 0, 0));
        put(&mut sim, "tq_cutter", touched);
        put(&mut sim, "tq_cutter", other);
        sim.unit_mut(m).unwrap().target = Some(goal);
        assert_eq!(rests(&mut sim, m, idle), stops, "touching {touched:?}, goal {goal:?}, {idle} ticks");
    }
}

/// More legs to fly, a job of its own, a wormhole on the goal, or a parked craft that holds nobody
/// off: the order goes on.
#[test]
fn a_craft_with_more_to_do_does_not_rest_at_a_taken_goal() {
    let goal = p3(45, 0, 0);
    let on = |map, parked: &str, change: &dyn Fn(&mut Sim, EntityId)| {
        let mut sim = sim_on(Profile::Sta2Classic, map);
        let m = put(&mut sim, "tq_cutter", p3(0, 0, 0));
        put(&mut sim, parked, p3(41, 0, 0));
        sim.unit_mut(m).unwrap().target = Some(goal);
        change(&mut sim, m);
        rests(&mut sim, m, 150)
    };
    let scene = |parked: &str, change: &dyn Fn(&mut Sim, EntityId)| on(sta_content::MapDef::empty(), parked, change);
    assert!(scene("tq_cutter", &|_, _| {}), "a plain move");
    let warp = |sim: &mut Sim, m| sim.scripted = crate::orders::Scripted::from_rows(vec![(m, crate::orders::Job::Warp)]).unwrap();
    assert!(scene("tq_cutter", &warp), "a warp move");
    assert!(!scene("tq_ghost", &|_, _| {}), "a craft that holds nobody off");
    assert!(!scene("tq_cutter", &|sim, m| sim.movement.push_waypoint(m, p3(900, 0, 0))), "more legs");
    let job = |sim: &mut Sim, m| sim.scripted = crate::orders::Scripted::from_rows(vec![(m, crate::orders::Job::Guard { ward: m, offset: Vec3::ZERO })]).unwrap();
    assert!(!scene("tq_cutter", &job), "a job of its own");
    let gate = |(i, pos)| sta_content::MapObject { odf: "tq_gate".into(), owner: None, pos, heading: (n(1), n(0)), label: Some(format!("G{i}")), initial: None };
    let mut map = sta_content::MapDef::empty();
    map.objects = [goal, p3(5000, 0, 0)].into_iter().enumerate().map(gate).collect();
    assert!(!on(map, "tq_cutter", &|sim, _| assert!(sim.is_gate_destination(goal), "the gates are a pair")), "a wormhole");
}

/// The group sends a formation follower on again every tick, to its place or on a way of its own
/// there: the rule leaves its order to the stuck-order watch, whose clock runs on.
#[test]
fn a_follower_at_a_taken_place_is_left_to_the_watch() {
    for profile in DISPLACING {
        for solo in [false, true] {
            let (mut sim, leader, follower) = formation(profile, p3(3000, 0, 0));
            sim.unit_mut(leader).unwrap().target = None;
            let at = p3(-1500, 0, 80);
            let goal = Vec3 { x: at.x + n(45), ..at };
            put(&mut sim, "tq_cutter", Vec3 { x: at.x + n(41), ..at });
            if solo {
                sim.groups.force_solo_target(follower, goal);
            }
            let u = sim.unit_mut(follower).unwrap();
            (u.pos, u.target) = (at, Some(goal));
            assert!(!rests(&mut sim, follower, 150), "{profile:?}: solo {solo}");
            assert_eq!(sim.watchdog.idle(follower, goal, sim.clock), 150, "{profile:?}: solo {solo}");
            sim.leave_group(follower);
            sim.rest_at_taken_goals();
            assert_eq!(target(&sim, follower), None, "{profile:?}: on its own, solo {solo}");
        }
    }
}
