//! The shot director's rules on their own.

use super::*;

const MASTER: f32 = 1.0;

fn kind(priority: f32, duration: f32) -> ShotKind {
    ShotKind::new(priority, duration, ShotSize::Cu, Movement::First, Movement::First)
}

fn shot(priority: f32, duration: f32, born: f32, at: Vec3, e: u32) -> Shot {
    Shot::new(kind(priority, duration), born, vec![EntityId(e)], at)
}

/// Every entity lives, on seat 0, a hundred units further along x than the one before.
fn everyone(id: EntityId) -> Option<Subject> {
    Some(Subject { seat: PlayerId(0), pos: Vec3::X * 100.0 * id.0 as f32, radius: 30.0 })
}

fn nobody(_: EntityId) -> Option<Subject> {
    None
}

/// The entities of the next shot at `now`.
fn next(d: &mut Director, now: f32) -> Vec<u32> {
    d.choose(now, MASTER, &everyone, None).map(|s| s.shot.entities.iter().map(|e| e.0).collect()).unwrap_or_default()
}

fn close(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

#[test]
fn a_shots_priority_decays_with_the_time_it_has_left() {
    let s = shot(8.0, 4.0, 10.0, Vec3::ZERO, 1);
    assert_eq!(s.live_priority(10.0), 8.0);
    assert_eq!(s.live_priority(12.0), 4.0);
    assert_eq!(s.live_priority(14.0), 0.0);
    assert_eq!(s.live_priority(99.0), 0.0, "never negative");
    assert_eq!(shot(8.0, 0.0, 0.0, Vec3::ZERO, 1).live_priority(0.0), 0.0, "no division by a zero duration");
}

#[test]
fn shots_within_the_scene_radius_share_a_scene_and_others_start_one() {
    let mut d = Director::default();
    d.add(shot(1.0, 5.0, 0.0, Vec3::ZERO, 1), None);
    d.add(shot(1.0, 5.0, 0.0, Vec3::new(SCENE_RADIUS, 0.0, 0.0), 2), None);
    d.add(shot(1.0, 5.0, 0.0, Vec3::new(SCENE_RADIUS + 1.0, 0.0, 0.0), 3), None);
    assert_eq!(d.scenes.len(), 2);
    assert_eq!(d.scenes[0].shots.len(), 2, "exactly the radius still joins (a squared comparison)");
}

#[test]
fn a_shot_joins_the_nearest_scene_and_a_scene_keeps_its_first_shots_place_and_line() {
    let mut d = Director::default();
    d.add(shot(1.0, 5.0, 0.0, Vec3::ZERO, 1), None);
    d.add(shot(1.0, 5.0, 0.0, Vec3::new(700.0, 0.0, 0.0), 2), Some(Vec3::X));
    assert_eq!(d.scenes.len(), 2);
    // In range of both scenes (400 and 300 away): the nearer.
    d.add(shot(1.0, 5.0, 0.0, Vec3::new(400.0, 0.0, 0.0), 3), Some(Vec3::Z));
    assert_eq!((d.scenes[0].shots.len(), d.scenes[1].shots.len()), (1, 2));
    assert_eq!((d.scenes[1].at, d.scenes[1].line), (Vec3::new(700.0, 0.0, 0.0), Vec3::X), "joining moves neither");
    assert_eq!(d.scenes[0].line, DEFAULT_LINE);
}

#[test]
fn a_switch_opens_with_the_master_shot_of_the_scene_with_the_best_live_priority() {
    let mut d = Director::default();
    d.add(shot(4.0, 9.0, 0.0, Vec3::ZERO, 1), None);
    d.add(shot(14.0, 9.0, 0.0, Vec3::new(5000.0, 0.0, 0.0), 5), None);
    d.add(shot(8.0, 9.0, 0.0, Vec3::new(5000.0, 0.0, 0.0), 3), None);
    d.add(shot(2.0, 9.0, 0.0, Vec3::new(5000.0, 0.0, 0.0), 5), None);
    let master = d.choose(0.0, MASTER, &everyone, None).unwrap();
    assert_eq!(master.shot.entities, vec![EntityId(3), EntityId(5)], "everything in the far scene, once, by id");
    assert_eq!(master.shot.kind, ShotKind::new(0.0, MASTER, ShotSize::Els, Movement::Frame, Movement::Frame));
    assert_eq!((master.angle, master.until), (Angle::Above, MASTER));
    let (eye, look) = master.view(0.0, &everyone);
    assert!(close(look, Vec3::X * 400.0), "the middle of both: {look:?}");
    assert!(close(eye, look + 600.0 * direction(DEFAULT_LINE, Angle::Above, Vec3::ZERO)), "{eye:?}");
    assert!(!d.due(MASTER - 0.01) && d.due(MASTER));
    // The master shot takes nothing out of the scene: its own shots follow, the best first.
    assert_eq!(next(&mut d, 1.0), vec![5]);
    assert_eq!(next(&mut d, 1.0), vec![3]);
    let mut long = Director::default();
    long.add(shot(4.0, 20.0, 0.0, Vec3::ZERO, 1), None);
    assert_eq!(long.choose(0.0, 10.0, &everyone, None).unwrap().until, 10.0, "a game may hold it longer");
}

#[test]
fn the_current_scene_stays_only_while_it_is_the_top_as_the_stay_test_reads() {
    let far = Vec3::new(5000.0, 0.0, 0.0);
    let mut d = Director::default();
    for (priority, e) in [(10.0, 1), (9.0, 2), (4.0, 3)] {
        d.add(shot(priority, 100.0, 0.0, Vec3::ZERO, e), None);
    }
    assert_eq!(next(&mut d, 0.0), vec![1, 2, 3], "the master shot");
    assert_eq!(next(&mut d, 0.0), vec![1]);
    // Another scene, weaker than the current one's next shot: the current scene is still the top and stays.
    d.add(shot(8.0, 100.0, 0.0, far, 4), None);
    assert_eq!(next(&mut d, 0.0), vec![2], "the current scene is the top");
    // Now the other scene is: it takes over whatever the ratio (twice the top's priority is never at most the
    // current's), and opens with its own master shot, though it holds one entity only.
    let master = d.choose(0.0, MASTER, &everyone, None).unwrap();
    assert_eq!((master.shot.entities, master.shot.kind.size), (vec![EntityId(4)], ShotSize::Els));
}

#[test]
fn a_shown_shot_leaves_its_scene_and_an_emptied_scene_is_dropped() {
    let mut d = Director::default();
    d.add(shot(8.0, 100.0, 0.0, Vec3::ZERO, 1), None);
    d.choose(0.0, MASTER, &everyone, None).unwrap();
    assert_eq!(d.scenes.len(), 1, "after the master shot it still has its own");
    assert_eq!(next(&mut d, 0.0), vec![1]);
    assert!(d.scenes.is_empty(), "the scene had one shot");
    assert!(next(&mut d, 0.0).is_empty(), "the shot is not shown again");
    // A new shot at the same place is a new scene, with a master shot of its own.
    d.add(shot(8.0, 100.0, 0.0, Vec3::ZERO, 1), None);
    assert_eq!(d.choose(0.0, MASTER, &everyone, None).unwrap().shot.kind.size, ShotSize::Els);
}

#[test]
fn the_next_choice_is_due_after_the_time_left_between_the_minimum_dwell_and_the_duration() {
    let s = shot(8.0, 5.0, 0.0, Vec3::ZERO, 1);
    assert_eq!(dwell(&s, 0.0), 5.0);
    assert_eq!(dwell(&s, 2.0), 3.0);
    assert_eq!(dwell(&s, 4.5), MIN_DWELL, "a short rest is held for the minimum");
    let short = shot(8.0, 0.5, 0.0, Vec3::ZERO, 1);
    assert_eq!(dwell(&short, 0.0), 0.5, "never more than the duration");
    let mut d = Director::default();
    d.add(s, None);
    d.choose(1.0, MASTER, &everyone, None);
    d.choose(2.0, MASTER, &everyone, None);
    assert!(!d.due(4.9) && d.due(5.0));
}

#[test]
fn with_no_live_shot_a_random_visible_craft_is_shown_for_the_fallback_duration() {
    let at = Vec3::new(700.0, 0.0, 0.0);
    let mut d = Director::default();
    let pick = d.choose(3.0, MASTER, &everyone, Some((EntityId(7), at))).unwrap();
    assert_eq!((&pick.shot, pick.angle, pick.line), (&Shot::new(FALLBACK, 3.0, vec![EntityId(7)], at), Angle::Above, FALLBACK_LINE));
    assert!(!d.due(3.0 + FALLBACK.duration - 0.01) && d.due(3.0 + FALLBACK.duration));
    // The camera stays where the craft was and turns after it.
    let moved = |_: EntityId| Some(Subject { seat: PlayerId(0), pos: Vec3::new(900.0, 0.0, 0.0), radius: 30.0 });
    let ((eye, _), (later, look)) = (pick.view(3.0, &everyone), pick.view(4.0, &moved));
    assert!(look == Vec3::new(900.0, 0.0, 0.0) && later.distance(at) < 100.0 && eye.distance(at) < 100.0, "{eye:?} {later:?}");
    assert!(Director::default().choose(0.0, MASTER, &everyone, None).is_none(), "nothing to show");
    // An expired shot is forgotten.
    let mut d = Director::default();
    d.add(shot(8.0, 2.0, 0.0, Vec3::ZERO, 1), None);
    assert_eq!(d.choose(5.0, MASTER, &everyone, Some((EntityId(9), at))).unwrap().shot.entities, vec![EntityId(9)]);
}

#[test]
fn the_framing_radius_follows_the_size_the_entity_and_the_minimum() {
    assert_eq!(framing_radius(Some(30.0), ShotSize::Cu), 2.0 * 30.0 * 1.5);
    assert_eq!(framing_radius(Some(30.0), ShotSize::Ecu), 60.0);
    assert_eq!(framing_radius(Some(5.0), ShotSize::Ms), MIN_RADIUS, "never nearer than the minimum");
    assert_eq!(framing_radius(Some(30.0), ShotSize::Els), 600.0);
    assert_eq!(framing_radius(None, ShotSize::Cu), 1.5 * MIN_RADIUS, "no entity: the size times the minimum");
    assert_eq!(framing_radius(None, ShotSize::Ecu), MIN_RADIUS);
    assert_eq!(framing_radius(None, ShotSize::Els), ShotSize::Els.scale() * MIN_RADIUS);
    assert!(framing_radius(None, ShotSize::Els) <= MAX_RADIUS, "within the clamp");
    assert!(ShotSize::Ecu.scale() < ShotSize::Mcu.scale() && ShotSize::Ls.scale() < ShotSize::Els.scale());
}

#[test]
fn the_angle_follows_the_seats_in_the_scene() {
    // Seat 0 has entities 1 to 3, seat 1 has 4 and 5, nobody has 6, and 7 is gone.
    let who = |id: EntityId| {
        let seat = match id.0 { 1..=3 => 0, 4 | 5 => 1, 6 => 253, _ => return None };
        Some(Subject { seat: PlayerId(seat), pos: Vec3::ZERO, radius: 1.0 })
    };
    let of = |shots: &[&[u32]]| {
        let shots: Vec<Shot> = shots.iter().map(|e| Shot::new(kind(1.0, 1.0), 0.0, e.iter().map(|&e| EntityId(e)).collect(), Vec3::ZERO)).collect();
        let scene = Scene { id: 0, at: Vec3::ZERO, line: DEFAULT_LINE, shots };
        scene.angle(&scene.shots[0], &who)
    };
    assert_eq!(of(&[&[1]]), Angle::Above, "nobody else there");
    assert_eq!(of(&[&[1, 4]]), Angle::Above, "one against one");
    assert_eq!(of(&[&[4, 1], &[2]]), Angle::Below, "the others are more: counted over the whole scene");
    assert_eq!(of(&[&[7, 4], &[5, 5, 1]]), Angle::Above, "the first that lives counts, and each entity once");
    assert_eq!(of(&[&[6, 1]]), Angle::Below, "the first one is nobody's");
    assert_eq!(of(&[&[7]]), Angle::Below, "none lives");
    let effect = Shot { effect: true, ..shot(1.0, 1.0, 0.0, Vec3::ZERO, 1) };
    let scene = Scene { id: 0, at: Vec3::ZERO, line: DEFAULT_LINE, shots: vec![effect] };
    assert_eq!(scene.angle(&scene.shots[0], &who), Angle::Level);
}

#[test]
fn the_camera_stands_to_the_side_of_the_line_of_action_and_behind_what_it_follows() {
    let line = line_of_action(Vec3::new(0.0, 7.0, -10.0), Vec3::ZERO).unwrap();
    assert!(close(line, Vec3::NEG_Z), "horizontal: the height is dropped");
    assert!(line_of_action(Vec3::ZERO, Vec3::new(0.0, 5.0, 0.005)).is_none(), "too close for a line");
    assert!(line_of_action(Vec3::ZERO, Vec3::new(0.0, 0.0, 0.02)).is_some());
    assert_eq!(direction(Vec3::X, Angle::Level, Vec3::X), Vec3::NEG_Z, "level: straight to the side");
    let (ahead, back) = (direction(Vec3::X, Angle::Above, Vec3::X), direction(Vec3::X, Angle::Above, Vec3::NEG_X));
    assert!(close(ahead, Vec3::new(-0.25, 0.5, -0.25)) && close(back, Vec3::new(0.25, 0.5, -0.25)), "{ahead:?} {back:?}");
    assert!(close(direction(Vec3::X, Angle::Below, Vec3::X), Vec3::new(-0.25, -0.5, -0.25)));
}

#[test]
fn each_movement_follows_its_entities_and_falls_back_to_the_shots_place() {
    let place = Vec3::new(0.0, 0.0, 77.0);
    let look = |movement: Movement, now: f32, who: Lookup| {
        let kind = ShotKind::new(1.0, 4.0, ShotSize::Cu, Movement::Fixed, movement);
        Shown { shot: Shot::new(kind, 0.0, vec![EntityId(1), EntityId(3)], place), angle: Angle::Level, line: Vec3::X, until: 4.0 }.view(now, who).1
    };
    // Entity 1 is at 100, entity 3 at 300.
    assert_eq!(look(Movement::Fixed, 0.0, &everyone), place);
    assert!(close(look(Movement::Frame, 0.0, &everyone), Vec3::X * 200.0));
    assert!(close(look(Movement::First, 0.0, &everyone), Vec3::X * 100.0));
    assert!(close(look(Movement::Second, 0.0, &everyone), Vec3::X * 300.0));
    for (now, x) in [(0.0, 100.0), (1.0, 150.0), (4.0, 300.0), (9.0, 300.0)] {
        assert!(close(look(Movement::Pan, now, &everyone), Vec3::X * x), "at {now}");
    }
    let one = |id: EntityId| everyone(id).filter(|_| id.0 == 3);
    for movement in [Movement::Frame, Movement::Pan, Movement::First, Movement::Second] {
        assert!(close(look(movement, 1.0, &one), Vec3::X * 300.0), "{movement:?}: the one that lives");
        assert_eq!(look(movement, 1.0, &nobody), place, "{movement:?}: none does");
    }
}

#[test]
fn an_explosion_is_framed_by_its_own_radius() {
    let blast = Shot { effect: true, radius: Some(40.0), ..Shot::new(explosion_shot(false), 0.0, Vec::new(), Vec3::ZERO) };
    let shown = Shown { shot: blast, angle: Angle::Level, line: Vec3::X, until: 1.0 };
    let (eye, look) = shown.view(0.0, &nobody);
    assert_eq!(look, Vec3::ZERO);
    assert!(close(eye, Vec3::NEG_Z * 2.0 * 40.0 * ShotSize::Ms.scale()), "{eye:?}");
    assert_eq!((explosion_shot(false).size, explosion_shot(true).size), (ShotSize::Ms, ShotSize::Ls));
}

#[test]
fn a_weapon_fire_shot_follows_its_ordnance_class() {
    use Movement::{First, Fixed, Frame, Second};
    let fire = |ordnance, gap, speed, life| fire_shot(ordnance, Aim::Entity, false, gap, speed, life);
    // A bullet: flight time clamped, plus its extra; close-up, from the shooter to the target.
    assert_eq!(fire(Ordnance::Bullet, 100.0, 50.0, None), ShotKind::new(FIRE_PRIORITY, 2.0 + BULLET_EXTRA, ShotSize::Cu, First, Second));
    assert_eq!(fire(Ordnance::Bullet, 1.0e6, 50.0, None).duration, BULLET_FLIGHT_MAX + BULLET_EXTRA);
    // A missile: its own clamp and extra; extreme close-up.
    assert_eq!(fire(Ordnance::Missile, 100.0, 50.0, None), ShotKind::new(FIRE_PRIORITY, 2.0 + MISSILE_EXTRA, ShotSize::Ecu, First, Second));
    assert_eq!(fire(Ordnance::Missile, 1.0e6, 50.0, None).duration, MISSILE_FLIGHT_MAX + MISSILE_EXTRA);
    // Overlapping spheres: no negative flight; a zero speed: none.
    assert_eq!(fire(Ordnance::Bullet, -20.0, 50.0, None).duration, BULLET_EXTRA);
    assert_eq!(fire(Ordnance::Missile, 100.0, 0.0, None).duration, MISSILE_EXTRA);
    // A beam lasts its own life and shows both ends from far away; a toggled one a fixed time.
    assert_eq!(fire(Ordnance::Beam, 100.0, 0.0, Some(1.25)), ShotKind::new(FIRE_PRIORITY, 1.25, ShotSize::Els, Frame, Frame));
    assert_eq!(fire(Ordnance::ToggledBeam, 100.0, 0.0, Some(1.25)), ShotKind::new(FIRE_PRIORITY, OTHER_DURATION, ShotSize::Els, Frame, Frame));
    assert_eq!(fire(Ordnance::Other, 100.0, 0.0, Some(1.25)), ShotKind::new(FIRE_PRIORITY, OTHER_DURATION, ShotSize::Ms, First, Second));
    assert_eq!(fire(Ordnance::MiningBeam, 100.0, 0.0, None).priority, 0.0);
    // The special flag, a point as the target, and no target.
    assert_eq!(fire_shot(Ordnance::Beam, Aim::Entity, true, 0.0, 0.0, None).priority, SPECIAL_PRIORITY);
    assert_eq!(fire_shot(Ordnance::Beam, Aim::Point, false, 0.0, 0.0, Some(1.25)), ShotKind::new(FIRE_PRIORITY, 1.25, ShotSize::Ms, Fixed, Fixed));
    assert_eq!(fire_shot(Ordnance::Bullet, Aim::Point, false, 100.0, 50.0, None).duration, 2.0 + BULLET_EXTRA);
    for ordnance in [Ordnance::Bullet, Ordnance::Missile, Ordnance::Beam, Ordnance::Other] {
        assert_eq!(fire_shot(ordnance, Aim::Nothing, true, 0.0, 50.0, Some(9.0)), FREE_FIRE);
    }
}
