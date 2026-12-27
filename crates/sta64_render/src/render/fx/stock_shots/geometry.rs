//! The corners of ribbons and squares, a beam's drawn segment, and where a beam ends on its target.

use bevy::prelude::*;

use crate::render::fx::impacts::{ShieldHull, shield_ellipsoid, shield_ellipsoid_at_rotation};

// ---------------------------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------------------------

/// The corners of a ribbon from `a` to `b`: a + s, b + s, b - s, a - s, with s the half width along
/// normalize((a - eye) x (b - eye)). Texture u runs from a to b, v across (0 on the + s side).
pub fn ribbon_corners(eye: Vec3, a: Vec3, b: Vec3, width: f32) -> [Vec3; 4] {
    let side = (a - eye).cross(b - eye).try_normalize().unwrap_or_else(|| (b - a).try_normalize().unwrap_or(Vec3::X).any_orthonormal_vector());
    let s = side * (width * 0.5);
    [a + s, b + s, b - s, a - s]
}

/// A screen-aligned square about `c`, half size `half`: the corners top left, top right, bottom right,
/// bottom left of the view, never rotated.
pub fn billboard_corners(c: Vec3, right: Vec3, up: Vec3, half: f32) -> [Vec3; 4] {
    let (r, u) = (right * half, up * half);
    [c - r + u, c + r + u, c + r - u, c - r - u]
}

/// A pulse's streak: its end at the head and its other end back along the path, min(length, distance
/// flown from the muzzle) long. Returns `(head, tail)`.
pub fn streak_ends(muzzle: Vec3, dir: Vec3, head: Vec3, length: f32) -> (Vec3, Vec3) {
    let flown = (head - muzzle).dot(dir).max(0.0);
    (head, head - dir * length.min(flown))
}

/// The beam's two ends at `age` of `life` ticks, from the full `start` and `end`: the end grows out of
/// the start over the first `travel` of the life, the start retracts into the end over the last.
pub fn beam_segment(start: Vec3, end: Vec3, age: f32, life: f32, travel: f32) -> (Vec3, Vec3) {
    let f = if life > 0.0 { ((life - age) / life).clamp(0.0, 1.0) } else { 0.0 };
    let (mut a, mut b) = (start, end);
    if travel > 0.0 {
        if f > 1.0 - travel {
            b = a + (end - a) * ((1.0 - f) / travel);
        }
        if f < travel {
            a = b + (a - b) * (f / travel);
        }
    }
    (a, b)
}

// ---------------------------------------------------------------------------------------------
// Where a beam ends
// ---------------------------------------------------------------------------------------------

/// The target as a beam sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub centre: Vec3,
    /// Unit heading in render space, the shield ellipsoid's long axis.
    pub heading: Vec3,
    /// Full model orientation for an Armada I craft in three-dimensional combat.
    pub a1_rotation: Option<Quat>,
    /// Selection radius for planets and for craft whose model is unavailable.
    pub radius: f32,
    pub shield_hull: Option<ShieldHull>,
    pub shields_up: bool,
    pub planet: bool,
    /// The chosen hull hardpoint, where the model has it.
    pub hardpoint: Option<Vec3>,
    /// The factor on the shield ellipsoid's radii where a beam ends on it: Roots' `shieldScale`, else 1
    /// ([`crate::render::fx::stock_shield_hits::shield_collision_scale`]).
    pub shield_scale: f32,
}

impl Body {
    /// A bare point (a shot at a place): the beam ends there.
    pub fn point(at: Vec3) -> Body {
        Body { centre: at, heading: Vec3::NEG_Z, a1_rotation: None, radius: 0.0, shield_hull: None, shields_up: false, planet: false, hardpoint: None, shield_scale: 1.0 }
    }

    pub(in crate::render::fx) fn shield_frame(&self) -> (Vec3, Quat, Vec3) {
        if let Some(rotation) = self.a1_rotation {
            return shield_ellipsoid_at_rotation(self.centre, rotation, self.radius, self.shield_hull);
        }
        shield_ellipsoid(self.centre, self.heading, self.radius, self.shield_hull)
    }
}

/// Where a beam from `start` ends on `body` (measured): a planet's bounding sphere towards the muzzle;
/// a craft with shields up and ordnance that does not ignore shields, the shield ellipsoid (the shield
/// hit's, INTERIM); else the chosen hardpoint, the centre without one.
pub fn beam_end(start: Vec3, body: &Body, ignore_shield: bool) -> Vec3 {
    if body.planet {
        return body.centre + (start - body.centre).try_normalize().unwrap_or(Vec3::Y) * body.radius;
    }
    if body.shields_up && !ignore_shield && body.radius > 0.0 {
        let (centre, rot, scale) = body.shield_frame();
        let scale = scale * body.shield_scale;
        // On the line to the centre the hit is the ellipsoid's surface point in the direction of the start.
        let p = (rot.inverse() * (start - centre)) / scale;
        let n = p.length();
        // A muzzle inside the ellipsoid has nothing to cross: the beam is as short as it can be.
        return if n <= 1.0 { start } else { centre + rot * (p / n * scale) };
    }
    body.hardpoint.unwrap_or(body.centre)
}

/// First intersection of the incoming trajectory with the displayed shield.
/// Work in the unit sphere, measuring from the closest point on the line to
/// avoid subtracting two large squared distances for distant shots.
pub(super) fn shield_contact(body: &Body, from: Vec3, flight: Vec3) -> Option<Vec3> {
    if body.planet {
        return None;
    }
    let (centre, rot, axes) = body.shield_frame();
    let axes = axes * body.shield_scale;
    if !axes.is_finite() || axes.min_element() <= 0.0 {
        return None;
    }
    let p = (rot.inverse() * (from - centre)) / axes;
    let d = ((rot.inverse() * flight) / axes).try_normalize()?;
    let along = -p.dot(d);
    let closest = p + along * d;
    let half = (1.0 - closest.length_squared()).sqrt();
    if along >= half {
        Some(centre + rot * ((closest - half * d) * axes))
    } else {
        None
    }
}
