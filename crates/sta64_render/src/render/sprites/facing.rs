//! What faces the camera faces the camera that draws it.
//!
//! The map has more than one 3D view: the map camera, the action window's camera, previews. A quad that
//! is turned to the camera on the CPU can only be turned to one of them. So the CPU lays every such quad
//! out for the map camera, as it always did, and says in the mesh how it is laid out; the vertex stage
//! (`facing.wesl`) keeps the CPU's positions in a view that agrees with them, which makes the map view's
//! picture the CPU's own, and lays the quad out again from its own view in any other.
//!
//! What "facing" means is the drawing's own rule, kept: a board is screen-aligned (its sides along the
//! view's right and up), a ribbon lies across the line from the eye to it.
//!
//! A mesh says it faces the camera by carrying a tangent, a normal and a second uv set; the tangent's w
//! is its [`Kind`](BOARD). Materials whose quads face the camera take [`vertex_shader`] as their vertex
//! stage: the sprite nodes' looks (`sprites::material`), the stock shots' material (`fx::stock_shots`)
//! and [`FacingMaterial`], the standard material with this stage (the particles). A mesh without a tangent goes through Bevy's own statements there.
//!
//! Culling: a board's box is flat in the map camera's plane, and another view may see the board where
//! that flat box is out of its sight. [`board_bounds`] gives a box that holds the board however it is
//! turned; `sprites::face_camera` keeps it on every board.

use bevy::asset::{AssetPath, embedded_asset};
use bevy::camera::primitives::Aabb;
use bevy::math::Vec3A;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use bevy::transform::TransformSystems;

/// Where the materials ask for the vertex stage (registered by [`FacingPlugin`]).
pub const SHADER: &str = "embedded://sta64_render/render/sprites/facing.wesl";

/// The tangent's w of an instance that is one board: the unit quad, turned on the CPU by
/// `sprites::face_camera`.
pub const BOARD: f32 = 1.0;
/// The tangent's w of a board's corner in a batch mesh: the tangent's xyz is the board's centre, the
/// second uv the corner's offset along the view's right and up.
pub const BATCH_BOARD: f32 = 2.0;
/// The tangent's w of a ribbon's corner in a batch mesh: the tangent's xyz is the end it belongs to, the
/// normal the ribbon's direction, the second uv's x the signed half width.
pub const RIBBON: f32 = 3.0;

/// The vertex stage of a material whose quads face the camera.
pub fn vertex_shader() -> ShaderRef {
    ShaderRef::Path(AssetPath::parse(SHADER).into_owned())
}

/// Bevy's standard material with the facing vertex stage and the stored blending (`stored_blend.rs`) and nothing else:
/// for a see-through drawing without a material of its own (the particles' batches, the warp flash). A mesh that does
/// not face the camera goes through Bevy's own vertex statements.
pub type FacingMaterial = ExtendedMaterial<StandardMaterial, ViewFacing>;

/// The extension of [`FacingMaterial`]: it binds nothing.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct ViewFacing {}

impl MaterialExtension for ViewFacing {
    /// The sprite nodes' fragment shader without its colour slots: Bevy's own, and the stored blending.
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse(super::material::SHADER).into_owned())
    }

    fn vertex_shader() -> ShaderRef {
        vertex_shader()
    }

    fn specialize(_pipeline: &MaterialExtensionPipeline, descriptor: &mut RenderPipelineDescriptor, _layout: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        keep_cpu_under_a_prepass(descriptor);
        if let Some(f) = descriptor.fragment.as_mut() {
            f.shader_defs.push("PLAIN_COLOUR".into());
        }
        crate::render::stored_blend::specialize(descriptor, key.mesh_key);
        Ok(())
    }
}

/// A cut-out or solid quad (one that writes depth) in a view with a depth prepass stays where the CPU laid it
/// out: the prepass keeps Bevy's own vertex stage, and a main pass that moved the quad would fail the depth test
/// against its own prepass wherever the two differ (the map camera turns a frame ahead of the CPU's layout).
pub fn keep_cpu_under_a_prepass(descriptor: &mut RenderPipelineDescriptor) {
    let writes_depth = descriptor.depth_stencil.as_ref().is_some_and(|d| d.depth_write_enabled == Some(true));
    if writes_depth && descriptor.vertex.shader_defs.contains(&"DEPTH_PREPASS".into()) {
        descriptor.vertex.shader_defs.push("FACING_CPU".into());
    }
}

/// Registers the vertex stage and [`FacingMaterial`]; added by every plugin whose material uses the stage.
pub struct FacingPlugin;

impl Plugin for FacingPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "facing.wesl");
        embedded_asset!(app, "sprite.wesl");
        app.add_plugins(MaterialPlugin::<FacingMaterial>::default()).add_systems(
            PostUpdate,
            super::keep_own_size.after(TransformSystems::Propagate).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
        );
    }
}

/// Adds [`FacingPlugin`] once.
pub fn register(app: &mut App) {
    if !app.is_plugin_added::<FacingPlugin>() {
        app.add_plugins(FacingPlugin);
    }
}

/// `quad` as a board: every vertex marked [`BOARD`]. The positions stay the flat quad's.
pub fn board(quad: Mesh) -> Mesh {
    let n = quad.count_vertices();
    quad.with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[0.0, 0.0, 0.0, BOARD]; n]).with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32, 0.0]; n])
}

/// The unit quad of a sprite node that faces the camera.
pub fn board_quad() -> Mesh {
    board(super::unit_quad())
}

/// The box, in the board's own frame, that holds the unit quad of a board of local `scale` however a
/// view turns it about its centre: a cube around the quad's diagonal.
pub fn board_bounds(scale: Vec3) -> Aabb {
    let r = 0.5 * scale.x.hypot(scale.y);
    let half = |s: f32| if s.abs() > f32::MIN_POSITIVE { r / s.abs() } else { 0.0 };
    Aabb { center: Vec3A::ZERO, half_extents: Vec3A::new(half(scale.x), half(scale.y), half(scale.z)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registered_shader_path_is_the_one_the_materials_ask_for() {
        let registered = bevy::asset::embedded_path!("src", "facing.wesl");
        assert_eq!(format!("embedded://{}", registered.to_string_lossy().replace('\\', "/")), SHADER);
    }

    #[test]
    fn a_board_keeps_the_flat_quad_and_says_what_it_is() {
        let flat = crate::render::sprites::unit_quad();
        let b = board_quad();
        assert_eq!(b.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| a.get_bytes().to_vec()), flat.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| a.get_bytes().to_vec()));
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(t)) = b.attribute(Mesh::ATTRIBUTE_TANGENT) else { panic!("no tangent") };
        assert!(t.iter().all(|t| t[3] == BOARD) && t.len() == 4);
        assert!(flat.attribute(Mesh::ATTRIBUTE_TANGENT).is_none(), "a flat sprite node is not turned");
    }

    /// Whatever way a view turns the board, its corners stay in the box (which the entity's scale stretches):
    /// turns at large, and the turns that point a corner straight along each axis.
    #[test]
    fn the_bounds_hold_the_board_in_every_direction() {
        for scale in [Vec3::new(12.0, 12.0, 1.0), Vec3::new(40.0, 3.0, 1.0), Vec3::new(-6.0, 9.0, 2.0), Vec3::new(0.0, 5.0, 1.0)] {
            let b = board_bounds(scale);
            let room = Vec3::from(b.half_extents) * scale.abs();
            for corner in [Vec3::new(0.5, 0.5, 0.0), Vec3::new(-0.5, 0.5, 0.0)] {
                let at = corner * scale;
                let turns = (0..64).map(|k| Quat::from_euler(EulerRot::YXZ, k as f32 * 0.7, k as f32 * 0.31, k as f32 * 1.3));
                for turn in turns.chain([Vec3::X, Vec3::Y, Vec3::Z].map(|axis| Quat::from_rotation_arc(at.normalize(), axis))) {
                    let p = (turn * at).abs();
                    // An axis the board has no size along stretches the box to nothing there.
                    let held = (0..3).all(|k| scale[k] == 0.0 || p[k] <= room[k] * 1.0001);
                    assert!(held, "{scale}: a corner at {p} is outside {room}");
                }
            }
        }
    }
}
