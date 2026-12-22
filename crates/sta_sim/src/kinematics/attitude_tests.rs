//! The smooth control's pitch servo and bank (sweep M2 flight). The craft is invented (round
//! numbers); no unit's or game's data.

use std::sync::Arc;

use super::attitude::Attitude;
use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::movement::approach_tests;
use crate::world::{Entity, EntityKind};
use crate::{Sim, WorldSource};
use sta_content::{ContentDb, MoveStats, PitchServo, Profile, SmoothAttitude};
use sta_core::{ContentKey, EntityId, PlayerId};

fn f(x: f64) -> Fixed {
    Fixed::from_f64(x)
}

const NORTH: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const COMBAT: f64 = 40.0;

fn servo() -> PitchServo {
    PitchServo {
        omega: f(0.05),
        alpha: f(2.0),
        omega_at_rest: Fixed::ONE,
        alpha_at_rest: Fixed::ONE,
        default: Fixed::ZERO,
        default_speed: Fixed::ZERO,
    }
}

fn stats(attitude: Option<SmoothAttitude>) -> MoveStats {
    MoveStats {
        combat_speed: f(COMBAT),
        too_close_to_turn: f(40.0),
        path_lead: f(150.0),
        attitude,
        ..MoveStats::from_f32(80.0, 1.0, 0.1, 1.0, 1.0)
    }
}

fn craft(attitude: Option<SmoothAttitude>) -> Unit {
    Entity::new(EntityKind::Craft, ContentKey::NONE, PlayerId(1), Vec3::ZERO, NORTH, stats(attitude))
}

fn pitched(pitch: PitchServo, roll: f64) -> Option<SmoothAttitude> {
    Some(SmoothAttitude { pitch: Some(pitch), roll_coupling: f(roll) })
}

fn tick(u: &mut Unit) {
    step(Model::Smooth, u, Leg::default());
}

fn pitch(u: &Unit) -> f64 {
    u.attitude.map_or(0.0, |a| a.pitch.to_f32() as f64)
}

/// The nose turns up toward a goal above, no faster than `0.5 combatSpeed pitchOmega`, and the
/// craft climbs along it: nothing on the first tick (it moves along the nose it started with),
/// then the rise follows the pitch. Without a pitch servo the height moves by the straight line
/// at once.
#[test]
fn the_nose_turns_up_at_the_pitch_rate_and_the_craft_climbs_along_it() {
    let goal = Vec3 { x: Fixed::ZERO, y: f(300.0), z: f(3000.0) };
    let mut u = craft(pitched(servo(), 0.0));
    u.speed = f(80.0);
    u.target = Some(goal);
    let rate = 0.5 * COMBAT * 0.05;
    let dt = 1.0 / TICK_HZ as f64;
    tick(&mut u);
    assert_eq!(u.pos.y, Fixed::ZERO, "the first tick moves along the level nose");
    assert!(pitch(&u) > 0.0 && pitch(&u) <= rate * dt + 1e-4, "pitch {}", pitch(&u));
    let mut last = pitch(&u);
    for _ in 0..20 {
        let y = u.pos.y;
        let p0 = last;
        tick(&mut u);
        last = pitch(&u);
        assert!(last - p0 <= rate * dt + 1e-4, "rate limit: {p0} -> {last}");
        let rise = (u.pos.y - y).to_f32() as f64;
        let ds = 80.0 * dt;
        // sin p <= p for p >= 0.
        assert!(rise > 0.0 && rise <= ds * p0 + 1e-3, "rise {rise} at pitch {p0}");
    }
    // atan(0.1).
    let want = 0.099_668_652_5;
    assert!((last - want).abs() < 0.01, "settles on the elevation of the goal: {last} vs {want}");

    let mut level = craft(None);
    level.speed = f(80.0);
    level.target = Some(goal);
    tick(&mut level);
    assert!(level.pos.y > Fixed::ZERO, "no servo: the straight line climbs at once");
    assert!(level.attitude.is_none());
}

/// A pitched craft flies to a point above it and arrives at that height.
#[test]
fn a_pitched_craft_arrives_at_the_height_of_its_goal() {
    let goal = Vec3 { x: f(400.0), y: f(-150.0), z: f(2000.0) };
    let mut u = craft(pitched(PitchServo { omega: f(1.0), alpha: f(1.0), ..servo() }, 0.0));
    u.target = Some(goal);
    for _ in 0..(60 * TICK_HZ) {
        tick(&mut u);
        if u.target.is_none() && u.speed == Fixed::ZERO {
            break;
        }
    }
    assert!(u.target.is_none() && u.speed < f(0.5), "arrived");
    let off = (u.pos.y - goal.y).abs().to_f32();
    assert!(off < 5.0, "height off by {off}");
}

/// A steep approach: a point high above a short horizontal run. Arrival is decided in three
/// dimensions, so the craft pitches steeply and keeps flying until it is within
/// `tooCloseToTurn` of the point; then it stops where it is, keeping what height is left.
#[test]
fn a_steep_goal_is_reached_in_three_dimensions() {
    for dy in [300.0, -250.0] {
        let goal = Vec3 { x: f(10.0), y: f(dy), z: f(20.0) };
        let mut u = craft(pitched(PitchServo { omega: f(1.0), alpha: f(1.0), ..servo() }, 0.0));
        u.target = Some(goal);
        let mut steepest = 0.0f64;
        for _ in 0..(60 * TICK_HZ) {
            tick(&mut u);
            steepest = steepest.max(pitch(&u).abs());
            if u.target.is_none() {
                break;
            }
        }
        assert!(u.target.is_none(), "{dy}: arrived");
        assert!(steepest > 1.0, "{dy}: pitched steeply ({steepest})");
        let off = Vec3 { x: u.pos.x - goal.x, y: u.pos.y - goal.y, z: u.pos.z - goal.z };
        let dist = (off.x * off.x + off.y * off.y + off.z * off.z).sqrt();
        assert!(dist < f(40.0), "{dy}: within tooCloseToTurn in three dimensions ({})", dist.to_f32());
    }
}

/// Within `tooCloseToTurn` of its point in three dimensions and slow, the craft stops at once:
/// the height left is kept (no snap) and the pitch takes the idle rule.
#[test]
fn arrival_keeps_the_height_left() {
    let mut u = craft(pitched(servo(), 0.0));
    u.target = Some(Vec3 { x: Fixed::ZERO, y: f(20.0), z: f(10.0) });
    tick(&mut u);
    assert!(u.target.is_none(), "arrived");
    assert_eq!(u.pos.y, Fixed::ZERO);
    for _ in 0..TICK_HZ {
        tick(&mut u);
    }
    assert_eq!(u.pos.y, Fixed::ZERO, "no settling onto the point's height");
}

/// With nothing to steer to: `pitchDefaultSpeed > 0` returns the nose to `pitchDefault` at a
/// quarter of that share of the limits; zero or less runs the pitch rate down and keeps the pitch.
#[test]
fn an_idle_craft_returns_to_its_default_pitch_or_holds_it() {
    let start = Attitude { pitch: f(0.3), pitch_rate: Fixed::ZERO, roll: Fixed::ZERO };
    let back = PitchServo { omega: f(0.2), alpha: f(1.0), default: f(-10.0), default_speed: f(2.0), ..servo() };
    let mut u = craft(pitched(back, 0.0));
    u.attitude = Some(start);
    let rate = 0.5 * COMBAT * 0.2 * 2.0 / 4.0;
    let dt = 1.0 / TICK_HZ as f64;
    let mut last = pitch(&u);
    for _ in 0..(10 * TICK_HZ) {
        tick(&mut u);
        assert!(last - pitch(&u) <= rate * dt + 1e-4, "a quarter rate: {last} -> {}", pitch(&u));
        last = pitch(&u);
    }
    assert!((last - (-10f64).to_radians()).abs() < 0.001, "at the default pitch: {last}");

    let mut hold = craft(pitched(PitchServo { default: f(-10.0), default_speed: f(-1.0), ..back }, 0.0));
    hold.attitude = Some(Attitude { pitch_rate: f(0.1), ..start });
    for _ in 0..(5 * TICK_HZ) {
        tick(&mut hold);
    }
    let a = hold.attitude.unwrap();
    assert_eq!(a.pitch_rate, Fixed::ZERO);
    assert!(a.pitch > f(0.3) && a.pitch < f(0.31), "kept (after running the rate down): {}", a.pitch.to_f32());
}

/// The bank is `rollCoupling / 20` times the tick's yaw change per second, into the turn (the
/// sign of the turn rate, as Armada I's banked turn), fading to nothing at 45 degrees of pitch;
/// none flying straight.
#[test]
fn the_bank_follows_the_yaw_change_and_fades_with_the_pitch() {
    let mut u = craft(Some(SmoothAttitude { pitch: None, roll_coupling: f(3.0) }));
    u.speed = f(80.0);
    u.target = Some(Vec3 { x: f(-3000.0), y: Fixed::ZERO, z: f(300.0) });
    let before = u.heading;
    tick(&mut u);
    tick(&mut u);
    let mid = u.heading;
    tick(&mut u);
    let dyaw = atan2(mid.0 * u.heading.1 - mid.1 * u.heading.0, mid.0 * u.heading.0 + mid.1 * u.heading.1);
    assert!(u.omega != Fixed::ZERO && before != u.heading, "turning");
    let roll = u.attitude.unwrap().roll.to_f32() as f64;
    let want = dyaw.to_f32() as f64 * TICK_HZ as f64 * 3.0 / 20.0;
    assert!((roll - want).abs() < 1e-3 && roll * u.omega.to_f32() as f64 > 0.0, "roll {roll} vs {want}");
    assert_eq!(u.pos.y, Fixed::ZERO, "the bank moves nothing");

    // Half of 45 degrees of pitch halves it; beyond 45 degrees there is none.
    let bank_at = |p: f64| {
        let mut u = craft(Some(SmoothAttitude { pitch: None, roll_coupling: f(3.0) }));
        u.attitude = Some(Attitude { pitch: f(p), ..Attitude::default() });
        attitude::bank(&mut u, f(0.01));
        u.attitude.unwrap().roll.to_f32() as f64
    };
    let flat = bank_at(0.0);
    assert!((flat - 0.01 * TICK_HZ as f64 * 0.15).abs() < 1e-4, "{flat}");
    assert!((bank_at(std::f64::consts::FRAC_PI_8) - flat / 2.0).abs() < 1e-3);
    assert_eq!(bank_at(0.8), 0.0);

    // Straight on: level again, and the row goes.
    let mut straight = craft(Some(SmoothAttitude { pitch: None, roll_coupling: f(3.0) }));
    straight.attitude = Some(Attitude { roll: f(0.2), ..Attitude::default() });
    straight.speed = f(80.0);
    straight.target = Some(Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: f(3000.0) });
    tick(&mut straight);
    assert!(straight.attitude.is_none());
}

// In a game: the approach scene with a pitching, banking craft.

fn db(profile: Profile) -> Arc<ContentDb> {
    let base = approach_tests::db(profile, Some(1100));
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for d in base.units() {
        b = b.unit(d.clone());
    }
    let mut glider = base.unit(base.key("st_seer").unwrap()).unwrap().clone();
    glider.odf = "st_glider".into();
    glider.movement.attitude = pitched(PitchServo { omega: f(0.1), ..servo() }, 3.0);
    Arc::new(b.unit(glider).build().unwrap().with_rules(base.rules().clone()))
}

fn order(o: Order) -> Command {
    Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(o) }
}

fn game() -> (Sim, Arc<ContentDb>, EntityId) {
    let db = db(Profile::Sta2Classic);
    let mut sim = approach_tests::sim_with(Arc::clone(&db));
    let ship = sim.spawn_def(db.key("st_glider").unwrap(), PlayerId(1), Vec3::ZERO, NORTH).unwrap();
    sim.step(&[order(Order::Move { units: vec![ship], to: Vec3 { x: f(-2000.0), y: f(400.0), z: f(1500.0) }, queue: false, mode: None })]);
    // Until it is both pitched and banked: mid climb and mid turn.
    for _ in 0..(3 * TICK_HZ) {
        WorldSource::step(&mut sim, &[]);
        if sim.unit(ship).unwrap().attitude.is_some_and(|a| a.pitch > Fixed::ZERO && a.roll != Fixed::ZERO) {
            break;
        }
    }
    (sim, db, ship)
}

/// Pitch and bank reach the view, survive a snapshot taken mid-climb and mid-turn, and a
/// snapshot from before them loads the craft level; a row on a craft without the keys, or an
/// all-zero row, is refused.
#[test]
fn the_attitude_is_drawn_and_kept_across_a_snapshot() {
    use crate::snapshot::chain;
    let (mut sim, db, ship) = game();
    let a = sim.unit(ship).unwrap().attitude.expect("pitched and banked");
    assert!(a.pitch > Fixed::ZERO && a.roll != Fixed::ZERO, "{a:?}");
    assert_eq!(sim.view().appearance.attitude(ship), Some([a.pitch, a.roll]));

    let bytes = sim.snapshot();
    let mut back = Sim::from_snapshot(&bytes, Some(Arc::clone(&db))).unwrap();
    assert_eq!(back.digest(), sim.digest());
    for t in 0..(3 * TICK_HZ) {
        sim.step(&[]);
        back.step(&[]);
        assert_eq!(back.digest(), sim.digest(), "tick {t}");
    }

    let old = chain::legacy(&bytes, chain::ATTITUDES, 125);
    let level = Sim::from_snapshot(&old, Some(Arc::clone(&db))).unwrap();
    assert!(level.unit(ship).unwrap().attitude.is_none());

    let plain = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), Vec3 { x: f(900.0), ..Vec3::ZERO }, NORTH).unwrap();
    let bytes = sim.snapshot();
    let row = |rows: Vec<(EntityId, Attitude)>| chain::with(&bytes, chain::ATTITUDES, postcard::to_allocvec(&rows).unwrap());
    assert!(Sim::from_snapshot(&row(vec![(plain, a)]), Some(Arc::clone(&db))).is_err());
    assert!(Sim::from_snapshot(&row(vec![(ship, Attitude::default())]), Some(db)).is_err());
}

/// A craft facing a target in range turns its nose up or down toward the target's elevation:
/// the engines' facing step steers the whole direction, which sets the pitch goal as well as the
/// yaw goal (read from the executable, static). Before, the facing step ran the idle rule.
#[test]
fn facing_a_target_pitches_toward_it() {
    let dt = dt();
    for (height, up) in [(300, true), (-300, false)] {
        let mut u = craft(pitched(servo(), 0.0));
        let target = Vec3 { x: Fixed::ZERO, y: Fixed::from_int(height), z: Fixed::from_int(300) };
        for _ in 0..400 {
            face(Model::Smooth, &mut u, target, dt);
        }
        // 45 degrees toward the target, within the servo's settling.
        let want = std::f64::consts::FRAC_PI_4 * if up { 1.0 } else { -1.0 };
        assert!((pitch(&u) - want).abs() < 0.02, "height {height}: pitch {}", pitch(&u));
    }
    // A target on the craft's level: the nose stays level.
    let mut u = craft(pitched(servo(), 0.0));
    for _ in 0..100 {
        face(Model::Smooth, &mut u, Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: Fixed::from_int(300) }, dt);
    }
    assert!(pitch(&u).abs() < 1e-6, "pitch {}", pitch(&u));
}

/// On a warp leg a craft with a pitch servo moves along the pitched nose it starts each tick
/// with, its servo aiming at the goal: level on the first tick (no straight line to the goal's
/// height), then climbing as the nose comes up. Without a servo the straight line still climbs.
#[test]
fn a_warp_leg_climbs_along_the_pitched_nose() {
    let goal = Vec3 { x: Fixed::ZERO, y: f(200.0), z: f(4000.0) };
    let warp = f(400.0);
    let dt = 1.0 / TICK_HZ as f64;
    let mut u = craft(pitched(servo(), 0.0));
    u.speed = warp;
    u.target = Some(goal);
    steer_at(Model::Smooth, &mut u, Leg::default(), warp, Fixed::ZERO);
    assert_eq!(u.pos.y, Fixed::ZERO, "the first tick moves along the level nose");
    assert!(pitch(&u) > 0.0, "the servo aims at the goal at warp");
    for _ in 0..10 {
        let (y, p0) = (u.pos.y, pitch(&u));
        steer_at(Model::Smooth, &mut u, Leg::default(), warp, Fixed::ZERO);
        let rise = (u.pos.y - y).to_f32() as f64;
        let want = 400.0 * dt * attitude::cos_sin(f(p0)).1.to_f32() as f64;
        assert!((rise - want).abs() < 1e-2, "rise {rise} vs {want} at pitch {p0}");
    }

    let mut level = craft(None);
    level.speed = warp;
    level.target = Some(goal);
    steer_at(Model::Smooth, &mut level, Leg::default(), warp, Fixed::ZERO);
    assert!(level.pos.y > Fixed::ZERO, "no servo: the straight line climbs at once");
}

/// Inside the too-close band no direction servo runs: the pitch takes the idle rule (here it
/// holds), however far the point lies above.
#[test]
fn the_too_close_band_leaves_the_pitch_to_the_idle_rule() {
    let mut u = craft(pitched(servo(), 0.0));
    u.speed = f(30.0);
    u.target = Some(Vec3 { x: Fixed::ZERO, y: f(20.0), z: f(30.0) });
    tick(&mut u);
    assert!(u.target.is_some(), "still on its way (above the arrival speed)");
    assert_eq!(u.attitude.map(|a| (a.pitch, a.pitch_rate)).unwrap_or_default(), (Fixed::ZERO, Fixed::ZERO));
}

/// Model nodes hang off the hull's pitch, heading and bank: a node on the nose rises with the
/// pitch, one on the right wing with the bank; a level craft turns them by its heading alone.
#[test]
fn model_nodes_tilt_with_the_hull() {
    let mut u = craft(pitched(servo(), 1.0));
    u.heading = (Fixed::ONE, Fixed::ZERO);
    let nose = Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: f(10.0) };
    let wing = Vec3 { x: f(10.0), y: Fixed::ZERO, z: Fixed::ZERO };
    assert_eq!(attitude::body_offset(&u, nose), crate::group::rotate_offset(nose, u.heading));
    u.attitude = Some(Attitude { pitch: f(0.3), roll: f(-0.2), ..Attitude::default() });
    let up = attitude::body_offset(&u, nose);
    let (cos, sin) = attitude::cos_sin(f(0.3));
    assert_eq!((up.x, up.y), (cos * f(10.0), sin * f(10.0)), "up along the heading: {up:?}");
    u.attitude = Some(Attitude { roll: f(-0.2), ..Attitude::default() });
    let side = attitude::body_offset(&u, wing);
    assert_eq!(side.y, attitude::cos_sin(f(-0.2)).1 * f(10.0), "right wing down: {side:?}");
    let shot = crate::combat::fire_node::on_unit(&u, wing);
    assert_eq!(shot.y, side.y, "firing nodes take the tilt");
}

/// The speed asked for to keep pace with a climbing chase point counts the height terms: the
/// stock projection on the pitched nose, and the hooks' component-wise product with its height
/// term.
#[test]
fn the_asked_speed_counts_the_climb() {
    let (cos, sin) = attitude::cos_sin(f(0.5));
    let up = [Fixed::ZERO, sin, cos];
    let level = [Fixed::ZERO, Fixed::ZERO, Fixed::ONE];
    let cs = f(100.0);
    let near = |a: Fixed, b: f64| (a.to_f32() as f64 - b).abs() < 0.05;
    assert!(near(smooth::requested_speed_3d(false, up, up, cs), 100.0), "nose along the climb: full pace");
    assert!(near(smooth::requested_speed_3d(false, level, up, cs), 100.0 * cos.to_f32() as f64), "level nose: the projection");
    let (ss, cc) = (sin * sin, cos * cos);
    let product = (ss * ss + cc * cc).sqrt().to_f32() as f64 * 100.0;
    assert!(near(smooth::requested_speed_3d(true, up, up, cs), product), "hooks: with the height term");
    assert!(near(smooth::requested_speed_3d(true, level, up, cs), 100.0 * cos.to_f32() as f64), "hooks: level nose drops it");
}

/// A point close on the plane and in height, but out of reach in three dimensions and behind
/// the nose, is still steered to: the close test measures it in three dimensions as the arrival
/// does, so the craft turns, reaches it and arrives instead of stopping for good.
#[test]
fn a_point_behind_and_above_is_reached() {
    let goal = Vec3 { x: Fixed::ZERO, y: f(35.0), z: f(-30.0) };
    let mut u = craft(pitched(PitchServo { omega: f(1.0), alpha: f(1.0), ..servo() }, 0.0));
    // A tight turning circle, so the point never falls inside it on the way.
    u.stats.turn_omega = f(1.0);
    u.target = Some(goal);
    tick(&mut u);
    assert!(u.omega != Fixed::ZERO, "steers toward the point");
    for _ in 0..(60 * TICK_HZ) {
        tick(&mut u);
        if u.target.is_none() {
            break;
        }
    }
    assert!(u.target.is_none(), "arrived");
    let off = Vec3 { x: u.pos.x - goal.x, y: u.pos.y - goal.y, z: u.pos.z - goal.z };
    assert!((off.x * off.x + off.y * off.y + off.z * off.z).sqrt() < f(40.0), "within tooCloseToTurn");
}

/// The smooth step asks a pitched craft for the chase pace along the three-dimensional chase
/// direction: a steep chase point ahead of a level nose asks little, so the craft brakes, where
/// a craft without a pitch servo keeps its cruise speed.
#[test]
fn the_step_asks_a_pitched_craft_for_the_climbing_pace() {
    let aim = Vec3 { x: Fixed::ZERO, y: f(300.0), z: f(10.0) };
    let queued = [Vec3 { x: Fixed::ZERO, y: f(300.0), z: f(2000.0) }];
    let run = |attitude| {
        let mut u = craft(attitude);
        u.speed = f(80.0);
        u.target = Some(aim);
        step(Model::Smooth, &mut u, Leg { queued: &queued, ..Leg::default() });
        u.speed
    };
    let level = run(None);
    let pitched = run(pitched(servo(), 0.0));
    assert!(pitched < level, "pitched {} vs level {}", pitched.to_f32(), level.to_f32());
}

/// The forward push of a warp exit goes along the pitched nose.
#[test]
fn the_warp_exit_push_follows_the_pitched_nose() {
    use crate::movement::approach::Warp;
    let mut u = craft(pitched(servo(), 0.0));
    u.stats.warp_speed = f(400.0);
    u.speed = f(400.0);
    u.attitude = Some(Attitude { pitch: f(0.5), ..Attitude::default() });
    u.target = Some(Vec3 { x: Fixed::ZERO, y: f(2000.0), z: f(4000.0) });
    let mut warp = Warp::default();
    let before = u.pos;
    step_shaped(Model::Smooth, &mut u, Leg::default(), None, &mut warp, 0, f(200.0));
    let (dy, dz) = (u.pos.y - before.y, u.pos.z - before.z);
    assert!(dz > f(80.0) / Fixed::from_int(TICK_HZ as i32) * Fixed::from_int(2), "the push is there: {}", dz.to_f32());
    // The impulse tick and the push both go along the nose the tick starts with.
    let (cos, sin) = attitude::cos_sin(f(0.5));
    let ratio = (dy / dz - sin / cos).abs();
    assert!(ratio < f(0.001), "climbs along the nose: {}", (dy / dz).to_f32());
}

/// Direct boundary test for [`bound_vertical_aim`] (#2258): strictly outside the band aiming
/// further away zeroes `dy`; exact boundary (`y == ceiling` / `y == floor`), `dy == 0`, inside the
/// band, aiming back in, or `None` band keep `dy`.
#[test]
fn bound_vertical_aim_boundary_cases() {
    let band = Some((f(-20.0), f(60.0)));
    // Strictly above ceiling aiming up -> 0; aiming down or level -> unchanged.
    assert_eq!(bound_vertical_aim(f(61.0), f(10.0), band), Fixed::ZERO);
    assert_eq!(bound_vertical_aim(f(61.0), f(-10.0), band), f(-10.0));
    assert_eq!(bound_vertical_aim(f(61.0), Fixed::ZERO, band), Fixed::ZERO);
    // Exact ceiling aiming up -> unchanged (strict >).
    assert_eq!(bound_vertical_aim(f(60.0), f(10.0), band), f(10.0));
    // Strictly below floor aiming down -> 0; aiming up or level -> unchanged.
    assert_eq!(bound_vertical_aim(f(-21.0), f(-10.0), band), Fixed::ZERO);
    assert_eq!(bound_vertical_aim(f(-21.0), f(10.0), band), f(10.0));
    assert_eq!(bound_vertical_aim(f(-21.0), Fixed::ZERO, band), Fixed::ZERO);
    // Exact floor aiming down -> unchanged (strict <).
    assert_eq!(bound_vertical_aim(f(-20.0), f(-10.0), band), f(-10.0));
    // Inside band or absent band -> unchanged.
    assert_eq!(bound_vertical_aim(f(10.0), f(50.0), band), f(50.0));
    assert_eq!(bound_vertical_aim(f(100.0), f(50.0), None), f(50.0));
}

/// Armada II family (#2258; read from the Armada II executable, static; FO3/FO4/Roots derived):
/// a smooth-control craft above `SHIP_COMBAT_CEILING` aiming up, or below `SHIP_COMBAT_FLOOR`
/// aiming down, has its vertical aim zeroed so it flies level; inside the band (or outside aiming
/// back in) it pitches normally. `pursue` legs (missiles) stay unbounded, while warp legs apply
/// the bound.
#[test]
fn combat_height_bounds_level_the_pitch_aim_outside_the_band() {
    let band = Some((f(-20.0), f(60.0)));
    let run = |start_y: f64, goal_y: f64| -> (f64, f64) {
        let mut u = craft(pitched(servo(), 0.0));
        u.pos.y = f(start_y);
        u.target = Some(Vec3 { x: Fixed::ZERO, y: f(goal_y), z: f(2000.0) });
        for _ in 0..(2 * TICK_HZ) {
            step(Model::Smooth, &mut u, Leg { combat_band: band, ..Leg::default() });
        }
        (pitch(&u), u.pos.y.to_f32() as f64)
    };

    // Above ceiling (70 > 60) aiming higher (300): pitch aim is levelled, stays level.
    let (p_up, y_up) = run(70.0, 300.0);
    assert!(p_up.abs() < 1e-4 && (y_up - 70.0).abs() < 1e-3, "above ceiling aiming up: pitch={p_up}, y={y_up}");

    // Below floor (-30 < -20) aiming lower (-300): pitch aim is levelled, stays level.
    let (p_dn, y_dn) = run(-30.0, -300.0);
    assert!(p_dn.abs() < 1e-4 && (y_dn - -30.0).abs() < 1e-3, "below floor aiming down: pitch={p_dn}, y={y_dn}");

    // Inside the band (10 in [-20, 60]) aiming up (200) or down (-200): pitches normally.
    let (p_in_up, y_in_up) = run(10.0, 200.0);
    assert!(p_in_up > 0.01 && y_in_up > 10.5, "inside band aiming up: pitch={p_in_up}, y={y_in_up}");
    let (p_in_dn, y_in_dn) = run(10.0, -200.0);
    assert!(p_in_dn < -0.01 && y_in_dn < 9.5, "inside band aiming down: pitch={p_in_dn}, y={y_in_dn}");

    // Above ceiling (70 > 60) aiming DOWN into the band (-100): still pitches down.
    let (p_back_dn, y_back_dn) = run(70.0, -100.0);
    assert!(p_back_dn < -0.01 && y_back_dn < 69.5, "above ceiling aiming down: pitch={p_back_dn}, y={y_back_dn}");

    // Below floor (-30 < -20) aiming UP into the band (100): still pitches up.
    let (p_back_up, y_back_up) = run(-30.0, 100.0);
    assert!(p_back_up > 0.01 && y_back_up > -29.5, "below floor aiming up: pitch={p_back_up}, y={y_back_up}");

    // A `pursue` leg (missiles) ignores the combat height band even above ceiling aiming up.
    let mut missile = craft(pitched(servo(), 0.0));
    missile.pos.y = f(70.0);
    missile.target = Some(Vec3 { x: Fixed::ZERO, y: f(300.0), z: f(2000.0) });
    for _ in 0..(2 * TICK_HZ) {
        step_planned(
            Model::Smooth,
            &mut missile,
            Leg { combat_band: band, ..Leg::default() },
            Plan { pursue: true, ..Plan::default() },
        );
    }
    assert!(pitch(&missile) > 0.01 && missile.pos.y > f(70.5), "pursue stays unbounded: pitch={}, y={}", pitch(&missile), missile.pos.y.to_f32());

    // A warp leg above the ceiling aiming up levels its pitch aim too.
    let mut warper = craft(pitched(servo(), 0.0));
    warper.pos.y = f(70.0);
    warper.speed = f(400.0);
    warper.stats.warp_speed = f(400.0);
    warper.target = Some(Vec3 { x: Fixed::ZERO, y: f(300.0), z: f(4000.0) });
    for _ in 0..TICK_HZ {
        step_planned(
            Model::Smooth,
            &mut warper,
            Leg { combat_band: band, ..Leg::default() },
            Plan { warp: true, ..Plan::default() },
        );
    }
    assert!(pitch(&warper).abs() < 1e-4 && (warper.pos.y.to_f32() as f64 - 70.0).abs() < 1e-3, "warp above ceiling aiming up levels out");
}

/// Armada II family (#2258): move goals are clamped to `[SHIP_COMBAT_FLOOR, SHIP_COMBAT_CEILING]`,
/// so a smooth-control craft ordered above the ceiling or below the floor arrives at the clamped
/// height without circling or raising `OrderAbandoned`.
#[test]
fn move_goal_above_ceiling_clamps_and_arrives_without_abandon() {
    let header = "float SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\n";
    let (rules, _) = sta_content::Rules::from_header(header);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let base = db(profile);
        let content = Arc::new((*base).clone().with_rules(rules.clone()));
        for (goal_y, want_y) in [(300.0, 60.0), (-300.0, -20.0)] {
            let mut sim = approach_tests::sim_with(Arc::clone(&content));
            let ship = sim
                .spawn_def(content.key("st_glider").unwrap(), PlayerId(1), Vec3 { x: Fixed::ZERO, y: f(10.0), z: Fixed::ZERO }, NORTH)
                .unwrap();
            let mut abandoned = false;
            let out = sim.step(&[order(Order::Move {
                units: vec![ship],
                to: Vec3 { x: Fixed::ZERO, y: f(goal_y), z: f(400.0) },
                queue: false,
                mode: None,
            })]);
            abandoned |= out.events.iter().any(|e| matches!(e, crate::SimEvent::OrderAbandoned { .. }));
            assert_eq!(sim.unit(ship).unwrap().target.unwrap().y, f(want_y), "{profile:?}: goal y clamped to {want_y}");
            for _ in 0..(40 * TICK_HZ) {
                let step_out = WorldSource::step(&mut sim, &[]);
                abandoned |= step_out.events.iter().any(|e| matches!(e, crate::SimEvent::OrderAbandoned { .. }));
                if sim.unit(ship).unwrap().target.is_none() {
                    break;
                }
            }
            let u = sim.unit(ship).unwrap();
            assert!(!abandoned, "{profile:?} goal_y={goal_y}: must not abandon order");
            assert!(u.target.is_none(), "{profile:?} goal_y={goal_y}: arrived");
            assert!((u.pos.y.to_f32() as f64 - want_y).abs() < 35.0, "{profile:?}: arrived near clamped height {want_y}, got {}", u.pos.y.to_f32());
        }
    }
}

/// The match's map depth picks the band the goal is clamped to (#2258): the shallow and deep depths
/// read their own header pair, the normal one the plain pair; a depth the header gives no pair for
/// keeps the executable's own pair, which the plain header pair does not replace.
#[test]
fn the_map_depth_picks_the_band_move_goals_clamp_to() {
    use sta_content::MapDepth;
    let header = "float SKINNY_SHIP_COMBAT_FLOOR = -10.0;\nfloat SKINNY_SHIP_COMBAT_CEILING = 30.0;\n\
                  float SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\n\
                  float DEEP_SPACE_SHIP_COMBAT_FLOOR = -100.0;\nfloat DEEP_SPACE_SHIP_COMBAT_CEILING = 200.0;\n";
    let (rules, _) = sta_content::Rules::from_header(header);
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let content = Arc::new((*db(profile)).clone().with_rules(rules.clone()));
        for (depth, floor, ceiling) in [(MapDepth::Skinny, -10.0, 30.0), (MapDepth::Normal, -20.0, 60.0), (MapDepth::Deep, -100.0, 200.0)] {
            for (goal_y, want_y) in [(900.0, ceiling), (-900.0, floor)] {
                let mut sim = approach_tests::sim_with(Arc::clone(&content));
                sim.map_depth = depth;
                let ship = sim
                    .spawn_def(content.key("st_glider").unwrap(), PlayerId(1), Vec3 { x: Fixed::ZERO, y: f(10.0), z: Fixed::ZERO }, NORTH)
                    .unwrap();
                sim.step(&[order(Order::Move { units: vec![ship], to: Vec3 { x: Fixed::ZERO, y: f(goal_y), z: f(400.0) }, queue: false, mode: None })]);
                assert_eq!(sim.unit(ship).unwrap().target.unwrap().y, f(want_y), "{profile:?} {depth:?} goal {goal_y}");
            }
        }
    }
    // a header without the shallow and deep pairs: each keeps its own default, apart from the plain pair
    let (plain_only, _) = sta_content::Rules::from_header("float SHIP_COMBAT_FLOOR = -20.0;\nfloat SHIP_COMBAT_CEILING = 60.0;\n");
    let o = plain_only.overview;
    let (skinny, normal, deep) = (o.combat_height_band(MapDepth::Skinny), o.combat_height_band(MapDepth::Normal), o.combat_height_band(MapDepth::Deep));
    assert_eq!(normal, (f(-20.0), f(60.0)));
    assert!(deep.0 < skinny.0 && skinny.1 < deep.1 && skinny != normal, "the three bands differ: {skinny:?} {deep:?}");
}

/// Armada I and the native profile ignore the option, and the Sim keeps what the setup counted.
#[test]
fn the_map_depth_counts_for_the_armada_ii_family_only() {
    use sta_content::MapDepth;
    let options = crate::setup::GameOptions { map_depth: MapDepth::Deep, ..Default::default() };
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        assert_eq!(options.map_depth_counted(&db(profile)), MapDepth::Deep, "{profile:?}");
    }
    for profile in [Profile::Sta1Classic, Profile::Native] {
        assert_eq!(options.map_depth_counted(&db(profile)), MapDepth::Normal, "{profile:?}");
    }
}

/// A scripted campaign mission always takes the plain pair, whatever depth the options hold.
#[test]
fn a_scripted_mission_always_takes_the_plain_map_depth() {
    use sta_content::{Difficulty, MapDepth};
    for depth in MapDepth::ALL {
        let skirmish = crate::setup::GameOptions { map_depth: depth, ..Default::default() };
        let mission = crate::setup::GameOptions { campaign_difficulty: Some(Difficulty::Normal), ..skirmish.clone() };
        for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            assert_eq!(skirmish.map_depth_counted(&db(profile)), depth, "{profile:?} skirmish");
            assert_eq!(mission.map_depth_counted(&db(profile)), MapDepth::Normal, "{profile:?} mission with {depth:?}");
        }
    }
}

/// A depth other than the normal one shows in the digest (a mismatch between peers shows in the first
/// one); the normal depth hashes nothing, so every earlier digest stands.
#[test]
fn a_map_depth_other_than_normal_shows_in_the_digest() {
    use sta_content::MapDepth;
    let content = db(Profile::Sta2Classic);
    let sim_at = |depth| {
        let mut sim = approach_tests::sim_with(Arc::clone(&content));
        sim.map_depth = depth;
        sim
    };
    let default = approach_tests::sim_with(Arc::clone(&content));
    assert_eq!(sim_at(MapDepth::Normal).digest(), default.digest(), "the normal depth hashes nothing");
    let (skinny, normal, deep) = (sim_at(MapDepth::Skinny), sim_at(MapDepth::Normal), sim_at(MapDepth::Deep));
    assert_ne!(skinny.digest(), normal.digest());
    assert_ne!(deep.digest(), normal.digest());
    assert_ne!(skinny.digest(), deep.digest());
    assert!(skinny.section_digests().differing(&normal.section_digests()).contains(&"movement"));
}
