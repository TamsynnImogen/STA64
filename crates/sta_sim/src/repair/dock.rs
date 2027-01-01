//! Armada II's oriented repair dock in fixed point. The hardpoint, side mask
//! and final position follow the shipyard and queue-manager routines.

use serde::{Deserialize, Serialize};
use sta_content::{UnitDef, repair_geometry::scale_position};

use super::rules::{Berth, YardRules};
use crate::{Fixed, Vec3, world::Entity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DockMotion {
    Aligning { start: Vec3, heading: (Fixed, Fixed), t: Fixed },
    Docked,
    Leaving,
    /// The production node has its own output axis, independent of repair.
    Launching { exit: Vec3 },
}

#[derive(Clone, Copy)]
pub(crate) struct DockFrame {
    pub point: Vec3,
    pub heading: (Fixed, Fixed),
    pub entry: Vec3,
    pub exit: Vec3,
    pub a1_limits: Option<(Fixed, Fixed)>,
}

/// Armada I's `dockingBuffer` at a repair yard that sets none (read from the executable, static).
const ABSENT_DOCKING_BUFFER: Fixed = Fixed::from_int(90);

impl DockFrame {
    pub(crate) fn limits(craft: &UnitDef) -> (Fixed, Fixed) {
        (craft.stats.docking_speed_factor.unwrap_or(Fixed::from_int(2)),
         craft.stats.docking_yaw.unwrap_or(Fixed::from_f64(0.48)))
    }

    pub fn new(profile: sta_content::Profile, yard: &Entity, bay: &UnitDef, craft: &UnitDef, waiting: Fixed) -> Option<Self> {
        match YardRules::of(profile).berth {
            Berth::None => None,
            Berth::Behind => Self::behind_hardpoint(yard, bay, craft, waiting),
            Berth::Beside => Self::beside_hardpoint(repair_side(profile, bay), yard, bay, craft, waiting),
        }
    }

    /// The repair node's place and facing in the yard's own frame. A model without the named node gets one
    /// straight ahead, 1.5 times the yard's class radius from its origin (every original game; read from the
    /// executables, static).
    fn node_of(bay: &UnitDef) -> Option<(Vec3, Vec3)> {
        match bay.repair_attachment {
            Some(node) => Some((scale_position(node.origin, bay.scale), node.axes[2])),
            None if bay.class_radius() > Fixed::ZERO => Some((
                Vec3 { z: bay.class_radius() * Fixed::from_f64(1.5), ..Vec3::ZERO },
                Vec3 { z: Fixed::ONE, ..Vec3::ZERO },
            )),
            None => None,
        }
    }

    fn behind_hardpoint(yard: &Entity, bay: &UnitDef, craft: &UnitDef, waiting: Fixed) -> Option<Self> {
        use crate::group::{rotate_offset, unit_vec_xz};
        let (local, forward) = Self::node_of(bay)?;
        let forward = rotate_offset(forward, yard.heading);
        let heading = unit_vec_xz(forward.x, forward.z).unwrap_or(yard.heading);
        let origin = add(yard.pos, rotate_offset(local, yard.heading));
        // The absent clearance is interim.
        let point = sub(origin, mul(forward, bay.stats.docking_buffer.unwrap_or(ABSENT_DOCKING_BUFFER)));
        let span = bay.class_radius() + craft.class_radius() + length(sub(point, yard.pos)) + Fixed::from_int(25);
        let axis = Vec3 { x: heading.0, y: Fixed::ZERO, z: heading.1 };
        Some(Self {
            point, heading, entry: sub(point, mul(axis, span + waiting)),
            exit: add(point, mul(axis, span)), a1_limits: Some(Self::limits(craft)),
        })
    }

    fn beside_hardpoint(side: i32, yard: &Entity, bay: &UnitDef, craft: &UnitDef, waiting: Fixed) -> Option<Self> {
        let (local, forward) = Self::node_of(bay)?;
        let bounds = craft.repair_bounds.map_or(DockBounds { min: Vec3::ZERO, max: Vec3::ZERO }, |b| DockBounds {
            min: scale_position(b.min, craft.scale),
            max: scale_position(b.max, craft.scale),
        });
        let offset = a2_dock_offset(side, forward, bounds, craft.class_radius(), false)
            .unwrap_or(Vec3::ZERO);
        use crate::group::{rotate_offset, unit_vec_xz};
        let forward = rotate_offset(forward, yard.heading);
        let heading = unit_vec_xz(forward.x, forward.z).unwrap_or(yard.heading);
        let axis = Vec3 { x: heading.0, y: Fixed::ZERO, z: heading.1 };
        let origin = add(yard.pos, rotate_offset(local, yard.heading));
        let point = add(origin, rotate_offset(offset, yard.heading));

        // Move the approach point back along the dock axis in 25-unit steps,
        // as the original does, counted from the model's origin like the hardpoint
        // itself (read from the executable, static). Leave room for the approaching hull
        // and STA64's navigation margin before taking it off normal steering.
        let span = Fixed::from_int(25);
        let delta = sub(point, yard.pos);
        let along = dot(delta, axis);
        let lateral = sub(delta, mul(axis, along));
        let clearance = bay.class_radius() + craft.class_radius() + span;
        let reach = (clearance * clearance - lateral.x * lateral.x - lateral.z * lateral.z).max(Fixed::ZERO).sqrt();
        let steps = (along + reach).max(Fixed::ZERO).to_bits() / span.to_bits() + 1;
        let entry = sub(point, mul(axis, span * Fixed::from_int(steps as i32) + waiting));
        // A craft is let go once it is past the hardpoint's plane by 1.1 times
        // the sum of the two class radii, along its nose (read from the executable, static).
        let exit = add(origin, mul(axis, (bay.class_radius() + craft.class_radius()) * Fixed::from_f64(1.1)));
        Some(Self { point, heading, entry, exit, a1_limits: None })
    }

    /// The frame with its approach entry stepped back along the dock axis, and its exit
    /// forward ([`clear_along`]), until each keeps `reach` (the craft's body and the steering
    /// margin) from `shape`, the yard's collision shape. A craft steers to the entry and is let
    /// go at the exit under normal collision: where the yard's shield outline reaches past the
    /// points the queue measures from its radius, the entry could not be reached and a released
    /// craft was pushed out sideways. STA64's own rule.
    pub(crate) fn clear_of(mut self, shape: &crate::spatial::Shape, reach: Fixed) -> Self {
        self.entry = clear_along(self.entry, (-self.heading.0, -self.heading.1), shape, reach);
        self.exit = clear_along(self.exit, self.heading, shape, reach);
        self
    }

    /// [`DockFrame::clear_of`] for `craft` at `station`.
    pub(crate) fn clear_of_station(self, db: &sta_content::ContentDb, station: &Entity, craft: &UnitDef) -> Self {
        let Some(def) = db.unit(station.def) else { return self };
        let reach = craft.radius * Fixed::from_int(3) / Fixed::from_int(4) + crate::avoid::clearance_margin();
        self.clear_of(&crate::avoid::collision_shape(db, station, def), reach)
    }

    /// The frame with its entry moved `waiting` further back along the dock axis: a queued
    /// ship's place behind the head's entry.
    pub(crate) fn behind(mut self, waiting: Fixed) -> Self {
        self.entry = sub(self.entry, mul(Vec3 { x: self.heading.0, y: Fixed::ZERO, z: self.heading.1 }, waiting));
        self
    }

    fn speed(&self, craft: &Entity) -> Fixed {
        let factor = self.a1_limits.map_or(Fixed::from_f64(2.5), |(factor, _)| factor);
        craft.stats.combat_speed.max(Fixed::ONE) * factor.max(Fixed::ZERO)
    }

    /// A Hermite curve whose tangents are 0.4 times the chord, along the incoming
    /// and the dock heading (read from the executable, static). Advance at the queue's 2.5x combat speed.
    pub fn approach(&self, craft: &mut Entity, start: Vec3, heading: (Fixed, Fixed), t: Fixed) -> Fixed {
        let delta = sub(self.point, start);
        let len = length(delta);
        let tangent = len * Fixed::from_f64(0.4);
        let a = Vec3 { x: heading.0 * tangent, y: Fixed::ZERO, z: heading.1 * tangent };
        let b = Vec3 { x: self.heading.0 * tangent, y: Fixed::ZERO, z: self.heading.1 * tangent };
        let two = Fixed::from_int(2);
        let three = Fixed::from_int(3);
        let six = Fixed::from_int(6);
        let derivative = |t: Fixed| {
            let sq = t * t;
            add(mul(delta, six * (t - sq)), add(
                mul(a, three * sq - Fixed::from_int(4) * t + Fixed::ONE),
                mul(b, three * sq - two * t),
            ))
        };
        let speed = self.speed(craft);
        let dt = tick_step(speed) / length(derivative(t)).max(Fixed::ONE);
        let mut next = (t + dt).min(Fixed::ONE);
        if let Some((_, yaw)) = self.a1_limits {
            // Limit progress around a bend as well as forward distance. Compare
            // tangent directions in the sim plane. The spline is STA64's.
            let limit = tick_step(yaw.max(Fixed::ZERO));
            let (x, z) = craft.heading;
            let turn = |u| {
                let nose = derivative(u);
                crate::kinematics::atan2(x * nose.z - z * nose.x, x * nose.x + z * nose.z).abs()
            };
            if turn(next) > limit {
                let mut high = next;
                next = t;
                for _ in 0..10 {
                    let mid = (next + high) / Fixed::from_int(2);
                    if turn(mid) > limit { high = mid; } else { next = mid; }
                }
                if next == t {
                    // A cusp or a heading error at a moving dock. Turn in place.
                    let nose = derivative(high);
                    let angle = crate::kinematics::atan2(x * nose.z - z * nose.x, x * nose.x + z * nose.z);
                    craft.heading = crate::kinematics::rotate_by(craft.heading, angle.clamp(-limit, limit));
                    craft.speed = Fixed::ZERO;
                    return t;
                }
            }
        }
        let t = next;
        let sq = t * t;
        let cube = sq * t;
        craft.pos = add(start, add(mul(delta, three * sq - two * cube),
            add(mul(a, cube - two * sq + t), mul(b, cube - sq))));
        let nose = derivative(t);
        craft.heading = crate::group::unit_vec_xz(nose.x, nose.z).unwrap_or(self.heading);
        craft.speed = speed;
        t
    }

    /// True when the craft has cleared the output plane.
    pub fn depart(&self, craft: &mut Entity) -> bool {
        let axis = Vec3 { x: craft.heading.0, y: Fixed::ZERO, z: craft.heading.1 };
        let distance = dot(sub(self.exit, craft.pos), axis);
        let speed = self.speed(craft);
        let step = tick_step(speed);
        craft.pos = add(craft.pos, mul(axis, step.min(distance.max(Fixed::ZERO))));
        craft.speed = speed;
        distance <= step
    }
}

/// `p` moved along `dir` (a unit XZ vector) in the queue's 25-unit steps until it keeps `reach`
/// from `shape`; `p` itself when it already does.
pub(crate) fn clear_along(mut p: Vec3, dir: (Fixed, Fixed), shape: &crate::spatial::Shape, reach: Fixed) -> Vec3 {
    let step = Vec3 { x: dir.0 * Fixed::from_int(25), y: Fixed::ZERO, z: dir.1 * Fixed::from_int(25) };
    // Far past any outline a station's model makes: the steps stop at the first clear point.
    for _ in 0..256 {
        if crate::spatial::push_from_shape(p, reach, shape) == (Fixed::ZERO, Fixed::ZERO) {
            break;
        }
        p = add(p, step);
    }
    p
}

/// Keep a new hull on its build axis until normal steering and station collision
/// can take over. The build node is authored, the speed ramp is interim.
pub(super) fn launch_step(craft: &mut Entity, exit: Vec3) -> bool {
    let delta = sub(exit, craft.pos);
    let remaining = length(delta);
    let top = craft.stats.max_speed;
    let accel = (craft.stats.forward_accel * top).max(top);
    craft.speed = (craft.speed + tick_step(accel)).min(top);
    let step = tick_step(craft.speed);
    if remaining <= step {
        craft.pos = exit;
        return true;
    }
    craft.pos = add(craft.pos, mul(delta, step / remaining));
    false
}

fn tick_step(speed: Fixed) -> Fixed {
    speed / Fixed::from_int(sta_core::TICK_HZ as i32)
}

fn add(a: Vec3, b: Vec3) -> Vec3 { Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z } }
fn sub(a: Vec3, b: Vec3) -> Vec3 { Vec3 { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z } }
fn mul(a: Vec3, b: Fixed) -> Vec3 { Vec3 { x: a.x * b, y: a.y * b, z: a.z * b } }
fn dot(a: Vec3, b: Vec3) -> Fixed { a.x * b.x + a.y * b.y + a.z * b.z }
fn length(a: Vec3) -> Fixed { dot(a, a).max(Fixed::ZERO).sqrt() }

/// The bounds supplied to the reference offset calculation.
/// The caller owns geometry resolution and the coordinate-space convention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockBounds {
    pub min: Vec3,
    pub max: Vec3,
}

/// A yard's `repairSide`, or the game's default.
pub fn repair_side(profile: sta_content::Profile, bay: &UnitDef) -> i32 {
    bay.repair.repair_side.unwrap_or(YardRules::of(profile).default_side)
}

/// Compute the craft offset selected by an authored `repairSide` mask.
///
/// Horizontal bits select the min (2) or max (1) extent along the perpendicular
/// to the direction in XZ. Vertical bits subtract the min (8) or max (4) bound.
/// Bits 2 and 8 take precedence when both alternatives are present; other bits
/// do not affect this helper. The optional radius shift uses the full direction,
/// including Y, without normalizing it.
///
/// Missing horizontal direction when required, or an unrepresentable final result, returns `None` as a STA64 input
/// contract; malformed native inputs are outside the measured rule.
pub fn a2_dock_offset(
    side: i32,
    axis: Vec3,
    bounds: DockBounds,
    radius: Fixed,
    shift_by_radius: bool,
) -> Option<Vec3> {
    let mut offset = [0i128; 3];
    if side & 3 != 0 {
        let (nx, nz) = horizontal_perpendicular(axis)?;
        let extent = if side & 2 != 0 { bounds.min.x } else { bounds.max.x };
        offset[0] = (nx * i128::from(extent.to_bits())) >> 32;
        offset[2] = (nz * i128::from(extent.to_bits())) >> 32;
    }
    if side & 8 != 0 {
        offset[1] = -i128::from(bounds.min.y.to_bits());
    } else if side & 4 != 0 {
        offset[1] = -i128::from(bounds.max.y.to_bits());
    }
    if shift_by_radius {
        let radius = i128::from(radius.to_bits());
        for (value, component) in offset.iter_mut().zip([axis.x, axis.y, axis.z]) {
            *value -= (radius * i128::from(component.to_bits())) >> 32;
        }
    }
    // Keep wide intermediates: a radius shift can bring an initially out-of-
    // range bound offset back into Fixed's range. Never use wrapping casts.
    Some(Vec3 {
        x: Fixed::from_bits(i64::try_from(offset[0]).ok()?),
        y: Fixed::from_bits(i64::try_from(offset[1]).ok()?),
        z: Fixed::from_bits(i64::try_from(offset[2]).ok()?),
    })
}

/// Normalized horizontal perpendicular, as wide Q32 components.
fn horizontal_perpendicular(axis: Vec3) -> Option<(i128, i128)> {
    let x = i128::from(axis.x.to_bits());
    let z = i128::from(axis.z.to_bits());
    let largest = x.unsigned_abs().max(z.unsigned_abs());
    if largest == 0 {
        return None;
    }
    // Scale small directions up before sqrt, so a tiny diagonal does not lose
    // its length to integer rounding. Each magnitude stays <= 2^63; their
    // squared sum is <= 2^127 and fits u128, including two i64::MIN inputs.
    let shift = 63u32.saturating_sub(128 - largest.leading_zeros());
    let (x, z) = (x << shift, z << shift);
    let (ax, az) = (x.unsigned_abs(), z.unsigned_abs());
    let length = (ax * ax + az * az).isqrt() as i128;
    Some(((-z << 32) / length, (x << 32) / length))
}
