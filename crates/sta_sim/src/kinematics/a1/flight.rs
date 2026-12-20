//! Attitude and velocity in Armada I's three-dimensional hovercraft combat.

use serde::{Deserialize, Serialize};
use sta_content::A1AttitudeDynamics;
use sta_core::{Fixed, Vec3};

use super::{A1Dynamics, Cmd, authority};
use crate::Unit;
use crate::combat::ordnance_motion::{difference, dot, length, travel};
use crate::kinematics::{atan2, pi, rotate, rotate_by};
use crate::world::Fnv;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Flight {
    /// Positive pitch lifts the nose. Positive bank lifts the right wing.
    pub pitch: Fixed,
    pub bank: Fixed,
    pitch_rate: Fixed,
    bank_rate: Fixed,
    velocity: Vec3,
}

impl Flight {
    pub(crate) fn valid(self) -> bool {
        let max_speed = Fixed::from_int(4096);
        let bounded = |value: Fixed, max: Fixed| (-max..=max).contains(&value);
        bounded(self.pitch, pitch_limit()) && bounded(self.bank, pi())
            && bounded(self.pitch_rate, rate_limit()) && bounded(self.bank_rate, rate_limit())
            && length(self.velocity) <= max_speed
    }

    pub(crate) fn hash_into(self, hash: &mut Fnv) {
        hash.str("a1-combat-flight");
        for value in [self.pitch, self.bank, self.pitch_rate, self.bank_rate, self.velocity.x,
            self.velocity.y, self.velocity.z]
        {
            hash.fixed(value);
        }
    }
}

fn pitch_limit() -> Fixed {
    Fixed::from_f64(1.5)
}

fn rate_limit() -> Fixed {
    Fixed::from_int(90)
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x }
}

fn cos_sin(angle: Fixed) -> (Fixed, Fixed) {
    rotate_by((Fixed::ONE, Fixed::ZERO), angle)
}

pub(crate) fn axes(heading: (Fixed, Fixed), pitch: Fixed, bank: Fixed) -> [Vec3; 3] {
    let (x, z) = heading;
    let (pitch_cos, pitch_sin) = cos_sin(pitch);
    let nose = Vec3 { x: x * pitch_cos, y: pitch_sin, z: z * pitch_cos };
    let right = Vec3 { x: z, y: Fixed::ZERO, z: -x };
    let up = cross(nose, right);
    let (bank_cos, bank_sin) = cos_sin(bank);
    [add(travel(right, bank_cos), travel(up, bank_sin)),
        difference(travel(up, bank_cos), travel(right, bank_sin)), nose]
}

/// `local` in the axes `[right, up, nose]`.
pub(crate) fn transform([right, up, nose]: [Vec3; 3], local: Vec3) -> Vec3 {
    add(add(travel(right, local.x), travel(up, local.y)), travel(nose, local.z))
}

/// Attack paths use the target's forward direction with a world-up reference.
pub(crate) fn path_offset(target: &Unit, local: Vec3) -> Vec3 {
    let Some(flight) = target.a1_flight else {
        return crate::group::rotate_offset(local, target.heading);
    };
    let [mut right, _, nose] = axes(target.heading, flight.pitch, Fixed::ZERO);
    if nose.x * nose.x + nose.z * nose.z < Fixed::from_f64(0.02) {
        right = Vec3 { x: Fixed::ONE, y: Fixed::ZERO, z: Fixed::ZERO };
    }
    transform([right, cross(nose, right), nose], local)
}

pub(crate) fn model_offset(unit: &Unit, local: Vec3) -> Vec3 {
    unit.a1_flight.map_or_else(|| crate::group::rotate_offset(local, unit.heading),
        |flight| transform(axes(unit.heading, flight.pitch, flight.bank), local))
}

fn advance_angle(angle: Fixed, rate: Fixed, accel: Fixed, dt: Fixed, limit: Fixed) -> (Fixed, Fixed) {
    let half = accel * dt / Fixed::from_int(2);
    let mid_rate = (rate + half).clamp(-rate_limit(), rate_limit());
    let angle = (angle + mid_rate * dt).clamp(-limit, limit);
    let rate = (mid_rate + half).clamp(-rate_limit(), rate_limit());
    (angle, rate)
}

pub(super) fn step(unit: &mut Unit, d: &A1Dynamics, angular: A1AttitudeDynamics, cmd: &Cmd, dt: Fixed) {
    // The angular springs and axis drag can settle within a simulation tick.
    // Smaller steps keep the half-impulse integrator stable at those rates.
    let substep = dt / Fixed::from_int(4);
    for _ in 0..4 {
        integrate(unit, d, angular, cmd, substep);
    }
}

fn integrate(unit: &mut Unit, d: &A1Dynamics, angular: A1AttitudeDynamics, cmd: &Cmd, dt: Fixed) {
    let impulse = d.impulse_speed.clamp(Fixed::from_f64(0.01), Fixed::from_int(1024));
    let initial_nose = axes(unit.heading, Fixed::ZERO, Fixed::ZERO)[2];
    let mut flight = unit.a1_flight.unwrap_or(Flight {
        pitch: Fixed::ZERO, bank: Fixed::ZERO, pitch_rate: Fixed::ZERO, bank_rate: Fixed::ZERO,
        velocity: travel(initial_nose, unit.speed.min(Fixed::from_int(4096))),
    });
    let [right, up, nose] = axes(unit.heading, flight.pitch, flight.bank);
    let local_v = [dot(flight.velocity, right), dot(flight.velocity, up), dot(flight.velocity, nose)];
    let speed_in_turn_plane = length(difference(flight.velocity, travel(up, local_v[1])));
    let at_impulse = authority(d, impulse).max(Fixed::from_f64(0.001));
    let effectiveness = authority(d, speed_in_turn_plane) / at_impulse;
    let radians = pi() / Fixed::from_int(180);
    let max_pitch = (angular.max_pitch * radians).clamp(Fixed::from_f64(0.001), pitch_limit());
    let max_bank = (angular.max_roll * radians).clamp(Fixed::from_f64(0.001), pi());
    let max_bank_degrees = angular.max_roll.max(Fixed::from_f64(0.01));
    let elevation = |v: Vec3| atan2(v.y, length(Vec3 { y: Fixed::ZERO, ..v }));
    let pitch_goal = cmd.aim.map_or(Fixed::ZERO, |at| elevation(difference(at, unit.pos)));
    let travel_elevation_error = if length(flight.velocity) >= Fixed::from_f64(0.0001) {
        elevation(flight.velocity) - pitch_goal
    } else {
        Fixed::ZERO
    };
    let pitch_control = (pitch_goal / max_pitch + angular.pitch_angle * (flight.pitch - pitch_goal)
        - angular.pitch_rate * flight.pitch_rate / impulse
        + angular.pitch_velocity_angle * travel_elevation_error).clamp(-Fixed::ONE, Fixed::ONE);
    let bank_control = cmd.steer.map_or(Fixed::ZERO, |error| {
        let error = cmd.aim.map_or(error, |aim| super::bearing_error(unit, aim));
        (d.yaw_angle_coeff * error - d.yaw_veloc_coeff * unit.omega
            + angular.yaw_roll_angle * flight.bank / max_bank_degrees
            + angular.yaw_roll_rate * flight.bank_rate / (max_bank_degrees * impulse))
            .clamp(-Fixed::ONE, Fixed::ONE)
    });

    let angular_frequency = |coefficient: Fixed| (coefficient * impulse).clamp(Fixed::ZERO, rate_limit());
    let spring = |frequency: Fixed| frequency * frequency / Fixed::from_int(4);
    let pitch_frequency = angular_frequency(angular.pitch_rotation_speed);
    let roll_frequency = angular_frequency(d.roll_rotation_speed);
    let max_damping = Fixed::ONE / dt;
    let pitch_accel = spring(pitch_frequency) * effectiveness * (max_pitch * pitch_control - flight.pitch)
        - pitch_frequency.min(max_damping) * flight.pitch_rate;
    let roll_accel = spring(roll_frequency) * (max_bank * bank_control * effectiveness - flight.bank)
        - roll_frequency.min(max_damping) * flight.bank_rate;

    let max_turn = Fixed::from_f64(super::MAX_TURN_RATE);
    // The turn during the angle step uses the bank at its beginning.
    let yaw_rate = if d.turn_radius > Fixed::ZERO {
        (flight.bank / max_bank * (impulse / d.turn_radius)).clamp(-max_turn, max_turn)
    } else {
        Fixed::ZERO
    };
    (flight.pitch, flight.pitch_rate) = advance_angle(flight.pitch, flight.pitch_rate, pitch_accel, dt, pitch_limit());
    (flight.bank, flight.bank_rate) = advance_angle(flight.bank, flight.bank_rate, roll_accel, dt, pi());
    unit.omega = yaw_rate;
    if yaw_rate != Fixed::ZERO {
        unit.heading = rotate(unit.heading, yaw_rate * dt);
    }

    // Integrate force in the axes used at the beginning of the tick. The two
    // half impulses also give the velocity used to advance position.
    let drag = |inertia: Fixed| (impulse * dt / inertia.max(Fixed::from_f64(0.01))).min(Fixed::ONE);
    let forward = (impulse * cmd.throttle - local_v[2]) * drag(d.front_back_inertia);
    let side = -local_v[0] * drag(angular.left_right_inertia);
    let lift = -local_v[1] * drag(angular.up_down_inertia);
    let change = transform([right, up, nose], Vec3 { x: side, y: lift, z: forward });
    let mid_velocity = add(flight.velocity, travel(change, Fixed::from_f64(0.5)));
    unit.pos = add(unit.pos, travel(mid_velocity, dt));
    flight.velocity = add(flight.velocity, change);
    let speed = length(flight.velocity);
    let max_speed = Fixed::from_int(4096);
    if speed > max_speed {
        flight.velocity = travel(flight.velocity, max_speed / speed);
    }
    unit.speed = speed.min(max_speed);
    unit.a1_flight = Some(flight);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Entity, EntityKind};
    use sta_core::{ContentKey, PlayerId};

    #[test]
    fn a_waypoint_uses_pitch_and_world_up_while_a_hardpoint_rolls_with_the_ship() {
        let heading = (Fixed::ZERO, Fixed::ONE);
        let mut target = Entity::new(EntityKind::Craft, ContentKey::NONE, PlayerId(0), Vec3::ZERO,
            heading, Default::default());
        target.a1_flight = Some(Flight {
            pitch: pi() / Fixed::from_int(6), bank: pi() / Fixed::from_int(6),
            pitch_rate: Fixed::ZERO, bank_rate: Fixed::ZERO, velocity: Vec3::ZERO,
        });
        let nose = Vec3::from_f32([0.0, 0.0, 10.0]);
        let right = Vec3::from_f32([10.0, 0.0, 0.0]);
        assert!((path_offset(&target, nose).y.to_f32() - 5.0).abs() < 0.01);
        assert_eq!(path_offset(&target, right), right);
        assert!(model_offset(&target, right).y > Fixed::from_int(4));
    }
}
