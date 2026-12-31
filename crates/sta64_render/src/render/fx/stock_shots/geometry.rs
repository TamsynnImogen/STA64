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

/// Where the straight course from `start` to `end` first meets `body`'s shield shape (its ellipsoid, the radii times
/// [`Body::shield_scale`]), coming from outside it. `None` from a start on or inside the shape, and on a course that
/// ends before it or passes it by.
pub fn shield_crossing(start: Vec3, end: Vec3, body: &Body) -> Option<Vec3> {
    if body.radius <= 0.0 {
        return None;
    }
    let (centre, rot, scale) = body.shield_frame();
    let scale = scale * body.shield_scale;
    // In the frame where the shape is the unit sphere: |p + t d| = 1 for the smaller t.
    let inverse = rot.inverse();
    let p = (inverse * (start - centre)) / scale;
    let d = (inverse * (end - start)) / scale;
    let (a, b, c) = (d.length_squared(), p.dot(d), p.length_squared() - 1.0);
    if c <= 0.0 || a <= f32::EPSILON {
        return None;
    }
    let root = b * b - a * c;
    if root < 0.0 {
        return None;
    }
    let t = (-b - root.sqrt()) / a;
    (0.0..=1.0).contains(&t).then(|| start + (end - start) * t)
}

/// Where a flying shot from `start` ends on `body`: at the hull node it is aimed at ([`beam_end`] with shields
/// ignored: the chosen hardpoint, the centre without one, a planet's sphere towards the start). With `stops_at_shield`
/// and a craft's shields up it ends sooner, where its course to that node meets the shield shape; a shot that starts
/// inside the shape, or whose course does not meet it, flies on to the node.
pub fn projectile_end(start: Vec3, body: &Body, stops_at_shield: bool) -> Vec3 {
    let node = beam_end(start, body, true);
    if stops_at_shield && body.shields_up && !body.planet {
        return shield_crossing(start, node, body).unwrap_or(node);
    }
    node
}

/// Where a shot that missed its hit roll is aimed: `centre` moved by `radius` across the line of fire from `start`,
/// in the direction `turn` (a share of a full turn about that line, 0 to 1). `None` when the start is on the centre.
pub fn miss_aim(start: Vec3, centre: Vec3, radius: f32, turn: f32) -> Option<Vec3> {
    let line = (centre - start).try_normalize()?;
    let across = Quat::from_axis_angle(line, turn * std::f32::consts::TAU) * line.any_orthonormal_vector();
    Some(centre + across * radius)
}

/// Where a beam that missed ends: the weapon's `range` from its `start` (its hardpoint, wherever the shooter has moved
/// it) along the direction it was fired in (read from the executable, static).
pub fn missed_beam_end(start: Vec3, course: Vec3, range: f32) -> Vec3 {
    start + course * range
}
