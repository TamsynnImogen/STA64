//! The movement models on their own (SIM-15). The craft are invented: round
//! numbers of a heavy craft whose at-rest fractions are 0 and a light one
//! whose are 1, chosen to exercise the same code paths. They are no unit's or
//! game's data.

use super::*;
use crate::world::{Entity, EntityKind};
use sta_content::MoveStats;
use sta_core::{ContentKey, PlayerId};

fn v(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3 {
        x: Fixed::from_int(x),
        y: Fixed::from_int(y),
        z: Fixed::from_int(z),
    }
}

fn f(x: f64) -> Fixed {
    Fixed::from_f64(x)
}

/// Invented heavy craft: at-rest fractions 0 (no effect at or below impulse
/// speed), a high speed acceleration and a short turn-in distance.
fn heavy_craft() -> MoveStats {
    MoveStats {
        combat_speed: f(50.0),
        turn_alpha_at_rest: Fixed::ZERO,
        too_close_to_turn: f(60.0),
        path_lead: f(200.0),
        turn_control_angle: f(35.0),
        turn_control_squared: false,
        forward_control_distance: f(120.0),
        ..MoveStats::from_f32(90.0, 2.0, 0.9, 1.0, 0.0)
    }
}

/// Invented light craft: at-rest fractions 1, accelerates slowly, long path
/// lead.
fn light_craft() -> MoveStats {
    MoveStats {
        combat_speed: f(100.0),
        turn_alpha_at_rest: Fixed::ONE,
        too_close_to_turn: f(90.0),
        path_lead: f(350.0),
        turn_control_angle: f(25.0),
        turn_control_squared: false,
        forward_control_distance: f(80.0),
        ..MoveStats::from_f32(100.0, 0.25, 0.15, 0.25, 1.0)
    }
}

fn craft(stats: MoveStats, heading: (Fixed, Fixed)) -> Unit {
    Entity::new(
        EntityKind::Craft,
        ContentKey::NONE,
        PlayerId(1),
        v(0, 0, 0),
        heading,
        stats,
    )
}

const NORTH: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

/// Fly `u` along `legs` (the first is its target), handing over the next
/// leg as the course does. Returns the tick it stopped with nothing left,
/// and the lowest speed seen on the way once it first reached 90% of
/// cruise, until the last leg.
fn fly(u: &mut Unit, legs: &[Vec3], max: u32) -> (Option<u32>, Fixed) {
    let mut queue: Vec<Vec3> = legs[1..].to_vec();
    u.target = Some(legs[0]);
    let mut slowest = u.stats.max_speed;
    let mut moving = false;
    for t in 0..max {
        step(Model::Smooth, u, Leg { queued: &queue, ..Leg::default() });
        if u.target.is_none() && !queue.is_empty() {
            u.target = Some(queue.remove(0));
        }
        moving |= u.speed >= u.stats.max_speed * f(0.9);
        if moving && !queue.is_empty() {
            slowest = slowest.min(u.speed);
        }
        if u.target.is_none() && u.speed == Fixed::ZERO && queue.is_empty() {
            return (Some(t), slowest);
        }
    }
    (None, slowest)
}

#[test]
#[allow(clippy::disallowed_methods)] // platform trig as the reference only
fn atan2_matches_trig() {
    for i in -180..=180 {
        let a = (i as f64).to_radians();
        let got = atan2(f(a.sin() * 3.0), f(a.cos() * 3.0)).to_f32() as f64;
        let want = (a.sin()).atan2(a.cos());
        let d = (got - want).abs();
        let diff = d.min((d - std::f64::consts::TAU).abs());
        assert!(diff < 2e-5, "{i} deg: {got} vs {want}");
    }
}

#[test]
fn rotate_by_large_angles_stays_unit_and_right() {
    let h = rotate_by(NORTH, pi());
    assert!(
        (h.1 + Fixed::ONE).abs() < f(1e-6),
        "{:?}",
        (h.0.to_f32(), h.1.to_f32())
    );
    let l = h.0 * h.0 + h.1 * h.1;
    assert!((l - Fixed::ONE).abs() < f(1e-6));
}

/// The position controller lands on its goal at rest, without overshoot.
#[test]
fn position_controller_settles() {
    let (mut d, mut w) = (f(1.0), Fixed::ZERO);
    let mut worst = Fixed::ZERO;
    for _ in 0..300 {
        let (s, nw) = smooth::pc(d, w, f(2.088), f(8.7), dt());
        d = d - s;
        w = nw;
        worst = worst.min(d);
    }
    assert!(d.abs() < f(0.002), "{}", d.to_f32());
    assert!(w.abs() < f(0.01), "{}", w.to_f32());
    assert!(worst > f(-0.002), "overshoot {}", worst.to_f32());
}

/// Time to cruise follows from the authored speeds and acceleration.
/// Keep the independent smooth-model multiplier in this expectation.
#[test]
fn acceleration_scales_with_combat_speed() {
    for stats in [heavy_craft(), light_craft()] {
        let accel =
            1.3 * f64::from(stats.combat_speed.to_f32()) * f64::from(stats.forward_accel.to_f32());
        let cruise = f64::from(stats.max_speed.to_f32());
        let ticks = (cruise / accel * f64::from(sta_core::TICK_HZ)).ceil() as i32;
        let mut u = craft(stats, NORTH);
        u.target = Some(v(0, 0, 5000));
        let mut t: i32 = 0;
        while u.speed < stats.max_speed - f(0.01) {
            step(Model::Smooth, &mut u, Leg::default());
            t += 1;
            assert!(t < 1000);
        }
        assert!(
            (t - ticks).abs() <= 1,
            "{t} ticks to cruise, want about {ticks}"
        );
    }
}

/// The profiles that fly the smooth model.
const SMOOTH_PROFILES: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// At rest and at impulse speed the at-rest fractions change nothing, whatever their value:
/// the turn limit is `0.5 K turnOmega`, the turn acceleration `turnAlpha` times that (the
/// heavy craft: 22.5 rad/s and 22.5 rad/s^2; invented numbers). Every smooth profile.
#[test]
fn at_rest_fractions_change_nothing_at_or_below_impulse() {
    for profile in SMOOTH_PROFILES {
        let model = Model::of(profile);
        assert_eq!(model, Model::Smooth);
        for rest in [0.0, 0.2, 1.0] {
            let stats = MoveStats { turn_at_rest: f(rest), turn_alpha_at_rest: f(rest), ..heavy_craft() };
            for speed in [0.0, 45.0, 90.0] {
                let mut u = craft(stats, NORTH);
                u.speed = f(speed);
                let lim = smooth::limits(&u, None, None);
                assert_eq!(lim.omega, lim.omega_full, "{profile:?} f {rest} at {speed}");
                assert!((lim.omega.to_f32() - 22.5).abs() < 1e-3, "{profile:?}: {}", lim.omega.to_f32());
                assert_eq!(lim.alpha, stats.turn_alpha * lim.omega_full, "{profile:?} f {rest} at {speed}");
            }
            // From rest, a point to the side: the craft turns on the first tick.
            let mut u = craft(stats, NORTH);
            u.target = Some(v(2000, 0, 0));
            step(model, &mut u, Leg::default());
            assert_ne!(u.heading, NORTH, "{profile:?} f {rest}: did not turn from rest");
            assert_ne!(u.omega, Fixed::ZERO);
        }
    }
}

/// Above impulse speed the fractions raise the turn limits by `f + (1 - f) s`, `s` the speed
/// over the impulse speed: at twice impulse with `f` 0.2 that is 1.8 times the impulse limit;
/// with `f` 1 nothing changes. The warp step passes its speed in [`Leg::turn_speed`].
#[test]
fn at_rest_fractions_raise_turn_rates_above_impulse() {
    for profile in SMOOTH_PROFILES {
        assert_eq!(Model::of(profile), Model::Smooth);
        let stats = MoveStats { turn_at_rest: f(0.2), turn_alpha_at_rest: f(0.5), ..heavy_craft() };
        let mut u = craft(stats, NORTH);
        u.speed = f(180.0);
        let lim = smooth::limits(&u, None, None);
        assert!((lim.omega.to_f32() - 1.8 * 22.5).abs() < 1e-3, "{profile:?}: {}", lim.omega.to_f32());
        assert!((lim.alpha.to_f32() - 1.5 * 22.5).abs() < 1e-3, "{profile:?}: {}", lim.alpha.to_f32());
        u.speed = f(90.0);
        let warp = smooth::limits(&u, Some(f(180.0)), None);
        assert_eq!((warp.omega, warp.alpha), (lim.omega, lim.alpha));
        let one = MoveStats { turn_at_rest: Fixed::ONE, turn_alpha_at_rest: Fixed::ONE, ..stats };
        let lim = smooth::limits(&craft(one, NORTH), Some(f(180.0)), None);
        assert_eq!(lim.omega, lim.omega_full);
    }
}

/// A craft slowing under a temporary cap (the unit's `max_speed` lowered for the tick) measures
/// its speed against its own impulse speed, passed in [`Leg::impulse`]: it keeps the limits
/// it has at impulse speed instead of the raised ones of a craft above a lower impulse.
#[test]
fn turn_limits_measure_speed_against_the_units_own_impulse() {
    let stats = MoveStats { turn_at_rest: f(0.2), turn_alpha_at_rest: f(0.5), ..heavy_craft() };
    let own = stats.max_speed;
    let at_impulse = {
        let mut u = craft(stats, NORTH);
        u.speed = own;
        smooth::limits(&u, None, None)
    };
    let mut capped = craft(MoveStats { max_speed: own / Fixed::from_int(2), ..stats }, NORTH);
    capped.speed = own;
    let naive = smooth::limits(&capped, None, None);
    assert!(naive.omega > at_impulse.omega, "the cap alone raised nothing");
    let kept = smooth::limits(&capped, None, Some(own));
    assert_eq!((kept.omega, kept.alpha), (at_impulse.omega, at_impulse.alpha));
    // Through a step: the turn rate one tick later is the impulse one.
    let (mut a, mut b) = (capped.clone(), capped);
    for (u, impulse) in [(&mut a, None), (&mut b, Some(own))] {
        u.target = Some(v(2000, 0, 0));
        step(Model::Smooth, u, Leg { impulse, ..Leg::default() });
    }
    assert!(a.omega.abs() > b.omega.abs(), "{} vs {}", a.omega.to_f32(), b.omega.to_f32());
}

/// The warp step runs at impulse speed but passes the warp speed into the turn limits: a craft
/// at warp turns faster than the same craft at impulse.
#[test]
fn steer_at_passes_the_warp_speed_into_the_turn_limits() {
    let stats = MoveStats { turn_at_rest: f(0.2), turn_alpha_at_rest: f(0.5), ..heavy_craft() };
    let mut omegas = Vec::new();
    for v_now in [stats.max_speed, stats.max_speed * Fixed::from_int(2)] {
        let mut u = craft(stats, NORTH);
        u.speed = stats.max_speed;
        u.target = Some(v(2000, 0, 0));
        steer_at(Model::Smooth, &mut u, Leg::default(), v_now, Fixed::ZERO);
        omegas.push(u.omega);
    }
    assert!(omegas[1].abs() > omegas[0].abs(), "{:?}", omegas.iter().map(|o| o.to_f32()).collect::<Vec<_>>());
}

/// With the speed asked for zero and nothing ahead to cover (`d == 0`: the last point lies
/// behind the nose, close), the speed controller brakes at `backwardAccel` times the forward
/// acceleration under `brake_accel`, and at the forward acceleration elsewhere.
#[test]
fn zero_distance_brake_uses_the_brake_acceleration() {
    let drop = |stats: MoveStats| {
        let mut u = craft(stats, NORTH);
        u.speed = stats.max_speed;
        u.target = Some(v(0, 0, -40));
        step(Model::Smooth, &mut u, Leg::default());
        (stats.max_speed - u.speed).to_f32() * 30.0
    };
    let stock = drop(light_craft());
    let fo = drop(hooked(light_craft()));
    assert!((stock - 32.5).abs() < 1.0, "{stock}");
    assert!((fo - 260.0).abs() < 4.0, "{fo}");
}

/// Slowing to a speed above zero (the chase speed of a moving chase point, a leg with another
/// queued behind it) uses the forward acceleration also where `brake_accel` is on: only a zero
/// request takes the other one.
#[test]
fn slowing_to_a_nonzero_speed_keeps_the_forward_acceleration() {
    let drop = |stats: MoveStats| {
        let mut u = craft(MoveStats { max_speed: stats.max_speed / Fixed::from_int(2), ..stats }, NORTH);
        u.speed = stats.max_speed;
        u.target = Some(v(0, 0, 3000));
        let queued = [v(0, 0, 6000)];
        step(Model::Smooth, &mut u, Leg { queued: &queued, ..Leg::default() });
        (stats.max_speed - u.speed).to_f32() * 30.0
    };
    let stock = drop(light_craft());
    let fo = drop(hooked(light_craft()));
    assert!((stock - 32.5).abs() < 1.0, "{stock}");
    assert!((fo - stock).abs() < 1e-2, "{fo} vs {stock}");
}

/// Under `brake_accel` the whole approach to a point at rest (the last one) runs at the
/// zero-request acceleration, speeding up included: the light craft leaves rest toward a static
/// point 1000 ahead at `1.3 K forwardAccel backwardAccel` (260 u/s^2) instead of
/// `1.3 K forwardAccel` (32.5 u/s^2, stock Armada II, where the key has no effect). A moving
/// chase point (a leg with another queued behind it) keeps the forward acceleration.
#[test]
fn zero_request_approach_runs_at_the_brake_acceleration() {
    let first = |stats: MoveStats, queued: &[Vec3]| {
        let mut u = craft(stats, NORTH);
        u.target = Some(v(0, 0, 1000));
        step(Model::Smooth, &mut u, Leg { queued, ..Leg::default() });
        u.speed.to_f32() * 30.0
    };
    let stock = first(light_craft(), &[]);
    let fast = first(hooked(light_craft()), &[]);
    assert!((stock - 32.5).abs() < 0.1, "{stock}");
    assert!((fast - 260.0).abs() < 0.5, "{fast}");
    let moving = first(hooked(light_craft()), &[v(0, 0, 3000)]);
    assert!((moving - 32.5).abs() < 0.1, "{moving}");
}

/// Under `brake_accel` an explicit `backwardAccel = 0` is a value: a craft at rest asked for a
/// short move to a static point never gets going (the hooks' acceleration is zero there).
#[test]
fn zero_backward_accel_never_starts_a_static_move() {
    let mut u = craft(MoveStats { backward_accel: Some(Fixed::ZERO), brake_accel: true, ..light_craft() }, NORTH);
    u.target = Some(v(0, 0, 300));
    for _ in 0..90 {
        step(Model::Smooth, &mut u, Leg::default());
    }
    assert_eq!((u.speed, u.pos.z), (Fixed::ZERO, Fixed::ZERO));
    // Without the key the hooks' unit takes its forward acceleration.
    let mut u = craft(MoveStats { brake_accel: true, ..light_craft() }, NORTH);
    u.target = Some(v(0, 0, 300));
    step(Model::Smooth, &mut u, Leg::default());
    assert!((u.speed.to_f32() * 30.0 - 32.5).abs() < 0.1, "{}", u.speed.to_f32());
}

/// The speed asked for to keep pace with a moving chase point: stock Armada II takes the chase
/// velocity along the nose, the Fleet Operations hooks the length of the component-wise product
/// of nose and chase velocity. Invented directions.
#[test]
fn requested_speed_follows_the_hooks() {
    let cs = f(100.0);
    let (h, to) = ((f(0.6), f(0.8)), (f(0.8), f(0.6)));
    assert!((smooth::requested_speed(false, h, to, cs).to_f32() - 96.0).abs() < 0.01);
    assert!((smooth::requested_speed(true, h, to, cs).to_f32() - 67.88).abs() < 0.01);
    // Square to the nose: stock asks for nothing, the hooks still for a speed.
    let r = f(std::f64::consts::FRAC_1_SQRT_2);
    let (h, to) = ((r, r), (r, -r));
    assert_eq!(smooth::requested_speed(false, h, to, cs), Fixed::ZERO);
    assert!((smooth::requested_speed(true, h, to, cs).to_f32() - 70.71).abs() < 0.01);
    // Behind: stock floors at zero, the hooks never go negative.
    let back = (Fixed::ZERO, -Fixed::ONE);
    assert_eq!(smooth::requested_speed(false, NORTH, back, cs), Fixed::ZERO);
    assert_eq!(smooth::requested_speed(true, NORTH, back, cs), cs);
}

/// `forwardControlDistance` reshapes the remaining distance inside it to `d |d| / fcd`, a float
/// (a fractional distance shapes differently from the whole one); zero or less turns it off.
#[test]
fn forward_control_distance_shapes_the_approach() {
    let speed_after = |fcd: f64| {
        let stats = MoveStats { forward_control_distance: f(fcd), too_close_to_turn: f(5.0), ..heavy_craft() };
        let mut u = craft(stats, NORTH);
        u.target = Some(v(0, 0, 70));
        (0..60)
            .map(|_| {
                step(Model::Smooth, &mut u, Leg::default());
                u.speed
            })
            .collect::<Vec<_>>()
    };
    let off = speed_after(0.0);
    assert_eq!(speed_after(-5.0), off, "a negative distance is off");
    let on = speed_after(120.0);
    assert_ne!(on, off);
    assert_ne!(speed_after(120.5), on, "a float, not an integer");
}

/// The native model (Native, and Armada I until its own model has its parameters) keeps its
/// own reading of `turnOmegaFractionAtRest`: a craft with 0 does not turn at rest.
#[test]
fn native_model_keeps_its_at_rest_turn() {
    for profile in [Profile::Native, Profile::Sta1Classic] {
        let mut u = craft(heavy_craft(), NORTH);
        u.target = Some(v(2000, 0, 0));
        step(Model::of(profile), &mut u, Leg::default());
        assert_eq!(u.heading, NORTH, "{profile:?}");
    }
}

/// Invented braking factor for the `brake_accel` tests.
const BACKWARD: f64 = 8.0;

/// `stats` under the Fleet Operations hooks (`brake_accel`) with the invented braking factor.
fn hooked(stats: MoveStats) -> MoveStats {
    MoveStats { backward_accel: Some(f(BACKWARD)), brake_accel: true, ..stats }
}

/// Ticks and distance for `u` to come to rest from cruise with no target.
fn brake_to_rest(mut u: Unit) -> (u32, Fixed) {
    u.speed = u.stats.max_speed;
    let from = u.pos.z;
    for t in 0..3000 {
        step(Model::Smooth, &mut u, Leg::default());
        if u.speed == Fixed::ZERO {
            return (t + 1, u.pos.z - from);
        }
    }
    panic!("did not stop");
}

/// `brake_accel` (the Fleet Operations family; the loader keeps `backwardAccel` only there):
/// braking to a stop is `backwardAccel` times the forward acceleration, so the light craft
/// (32.5 u/s^2 forward) stops from cruise 100 in `100^2 / (2 * 260)`, about 19 units, against
/// about 154 for the same craft where the key is ignored (stock Armada II, Armada I, Native).
/// Speeding up toward a moving chase point is unchanged.
#[test]
fn backward_accel_brakes_to_a_stop() {
    let stock = craft(light_craft(), NORTH);
    let fo = craft(hooked(light_craft()), NORTH);
    let (stock_ticks, stock_d) = brake_to_rest(stock);
    let (fo_ticks, fo_d) = brake_to_rest(fo);
    assert!((stock_d.to_f32() - 153.8).abs() < 3.0, "stock {}", stock_d.to_f32());
    assert!((fo_d.to_f32() - 19.2).abs() < 3.0, "brake_accel {}", fo_d.to_f32());
    assert!(fo_ticks * 6 < stock_ticks, "{fo_ticks} vs {stock_ticks}");
    // Speeding up toward a moving chase point uses the forward acceleration either way.
    for stats in [light_craft(), hooked(light_craft())] {
        let mut u = craft(stats, NORTH);
        u.target = Some(v(0, 0, 5000));
        let queued = [v(0, 0, 9000)];
        step(Model::Smooth, &mut u, Leg { queued: &queued, ..Leg::default() });
        assert!((u.speed.to_f32() - 32.5 / 30.0).abs() < 1e-3, "{}", u.speed.to_f32());
    }
    // Turning to face a target brakes the same way.
    let plan = Plan { face: Some(v(2000, 0, 0)), ..Plan::default() };
    let mut u = craft(hooked(light_craft()), NORTH);
    u.speed = f(100.0);
    step_planned(Model::Smooth, &mut u, Leg::default(), plan);
    assert!((u.speed.to_f32() - (100.0 - 260.0 / 30.0)).abs() < 1e-2, "{}", u.speed.to_f32());
}

/// A craft whose at-rest fractions are 0 and that stops with turn left over brakes the turn
/// at its turn acceleration (the fractions do not take it away at rest), with no target and
/// with a target close enough to count as arrived.
#[test]
fn leftover_turn_settles_for_a_craft_with_zero_fractions() {
    let mut u = craft(heavy_craft(), NORTH);
    u.speed = f(40.0);
    u.omega = f(-5.0);
    for _ in 0..2000 {
        step(Model::Smooth, &mut u, Leg::default());
    }
    assert_eq!(u.speed, Fixed::ZERO);
    assert_eq!(u.omega, Fixed::ZERO, "still spinning");
    // Same with a target close enough to count as arrived.
    let mut w = craft(heavy_craft(), NORTH);
    w.omega = f(0.8);
    w.target = Some(v(1, 0, 1));
    for _ in 0..2000 {
        step(Model::Smooth, &mut w, Leg::default());
    }
    assert_eq!(w.omega, Fixed::ZERO, "still spinning with a target at hand");
}

/// Invented stats for the #1039 tests: `combatSpeed` 30, so a full-speed turn limit of
/// 0.5 * 30 * 0.08 = 1.2 rad/s and a turn acceleration of 0.9 of it per second (1.08 rad/s^2),
/// speed acceleration 1.3 * 30 * 2 = 78 u/s^2.
fn invented(turn_at_rest: f64, turn_alpha_at_rest: f64) -> MoveStats {
    MoveStats {
        combat_speed: f(30.0),
        turn_at_rest: f(turn_at_rest),
        turn_alpha_at_rest: f(turn_alpha_at_rest),
        ..MoveStats::from_f32(60.0, 2.0, 0.08, 0.9, 0.0)
    }
}

const ACCEL: f64 = 78.0;
/// Ticks to turn onto a bearing up to half a turn away and settle there (1.2 rad/s limit,
/// 1.08 rad/s^2): about 4 s, with slack.
const FACE_SETTLE: usize = 30 * 6;
const SPIN_ALPHA: f64 = 1.08;

/// Ticks to bring `speed` and then a turn rate of at most `omega` to zero: the time to rest,
/// then the turn's braking at the turn acceleration (the same at rest as at impulse), one
/// tick of slack each.
fn bound(speed: f64, omega: f64) -> usize {
    ((speed / ACCEL * 30.0).ceil() + 1.0 + (omega / SPIN_ALPHA * 30.0).ceil() + 1.0) as usize
}

/// Runs `tick` for `bound` ticks, then checks the turn rate is exactly zero, and stays zero.
fn settles_within(mut u: Unit, bound: usize, what: &str, mut tick: impl FnMut(&mut Unit)) {
    for _ in 0..bound {
        tick(&mut u);
    }
    assert_eq!(u.omega, Fixed::ZERO, "{what}: still turning at {} rad/s after {bound} ticks", u.omega.to_f32());
    for _ in 0..30 {
        tick(&mut u);
        assert_eq!(u.omega, Fixed::ZERO, "{what}: the turn started again");
    }
}

/// #1039, the facing step: a craft in range of its attack target brakes while turning to face
/// it (`Plan::face`); with at-rest fractions 0 a turn left over is braked at the turn
/// acceleration and the craft settles on the target's bearing.
#[test]
fn leftover_turn_settles_while_facing_an_attack_target() {
    for side in [-1.0, 1.0] {
        let plan = Plan { face: Some(v((2000.0 * side) as i32, 0, 0)), ..Plan::default() };
        for omega in [-1.0, 1.0] {
            // At-rest fractions 0, under way at half cruise.
            let mut u = craft(invented(0.0, 0.0), NORTH);
            u.speed = f(30.0);
            u.omega = f(omega);
            settles_within(u, bound(30.0, 1.2) + FACE_SETTLE, "fractions 0, moving", |u| step_planned(Model::Smooth, u, Leg::default(), plan));
        }
    }
}

/// The same with `turnOmegaFractionAtRest` 0.5 and `turnAlphaFractionAtRest` 0 at rest.
#[test]
fn leftover_turn_settles_while_facing_with_no_turn_acceleration_at_rest() {
    for side in [-1.0, 1.0] {
        let plan = Plan { face: Some(v((2000.0 * side) as i32, 0, 0)), ..Plan::default() };
        for omega in [-0.4, 0.4] {
            let mut u = craft(invented(0.5, 0.0), NORTH);
            u.omega = f(omega);
            settles_within(u, bound(0.0, 0.4) + FACE_SETTLE, "fractions 0.5 and 0, at rest", |u| step_planned(Model::Smooth, u, Leg::default(), plan));
        }
    }
}

/// #1039, the steering step of a held craft (a script's speed 0, or a nebula's floor: its top
/// speed is the held floor): it turns at its impulse limits and settles on a far target's
/// bearing instead of keeping a turn rate.
#[test]
fn a_held_craft_does_not_keep_a_turn_it_cannot_steer() {
    for side in [-1.0, 1.0] {
        for omega in [-0.5, 0.5] {
            let mut stats = invented(0.0, 0.0);
            stats.max_speed = crate::speed_override::HELD_SPEED;
            let mut u = craft(stats, NORTH);
            u.omega = f(omega);
            u.target = Some(v((5000.0 * side) as i32, 0, 0));
            settles_within(u, bound(0.0, 0.5) + FACE_SETTLE, "held craft with a far target", |u| step(Model::Smooth, u, Leg::default()));
        }
    }
}

/// No slowing to turn: facing away, a unit asks for full speed.
#[test]
fn no_slowing_to_turn() {
    let mut u = craft(light_craft(), NORTH);
    u.target = Some(v(0, 0, -3000));
    for _ in 0..90 {
        step(Model::Smooth, &mut u, Leg::default());
    }
    assert!(u.speed > f(80.0), "{}", u.speed.to_f32());
}

/// A point behind and inside `tooCloseToTurn`: no circling round, the unit
/// stays where it is and counts as arrived.
#[test]
fn too_close_to_turn_stays() {
    let mut u = craft(light_craft(), NORTH);
    let (t, _) = fly(&mut u, &[v(0, 0, -60)], 600);
    assert!(t.is_some());
    assert_eq!(u.heading, NORTH);
    assert!(u.pos.z.abs() < f(1.0), "{}", u.pos.z.to_f32());
}

/// Diameter of the turning circle at impulse speed.
fn turning_circle(stats: &MoveStats) -> f64 {
    let omega = 0.5 * f64::from(stats.combat_speed.to_f32()) * f64::from(stats.turn_omega.to_f32());
    2.0 * f64::from(stats.max_speed.to_f32()) / omega
}

/// Invented craft whose turning circle is only just smaller than `tooCloseToTurn`.
fn tight_craft() -> MoveStats {
    MoveStats {
        combat_speed: f(100.0),
        turn_alpha_at_rest: Fixed::ONE,
        too_close_to_turn: f(45.0),
        path_lead: f(250.0),
        turn_control_angle: f(30.0),
        turn_control_squared: false,
        forward_control_distance: f(80.0),
        ..MoveStats::from_f32(100.0, 0.5, 0.1, 0.5, 1.0)
    }
}

/// The same craft with a turning circle of several times `tooCloseToTurn` (no shipped file is
/// like that).
fn wide_craft() -> MoveStats {
    MoveStats { combat_speed: f(20.0), ..tight_craft() }
}

/// The point `distance` from the origin, `degrees` off NORTH.
fn around(degrees: i32, distance: f64) -> Vec3 {
    let dir = rotate_by(NORTH, f(f64::from(degrees)) * pi() / Fixed::from_int(180));
    Vec3 { x: dir.0 * f(distance), y: Fixed::ZERO, z: dir.1 * f(distance) }
}

fn plane_gap(u: &Unit, p: Vec3) -> Fixed {
    let (dx, dz) = (u.pos.x - p.x, u.pos.z - p.z);
    (dx * dx + dz * dz).sqrt()
}

/// A craft at rest reaches a goal at any side, from just beyond `tooCloseToTurn` to three
/// turning circles away, when its turning circle is no wider than `tooCloseToTurn`.
#[test]
fn a_craft_at_rest_reaches_a_goal_right_beside_it() {
    for stats in [heavy_craft(), light_craft(), tight_craft()] {
        let near = f64::from(stats.too_close_to_turn.to_f32());
        assert!(turning_circle(&stats) < near);
        let far = (3.0 * turning_circle(&stats)).max(2.0 * near);
        for degrees in (-180..180).step_by(15) {
            for share in 0..=8 {
                let distance = near + 1.0 + (far - near - 1.0) * f64::from(share) / 8.0;
                let goal = around(degrees, distance);
                let mut u = craft(stats, NORTH);
                let (t, _) = fly(&mut u, &[goal], 600);
                assert!(t.is_some(), "{degrees} degrees, {distance}: still under way");
                let gap = plane_gap(&u, goal);
                assert!(gap < stats.too_close_to_turn, "{degrees} degrees, {distance}: stopped {} away", gap.to_f32());
            }
        }
    }
}

/// A class with a turning circle wider than `tooCloseToTurn`: square to its side it stands before
/// a goal inside the circle and keeps the order, and reaches one beyond it (measured on Roots
/// with an invented class; the stuck-order watch ends the order in a match).
#[test]
fn a_wide_turning_craft_stands_only_inside_its_turning_circle() {
    let stats = wide_craft();
    let circle = turning_circle(&stats);
    assert!(circle > 2.0 * f64::from(stats.too_close_to_turn.to_f32()));
    for degrees in [-90, 90] {
        let mut u = craft(stats, NORTH);
        let (t, _) = fly(&mut u, &[around(degrees, circle * 0.8)], 1800);
        assert!(t.is_none() && u.target.is_some());
        assert!(plane_gap(&u, Vec3::ZERO) < f(1.0));
        let goal = around(degrees, circle * 1.2);
        let (t, _) = fly(&mut u, &[goal], 1800);
        assert!(t.is_some());
        assert!(plane_gap(&u, goal) < stats.too_close_to_turn);
    }
}

/// A route whose last point lies beside the craft is flown, whichever side its first point is on.
#[test]
fn a_route_back_to_the_start_is_flown() {
    for stats in [heavy_craft(), light_craft(), tight_craft()] {
        for degrees in (-180..180).step_by(45) {
            for end in [v(0, 0, 0), v(30, 0, 0), v(-20, 0, 10)] {
                let first = around(degrees, 800.0);
                let mut u = craft(stats, NORTH);
                u.target = Some(first);
                let mut queue = vec![end];
                let mut nearest = plane_gap(&u, first);
                for _ in 0..2700 {
                    step(Model::Smooth, &mut u, Leg { queued: &queue, ..Leg::default() });
                    if u.target.is_none() && !queue.is_empty() {
                        u.target = Some(queue.remove(0));
                    }
                    nearest = nearest.min(plane_gap(&u, first));
                }
                assert!(nearest < stats.path_lead, "{degrees} degrees: came no nearer than {}", nearest.to_f32());
                assert!(u.target.is_none() && queue.is_empty(), "{degrees} degrees: the route did not end");
                assert!(plane_gap(&u, end) < stats.too_close_to_turn);
            }
        }
    }
}

/// Arrival brakes to rest near the point, without snapping onto it.
#[test]
fn arrives_short_of_the_point_at_rest() {
    for stats in [heavy_craft(), light_craft()] {
        let mut u = craft(stats, NORTH);
        let (t, _) = fly(&mut u, &[v(0, 0, 1500)], 3000);
        assert!(t.is_some(), "did not stop");
        let gap = (Fixed::from_int(1500) - u.pos.z).abs();
        assert!(
            gap < stats.too_close_to_turn,
            "stopped {} from the point",
            gap.to_f32()
        );
        assert!(u.pos.x.abs() < f(0.01));
    }
}

/// Waypoints with legs behind them are flown through, not stopped at.
#[test]
fn waypoint_chain_flows_through() {
    for stats in [heavy_craft(), light_craft()] {
        let mut u = craft(stats, NORTH);
        let legs =[v(0, 0, 2000), v(2000, 0, 2000), v(2000, 0, 4000)];
        let (t, slowest) = fly(&mut u, &legs, 6000);
        assert!(t.is_some(), "did not finish");
        assert!(
            slowest > stats.max_speed / Fixed::from_int(2),
            "slowed to {}",
            slowest.to_f32()
        );
        let (dx, dz) = (u.pos.x - legs[2].x, u.pos.z - legs[2].z);
        assert!((dx * dx + dz * dz).sqrt() < stats.too_close_to_turn);
    }
}

/// A 180-degree turn settles on the new course without weaving across it.
#[test]
fn reversal_settles_without_weaving() {
    for stats in [heavy_craft(), light_craft()] {
        let mut u = craft(stats, NORTH);
        u.target = Some(v(0, 0, -6000));
        let mut crossings = 0;
        let mut last: Option<bool> = None;
        for _ in 0..30 * 40 {
            step(Model::Smooth, &mut u, Leg::default());
            let Some(t) = u.target else { break };
            let (dx, dz) = (t.x - u.pos.x, t.z - u.pos.z);
            let d = (dx * dx + dz * dz).sqrt();
            let side = (u.heading.0 * dz - u.heading.1 * dx) / d;
            let ahead = u.heading.0 * dx + u.heading.1 * dz > Fixed::ZERO;
            if !ahead || side.abs() < f(1e-3) {
                continue;
            }
            let s = side > Fixed::ZERO;
            if last.is_some_and(|l| l != s) {
                crossings += 1;
            }
            last = Some(s);
        }
        assert!(crossings <= 2, "weaved {crossings} times");
    }
}

/// Golden: every tick of a waypoint chain and a reversal under the smooth
/// model, hashed, so any change to its arithmetic shows on every platform
/// CI runs (the bench `move-*` scenarios pin the same in readable numbers).
#[test]
fn smooth_trajectory_golden() {
    let mut h = crate::world::Fnv::new();
    for stats in [heavy_craft(), light_craft()] {
        for legs in [
            &[v(0, 0, 2000), v(2000, 0, 2000), v(2000, 0, 4000)][..],
            &[v(0, 0, -3000)][..],
        ] {
            let mut u = craft(stats, NORTH);
            let mut queue: Vec<Vec3> = legs[1..].to_vec();
            u.target = Some(legs[0]);
            for _ in 0..1500 {
                step(Model::Smooth, &mut u, Leg { queued: &queue, ..Leg::default() });
                if u.target.is_none() && !queue.is_empty() {
                    u.target = Some(queue.remove(0));
                }
                for f in [
                    u.pos.x,
                    u.pos.y,
                    u.pos.z,
                    u.heading.0,
                    u.heading.1,
                    u.speed,
                    u.omega,
                ] {
                    h.fixed(f);
                }
            }
        }
    }
    assert_eq!(h.0, SMOOTH_GOLDEN, "{:#x}", h.0);
}
const SMOOTH_GOLDEN: u64 = 0x1a30_1599_35b3_3efa;

/// The native model is the one profiles without a measured model fly.
#[test]
fn models_by_profile() {
    assert_eq!(Model::of(Profile::Native), Model::Native);
    assert_eq!(Model::of(Profile::Sta1Classic), Model::Native);
    assert_eq!(Model::of(Profile::Sta2Classic), Model::Smooth);
    assert_eq!(Model::of(Profile::Fo4), Model::Smooth);
}
