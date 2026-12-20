//! The smooth control's pitch and bank (sweep M2, flight keys): read from the stock Armada II
//! executable, static; the Fleet Operations engines and Roots run the same routine (derived).
//!
//! - *Pitch.* While the craft steers toward a point, the pitch servo turns the nose up or down
//!   toward it with the same time-optimal controller as the yaw: rate limit
//!   `0.5 combatSpeed pitchOmega`, acceleration `pitchAlpha` times that, both scaled above
//!   impulse speed by the pitch at-rest fractions as the turn limits are by theirs. The craft
//!   moves along its pitched nose, so the pitch is what changes its height. With no point to
//!   steer to, a craft with `pitchDefaultSpeed > 0` returns to `pitchDefault` (degrees, nose up
//!   positive) at `pitchDefaultSpeed / 4` of both limits; otherwise its pitch rate runs down to
//!   zero and the pitch it has is kept. Inside the too-close-to-turn band no direction servo
//!   runs, so the idle rule applies there too. The servo runs in every phase of a warp, and
//!   the craft moves along its pitched nose there as at impulse speed. A pitched craft arrives
//!   once it is within `tooCloseToTurn` of its point in three dimensions and stops where it is,
//!   keeping the height left.
//! - *Bank.* Set each tick, not integrated: `rollCoupling / 20` times the tick's yaw change per
//!   second, fading linearly to nothing at 45 degrees of pitch (none beyond). A positive
//!   `rollCoupling` banks into the turn. The bank changes no position.
//!
//! - *Hull transform.* The craft's transform is its pitch, yaw and bank, so a model node
//!   (a weapon's firing node, a hit location's aim node, a torpedo origin) tilts with the hull
//!   ([`body_offset`]).
//!
//! A craft whose physics file has no `pitchOmega` has no pitch servo: its height moves by
//! STA64's straight line (`climb_line`, interim), and it only banks.

use serde::{Deserialize, Serialize};
use sta_core::Fixed;

use sta_core::Vec3;

use crate::Unit;
use crate::world::Fnv;

use super::{dt, pi, rotate_by};

/// A craft's pitch and bank under the smooth control; absent while all three are zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Attitude {
    /// Radians, nose up positive.
    pub pitch: Fixed,
    /// Radians per second.
    pub pitch_rate: Fixed,
    /// Radians, positive lifts the right wing (as Armada I's bank).
    pub roll: Fixed,
}

impl Attitude {
    pub(crate) fn valid(self) -> bool {
        let bounded = |v: Fixed, max: i32| v.abs() <= Fixed::from_int(max);
        bounded(self.pitch, 4) && bounded(self.pitch_rate, 4096) && bounded(self.roll, 4096)
    }

    pub(crate) fn hash_into(self, h: &mut Fnv) {
        h.str("smooth-attitude");
        for v in [self.pitch, self.pitch_rate, self.roll] {
            h.fixed(v);
        }
    }
}

/// The attitude keys of `u`, where it flies the smooth control.
pub(crate) fn params(u: &Unit) -> Option<&sta_content::SmoothAttitude> {
    (u.stats.control != sta_content::FlightControl::Borg).then_some(u.stats.attitude.as_ref()).flatten()
}

/// Whether `u` has a pitch servo (its height follows its pitch).
pub(crate) fn pitches(u: &Unit) -> bool {
    params(u).is_some_and(|a| a.pitch.is_some())
}

/// `(cos, sin)` of `angle`, from the fixed-point rotation helper (no platform maths).
pub(crate) fn cos_sin(angle: Fixed) -> (Fixed, Fixed) {
    rotate_by((Fixed::ONE, Fixed::ZERO), angle)
}

/// `local` (model axes: x right, y up, z nose) in world axes on `u`: turned by its heading and,
/// for a smooth-control craft that is not level, tilted by its pitch and bank first, as the
/// original's transform hangs its nodes off pitch, yaw and roll (read from the executable,
/// static). Armada I Director's Cut craft keep their own transform
/// ([`super::a1::flight::model_offset`]).
pub(crate) fn body_offset(u: &Unit, local: Vec3) -> Vec3 {
    match u.attitude {
        Some(a) => super::a1::flight::transform(super::a1::flight::axes(u.heading, a.pitch, a.roll), local),
        None => crate::group::rotate_offset(local, u.heading),
    }
}

fn store(u: &mut Unit, a: Attitude) {
    u.attitude = (a != Attitude::default()).then_some(a);
}

/// One tick of the pitch servo of `u`: toward `goal` (radians, nose up) while the craft steers
/// to a point, else the idle rule. `omega` and `alpha` are the tick's pitch limits.
pub(crate) fn servo(u: &mut Unit, goal: Option<Fixed>, omega: Fixed, alpha: Fixed) {
    let Some(p) = params(u).and_then(|a| a.pitch) else { return };
    let dt = dt();
    let mut a = u.attitude.unwrap_or_default();
    let (dp, rate) = match goal {
        Some(goal) => super::smooth::pc(goal - a.pitch, a.pitch_rate, alpha, omega, dt),
        None if p.default_speed > Fixed::ZERO => {
            let share = p.default_speed / Fixed::from_int(4);
            let rest = p.default * pi() / Fixed::from_int(180);
            super::smooth::pc(rest - a.pitch, a.pitch_rate, alpha * share, omega * share, dt)
        }
        None => super::smooth::vc(a.pitch_rate, Fixed::ZERO, alpha, dt),
    };
    let two_pi = pi() * Fixed::from_int(2);
    let mut pitch = a.pitch + dp;
    if pitch > pi() {
        pitch = pitch - two_pi;
    } else if pitch <= -pi() {
        pitch = pitch + two_pi;
    }
    (a.pitch, a.pitch_rate) = (pitch, rate);
    store(u, a);
}

/// The bank of `u` from its yaw change `dyaw` (radians) over this tick.
pub(crate) fn bank(u: &mut Unit, dyaw: Fixed) {
    let Some(coupling) = params(u).map(|a| a.roll_coupling) else { return };
    let mut a = u.attitude.unwrap_or_default();
    let quarter = pi() / Fixed::from_int(4);
    let level = Fixed::ONE - a.pitch.abs() / quarter;
    a.roll = if level >= Fixed::ZERO {
        dyaw / dt() * coupling / Fixed::from_int(20) * level
    } else {
        Fixed::ZERO
    };
    store(u, a);
}
