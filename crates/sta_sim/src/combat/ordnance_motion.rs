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

/// The shield a shot meets on a craft: the fitted ellipsoid and, under Roots, the factor its
/// collision test puts on it ([`sta_content::UnitDef::shield_contact_scale`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ShieldHitShape {
    pub(crate) shield: ShieldGeometry,
    pub(crate) scale: Option<Fixed>,
}

impl ShieldHitShape {
    /// The ellipsoid the contact test uses: under a scale `s`, radii `s` times the fitted ones about
    /// `s` times its centre (the Roots engine scales the whole test frame; read from the executable,
    /// static).
    pub(crate) fn test(self) -> ShieldGeometry {
        let Some(s) = self.scale else { return self.shield };
        let times = |v: Vec3| [v.x, v.y, v.z].map(|axis| {
            let product = (i128::from(axis.to_bits()) * i128::from(s.to_bits())) >> 32;
            Fixed::from_bits(product.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
        });
        let [cx, cy, cz] = times(self.shield.centre);
        let [ax, ay, az] = times(self.shield.axes);
        ShieldGeometry { centre: Vec3 { x: cx, y: cy, z: cz }, axes: Vec3 { x: ax, y: ay, z: az } }
    }
}

/// The shield ellipsoid ordnance hits on `def`, scaled by `shieldScale` under Roots; none where shots do not
/// stop at the shield.
pub(crate) fn shield_hit_shape(db: &sta_content::ContentDb, def: sta_core::ContentKey) -> Option<ShieldHitShape> {
    use sta_content::Profile;
    let profile = db.profile();
    match profile {
        // Read from the executables, static; the Fleet Operations hooks leave the engine's test alone.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {}
        // Ours: a shot flies to its aim.
        Profile::Native => return None,
    }
    let unit = db.unit(def)?;
    Some(ShieldHitShape { shield: unit.shield_geometry?, scale: unit.shield_contact_scale(profile) })
}

pub(crate) fn max_axis(axes: Vec3) -> Fixed {
    axes.x.max(axes.y).max(axes.z)
}

/// Where a shot moving by `shift` from `at` this step enters `target`'s shield, if it does. The
/// contact is found on the test ellipsoid ([`ShieldHitShape::test`]) and placed at the same point
/// of the scaled radii about the fitted centre, so a scaled shield moves it by (1 - s) times the
/// centre (read from the executable, static).
pub(crate) fn shield_entry(at: Vec3, shift: Vec3, target: &Entity, shape: ShieldHitShape) -> Option<Vec3> {
    let (x, z) = target.heading;
    let axes = target.a1_flight.map(|flight| crate::kinematics::a1::flight::axes(target.heading, flight.pitch, flight.bank));
    let to_local = |world| match axes {
        Some([x, y, z]) => Vec3 { x: dot(world, x), y: dot(world, y), z: dot(world, z) },
        None => crate::group::rotate_offset(world, (-x, z)),
    };
    let shield = shape.test();
    let local = to_local(difference(at, target.pos));
    let start = difference(local, shield.centre);
    let ray = to_local(shift);
    let end = Vec3 { x: start.x + ray.x, y: start.y + ray.y, z: start.z + ray.z };
    let part = segment_ellipsoid_entry(start, end, shield.axes)?;
    let hit = travel(shift, part);
    let hit = Vec3 { x: at.x + hit.x, y: at.y + hit.y, z: at.z + hit.z };
    let placed = difference(shape.shield.centre, shield.centre);
    if placed == Vec3::ZERO {
        return Some(hit);
    }
    let placed = match axes {
        Some(axes) => crate::kinematics::a1::flight::transform(axes, placed),
        None => crate::group::rotate_offset(placed, target.heading),
    };
    Some(Vec3 { x: hit.x + placed.x, y: hit.y + placed.y, z: hit.z + placed.z })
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

    /// Shots meet the shield ellipsoid in Armada I and every Armada II game (the Fleet Operations
    /// hooks keep the engine's test); Native keeps its own rule. Only Roots scales it.
    #[test]
    fn shots_meet_the_shield_ellipsoid_in_armada_one_and_every_armada_two_game() {
        let shield = ShieldGeometry { centre: Vec3::ZERO, axes: Vec3::from_f32([120.0, 40.0, 90.0]) };
        for (profile, hits, scale) in [
            (Profile::Sta1Classic, true, None),
            (Profile::Sta2Classic, true, None),
            (Profile::Fo3, true, None),
            (Profile::FleetOps4, true, None),
            (Profile::Fo4, true, Some(Fixed::from_f64(1.25))),
            (Profile::Native, false, None),
        ] {
            let mut unit = UnitDef::new("fx_station", "starbase");
            unit.radius = Fixed::from_int(100);
            unit.shield_geometry = Some(shield);
            unit.stats.shield_scale = Some(Fixed::from_f64(1.25));
            let db = ContentDb::builder().profile(profile).unit(unit).build().unwrap();
            let key = db.key("fx_station").unwrap();
            assert_eq!(super::shield_hit_shape(&db, key), hits.then_some(super::ShieldHitShape { shield, scale }), "{profile:?}");
        }
    }

    /// The scaled test ellipsoid: radii and centre times the scale, saturating.
    #[test]
    fn the_test_ellipsoid_scales_radii_and_centre() {
        let shield = ShieldGeometry { centre: Vec3::from_f32([0.0, 4.0, -8.0]), axes: Vec3::from_f32([20.0, 10.0, 30.0]) };
        let test = super::ShieldHitShape { shield, scale: Some(Fixed::from_int(2)) }.test();
        assert_eq!(test, ShieldGeometry { centre: Vec3::from_f32([0.0, 8.0, -16.0]), axes: Vec3::from_f32([40.0, 20.0, 60.0]) });
        assert_eq!(super::ShieldHitShape { shield, scale: None }.test(), shield);
        let huge = super::ShieldHitShape { shield, scale: Some(Fixed::from_bits(i64::MAX)) }.test();
        assert_eq!(huge.axes.x, Fixed::from_bits(i64::MAX));
    }
}
