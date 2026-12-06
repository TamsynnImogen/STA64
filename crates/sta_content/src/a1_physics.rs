//! Armada I's physics keys for the movement model (CON-52).
//!
//! Armada I reads each key from the resolved craft ODF first, then its
//! `physicsFile`, then the loader's default (native executable, static).
//! Dogfighting can use the shared play-physics block when the craft's own
//! integrator cannot be used.

use sta_core::Fixed;
use sta_odf::Odf;

use crate::odf::Reader;
use crate::Warning;

/// The integrator keys read from an Armada I physics file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct A1Dynamics {
    /// `impulseSpeed`: the scale of the lag, turn rate and speed curve.
    pub impulse_speed: Fixed,
    /// `frontBackInertia`: seconds times impulse; the lag is this divided by
    /// `impulse_speed`.
    pub front_back_inertia: Fixed,
    /// `maxReverseSpeed`: a fraction of impulse.
    pub max_reverse_speed: Fixed,
    /// `turnRadius`: world units at impulse speed and full servo.
    pub turn_radius: Fixed,
    /// `velocCoeffStill`: turn authority at rest, 0 to 1.
    pub veloc_coeff_still: Fixed,
    /// `velocWhenCoeffHalf`: speed at half authority, a fraction of impulse.
    pub veloc_when_coeff_half: Fixed,
    /// `braccelControlStiffness`: stiffness of the throttle controller, 1/s^2.
    pub braccel_control_stiffness: Fixed,
    /// `sy_yawAngleCoeff`: servo gain on the heading error (radians).
    pub yaw_angle_coeff: Fixed,
    /// `sy_yawVelocCoeff`: servo damping on the turn rate.
    pub yaw_veloc_coeff: Fixed,
    /// `rollRotationSpeed`: a fraction of impulse; sets the turn-rate lag.
    pub roll_rotation_speed: Fixed,
}

/// A craft's own Borg keys (`borgPhysics` is 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct A1Borg {
    /// `maxRotationSpeed`, radians per second.
    pub max_rotation_speed: Fixed,
    /// `rotationAcceleration`, 1/s.
    pub rotation_acceleration: Fixed,
    /// `rotationStiffness`, 1/s^2.
    pub rotation_stiffness: Fixed,
    /// `tooSlowToTurn`, units per second.
    pub too_slow_to_turn: Fixed,
}


/// The executable's loader defaults for an absent key (values read from the
/// executable, static).
const DEFAULTS: [(&str, f64); 14] = [
    ("frontBackInertia", 2.0),
    ("maxReverseSpeed", 15.0),
    ("turnRadius", 25.0),
    ("velocCoeffStill", 0.1),
    ("velocWhenCoeffHalf", 7.5),
    ("braccelControlStiffness", 10.0),
    ("sy_yawAngleCoeff", 0.726),
    ("sy_yawVelocCoeff", -0.043),
    ("rollRotationSpeed", -1.0),
    ("maxRotationSpeed", 0.25),
    ("rotationAcceleration", 2.0),
    ("rotationStiffness", 1.0),
    ("tooSlowToTurn", 1.0),
    ("impulseSpeed", -1.0),
];

fn key(num: &mut impl FnMut(&str) -> Option<f64>, name: &str) -> Fixed {
    let default = DEFAULTS.iter().find(|(k, _)| *k == name).map_or(0.0, |(_, v)| *v);
    Fixed::from_f64(num(name).unwrap_or(default))
}

/// The dynamics block of an ODF named `file`, or `None` when it is not usable.
/// Validation is shared by the common play file and per-craft physics files.
pub(crate) fn play_dynamics(odf: &Odf, file: &str, warnings: &mut Vec<Warning>) -> Option<A1Dynamics> {
    let mut r = Reader { odf, file, warnings };
    validate_dynamics(read_dynamics(|name| r.num(name)), file, warnings)
}

fn read_dynamics(mut num: impl FnMut(&str) -> Option<f64>) -> A1Dynamics {
    A1Dynamics {
        impulse_speed: key(&mut num, "impulseSpeed"),
        front_back_inertia: key(&mut num, "frontBackInertia"),
        max_reverse_speed: key(&mut num, "maxReverseSpeed"),
        turn_radius: key(&mut num, "turnRadius"),
        veloc_coeff_still: key(&mut num, "velocCoeffStill"),
        veloc_when_coeff_half: key(&mut num, "velocWhenCoeffHalf"),
        braccel_control_stiffness: key(&mut num, "braccelControlStiffness"),
        yaw_angle_coeff: key(&mut num, "sy_yawAngleCoeff"),
        yaw_veloc_coeff: key(&mut num, "sy_yawVelocCoeff"),
        roll_rotation_speed: key(&mut num, "rollRotationSpeed"),
    }
}

fn validate_dynamics(d: A1Dynamics, file: &str, warnings: &mut Vec<Warning>) -> Option<A1Dynamics> {
    if d.roll_rotation_speed <= Fixed::ZERO {
        // The loader's default is negative: the model then applies no turn-rate lag.
        warnings.push(Warning::new(file, "rollRotationSpeed is absent or not positive; the turn rate follows the command without lag"));
    }
    let must_be_positive = [
        ("impulseSpeed", d.impulse_speed),
        ("frontBackInertia", d.front_back_inertia),
        ("turnRadius", d.turn_radius),
        ("velocWhenCoeffHalf", d.veloc_when_coeff_half),
        ("braccelControlStiffness", d.braccel_control_stiffness),
    ];
    if let Some((name, _)) = must_be_positive.iter().find(|(_, v)| *v <= Fixed::ZERO) {
        warnings.push(Warning::new(file, format!("{name} is not positive; the Armada I movement model stays off")));
        return None;
    }
    Some(d)
}

/// Resolve the ordinary flight limits and both Armada I integrator blocks
/// from the same pair of files. A present zero overrides the fallback.
pub(crate) fn craft_physics(
    ship: &Odf, physics: Option<&Odf>, file: &str, warnings: &mut Vec<Warning>,
) -> (crate::MoveStats, Option<A1Dynamics>, Option<A1Borg>) {
    let physics_file = format!("{}.odf", crate::odf::stem(ship.str("physicsFile").unwrap_or_default()));
    let read = |key: &str, warnings: &mut Vec<Warning>| {
        if ship.raw(key).is_some() {
            Reader { odf: ship, file, warnings }.num(key)
        } else {
            Reader { odf: physics?, file: &physics_file, warnings }.num(key)
        }
    };
    let movement = crate::unit::movement_from_keys(|key| read(key, warnings), true);
    // A craft can use the common play block when its own dynamics are absent.
    let mut optional = Vec::new();
    let dynamics = (movement.max_speed > Fixed::ZERO)
        .then(|| read_dynamics(|key| read(key, &mut optional)))
        .and_then(|d| validate_dynamics(d, file, &mut optional));
    let borg = read_borg(|key| read(key, warnings));
    (movement, dynamics, borg)
}

/// `borgPhysics` enables the authored spin controls.
fn read_borg(mut num: impl FnMut(&str) -> Option<f64>) -> Option<A1Borg> {
    if num("borgPhysics").unwrap_or(0.0) == 0.0 {
        return None;
    }
    Some(A1Borg {
        max_rotation_speed: key(&mut num, "maxRotationSpeed"),
        rotation_acceleration: key(&mut num, "rotationAcceleration"),
        rotation_stiffness: key(&mut num, "rotationStiffness"),
        too_slow_to_turn: key(&mut num, "tooSlowToTurn"),
    })
}

/// The digest text of a play block (field order fixed).
pub(crate) fn dynamics_text(d: &A1Dynamics) -> String {
    let f = crate::digest::fixed_text;
    format!(
        "[{},{},{},{},{},{},{},{},{},{}]",
        f(d.impulse_speed), f(d.front_back_inertia), f(d.max_reverse_speed), f(d.turn_radius), f(d.veloc_coeff_still),
        f(d.veloc_when_coeff_half), f(d.braccel_control_stiffness), f(d.yaw_angle_coeff), f(d.yaw_veloc_coeff), f(d.roll_rotation_speed)
    )
}

/// The digest text of a Borg block.
pub(crate) fn borg_text(b: &A1Borg) -> String {
    let f = crate::digest::fixed_text;
    format!("[{},{},{},{}]", f(b.max_rotation_speed), f(b.rotation_acceleration), f(b.rotation_stiffness), f(b.too_slow_to_turn))
}
