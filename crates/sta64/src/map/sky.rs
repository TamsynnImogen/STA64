//! Where a map's sky model sits about the camera.
//!
//! The original draws the sky first with depth writes off, then the stars and the background objects over it
//! (read from the executable, static). The sky follows the camera, so its scale changes nothing in its own
//! picture, only what its depth can hide: here it is scaled until all of it lies beyond the starfield.
//! Within the sky, parts layer by depth; the stock files' blended parts lie inside their opaque ones.

use bevy::math::Vec3;
use sta_assets::model::Model;

/// The radius of the starfield's sphere.
pub(super) const STARFIELD_RADIUS: f32 = 100_000.0;
/// How near the camera the sky's nearest surface comes.
const NEAREST: f32 = 150_000.0;
/// Inside the cameras' far plane.
const FARTHEST: f32 = 390_000.0;

/// The scale of a sky model whose origin is the camera: its nearest surface at [`NEAREST`], but its farthest
/// vertex no farther than [`FARTHEST`].
pub(super) fn scale(model: &Model) -> f32 {
    let (mut near, mut far) = (f32::MAX, 0.0f32);
    for (i, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh() else { continue };
        let to_model = model.model_transform(i);
        let at: Vec<Vec3> = mesh.positions.iter().map(|&p| Vec3::from(to_model.transform_point(p))).collect();
        for face in mesh.groups.iter().flat_map(|g| &g.faces) {
            let [Some(&a), Some(&b), Some(&c)] = face.map(|(p, _)| at.get(p as usize)) else { continue };
            near = near.min(distance_to_triangle(a, b, c));
            far = far.max(a.length()).max(b.length()).max(c.length());
        }
    }
    if far <= 0.0 {
        return 1.0;
    }
    (NEAREST / near).min(FARTHEST / far)
}

/// The distance from the origin to the triangle: to its plane where the origin's foot is inside it, else to
/// the nearest edge.
fn distance_to_triangle(a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let normal = (b - a).cross(c - a);
    let edges = [(a, b), (b, c), (c, a)];
    // The foot is inside when the origin is on the inner side of every edge.
    if normal.length_squared() > 0.0 && edges.iter().all(|&(p, q)| (q - p).cross(-p).dot(normal) >= 0.0) {
        return a.dot(normal.normalize()).abs();
    }
    edges
        .iter()
        .map(|&(p, q)| {
            let along = q - p;
            let t = (-p.dot(along) / along.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
            (p + along * t).length()
        })
        .fold(f32::MAX, f32::min)
}

#[cfg(test)]
mod tests;
