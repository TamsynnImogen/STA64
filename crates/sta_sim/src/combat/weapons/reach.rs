//! How far a weapon reaches: distances on the plane and in space, with or without the two radii.

use super::*;
use crate::avoid::object_centre;

/// The XZ-plane direction from `from` to `to`, normalised, and the distance.
pub(crate) fn flat(from: Vec3, to: Vec3) -> ((Fixed, Fixed), Fixed) {
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let d = (dx * dx + dz * dz).sqrt();
    if d == Fixed::ZERO {
        ((Fixed::ZERO, Fixed::ZERO), d)
    } else {
        ((dx / d, dz / d), d)
    }
}

/// What a weapon's reach against unit `t` adds to its range, for shooter `u`: under
/// `fire_reach_radii` both class radii ([`sta_content::UnitDef::class_radius`]), otherwise nothing.
fn reach_radii(db: &ContentDb, u: ContentKey, t: ContentKey) -> Fixed {
    if !db.features().fire_reach_radii {
        return Fixed::ZERO;
    }
    let radius = |key| db.unit(key).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius).max(Fixed::ZERO);
    radius(u) + radius(t)
}

/// The gap in 3D between the bounding spheres of `a` and `b`, below zero when they overlap: the distance between
/// where the engine keeps them ([`object_centre`]) less both class radii.
pub(crate) fn sphere_gap(db: &ContentDb, a: &Entity, b: &Entity) -> Fixed {
    let radius = |e: &Entity| db.unit(e.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
    let distance = squared_3d(object_centre(db, a), object_centre(db, b)).isqrt().min(i128::from(i64::MAX));
    Fixed::from_bits(distance as i64) - radius(a) - radius(b)
}

/// Whether unit `t` is within `range` of shooter `u`. Under `fire_reach_radii` (the Armada II
/// family, #883): the 3D distance between the two [`object_centre`]s against range plus both class radii (measured on
/// stock Armada II with parked shooters at stepped distances against a small and a large
/// target and with a small and a large shooter; the test itself read from the executables,
/// static). Otherwise `flat` decides, centre to centre on the map plane.
pub(crate) fn in_fire_reach(db: &ContentDb, u: &Entity, t: &Entity, range: Fixed) -> bool {
    if db.features().fire_reach_radii {
        in_radii_reach(db, (u.def, object_centre(db, u)), (t.def, object_centre(db, t)), range)
    } else {
        flat(u.pos, t.pos).1 <= range
    }
}

/// [`in_fire_reach`] under `fire_reach_radii`, for the classes and centres of the shooter and its target.
pub(crate) fn in_radii_reach(db: &ContentDb, u: (ContentKey, Vec3), t: (ContentKey, Vec3), range: Fixed) -> bool {
    within_3d(u.1, t.1, range + reach_radii(db, u.0, t.0))
}

/// Whether `b` lies within `reach` of `a` in 3D ([`squared_3d`]).
pub(crate) fn within_3d(a: Vec3, b: Vec3, reach: Fixed) -> bool {
    if reach < Fixed::ZERO {
        return false;
    }
    let r = i128::from(reach.to_bits());
    squared_3d(a, b) <= r * r
}

/// The squared distance between `a` and `b` in 3D, in raw units: a wide integer, so far points cannot wrap.
pub(crate) fn squared_3d(a: Vec3, b: Vec3) -> i128 {
    let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
    let (dx, dy, dz) = (d(a.x, b.x), d(a.y, b.y), d(a.z, b.z));
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)).saturating_add(dz.saturating_mul(dz))
}
