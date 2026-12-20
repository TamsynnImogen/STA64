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

/// A steep approach: a point high above a short horizontal run. The craft arrives on the plane at
/// once; it settles onto the point's height before it counts as arrived (interim rule).
#[test]
fn a_steep_goal_settles_on_its_height_before_arriving() {
    for dy in [300.0, -250.0] {
        let goal = Vec3 { x: f(10.0), y: f(dy), z: f(20.0) };
        let mut u = craft(pitched(PitchServo { omega: f(1.0), alpha: f(1.0), ..servo() }, 0.0));
        u.target = Some(goal);
        for _ in 0..(30 * TICK_HZ) {
            tick(&mut u);
            if u.target.is_none() {
                break;
            }
        }
        assert!(u.target.is_none(), "{dy}: arrived");
        assert_eq!(u.pos.y, goal.y, "{dy}: on the height");
    }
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
