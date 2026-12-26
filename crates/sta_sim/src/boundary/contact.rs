//! Checked XZ contacts for a confined actor and static solids.

use sta_core::{Fixed, Vec3};

use super::BoundaryVolume;
use crate::spatial::{Ellipse, Shape, Solid};

pub(crate) type Distance = (bool, u128); // 129-bit sum of two squared raw-coordinate differences.

pub(crate) fn distance(a: Vec3, b: Vec3) -> Distance {
    let dx = (i128::from(a.x.to_bits()) - i128::from(b.x.to_bits())).unsigned_abs();
    let dz = (i128::from(a.z.to_bits()) - i128::from(b.z.to_bits())).unsigned_abs();
    let (low, carry) = (dx * dx).overflowing_add(dz * dz);
    (carry, low)
}

fn raw(value: Fixed) -> i128 {
    i128::from(value.to_bits())
}

fn clear(point: Vec3, shape: &Shape, radius: Fixed) -> bool {
    let solid = match shape {
        Shape::Solid(solid) => solid,
        Shape::Ellipse(ellipse) => return radius >= Fixed::ZERO && crate::spatial::clear_of_ellipse(point, radius, ellipse),
    };
    match *solid {
        Solid::Sphere {
            centre,
            radius: solid_radius,
        } => {
            if solid_radius < Fixed::ZERO {
                return false;
            }
            let Ok(sum) = u128::try_from(raw(solid_radius) + raw(radius)) else {
                return false;
            };
            let Some(square) = sum.checked_mul(sum) else {
                return false;
            };
            let (carry, low) = distance(point, centre);
            carry || low >= square
        }
        Solid::Box { min, max } => {
            if min.x > max.x || min.z > max.z {
                return false;
            }
            let radius = raw(radius);
            raw(point.x) <= raw(min.x) - radius
                || raw(point.x) >= raw(max.x) + radius
                || raw(point.z) <= raw(min.z) - radius
                || raw(point.z) >= raw(max.z) + radius
        }
    }
}

// Exact 128-by-128 product as high and low limbs. The sphere leg test compares
// cross² and radius² * length² without a rounded square root.
fn product(a: u128, b: u128) -> (u128, u128) {
    let mask = (1_u128 << 64) - 1;
    let (al, ah, bl, bh) = (a & mask, a >> 64, b & mask, b >> 64);
    let (m1, m2) = (ah * bl, al * bh);
    let (low, carry1) = (al * bl).overflowing_add(m1 << 64);
    let (low, carry2) = low.overflowing_add(m2 << 64);
    let high = ah * bh + (m1 >> 64) + (m2 >> 64) + u128::from(carry1) + u128::from(carry2);
    (high, low)
}

/// Whether the leg from `(px, pz)` to `(qx, qz)` (raw) keeps `sum` (raw) from `(cx, cz)`,
/// given that both ends already do. `None` where the arithmetic would overflow.
pub(crate) fn leg_clear_of_circle((px, pz): (i128, i128), (qx, qz): (i128, i128), (cx, cz): (i128, i128), sum: i128) -> Option<bool> {
    let (dx, dz) = (qx - px, qz - pz);
    let (cx, cz) = (cx - px, cz - pz);
    let length2 = dx.checked_mul(dx)?.checked_add(dz.checked_mul(dz)?)?;
    if length2 == 0 {
        return Some(true);
    }
    let dot = cx.checked_mul(dx)?.checked_add(cz.checked_mul(dz)?)?;
    if dot <= 0 || dot >= length2 {
        return Some(true); // Clear endpoints have already been checked.
    }
    let cross = cx
        .checked_mul(dz)?
        .checked_sub(cz.checked_mul(dx)?)?
        .unsigned_abs();
    let sum = u128::try_from(sum).ok()?;
    Some(product(cross, cross) >= product(sum.checked_mul(sum)?, length2 as u128))
}

/// Whether the leg keeps clear of `ellipse` grown by `radius`: in the ellipse's unit-circle
/// coordinates (an affine map, so a straight leg stays straight) the leg must keep clear of
/// the unit circle.
fn ellipse_leg_clear(origin: Vec3, target: Vec3, ellipse: &Ellipse, radius: Fixed) -> Option<bool> {
    let grown = ellipse.grown(radius);
    let (a, b) = (grown.unit(origin)?, grown.unit(target)?);
    let wide = |(x, z): (i64, i64)| (i128::from(x), i128::from(z));
    // A body that touches the outline can start inside the grown one: then the leg leads through it, even away from
    // the centre, and says nothing of the contact region.
    if !crate::spatial::inside_unit(a) && leg_clear_of_circle(wide(a), wide(b), (0, 0), raw(Fixed::ONE))? {
        return Some(true);
    }
    // The leg crosses the outline grown by the body, which holds the contact region
    // ([`crate::spatial::clear_of_ellipse`]) without being it: test points along the leg a unit
    // apart, at most `LEG_SAMPLES` of them (on a longer leg they lie further apart, and a graze
    // shallower than the gap between them can pass; the legs a craft moves in a tick are short).
    const LEG_SAMPLES: i128 = 512;
    let (dx, dz) = (raw(target.x) - raw(origin.x), raw(target.z) - raw(origin.z));
    let length = (dx.unsigned_abs().pow(2).checked_add(dz.unsigned_abs().pow(2))?).isqrt();
    let n = i128::try_from(length >> 32).ok()?.clamp(1, LEG_SAMPLES);
    for k in 1..n {
        let at = |o: Fixed, d: i128| i64::try_from(raw(o) + d * k / n).ok().map(Fixed::from_bits);
        let p = Vec3 { x: at(origin.x, dx)?, y: origin.y, z: at(origin.z, dz)? };
        if !crate::spatial::clear_of_ellipse(p, radius, ellipse) {
            return Some(false);
        }
    }
    Some(true)
}

fn visible(origin: Vec3, target: Vec3, shape: &Shape, radius: Fixed) -> bool {
    // Recovery from a pre-existing overlap may reach a clear endpoint.
    if !clear(origin, shape, radius) {
        return true;
    }
    let solid = match shape {
        Shape::Solid(solid) => solid,
        Shape::Ellipse(ellipse) => return ellipse_leg_clear(origin, target, ellipse, radius).unwrap_or(false),
    };
    let (px, pz, qx, qz) = (raw(origin.x), raw(origin.z), raw(target.x), raw(target.z));
    let (dx, dz) = (qx - px, qz - pz);
    let checked = || -> Option<bool> {
        match *solid {
            Solid::Sphere {
                centre,
                radius: solid_radius,
            } => leg_clear_of_circle((px, pz), (qx, qz), (raw(centre.x), raw(centre.z)), raw(solid_radius) + raw(radius)),
            Solid::Box { min, max } => {
                type Fraction = (i128, i128); // positive denominator
                let compare = |a: Fraction, b: Fraction| {
                    Some(a.0.checked_mul(b.1)?.cmp(&b.0.checked_mul(a.1)?))
                };
                let (mut low, mut high): (Fraction, Fraction) = ((0, 1), (1, 1));
                for (at, step, lo, hi) in [
                    (px, dx, raw(min.x) - raw(radius), raw(max.x) + raw(radius)),
                    (pz, dz, raw(min.z) - raw(radius), raw(max.z) + raw(radius)),
                ] {
                    if step == 0 {
                        if at <= lo || at >= hi {
                            return Some(true);
                        }
                        continue;
                    }
                    let (entry, exit) = if step > 0 {
                        ((lo - at, step), (hi - at, step))
                    } else {
                        ((at - hi, -step), (at - lo, -step))
                    };
                    if compare(entry, low)?.is_gt() {
                        low = entry;
                    }
                    if compare(exit, high)?.is_lt() {
                        high = exit;
                    }
                    if !compare(low, high)?.is_lt() {
                        return Some(true);
                    }
                }
                Some(false)
            }
        }
    };
    checked().unwrap_or(false)
}

/// Whether `point` keeps `reach` from `shape`: no nearer than a sphere's radius plus `reach`,
/// outside an ellipse grown by `reach`, at least `reach` from a box (the box grown with round
/// corners, as the planner blocks it). Touching keeps clear.
pub(crate) fn keeps_clear(point: Vec3, shape: &Shape, reach: Fixed) -> bool {
    match shape {
        Shape::Solid(Solid::Box { min, max }) => {
            let axis = |v: Fixed, lo: Fixed, hi: Fixed| (raw(lo) - raw(v)).max(raw(v) - raw(hi)).max(0).unsigned_abs();
            let (dx, dz) = (axis(point.x, min.x, max.x), axis(point.z, min.z, max.z));
            let reach = raw(reach).max(0).unsigned_abs();
            dx * dx + dz * dz >= reach * reach
        }
        _ => clear(point, shape, reach),
    }
}

/// Whether the leg from `a`, which keeps clear of `shape` ([`keeps_clear`]), to `b` keeps
/// `reach` from it all along. Exact; `false` where the arithmetic would overflow.
pub(crate) fn leg_keeps_clear(a: Vec3, b: Vec3, shape: &Shape, reach: Fixed) -> bool {
    if reach >= Fixed::ZERO && Leg::new(a, b, reach).is_some_and(|leg| leg.far(shape)) {
        return true;
    }
    near_leg_keeps_clear(a, b, shape, reach)
}

/// [`leg_keeps_clear`] without its shortcut for far solids.
fn near_leg_keeps_clear(a: Vec3, b: Vec3, shape: &Shape, reach: Fixed) -> bool {
    if !keeps_clear(b, shape, reach) {
        return false;
    }
    match *shape {
        // The nearest pair of a leg and a box is an end of the leg (both clear) or a corner of
        // the box, unless the leg crosses the box itself.
        Shape::Solid(Solid::Box { min, max }) => {
            let raw_box = Shape::Solid(Solid::Box { min, max });
            let corner = |x: Fixed, z: Fixed| leg_clear_of_circle((raw(a.x), raw(a.z)), (raw(b.x), raw(b.z)), (raw(x), raw(z)), raw(reach)).unwrap_or(false);
            visible(a, b, &raw_box, Fixed::ZERO)
                && corner(min.x, min.z) && corner(min.x, max.z) && corner(max.x, min.z) && corner(max.x, max.z)
        }
        _ => visible(a, b, shape, reach),
    }
}

/// [`leg_keeps_clear`] both ways between two points that keep clear of `shape` ([`keeps_clear`])
/// themselves.
pub(crate) fn leg_between_keeps_clear(a: Vec3, b: Vec3, shape: &Shape, reach: Fixed) -> bool {
    match *shape {
        Shape::Solid(Solid::Sphere { centre, radius }) => {
            leg_clear_of_circle((raw(a.x), raw(a.z)), (raw(b.x), raw(b.z)), (raw(centre.x), raw(centre.z)), raw(radius) + raw(reach)).unwrap_or(false)
        }
        // Exact arithmetic answers the same from either end.
        Shape::Solid(Solid::Box { .. }) => near_leg_keeps_clear(a, b, shape, reach),
        // An outline is tested at points along the leg, counted from its start.
        Shape::Ellipse(_) => leg_keeps_clear(a, b, shape, reach) && leg_keeps_clear(b, a, shape, reach),
    }
}

/// Stop a movement leg at its first obstacle contact. Existing overlaps are
/// handled by separation, which also lets ships leave a spawn or berth.
pub(crate) fn stop_at_solid(origin: Vec3, target: Vec3, solid: &Shape, radius: Fixed) -> Option<Vec3> {
    let contact_free = |end| clear(end, solid, radius) && visible(origin, end, solid, radius);
    if Leg::new(origin, target, radius).is_some_and(|leg| leg.far(solid))
        || !clear(origin, solid, radius)
        || contact_free(target)
    {
        return None;
    }
    let (mut before, mut after) = (Vec3 { y: target.y, ..origin }, target);
    // Use raw midpoint arithmetic so even long jumps cannot overflow. Keep
    // the last clear point within one fractional unit of contact.
    for _ in 0..32 {
        let halfway = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().midpoint(b.to_bits()));
        let mid = Vec3 { x: halfway(before.x, after.x), y: target.y, z: halfway(before.z, after.z) };
        if mid == before || mid == after {
            break;
        }
        if contact_free(mid) {
            before = mid;
        } else {
            after = mid;
        }
    }
    Some(before)
}

/// Whether a target is in the volume, physically clear and reached by a free
/// XZ leg. The origin itself need not be inside the volume or clear of solids.
pub(crate) fn legal_target(
    volume: &BoundaryVolume,
    origin: Vec3,
    target: Vec3,
    radius: Fixed,
    solids: &[Shape],
) -> bool {
    if radius < Fixed::ZERO || volume.check(target, false).outside {
        return false;
    }
    let checked = |solid: &Shape| clear(target, solid, radius) && visible(origin, target, solid, radius);
    match Leg::new(origin, target, radius) {
        Some(leg) => solids.iter().all(|solid| leg.far(solid) || checked(solid)),
        None => solids.iter().all(checked),
    }
}

/// A leg's XZ bounds and the actor's radius, raw, for [`Leg::far`].
struct Leg {
    lo: (i64, i64),
    hi: (i64, i64),
    radius: i64,
}

impl Leg {
    /// Raw values up to which the shortcut is taken: legs and radii within `SAFE`, solids
    /// within twice that. There none of the checked steps of `clear` and `visible` overflow.
    const SAFE: u64 = 1 << 59;

    /// `None` when the leg or the radius lies beyond [`Leg::SAFE`].
    fn new(a: Vec3, b: Vec3, radius: Fixed) -> Option<Leg> {
        let (ax, az, bx, bz) = (a.x.to_bits(), a.z.to_bits(), b.x.to_bits(), b.z.to_bits());
        if [ax, az, bx, bz, radius.to_bits()].iter().any(|v| v.unsigned_abs() > Self::SAFE) {
            return None;
        }
        Some(Leg { lo: (ax.min(bx), az.min(bz)), hi: (ax.max(bx), az.max(bz)), radius: radius.to_bits() + Fixed::ONE.to_bits() })
    }

    /// Whether `solid` lies beyond the radius and a unit from the whole leg along X or along
    /// Z: then `clear` holds at its end and `visible` along it (both strictly separated on that
    /// axis), so their answer is known without their arithmetic. False for a solid they would
    /// refuse as malformed, or beyond twice [`Leg::SAFE`].
    fn far(&self, shape: &Shape) -> bool {
        let big = |v: Fixed| v.to_bits().unsigned_abs() > 2 * Self::SAFE;
        let circle;
        let solid = match shape {
            Shape::Solid(solid) => solid,
            // Its bounding circle: the outline lies within it whatever its heading.
            Shape::Ellipse(ellipse) => {
                if ellipse.radii.0 <= Fixed::ZERO || ellipse.radii.1 <= Fixed::ZERO {
                    return false;
                }
                circle = Solid::Sphere { centre: ellipse.centre, radius: ellipse.bounding_radius() };
                &circle
            }
        };
        let (lo, hi) = match *solid {
            Solid::Sphere { centre, radius } => {
                if radius < Fixed::ZERO || radius.to_bits().unsigned_abs() > Self::SAFE || big(centre.x) || big(centre.z) {
                    return false;
                }
                let reach = radius.to_bits() + self.radius;
                ((centre.x.to_bits() - reach, centre.z.to_bits() - reach), (centre.x.to_bits() + reach, centre.z.to_bits() + reach))
            }
            Solid::Box { min, max } => {
                if min.x > max.x || min.z > max.z || [min.x, min.z, max.x, max.z].into_iter().any(big) {
                    return false;
                }
                ((min.x.to_bits() - self.radius, min.z.to_bits() - self.radius), (max.x.to_bits() + self.radius, max.z.to_bits() + self.radius))
            }
        };
        self.hi.0 < lo.0 || self.lo.0 > hi.0 || self.hi.1 < lo.1 || self.lo.1 > hi.1
    }
}

fn point(x: i128, z: i128, y: Fixed) -> Option<Vec3> {
    Some(Vec3 {
        x: Fixed::from_bits(i64::try_from(x).ok()?),
        y,
        z: Fixed::from_bits(i64::try_from(z).ok()?),
    })
}

fn candidates(
    volume: &BoundaryVolume,
    desired: Vec3,
    blocker: &Shape,
    expansion: Fixed,
) -> Vec<Vec3> {
    let mut out = Vec::new();
    let y = volume.check(desired, true).position.y;
    let blocker = match blocker {
        Shape::Solid(solid) => solid,
        Shape::Ellipse(ellipse) => return ellipse_candidates(desired, ellipse, expansion, y),
    };
    match *blocker {
        Solid::Sphere { centre, radius } => {
            if radius < Fixed::ZERO {
                return out;
            }
            let expanded = raw(radius) + raw(expansion);
            if !(0..=i128::from(i64::MAX)).contains(&expanded) {
                return out;
            }
            let (cx, cz) = (raw(centre.x), raw(centre.z));
            for (x, z) in [
                (cx - expanded, cz),
                (cx + expanded, cz),
                (cx, cz - expanded),
                (cx, cz + expanded),
            ] {
                if let Some(candidate) = point(x, z, y) {
                    out.push(candidate);
                }
            }
            let (lower, upper) = volume.comparison_limits();
            for (edge_x, edge_z) in [(lower.x, lower.z), (upper.x, upper.z)] {
                for (swapped, edge) in [(false, edge_x), (true, edge_z)] {
                    let delta = raw(edge) - if swapped { cz } else { cx };
                    if delta.unsigned_abs() > expanded as u128 {
                        continue;
                    }
                    let square = (expanded * expanded - delta * delta) as u128;
                    let floor = square.isqrt();
                    let ceil = floor + u128::from(floor * floor < square);
                    for sign in [-1_i128, 1] {
                        let offset = sign * ceil as i128;
                        let (x, z) = if swapped {
                            (cx + offset, raw(edge))
                        } else {
                            (raw(edge), cz + offset)
                        };
                        if let Some(candidate) = point(x, z, y) {
                            out.push(candidate);
                        }
                    }
                }
            }
        }
        Solid::Box { min, max } => {
            if min.x > max.x || min.z > max.z {
                return out;
            }
            let expansion = raw(expansion);
            let (lo_x, hi_x) = (raw(min.x) - expansion, raw(max.x) + expansion);
            let (lo_z, hi_z) = (raw(min.z) - expansion, raw(max.z) + expansion);
            let (x, z) = (
                raw(desired.x).clamp(lo_x, hi_x),
                raw(desired.z).clamp(lo_z, hi_z),
            );
            for (x, z) in [(lo_x, z), (hi_x, z), (x, lo_z), (x, hi_z)] {
                if let Some(candidate) = point(x, z, y) {
                    out.push(candidate);
                }
            }
        }
    }
    out
}

/// Contact candidates round an ellipse grown by `expansion` (and a hair, so that rounding
/// never leaves one inside): its four vertices and the point on the line from its centre
/// through `desired`.
fn ellipse_candidates(desired: Vec3, ellipse: &Ellipse, expansion: Fixed, y: Fixed) -> Vec<Vec3> {
    // The ends of the axes (where the contact distance is the semi-axis plus the expansion),
    // and `desired` pushed out along the centre line.
    let grown = ellipse.grown(expansion + HAIR);
    let one = raw(Fixed::ONE) as i64;
    let mut out: Vec<Vec3> = [(-one, 0), (one, 0), (0, -one), (0, one)].into_iter().filter_map(|u| grown.from_unit(u, y)).collect();
    let (dx, dz) = crate::spatial::push_from_ellipse(desired, expansion + HAIR, ellipse);
    if (dx, dz) != (Fixed::ZERO, Fixed::ZERO) {
        out.push(Vec3 { x: desired.x + dx, y, z: desired.z + dz });
    }
    out
}

/// How far beyond an ellipse's grown outline its contact candidates lie (2^-16 units).
const HAIR: Fixed = Fixed::from_bits(1 << 16);

/// Find a checked contact around one blocker. Candidate expansion uses the
/// physical blocker size, actor radius and caller-supplied steering margin;
/// validation always uses physical clearance only.
pub(crate) fn contact(
    volume: &BoundaryVolume,
    origin: Vec3,
    desired: Vec3,
    blocker: &Shape,
    radius: Fixed,
    margin: Fixed,
    solids: &[Shape],
) -> Option<Vec3> {
    if radius < Fixed::ZERO || margin < Fixed::ZERO {
        return None;
    }
    let expansion = raw(radius) + raw(margin);
    if expansion > i128::from(i64::MAX) {
        return None;
    }
    candidates(volume, desired, blocker, Fixed::from_bits(expansion as i64))
        .into_iter()
        .enumerate()
        .filter(|(_, candidate)| {
            legal_target(volume, origin, *candidate, radius, solids)
                && clear(*candidate, blocker, radius)
                && visible(origin, *candidate, blocker, radius)
        })
        .min_by_key(|(index, candidate)| {
            (
                distance(*candidate, desired),
                distance(*candidate, origin),
                *index,
            )
        })
        .map(|(_, candidate)| candidate)
}

#[cfg(test)]
#[path = "contact_tests.rs"]
mod tests;
