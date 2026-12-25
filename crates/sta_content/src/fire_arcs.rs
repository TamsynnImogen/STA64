//! Custom yaw/pitch firing volumes from weapon ODFs. Admission uses fixed-point math.

use sta_core::{Fixed, Vec3};

use crate::{Warning, odf::Reader};

// Native FireArcs uses these tolerances for angular comparisons and rejects
// target vectors shorter than 0.001 world units.
const ANGLE_TOLERANCE: f64 = 0.0001;
const DOT_TOLERANCE: Fixed = Fixed::from_bits(4295);
const MIN_DISTANCE: Fixed = Fixed::from_bits(4_294_968);
const MIN_DISTANCE_SQUARED_BITS: i128 = (1i128 << 64) / 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomArc {
    pub yaw: Fixed,
    pub pitch: Fixed,
    /// Full yaw/diameter and pitch widths in degrees. `cone` uses the first width only.
    pub widths: [Fixed; 2],
    pub cone: bool,
    axis: Vec3,
    boundary: Fixed,
    pitch_sines: [Fixed; 2],
}

impl CustomArc {
    /// An arc about `yaw` and `pitch` with full widths, in degrees; a cone uses `yaw_width` as its diameter.
    pub fn new(yaw: f64, pitch: f64, yaw_width: f64, pitch_width: f64, cone: bool) -> Self {
        let yaw = (yaw % 360.0 + 180.0).rem_euclid(360.0) - 180.0;
        let pitch = pitch.clamp(-90.0, 90.0);
        let yaw_width = yaw_width.clamp(0.0, 360.0);
        let pitch_width = pitch_width.clamp(0.0, 180.0);
        let (right, forward) = yaw.to_radians().sin_cos();
        let (up, level) = if cone { pitch.to_radians().sin_cos() } else { (0.0, 1.0) };
        let sine = |degrees: f64| Fixed::from_f64(degrees.clamp(-90.0, 90.0).to_radians().sin());
        let boundary = if cone { yaw_width / 2.0 } else { (yaw_width / 2.0 + ANGLE_TOLERANCE).min(180.0) };
        let pitch_half = pitch_width / 2.0 + ANGLE_TOLERANCE;
        Self {
            yaw: Fixed::from_f64(yaw), pitch: Fixed::from_f64(pitch),
            widths: [Fixed::from_f64(yaw_width), Fixed::from_f64(pitch_width)], cone,
            axis: Vec3 { x: Fixed::from_f64(right * level), y: Fixed::from_f64(up), z: Fixed::from_f64(forward * level) },
            boundary: Fixed::from_f64(boundary.to_radians().cos()),
            pitch_sines: [sine(pitch - pitch_half), sine(pitch + pitch_half)],
        }
    }

    pub fn allows(self, heading: (Fixed, Fixed), from: Vec3, to: Vec3) -> bool {
        let delta = Vec3 { x: to.x - from.x, y: to.y - from.y, z: to.z - from.z };
        let scale = delta.x.abs().max(delta.y.abs()).max(delta.z.abs());
        if scale <= MIN_DISTANCE {
            let distance_squared: i128 = [delta.x, delta.y, delta.z].into_iter()
                .map(|coord| i128::from(coord.to_bits()).pow(2)).sum();
            if distance_squared <= MIN_DISTANCE_SQUARED_BITS {
                return false;
            }
        }
        let (x, y, z) = (delta.x / scale, delta.y / scale, delta.z / scale);
        let right = x * heading.1 - z * heading.0;
        let forward = x * heading.0 + z * heading.1;
        let plane_sq = right * right + forward * forward;
        let length = (plane_sq + y * y).sqrt();
        // Quantized inclusive boundary, allowing for the last bits of the projections.
        let tolerance = Fixed::from_bits(16);
        if self.cone {
            let dot = right * self.axis.x + y * self.axis.y + forward * self.axis.z;
            return dot + tolerance + DOT_TOLERANCE * length >= self.boundary * length;
        }
        let horizontal = plane_sq.sqrt();
        let yaw_ok = horizontal <= length * DOT_TOLERANCE
            || right * self.axis.x + forward * self.axis.z + tolerance >= self.boundary * horizontal;
        yaw_ok && y + tolerance >= length * self.pitch_sines[0] && y - tolerance <= length * self.pitch_sines[1]
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Option<Self> {
        let keys = ["fireArcYaw", "fireArcPitch", "fireArcYawAngle", "fireArcPitchAngle", "fireArcAngle", "fireArcCenter", "fireArcWidth"];
        // An A2FOExtensions key, not read through the engines' string getter: quotes optional.
        let mode = r.odf.str("fireArcMode").map(str::trim).filter(|m| !m.is_empty()).map(str::to_owned);
        if mode.is_none() && keys.iter().all(|key| r.odf.raw(key).is_none()) {
            return None;
        }
        let values = keys.map(|key| r.num(key));
        let [yaw, pitch, yaw_width, pitch_width, diameter, center, width] = values;
        let cone = match mode.as_deref().map(str::to_ascii_lowercase).as_deref() {
            Some("box") => Some(false),
            Some("cone") => Some(true),
            None => Some(diameter.is_some()),
            _ => None,
        };
        let invalid = keys.iter().zip(values).any(|(key, value)| r.odf.raw(key).is_some() && value.is_none());
        let yaw = yaw.or(center).unwrap_or(0.0);
        let pitch = pitch.unwrap_or(0.0);
        let arc = match cone.filter(|_| !invalid) {
            Some(true) => diameter.map(|angle| Self::new(yaw, pitch, angle, 0.0, true)),
            Some(false) if yaw_width.or(width).or(pitch_width).is_some() => {
                Some(Self::new(yaw, pitch, yaw_width.or(width).unwrap_or(360.0), pitch_width.unwrap_or(180.0), false))
            }
            _ => None,
        };
        if arc.is_none() {
            r.warnings.push(Warning::new(r.file, "invalid custom fire arc; legacy arc retained"));
        }
        arc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditional_geometry_uses_height_heading_and_total_width() {
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let right = (Fixed::ONE, Fixed::ZERO);
        let level = Vec3::from_f32([0.0, 0.0, 1.0]);
        let up = Vec3::from_f32([0.0, 1.0, 0.0]);
        let corner = Vec3::from_f32([0.64, 0.84, 0.77]);
        let boxed = CustomArc::new(0.0, 0.0, 90.0, 90.0, false);
        let conical = CustomArc::new(0.0, 0.0, 90.0, 0.0, true);
        assert!(boxed.allows(ahead, Vec3::ZERO, corner));
        assert!(!conical.allows(ahead, Vec3::ZERO, corner));
        assert!(!boxed.allows(right, Vec3::ZERO, level));
        assert!(boxed.allows(ahead, Vec3::ZERO, Vec3::from_f32([1.0, 0.0, 1.0])));
        let northern = CustomArc::new(0.0, 90.0, 120.0, 180.0, false);
        assert!(northern.allows(right, Vec3::ZERO, up));
        assert!(northern.allows(ahead, Vec3::ZERO, level));
        assert!(!northern.allows(ahead, Vec3::ZERO, Vec3::from_f32([0.0, -1.0, 1.0])));
    }

    #[test]
    fn custom_arcs_reject_degenerate_directions_and_keep_native_boundary_tolerance() {
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let target = |degrees: f64| {
            let (right, forward) = degrees.to_radians().sin_cos();
            Vec3 { x: Fixed::from_f64(right), y: Fixed::ZERO, z: Fixed::from_f64(forward) }
        };
        for cone in [false, true] {
            let arc = CustomArc::new(0.0, 0.0, 90.0, 90.0, cone);
            assert!(!arc.allows(ahead, Vec3::ZERO, Vec3::ZERO));
            assert!(!arc.allows(ahead, Vec3::ZERO, Vec3::from_f32([0.0, 0.0, 0.0009])));
            assert!(arc.allows(ahead, Vec3::ZERO, Vec3::from_f32([0.0, 0.0, 0.0011])));
            assert!(arc.allows(ahead, Vec3::ZERO, target(45.00005)));
            assert!(!arc.allows(ahead, Vec3::ZERO, target(45.0002)));
        }
    }
}
