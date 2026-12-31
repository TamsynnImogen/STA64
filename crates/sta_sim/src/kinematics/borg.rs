//! The Armada II engine's Borg flight control (`physics = "borg"` in a
//! physics file; read from the executable, static, unless marked). Profiles
//! that fly [`Model::Smooth`](super::Model::Smooth) dispatch a unit here when
//! its definition names the Borg control ([`sta_content::FlightControl`]).
//!
//! In our words:
//!
//! - *Steering by velocity.* The craft does not turn to go somewhere: it asks
//!   for a velocity straight at its chase point (height included) and its
//!   thrust follows in any direction, whatever its facing. Speed follows the
//!   asked velocity as a critically damped servo of stiffness
//!   `braccelControlStiffness` (`k`); `frontBackInertia` sets a thrust limit
//!   that only bites when the craft is pushed hard.
//! - *Facing is separate.* On each new destination the craft picks the one
//!   of its four sides (nose, either flank, tail) closest to the travel
//!   direction and turns so that side leads: never more than 45 degrees for
//!   a move. The spin follows a critically damped law on the facing error
//!   (`rotationStiffness`), rate-limited by `maxRotationSpeed` with a lag of
//!   `1 / rotationAcceleration`; these three come from the combat set (the
//!   `combatPhysicsFile` over the physics file) in every mode.
//! - *Righting.* The same law, with the same keys and its own rate limit per
//!   axis, turns the craft's pitch and bank back to level: the control always
//!   wants both at zero. STA64 works the error per axis on its yaw, pitch and
//!   bank angles; the engine takes it from the rotation between the attitude
//!   it has and the one it wants, which differs only while the craft is
//!   tilted and turning at once (INTERIM, STA64's own). Nothing in STA64
//!   tilts a Borg craft yet; the righting is ready for the colonize tilt.
//! - *Near the goal.* Within `tooCloseToTurn` of its final point the craft
//!   holds position on the chase point with the same stiffness and holds its
//!   facing while slower than `tooSlowToTurn`. With nothing to do it brakes
//!   to rest and keeps turning to the facing it last wanted.
//! - *Warp.* It may enter warp once its facing is within ten degrees of the
//!   facing it wants, at any speed, and travels along its velocity.
//! - *Control frame.* The accelerations are worked out once per control
//!   frame and held across it; the motion within it is exact for constant
//!   accelerations. The frame is 10 Hz, STA64's existing assumption for the
//!   Armada II engine (not measured); at our 30 Hz tick it is every third
//!   tick.
//!
//! Not modelled yet: the colonize tilt (a Borg colony ship turns its top or
//! bottom toward the planet and shoots or beams only once it does), facing the repair point on a guided repair (guided repairs
//! move the craft themselves), the leading side ([`leading_side`], which the
//! weapon arcs take) for the other facing queries, and the combat set's linear keys (STA64 has no Armada II
//! dogfight maneuvers, so the craft always flies its first set).

use serde::{Deserialize, Serialize};
use sta_content::BorgFlight;
use sta_core::{Fixed, TICK_HZ, Vec3};

use super::{Leg, atan2, dt, pi, rotate_by};
use crate::Unit;
use crate::combat::ordnance_motion::{difference, dot, length};

/// The engine's control rate, per second (STA64's assumption for the Armada II
/// engine, as in the smooth model's notes; not measured).
const CONTROL_HZ: u32 = 10;

/// Ticks in one control frame.
const FRAME_TICKS: u8 = (TICK_HZ / CONTROL_HZ) as u8;

/// A Borg craft may enter warp once its facing is within this of the facing it
/// wants, in degrees (read from the executable, static).
const WARP_FACING_DEGREES: i32 = 10;

/// The thrust's velocity feedback is held to at most this share of the frame
/// rate, a stability clamp (read from the executable, static).
fn stability() -> Fixed {
    Fixed::from_f64(0.9)
}

/// A Borg craft's flight state between ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct State {
    /// Velocity, units per second, independent of the facing.
    pub vel: Vec3,
    /// The facing wanted, a unit vector in the XZ plane.
    pub desired: (Fixed, Fixed),
    /// Quarter turns from the travel direction back to the facing wanted
    /// (0 to 3): which side leads, picked once per destination.
    pub side: u8,
    /// The destination `side` was picked for; a different one is a new
    /// destination.
    pub dest: Option<Vec3>,
    /// Linear acceleration held across the control frame.
    pub accel: Vec3,
    /// Spin acceleration held across the control frame, radians per second
    /// squared.
    pub alpha: Fixed,
    /// Ticks into the current control frame.
    pub frame: u8,
    /// Pitch, radians, nose up positive (as the smooth control's).
    pub pitch: Fixed,
    /// Bank, radians, positive lifts the right wing (as the smooth control's).
    pub roll: Fixed,
    /// Pitch rate, radians per second.
    pub pitch_rate: Fixed,
    /// Bank rate, radians per second.
    pub roll_rate: Fixed,
    /// Pitch acceleration held across the control frame, radians per second squared.
    pub pitch_alpha: Fixed,
    /// Bank acceleration held across the control frame, radians per second squared.
    pub roll_alpha: Fixed,
}

impl State {
    fn at_rest(u: &Unit) -> State {
        State {
            vel: Vec3 { x: u.heading.0 * u.speed, y: Fixed::ZERO, z: u.heading.1 * u.speed },
            desired: u.heading,
            side: 0,
            dest: None,
            accel: Vec3::ZERO,
            alpha: Fixed::ZERO,
            frame: 0,
            pitch: Fixed::ZERO,
            roll: Fixed::ZERO,
            pitch_rate: Fixed::ZERO,
            roll_rate: Fixed::ZERO,
            pitch_alpha: Fixed::ZERO,
            roll_alpha: Fixed::ZERO,
        }
    }

    pub(crate) fn valid(self) -> bool {
        let unit = |h: (Fixed, Fixed)| (h.0 * h.0 + h.1 * h.1 - Fixed::ONE).abs() < Fixed::from_f64(0.01);
        let max = Fixed::from_int(1 << 20);
        self.side < 4 && self.frame < FRAME_TICKS && unit(self.desired)
            && self.pitch.abs() <= pi() && self.roll.abs() <= pi()
            && [self.vel.x, self.vel.y, self.vel.z, self.accel.x, self.accel.y, self.accel.z, self.alpha,
                self.pitch_rate, self.roll_rate, self.pitch_alpha, self.roll_alpha]
                .into_iter().all(|v| v.abs() < max)
    }

    pub(crate) fn hash_into(self, h: &mut crate::world::Fnv) {
        h.str("borg-flight");
        for f in [self.vel.x, self.vel.y, self.vel.z, self.desired.0, self.desired.1, self.accel.x, self.accel.y, self.accel.z, self.alpha,
            self.pitch, self.roll, self.pitch_rate, self.roll_rate, self.pitch_alpha, self.roll_alpha]
        {
            h.fixed(f);
        }
        h.u64(u64::from(self.side) | u64::from(self.frame) << 8);
        match self.dest {
            Some(d) => {
                h.u64(1);
                for f in [d.x, d.y, d.z] {
                    h.fixed(f);
                }
            }
            None => h.u64(0),
        }
    }
}

/// The Borg keys of `u` when it flies the Borg control.
pub(crate) fn params(u: &Unit) -> Option<&BorgFlight> {
    (u.stats.control == sta_content::FlightControl::Borg).then_some(u.stats.borg.as_ref()).flatten()
}

/// The spin acceleration of the Borg law, shared by the Armada I and Armada II
/// engines (read from both executables, static): the spin rate chases
/// `clamp(w + (k e - 2 sqrt(k) w) / a, -max, max)` with lag `1 / a`, so an
/// unclamped turn is the critically damped `k e - 2 sqrt(k) w`. `err` is the
/// facing error, `w` the spin rate, `k` the stiffness, `a` the rotation
/// acceleration and `max` the rate limit. `None` when `a * max` is not
/// positive: the craft never turns.
pub(crate) fn spin_accel(err: Fixed, w: Fixed, stiffness: Fixed, accel: Fixed, max_rate: Fixed) -> Option<Fixed> {
    let k = stiffness.max(Fixed::ZERO);
    let scale = accel * max_rate;
    if scale <= Fixed::ZERO {
        return None;
    }
    let want = k * err - Fixed::from_int(2) * k.sqrt() * w;
    let share = super::clamp((want + accel * w) / scale, -Fixed::ONE, Fixed::ONE);
    Some(share * scale - accel * w)
}

fn scale(v: Vec3, s: Fixed) -> Vec3 {
    Vec3 { x: v.x * s, y: v.y * s, z: v.z * s }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

/// The signed angle that turns heading `from` onto heading `to`.
fn angle(from: (Fixed, Fixed), to: (Fixed, Fixed)) -> Fixed {
    atan2(from.0 * to.1 - from.1 * to.0, from.0 * to.0 + from.1 * to.1)
}

fn quarter() -> Fixed {
    pi() / Fixed::from_int(2)
}

/// The side that leads toward `travel` from heading `h`: quarter turns `k` with
/// the angle from the nose to the travel direction nearest `k` quarters
/// (half-way rounds up, counted from zero to a full turn).
fn nearest_side(h: (Fixed, Fixed), travel: (Fixed, Fixed)) -> u8 {
    let mut delta = angle(h, travel);
    if delta < Fixed::ZERO {
        delta = delta + Fixed::from_int(2) * pi();
    }
    let k = (delta / quarter() + Fixed::ONE / Fixed::from_int(2)).to_bits() >> 32;
    (k.rem_euclid(4)) as u8
}

/// `travel` turned back by `side` quarter turns: the facing that puts that side
/// in front.
fn facing_for(travel: (Fixed, Fixed), side: u8) -> (Fixed, Fixed) {
    let mut h = travel;
    for _ in 0..side {
        h = (h.1, -h.0);
    }
    h
}

/// The facing the engine answers for `u` when a rule asks which way it faces (a restricted fire arc): the side it leads
/// with, its heading turned by the quarter turns of [`State::side`]. Every other craft, and one that has not moved yet,
/// answers its heading.
pub(crate) fn leading_side(u: &Unit) -> (Fixed, Fixed) {
    let mut h = u.heading;
    for _ in 0..u.borg.map_or(0, |s| s.side) {
        // The turn [`facing_for`] takes back.
        h = (-h.1, h.0);
    }
    h
}

/// The state of `u` at rest with a destination along `travel`.
#[cfg(test)]
pub(crate) fn bound_for(u: &Unit, travel: (Fixed, Fixed)) -> State {
    State { side: nearest_side(u.heading, travel), ..State::at_rest(u) }
}

/// The horizontal unit vector of `v`, `None` when it has no horizontal part.
fn flat_unit(v: Vec3) -> Option<(Fixed, Fixed)> {
    let len = (v.x * v.x + v.z * v.z).sqrt();
    (len > Fixed::ZERO).then(|| (v.x / len, v.z / len))
}

/// Whether a Borg craft may enter warp toward `goal`: its facing within
/// [`WARP_FACING_DEGREES`] of the facing it wants for that travel direction
/// (the side it leads with on this destination, else the nearest). No speed
/// condition.
pub(crate) fn warp_facing_ok(u: &Unit, goal: Vec3) -> bool {
    let Some(travel) = flat_unit(difference(goal, u.pos)) else { return false };
    let side = match u.borg {
        Some(s) if s.dest.is_some() => s.side,
        _ => nearest_side(u.heading, travel),
    };
    let limit = pi() * Fixed::from_int(WARP_FACING_DEGREES) / Fixed::from_int(180);
    angle(u.heading, facing_for(travel, side)).abs() < limit
}

/// The direction a craft travels in the map plane: a Borg craft's velocity,
/// else its heading (also a Borg craft at rest).
pub(crate) fn travel_dir(u: &Unit) -> (Fixed, Fixed) {
    u.borg.and_then(|s| flat_unit(s.vel)).unwrap_or(u.heading)
}

/// After a step that moved a Borg craft by other rules (warp, a coast): its
/// velocity is its speed along `dir`, and the next tick starts a control frame.
pub(crate) fn carry(u: &mut Unit, dir: (Fixed, Fixed)) {
    if let Some(s) = &mut u.borg {
        s.vel = Vec3 { x: dir.0 * u.speed, y: Fixed::ZERO, z: dir.1 * u.speed };
        s.accel = Vec3::ZERO;
        s.alpha = Fixed::ZERO;
        s.pitch_alpha = Fixed::ZERO;
        s.roll_alpha = Fixed::ZERO;
        s.frame = 0;
    }
}

/// The pitch and bank of a Borg craft, radians, where it has any.
pub(crate) fn tilt(u: &Unit) -> Option<[Fixed; 2]> {
    u.borg.filter(|s| s.pitch != Fixed::ZERO || s.roll != Fixed::ZERO).map(|s| [s.pitch, s.roll])
}

/// One axis of the righting over a tick: angle and rate after `dt` under the held
/// acceleration, the angle kept within a half turn either way.
fn turn_axis(angle: Fixed, rate: Fixed, alpha: Fixed, dt: Fixed) -> (Fixed, Fixed) {
    let mut a = angle + rate * dt + alpha * dt * dt / Fixed::from_int(2);
    let two_pi = Fixed::from_int(2) * pi();
    if a > pi() {
        a = a - two_pi;
    } else if a <= -pi() {
        a = a + two_pi;
    }
    (a, rate + alpha * dt)
}

/// The facing wanted becomes the current one (a craft adrift).
pub(crate) fn hold_facing(u: &mut Unit) {
    let heading = u.heading;
    if let Some(s) = &mut u.borg {
        s.desired = heading;
    }
}

/// What the order asks of the craft this control frame.
enum Servo {
    /// Brake to rest; keep turning to the last facing wanted.
    Idle,
    /// Fly at the speed cap along this unit 3D direction.
    Far(Vec3),
    /// Hold position on this point.
    Hold(Vec3),
}

/// One tick of a Borg craft.
pub(crate) fn step(u: &mut Unit, b: &BorgFlight, leg: Leg) {
    let mut s = u.borg.unwrap_or_else(|| State::at_rest(u));
    // Another rule changed the speed (a warp exit, a hold): keep the direction.
    let len = length(s.vel);
    if len != u.speed {
        s.vel = match (len > Fixed::ZERO).then(|| scale(s.vel, Fixed::ONE / len)) {
            Some(dir) => scale(dir, u.speed),
            None => Vec3 { x: u.heading.0 * u.speed, y: Fixed::ZERO, z: u.heading.1 * u.speed },
        };
    }
    if s.frame == 0 {
        evaluate(u, &mut s, b, leg);
    }
    let dt = dt();
    let half = dt * dt / Fixed::from_int(2);
    u.pos = add(add(u.pos, scale(s.vel, dt)), scale(s.accel, half));
    s.vel = add(s.vel, scale(s.accel, dt));
    let turn = u.omega * dt + s.alpha * half;
    if turn != Fixed::ZERO {
        u.heading = rotate_by(u.heading, turn);
    }
    u.omega = u.omega + s.alpha * dt;
    (s.pitch, s.pitch_rate) = turn_axis(s.pitch, s.pitch_rate, s.pitch_alpha, dt);
    (s.roll, s.roll_rate) = turn_axis(s.roll, s.roll_rate, s.roll_alpha, dt);
    u.speed = length(s.vel);
    s.frame = (s.frame + 1) % FRAME_TICKS;
    u.borg = Some(s);
}

/// The control frame: the servo the order asks for, then the linear and spin
/// accelerations held until the next frame.
fn evaluate(u: &mut Unit, s: &mut State, b: &BorgFlight, leg: Leg) {
    let st = u.stats;
    let set = b.sets[0];
    let frame = Fixed::from_int(i32::from(FRAME_TICKS)) * dt();
    let servo = order(u, leg);
    match servo {
        Servo::Far(dir) => {
            if let Some(travel) = flat_unit(dir) {
                // INTERIM (STA64's own): a changed final point counts as a new destination; when
                // the original picks the side again is not established.
                let dest = leg.queued.last().copied().or(u.target);
                if s.dest != dest {
                    s.side = nearest_side(u.heading, travel);
                    s.dest = dest;
                }
                s.desired = facing_for(travel, s.side);
            }
        }
        Servo::Hold(_) if length(s.vel) < set.too_slow_to_turn => s.desired = u.heading,
        _ => {}
    }

    // Linear: a critically damped velocity servo (plus a position hold), under
    // a thrust limit set by `frontBackInertia`.
    let (k, inertia, combat) = (set.braccel_control_stiffness, set.front_back_inertia, st.combat_speed);
    let cap = st.max_speed.max(Fixed::ZERO);
    let (wanted, hold) = match servo {
        Servo::Far(dir) => (scale(dir, cap), None),
        Servo::Hold(p) => (Vec3::ZERO, Some(p)),
        Servo::Idle => (Vec3::ZERO, None),
    };
    let mut commanded = scale(difference(wanted, s.vel), Fixed::from_int(2) * k.sqrt());
    if let Some(p) = hold {
        commanded = add(commanded, scale(difference(p, u.pos), k));
    }
    // The thrust `(commanded + c v) / (K / tau)` is limited to `cap / K` (to 1 when closing on
    // a held point); worked in acceleration units, times `K / tau`, to keep fixed-point precision.
    s.accel = if combat > Fixed::ZERO && inertia > Fixed::ZERO {
        let thrust_gain = combat * combat / inertia;
        let feedback = (combat / inertia).min(stability() / frame);
        let mut raw = add(commanded, scale(s.vel, feedback));
        let mut limit = cap / combat;
        if hold.is_some() && dot(raw, s.vel) > Fixed::ZERO && limit > Fixed::ONE {
            limit = Fixed::ONE;
        }
        let (size, most) = (length(raw), limit * thrust_gain);
        if size > most {
            raw = scale(raw, most / size);
        }
        difference(raw, scale(s.vel, feedback))
    } else {
        // No inertia: the thrust limit never binds.
        commanded
    };

    // Spin, from the combat set's keys, on each axis: the facing wanted, and pitch and bank
    // level.
    let spin = |err: Fixed, w: Fixed| spin_accel(err, w, b.rotation_stiffness, b.rotation_acceleration, b.max_rotation_speed);
    let err = angle(u.heading, s.desired);
    match spin(err, u.omega) {
        Some(alpha) => s.alpha = alpha,
        None => {
            s.alpha = Fixed::ZERO;
            u.omega = Fixed::ZERO;
        }
    }
    match (spin(-s.pitch, s.pitch_rate), spin(-s.roll, s.roll_rate)) {
        (Some(pitch), Some(roll)) => (s.pitch_alpha, s.roll_alpha) = (pitch, roll),
        _ => {
            (s.pitch_alpha, s.roll_alpha) = (Fixed::ZERO, Fixed::ZERO);
            (s.pitch_rate, s.roll_rate) = (Fixed::ZERO, Fixed::ZERO);
        }
    }
}

/// The order-level rules shared with the smooth model (read from the
/// executable, static): the chase point runs `pathLeadDistance` ahead and
/// hands a waypoint over within `Model::waypoint_radius`; within `tooCloseToTurn` of the
/// final point and below half of `combatSpeed` the craft has arrived. A pursuit ([`Leg::pursue`])
/// flies at its target and never arrives (read from the executable, static).
fn order(u: &mut Unit, leg: Leg) -> Servo {
    let st = u.stats;
    let Some(target) = u.target else { return Servo::Idle };
    if leg.pursue {
        let way = difference(target, u.pos);
        let dist = length(way);
        return if dist == Fixed::ZERO { Servo::Hold(target) } else { Servo::Far(scale(way, Fixed::ONE / dist)) };
    }
    let lead = st.path_lead.max(super::arrive_distance()).max(leg.waypoint);
    let near = st.too_close_to_turn.max(super::arrive_distance());
    let final_point = leg.queued.last().copied().unwrap_or(target);
    let to = |p: Vec3| difference(p, u.pos);
    let (aim, last_leg) = match leg.queued.first() {
        Some(&next) if length(to(target)) < lead => {
            u.target = None;
            (next, leg.queued.len() == 1)
        }
        _ => (target, leg.queued.is_empty()),
    };
    let to_final = length(to(final_point));
    if last_leg && to_final < near && u.speed < st.combat_speed / Fixed::from_int(2) {
        u.target = None;
        return Servo::Idle;
    }
    let way = to(aim);
    let dist = length(way);
    if dist == Fixed::ZERO {
        return Servo::Hold(aim);
    }
    let dir = scale(way, Fixed::ONE / dist);
    if to_final <= st.too_close_to_turn {
        Servo::Hold(add(u.pos, scale(dir, dist.min(lead))))
    } else {
        Servo::Far(dir)
    }
}

#[cfg(test)]
#[path = "borg_tests.rs"]
mod tests;
