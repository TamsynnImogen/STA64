//! Where a map's sky model sits about the camera.
//!
//! The original draws the sky first with depth writes off, then the stars and the background objects over it
//! (read from the executable, static). The sky follows the camera, so its scale changes nothing in its own
//! picture, only what its depth can hide: here it is scaled until all of it lies beyond the starfield.
//! Within the sky, parts layer by depth; the stock files' blended parts lie inside their opaque ones.

use bevy::image::CompressedImageFormats;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use sta_sim::{SimEvent, present::{Arg, Presentation}};

use super::{BackgroundCube, Catalogue, Sky};
use crate::render::model_scene::{self, PartCache, SpawnCtx};
use crate::render::sprites::SpriteTables;
use crate::render::textures::{Loader, TextureCache};
use crate::sim_link::SimMsg;
use crate::shared::mounted::Mounted;
use sta_assets::model::Model;

/// A named SOD or six numbered textures (the stock Background loader,
/// executable, static). The point stars belong to a different sky entity.
pub(super) fn spawn_background(name: &str, catalogue: &mut Catalogue, ctx: &mut SpawnCtx) -> (Entity, String, bool) {
    let name = name.to_ascii_lowercase();
    let cube = name.ends_with(".sod").then(|| catalogue.model(ctx.textures.vfs, &name)).flatten();
    let size = cube.as_ref().map_or(1500.0, |(_, model)| scale(model));
    let sky = ctx.commands.spawn((
        Sky, BackgroundCube(name.clone()), Transform::from_scale(Vec3::splat(size)), Visibility::default(),
    )).id();
    if let Some((path, model)) = cube {
        ctx.model_key = format!("sky:{path}");
        ctx.textures.clamp_sky(true);
        model_scene::spawn(ctx, &model, sky);
        ctx.textures.clamp_sky(false);
        (sky, path, true)
    } else {
        let prefix = name.strip_suffix(".sod").unwrap_or(&name);
        let count = crate::render::space::sky_faces(ctx.commands, ctx.meshes, ctx.materials, &mut ctx.textures, prefix, sky);
        (sky, format!("{prefix} ({count}/6 faces)"), count > 0)
    }
}

/// Replace just the background cube when A2's script (or the Roots loader's `Map:loadStarfield`) requests new
/// geometry.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_script_background(
    mut events: MessageReader<SimMsg>,
    mut commands: Commands,
    mut catalogue: ResMut<Catalogue>,
    mut cache: ResMut<TextureCache>,
    mut parts: ResMut<PartCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    vfs: Res<Mounted>,
    tables: Res<SpriteTables>,
    device: Option<Res<RenderDevice>>,
    backgrounds: Query<(Entity, &BackgroundCube)>,
) {
    let name = events.read().filter_map(|SimMsg(event)| {
        let SimEvent::Present(Presentation::Call { name, args }) = event else { return None };
        match (name.as_str(), args.as_slice()) {
            ("A2.Starfield_Load_Background_Geometry", [Arg::Text(background)]) => Some(background),
            // The new-background form (the Roots loader's `Map:loadStarfield(model, odf)` with an ODF) loads
            // the same geometry; its ODF names the stars (`stars::apply_script_stars`).
            ("A2.Starfield_Load_New_Background_Geometry", [Arg::Text(background), Arg::Text(_)]) => Some(background),
            _ => None,
        }
    }).last();
    let Some(name) = name.filter(|name| !name.is_empty()) else { return };
    if backgrounds.iter().any(|(_, current)| current.0.eq_ignore_ascii_case(name)) {
        return;
    }

    let formats = device.as_ref().map_or(CompressedImageFormats::NONE, |d| CompressedImageFormats::from_features(d.features()));
    let (replacement, _, loaded) = spawn_background(name, &mut catalogue, &mut SpawnCtx {
        commands: &mut commands,
        meshes: &mut meshes,
        materials: &mut materials,
        textures: Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats },
        team: Color::WHITE,
        borg: false,
        sprites: &tables.0,
        damage: crate::render::model_scene::DamageNodes::LeftOut,
        normal_maps: false,
        parts: Some(&mut parts),
        model_key: String::new(),
        unlit: true,
        scale: 1.0,
        diffuse_tint: false,
    });
    if loaded {
        for (previous, _) in &backgrounds {
            commands.entity(previous).despawn();
        }
    } else {
        // Keep the map's sky when the requested art is absent from this mount.
        commands.entity(replacement).despawn();
    }
}

/// The radius of the starfield's sphere.
pub(super) const STARFIELD_RADIUS: f32 = 100_000.0;
/// How near the camera the sky's nearest surface comes. Parts may lie past the cameras' far plane: the
/// projection has none and the frustum culling does not test it.
const NEAREST: f32 = 150_000.0;

/// The scale that puts the nearest surface of a sky model, whose origin is the camera, at [`NEAREST`].
pub(super) fn scale(model: &Model) -> f32 {
    let mut near = f32::MAX;
    for (i, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh() else { continue };
        let to_model = model.model_transform(i);
        let at: Vec<Vec3> = mesh.positions.iter().map(|&p| Vec3::from(to_model.transform_point(p))).collect();
        for face in mesh.groups.iter().flat_map(|g| &g.faces) {
            let [Some(&a), Some(&b), Some(&c)] = face.map(|(p, _)| at.get(p as usize)) else { continue };
            near = near.min(distance_to_triangle(a, b, c));
        }
    }
    // No face, or one through the camera: nothing to measure by.
    if near > 0.0 && near < f32::MAX { NEAREST / near } else { 1.0 }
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
