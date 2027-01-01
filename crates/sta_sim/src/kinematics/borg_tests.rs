//! The Armada II engine's Borg control. The craft is invented (round numbers chosen so the
//! servo's time constants come out even); no unit's or game's data.

use std::sync::Arc;

use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::kinematics::{Leg, Model, rotate_by, step};
use crate::movement::approach_tests;
use crate::world::{Entity, EntityKind};
use crate::{Sim, WorldSource};
use sta_content::{BorgLinear, ContentDb, FlightControl, MoveStats, Profile};
use sta_core::{ContentKey, EntityId, PlayerId};

fn f(x: f64) -> Fixed {
    Fixed::from_f64(x)
}

const IMPULSE: f64 = 70.0;
const COMBAT: f64 = 50.0;
/// `braccelControlStiffness`.
const STIFFNESS: f64 = 4.0;
/// `2 sqrt(k)`, per second.
const DAMPING: f64 = 4.0;

/// `x` to the power `n`, without platform maths.
fn pow(x: f64, n: u32) -> f64 {
    (0..n).fold(1.0, |acc, _| acc * x)
}
const NORTH: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn linear(inertia: f64) -> BorgLinear {
    BorgLinear { braccel_control_stiffness: f(STIFFNESS), front_back_inertia: f(inertia), too_slow_to_turn: f(4.0) }
}

fn keys() -> BorgFlight {
    BorgFlight {
        sets: [linear(5.0), linear(5.0)],
        max_rotation_speed: f(0.6),
        rotation_acceleration: f(2.5),
        rotation_stiffness: f(1.5),
    }
}

fn borg_stats(b: BorgFlight) -> MoveStats {
    MoveStats {
        combat_speed: f(COMBAT),
        too_close_to_turn: f(40.0),
        path_lead: f(120.0),
        control: FlightControl::Borg,
        borg: Some(b),
        ..MoveStats::from_f32(IMPULSE as f32, 1.0, 1.0, 1.0, 1.0)
    }
}

fn craft(b: BorgFlight) -> Unit {
    Entity::new(EntityKind::Craft, ContentKey::NONE, PlayerId(1), Vec3::ZERO, NORTH, borg_stats(b))
}

fn tick(u: &mut Unit) {
    step(Model::Smooth, u, Leg::default());
}

fn at_angle(degrees: f64, distance: f64) -> Vec3 {
    let h = rotate_by(NORTH, f(degrees.to_radians()));
    Vec3 { x: h.0 * f(distance), y: Fixed::ZERO, z: h.1 * f(distance) }
}

fn degrees(a: Fixed) -> f64 {
    (a.to_f32() as f64).to_degrees()
}

/// A goal square to the side: the craft leads with its flank, so it does not turn at all, and
/// its speed toward the goal follows the servo's first-order lag (`2 sqrt(k)` per second, in
/// steps of the 10 Hz frame).
#[test]
fn a_goal_to_the_side_is_flown_flank_first_without_turning() {
    let mut u = craft(keys());
    u.target = Some(at_angle(90.0, 5000.0));
    let frame_share = 1.0 - 0.1 * DAMPING;
    for t in 1..=30 {
        tick(&mut u);
        assert!(degrees(angle(NORTH, u.heading)).abs() < 0.01, "tick {t}: the nose stays");
        let s = u.borg.unwrap();
        let toward = at_angle(90.0, 1.0);
        let along = s.vel.x * toward.x + s.vel.z * toward.z;
        assert!((along - u.speed).abs() < f(0.01), "tick {t}: velocity along the goal");
        if t % 3 == 0 {
            // Frames done: the speed is `I (1 - share^frames)`.
            let want = IMPULSE * (1.0 - pow(frame_share, (t / 3) as u32));
            assert!((u.speed.to_f32() as f64 - want).abs() < 0.05, "tick {t}: {} vs {want}", u.speed.to_f32() as f64);
        }
    }
    assert!(u.speed > f(0.95 * IMPULSE), "95% of impulse within a second");
}

/// The facing wanted is the travel direction turned back by whole quarter turns to the side
/// nearest the nose: never more than 45 degrees away; half-way and beyond picks the next side.
#[test]
fn the_nearest_side_leads() {
    for (goal, want) in [(30.0, 30.0), (-30.0, -30.0), (45.1, -44.9), (-44.9, -44.9), (135.1, -44.9), (180.0, 0.0), (90.0, 0.0)] {
        let mut u = craft(keys());
        u.target = Some(at_angle(goal, 5000.0));
        tick(&mut u);
        let got = degrees(angle(NORTH, u.borg.unwrap().desired));
        assert!((got - want).abs() < 0.05, "goal at {goal}: facing {got}, want {want}");
    }
}

/// The spin law: unclamped, the critically damped `rS e - 2 sqrt(rS) w`; a large error
/// saturates the rate at `maxRotationSpeed` with lag `1 / rotationAcceleration`; no rate limit
/// or no rotation acceleration means the craft never turns.
#[test]
fn the_spin_follows_the_borg_law() {
    let (rs, ra, wmax) = (f(4.0), f(2.5), f(0.6));
    for (e, w) in [(0.1, 0.05), (-0.2, 0.0), (0.05, -0.1)] {
        let got = spin_accel(f(e), f(w), rs, ra, wmax).unwrap();
        assert!((got.to_f32() as f64 - (4.0 * e - 4.0 * w)).abs() < 1e-5, "e {e} w {w}: {}", got.to_f32() as f64);
    }
    // From rest with a constant large error: the rate climbs to the limit with lag 0.4 s.
    let mut w = Fixed::ZERO;
    let dt = f(0.1);
    for i in 1..=60 {
        w = w + spin_accel(f(3.0), w, rs, ra, wmax).unwrap() * dt;
        assert!(w <= wmax + f(1e-6), "frame {i}: {}", w.to_f32() as f64);
        if i == 5 {
            let want = 0.6 * (1.0 - pow(0.75, 5));
            assert!((w.to_f32() as f64 - want).abs() < 1e-3, "half a second: {} vs {want}", w.to_f32() as f64);
        }
    }
    assert!((w - wmax).abs() < f(1e-3), "saturated at the limit: {}", w.to_f32() as f64);
    assert_eq!(spin_accel(f(1.0), f(0.3), rs, ra, Fixed::ZERO), None);
    assert_eq!(spin_accel(f(1.0), f(0.3), rs, Fixed::ZERO, wmax), None);
    // A craft that cannot spin keeps its nose for a goal it would turn to.
    let mut still = keys();
    still.max_rotation_speed = Fixed::ZERO;
    let mut u = craft(still);
    u.target = Some(at_angle(30.0, 5000.0));
    for _ in 0..60 {
        tick(&mut u);
    }
    assert_eq!((u.heading, u.omega), (NORTH, Fixed::ZERO));
}

/// No target: the craft brakes along its velocity by the same lag, frame by frame, and never
/// backs up.
#[test]
fn with_nothing_to_do_it_brakes_by_the_same_lag() {
    let mut u = craft(keys());
    u.speed = f(IMPULSE);
    let frame_share = 1.0 - 0.1 * DAMPING;
    let mut last = u.pos.z;
    for t in 1..=60 {
        tick(&mut u);
        assert!(u.pos.z >= last, "tick {t}: no backing up");
        last = u.pos.z;
        if t % 3 == 0 {
            let want = IMPULSE * pow(frame_share, (t / 3) as u32);
            assert!((u.speed.to_f32() as f64 - want).abs() < 0.05, "tick {t}: {} vs {want}", u.speed.to_f32() as f64);
        }
    }
    assert_eq!(u.heading, NORTH);
}

/// Within `tooCloseToTurn` of its point, still faster than half of `combatSpeed`, the craft
/// holds onto the chase point: it closes at no more than `combatSpeed`, settles without
/// running past, and keeps its facing while slower than `tooSlowToTurn`.
#[test]
fn near_the_goal_it_holds_onto_the_point() {
    let mut u = craft(keys());
    u.speed = f(IMPULSE);
    u.target = Some(Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: f(35.0) });
    let mut most = Fixed::ZERO;
    for _ in 0..(5 * TICK_HZ) {
        tick(&mut u);
        if u.borg.unwrap().frame == 1 && u.target.is_some() {
            most = most.max(u.speed);
        }
    }
    assert!(u.target.is_none(), "arrived");
    assert!(u.pos.z < f(40.0) && u.pos.z > f(25.0), "settled near the point: {:?}", u.pos.z.to_f32() as f64);
    assert!(most <= f(IMPULSE), "closing speed {}", most.to_f32() as f64);

    // Slower than `tooSlowToTurn` (but not yet arrived): the facing goal is the nose.
    let mut slow = keys();
    slow.sets[0].too_slow_to_turn = f(40.0);
    let mut u = craft(slow);
    u.speed = f(30.0);
    u.borg = Some(State { desired: rotate_by(NORTH, f(1.0)), ..State::at_rest(&u) });
    u.target = Some(Vec3 { x: f(20.0), y: Fixed::ZERO, z: f(30.0) });
    tick(&mut u);
    assert_eq!(u.borg.unwrap().desired, NORTH);
}

/// Pushed hard (a large `frontBackInertia`), the thrust limit binds: from rest the craft
/// accelerates at `impulse / tau` and tops out at its impulse speed.
#[test]
fn the_thrust_limit_binds_with_a_large_inertia() {
    let mut b = keys();
    b.sets[0] = linear(20.0);
    let mut u = craft(b);
    u.target = Some(at_angle(0.0, 50_000.0));
    tick(&mut u);
    // tau = 20 / 50: `I / tau` is 175 per second squared, under the unclamped 280.
    let a = u.borg.unwrap().accel;
    assert!((a.z.to_f32() as f64 - IMPULSE * COMBAT / 20.0).abs() < 0.01, "{}", a.z.to_f32() as f64);
    for _ in 0..(20 * TICK_HZ) {
        tick(&mut u);
    }
    assert!((u.speed.to_f32() as f64 - IMPULSE).abs() < 0.5, "top speed {}", u.speed.to_f32() as f64);
}

/// The craft flies its first set's linear keys; the second (the combat file's) changes
/// nothing until STA64 has the Armada II dogfight maneuvers. The spin keys are the combat set's
/// by construction (`BorgFlight` holds them once).
#[test]
fn the_linear_keys_come_from_the_first_set() {
    let mut b = keys();
    b.sets[1] = linear(20.0);
    let mut u = craft(b);
    u.target = Some(at_angle(0.0, 50_000.0));
    tick(&mut u);
    let a = u.borg.unwrap().accel;
    assert!((a.z.to_f32() as f64 - DAMPING * IMPULSE).abs() < 0.01, "{}", a.z.to_f32() as f64);
}

// The craft in a game: stock Armada II's approach scene with a Borg ship added.

fn borg_db(profile: Profile, warp_speed: f64) -> Arc<ContentDb> {
    let base = approach_tests::db(profile, Some(1100));
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for d in base.units() {
        b = b.unit(d.clone());
    }
    let mut rotor = base.unit(base.key("st_seer").unwrap()).unwrap().clone();
    rotor.odf = "st_rotor".into();
    rotor.movement = MoveStats { warp_speed: f(warp_speed), ..borg_stats(keys()) };
    Arc::new(b.unit(rotor).build().unwrap().with_rules(base.rules().clone()))
}

fn game(profile: Profile, warp_speed: f64) -> (Sim, Arc<ContentDb>, EntityId) {
    let db = borg_db(profile, warp_speed);
    let mut sim = approach_tests::sim_with(Arc::clone(&db));
    let ship = sim.spawn_def(db.key("st_rotor").unwrap(), PlayerId(1), Vec3::ZERO, NORTH).unwrap();
    (sim, db, ship)
}

fn order(o: Order) -> Command {
    Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(o) }
}

/// The same orders give the same flight, and a snapshot taken in the middle of a turn and of a
/// control frame reloads to it.
#[test]
fn borg_flight_is_deterministic_across_a_snapshot() {
    let fly = || {
        let (mut sim, db, ship) = game(Profile::Sta2Classic, 0.0);
        sim.step(&[order(Order::Move { units: vec![ship], to: at_angle(40.0, 3000.0), queue: false, mode: None })]);
        for _ in 0..(TICK_HZ + 1) {
            WorldSource::step(&mut sim, &[]);
        }
        (sim, db, ship)
    };
    let (mut sim, db, ship) = fly();
    let (twin, _, _) = fly();
    assert_eq!(sim.digest(), twin.digest());
    let u = sim.unit(ship).unwrap();
    assert!(u.omega != Fixed::ZERO && u.borg.unwrap().frame != 0, "mid turn, mid frame");
    let mut back = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(back.digest(), sim.digest());
    for t in 0..(3 * TICK_HZ) {
        sim.step(&[]);
        back.step(&[]);
        assert_eq!(back.digest(), sim.digest(), "tick {t}");
    }
}

/// Every Armada II engine profile flies a Borg definition by the Borg control; a smooth one
/// is untouched by it.
#[test]
fn the_armada_ii_engine_profiles_dispatch_by_the_unit() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, db, ship) = game(profile, 0.0);
        let smooth = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), Vec3 { x: f(500.0), ..Vec3::ZERO }, NORTH).unwrap();
        sim.step(&[order(Order::Move { units: vec![ship], to: at_angle(90.0, 3000.0), queue: false, mode: None })]);
        sim.step(&[order(Order::Move { units: vec![smooth], to: Vec3 { x: f(3500.0), ..Vec3::ZERO }, queue: false, mode: None })]);
        for _ in 0..TICK_HZ {
            sim.step(&[]);
        }
        let (b, s) = (sim.unit(ship).unwrap(), sim.unit(smooth).unwrap());
        assert!(b.borg.is_some() && s.borg.is_none(), "{profile:?}");
        assert!(degrees(angle(NORTH, b.heading)).abs() < 0.01, "{profile:?}: flank first, no turn");
        assert!(b.pos.x.abs() > f(10.0) && b.pos.z.abs() < f(1.0), "{profile:?}: under way sideways");
    }
}

/// Warp: a Borg craft enters it only once its facing is within ten degrees of the facing it
/// wants, at any speed; one without a warp speed above impulse never does.
#[test]
fn the_borg_warp_gate_is_its_facing() {
    // Well off the facing it wants: it turns first, and enters within the gate.
    let (mut sim, _, ship) = game(Profile::Sta2Classic, 400.0);
    sim.step(&[order(Order::MoveWarp { units: vec![ship], to: at_angle(25.0, 9000.0), queue: false, mode: None })]);
    let mut entered = false;
    for t in 0..(10 * TICK_HZ) {
        let before = sim.unit(ship).unwrap().clone();
        sim.step(&[]);
        if !entered && sim.approach_warp.phase(ship).is_some() {
            let off = degrees(angle(before.heading, rotate_by(NORTH, f(25f64.to_radians())))).abs();
            assert!(off < 10.5, "tick {t}: entered {off} degrees off");
            entered = true;
        }
    }
    assert!(entered, "entered warp");
    // It travels at warp along its velocity and arrives.
    for _ in 0..(30 * TICK_HZ) {
        sim.step(&[]);
    }
    let u = sim.unit(ship).unwrap();
    let off = crate::combat::ordnance_motion::length(difference(at_angle(25.0, 9000.0), u.pos));
    // As a smooth craft does on the same order, it comes to rest a little short of the point.
    assert!(off < f(120.0) && u.speed < f(1.0), "at the goal: {} off at speed {}", off.to_f32(), u.speed.to_f32());

    // Inside the gate from the start: no speed condition, it enters while still slow.
    let (mut sim, _, ship) = game(Profile::Sta2Classic, 400.0);
    sim.step(&[order(Order::MoveWarp { units: vec![ship], to: at_angle(8.0, 9000.0), queue: false, mode: None })]);
    let mut speed = None;
    for _ in 0..(5 * TICK_HZ) {
        let before = sim.unit(ship).unwrap().speed;
        sim.step(&[]);
        if speed.is_none() && sim.approach_warp.phase(ship).is_some() {
            speed = Some(before);
        }
    }
    let speed = speed.expect("entered warp");
    assert!(speed < f(0.9 * IMPULSE), "no speed gate: entered at {}", speed.to_f32());

    // No warp speed above impulse: never.
    let (mut sim, _, ship) = game(Profile::Sta2Classic, 0.0);
    sim.step(&[order(Order::MoveWarp { units: vec![ship], to: at_angle(8.0, 9000.0), queue: false, mode: None })]);
    for _ in 0..(10 * TICK_HZ) {
        sim.step(&[]);
        assert!(sim.approach_warp.phase(ship).is_none());
    }
}


/// A snapshot from before the Borg rows (format 116) loads, the craft taking up its flight
/// from rest; a Borg row on a craft whose definition is not Borg is refused.
#[test]
fn borg_rows_are_checked_and_an_older_snapshot_loads_without_them() {
    use crate::snapshot::chain;
    let (mut sim, db, ship) = game(Profile::Sta2Classic, 0.0);
    let smooth = sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(1), Vec3 { x: f(500.0), ..Vec3::ZERO }, NORTH).unwrap();
    sim.step(&[order(Order::Move { units: vec![ship], to: at_angle(40.0, 3000.0), queue: false, mode: None })]);
    for _ in 0..TICK_HZ {
        sim.step(&[]);
    }
    let bytes = sim.snapshot();
    let old = chain::legacy(&bytes, chain::BORG_FLIGHT, 116);
    let back = Sim::from_snapshot(&old, Some(Arc::clone(&db))).unwrap();
    assert!(back.unit(ship).unwrap().borg.is_none());

    let mut segments = chain::split(&bytes);
    let state = sim.unit(ship).unwrap().borg.unwrap();
    segments[chain::BORG_FLIGHT] = postcard::to_allocvec(&vec![(ship, state), (smooth, state)]).unwrap();
    assert!(Sim::from_snapshot(&segments.concat(), Some(Arc::clone(&db))).is_err());
    segments[chain::BORG_FLIGHT] = postcard::to_allocvec(&vec![(ship, State { side: 4, ..state })]).unwrap();
    assert!(Sim::from_snapshot(&segments.concat(), Some(Arc::clone(&db))).is_err());
    segments[chain::BORG_FLIGHT] = postcard::to_allocvec(&vec![(ship, State { pitch: f(4.0), ..state })]).unwrap();
    assert!(Sim::from_snapshot(&segments.concat(), Some(db)).is_err());
}

/// Warp to a goal square to the side: the craft leads with its flank and travels toward the
/// goal while entering warp and at warp, not along the direction it started from.
#[test]
fn a_warp_to_the_side_arrives_at_the_goal() {
    let (mut sim, _, ship) = game(Profile::Sta2Classic, 400.0);
    let goal = at_angle(90.0, 6000.0);
    sim.step(&[order(Order::MoveWarp { units: vec![ship], to: goal, queue: false, mode: None })]);
    let mut warped = false;
    for _ in 0..(40 * TICK_HZ) {
        sim.step(&[]);
        warped |= sim.approach_warp.phase(ship).is_some();
    }
    let u = sim.unit(ship).unwrap();
    let off = crate::combat::ordnance_motion::length(difference(goal, u.pos));
    assert!(warped, "went to warp");
    assert!(off < f(120.0) && u.speed < f(1.0), "at the goal: {} off at speed {}", off.to_f32(), u.speed.to_f32());
}

/// Adrift (engines off), the craft stops wanting the facing it had: it keeps the one it has.
#[test]
fn adrift_the_facing_wanted_is_the_current_one() {
    let mut u = craft(keys());
    u.speed = f(IMPULSE);
    u.borg = Some(State { desired: rotate_by(NORTH, f(1.0)), ..State::at_rest(&u) });
    crate::kinematics::coast(&mut u);
    assert_eq!(u.borg.unwrap().desired, u.heading);
}

/// One control frame of the Borg law on one axis, in `f64`: the acceleration worked out at the
/// frame's start and held across it, the motion exact for constant acceleration.
fn reference_frame(angle: f64, rate: f64, b: &BorgFlight, frame: f64) -> (f64, f64) {
    let (rs, ra, wmax) = (b.rotation_stiffness.to_f32() as f64, b.rotation_acceleration.to_f32() as f64, b.max_rotation_speed.to_f32() as f64);
    let want = rs * -angle - 2.0 * (b.rotation_stiffness.sqrt().to_f32() as f64) * rate;
    let share = ((want + ra * rate) / (ra * wmax)).clamp(-1.0, 1.0);
    let alpha = share * ra * wmax - ra * rate;
    (angle + rate * frame + alpha * frame * frame / 2.0, rate + alpha * frame)
}

/// A Borg craft that is pitched or banked turns back to level on both axes by the spin law and
/// keys, frame by frame, without turning its facing, and shows its tilt while it lasts. Nothing
/// in STA64 tilts a Borg craft yet: the test sets the tilt.
#[test]
fn a_tilted_craft_rights_itself_by_the_spin_law() {
    let b = keys();
    let mut u = craft(b);
    u.borg = Some(State { pitch: f(0.3), roll: f(-0.5), ..State::at_rest(&u) });
    let (mut pitch, mut pitch_rate, mut roll, mut roll_rate) = (0.3, 0.0, -0.5, 0.0);
    for frame in 1..=100 {
        for _ in 0..FRAME_TICKS {
            tick(&mut u);
        }
        (pitch, pitch_rate) = reference_frame(pitch, pitch_rate, &b, 0.1);
        (roll, roll_rate) = reference_frame(roll, roll_rate, &b, 0.1);
        let s = u.borg.unwrap();
        assert!((s.pitch.to_f32() as f64 - pitch).abs() < 1e-4, "frame {frame}: pitch {} vs {pitch}", s.pitch.to_f32());
        assert!((s.roll.to_f32() as f64 - roll).abs() < 1e-4, "frame {frame}: bank {} vs {roll}", s.roll.to_f32());
        assert!(s.pitch_rate.abs() <= b.max_rotation_speed && s.roll_rate.abs() <= b.max_rotation_speed);
    }
    assert_eq!(u.heading, NORTH);
    let s = u.borg.unwrap();
    assert!(s.pitch.abs() < f(1e-3) && s.roll.abs() < f(1e-3), "level: {} {}", s.pitch.to_f32(), s.roll.to_f32());
    // On the way there the tilt is what the craft shows.
    let mut v = craft(b);
    v.borg = Some(State { pitch: f(0.3), ..State::at_rest(&v) });
    tick(&mut v);
    assert!(tilt(&v).is_some_and(|[p, r]| p > f(0.29) && r == Fixed::ZERO));
}

/// A large tilt is righted at no more than `maxRotationSpeed`, reached with the lag
/// `1 / rotationAcceleration`; a craft that cannot spin keeps its tilt. The cap holds only while
/// `rotationAcceleration` times the 0.1 s control frame is at most 1: above that the held
/// acceleration overshoots it within the frame, for the yaw too and in the original alike.
#[test]
fn a_large_tilt_is_righted_at_the_rate_limit() {
    let b = keys();
    let mut u = craft(b);
    u.borg = Some(State { roll: f(2.5), ..State::at_rest(&u) });
    let mut fastest = Fixed::ZERO;
    for _ in 0..(20 * TICK_HZ) {
        tick(&mut u);
        fastest = fastest.max(u.borg.unwrap().roll_rate.abs());
    }
    assert!(fastest <= b.max_rotation_speed && fastest > b.max_rotation_speed - f(0.01), "rate {}", fastest.to_f32());
    assert!(u.borg.unwrap().roll.abs() < f(0.01), "level: {}", u.borg.unwrap().roll.to_f32());

    let mut still = keys();
    still.max_rotation_speed = Fixed::ZERO;
    let mut v = craft(still);
    v.borg = Some(State { pitch: f(0.4), ..State::at_rest(&v) });
    for _ in 0..TICK_HZ {
        tick(&mut v);
    }
    assert_eq!(tilt(&v), Some([f(0.4), Fixed::ZERO]));
}
