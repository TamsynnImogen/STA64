//! Hull lighting: ships, stations and the like drawn with STA64's hull shader
//! (`hulls.wesl`, ported from Armada II Refit's `render3d/mods/hulls/shaders/hulls.hlsl`)
//! in place of Bevy's PBR (docs/WORKPLAN.md, RND-06). The shader draws both render
//! profiles, Stock and Refit (`profile.rs`).
//!
//! `model_scene` builds every mesh part with a `StandardMaterial` and marks it
//! [`HullPart`]. [`apply`] gives each marked part a [`HullMaterial`] built from that
//! material (the texture, the normal map, the team colour, the cut-out) and keeps the
//! `StandardMaterial` handle, so [`HullLighting`] can switch back, for tests and the
//! bench's `std-hulls` variant. A part stays on Bevy's PBR when it
//! is not a hull's lit surface: unlit ones (skies, weapon and effect parts), M3D parts that carry a glow
//! or specular map, which the hull shader has no use for, and, under Refit's look, additive and blended groups.
//! The Stock look lights those groups as it lights the hull ([`HullBlend`]).
//!
//! The Refit profile's settings are Refit's `[Hulls]` defaults (`look.rs`): ambient (0.05, 0.05, 0.07),
//! specular 0.7 with exponent 24 (times the texture's brightness), rim (0.12, 0.14, 0.20)
//! with exponent 3, the Key x1.1, highlight knee 0.8, self-illumination 1.8; bump-mapped
//! hulls take the Borg profile (ambient (0.015, 0.018, 0.015), specular 0.15 with
//! exponent 64, rim (0.06, 0.13, 0.03), the Key x0.8), as stock goes by whether a mesh is
//! bump-mapped.
//!
//! The lights are the scene's directional lights, brightest first (the Key at full
//! colour, the others scaled by their illuminance over the Key's, as `rock.rs` does), written
//! into the hull materials only when they change. The eye is not a material value: the shader reads
//! the world position of the view being drawn from Bevy's view uniform, so a camera move rewrites
//! no material (#1251).
//!
//! A unit's cloak and build fade ([`fade`]) reach its hull-lit parts through a per-unit copy of each
//! material, drawn blended, whose opacity is read from one buffer all hull materials share: a fade
//! that changes every frame rewrites that buffer, not the materials.

use std::collections::HashMap;

mod emissive_bloom;
mod emissive_blur;
mod emissive_state;
pub(crate) mod fade;

use bevy::asset::{embedded_asset, AssetPath};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::storage::ShaderBuffer;
use bevy::shader::ShaderRef;

const AMBIENT: [f32; 3] = [0.05, 0.05, 0.07];
const SPEC: f32 = 0.7;
const SPEC_POW: f32 = 24.0;
const RIM: [f32; 3] = [0.12, 0.14, 0.20];
const RIM_POW: f32 = 3.0;
const SUN: f32 = 1.1;
const BORG_AMBIENT: [f32; 3] = [0.015, 0.018, 0.015];
const BORG_SPEC: f32 = 0.15;
const BORG_SPEC_POW: f32 = 64.0;
const BORG_RIM: [f32; 3] = [0.06, 0.13, 0.03];
const BORG_SUN: f32 = 0.8;
/// The Refit look's glow factor; the Stock look draws the glow at 1.0 (`stock::hulls::apply_material`).
const SELF_ILLUM: f32 = 1.8;
const KNEE: f32 = 0.8;
const BUMP: f32 = 1.0;
const REFIT_DIRS: usize = 4;
/// Directional lights the Armada I Stock shaders can draw together. Some
/// shipped maps author more than eight directional lights.
pub(super) const A1_STOCK_DIRS: usize = 16;
const DIRS: usize = A1_STOCK_DIRS;

/// The most points kept per hull part for the death sparks (see [`HullSample`]).
pub const HULL_SAMPLE_MAX: usize = 256;

/// A few of a hull part's vertices, in the part's own space, kept by the client in a form of its own: the part's mesh
/// is handed to the renderer (its vertex data lives in the render world only, #1426) and cannot be read at run time.
/// An even stride through the vertices, at most [`HULL_SAMPLE_MAX`]: a few KB per distinct part, shared by every copy
/// through the part cache, where keeping the meshes' main-world data would cost every hull its full vertex and index
/// buffers for the whole session.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct HullSample {
    /// The sampled vertices.
    pub points: std::sync::Arc<[[f32; 3]]>,
    /// How many vertices the part has in all (at least `points.len()`): a unit's parts are weighted by these, so that
    /// every vertex of the whole model is as likely as any other, however small the part.
    pub full: usize,
}

/// The sample of `positions`: all of them when there are few, else an even stride through them.
pub fn hull_sample(positions: &[[f32; 3]]) -> HullSample {
    let points = if positions.len() <= HULL_SAMPLE_MAX {
        positions.into()
    } else {
        (0..HULL_SAMPLE_MAX).map(|i| positions[i * positions.len() / HULL_SAMPLE_MAX]).collect()
    };
    HullSample { points, full: positions.len() }
}

/// The most triangles kept per hull part for the pieces that fly off a destroyed unit (see [`HullTriangles`]).
pub const HULL_TRIANGLES_MAX: usize = 256;

/// One triangle of a hull part, in the part's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullTriangle {
    pub positions: [[f32; 3]; 3],
    pub normals: [[f32; 3]; 3],
    pub uvs: [[f32; 2]; 3],
}

/// Some of a hull part's triangles, kept by the client in a form of its own for the pieces that fly off a destroyed
/// unit (#1433): the part's mesh is handed to the renderer and cannot be read at run time (#1426). An even stride
/// through the part's triangles, at most [`HULL_TRIANGLES_MAX`] (96 bytes each, so about 24 KB per distinct part at
/// most, shared by every copy through the part cache; the vertex sample of [`HullSample`] costs 3 KB).
#[derive(Component, Clone, Debug, PartialEq)]
pub struct HullTriangles(pub std::sync::Arc<[HullTriangle]>);

/// The kept triangles of a part's mesh, read off the local mesh before it is handed to the renderer. `None` for a mesh
/// without positions, normals, texture coordinates or triangles.
pub fn hull_triangles(mesh: &Mesh) -> Option<HullTriangles> {
    let positions = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let normals = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)?.as_float3()?;
    let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { return None };
    let corners: Vec<usize> = match mesh.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..positions.len()).collect(),
    };
    let total = corners.len() / 3;
    if total == 0 {
        return None;
    }
    let kept = total.min(HULL_TRIANGLES_MAX);
    let triangles: Vec<HullTriangle> = (0..kept)
        .filter_map(|k| {
            let t = k * total / kept;
            let c = [corners[3 * t], corners[3 * t + 1], corners[3 * t + 2]];
            Some(HullTriangle { positions: [*positions.get(c[0])?, *positions.get(c[1])?, *positions.get(c[2])?], normals: [*normals.get(c[0])?, *normals.get(c[1])?, *normals.get(c[2])?], uvs: [*uvs.get(c[0])?, *uvs.get(c[1])?, *uvs.get(c[2])?] })
        })
        .collect();
    (!triangles.is_empty()).then(|| HullTriangles(triangles.into()))
}

/// How a part's group is laid over the frame, by the blend its SOD group names. The Stock look lights an additive or
/// blended group like the rest of the model (lighting model 0 stays flat), and an additive one adds its whole colour
/// whatever the texture's alpha holds: measured on Armada II and the Roots engine; Armada I and Fleet Operations read
/// from the executables, static. `wormhole` blends by the texture's alpha and is lit like `alpha` (measured on
/// Armada I, Armada II and Roots). `translucent` covers by one half of the texture's alpha (measured on Armada I,
/// Armada II and Roots: a picture without alpha gives one half, alpha one half a quarter, alpha zero nothing) and `fog` by three
/// tenths of it (read from the executable, static). The names follow `materials.rs`, the engine's rarely used ones included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HullBlend {
    /// Opaque or cut out: every name that is no blend, and any name the engine does not know.
    #[default]
    Solid,
    Add,
    /// Covers by the texture's alpha.
    Alpha,
    /// Covers by one half of the texture's alpha.
    Half,
    /// Covers by three tenths of the texture's alpha.
    Fog,
}

impl HullBlend {
    /// The blend a SOD group names.
    pub fn from_name(blend: &str) -> HullBlend {
        match blend.to_ascii_lowercase().as_str() {
            "additive" | "add_nomipf" | "cloaked" => HullBlend::Add,
            "alpha" | "atmosphere" | "wormhole" | "alpha_nof" | "interface" | "font" | sta_assets::model::BLEND_TESTED => HullBlend::Alpha,
            "translucent" => HullBlend::Half,
            "fog" => HullBlend::Fog,
            _ => HullBlend::Solid,
        }
    }

    /// What `HullParams::nmod.y` holds for it.
    fn code(self) -> f32 {
        match self {
            HullBlend::Solid => 0.0,
            HullBlend::Add => 1.0,
            HullBlend::Alpha => 2.0,
            HullBlend::Half => 3.0,
            HullBlend::Fog => 4.0,
        }
    }
}

/// Marks a mesh part of a hull (set by `model_scene`), with what the material alone
/// does not say about it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct HullPart {
    /// The group has a SOD bump map that loaded (its mesh's own bump slot, or a texture found by the declared suffix):
    /// the Stock look draws it with relief, outside Armada I.
    pub mapped_bump: bool,
    /// The group's SOD mesh carries the bump flag (`sta_assets::model::Mesh::BUMP`), whether or not a map loaded or
    /// relief is drawn: the games named by `stock::hulls::bump_mesh_is_never_cut` do not cut such a mesh out.
    pub bump_flag: bool,
    /// The group's mesh glows (`Model::mesh_glows`): the diffuse texture's alpha marks the
    /// lit-from-within texels, on every group of the mesh.
    pub self_illum: bool,
    /// The group's mesh glows (`Model::mesh_glows`: the mesh flag or any group's material). Not drawn
    /// under Armada I, whose engine refuses the SOD versions that carry the flag (read from the executable, static).
    pub mesh_glow: bool,
    /// The group's SOD lighting material, for the Stock profile (`render/stock/hulls.rs`).
    pub stock: Option<crate::render::stock::hulls::StockLight>,
    /// The Stock look draws the group in the team colour and in none of its material's own colours
    /// (`render/stock/hulls.rs`): a `team*` material, the Borg glow family left out.
    pub team_face: bool,
    /// The group takes the owner's team colour (a `team*` material, the self-lit glow family included): out of sight
    /// its team colour is scaled by the ghost team factor ([`HullView::ghost_team`]).
    pub team: bool,
    /// The blend the group names; [`Self::drawn_blend`] says whether a material still draws it.
    pub blend: HullBlend,
    /// An additive group of an effect model (a model beam): on the hull look for its blend only, flat in its own colour.
    /// It is no hull: it casts no ship shadow.
    pub effect: bool,
    /// A blended group that also drops its texels under half alpha: a table entry of a model file before version 1.7
    /// whose blend factors are not both "one" (`sta_assets::model::BLEND_TESTED`; read from the executables, static).
    pub tested: bool,
}

impl HullPart {
    /// The part's blend as `m` draws it: solid when the material is not the group's additive or blended one (a
    /// replacement such as the moon shell's dark material).
    pub(crate) fn drawn_blend(&self, m: &StandardMaterial) -> HullBlend {
        match (m.alpha_mode, self.blend) {
            (AlphaMode::Add, HullBlend::Add) => HullBlend::Add,
            (AlphaMode::Blend, HullBlend::Alpha) => HullBlend::Alpha,
            (AlphaMode::Blend, HullBlend::Half) => HullBlend::Half,
            (AlphaMode::Blend, HullBlend::Fog) => HullBlend::Fog,
            _ => HullBlend::Solid,
        }
    }
}

impl HullPart {
    /// The part with team colours off: its team group is a plain group in its own material.
    fn without_team(self) -> HullPart {
        HullPart { team_face: false, team: false, ..self }
    }
}

/// Hull lighting on (the hull shader) or off (Bevy's PBR), for tests and the bench's `std-hulls` variant.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct HullLighting {
    pub on: bool,
}

impl Default for HullLighting {
    fn default() -> Self {
        HullLighting { on: true }
    }
}

#[derive(Clone, Copy, Default, ShaderType, Debug, PartialEq)]
pub struct HullParams {
    pub amb: Vec4,
    pub tint: Vec4,
    pub misc: Vec4,
    pub rim: Vec4,
    pub cut: Vec4,
    /// xy the flipbook's UV offset; z the factor on a team group out of sight; w a faded unit's slot in
    /// the shared fade buffer plus one (0: not faded; [`fade`]).
    pub uv: Vec4,
    pub dvec: [Vec4; DIRS],
    pub dcol: [Vec4; DIRS],
    /// The Key's shadow map (`shadows.rs`): world to u, v, depth along the Key.
    pub sh: [Vec4; 3],
    /// x 1 with a map; y one texel (u, v); z the depth bias; w how much of the Key a shadow takes.
    pub shp: Vec4,
    /// Stock profile (RND-24): the SOD lighting material (`mamb.w` 1 draws the group the
    /// stock way, 0 as Refit's look does).
    pub mamb: Vec4,
    /// Its diffuse colour; w 1 on a team face, whose diffuse colour is the team colour (`tint`).
    pub mdif: Vec4,
    pub mspc: Vec4,
    /// Specular and emissive maps (RND-38, `mapped.rs`): x 1 with a specular map, y 1 with an
    /// emissive map.
    pub map: Vec4,
    /// The highlight of a part with a specular map: colour and exponent (`mapped::highlight_params`).
    pub mhl: Vec4,
    /// Live weights for warp, impulse, shields, life support, sensors and weapons.
    pub emission_a: Vec4,
    /// Sensors/weapons in xy, additional warp/impulse bloom gain in zw.
    pub emission_b: Vec4,
    /// x the SOD lighting model of the part (Stock look), which picks how the nebula lights reach it; y the
    /// group's [`HullBlend`] (0 solid, 1 additive, 2 blended by the texture's alpha, 3 by one half of it, 4 by three tenths of it); z 1 on a part drawn with relief,
    /// which takes the lights alone, no ambient and no team colour, 2 the same with the [`NeutralLight`]; w the level-of-detail bias the texture is read
    /// with ([`HullView::texture_bias`]).
    pub nmod: Vec4,
    /// A faded unit's part ([`fade`]): its bounding box in its own space, which the cloak's ripple runs over
    /// (`fx/stock_cloak.rs`): xyz the corner with the lowest coordinates, w 1 once the box is known.
    pub bmin: Vec4,
    /// The box's size.
    pub bsize: Vec4,
    /// The game's ghost lighting material (#2244, `light.odf`): a mesh tagged for it out of sight is lit by these in
    /// place of `mamb`, `mdif` and `mspc`. `gamb.w` 1 when there is one (Stock look only), else 0.
    pub gamb: Vec4,
    pub gdif: Vec4,
    pub gspc: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[bind_group_data(HullKey)]
pub struct HullMaterial {
    #[uniform(0)]
    pub params: HullParams,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    pub normal: Option<Handle<Image>>,
    /// The Key's shadow map, read by `hulls.wesl` when `params.shp.x` says there is one.
    #[texture(5)]
    pub shadow: Option<Handle<Image>>,
    /// The specular map (RND-38): its RGB masks the highlight, read when `params.map.x` says there is one.
    #[texture(6)]
    #[sampler(7)]
    pub spec_map: Option<Handle<Image>>,
    /// The emissive map (RND-38), added after lighting when `params.map.y` says there is one. Its own
    /// sampler: the map's repeat sampler, whatever the specular binding holds.
    #[texture(8, dimension = "2d_array")]
    #[sampler(9)]
    pub emissive_map: Option<Handle<Image>>,
    /// The Stock look's nebula lights (`render/stock/nebula_light.rs`): one buffer every hull material
    /// binds, so a pulse rewrites the buffer and no material.
    #[storage(10, read_only)]
    pub nebula: Handle<ShaderBuffer>,
    /// The units' fades ([`fade`]): one buffer every hull material binds; a faded unit's copy of the
    /// material names its slot in `params.uv.w`.
    #[storage(11, read_only)]
    pub fades: Handle<ShaderBuffer>,
    /// The hull scars' spots (trial, `scars.rs`): one buffer every hull material binds.
    #[storage(12, read_only)]
    pub scars: Handle<ShaderBuffer>,
    pub double_sided: bool,
}

impl HullMaterial {
    /// Carry a part's specular and emissive maps (RND-38) into the material and its flags.
    pub fn set_maps(&mut self, maps: Option<&crate::render::mapped::HullMaps>, switches: crate::render::mapped::MapSwitches) {
        self.spec_map = maps.and_then(|m| m.specular.clone()).filter(|_| switches.specular);
        self.emissive_map = maps.and_then(|m| m.emissive.clone()).filter(|_| switches.emissive);
        self.params.map.x = u8::from(self.spec_map.is_some()) as f32;
        self.params.map.y = u8::from(self.emissive_map.is_some()) as f32;
    }

    fn emission_weights(gains: emissive_state::EmissiveGains) -> (Vec4, Vec4) {
        let [warp, impulse, shields, life, sensors, weapons] = gains.surface;
        let [warp_bloom, impulse_bloom] = gains.halo_boost;
        (Vec4::new(warp, impulse, shields, life), Vec4::new(sensors, weapons, warp_bloom, impulse_bloom))
    }
}

/// What a hull pipeline differs by.
#[repr(C)]
#[derive(Eq, PartialEq, Hash, Copy, Clone)]
pub struct HullKey {
    double_sided: bool,
    bitten: bool,
}

impl From<&HullMaterial> for HullKey {
    fn from(m: &HullMaterial) -> Self {
        HullKey { double_sided: m.double_sided, bitten: m.params.map.z > 0.5 }
    }
}

impl Material for HullMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/hulls.wesl").into_owned())
    }

    /// A cut-out part is a mask material, and its depth prepass runs a fragment shader with the same alpha
    /// test as the colour pass, so a texel the test rejects writes no depth. Bevy 0.20.1 gives a prepass
    /// pipeline a fragment stage only for a mask material that names a prepass fragment shader
    /// (`MAY_DISCARD` plus `get_shader(PrepassFragmentShader)`); an opaque part keeps the depth-only
    /// pipeline, so non-cut parts are drawn as before. That holds only while no camera has a normal,
    /// motion-vector or deferred prepass and no unclipped-depth emulation runs: otherwise Bevy uses this
    /// output-less shader for EVERY hull part and every hull's prepass pipeline breaks (none does today).
    /// The same pipeline serves Bevy's shadow depth pass, which no light enables; the ship shadows
    /// (`shadows.rs`) use their own caster material and are not cut-out.
    ///
    /// A unit's faded copy ([`fade`], a positive slot in `uv.w`) is drawn blended, its cut-out still discarded; a
    /// wave-lit unit's opaque copy (a negative slot) is drawn as the shared material is. An additive group stays
    /// additive while its unit fades: the fade scales the light it adds.
    fn alpha_mode(&self) -> AlphaMode {
        if self.params.nmod.y == HullBlend::Add.code() {
            AlphaMode::Add
        } else if self.params.nmod.y >= HullBlend::Alpha.code() || fade::blended(&self.params) {
            AlphaMode::Blend
        } else if self.params.cut.x > 0.5 || self.params.map.z > 0.5 {
            AlphaMode::Mask(0.5)
        } else {
            AlphaMode::Opaque
        }
    }

    fn prepass_fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/hulls_prepass.wesl").into_owned())
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.bitten && let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("SCAR_BITE".into());
        }
        // Forward defaults to Back, but Bevy's depth prepass defaults to None.
        // Match both passes: reflected hulls otherwise write occluding depth
        // for faces that their color pass culls.
        descriptor.primitive.cull_mode = if key.bind_group_data.double_sided { None } else { Some(Face::Back) };
        Ok(())
    }
}

/// The even light of STA64's own scenes without a map (the model viewer, the menu scene), in the Stock look: the scene's
/// ambient light there, on parts drawn with relief too, so that no side of a model is black. The original games have
/// neither scene (their menus open on pictures). A scene without a map that does not insert it has no ambient light.
/// A match never takes it: its map view spawns its lights (`MapLightSource`) when it opens and keeps them, whether or
/// not the map names any.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct NeutralLight(pub f32);

impl Default for NeutralLight {
    fn default() -> Self {
        NeutralLight(0.2)
    }
}

/// The scene's lights, as the shader takes them.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct HullView {
    dvec: [Vec4; DIRS],
    dcol: [Vec4; DIRS],
    /// The Stock look's lights: towards each, and the colour as the light's own
    /// (gamma-space) numbers, every light the map's own at full weight.
    sdvec: [Vec4; DIRS],
    sdcol: [Vec4; DIRS],
    sh: [Vec4; 3],
    shp: Vec4,
    /// The factor on a team group's colour while its model is out of sight (`None`: none), written into `uv.z`.
    ghost_team: Option<f32>,
    /// The lighting material a copy out of sight is drawn with (ambient, diffuse, specular; `None`: none), written
    /// into `gamb`, `gdif` and `gspc`.
    ghost_material: Option<[[f32; 3]; 3]>,
    shadow: Option<Handle<Image>>,
    /// Team colours are off (`render/team_colour_option.rs`): a team group is lit as a plain group.
    pub(crate) team_hidden: bool,
    /// The Stock profile draws hulls (RND-24) and the scene's ambient light colour.
    pub(crate) stock: bool,
    pub(crate) ambient: Vec3,
    /// `ambient` is the [`NeutralLight`] of a scene without a map, which reaches parts with relief too.
    neutral: bool,
    /// An Armada I install (`Sta1Classic`): more map lights, no mesh glow and no bump-map rules (its engine has
    /// neither).
    pub(crate) armada_one: bool,
    /// The level-of-detail bias of the Stock look's hull textures (`stock::hulls::texture_bias`).
    pub(crate) texture_bias: f32,
    /// A mesh with the bump flag is never cut out (`stock::hulls::bump_mesh_is_never_cut`).
    pub(crate) bump_uncut: bool,
    /// The shared nebula light buffer every hull material binds (`stock/nebula_light.rs`).
    pub(crate) nebula_buffer: Handle<ShaderBuffer>,
    /// The shared buffer of unit fades every hull material binds ([`fade`]).
    pub(crate) fade_buffer: Handle<ShaderBuffer>,
    /// The hull scars' buffer (trial).
    pub(crate) scar_buffer: Handle<ShaderBuffer>,
}

impl HullView {
    /// The view for the Stock look (tests).
    #[cfg(test)]
    pub(crate) fn set_stock(&mut self, on: bool) {
        self.stock = on;
    }

    /// The view of an Armada I install (tests).
    #[cfg(test)]
    pub(crate) fn set_armada_one(&mut self, on: bool) {
        self.armada_one = on;
    }

    /// The view of a game whose bump-flagged meshes are never cut out (tests).
    #[cfg(test)]
    pub(crate) fn set_bump_uncut(&mut self, on: bool) {
        self.bump_uncut = on;
    }

    /// The factor on a team group's colour out of sight (`render/fog_objects.rs`, #1790; `None`: none).
    pub fn ghost_team(&self) -> Option<f32> {
        self.ghost_team
    }

    /// Set [`Self::ghost_team`]; the materials take it with the next [`Self::write`].
    pub fn set_ghost_team(&mut self, factor: Option<f32>) {
        self.ghost_team = factor;
    }

    /// The lighting material a copy out of sight is drawn with (`render/fog_objects.rs`, #2244; `None`: none).
    pub fn ghost_material(&self) -> Option<[[f32; 3]; 3]> {
        self.ghost_material
    }

    /// Set [`Self::ghost_material`]; the materials take it with the next [`Self::write`].
    pub fn set_ghost_material(&mut self, material: Option<[[f32; 3]; 3]>) {
        self.ghost_material = material;
    }

    pub(crate) fn write(&self, p: &mut HullParams) {
        p.uv.z = self.ghost_team.unwrap_or(1.0);
        let [a, d, s] = self.ghost_material.unwrap_or_default();
        p.gamb = Vec3::from(a).extend(if self.ghost_material.is_some() { 1.0 } else { 0.0 });
        p.gdif = Vec3::from(d).extend(0.0);
        p.gspc = Vec3::from(s).extend(0.0);
        if p.mamb.w > 0.5 {
            p.amb = self.ambient.extend(p.amb.w);
        }
        if p.nmod.z > 0.5 {
            p.nmod.z = if self.neutral { 2.0 } else { 1.0 };
        }
        let stock = p.mamb.w > 0.5;
        p.dvec = if stock { self.sdvec } else { self.dvec };
        p.dcol = if stock { self.sdcol } else { self.dcol };
        p.sh = self.sh;
        p.shp = self.shp;
    }

    /// The Key's shadow map as `shadows.rs` fitted it this frame (RND-15).
    pub fn set_shadow(&mut self, key: &crate::render::shadows::KeyShadow) {
        self.sh = key.rows;
        // A texel, the depth bias of the hulls (half the gas's), and the whole Key taken.
        self.shp = Vec4::new(key.params.x, key.params.w, key.params.y * 0.5, 1.0);
        self.shadow = Some(key.image.clone());
    }
}

/// A part's hull material and the `StandardMaterial` it was built from. While the unit is faded,
/// `hull` is the unit's own copy ([`fade`]), so the systems that write a part's material write that.
#[derive(Component)]
pub struct HullSource {
    pub source: Handle<StandardMaterial>,
    pub(crate) hull: Handle<HullMaterial>,
    shown: bool,
}

impl HullSource {
    /// A converted hull part for ghost material integration tests without a GPU (for tests).
    pub fn test_source(source: Handle<StandardMaterial>) -> Self {
        Self { source, hull: Handle::default(), shown: true }
    }
}

/// The hull material made for each `StandardMaterial` (parts share materials).
#[derive(Resource, Default)]
pub(crate) struct HullMaterials(HashMap<AssetId<StandardMaterial>, (Handle<HullMaterial>, HullPart)>);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HullApply;

pub struct HullPlugin;

impl Plugin for HullPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "hulls.wesl");
        embedded_asset!(app, "hulls_prepass.wesl");
        app.add_plugins(crate::render::scars::ScarsPlugin);
        app.add_plugins(MaterialPlugin::<HullMaterial>::default())
            .init_resource::<HullLighting>()
            .init_resource::<HullView>()
            .init_resource::<crate::render::stock::nebula_light::NebulaLights>()
            .init_resource::<crate::render::stock::nebula_light::PointLights>()
            .init_resource::<crate::render::stock::nebula_light::ScriptNebulaSpins>()
            .init_resource::<HullMaterials>()
            .init_resource::<fade::HullFades>()
            .init_resource::<crate::render::stock::wave_lights::FirstEnhancerColour>()
            .insert_resource(crate::render::mapped::MapSwitches::startup())
            .add_systems(PreStartup, crate::render::textures::note_card_limit)
            .add_plugins(crate::render::stock::hulls::StockHullsPlugin)
            .add_systems(Update, (
                // After `Interpolate`, where this frame's shot and object lights are written.
                crate::render::stock::nebula_light::apply_script_spins
                    // Turns by the match as it was before this frame's input and tick.
                    .before_weak(crate::app::GameSet::Input), crate::render::stock::nebula_light::update.after(crate::app::GameSet::Interpolate), update_view, apply.in_set(HullApply),
                update_emissive.after(crate::app::GameSet::SimLink).after(crate::clock::advance_idle_clock),
                follow_source,
            ).chain())
            .add_systems(Update, crate::render::team_colour_option::apply
                .after(crate::render::appearance::AppearanceSet)
                .after(crate::render::shared_team_colour::tint)
                .before(update_view));
        // The Fleet Operations objects' lights, written where the shots' are, for the point lights above.
        app.add_systems(Update, crate::render::stock::object_lights::collect.in_set(crate::app::GameSet::Interpolate));
        // The aura wave lights, written into the units' hull slots by `fade::apply`.
        app.add_systems(Update, crate::render::stock::wave_lights::collect.in_set(crate::app::GameSet::Interpolate));
        emissive_bloom::register(app);
    }

    /// The shared nebula light buffer, made before any hull material is.
    fn finish(&self, app: &mut App) {
        let lights = app.world().resource::<crate::render::stock::nebula_light::NebulaLights>().0.clone();
        let Some(mut buffers) = app.world_mut().get_resource_mut::<Assets<ShaderBuffer>>() else { return };
        let handle = crate::render::stock::nebula_light::new_buffer(&mut buffers, &lights);
        let fades = fade::new_buffer(&mut buffers);
        let scars = crate::render::scars::new_buffer(&mut buffers);
        let mut view = app.world_mut().resource_mut::<HullView>();
        view.nebula_buffer = handle;
        view.fade_buffer = fades;
        view.scar_buffer = scars.clone();
        app.world_mut().resource_mut::<crate::render::scars::Scars>().buffer = scars;
    }
}

/// The directional lights, brightest first: the Key at full colour, the rest scaled by
/// their illuminance over the Key's. (Towards-the-light direction, colour, key flag.)
///
/// The third value is the same colours as the light's own (gamma-space) numbers, which the
/// Stock look multiplies as the original engine does.
fn lights(lights: impl Iterator<Item = (Vec3, Vec3, f32, Vec3)>, limit: usize) -> ([Vec4; DIRS], [Vec4; DIRS], [Vec4; DIRS]) {
    let mut ls: Vec<(Vec3, Vec3, f32, Vec3)> = lights.collect();
    ls.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut dvec = [Vec4::ZERO; DIRS];
    let mut dcol = [Vec4::ZERO; DIRS];
    let mut raw = [Vec4::ZERO; DIRS];
    let key = ls.first().map_or(1.0, |k| k.2.max(1e-3));
    for (i, (to, col, lux, rcol)) in ls.into_iter().take(limit).enumerate() {
        dvec[i] = to.extend(0.0);
        let k = if i == 0 { 1.0 } else { lux / key };
        let flag = if i == 0 { 1.0 } else { 0.0 };
        dcol[i] = (col * k).extend(flag);
        raw[i] = (rcol * k).extend(flag);
    }
    (dvec, dcol, raw)
}

/// The directional lights a Stock-look surface (hull or planet) is lit by: when the map aimed its own
/// lights (`MapLightSource`), only those, else every directional light. Hulls and planets share this, so
/// a light that is not the map's (a viewer or menu light) cannot light one and not the other while both are Stock.
pub fn stock_light_set<'a>(lights: impl Iterator<Item = (&'a GlobalTransform, &'a DirectionalLight, Option<&'a crate::shared::match_markers::MapLightSource>)> + Clone) -> Vec<(Vec3, &'a DirectionalLight)> {
    let own = lights.clone().any(|(_, _, s)| s.is_some_and(|s| s.0));
    lights.filter(|(_, l, s)| !own || (s.is_some_and(|s| s.0) && l.illuminance > 0.0))
        .map(|(t, l, _)| (t.back().as_vec3(), l)).collect()
}

/// Each frame: the lights, written into the materials when they changed.
#[allow(clippy::too_many_arguments)]
fn update_view(
    sun: Query<(&GlobalTransform, &DirectionalLight, Option<&crate::shared::match_markers::MapLightSource>)>,
    (ambient, neutral): (Option<Res<GlobalAmbientLight>>, Option<Res<NeutralLight>>),
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    (content, settings): (Option<Res<crate::sim_link::ContentRes>>, Option<Res<crate::shared::settings::Settings>>),
    standard: Res<Assets<StandardMaterial>>,
    mut view: ResMut<HullView>,
    sources: Query<(&HullSource, &HullPart, Option<&fade::FadedHull>)>,
    mut materials: ResMut<Assets<HullMaterial>>,
    switches: Option<Res<crate::render::quality::PerfSwitches>>,
) {
    if switches.is_some_and(|s| s.freeze_hull_materials) {
        return;
    }
    let team_hidden = crate::render::team_colour_option::hidden(content.as_deref(), settings.as_deref());
    let game = content.as_ref().map(|c| c.0.profile());
    let armada_one = game == Some(sta_content::Profile::Sta1Classic);
    let texture_bias = game.map_or(0.0, crate::render::stock::hulls::texture_bias);
    let bump_uncut = game.is_some_and(crate::render::stock::hulls::bump_mesh_is_never_cut);
    let (dvec, dcol, _) = lights(sun.iter().map(|(t, l, _)| {
        let c = l.color.to_linear();
        (t.back().as_vec3(), Vec3::new(c.red, c.green, c.blue), l.illuminance, Vec3::ZERO)
    }), REFIT_DIRS);
    // Stock: the map's own lights, each at its colour (the original sets one D3D light per
    // `dlight`); a scene that has none (the viewer) takes every light as above.
    let own = sun.iter().any(|(_, _, s)| s.is_some_and(|s| s.0));
    let stock_lights = stock_light_set(sun.iter());
    let stock_limit = if armada_one { A1_STOCK_DIRS } else { REFIT_DIRS };
    let stock_count = stock_lights.len().min(stock_limit);
    let (mut sdvec, _, sdcol) = lights(stock_lights.into_iter().map(|(to, l)| {
        let r = l.color.to_srgba();
        (to, Vec3::ZERO, if own { 1.0 } else { l.illuminance }, Vec3::new(r.red, r.green, r.blue))
    }), stock_limit);
    sdvec[0].w = stock_count as f32;
    let stock = matches!((profile, effects), (Some(p), Some(e)) if e.implementation(*p, crate::render::profile::Effect::Hulls) == crate::render::profile::RenderProfile::Stock);
    // A scene with no map (the front-end menu, the viewer, a bench scene) sets the ambient light as a
    // knob for Bevy's renderer (plain white), which is no scene ambient: added to the material's it would draw every
    // hull flat and full bright. Such a scene takes its `NeutralLight`, if it has one, and else none. A map view's lights
    // carry `MapLightSource`.
    let has_map = sun.iter().any(|(_, _, s)| s.is_some());
    let neutral = neutral.filter(|_| !has_map);
    let amb = ambient.filter(|_| has_map).map_or(Vec3::splat(neutral.as_ref().map_or(0.0, |n| n.0)), |a| {
        let c = a.color.to_srgba();
        Vec3::new(c.red, c.green, c.blue)
    });
    let now = HullView { dvec, dcol, sdvec, sdcol, stock, ambient: amb, neutral: neutral.is_some(), armada_one, texture_bias, bump_uncut, team_hidden, ..view.clone() };
    if now.dvec == view.dvec && now.dcol == view.dcol && now.sdvec == view.sdvec && now.sdcol == view.sdcol && now.stock == view.stock && now.armada_one == view.armada_one && now.texture_bias == view.texture_bias && now.bump_uncut == view.bump_uncut && now.team_hidden == view.team_hidden && now.ambient == view.ambient && now.neutral == view.neutral {
        return;
    }
    let switched = now.stock != view.stock || now.armada_one != view.armada_one || now.texture_bias != view.texture_bias || now.bump_uncut != view.bump_uncut || now.team_hidden != view.team_hidden;
    *view = now;
    if switched {
        // The profile or the team colours option changed: every hull material is made again in the other look, a faded part's
        // shared material (which it goes back to at full opacity) as well as the unit's copy it draws.
        let mut updated = std::collections::HashSet::new();
        let shown = sources.iter().map(|(source, part, _)| (source, part, &source.hull));
        let shared = sources.iter().filter_map(|(source, part, faded)| Some((source, part, faded?.shared())));
        for (source, part, hull) in shown.chain(shared) {
            if !updated.insert(hull.id()) {
                continue;
            }
            if let (Some(std), Some(mut m)) = (standard.get(&source.source), materials.get_mut(hull)) {
                let (shadow, spec, emissive) = (m.shadow.clone(), m.spec_map.clone(), m.emissive_map.clone());
                let (emission_a, emission_b) = (m.params.emission_a, m.params.emission_b);
                *m = hull_material(std, part, &view);
                m.shadow = shadow;
                m.params.map.x = u8::from(spec.is_some()) as f32;
                m.params.map.y = u8::from(emissive.is_some()) as f32;
                m.spec_map = spec;
                m.emissive_map = emissive;
                m.params.emission_a = emission_a;
                m.params.emission_b = emission_b;
            }
        }
    }
    for (_, m) in materials.iter_mut() {
        view.write(&mut m.params);
    }
}

/// The part is a hull's lit surface, which this look draws. Additive and blended groups are one under the Stock
/// look only; Refit's keeps them on Bevy's materials.
pub(crate) fn takes_hull_look(m: &StandardMaterial, part: &HullPart, view: &HullView) -> bool {
    let surface = match m.alpha_mode {
        AlphaMode::Opaque | AlphaMode::Mask(_) => !m.unlit || part.self_illum,
        _ => view.stock && part.drawn_blend(m) != HullBlend::Solid,
    };
    surface
        && m.emissive_texture.is_none()
        && m.metallic_roughness_texture.is_none()
}

/// The part is drawn through the bump path. An additive or blended group is drawn like one of a mesh without a bump map
/// (read from the executables, static).
fn draws_relief(m: &StandardMaterial, part: &HullPart, view: &HullView) -> bool {
    part.mapped_bump && m.normal_map_texture.is_some() && !view.armada_one && part.drawn_blend(m) == HullBlend::Solid
}

/// Whether a part's texels under half alpha are cut out: the one place that decides it, for the hull and for the pieces
/// it breaks into ([`loose_material`]).
///
/// A mask material is an alpha-tested group: `alphathreshold`, a pre-1.7 table entry that tests, or a `default` group
/// whose picture's file has an alpha channel (`materials::default_cut`). The engine's bump path turns the test off on
/// every pass (read from the executable, static; stock Armada II 1.1, the engine Fleet Operations 3.x runs unchanged
/// there; a `default` group with relief measured on Roots). A blended table entry of a file before 1.7 tests as well as
/// blends (`HullPart::tested`). Elsewhere the alpha is self-illumination or unused. A2FOExtensions feeds its configured
/// SOD height companion into that same DOT3 path (guide p. 511). A missing map or failed tangent generation leaves the
/// original cutout active. One flag serves depth, colour and bloom, so their silhouettes cannot disagree. Under the
/// Fleet Operations and Roots hooks a mesh with the bump flag is not cut even while relief is off
/// (`stock::hulls::bump_mesh_is_never_cut`).
fn is_cut(m: &StandardMaterial, part: &HullPart, view: &HullView) -> bool {
    (matches!(m.alpha_mode, AlphaMode::Mask(_)) || (part.tested && part.drawn_blend(m) == HullBlend::Alpha))
        && !draws_relief(m, part, view)
        && !(part.bump_flag && view.bump_uncut)
}

/// The standard material for pieces of a part's hull: the part's own, or a solid copy of it where the hull is drawn
/// whole although its material would cut it ([`is_cut`]).
pub(crate) fn loose_material(own: Handle<StandardMaterial>, part: &HullPart, view: Option<&HullView>, materials: Option<&mut Assets<StandardMaterial>>) -> Handle<StandardMaterial> {
    let (Some(view), Some(materials)) = (view, materials) else { return own };
    match materials.get(&own) {
        Some(m) if matches!(m.alpha_mode, AlphaMode::Mask(_)) && !is_cut(m, part, view) => {
            let solid = StandardMaterial { alpha_mode: AlphaMode::Opaque, ..m.clone() };
            materials.add(solid)
        }
        _ => own,
    }
}

/// The hull material for a standard one: Refit's `[Hulls]` values, the texture, the
/// normal map and the team colour (the base colour) carried over.
pub fn hull_material(m: &StandardMaterial, part: &HullPart, view: &HullView) -> HullMaterial {
    let bump = m.normal_map_texture.is_some();
    let mapped_dot3 = draws_relief(m, part, view);
    // A part the Stock look draws with relief shows its own material and no team colour (measured on Armada II, Fleet
    // Operations 4 and Roots; Fleet Operations 3.x read from the executable, static).
    let part = &if view.team_hidden || (view.stock && mapped_dot3) { part.without_team() } else { *part };
    let (amb, spec, pow, rim, sun) = if bump {
        (BORG_AMBIENT, BORG_SPEC, BORG_SPEC_POW, BORG_RIM, BORG_SUN)
    } else {
        (AMBIENT, SPEC, SPEC_POW, RIM, SUN)
    };
    let cut = is_cut(m, part, view);
    let mut params = HullParams {
        amb: Vec3::from(amb).extend(if part.self_illum || (part.mesh_glow && !view.armada_one) { SELF_ILLUM } else { 0.0 }),
        misc: Vec4::new(1.0, spec, pow, sun),
        rim: Vec3::from(rim).extend(RIM_POW),
        cut: Vec4::new(if cut { 1.0 } else { 0.0 }, if bump { BUMP } else { 0.0 }, KNEE, 0.0),
        // w marks a team group for the ghost team factor; `set_source` fills in the colour.
        tint: Vec4::new(0.0, 0.0, 0.0, if part.team { 1.0 } else { 0.0 }),
        emission_a: Vec4::ONE,
        emission_b: Vec4::new(1.0, 1.0, 0.0, 0.0),
        ..default()
    };
    if view.stock {
        if !mapped_dot3 {
            params.cut.y = 0.0;
        }
        crate::render::stock::hulls::apply_material(&mut params, part);
        params.nmod.y = part.drawn_blend(m).code();
        params.nmod.w = view.texture_bias;
    }
    let mapped = crate::render::mapped::MapSwitches::startup();
    params.mhl = crate::render::mapped::highlight_params(part.stock.as_ref(), mapped.specular_material_colours);
    set_source(&mut params, m);
    view.write(&mut params);
    HullMaterial {
        params,
        texture: m.base_color_texture.clone(),
        normal: m.normal_map_texture.clone(),
        shadow: view.shadow.clone(),
        spec_map: None,
        emissive_map: None,
        nebula: view.nebula_buffer.clone(),
        fades: view.fade_buffer.clone(),
        scars: view.scar_buffer.clone(),
        double_sided: m.double_sided || m.cull_mode.is_none(),
    }
}

/// Each live hull gets its own channel weights; no image is rebuilt on a damage or movement update.
#[allow(clippy::too_many_arguments)]
fn update_emissive(
    link: Option<Res<crate::sim_link::SimLink>>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    clock: Option<Res<crate::clock::AnimClock>>,
    parts: Query<(&ChildOf, &HullSource), With<crate::render::mapped::HullMaps>>,
    nodes: Query<&crate::render::appearance::ModelNode>,
    hierarchy: Query<&ChildOf>,
    units: Query<&crate::sim_link::SimEntity>,
    mut materials: ResMut<Assets<HullMaterial>>,
    mut states: Local<HashMap<sta_sim::EntityId, emissive_state::EmissiveState>>,
) {
    let Some(link) = link else {
        states.clear();
        return;
    };
    if link.is_added() {
        states.clear();
    }
    let view = link.real_curr();
    let elapsed = std::time::Duration::from_secs_f64(clock.as_deref().map_or(0.0, crate::clock::AnimClock::wall));
    states.retain(|id, _| view.unit(*id).is_some());
    let mut gains_this_frame = HashMap::new();
    for (parent, source) in &parts {
        if materials.get(&source.hull).is_none_or(|m| m.emissive_map.is_none()) {
            continue;
        }
        let Ok(node) = nodes.get(parent.parent()) else { continue };
        let mut root = node.root;
        let sim = loop {
            if let Ok(sim) = units.get(root) {
                break Some(sim.0);
            }
            let Ok(parent) = hierarchy.get(root) else { break None };
            root = parent.parent();
        };
        let Some(id) = sim else { continue };
        let Some(unit) = view.unit(id) else { continue };
        let gains = *gains_this_frame.entry(id).or_insert_with(|| {
            let cap = link.impulse_cap(id)
                .or_else(|| view.attrs.impulse.iter().find(|(owner, _)| *owner == id).map(|(_, speed)| *speed))
                .or_else(|| content.as_ref()?.0.unit(unit.def).map(|def| def.movement.max_speed))
                .unwrap_or_default();
            let phase = emissive_state::FlickerPhase::new(elapsed, id);
            states.entry(id).or_default().gains(view.appearance.systems(id), unit.speed, cap, link.warp_phase(id), phase)
        });
        let (a, b) = HullMaterial::emission_weights(gains);
        if materials.get(&source.hull).is_some_and(|m| m.params.emission_a != a || m.params.emission_b != b)
            && let Some(mut material) = materials.get_mut(&source.hull)
        {
            material.params.emission_a = a;
            material.params.emission_b = b;
        }
    }
}

/// What follows the `StandardMaterial` while it is drawn as a hull: the team colour
/// (the viewer's T) and the flipbook's UV offset. A fade slot (`uv.w`) is kept.
fn set_source(p: &mut HullParams, m: &StandardMaterial) {
    let c = m.base_color.to_linear();
    p.tint = Vec4::new(c.red, c.green, c.blue, p.tint.w);
    p.uv = Vec4::new(m.uv_transform.translation.x, m.uv_transform.translation.y, p.uv.z, p.uv.w);
}

/// Give new hull parts their material, and show each part the look the switch says.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn apply(
    mut commands: Commands,
    lighting: Res<HullLighting>,
    view: Res<HullView>,
    standard: Res<Assets<StandardMaterial>>,
    mut hulls: ResMut<Assets<HullMaterial>>,
    mut made: ResMut<HullMaterials>,
    fresh: Query<(Entity, &HullPart, &MeshMaterial3d<StandardMaterial>, Option<&crate::render::mapped::HullMaps>, Option<&crate::render::fx::specials::FadeMat>), Without<HullSource>>,
    mut shown: Query<(Entity, &HullPart, &mut HullSource)>,
    switches: Option<Res<crate::render::mapped::MapSwitches>>,
    mut was_stock: Local<bool>,
) {
    // Leaving the Stock look: its additive and blended parts go back to Bevy's materials.
    if std::mem::replace(&mut *was_stock, view.stock) && !view.stock {
        for (e, part, s) in &shown {
            if part.blend != HullBlend::Solid && standard.get(&s.source).is_some_and(|std| !takes_hull_look(std, part, &view)) {
                commands.entity(e)
                    .try_insert(MeshMaterial3d(s.source.clone()))
                    .try_remove::<(HullSource, MeshMaterial3d<HullMaterial>, fade::FadedHull)>();
            }
        }
    }
    let switches = switches.map_or_else(crate::render::mapped::MapSwitches::default, |s| *s);
    if !fresh.is_empty() {
        made.0.retain(|id, _| standard.contains(*id));
    }
    for (e, part, mat, maps, faded) in &fresh {
        let Some(std) = standard.get(&mat.0) else { continue };
        if !takes_hull_look(std, part, &view) {
            continue;
        }
        // A blended part on a faded copy of its material (the look changed while its unit is cloaked) waits for its
        // own material: the copy carries the fade.
        if part.blend != HullBlend::Solid && faded.is_some_and(|f| f.orig.as_ref().is_none_or(|o| o.id() != mat.0.id())) {
            continue;
        }
        // Specular and emissive maps belong to the solid hull.
        let maps = maps.filter(|_| part.drawn_blend(std) == HullBlend::Solid);
        let hull = if switches.emissive && maps.is_some_and(|maps| maps.emissive.is_some()) {
            // The images are shared, but two ships can have different damage and motion.
            let mut material = hull_material(std, part, &view);
            material.set_maps(maps, switches);
            hulls.add(material)
        } else if let Some((handle, cached_part)) = made.0.get_mut(&mat.0.id()) {
            // Appearance can rebind the same private source after capture.
            // Refresh its cached conversion before showing it again.
            if let Some(mut material) = hulls.get_mut(&*handle) {
                *material = hull_material(std, part, &view);
                material.set_maps(maps, switches);
            }
            *cached_part = *part;
            handle.clone()
        } else {
            let mut material = hull_material(std, part, &view);
            material.set_maps(maps, switches);
            let handle = hulls.add(material);
            made.0.insert(mat.0.id(), (handle.clone(), *part));
            handle
        };
        let mut ec = commands.entity(e);
        ec.try_insert(HullSource { source: mat.0.clone(), hull: hull.clone(), shown: lighting.on });
        if lighting.on {
            ec.try_insert(MeshMaterial3d(hull)).try_remove::<MeshMaterial3d<StandardMaterial>>();
        }
    }
    if !lighting.is_changed() {
        return;
    }
    for (e, _, mut s) in &mut shown {
        if s.shown == lighting.on {
            continue;
        }
        s.shown = lighting.on;
        let mut ec = commands.entity(e);
        if lighting.on {
            ec.try_insert(MeshMaterial3d(s.hull.clone())).try_remove::<MeshMaterial3d<StandardMaterial>>();
        } else {
            ec.try_insert(MeshMaterial3d(s.source.clone())).try_remove::<MeshMaterial3d<HullMaterial>>();
        }
    }
}

/// Carry a changed `StandardMaterial`'s team colour and UV offset over to its hull
/// material (the viewer's T key and the flipbooks write the standard one).
fn follow_source(
    mut changed: MessageReader<AssetEvent<StandardMaterial>>,
    standard: Res<Assets<StandardMaterial>>,
    mut made: ResMut<HullMaterials>,
    mut hulls: ResMut<Assets<HullMaterial>>,
) {
    for ev in changed.read() {
        if let AssetEvent::Removed { id } = ev {
            if let Some((handle, _)) = made.0.remove(id) {
                hulls.remove(handle.id());
            }
            continue;
        }
        let AssetEvent::Modified { id } = ev else { continue };
        let (Some((h, _)), Some(std)) = (made.0.get(id), standard.get(*id)) else { continue };
        let Some(mut m) = hulls.get_mut(h) else { continue };
        set_source(&mut m.params, std);
        m.texture = std.base_color_texture.clone();
        m.normal = std.normal_map_texture.clone();
    }
}

/// Whether a face group takes the owner's team colour (RND-17). The one rule the
/// engine and Refit use: the group's lighting material name starts with `team`
/// (`team_basic_shaderbump`); every other group is drawn white. The texture's alpha is
/// not a team mask: it is the self-illumination (`hulls.wesl` leaves those texels
/// untinted).
pub fn is_team_material(material: &str) -> bool {
    material.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("team"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_team_materials_take_the_team_colour() {
        assert!(is_team_material("team_basic_shaderbump"));
        assert!(is_team_material("Team"));
        assert!(!is_team_material("basic_shaderbump"));
        assert!(!is_team_material("tea"));
        assert!(!is_team_material("glow_white"));
        assert!(!is_team_material("é"));
    }

    // Count the faces for which the shader actually receives the team flag.
    // Keep empty groups out of the surface check.
    fn team_share<'a>(groups: impl Iterator<Item = (&'a str, usize)>) -> (usize, usize) {
        let mut team = 0;
        let mut all = 0;
        for (name, faces) in groups.filter(|(_, faces)| *faces > 0) {
            let part = HullPart {
                team: is_team_material(name),
                ..default()
            };
            let material = hull_material(&standard(), &part, &HullView::default());
            let marked = name.to_ascii_lowercase().starts_with("team");
            assert_eq!(
                material.params.tint.w,
                if marked { 1.0 } else { 0.0 },
                "{name}"
            );
            if material.params.tint.w == 1.0 {
                team += faces;
            }
            all += faces;
        }
        (team, all)
    }

    #[test]
    fn team_surface_counts_follow_the_materials_even_on_uniform_hulls() {
        assert_eq!(
            team_share([("shell", 7), ("team_light", 0)].into_iter()),
            (0, 7)
        );
        assert_eq!(
            team_share([("Team_plate", 3), ("shell", 5)].into_iter()),
            (3, 8)
        );
        assert_eq!(team_share([("team", 9), ("glass", 0)].into_iter()), (9, 9));
    }

    /// Install-gated (docs/GATED_TESTS.md; skips when no variable is
    /// set): per race, the team-coloured share of each start unit's faces. The
    /// share is exactly the faces of `team*` groups, and a start unit is fully tinted
    /// only when every group of its model is a team group. The Federation construction
    /// ship keeps untinted faces beside its team ones.
    #[test]
    fn install_start_units_team_share() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let m = found.mod_string();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
        let (races, _) = sta_content::race::Races::load(&vfs, &index);
        let mut seen = 0;
        for r in races.playable() {
            for k in races.loadout(&db, &r.name).units {
                let def = db.unit(k).unwrap();
                let key = def.model.to_ascii_lowercase().trim_end_matches(".sod").to_owned();
                let Some((path, fmt)) = sta_assets::find_model(&vfs, &key) else { continue };
                let model = sta_assets::load_model(&vfs, &path, fmt).unwrap();
                let groups = model.nodes.iter().filter_map(|n| n.mesh()).flat_map(|m| m.groups.iter());
                let (team, all) = team_share(groups.clone().map(|g| (g.material.as_str(), g.faces.len())));
                println!("{:<18} {:<22} {:>5}/{:<5} faces team = {:>3}%", r.name, def.odf, team, all, team * 100 / all.max(1));
                assert!(all > 0, "{} has no faces", def.odf);
                // Fully tinted only when the data marks every group team.
                assert_eq!(team == all, groups.filter(|g| !g.faces.is_empty()).all(|g| is_team_material(&g.material)), "{}", def.odf);
                // RND-17's mixed-surface check is for the Federation constructor.
                // Other factions can have an entirely neutral hull, and so has the constructor of the mod on the
                // Fleet Operations 4 engine (read from data).
                if db.profile() != sta_content::Profile::FleetOps4 && r.name == "unitedfederation" && (def.class.0.contains("construct") || def.odf.ends_with("const")) {
                    assert!(team > 0 && team < all, "{} is {team}/{all} team", def.odf);
                }
                seen += 1;
            }
        }
        assert!(seen > 0, "no start unit had a model");
    }

    /// RND-20 data check, install-gated (docs/GATED_TESTS.md): the engine multiplies the lit texel by the team colour (the
    /// shader does the same; self-illuminated texels, alpha, stay untinted). For the
    /// Federation construction ship, the mean lit team-group texel times each palette
    /// colour: with the engine's own white/federation/gray colours the hull stays near
    /// grey (saturation low); saturated player colours tint it as in game.
    #[test]
    fn install_fconst_team_tint_stays_grey_for_pale_colours() {
        let Some(found) = sta_testkit::install_with_mod(sta_testkit::Kind::Any) else { return };
        let root = found.root_string();
        let m = found.mod_string();
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&root), Some(m.as_str()).filter(|m| !m.is_empty())).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = sta_content::ContentDb::load(&vfs, &index).unwrap();
        let (races, _) = sta_content::race::Races::load(&vfs, &index);
        let Some(model) = races
            .playable().into_iter()
            .filter(|r| r.name == "unitedfederation")
            .flat_map(|r| races.loadout(&db, &r.name).units)
            .filter_map(|k| db.unit(k))
            .filter(|d| d.odf.ends_with("const"))
            .find_map(|d| {
                let key = d.model.to_ascii_lowercase().trim_end_matches(".sod").to_owned();
                let (path, fmt) = sta_assets::find_model(&vfs, &key)?;
                sta_assets::load_model(&vfs, &path, fmt).ok()
            })
        else {
            eprintln!("SKIP: no Federation construction ship");
            return;
        };
        let (mut sum, mut n) = ([0.0f64; 3], 0.0f64);
        for g in model.nodes.iter().filter_map(|n| n.mesh()).flat_map(|m| m.groups.iter()).filter(|g| is_team_material(&g.material)) {
            let Some(tex) = g.maps.diffuse.as_deref() else { continue };
            let Some((p, f)) = sta_assets::find_texture(&vfs, tex) else { continue };
            let Ok(img) = sta_assets::decode_rgba(&vfs, &p, f) else { continue };
            // Weight by the group's faces; lit texels only (alpha low).
            let w = g.faces.len() as f64;
            let (mut s, mut c) = ([0.0f64; 3], 0.0f64);
            for px in img.pixels.chunks_exact(4).filter(|px| !img.has_alpha || px[3] < 128) {
                for k in 0..3 {
                    s[k] += px[k] as f64 / 255.0;
                }
                c += 1.0;
            }
            if c > 0.0 {
                for k in 0..3 {
                    sum[k] += s[k] / c * w;
                }
                n += w;
            }
        }
        if n == 0.0 {
            eprintln!("SKIP: fconst has no readable team textures");
            return;
        }
        let mean = sum.map(|v| v / n);
        let sat = |c: [f64; 3]| {
            let mx = c.iter().cloned().fold(0.0, f64::max);
            let mn = c.iter().cloned().fold(1.0, f64::min);
            if mx > 0.0 { (mx - mn) / mx } else { 0.0 }
        };
        println!("fconst mean lit team texel {mean:.3?} saturation {:.2}", sat(mean));
        // The own palette, plus a white-like entry as an install's file may carry (an invented value).
        let mut palette = crate::shared::team_colours::fallback_palette();
        palette.extend(crate::shared::team_colours::TeamColours::parse("white = 0.8 0.8 0.8"));
        for (name, col) in palette {
            let c = col.to_srgba();
            let tinted = [mean[0] * c.red as f64, mean[1] * c.green as f64, mean[2] * c.blue as f64];
            println!("  {name:<12} -> {tinted:.3?} saturation {:.2}", sat(tinted));
            if name == "empty" || name == "white" {
                assert!(sat(tinted) < 0.35, "{name}: {tinted:?} is not near-grey");
            } else {
                assert_ne!(tinted, mean, "{name}: the seat colour does not tint");
            }
        }
    }

    /// The shader must parse and validate (naga, as wgpu runs it), with Bevy's
    /// material bind group filled in.
    #[test]
    fn hull_shader_validates() {
        let src = include_str!("hulls.wesl")
            .replace("constants::MATERIAL_BIND_GROUP", "3")
            .replace("@if(EMISSIVE_MASK)", "")
            .replace("import bevy_pbr::render::mesh_functions::get_tag;", "fn get_tag(i: u32) -> u32 { return 0u; }")
            .replace("import bevy_pbr::render::mesh_functions::get_local_from_world;", "fn get_local_from_world(i: u32) -> mat4x4<f32> { return mat4x4<f32>(); }")
            // The view comes from Bevy's own shader library: a stub stands in for it.
            .replace("import bevy_pbr::render::mesh_view_bindings::view;", "struct ViewStub { world_position: vec3<f32> }\nvar<private> view: ViewStub;");
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{e:?}"));
    }

    /// The cut-out prepass shader parses and validates, and tests the same alpha as the colour pass.
    #[test]
    fn prepass_shader_validates_and_cuts_like_the_colour_pass() {
        let raw = include_str!("hulls_prepass.wesl");
        let src = raw.replace("constants::MATERIAL_BIND_GROUP", "3");
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(raw.contains("k.cut.x > 0.5 && t.a < 0.5"));
        assert!(include_str!("hulls.wesl").contains("k.cut.x > 0.5 && t.a < 0.5"));
    }

    /// Only a cut-out part is a mask material (the one with a prepass fragment stage); the rest stay opaque.
    #[test]
    fn only_cut_parts_are_mask_materials() {
        let view = HullView::default();
        let cut = hull_material(&StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), ..standard() }, &HullPart::default(), &view);
        assert!(matches!(cut.alpha_mode(), AlphaMode::Mask(_)));
        let plain = hull_material(&standard(), &HullPart::default(), &view);
        assert!(matches!(plain.alpha_mode(), AlphaMode::Opaque));
    }

    #[test]
    fn mapped_sod_bump_uses_solid_coverage_only_with_a_usable_normal() {
        for stock in [false, true] {
            let mut view = HullView::default();
            view.set_stock(stock);
            let mut source = StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), ..standard() };
            let part = HullPart { mapped_bump: true, self_illum: true, ..default() };
            let missing = hull_material(&source, &part, &view);
            assert!(matches!(missing.alpha_mode(), AlphaMode::Mask(_)));
            source.normal_map_texture = Some(Handle::default());
            let relief = hull_material(&source, &part, &view);
            assert!(matches!(relief.alpha_mode(), AlphaMode::Opaque));
            assert_eq!(relief.params.cut.x, 0.0);
            assert!(relief.params.cut.y > 0.0);
            assert_eq!(relief.params.amb.w, missing.params.amb.w, "preserve the lighting mask");
            let plain = hull_material(&source, &HullPart::default(), &view);
            assert!(matches!(plain.alpha_mode(), AlphaMode::Mask(_)), "normal alone cannot identify the extension path");
            view.set_armada_one(true);
            assert!(matches!(hull_material(&source, &part, &view).alpha_mode(), AlphaMode::Mask(_)));
            for alpha_mode in [AlphaMode::Blend, AlphaMode::Add] {
                source.alpha_mode = alpha_mode;
                assert!(!takes_hull_look(&source, &part, &view));
            }
        }
    }

    /// The path `embedded_asset!` registers must be the one the material asks for.
    #[test]
    fn shader_path_matches_embedded_registration() {
        let registered = bevy::asset::embedded_path!("src", "hulls_prepass.wesl");
        assert_eq!(registered.to_string_lossy().replace('\\', "/"), "sta64_render/render/hulls_prepass.wesl");
        let registered = bevy::asset::embedded_path!("src", "hulls.wesl");
        assert_eq!(registered.to_string_lossy().replace('\\', "/"), "sta64_render/render/hulls.wesl");
    }

    fn standard() -> StandardMaterial {
        StandardMaterial { base_color: Color::WHITE, ..default() }
    }

    #[test]
    fn keeps_what_the_hull_look_does_not_draw() {
        let part = HullPart::default();
        let refit = HullView::default();
        let mut stock = HullView::default();
        stock.set_stock(true);
        let takes_hull_look = |m: &StandardMaterial, part: &HullPart| {
            let took = super::takes_hull_look(m, part, &refit);
            assert_eq!(took, super::takes_hull_look(m, part, &stock), "a group that names no additive or blended look is drawn alike");
            took
        };
        assert!(takes_hull_look(&standard(), &part));
        assert!(takes_hull_look(&StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), ..standard() }, &part));
        // Glows and weapon parts, blended groups and skies keep Bevy's materials.
        assert!(!takes_hull_look(&StandardMaterial { alpha_mode: AlphaMode::Add, unlit: true, ..standard() }, &part));
        assert!(!takes_hull_look(&StandardMaterial { alpha_mode: AlphaMode::Blend, ..standard() }, &part));
        assert!(!takes_hull_look(&StandardMaterial { unlit: true, ..standard() }, &part));
        // A self-illuminating group is lit by the hull look (the texture's alpha is its glow).
        assert!(takes_hull_look(&StandardMaterial { unlit: true, ..standard() }, &HullPart { self_illum: true, ..part }));
        // M3D parts with glow or specular maps stay on PBR.
        assert!(!takes_hull_look(&StandardMaterial { emissive_texture: Some(Handle::default()), ..standard() }, &part));
    }

    /// Additive and blended groups are hull-lit under the Stock look only, and only while the material is still the
    /// group's own (not an opaque replacement).
    #[test]
    fn the_stock_look_draws_additive_and_blended_groups() {
        let refit = HullView::default();
        let mut stock = HullView::default();
        stock.set_stock(true);
        for (name, alpha_mode, unlit) in [
            ("Additive", AlphaMode::Add, true),
            ("alpha", AlphaMode::Blend, false),
            ("atmosphere", AlphaMode::Blend, false),
            ("Wormhole", AlphaMode::Blend, false),
            ("translucent", AlphaMode::Blend, false),
            (sta_assets::model::BLEND_TESTED, AlphaMode::Blend, false),
        ] {
            let part = HullPart { blend: HullBlend::from_name(name), ..default() };
            let m = StandardMaterial { alpha_mode, unlit, ..standard() };
            assert!(super::takes_hull_look(&m, &part, &stock), "{name}");
            assert!(!super::takes_hull_look(&m, &part, &refit), "{name}");
            assert_eq!(hull_material(&m, &part, &stock).alpha_mode(), alpha_mode, "{name}");
            assert_eq!(hull_material(&standard(), &part, &stock).alpha_mode(), AlphaMode::Opaque, "{name}: a replaced material");
        }
        for name in ["default", "opaque", "alphathreshold", "wtractor", "transparent", ""] {
            assert_eq!(HullBlend::from_name(name), HullBlend::Solid, "{name}");
        }
    }

    /// `wormhole` covers by the texture's alpha, `translucent` by one half of it; the shader tells them apart by the code.
    #[test]
    fn wormhole_blends_by_alpha_and_translucent_by_one_half() {
        let mut stock = HullView::default();
        stock.set_stock(true);
        let m = StandardMaterial { alpha_mode: AlphaMode::Blend, ..standard() };
        let code = |name: &str| hull_material(&m, &HullPart { blend: HullBlend::from_name(name), ..default() }, &stock).params.nmod.y;
        assert_eq!((code("alpha"), code("wormhole"), code("font"), code("translucent"), code("fog")), (2.0, 2.0, 2.0, 3.0, 4.0));
        let shader = include_str!("hulls.wesl").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(shader.contains("if k.nmod.y > 2.5 { return vec4<f32>(out.rgb, out.a * t.a * select(0.5, 0.3, k.nmod.y > 3.5)); }"), "one half of the texture's alpha, and three tenths for `fog`");
        for name in ["translucent", "fog"] {
            assert_eq!(hull_material(&m, &HullPart { blend: HullBlend::from_name(name), ..default() }, &stock).alpha_mode(), AlphaMode::Blend, "{name}");
        }
    }

    /// A blended table entry of a file before 1.7 also drops its texels under half alpha, in the Stock look that draws
    /// it; no other blended or additive group is cut.
    #[test]
    fn a_blended_table_entry_is_cut_as_well_as_blended() {
        let mut stock = HullView::default();
        stock.set_stock(true);
        let m = StandardMaterial { alpha_mode: AlphaMode::Blend, ..standard() };
        let tested = HullPart { blend: HullBlend::Alpha, tested: true, ..default() };
        let cut = hull_material(&m, &tested, &stock);
        assert_eq!((cut.params.cut.x, cut.params.nmod.y, cut.alpha_mode()), (1.0, 2.0, AlphaMode::Blend));
        assert_eq!(hull_material(&m, &HullPart { tested: false, ..tested }, &stock).params.cut.x, 0.0);
        assert_eq!(hull_material(&standard(), &tested, &stock).params.cut.x, 0.0, "a replaced, solid material is not the table's");
    }

    /// A mesh with the bump flag keeps its holes closed where the game says so, with no map loaded and relief off;
    /// elsewhere, and without the flag, an alpha-tested part is cut.
    #[test]
    fn a_bump_flagged_mesh_is_not_cut_where_the_game_never_cuts_one() {
        let masked = StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), ..standard() };
        let flagged = HullPart { bump_flag: true, ..default() };
        let mut view = HullView::default();
        view.set_stock(true);
        assert_eq!(hull_material(&masked, &flagged, &view).params.cut.x, 1.0, "Armada II cuts it while relief is off");
        view.set_bump_uncut(true);
        let whole = hull_material(&masked, &flagged, &view);
        assert_eq!((whole.params.cut.x, whole.alpha_mode()), (0.0, AlphaMode::Opaque));
        assert_eq!(hull_material(&masked, &HullPart::default(), &view).params.cut.x, 1.0, "a mesh without the flag is cut");
        use sta_content::Profile::*;
        let never = [Native, Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4].map(crate::render::stock::hulls::bump_mesh_is_never_cut);
        assert_eq!(never, [false, false, false, true, true, true]);
    }

    #[test]
    fn profile_follows_the_normal_map() {
        let view = HullView::default();
        let plain = hull_material(&standard(), &HullPart::default(), &view);
        assert_eq!(plain.params.misc, Vec4::new(1.0, SPEC, SPEC_POW, SUN));
        assert_eq!(plain.params.cut.y, 0.0);
        let bumped = hull_material(&StandardMaterial { normal_map_texture: Some(Handle::default()), ..standard() }, &HullPart::default(), &view);
        assert_eq!(bumped.params.misc, Vec4::new(1.0, BORG_SPEC, BORG_SPEC_POW, BORG_SUN));
        assert_eq!(bumped.params.cut.y, BUMP);
        let glow = hull_material(&standard(), &HullPart { self_illum: true, ..default() }, &view);
        assert_eq!(glow.params.amb.w, SELF_ILLUM);
        // The mesh's glow (flag or another group's material) does not reach Armada I; a group's own material does.
        let mut a1 = HullView::default();
        a1.set_armada_one(true);
        let by_mesh = HullPart { mesh_glow: true, ..default() };
        assert_eq!(hull_material(&standard(), &by_mesh, &view).params.amb.w, SELF_ILLUM);
        assert_eq!(hull_material(&standard(), &by_mesh, &a1).params.amb.w, 0.0);
        assert_eq!(hull_material(&standard(), &HullPart { self_illum: true, mesh_glow: true, ..default() }, &a1).params.amb.w, SELF_ILLUM);
        assert_eq!(glow.params.cut.x, 0.0);
        let open = hull_material(&StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), ..standard() }, &HullPart::default(), &view);
        assert_eq!(open.params.cut.x, 1.0);
        // An opaque part never cuts, whatever its texture's alpha holds.
        assert_eq!(plain.params.cut.x, 0.0);
    }

    #[test]
    fn team_colour_and_two_sidedness_carry_over() {
        let std = StandardMaterial { base_color: Color::linear_rgb(0.2, 0.4, 0.6), cull_mode: None, double_sided: true, ..default() };
        let m = hull_material(&std, &HullPart::default(), &HullView::default());
        assert_eq!(m.params.tint, Vec4::new(0.2, 0.4, 0.6, 0.0));
        assert!(m.double_sided);
        assert!(!hull_material(&StandardMaterial { cull_mode: Some(bevy::render::render_resource::Face::Back), ..standard() }, &HullPart::default(), &HullView::default()).double_sided);
    }

    /// #1790: a team group carries its flag and the view's ghost team factor into the shader; a group that is no team
    /// group, or a view with no factor, leaves the colour as it is (1).
    #[test]
    fn a_team_group_takes_the_ghost_team_factor_of_the_view() {
        let mut view = HullView::default();
        let team = HullPart { team: true, ..default() };
        let m = hull_material(&standard(), &team, &view);
        assert_eq!((m.params.tint.w, m.params.uv.z), (1.0, 1.0), "no factor: none");
        view.set_ghost_team(Some(0.375));
        let mut m = hull_material(&standard(), &team, &view);
        assert_eq!((m.params.tint.w, m.params.uv.z), (1.0, 0.375));
        assert_eq!(hull_material(&standard(), &HullPart::default(), &view).params.tint.w, 0.0, "not a team group");
        // The source material changing (a flipbook step, a capture) keeps both.
        set_source(&mut m.params, &StandardMaterial { base_color: Color::linear_rgb(0.2, 0.4, 0.6), ..standard() });
        assert_eq!(m.params.tint, Vec4::new(0.2, 0.4, 0.6, 1.0));
        assert_eq!(m.params.uv.z, 0.375);
        view.set_ghost_team(None);
        view.write(&mut m.params);
        assert_eq!(m.params.uv.z, 1.0);
    }

    /// #2244: the view's ghost lighting material reaches every hull material, flagged in `gamb.w`; none clears it.
    #[test]
    fn the_ghost_material_of_the_view_reaches_the_materials() {
        let mut view = HullView::default();
        let mut m = hull_material(&standard(), &HullPart::default(), &view);
        assert_eq!((m.params.gamb, m.params.gdif, m.params.gspc), (Vec4::ZERO, Vec4::ZERO, Vec4::ZERO));
        view.set_ghost_material(Some([[0.25, 0.5, 0.75], [0.125; 3], [1.0, 0.0, 0.5]]));
        view.write(&mut m.params);
        assert_eq!(m.params.gamb, Vec4::new(0.25, 0.5, 0.75, 1.0));
        assert_eq!(m.params.gdif, Vec4::new(0.125, 0.125, 0.125, 0.0));
        assert_eq!(m.params.gspc, Vec4::new(1.0, 0.0, 0.5, 0.0));
        view.set_ghost_material(Some([[0.0; 3]; 3]));
        view.write(&mut m.params);
        assert_eq!(m.params.gamb.w, 1.0, "a black material is still one");
        view.set_ghost_material(None);
        view.write(&mut m.params);
        assert_eq!(m.params.gamb.w, 0.0);
    }

    #[test]
    fn lights_are_brightest_first_with_the_key_flagged() {
        let (dvec, dcol, _) = lights([
            (Vec3::X, Vec3::ONE, 1500.0, Vec3::ONE),
            (Vec3::Y, Vec3::new(1.0, 0.5, 0.0), 6000.0, Vec3::new(1.0, 0.7, 0.0)),
        ].into_iter(), REFIT_DIRS);
        assert_eq!(dvec[0].truncate(), Vec3::Y);
        assert_eq!(dcol[0], Vec4::new(1.0, 0.5, 0.0, 1.0));
        assert_eq!(dvec[1].truncate(), Vec3::X);
        assert_eq!(dcol[1], Vec4::new(0.25, 0.25, 0.25, 0.0));
        assert_eq!(dcol[2], Vec4::ZERO);
    }
}

/// Opt-in GPU test: the hull material must build a real pipeline and draw, and its
/// frame must stay near Bevy's PBR for the same hull and lights.
///
/// Bevy loads `.wgsl` as plain WGSL, so a shader that used naga_oil's
/// `#{MATERIAL_BIND_GROUP}` or `#ifdef` fails to compile; the failure is only logged
/// (`ERROR`), the process exits 0 and nothing draws. The naga test above checks the
/// text; only a pipeline made on a GPU, through Bevy's own shader loader, shows what
/// the game does. This one draws a sphere (a textured, Borg-profile one too) under both
/// looks and fails on any `ERROR` event.
///
/// Needs a hardware adapter: prints `SKIP` and passes unless `STA64_GPU_TESTS=1`, and
/// skips when the only adapter is a software one. `STA64_GPU_OUT=<dir>` keeps the
/// frames as PNG.
#[cfg(test)]
mod gpu {
    use std::sync::Mutex;

    use bevy::asset::RenderAssetUsages;
    use bevy::camera::RenderTarget;
    use bevy::log::tracing::{self, Event, Subscriber};
    use bevy::log::tracing_subscriber::{layer::Context, Layer};
    use bevy::log::{BoxedLayer, LogPlugin};
    use bevy::prelude::*;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use bevy::render::RenderPlugin;
    use bevy::window::ExitCondition;

    use super::{HullLighting, HullMaterial, HullPart, HullPlugin};

    static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static FRAMES: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

    /// Keeps every ERROR event's message.
    struct ErrorLog;

    impl<S: Subscriber> Layer<S> for ErrorLog {
        fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
            if *event.metadata().level() != tracing::Level::ERROR {
                return;
            }
            struct Msg(String);
            impl tracing::field::Visit for Msg {
                fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                    self.0.push_str(&format!("{}={v:?} ", f.name()));
                }
            }
            let mut m = Msg(String::new());
            event.record(&mut m);
            if let Ok(mut e) = ERRORS.lock() {
                e.push(format!("{}: {}", event.metadata().target(), m.0));
            }
        }
    }

    fn error_layer(_: &mut App) -> Option<BoxedLayer> {
        Some(Box::new(ErrorLog))
    }

    const SIZE: u32 = 256;

    /// A checker texture with a varying alpha channel, so the textured hull has detail.
    fn checker() -> Image {
        let mut px = Vec::new();
        for y in 0..16u32 {
            for x in 0..16u32 {
                let on = (x / 4 + y / 4) % 2 == 0;
                px.extend_from_slice(&if on { [200, 190, 170, 255] } else { [90, 100, 120, 255] });
            }
        }
        Image::new(Extent3d { width: 16, height: 16, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
    }

    fn capture(app: &mut App, target: &Handle<Image>, name: &str) {
        let before = FRAMES.lock().unwrap().len();
        let owned = name.to_owned();
        app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |c: On<ScreenshotCaptured>| {
            FRAMES.lock().unwrap().push((owned.clone(), c.image.data.clone().unwrap_or_default()));
        });
        for _ in 0..40 {
            app.update();
            if FRAMES.lock().unwrap().len() > before {
                return;
            }
        }
        panic!("no frame came back for {name}");
    }

    /// (mean absolute difference per channel, mean luminance a, mean luminance b, pixels
    /// lit in a, in b, pixels whose lit-ness differs), over 8-bit sRGB.
    fn compare(a: &[u8], b: &[u8]) -> (f32, f32, f32, usize, usize, usize) {
        let bg = |p: &[u8]| p[0] < 8 && p[1] < 8 && p[2] < 12;
        let lum = |p: &[u8]| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        let (mut diff, mut la, mut lb, mut na, mut nb, mut mism) = (0.0, 0.0, 0.0, 0, 0, 0);
        for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
            diff += (0..3).map(|c| (pa[c] as f32 - pb[c] as f32).abs()).sum::<f32>() / 3.0;
            let (ia, ib) = (!bg(pa), !bg(pb));
            if ia {
                na += 1;
                la += lum(pa);
            }
            if ib {
                nb += 1;
                lb += lum(pb);
            }
            mism += usize::from(ia != ib);
        }
        let n = (a.len() / 4) as f32;
        (diff / n, la / na.max(1) as f32, lb / nb.max(1) as f32, na, nb, mism)
    }

    fn save(name: &str, data: &[u8]) {
        let Ok(dir) = std::env::var("STA64_GPU_OUT") else { return };
        let _ = std::fs::create_dir_all(&dir);
        let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, data.to_vec(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        if let Ok(d) = img.try_into_dynamic() {
            let _ = d.to_rgb8().save(format!("{dir}/{name}.png"));
        }
    }

    #[test]
    fn hull_material_builds_draws_and_stays_near_pbr() {
        if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
            eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU shader test");
            return;
        }
        let _serial = sta_testkit::gpu_serial();
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .set(LogPlugin { level: bevy::log::Level::WARN, custom_layer: error_layer, ..default() })
                .disable::<bevy::winit::WinitPlugin>(),
        );
        app.add_plugins((HullPlugin, crate::render::fx::quad::FxQuadPlugin));
        app.insert_resource(ClearColor(Color::srgb(0.01, 0.01, 0.025)));
        app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 60.0, ..default() });

        let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
        img.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
        let texture = app.world_mut().resource_mut::<Assets<Image>>().add(checker());
        let sphere = app.world_mut().resource_mut::<Assets<Mesh>>().add(Sphere::new(1.0).mesh().uv(32, 18));
        // The viewer's lights: a Key and a fill.
        app.world_mut().spawn((DirectionalLight { illuminance: 6000.0, ..default() }, Transform::from_xyz(3.0, 5.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y)));
        app.world_mut().spawn((DirectionalLight { illuminance: 1500.0, ..default() }, Transform::from_xyz(-4.0, -2.0, -3.0).looking_at(Vec3::ZERO, Vec3::Y)));
        let camera = app.world_mut().spawn((
            Camera3d::default(),
            RenderTarget::from(target.clone()),
            Msaa::Off,
            Transform::from_xyz(0.0, 0.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
        )).id();
        // Two-sided, so the shader's back-face branch and the specialised pipeline run too.
        let std = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(texture),
            perceptual_roughness: 0.6,
            reflectance: 0.3,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        let subject = app.world_mut().spawn((Mesh3d(sphere), MeshMaterial3d(std.clone()), HullPart::default())).id();

        app.finish();
        app.cleanup();
        for _ in 0..10 {
            app.update();
        }
        // The adapter lives in the render world, which has it once the first frames have run.
        let info = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned().or_else(|| {
            app.get_sub_app(bevy::render::RenderApp)
                .and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned())
        });
        if let Some(info) = info {
            eprintln!("GPU adapter: {} ({:?}, {:?})", info.name, info.device_type, info.backend);
            if crate::shared::adapter::is_software_adapter(info.device_type, &info.name) {
                eprintln!("SKIP: only a software adapter is available ({})", info.name);
                return;
            }
        } else {
            eprintln!("SKIP: no render adapter");
            return;
        }
        app.world_mut().resource_mut::<HullLighting>().on = false;
        for _ in 0..4 {
            app.update();
        }
        capture(&mut app, &target, "pbr");
        app.world_mut().resource_mut::<HullLighting>().on = true;
        for _ in 0..4 {
            app.update();
        }
        capture(&mut app, &target, "hull");

        let frames = FRAMES.lock().unwrap().clone();
        let named = |n: &str| &frames.iter().find(|f| f.0 == n).unwrap_or_else(|| panic!("no frame {n}")).1;
        let (pbr, hull) = (named("pbr"), named("hull"));
        save("pbr", pbr);
        save("hull", hull);
        let (diff, la, lb, na, nb, mism) = compare(pbr, hull);
        eprintln!("frame diff, pbr vs hull: mean abs {diff:.2}/255, mean lit luminance {la:.1} vs {lb:.1}, lit pixels {na} vs {nb}, silhouette mismatch {mism}");
        // It drew (the hull is on screen) and it is a different look.
        assert!(nb > 500, "the hull drew {nb} pixels");
        assert!(diff > 0.5, "the hull lighting switch changed nothing (diff {diff})");
        // Same silhouette, and a frame within tolerance of Bevy's PBR: the hull shader is
        // not PBR, so this is a bound on how far it may drift, not a match.
        assert!(mism <= na / 50, "silhouette differs by {mism} of {na} pixels");
        assert!(diff < 45.0, "mean frame difference {diff}/255 against PBR");
        assert!((la - lb).abs() < 60.0, "mean luminance {la:.1} against {lb:.1}");

        // A reflected, single-sided hull must keep the same silhouette when
        // the map's depth prepass is enabled. This needs no installed assets.
        app.world_mut().resource_mut::<HullLighting>().on = false;
        for _ in 0..4 { app.update(); }
        let single_sided = {
            let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            let mut source = materials.get(&std).unwrap().clone();
            source.cull_mode = Some(bevy::render::render_resource::Face::Back);
            source.double_sided = false;
            materials.add(source)
        };
        app.world_mut().entity_mut(subject).insert((
            MeshMaterial3d(single_sided),
            Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        ));
        app.world_mut().resource_mut::<HullLighting>().on = true;
        for _ in 0..6 { app.update(); }
        capture(&mut app, &target, "mirrored-bare");
        app.world_mut().entity_mut(camera).insert(bevy::core_pipeline::prepass::DepthPrepass);
        for _ in 0..6 { app.update(); }
        capture(&mut app, &target, "mirrored-prepass");
        let frames = FRAMES.lock().unwrap().clone();
        let bare = &frames.iter().find(|f| f.0 == "mirrored-bare").unwrap().1;
        let depth = &frames.iter().find(|f| f.0 == "mirrored-prepass").unwrap().1;
        save("mirrored-bare", bare);
        save("mirrored-prepass", depth);
        let (_, _, _, before, after, mismatch) = compare(bare, depth);
        eprintln!("reflected hull: bare {before} lit pixels; prepass {after}; silhouette mismatch {mismatch}");
        assert!(before > 500 && after * 100 >= before * 95, "depth prepass hides reflected hull: {before} -> {after}");
        assert!(mismatch <= before / 50, "depth prepass changes reflected silhouette by {mismatch} pixels");
        // RND-38: a specular map masks the highlight and an emissive map adds to the lit colour,
        // on the pipeline Bevy made from the shader (maps set straight on the hull materials).
        {
            use crate::render::mapped::{HullMaps, MapSwitches};
            let flat = |rgb: [u8; 3], srgb: bool| {
                let format = if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm };
                Image::new(Extent3d { width: 2, height: 2, depth_or_array_layers: 1 }, TextureDimension::D2, [rgb[0], rgb[1], rgb[2], 255].repeat(4), format, RenderAssetUsages::RENDER_WORLD)
            };
            let emit = |texture: sta_assets::Rgba| {
                let mut channels: [Option<sta_assets::Rgba>; 6] = Default::default();
                channels[1] = Some(texture);
                crate::render::textures::upload_emissive(&channels).unwrap()
            };
            let (white, black, red) = {
                let mut images = app.world_mut().resource_mut::<Assets<Image>>();
                (images.add(flat([255, 255, 255], false)), images.add(flat([0, 0, 0], false)), images.add(emit(sta_assets::Rgba { width: 2, height: 2, has_alpha: false, pixels: [255, 0, 0, 255].repeat(4) })))
            };
            let set = |app: &mut App, spec: Option<Handle<Image>>, emissive: Option<Handle<Image>>| {
                let maps = HullMaps { specular: spec, emissive };
                let ids: Vec<_> = app.world().resource::<Assets<HullMaterial>>().iter().map(|(id, _)| id).collect();
                let mut assets = app.world_mut().resource_mut::<Assets<HullMaterial>>();
                for id in ids {
                    if let Some(mut m) = assets.get_mut(id) {
                        m.set_maps(Some(&maps), MapSwitches::default());
                    }
                }
            };
            let sum = |d: &[u8], c: usize| d.chunks_exact(4).map(|p| p[c] as u64).sum::<u64>();
            let take = |app: &mut App, name: &str| {
                for _ in 0..4 {
                    app.update();
                }
                capture(app, &target, name);
                let frame = FRAMES.lock().unwrap().iter().rev().find(|f| f.0 == name).unwrap().1.clone();
                save(name, &frame);
                frame
            };
            // Upright again: the reflected part above shades inside out, which hides every highlight.
            app.world_mut().entity_mut(subject).insert(Transform::IDENTITY);
            set(&mut app, None, None);
            let base = take(&mut app, "mapped-none");
            set(&mut app, Some(white.clone()), None);
            let lit = take(&mut app, "mapped-white");
            set(&mut app, Some(black.clone()), None);
            let masked = take(&mut app, "mapped-black");
            set(&mut app, None, Some(red));
            let glow = take(&mut app, "mapped-emissive");
            eprintln!("RND-38 sums (G): none {} white {} black {}; (R): none {} emissive {}; (G): emissive {}", sum(&base, 1), sum(&lit, 1), sum(&masked, 1), sum(&base, 0), sum(&glow, 0), sum(&glow, 1));
            assert!(sum(&lit, 1) > sum(&base, 1), "a white specular map adds the default highlight");
            assert!(sum(&masked, 1) <= sum(&base, 1), "a black map adds none");
            assert!(sum(&glow, 0) > sum(&base, 0) + 10_000, "a red emissive map adds red");
            assert!(sum(&glow, 1) <= sum(&base, 1) + 1_000, "and only red");

            // The Stock look draws the same masks: no highlight of its own here (the part states no
            // lighting material), so a white map adds the defaults' highlight and a black one nothing.
            app.insert_resource(crate::render::profile::RenderProfile::Stock);
            for _ in 0..4 {
                app.update();
            }
            set(&mut app, None, None);
            let s_base = take(&mut app, "mapped-stock-none");
            // A height ramp converted by the same path as a SOD bump map.
            // Compare like-for-like lighting, without a specular or emissive overlay.
            let heights = sta_assets::Rgba {
                width: 8, height: 8, has_alpha: false,
                pixels: (0..64u8).flat_map(|i| [i % 8 * 36, 0, 0, 255]).collect(),
            };
            let normal = sta_assets::pixels::height_to_normal(&heights);
            let normal = app.world_mut().resource_mut::<Assets<Image>>().add(
                crate::render::textures::upload(&sta_assets::pixels::generate_mips(&normal), false),
            );
            let handle = app.world().get::<MeshMaterial3d<HullMaterial>>(subject).unwrap().0.clone();
            let original = app.world().resource::<Assets<HullMaterial>>().get(&handle).unwrap().clone();
            let source = app.world().resource::<Assets<StandardMaterial>>().get(&std).unwrap().clone();
            let bumped = StandardMaterial { normal_map_texture: Some(normal), ..source };
            let stock_view = app.world().resource::<super::HullView>();
            assert!(stock_view.stock);
            let plain = super::hull_material(&bumped, &HullPart::default(), stock_view);
            assert_eq!(plain.params.cut.y, 0.0);
            let relief = super::hull_material(&bumped, &HullPart { mapped_bump: true, ..default() }, stock_view);
            assert!(relief.params.cut.y > 0.0);
            *app.world_mut().resource_mut::<Assets<HullMaterial>>().get_mut(&handle).unwrap() = relief;
            let raised = take(&mut app, "mapped-stock-bump");
            assert!(compare(&s_base, &raised).0 > 0.5, "the height ramp should affect Stock lighting");
            // Same zero-alpha diffuse on two materials. Only the extension relief
            // path should retain the surface, including its depth coverage.
            let transparent = sta_assets::Rgba {
                width: 2, height: 2, has_alpha: true, pixels: [200, 200, 200, 0].repeat(4),
            };
            let diffuse = app.world_mut().resource_mut::<Assets<Image>>().add(
                crate::render::textures::upload(&sta_assets::pixels::generate_mips(&transparent), true),
            );
            let cutout = StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), base_color_texture: Some(diffuse), ..bumped };
            for (mapped_bump, name) in [(false, "masked-flat"), (true, "masked-relief")] {
                let part = HullPart { mapped_bump, ..default() };
                let material = super::hull_material(&cutout, &part, app.world().resource::<super::HullView>());
                *app.world_mut().resource_mut::<Assets<HullMaterial>>().get_mut(&handle).unwrap() = material;
                let frame = take(&mut app, name);
                let (_, _, _, visible, reference, _) = compare(&frame, &raised);
                if mapped_bump {
                    assert!(visible > reference / 2, "missing relief surface ({visible}/{reference})");
                } else {
                    assert!(visible < reference / 10, "ordinary cutout filled in ({visible}/{reference})");
                }
            }
            *app.world_mut().resource_mut::<Assets<HullMaterial>>().get_mut(&handle).unwrap() = original;
            set(&mut app, Some(white.clone()), None);
            let s_lit = take(&mut app, "mapped-stock-white");
            set(&mut app, Some(black.clone()), None);
            let s_masked = take(&mut app, "mapped-stock-black");
            eprintln!("RND-38 stock sums (G): none {} white {} black {}", sum(&s_base, 1), sum(&s_lit, 1), sum(&s_masked, 1));
            assert!(sum(&s_lit, 1) > sum(&s_base, 1) + 1_000, "Stock look: a white specular map adds the default highlight");
            assert!(sum(&s_masked, 1) <= sum(&s_base, 1) + 1_000, "Stock look: a black map adds none");

            // An emissive map alone, on UVs well outside 0..1: its own repeat sampler tiles it, so the
            // glow keeps its pattern (a clamped sampler would smear the edge texel over the sphere).
            let strip = app.world_mut().resource_mut::<Assets<Image>>().add(emit(sta_assets::Rgba {
                width: 2, height: 1, has_alpha: false, pixels: vec![255, 0, 0, 255, 0, 0, 0, 255],
            }));
            set(&mut app, None, None);
            let plain1 = take(&mut app, "mapped-uv1-none");
            set(&mut app, None, Some(strip.clone()));
            let tiled1 = take(&mut app, "mapped-uv1-strip");
            let mesh = app.world().entity(subject).get::<Mesh3d>().unwrap().0.clone();
            if let Some(mut m) = app.world_mut().resource_mut::<Assets<Mesh>>().get_mut(&mesh)
                && let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) = m.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for u in uv.iter_mut() {
                    *u = [u[0] * 4.0, u[1] * 4.0];
                }
            }
            set(&mut app, None, None);
            let plain4 = take(&mut app, "mapped-uv4-none");
            set(&mut app, None, Some(strip));
            let tiled4 = take(&mut app, "mapped-uv4-strip");
            let (d1, d4) = (sum(&tiled1, 0) as i64 - sum(&plain1, 0) as i64, sum(&tiled4, 0) as i64 - sum(&plain4, 0) as i64);
            eprintln!("RND-38 emissive-only red gain: UV 0..1 {d1}, UV 0..4 {d4}");
            assert!(d1 > 10_000, "the strip glows on UVs inside 0..1");
            assert!(d4 * 10 > d1 * 6, "and on UVs outside 0..1 as much (repeat), not smeared from the edge ({d4} vs {d1})");

            // Compare the same scene with and without screen-space bloom.
            use crate::render::fx::quad::{self, Look};
            use crate::render::post::PostFx;
            use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
            app.world_mut().entity_mut(camera).insert((Tonemapping::None, DebandDither::Disabled));
            app.insert_resource(PostFx::default());
            let texels = sta_assets::Rgba {
                width: 64, height: 64, has_alpha: false,
                pixels: (0..4096).flat_map(|n| {
                    if n % 16 < 4 { [255, 0, 0, 255] } else { [0, 0, 0, 255] }
                }).collect(),
            };
            let image = emit(texels);
            let image = app.world_mut().resource_mut::<Assets<Image>>().add(image);
            set(&mut app, None, Some(image.clone()));
            let bare = take(&mut app, "emissive-bloom-off");
            app.world_mut().resource_mut::<PostFx>().bloom = true;
            let bloomed = take(&mut app, "emissive-bloom-on");
            let mut affected = 0;
            let mut spill = 0;
            let mut peak_gain = 0;
            let background = &bare[..3];
            for (before, after) in bare.chunks_exact(4).zip(bloomed.chunks_exact(4)) {
                let gain = after[0].saturating_sub(before[0]);
                assert_eq!(before[3], after[3], "the halo preserves the target alpha");
                affected += usize::from(gain > 2);
                if &before[..3] == background {
                    assert!(after[1].saturating_sub(before[1]) <= gain && after[2].saturating_sub(before[2]) <= gain,
                        "the soft halo from a red map stays red-dominant in the sky");
                    spill += usize::from(gain > 2);
                }
                peak_gain = peak_gain.max(gain);
            }
            eprintln!("Emissive halo: {affected} lit neighbours, {spill} background pixels, peak gain {peak_gain}/255");
            assert!(affected > 20 && spill > 20 && peak_gain < 118, "a soft halo extends past the silhouette");

            // Drive the real material from a simulation view, including the repair latch.
            use super::emissive_state::FlickerPhase;
            use crate::clock::AnimClock;
            use crate::render::appearance::ModelNode;
            use crate::sim_link::{SimEntity, SimLink};
            use sta_sim::appearance::SystemAppearance;
            use sta_sim::command::LocalRouter;
            use sta_sim::setup::{GameOptions, GameSetup};
            use sta_sim::{Fixed, PlayerId};
            use std::time::Duration;
            app.init_resource::<AnimClock>();
            let db = std::sync::Arc::new(sta_content::fake::db());
            let mut sim = sta_sim::Sim::from_setup(&GameSetup {
                seed: 1, players: Vec::new(), map: std::sync::Arc::new(sta_content::MapDef::empty()),
                content: db.clone(), options: GameOptions::default(),
            });
            let id = sim.spawn_def(db.key("fx_cruiser").unwrap(), PlayerId(0), sta_sim::Vec3::ZERO,
                (Fixed::ZERO, Fixed::ONE)).unwrap();
            let link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0));
            let mut view = (**link.real_curr()).clone();
            app.insert_resource(link);
            let root = app.world_mut().spawn((SimEntity(id), Transform::IDENTITY, Visibility::Inherited)).id();
            let node = app.world_mut().spawn((ModelNode { root, index: 0 }, Transform::IDENTITY,
                Visibility::Inherited, ChildOf(root))).id();
            app.world_mut().entity_mut(subject).insert((ChildOf(node), HullMaps { specular: None, emissive: Some(image) }));
            let feed = |app: &mut App, view: &mut sta_sim::WorldView, enabled, hp| {
                view.appearance.systems = vec![(id, [Some(SystemAppearance {
                    enabled, health: [Fixed::from_int(hp), Fixed::from_int(40)],
                }), None, None, None, None])];
                app.world_mut().resource_mut::<SimLink>().feed(std::sync::Arc::new(view.clone()));
            };
            // Advance only between captures so the chosen phase survives GPU readback.
            let advance_phase = |app: &mut App, visible| {
                let mut clock = app.world_mut().resource_mut::<AnimClock>();
                let elapsed = Duration::from_secs_f64(clock.wall());
                let offset = (1..=64)
                    .map(|steps| Duration::from_millis(90 * steps))
                    .find(|offset| FlickerPhase::new(elapsed + *offset, id).visible(0) == visible)
                    .expect("both engine flicker phases occur");
                clock.advance_idle(offset.as_secs_f64());
            };
            feed(&mut app, &mut view, false, 40);
            advance_phase(&mut app, false);
            let dark = take(&mut app, "emissive-engines-disabled-off");
            assert!(sum(&dark, 0) + 10_000 < sum(&bloomed, 0));
            advance_phase(&mut app, true);
            assert!(take(&mut app, "emissive-engines-disabled-on") == bloomed, "disabled lights and glow return in the on phase");
            feed(&mut app, &mut view, true, 0);
            assert!(take(&mut app, "emissive-engines-destroyed") == dark, "destroyed engines remain dark in the on phase");
            feed(&mut app, &mut view, true, 10);
            advance_phase(&mut app, false);
            assert!(take(&mut app, "emissive-engines-partial-repair-off") == dark);
            advance_phase(&mut app, true);
            assert!(take(&mut app, "emissive-engines-partial-repair-on") == dark);
            feed(&mut app, &mut view, true, 40);
            assert!(take(&mut app, "emissive-engines-repaired") == bloomed, "full repair restores the original light");

            // A dark, opaque occluder exposes any leaked light from the hidden emitter.
            let occluder_mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Sphere::new(1.4));
            let occluder_material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
                base_color: Color::srgb(0.16, 0.18, 0.2), unlit: true, ..default()
            });
            let occluder = app.world_mut().spawn((Mesh3d(occluder_mesh), MeshMaterial3d(occluder_material), Transform::from_xyz(0.0, 0.0, 1.5))).id();
            app.world_mut().resource_mut::<PostFx>().bloom = false;
            let hidden = take(&mut app, "emissive-occluded-off");
            app.world_mut().resource_mut::<PostFx>().bloom = true;
            assert!(take(&mut app, "emissive-occluded-on") == hidden, "occluded maps add no bloom");
            app.world_mut().despawn(occluder);

            // Even a white hull and a bright additive shot contribute nothing to the halo.
            app.world_mut().entity_mut(subject).insert(Visibility::Hidden);
            let white = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
                base_color: Color::WHITE, unlit: true, ..default()
            });
            let ball = app.world_mut().resource_mut::<Assets<Mesh>>().add(Sphere::new(0.35));
            let white = app.world_mut().spawn((Mesh3d(ball), MeshMaterial3d(white), Transform::from_xyz(-0.7, 0.0, 0.0))).id();
            let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(quad::rectangle());
            let look = Look::new(quad::K_HOT, Vec3::new(0.0, 1.0, 0.0));
            let material = app.world_mut().resource_mut::<Assets<quad::FxQuadMaterial>>()
                .add(quad::FxQuadMaterial { params: look.params(4.0, 0.0) });
            let flare = app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material),
                Transform::from_xyz(0.7, 0.0, 0.0).with_scale(Vec3::splat(0.55)))).id();
            app.world_mut().resource_mut::<PostFx>().bloom = false;
            let bright = take(&mut app, "non-emissive-bloom-off");
            assert!(bright.chunks_exact(4).any(|p| p[0] == 255 && p[1] == 255 && p[2] == 255));
            assert!(bright.chunks_exact(4).any(|p| p[0] < 10 && p[1] == 255 && p[2] < 10));
            app.world_mut().resource_mut::<PostFx>().bloom = true;
            assert_eq!(take(&mut app, "non-emissive-bloom-on"), bright, "only mapped emissions can bloom");

            // The installed test mod adds emissive channels to the Classic FBattle model.
            if let Ok(mod_dir) = std::env::var("STA64_EMISSIVE_INSTALL") {
                use bevy::ecs::system::RunSystemOnce;
                use crate::render::model_scene::{self, SpawnCtx};
                use crate::render::textures::{Loader, TextureCache};
                let mod_dir = std::path::Path::new(&mod_dir);
                let install = mod_dir.ancestors().nth(3).expect("install/Data/Mods/mod");
                let active = mod_dir.file_name().and_then(|name| name.to_str()).expect("mod folder");
                let vfs = sta_vfs::Vfs::mount_install(install, Some(active)).unwrap();
                let (path, format) = sta_assets::find_model(&vfs, "fbattle").expect("installed FBattle model");
                let model = sta_assets::load_model(&vfs, &path, format).unwrap();
                let (lo, hi) = model.bounds().unwrap();
                let radius = Vec3::from_array(hi).distance(Vec3::from_array(lo)) * 0.5;
                let scale = 1.0 / radius;
                let center = (Vec3::from_array(lo) + Vec3::from_array(hi)) * (0.5 * scale) * Vec3::new(1.0, 1.0, -1.0);
                app.insert_resource(ClearColor(Color::srgb(0.045, 0.04, 0.19)));
                app.world_mut().entity_mut(camera).insert(
                    Transform::from_translation(center + Vec3::new(0.66, 1.4, 1.48))
                        .looking_at(center, Vec3::Y),
                );
                for entity in [white, flare] {
                    app.world_mut().entity_mut(entity).insert(Visibility::Hidden);
                }
                let stats = app.world_mut().run_system_once(
                    move |mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>,
                          mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>| {
                        let mut cache = TextureCache::default();
                        let sprites = sta_assets::a2fmt::spr::SpriteTable::default();
                        let root = commands.spawn((SimEntity(id), Transform::IDENTITY, Visibility::Inherited)).id();
                        model_scene::spawn(&mut SpawnCtx {
                            commands: &mut commands, meshes: &mut meshes, materials: &mut materials,
                            textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images,
                                formats: bevy::image::CompressedImageFormats::NONE },
                            team: Color::WHITE, borg: false, sprites: &sprites, damage: crate::render::model_scene::DamageNodes::LeftOut,
                            normal_maps: true, parts: None, model_key: path.clone(), unlit: false,
                            scale, diffuse_tint: false,
                        }, &model, root)
                    },
                ).unwrap();
                assert!(stats.meshes > 0, "the installed SOD should produce meshes");
                for _ in 0..20 { app.update(); }
                app.world_mut().resource_mut::<PostFx>().bloom = false;
                let bare = take(&mut app, "fbattle-bloom-off");
                app.world_mut().resource_mut::<PostFx>().bloom = true;
                let lit = take(&mut app, "fbattle-bloom-on");
                let changed_pixels = bare.chunks_exact(4).zip(lit.chunks_exact(4)).filter(|(a, b)| a != b).count();
                let outside = |before: &[u8], after: &[u8]| {
                    before.chunks_exact(4).zip(after.chunks_exact(4))
                        .filter(|(a, b)| a[..3] == before[..3] && (0..3).any(|i| b[i].saturating_sub(a[i]) > 3)).count()
                };
                let spill = outside(&bare, &lit);
                eprintln!("Installed FBattle: {} meshes, {changed_pixels} changed pixels, {spill} coloured background pixels", stats.meshes);
                assert!(spill > 20, "installed FBattle glow should extend into space");

                // Count the extra light outside the ship, where a surface-only gain
                // cannot change the picture. The installed model has both engine maps.
                let sky_gain = |frame: &[u8]| {
                    bare.chunks_exact(4).zip(frame.chunks_exact(4))
                        .filter(|(before, _)| before[..3] == bare[..3])
                        .map(|(before, after)| (0..3).map(|i| u64::from(after[i].saturating_sub(before[i]))).sum::<u64>())
                        .sum::<u64>()
                };
                let idle_gain = sky_gain(&lit);
                view.attrs.impulse = vec![(id, Fixed::from_int(100))];
                for (name, speed) in [("fbattle-impulse-halo", 100), ("fbattle-warp-halo", 150)] {
                    view.units.iter_mut().find(|unit| unit.id == id).unwrap().speed = Fixed::from_int(speed);
                    feed(&mut app, &mut view, true, 40);
                    let moving = take(&mut app, name);
                    let gain = sky_gain(&moving);
                    eprintln!("{name}: total sky RGB gain {gain} vs idle {idle_gain}");
                    assert!(gain > idle_gain + idle_gain / 20, "{name} should visibly strengthen the halo");
                }
                view.units.iter_mut().find(|unit| unit.id == id).unwrap().speed = Fixed::ZERO;
                feed(&mut app, &mut view, true, 40);
                assert_eq!(take(&mut app, "fbattle-halo-stopped"), lit, "idle halo returns when the ship stops");

                feed(&mut app, &mut view, false, 40);
                advance_phase(&mut app, false);
                let dark = take(&mut app, "fbattle-engines-disabled-off");
                assert!(dark != lit, "FBattle engine textures go dark during the off phase");
                advance_phase(&mut app, true);
                assert!(take(&mut app, "fbattle-engines-disabled-on") == lit, "FBattle engine textures light up during the on phase");
                feed(&mut app, &mut view, false, 0);
                assert!(take(&mut app, "fbattle-engines-destroyed") == dark, "destroyed FBattle engines remain dark");
                feed(&mut app, &mut view, true, 40);
                app.world_mut().entity_mut(camera).insert(Msaa::Sample4);
                app.world_mut().resource_mut::<PostFx>().bloom = false;
                let msaa_off = take(&mut app, "fbattle-msaa-bloom-off");
                app.world_mut().resource_mut::<PostFx>().bloom = true;
                assert!(outside(&msaa_off, &take(&mut app, "fbattle-msaa-bloom-on")) > 20, "multisample mask resolves the halo");
            }
        }
        let errors = ERRORS.lock().unwrap().clone();
        assert!(errors.is_empty(), "shader/pipeline ERROR events:\n{}", errors.join("\n"));
    }

    /// #1251: a lit hull's eye-dependent terms (highlight, rim) follow the camera of the view being drawn,
    /// not the map's main camera. Two cameras draw one hull into two targets; the second one is an
    /// action-view style camera (not the main camera). Its frame must equal the frame the main camera draws
    /// from the same pose, and differ from the main camera's frame from its own place.
    #[test]
    fn a_lit_hull_follows_the_camera_of_the_view_being_drawn() {
        if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
            eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU shader test");
            return;
        }
        let _serial = sta_testkit::gpu_serial();
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .disable::<LogPlugin>()
                .disable::<bevy::winit::WinitPlugin>(),
        );
        app.add_plugins((HullPlugin, crate::render::fx::quad::FxQuadPlugin));
        app.insert_resource(ClearColor(Color::srgb(0.01, 0.01, 0.025)));
        app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 60.0, ..default() });
        let target = |app: &mut App| {
            let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
            img.asset_usage = RenderAssetUsages::RENDER_WORLD;
            app.world_mut().resource_mut::<Assets<Image>>().add(img)
        };
        let (main_target, view_target) = (target(&mut app), target(&mut app));
        let texture = app.world_mut().resource_mut::<Assets<Image>>().add(checker());
        let sphere = app.world_mut().resource_mut::<Assets<Mesh>>().add(Sphere::new(1.0).mesh().uv(32, 18));
        app.world_mut().spawn((DirectionalLight { illuminance: 6000.0, ..default() }, Transform::from_xyz(3.0, 5.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y)));
        app.world_mut().spawn((DirectionalLight { illuminance: 1500.0, ..default() }, Transform::from_xyz(-4.0, -2.0, -3.0).looking_at(Vec3::ZERO, Vec3::Y)));
        let main_pose = Transform::from_xyz(0.0, 0.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y);
        let view_pose = Transform::from_xyz(3.0, 2.0, -3.0).looking_at(Vec3::ZERO, Vec3::Y);
        let main_cam = app.world_mut().spawn((Camera3d::default(), RenderTarget::from(main_target.clone()), Msaa::Off, main_pose)).id();
        let view_cam = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                crate::shared::camera::ActionCamera,
                Camera { order: -9, ..default() },
                RenderTarget::from(view_target.clone()),
                Msaa::Off,
                view_pose,
            ))
            .id();
        let std = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(texture),
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        app.world_mut().spawn((Mesh3d(sphere), MeshMaterial3d(std), HullPart::default()));
        app.finish();
        app.cleanup();
        for _ in 0..10 {
            app.update();
        }
        let adapter = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned().or_else(|| {
            app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned())
        });
        match adapter {
            Some(info) => {
                eprintln!("GPU adapter: {} ({:?}, {:?})", info.name, info.device_type, info.backend);
                if crate::shared::adapter::is_software_adapter(info.device_type, &info.name) {
                    eprintln!("SKIP: only a software adapter is available ({})", info.name);
                    return;
                }
            }
            None => {
                eprintln!("SKIP: no render adapter");
                return;
            }
        }
        for _ in 0..4 {
            app.update();
        }
        capture(&mut app, &main_target, "eye-main-own");
        capture(&mut app, &view_target, "eye-view-own");
        // The main camera takes the other view's pose, and that view stops drawing.
        app.world_mut().entity_mut(view_cam).insert(Camera { is_active: false, order: -9, ..default() });
        app.world_mut().entity_mut(main_cam).insert(view_pose);
        for _ in 0..4 {
            app.update();
        }
        capture(&mut app, &main_target, "eye-main-at-view-pose");
        let frames = FRAMES.lock().unwrap().clone();
        let named = |n: &str| &frames.iter().rev().find(|f| f.0 == n).unwrap_or_else(|| panic!("no frame {n}")).1;
        let (own, view, moved) = (named("eye-main-own"), named("eye-view-own"), named("eye-main-at-view-pose"));
        let (diff_views, _, _, lit, _, _) = compare(own, view);
        let (diff_same_pose, _, _, _, _, _) = compare(view, moved);
        eprintln!("hull seen from two poses: mean abs {diff_views:.2}/255, lit pixels {lit}; same pose, other camera: mean abs {diff_same_pose:.4}/255");
        assert!(lit > 500, "the hull drew {lit} pixels");
        assert!(diff_views > 0.5, "the two poses show the same frame (diff {diff_views})");
        assert_eq!(view, moved, "the second view's frame is not the frame its own pose gives the main camera");
    }
}

#[cfg(test)]
#[path = "hulls/see_through_gpu.rs"]
mod see_through_gpu;

#[cfg(test)]
#[path = "hulls/ambient_gpu.rs"]
mod ambient_gpu;

#[cfg(test)]
#[path = "hulls/bump_gpu.rs"]
mod bump_gpu;

#[cfg(test)]
#[path = "hulls/cutout_gpu.rs"]
mod cutout_gpu;

#[cfg(test)]
#[path = "hulls/blend_cut_gpu.rs"]
mod blend_cut_gpu;

#[cfg(test)]
#[path = "hulls/appearance_tests.rs"]
mod appearance_tests;
