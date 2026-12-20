//! Deterministic three-dimensional motion and stock shield contacts for ordnance.

use sta_content::def::ShieldGeometry;
use sta_core::{Fixed, Vec3};

use crate::world::Entity;

pub(crate) fn difference(to: Vec3, from: Vec3) -> Vec3 {
    let sub = |a: Fixed, b: Fixed| Fixed::from_bits(a.to_bits().saturating_sub(b.to_bits()));
    Vec3 { x: sub(to.x, from.x), y: sub(to.y, from.y), z: sub(to.z, from.z) }
}

pub(crate) fn length(v: Vec3) -> Fixed {
    let sum = [v.x, v.y, v.z].into_iter()
        .map(|axis| u128::from(axis.to_bits().unsigned_abs()).pow(2))
        .fold(0, u128::saturating_add);
    Fixed::from_bits(i64::try_from(sum.isqrt()).unwrap_or(i64::MAX))
}

pub(crate) fn direction(v: Vec3, len: Fixed) -> Vec3 {
    Vec3 { x: v.x / len, y: v.y / len, z: v.z / len }
}

pub(crate) fn dot(a: Vec3, b: Vec3) -> Fixed {
    a.x * b.x + a.y * b.y + a.z * b.z
}

pub(super) fn sphere_blocks_segment(start: Vec3, end: Vec3, centre: Vec3, radius: Fixed) -> bool {
    let toward = difference(end, start);
    let span = length(toward);
    let centre = difference(centre, start);
    if span == Fixed::ZERO {
        return length(centre) < radius;
    }
    let ray = direction(toward, span);
    let nearest = travel(ray, dot(ray, centre).clamp(Fixed::ZERO, span));
    length(difference(centre, nearest)) < radius
}

/// Apply the steering limit to the total angle toward the aim in three dimensions.
pub(crate) fn steer(heading: Vec3, aim: Vec3, limit: Fixed) -> Vec3 {
    let (cos, sin) = crate::kinematics::rotate_by((Fixed::ONE, Fixed::ZERO), limit);
    let alignment = dot(heading, aim).clamp(-Fixed::ONE, Fixed::ONE);
    if alignment >= cos {
        return aim;
    }
    let side = Vec3 {
        x: aim.x - heading.x * alignment,
        y: aim.y - heading.y * alignment,
        z: aim.z - heading.z * alignment,
    };
    let sideways = length(side);
    let perpendicular = if sideways > Fixed::ZERO {
        direction(side, sideways)
    } else {
        let side = if heading.x.abs() < Fixed::from_f64(0.9) {
            Vec3 { x: Fixed::ZERO, y: heading.z, z: -heading.y }
        } else {
            Vec3 { x: -heading.z, y: Fixed::ZERO, z: heading.x }
        };
        direction(side, length(side))
    };
    let turned = Vec3 {
        x: heading.x * cos + perpendicular.x * sin,
        y: heading.y * cos + perpendicular.y * sin,
        z: heading.z * cos + perpendicular.z * sin,
    };
    direction(turned, length(turned))
}

/// The shield ellipsoid ordnance hits on `def`: Armada I and stock Armada II only. The Fleet
/// Operations profiles load the ellipsoid for station collision, but their shots keep the
/// rule they had (whether their hook changes shield hits is not established).
pub(crate) fn shield_hit_shape(db: &sta_content::ContentDb, def: sta_core::ContentKey) -> Option<ShieldGeometry> {
    matches!(db.profile(), sta_content::Profile::Sta1Classic | sta_content::Profile::Sta2Classic)
        .then(|| db.unit(def).and_then(|d| d.shield_geometry))
        .flatten()
}

pub(crate) fn max_axis(axes: Vec3) -> Fixed {
    axes.x.max(axes.y).max(axes.z)
}

pub(crate) fn shield_entry(at: Vec3, shift: Vec3, target: &Entity, shield: ShieldGeometry) -> Option<Vec3> {
    let (x, z) = target.heading;
    let to_local = |world| match target.a1_flight {
        Some(flight) => {
            let [x, y, z] = crate::kinematics::a1::flight::axes(target.heading, flight.pitch, flight.bank);
            Vec3 { x: dot(world, x), y: dot(world, y), z: dot(world, z) }
        }
        None => crate::group::rotate_offset(world, (-x, z)),
    };
    let local = to_local(difference(at, target.pos));
    let start = difference(local, shield.centre);
    let ray = to_local(shift);
    let end = Vec3 { x: start.x + ray.x, y: start.y + ray.y, z: start.z + ray.z };
    let part = segment_ellipsoid_entry(start, end, shield.axes)?;
    let hit = travel(shift, part);
    Some(Vec3 { x: at.x + hit.x, y: at.y + hit.y, z: at.z + hit.z })
}

/// Intersect a segment with the entering surface. Clip to the axis-aligned
/// box first so fixed-point sphere coordinates stay within [-1, 1].
fn segment_ellipsoid_entry(start: Vec3, end: Vec3, axes: Vec3) -> Option<Fixed> {
    if start == end {
        return None;
    }
    let spans = [(start.x, end.x, axes.x), (start.y, end.y, axes.y), (start.z, end.z, axes.z)]
        .map(|(a, b, r)| [a, b, r].map(|v| i128::from(v.to_bits())));
    let mut lo = 0i128;
    let mut hi = i128::from(Fixed::ONE.to_bits());
    for [a, b, r] in spans {
        if r <= 0 || a.min(b) > r || a.max(b) < -r {
            return None;
        }
        if a.abs() > r {
            lo = lo.max(((a.clamp(-r, r) - a) << 32) / (b - a));
        }
        if b.abs() > r {
            hi = hi.min(((b.clamp(-r, r) - a) << 32) / (b - a));
        }
    }
    if lo > hi {
        return None;
    }
    let normalize = |part: i128| {
        let [x, y, z] = spans.map(|[a, b, r]| {
            let v = a + (((b - a) * part) >> 32);
            Fixed::from_bits(((v.clamp(-r, r) << 32) / r) as i64)
        });
        Vec3 { x, y, z }
    };
    let a = normalize(lo);
    let delta = difference(normalize(hi), a);
    let span = length(delta);
    let origin_sq = dot(a, a);
    if span == Fixed::ZERO {
        return (lo == hi && origin_sq == Fixed::ONE).then(|| Fixed::from_bits(lo as i64));
    }
    let approach = -dot(a, direction(delta, span));
    let discriminant = Fixed::ONE - origin_sq + approach * approach;
    if discriminant < Fixed::ZERO {
        return None;
    }
    let entry = approach - discriminant.sqrt();
    if entry < Fixed::ZERO || entry > span {
        return None;
    }
    let lo = Fixed::from_bits(lo as i64);
    let hi = Fixed::from_bits(hi as i64);
    Some(lo + (hi - lo) * (entry / span))
}

pub(crate) fn travel(heading: Vec3, distance: Fixed) -> Vec3 {
    Vec3 { x: heading.x * distance, y: heading.y * distance, z: heading.z * distance }
}

#[cfg(test)]
mod shield_hit_tests {
    use sta_content::{ContentDb, Profile, UnitDef, def::ShieldGeometry};
    use sta_core::{Fixed, Vec3};

    /// Shots and mines hit the shield ellipsoid in Armada I and stock Armada II only: the Fleet
    /// Operations profiles load it for station collision, and their hits keep their rule.
    #[test]
    fn only_armada_one_and_stock_armada_two_shots_hit_the_shield_ellipsoid() {
        let shield = ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([120.0, 40.0, 90.0]) };
        for (profile, hits) in [
            (Profile::Sta1Classic, true),
            (Profile::Sta2Classic, true),
            (Profile::Fo3, false),
            (Profile::FleetOps4, false),
            (Profile::Fo4, false),
            (Profile::Native, false),
        ] {
            let mut unit = UnitDef::new("fx_station", "starbase");
            unit.radius = Fixed::from_int(100);
            unit.shield_geometry = Some(shield);
            let db = ContentDb::builder().profile(profile).unit(unit).build().unwrap();
            let key = db.key("fx_station").unwrap();
            assert_eq!(super::shield_hit_shape(&db, key), hits.then_some(shield), "{profile:?}");
        }
    }
}
