//! Under the Stock profile (RND-23) a planet is drawn as the engine draws it: the same ground
//! hemispheres and cloud shell, each texel times the map's ambient colour plus the engine's planet
//! material ([`planet_rules::MATERIAL_AMBIENT`], [`planet_rules::MATERIAL_DIFFUSE`] times the sum of
//! the map's lights at their own colours and equal weight), added in display (sRGB) space as
//! Direct3D 8's fixed pipeline does; no recipe surface, haze, glint or halo (`planet.wesl`, `stock`).
//! The rest of this header is the Refit look.
//!
//! Planet bodies with Armada II Refit's planet look (see `planet.wesl`): the engine's
//! two ground hemispheres and cloud shell (`space::sphere`), shaded by a material of
//! our own that lights them with the map's key and fill lights, plus the air past
//! the limb as an added halo shell.
//!
//! Settings are Refit's defaults (its `[World]` keys): ambient (0.018, 0.018, 0.027),
//! sun x1.2, fill x0.315, dusk (1, 0.55, 0.35) wrapping 0.25, haze 0.45 with exponent 3
//! in half the ground's own hue and half sky blue, glint 0.3^40, halo 1.0 reaching
//! 4% of the radius above the ground, x2 brighter looking toward the sun.

use crate::render::profile::{Effect, ProfileEffects, RenderProfile};
use crate::render::planet_rules::{self, PlanetKeys};
use crate::render::space;
use crate::render::textures::Loader;
use bevy::asset::{embedded_asset, AssetPath};
use bevy::camera::primitives::MeshAabb;
use bevy::mesh::{MeshVertexBufferLayoutRef, VertexAttributeValues};
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey, MeshPipelineKey};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;

const SUN: f32 = 1.2;
const FILL: f32 = 0.315;
const EXTRA_DIRS: usize = super::hulls::STOCK_DIRS - 2;
const AMBIENT: [f32; 3] = [0.018, 0.018, 0.027];
const DUSK: [f32; 4] = [1.0, 0.55, 0.35, 0.25];
const HAZE: f32 = 0.45;
const HAZE_POW: f32 = 3.0;
const GLINT: f32 = 0.30;
const GLINT_POW: f32 = 40.0;
const HALO: f32 = 1.0;
const HALO_HEIGHT: f32 = 0.04;
const HALO_FORWARD: f32 = 2.0;
/// Planet glow (Refit's lights.rs): the sun's colour x the ground's mean x 1.5, full
/// at the surface, gone at 6 radii.
const GLOW: f32 = 1.5;
const GLOW_RANGE: f32 = 6.0;
/// The map's key light (lux), which the glows are calibrated against.
pub const KEY_LUX: f32 = 6000.0;

/// A planet's glow light: kept on the planet's day side.
#[derive(Component)]
struct PlanetGlow {
    radius: f32,
}

#[derive(Clone, Copy, Default, ShaderType, Debug)]
pub struct PlanetParams {
    pub base: Vec4,
    pub mat_diffuse: Vec4,
    pub dcol0: Vec4,
    pub dcol1: Vec4,
    pub dvec0: Vec4,
    pub dvec1: Vec4,
    pub centre: Vec4,
    pub dusk: Vec4,
    pub haze: Vec4,
    pub shine: Vec4,
    pub shell: Vec4,
    pub halo: Vec4,
    pub mode: Vec4,
    pub surf_glow: Vec4,
    pub surf_cloud: Vec4,
    pub surf_drift: Vec4,
    pub surf_misc: Vec4,
    /// Stock: the cloud shell's light is times (1 + rgb): the race's atmosphere tint blended in less white (zero: none).
    pub tint_shift: Vec4,
    /// Exactly the maps resolved for this hemisphere. Missing textures
    /// disable their stage instead of sampling a white fallback.
    pub ground_maps: Vec4,
    /// x: 1 when this hemisphere's own texture has an alpha channel and `STA64_groundAlphaGlow` is on: the alpha is
    /// how much of the texture shows unlit. yzw unused.
    pub ground_glow: Vec4,
    /// The body's rotation, as the columns of the matrix that takes its own frame to the world (xyz; w unused). All
    /// zero (a body no `update` has reached) means no rotation: the shader checks.
    pub rot0: Vec4,
    pub rot1: Vec4,
    pub rot2: Vec4,
    /// Stock: the map's ambient colour (rgb) and the material's share of the lights (w).
    pub stock: Vec4,
    pub extra_dvec: [Vec4; EXTRA_DIRS],
    pub extra_dcol: [Vec4; EXTRA_DIRS],
}

/// The columns a [`PlanetParams`] carries for a body turned by `rotation`.
pub fn body_axes(rotation: Quat) -> [Vec4; 3] {
    let m = Mat3::from_quat(rotation);
    [m.x_axis.extend(0.0), m.y_axis.extend(0.0), m.z_axis.extend(0.0)]
}

/// The recipe surface's sample direction for a world offset `v` from the body's centre, as the shader takes it: into
/// the body's frame (so a turned body shows its picture turned), then mirrored into the files' left-handed space.
/// Kept in step with `planet.wesl`'s `surface`; the light's direction is carried into the same frame by
/// [`body_frame`] and stays fixed in the world.
#[cfg(test)]
pub fn surface_direction(axes: &[Vec4; 3], v: Vec3) -> Vec3 {
    let local = body_frame(axes, v);
    Vec3::new(local.x, local.y, -local.z).normalize_or_zero()
}

#[cfg(test)]
#[path = "planet_ghost_gpu.rs"]
mod ghost_gpu;

/// A world vector in the body's frame (the transpose of the rotation applied).
#[cfg(test)]
pub fn body_frame(axes: &[Vec4; 3], v: Vec3) -> Vec3 {
    Vec3::new(axes[0].truncate().dot(v), axes[1].truncate().dot(v), axes[2].truncate().dot(v))
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct PlanetMaterial {
    #[uniform(0)]
    pub params: PlanetParams,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Option<Handle<Image>>,
    #[texture(3, dimension = "cube")]
    #[sampler(4)]
    pub albedo: Option<Handle<Image>>,
    #[texture(5, dimension = "cube")]
    #[sampler(6)]
    pub relief: Option<Handle<Image>>,
    #[texture(7, dimension = "cube")]
    #[sampler(8)]
    pub clouds: Option<Handle<Image>>,
    /// The colony's alloc picture (RND-12): alpha says how far each town has filled. Only the city layer binds it.
    #[texture(9)]
    #[sampler(10)]
    pub city: Option<Handle<Image>>,
    // All ground maps share the diffuse sampler and its UVs.
    #[texture(11)]
    pub bump: Option<Handle<Image>>,
    #[texture(12)]
    pub light: Option<Handle<Image>>,
    #[texture(13)]
    pub emission: Option<Handle<Image>>,
    #[texture(14)]
    pub specular: Option<Handle<Image>>,
    pub alpha: AlphaMode,
}

impl Material for PlanetMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(AssetPath::parse("embedded://sta64_render/render/planet.wesl").into_owned())
    }
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha
    }
    // No prepass: under the map camera's `DepthPrepass` the opaque ground wrote its depth in the prepass but
    // drew nothing in the main pass (the planet was an empty disc with only the shell's rim around it).
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    /// A planet's layers are sorted by its centre (the city layer through [`city_half`]), so the sort would tie and the
    /// entities' numbers would decide. The city layer (mode.z 3) is pushed back so the shell's clouds are drawn over
    /// the lights, as the engine draws them after the ground. The halo (mode.z 2), which the engine does not have,
    /// comes last: the light of the air is added over the clouds.
    fn depth_bias(&self) -> f32 {
        match self.params.mode.z {
            z if z > 2.5 => -4.0,
            z if z > 1.5 => 2.0,
            _ => 0.0,
        }
    }
    /// Tells the shader which layers are opaque: those write alpha 1, not their texture's (see `planet.wesl`).
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.mesh_key.intersection(MeshPipelineKey::BLEND_RESERVED_BITS) == MeshPipelineKey::BLEND_OPAQUE
            && let Some(fragment) = descriptor.fragment.as_mut()
        {
            fragment.shader_defs.push("OPAQUE_LAYER".into());
        }
        Ok(())
    }
}

/// A planet's materials, updated each frame with its transform and the lights.
#[derive(Component)]
pub struct PlanetBody {
    materials: Vec<Handle<PlanetMaterial>>,
    /// The ground hemispheres' and the shell's materials, for recipe surfaces.
    ground: Vec<Handle<PlanetMaterial>>,
    shell: Option<Handle<PlanetMaterial>>,
    ground_name: String,
    atmo_name: String,
    /// A recipe surface was applied: (ground has one, atmosphere has one, drift rad/s).
    applied: Option<(bool, bool, f32)>,
    /// The ground's radius, for the city layer (RND-12).
    radius: f32,
}

#[allow(dead_code)] // Read by `map`'s frame test only.
impl PlanetBody {
    /// How many ground hemispheres it has.
    pub fn hemispheres(&self) -> usize {
        self.ground.len()
    }

    /// The name of its ground texture.
    pub fn ground_name(&self) -> &str {
        &self.ground_name
    }

    /// The ground's radius.
    pub fn radius(&self) -> f32 {
        self.radius
    }
}

/// Whether the Stock look is the one drawing planets. Apps without the profile resources (the front end's
/// own frame app) draw the Refit look, as `profile::ProfileEffects::implementation` falls back.
fn stock_scenery(profile: Option<&RenderProfile>, effects: Option<&ProfileEffects>) -> bool {
    matches!((profile, effects), (Some(p), Some(e)) if e.implementation(*p, Effect::Scenery) == RenderProfile::Stock)
}

fn refit_scenery(profile: Option<Res<RenderProfile>>, effects: Option<Res<ProfileEffects>>) -> bool {
    !stock_scenery(profile.as_deref(), effects.as_deref())
}

/// Uploads finished surface bakes under both looks (the dilithium moons take their recipe surface under the
/// Stock look too, see `rock::RockPart::moon`; gating it on the Refit planets left them waiting forever) and
/// gives the Refit planets theirs.
pub(crate) fn add_surface_systems() -> impl bevy::ecs::schedule::IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, ()> {
    (crate::render::surfaces::poll, apply_surfaces.run_if(refit_scenery)).chain()
}

/// The cities and the cloud tint of colonised planets. Each system checks its resources itself, right before it runs
/// (`distributive_run_if`): a condition on the pair is checked once, before the first, and a mission load can drop the
/// sim link between the two (other systems' commands flushed at the chain's sync point), which panicked at mission start.
fn colony_systems() -> impl bevy::ecs::schedule::IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, ()> {
    (update_cities, tint_atmospheres.after_weak(crate::render::profile::ProfileKey))
        .chain()
        .distributive_run_if(resource_exists::<crate::sim_link::SimLink>)
        .distributive_run_if(resource_exists::<crate::shared::mounted::Mounted>)
        .distributive_run_if(resource_exists::<crate::clock::AnimClock>)
}

pub struct PlanetPlugin;

impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "planet.wesl");
        app.add_plugins(MaterialPlugin::<PlanetMaterial>::default())
            .init_resource::<crate::render::surfaces::Surfaces>()
            .init_resource::<CityRaces>()
            .add_systems(Update, (add_surface_systems(), place_glows))
            .add_systems(Update, (turn_clouds, wobble_clouds).after_weak(crate::render::profile::ProfileKey).distributive_run_if(resource_exists::<crate::clock::AnimClock>))
            // After the units' view has taken planets off the screen: one that goes gets no new layers.
            .add_systems(Update, colony_systems().after(crate::app::GameSet::Interpolate))
            .add_systems(PostUpdate, update.after(TransformSystems::Propagate));
    }
}

/// Mean colour of a texture's texels (for the haze hue).
fn mean_colour(loader: &Loader, name: &str) -> Option<[f32; 3]> {
    let (path, fmt) = sta_assets::find_texture(loader.vfs, name)?;
    let img = sta_assets::decode_rgba(loader.vfs, &path, fmt).ok()?;
    let mut s = [0f64; 3];
    let n = (img.width * img.height) as f64;
    for px in img.pixels.chunks_exact(4) {
        for c in 0..3 {
            s[c] += px[c] as f64;
        }
    }
    Some(s.map(|v| (v / n / 255.0) as f32))
}

/// Whether the ground texture `name` carries an alpha channel that says anything: one that is 255 everywhere reads
/// like no channel (it would light the whole half), as a DXT1 texture does. `None` when its format cannot be checked
/// on the CPU.
fn texture_has_alpha(loader: &Loader, name: &str) -> Option<bool> {
    let (path, fmt) = sta_assets::find_texture(loader.vfs, name)?;
    sta_assets::decode_rgba(loader.vfs, &path, fmt).ok().map(|img| img.has_alpha && img.pixels.chunks_exact(4).any(|p| p[3] != 255))
}

/// One warning per texture: with `STA64_groundAlphaGlow` on, a ground texture without alpha would read as alpha 1
/// and light the whole hemisphere, so it does not glow.
fn warn_no_alpha_glow(name: &str, why: &str) {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let key = name.to_ascii_lowercase();
    if !seen.contains(&key) {
        warn!("STA64_groundAlphaGlow: ground texture {name} {why}; it does not glow");
        seen.push(key);
    }
}

/// The haze colour: half the ground's own hue, half a sky blue, times the strength.
fn haze_colour(ground: [f32; 3]) -> Vec4 {
    let sky = [0.40, 0.62, 1.00];
    let peak = ground[0].max(ground[1]).max(ground[2]);
    let g: [f32; 3] = std::array::from_fn(|i| 0.5 * if peak > 1e-3 { ground[i] / peak } else { 1.0 } + 0.5 * sky[i]);
    Vec4::new(g[0] * HAZE, g[1] * HAZE, g[2] * HAZE, HAZE_POW)
}

fn base_params() -> PlanetParams {
    PlanetParams {
        base: Vec4::new(AMBIENT[0], AMBIENT[1], AMBIENT[2], 0.0),
        mat_diffuse: Vec4::ONE,
        dusk: Vec4::from(DUSK),
        shine: Vec4::new(GLINT, GLINT_POW, 0.0, 1.0),
        shell: Vec4::new(1.0, 0.0, 0.0, 0.0),
        ..default()
    }
}

/// How a planet's ground turns, for its clouds to turn against it (Stock look; see [`CloudSpin`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundTurn {
    /// The ground's signed rate in rad/s (`spin::planet_turn`).
    pub rate: f32,
    /// The planet's stable key, for the draw that spreads its cloud factor.
    pub key: u64,
}

/// The cloud shell of a planet whose ground turns: under the Stock look it turns on relative to the ground, in the
/// ground's sense, by a factor of the ground's angle (`relativeAtmosphereSpeed`, spread per planet), see
/// `planet_rules::cloud_yaw`. The Refit look keeps its own cloud drift, so the shell stands still relative to the
/// ground there.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CloudSpin {
    pub factor: f32,
    pub ground_rate: f32,
}

/// The cloud shell's texture coordinates as the mesh was built and each vertex's polar angle and longitude, which the
/// Stock look's turbulence offsets each frame.
#[derive(Component)]
pub struct CloudWobble {
    base: Vec<[f32; 2]>,
    angles: Vec<(f32, f32)>,
    mesh: Handle<Mesh>,
    /// The game time the mesh shows (none: the coordinates it was built with).
    shown: Option<f64>,
}

/// Spawn a planet body of bounding radius `radius` under `parent`. Returns the texture names that were not found.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<PlanetMaterial>,
    loader: &mut Loader,
    keys: &PlanetKeys,
    radius: f32,
    turn: Option<GroundTurn>,
    parent: Entity,
) -> Vec<String> {
    let layers = keys.layers(radius);
    let ground = if layers.ground.is_some() { keys.ground_texture.as_str() } else { "" };
    let atmosphere = if layers.shell.is_some() { keys.atmosphere_texture.as_str() } else { "" };
    let ground_r = layers.ground.unwrap_or(radius);
    let mut missing = Vec::new();
    let mut handles = Vec::new();
    let mut ground_mats = Vec::new();
    let mut shell_mat = None;
    // Haze hue from both ground hemispheres, else the atmosphere, else grey.
    let means: Vec<[f32; 3]> = if ground.is_empty() {
        mean_colour(loader, atmosphere).into_iter().collect()
    } else {
        (1..=2).filter_map(|h| mean_colour(loader, &format!("{ground}{h}"))).collect()
    };
    let gc = if means.is_empty() {
        [0.5; 3]
    } else {
        std::array::from_fn(|c| means.iter().map(|m| m[c]).sum::<f32>() / means.len() as f32)
    };
    let mut params = base_params();
    params.haze = haze_colour(gc);

    if !ground.is_empty() {
        for h in 0..2 {
            let name = format!("{ground}{}", h + 1);
            let tex = loader.colour(&name, false);
            if tex.is_none() {
                missing.push(name.clone());
            }
            let mut flags = Vec4::ZERO;
            let mut glow = Vec4::ZERO;
            if keys.ground_alpha_glow && tex.is_some() {
                match texture_has_alpha(loader, &name) {
                    Some(true) => glow.x = 1.0,
                    Some(false) => warn_no_alpha_glow(&name, "has no alpha channel, or one that is opaque everywhere"),
                    None => warn_no_alpha_glow(&name, "is in a format whose alpha channel cannot be checked (use TGA or DDS)"),
                }
            }
            let [bump, light, emission, specular] = std::array::from_fn(|slot| {
                let stem = &keys.ground_maps[slot];
                if stem.is_empty() || tex.is_none() {
                    return None;
                }
                let name = format!("{stem}{}", h + 1);
                let image = if slot == 0 { loader.normal_from_bump(&name) } else { loader.colour(&name, false) };
                if image.is_some() {
                    flags[slot] = 1.0;
                } else {
                    missing.push(name);
                }
                image
            });
            let m = materials.add(PlanetMaterial {
                params: PlanetParams { mode: Vec4::ZERO, ground_maps: flags, ground_glow: glow, ..params },
                texture: tex,
                albedo: None,
                relief: None,
                clouds: None,
                city: None,
                bump, light, emission, specular,
                alpha: AlphaMode::Opaque,
            });
            handles.push(m.clone());
            ground_mats.push(m.clone());
            commands.spawn((
                Mesh3d(meshes.add(space::sphere(2 * h, 2, 2, ground_r))),
                MeshMaterial3d(m),
                Transform::IDENTITY,
                ChildOf(parent),
            ));
        }
    }
    if !atmosphere.is_empty() {
        let tex = loader.colour(atmosphere, false);
        let tex_missing = tex.is_none();
        if tex_missing {
            missing.push(atmosphere.to_owned());
        }
        let shell_r = layers.shell.unwrap_or(radius);
        let m = materials.add(PlanetMaterial {
            // mode.w: 1 when the shell's texture was not found (the Stock look then draws no shell).
            params: PlanetParams { mode: Vec4::new(1.0, 0.0, 1.0, if tex_missing { 1.0 } else { 0.0 }), ..params },
            texture: tex,
            albedo: None,
            relief: None,
            clouds: None,
            city: None,
            bump: None, light: None, emission: None, specular: None,
            alpha: if ground.is_empty() { AlphaMode::Opaque } else { AlphaMode::Blend },
        });
        handles.push(m.clone());
        shell_mat = Some(m.clone());
        let mut shell_geometry = space::sphere(0, 4, 4, shell_r);
        if planet_rules::wobble_on(keys.turbulence) {
            // The wobble rewrites the coordinates each frame, so the mesh stays readable in the main world.
            shell_geometry.asset_usage = bevy::asset::RenderAssetUsages::default();
        }
        let shell_mesh = meshes.add(shell_geometry);
        let shell = commands.spawn((Mesh3d(shell_mesh.clone()), MeshMaterial3d(m), Transform::IDENTITY, ChildOf(parent))).id();
        if !ground.is_empty()
            && let Some(t) = turn
        {
            let factor = planet_rules::cloud_factor(keys.relative_atmosphere_speed, crate::render::spin::draw(t.key, 6));
            commands.entity(shell).insert(CloudSpin { factor, ground_rate: t.rate });
        }
        if planet_rules::wobble_on(keys.turbulence)
            && let Some(mesh) = meshes.get(&shell_mesh)
            && let Some(VertexAttributeValues::Float32x2(base)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0).cloned()
            && let Some(VertexAttributeValues::Float32x3(dirs)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).cloned()
        {
            let angles = dirs.iter().map(|&d| planet_rules::sphere_angles(d)).collect();
            commands.entity(shell).insert(CloudWobble { base, angles, mesh: shell_mesh, shown: None });
        }
        // The air past the limb: the shell pushed out to the top of the air, added.
        if !ground.is_empty() && HALO > 0.0 {
            let top = ground_r * (1.0 + HALO_HEIGHT);
            let m = materials.add(PlanetMaterial {
                params: PlanetParams {
                    mode: Vec4::new(2.0, 0.0, 2.0, 0.0),
                    halo: Vec4::new(radius, top, HALO, HALO_FORWARD),
                    ..params
                },
                texture: None,
                albedo: None,
                relief: None,
                clouds: None,
                city: None,
                bump: None, light: None, emission: None, specular: None,
                alpha: AlphaMode::Add,
            });
            handles.push(m.clone());
            commands.spawn((
                Mesh3d(meshes.add(space::sphere(0, 4, 4, (top * 1.03).max(shell_r)))),
                MeshMaterial3d(m),
                Transform::IDENTITY,
                ChildOf(parent),
            ));
        }
    }
    // The glow: Bevy's point lights fall off with distance squared, so it matches the
    // engine's strength at the surface and is cut off at the engine's range.
    let lum = gc[0] * 0.3 + gc[1] * 0.5 + gc[2] * 0.2;
    if lum > 0.0 && radius > 0.0 {
        let colour = Color::srgb(gc[0] / lum.max(1e-3) * 0.5, gc[1] / lum.max(1e-3) * 0.5, gc[2] / lum.max(1e-3) * 0.5);
        commands.spawn((
            PointLight {
                color: colour,
                intensity: GLOW * lum * KEY_LUX * 4.0 * std::f32::consts::PI * radius * radius,
                range: radius * GLOW_RANGE,
                radius: radius * 0.5,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::IDENTITY,
            ChildOf(parent),
            PlanetGlow { radius },
        ));
    }
    commands.entity(parent).insert(PlanetBody {
        materials: handles,
        ground: ground_mats,
        shell: shell_mat,
        ground_name: ground.to_owned(),
        atmo_name: atmosphere.to_owned(),
        applied: None,
        radius: ground_r,
    });
    missing
}

/// Switch planets to their recipe surfaces once baked (Refit's draw_body): a ground
/// recipe draws both hemispheres from the cubes and leaves the shell only its limb
/// glow; an atmosphere recipe (gas giants) draws the shell from the cubes, opaque.
fn apply_surfaces(
    vfs: Res<crate::shared::mounted::Mounted>,
    mut surfaces: ResMut<crate::render::surfaces::Surfaces>,
    mut planets: Query<&mut PlanetBody>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
) {
    for mut body in &mut planets {
        if body.applied.is_some() {
            continue;
        }
        let face = crate::render::surfaces::PLANET_FACE;
        let ground = (!body.ground_name.is_empty()).then(|| surfaces.request(&vfs.0, &body.ground_name, face)).flatten();
        let atmo = (!body.atmo_name.is_empty()).then(|| surfaces.request(&vfs.0, &body.atmo_name, face)).flatten();
        let ground_pending = !body.ground_name.is_empty() && ground.is_none() && surfaces.has_recipe(&body.ground_name);
        let atmo_pending = !body.atmo_name.is_empty() && atmo.is_none() && surfaces.has_recipe(&body.atmo_name);
        if ground_pending || atmo_pending {
            continue;
        }
        let set_surface = |m: &mut PlanetMaterial, b: &crate::render::surfaces::Baked| {
            let r = &b.recipe;
            m.params.mode.x = 3.0;
            m.params.surf_glow = Vec4::from(r.glow);
            m.params.surf_cloud = Vec4::from(r.cloud_colour);
            m.params.surf_drift = Vec4::new(1.0, 0.0, r.cloud_shadow[0], r.cloud_shadow[1]);
            m.params.surf_misc = Vec4::new(r.depth, if b.clouds.is_some() { 1.0 } else { 0.0 }, 0.0, 0.0);
            m.albedo = Some(b.albedo.clone());
            m.relief = Some(b.relief.clone());
            m.clouds = Some(b.clouds.clone().unwrap_or_else(|| b.relief.clone()));
        };
        let mut drift = 0.0;
        if let Some(b) = &ground {
            for h in &body.ground {
                if let Some(mut m) = materials.get_mut(h) {
                    set_surface(&mut m, b);
                }
            }
            if let Some(mut m) = body.shell.as_ref().and_then(|h| materials.get_mut(h)) {
                m.params.shell.x = 0.0;
            }
            drift = b.recipe.drift;
        }
        if let Some(b) = &atmo
            && let Some(mut m) = body.shell.as_ref().and_then(|h| materials.get_mut(h))
        {
            // Its blend stays as `spawn` chose it: the surface writes alpha 1 itself, and over a ground the Stock look
            // draws the shell's own texture again, whose clouds must blend.
            set_surface(&mut m, b);
            drift = b.recipe.drift;
        }
        body.applied = Some((ground.is_some(), atmo.is_some(), drift));
    }
}

/// Keep each glow a radius out toward the key light: its day side lights ships.
fn place_glows(
    lights: Query<(&GlobalTransform, &DirectionalLight)>,
    planets: Query<&GlobalTransform, With<PlanetBody>>,
    mut glows: Query<(&PlanetGlow, &ChildOf, &mut Transform)>,
) {
    let Some(key) = lights.iter().max_by(|a, b| a.1.illuminance.total_cmp(&b.1.illuminance)).map(|(t, _)| t.back().as_vec3()) else {
        return;
    };
    for (g, child_of, mut tf) in &mut glows {
        let Ok(p) = planets.get(child_of.parent()) else { continue };
        let inv = p.compute_transform().rotation.inverse();
        let want = inv * key * g.radius;
        if tf.translation.distance(want) > 1e-3 {
            tf.translation = want;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update(
    lights: Query<(&GlobalTransform, &DirectionalLight, Option<&crate::shared::match_markers::MapLightSource>)>,
    planets: Query<(&GlobalTransform, &PlanetBody, Option<&ChildOf>)>,
    out_of_sight: Query<(), With<crate::render::fog_objects::OutOfSight>>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
    clock: Res<crate::clock::AnimClock>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    ambient: Option<Res<GlobalAmbientLight>>,
) {
    let stock = stock_scenery(profile.as_deref(), effects.as_deref());
    // Brightest light first: the key.
    // Stock: the lights the hulls use (`hulls::stock_light_set`); Refit: every directional light.
    let set: Vec<(Vec3, &DirectionalLight)> = if stock {
        crate::render::hulls::stock_light_set(lights.iter())
    } else {
        lights.iter().map(|(t, l, _)| (t.back().as_vec3(), l)).collect()
    };
    let mut ls: Vec<(Vec3, Vec3, f32)> = set
        .into_iter()
        .map(|(to, l)| {
            // Stock multiplies display-space values (as the engine's fixed pipeline does), so its light
            // colour is the map's own sRGB value; Refit's shader works in linear.
            let c = if stock {
                let c = l.color.to_srgba();
                Vec3::new(c.red, c.green, c.blue)
            } else {
                let c = l.color.to_linear();
                Vec3::new(c.red, c.green, c.blue)
            };
            (to, c, l.illuminance)
        })
        .collect();
    ls.sort_by(|a, b| b.2.total_cmp(&a.2));
    // Only a map's ambient light is one of the game's (see `hulls`: elsewhere it is a knob for Bevy's renderer).
    let scene_ambient = ambient.filter(|_| lights.iter().any(|(_, _, source)| source.is_some())).map_or(Vec3::ZERO, |a| {
        let c = a.color.to_srgba();
        Vec3::new(c.red, c.green, c.blue)
    });
    let has_map_lights = stock && lights.iter().any(|(_, _, source)| source.is_some_and(|s| s.0));
    let default_key = if has_map_lights { Vec3::ZERO } else { Vec3::ONE };
    let key = ls.first().copied().unwrap_or((Vec3::Y, default_key, 1.0));
    let fill = ls.get(1).copied().unwrap_or((Vec3::NEG_Y, Vec3::ZERO, 0.0));
    let mut extra_dvec = [Vec4::ZERO; EXTRA_DIRS];
    let mut extra_dcol = [Vec4::ZERO; EXTRA_DIRS];
    // Every game lights its meshes with each of the map's lights (read from the executables, static).
    let extra_count = if stock { ls.len().saturating_sub(2).min(EXTRA_DIRS) } else { 0 };
    for (i, &(to, color, _)) in ls.iter().skip(2).take(extra_count).enumerate() {
        extra_dvec[i] = to.extend(0.0);
        extra_dcol[i] = color.extend(0.0);
    }
    for (gt, body, parent) in &planets {
        let centre = gt.translation();
        // A planet out of sight is a still copy at a fraction of its brightness (#1146; the amount and its grade:
        // `fog_objects::ghost::PLANET`). `shine.w` multiplies everything the planet's passes draw.
        let brightness = if parent.is_some_and(|p| out_of_sight.contains(p.parent())) { crate::render::fog_objects::ghost::planet_linear() } else { 1.0 };
        for h in &body.materials {
            let Some(mut m) = materials.get_mut(h) else { continue };
            let p = &mut m.params;
            p.shine.w = brightness;
            p.centre = centre.extend(1.0);
            [p.rot0, p.rot1, p.rot2] = body_axes(gt.compute_transform().rotation);
            p.mode.y = stock as u32 as f32;
            let (k, f) = if stock { (1.0, 1.0) } else { (SUN, FILL) };
            p.dcol0 = (key.1 * k).extend(k);
            p.dvec0 = key.0.extend(0.0);
            p.dcol1 = (fill.1 * f).extend(0.0);
            p.base.w = planet_rules::MATERIAL_AMBIENT;
            p.stock = scene_ambient.extend(planet_rules::MATERIAL_DIFFUSE);
            p.dvec1 = fill.0.extend(extra_count as f32);
            p.extra_dvec = extra_dvec;
            p.extra_dcol = extra_dcol;
            if let Some((_, _, drift)) = body.applied {
                // The clouds drift about the pole on the clock.
                let a = drift * clock.wall() as f32;
                p.surf_drift.x = a.cos();
                p.surf_drift.y = a.sin();
            }
        }
    }
}

/// Stock look: each cloud shell turns on relative to its ground by the factor of the ground's angle
/// (`planet_rules::cloud_yaw`), on game time as the ground does. The Refit look keeps its own drift.
fn turn_clouds(
    clock: Res<crate::clock::AnimClock>,
    link: Option<Res<crate::sim_link::SimLink>>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    mut shells: Query<(&CloudSpin, &mut Transform), Without<crate::render::spin::SpinPaused>>,
) {
    let stock = stock_scenery(profile.as_deref(), effects.as_deref());
    let now = crate::render::spin::game_now(&clock, link.as_deref());
    for (spin, mut tf) in &mut shells {
        // The shell is a child of the turning planet, so its own rotation is the yaw relative to the ground.
        let want = if stock { Quat::from_rotation_y(planet_rules::cloud_yaw(spin.factor, spin.ground_rate as f64 * now)) } else { Quat::IDENTITY };
        if tf.rotation != want {
            tf.rotation = want;
        }
    }
}

/// Stock look: the shell's texture coordinates wobble on game time while it is in view (`planet_rules::wobble`).
fn wobble_clouds(
    clock: Res<crate::clock::AnimClock>,
    link: Option<Res<crate::sim_link::SimLink>>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut shells: Query<(&mut CloudWobble, &ViewVisibility), Without<crate::render::spin::SpinPaused>>,
) {
    if !stock_scenery(profile.as_deref(), effects.as_deref()) {
        // Another look took over: put back the coordinates the mesh was built with, once.
        for (mut w, _) in &mut shells {
            if w.shown.take().is_some()
                && let Some(mut mesh) = meshes.get_mut(&w.mesh)
            {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, w.base.clone());
            }
        }
        return;
    }
    let now = crate::render::spin::game_now(&clock, link.as_deref());
    for (mut w, seen) in &mut shells {
        if !seen.get() || w.shown == Some(now) {
            continue;
        }
        let uv: Vec<[f32; 2]> = w
            .base
            .iter()
            .zip(&w.angles)
            .map(|(&[u, v], &(polar, lon))| {
                let [du, dv] = planet_rules::wobble(polar, lon, now);
                [u + du, v + dv]
            })
            .collect();
        if let Some(mut mesh) = meshes.get_mut(&w.mesh) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
            w.shown = Some(now);
        }
    }
}

/// Stock look: the drawn race tints the cloud shell by the drawn population's share of the class's cap
/// (`planet_rules::blend_tint`), the race and population the cities are drawn at ([`Drawn`]; the engine reads the
/// same two values for both, read from the executable, static). No drawn race (a planet never owned) and the Refit
/// look: no tint. A planet without ground draws no cities but eases the same values ([`update_cities`]).
fn tint_atmospheres(
    link: Res<crate::sim_link::SimLink>,
    races: Res<CityRaces>,
    profile: Option<Res<RenderProfile>>,
    effects: Option<Res<ProfileEffects>>,
    planets: Query<(&PlanetBody, &PlanetColony, Option<&PlanetCities>)>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
) {
    let stock = stock_scenery(profile.as_deref(), effects.as_deref());
    let view = link.curr().clone();
    for (body, colony, cities) in &planets {
        let Some(shell) = &body.shell else { continue };
        let shift = if stock {
            atmosphere_state(cities, &view, colony.0)
                .and_then(|(race, pop)| {
                    let tint = races.tint(&race?)?;
                    let cap = view.colonies.iter().find(|c| c.id == colony.0).map_or(0.0, |c| c.max_population.to_f32());
                    Some(planet_rules::blend_tint(tint, pop, cap))
                })
                .map_or(Vec4::ZERO, |t| Vec4::new(t[0] - 1.0, t[1] - 1.0, t[2] - 1.0, 0.0))
        } else {
            Vec4::ZERO
        };
        if materials.get(shell).is_some_and(|m| m.params.tint_shift != shift)
            && let Some(mut m) = materials.get_mut(shell)
        {
            m.params.tint_shift = shift;
        }
    }
}

/// The race and population a planet's clouds are tinted by: those its cities are drawn at, once seen (a planet
/// without ground eases them too, with no layers); before [`update_cities`] has reached it, the view's own.
fn atmosphere_state(cities: Option<&PlanetCities>, view: &sta_sim::WorldView, id: sta_sim::EntityId) -> Option<(Option<String>, f32)> {
    match cities {
        Some(c) if c.seen => Some((c.drawn.race.clone(), c.drawn.pop)),
        Some(_) => None,
        None => colony_state(view, id),
    }
}

// ---- Cities (RND-12) ----
//
// Rule (evidence: read from the Armada II executable, static, and from the install's data; research notes live
// outside the repository): a colonized planet gets a second pass on each ground hemisphere, the owner's race's
// development texture `PD_<cityTextureName><1|2>` times an alloc picture built from `PD_<cityTextureName>alloc<1|2>`
// (16x16, value = (R+G+B)/765) as alpha = 0.4 x clamp((P - value) k), P = population / cfgPOP_HEAVY + 1 / k, k = the
// race's `numCities`, blended over the ground and lit as the ground is. The population drawn is not the sim's: it
// eases toward it at 200 a second of simulation time and falls to 0 before a new owner's race is drawn (read from the
// executable, static). A race ODF without `cityTextureName` takes the engine's default stem in the Armada II family
// (read from the executable, static; the Fleet Operations builds run the same engine and their races set the key);
// one set to nothing has no layer. Armada I reads no such key, so it has no layer whatever its races say; STA64's own
// profile draws a layer only where a race names its stem. Stock shows exactly that; the Refit look adds its own
// night-side lights over the same layer (the original has none).

/// The people per second the drawn population moves by: `cfgPLANET_POP_MORPH_RATE`, a key no `RTS_CFG.h` sets, so the
/// executable's own 200 (read from the executable's data, static).
pub const POP_MORPH_RATE: f32 = 200.0;
/// `numCities` when a race ODF lacks the key (the executable's default).
const DEFAULT_CITY_COUNT: f32 = 10.0;
/// `cityTextureName` when an Armada II-family race ODF lacks the key: the stem the engine falls back to, whose textures
/// are files of the player's install (read from the executable, static).
const DEFAULT_CITY_STEM: &str = "ECFR";
/// Where the layer sits, as a share of the ground's radius: just outside the ground, so it draws over the near
/// hemisphere (`space::sphere` faces outward, so Bevy's back-face culling keeps the camera's side of each sphere).
const CITY_RADIUS: f32 = 1.0015;
/// Refit's `CityLights` and `CityLightColour`.
const CITY_NIGHT: f32 = 0.8;
const CITY_COLOUR: [f32; 3] = [1.0, 0.72, 0.38];

/// What a race ODF says of its cities.
#[derive(Debug, Clone, PartialEq)]
pub struct CityRace {
    /// `cityTextureName` (`ECFR`): the stem of the race's `PD_` textures.
    pub texture: String,
    /// `numCities`: the width of the ramp each town fills over (1 / k of the population share).
    pub count: f32,
}

/// The races with cities, by race key (`name`, lower case) and by ODF stem, read once per mount.
#[derive(Resource, Debug, Default, Clone)]
pub struct CityRaces {
    by_key: std::collections::BTreeMap<String, CityRace>,
    by_stem: std::collections::BTreeMap<String, CityRace>,
    /// `atmosphereTint` of the races that set it, by the same keys.
    tint_by_key: std::collections::BTreeMap<String, [f32; 3]>,
    tint_by_stem: std::collections::BTreeMap<String, [f32; 3]>,
}

impl CityRaces {
    /// From the race ODFs through a layered loader (as `Races::load` reads them). Lookup follows `Races::get`: the
    /// ODF's stem first, then the playable race of that key, then any, so two definitions that share a key (an observer
    /// and the race it observes) give the playable one's answer, whatever their order in the file.
    fn from_loader(
        races: &sta_content::Races,
        profile: sta_content::Profile,
        load: &mut sta_content::odf::Loader<'_>,
    ) -> Self {
        type Entry = (bool, Option<CityRace>, Option<[f32; 3]>);
        let mut by_key: std::collections::BTreeMap<String, Entry> = std::collections::BTreeMap::new();
        let mut by_stem = std::collections::BTreeMap::new();
        let mut tint_by_stem = std::collections::BTreeMap::new();
        for race in races.iter() {
            let odf = sta_content::odf::resolve_exact_for_profile(&race.stem, profile, load).ok();
            let city = odf.as_ref().filter(|_| profile != sta_content::Profile::Sta1Classic).and_then(|odf| {
                let fallback = if profile.is_armada2() { DEFAULT_CITY_STEM } else { "" };
                let texture = odf.str("citytexturename").map_or(fallback, str::trim);
                if texture.is_empty() {
                    return None;
                }
                let count = odf.f32("numcities").filter(|c| c.is_finite() && *c > 0.0).unwrap_or(DEFAULT_CITY_COUNT);
                Some(CityRace { texture: texture.to_owned(), count })
            });
            let tint = odf.as_ref().and_then(planet_rules::parse_tint);
            let playable = race.slot.is_some_and(|slot| slot >= 0);
            if let Some(city) = &city {
                by_stem.insert(race.stem.to_ascii_lowercase(), city.clone());
            }
            if let Some(tint) = tint {
                tint_by_stem.insert(race.stem.to_ascii_lowercase(), tint);
            }
            let key = race.name.to_ascii_lowercase();
            match by_key.get(&key) {
                Some((had_playable, ..)) if *had_playable || !playable => {}
                _ => {
                    by_key.insert(key, (playable, city, tint));
                }
            }
        }
        CityRaces {
            by_key: by_key.iter().filter_map(|(k, (_, c, _))| c.clone().map(|c| (k.clone(), c))).collect(),
            by_stem,
            tint_by_key: by_key.into_iter().filter_map(|(k, (_, _, t))| t.map(|t| (k, t))).collect(),
            tint_by_stem,
        }
    }

    pub fn load(vfs: &sta_vfs::Vfs, index: &sta_content::OdfIndex, races: &sta_content::Races) -> Self {
        Self::from_loader(races, sta_content::Profile::detect(vfs), &mut |name, version| index.load(vfs, name, version))
    }

    /// The ODF stems of the races with cities, in name order.
    #[allow(dead_code)] // Read by `map`'s frame test only.
    pub fn stems(&self) -> impl Iterator<Item = &str> {
        self.by_stem.keys().map(String::as_str)
    }

    pub fn get(&self, race: &str) -> Option<&CityRace> {
        let n = race.trim().to_ascii_lowercase();
        self.by_stem.get(&n).or_else(|| self.by_key.get(&n))
    }

    /// The race's `atmosphereTint`, when it sets one.
    pub fn tint(&self, race: &str) -> Option<[f32; 3]> {
        let n = race.trim().to_ascii_lowercase();
        self.tint_by_stem.get(&n).or_else(|| self.tint_by_key.get(&n)).copied()
    }
}

/// One alloc picture: per texel the population share at which its town is full.
#[derive(Debug, Clone, PartialEq)]
pub struct AllocArray {
    pub width: u32,
    pub height: u32,
    pub values: Vec<f32>,
}

impl AllocArray {
    /// From decoded RGBA texels: the value is (R + G + B) / 765.
    pub fn from_rgba(width: u32, height: u32, pixels: &[u8]) -> Option<AllocArray> {
        let n = (width as usize).checked_mul(height as usize)?;
        if n == 0 || n > 1 << 20 || pixels.len() < n * 4 {
            return None;
        }
        let values = pixels.chunks_exact(4).take(n).map(|p| (p[0] as f32 + p[1] as f32 + p[2] as f32) / 765.0).collect();
        Some(AllocArray { width, height, values })
    }

    /// The picture's RGBA texels at `pop` people: white, alpha from [`city_alpha`].
    pub fn paint(&self, pop: f32, heavy: f32, count: f32) -> Vec<u8> {
        self.values.iter().flat_map(|&v| [255, 255, 255, city_alpha(v, pop, heavy, count)]).collect()
    }
}

/// A texel's alpha byte: 0.4 x clamp((P - value) k) with P = pop / heavy + 1 / k, k = `count` (read from the executable, static).
pub fn city_alpha(value: f32, pop: f32, heavy: f32, count: f32) -> u8 {
    let p = pop / heavy.max(1.0) + if count != 0.0 { 1.0 / count } else { 0.0 };
    let c = ((p - value) * count).clamp(0.0, 1.0);
    (0.4 * c * 255.9) as u8
}

/// The race and population a planet's cities are drawn at, which follow the sim's by the original's rule (read from the
/// executable, static).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn {
    pub race: Option<String>,
    pub pop: f32,
}

impl Drawn {
    /// The first sight of a colony: draw what is there at once (decision of the project coordinator, 2026-11-14: how the
    /// original starts a map or a loaded game is not established, and a loaded save or a joined game must not show every
    /// colony filling in over about 25 s). A planet with no owner draws nothing yet, so a colony founded later still
    /// fills in.
    pub fn snap(&mut self, team: Option<&str>, actual: f32) {
        if let Some(team) = team {
            self.race = Some(team.to_owned());
            self.pop = actual;
        }
    }

    /// One step of `dt` seconds of simulation time toward the owner's race `team` and the population `actual`. With no
    /// owner (neutral, or an owner with no race) nothing moves and cities already drawn stay: the original skips the
    /// planet then, per the static reading, but whether that leaves the old cities on screen is not established.
    pub fn step(&mut self, team: Option<&str>, actual: f32, dt: f32) {
        let Some(team) = team else { return };
        if self.race.is_none() {
            self.pop = 0.0;
            self.race = Some(team.to_owned());
        }
        let step = POP_MORPH_RATE * dt;
        if self.race.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(team)) {
            if actual - self.pop < 0.0 || (actual - self.pop).abs() < step {
                self.pop = actual;
            } else {
                self.pop += step;
            }
        } else {
            self.pop -= step;
            if self.pop < 0.0 {
                self.pop = 0.0;
                self.race = Some(team.to_owned());
            }
        }
    }
}

/// Seconds of simulation time since the last call, from the clock's tick counter: nothing while the sim is paused or
/// held (a cutscene), double at double speed, 0 on the first call and when the counter went back (a new map).
fn sim_dt(last: &mut Option<sta_sim::Tick>, now: sta_sim::Tick) -> f32 {
    let dt = last.map_or(0.0, |l| now.saturating_sub(l) as f32 / sta_sim::TICK_HZ as f32);
    *last = Some(now);
    dt
}

/// What the view says of planet `id`: its owner's race (None for a neutral planet or an owner with no race) and its
/// population (0 without a colony row).
pub fn colony_state(view: &sta_sim::WorldView, id: sta_sim::EntityId) -> Option<(Option<String>, f32)> {
    let unit = view.unit(id)?;
    let race = (unit.owner != sta_sim::world::NEUTRAL)
        .then(|| {
            view.attrs
                .seats
                .iter()
                .find(|s| s.player == unit.owner)
                .and_then(|s| s.race.clone())
                .or_else(|| view.attrs.player_races.iter().find(|(p, _)| *p == unit.owner).map(|(_, r)| r.clone()))
        })
        .flatten();
    let pop = view.colonies.iter().find(|c| c.id == id).map_or(0.0, |c| c.population.to_f32());
    Some((race, pop))
}

/// Marks a planet body as the sim planet `.0`, which gives it cities.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanetColony(pub sta_sim::EntityId);

struct CityLayer {
    material: Handle<PlanetMaterial>,
    entity: Entity,
    alloc: Option<Handle<Image>>,
    /// What this layer's picture was last painted as: the race and the texels, so an unchanged repaint uploads nothing.
    shown: Option<(String, Vec<u8>)>,
}

/// One half of the city layer. Transparent meshes are sorted by the centre of the box around their vertices, and a half
/// sphere's lies to its side, so the half facing the camera would be drawn over the clouds. One more vertex on the far
/// side, in no triangle, puts that centre at the planet's.
fn city_half(half: usize, radius: f32) -> Mesh {
    let mut mesh = space::sphere(2 * half, 2, 2, radius);
    let Some(bounds) = mesh.get_aabb() else { return mesh };
    let far = Vec3::from(bounds.center) * -2.0;
    if let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        positions.push(far.to_array());
    }
    if let Some(VertexAttributeValues::Float32x3(normals)) = mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL) {
        normals.push(far.normalize_or_zero().to_array());
    }
    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        uvs.push([0.0, 0.0]);
    }
    mesh
}

/// The city layers of a [`PlanetColony`] planet and what they are drawn at.
#[derive(Component)]
pub struct PlanetCities {
    layers: Vec<CityLayer>,
    drawn: Drawn,
    /// The colony state has been seen once (the first sight snaps, see [`Drawn::snap`]).
    seen: bool,
    /// What the layers show now: race and the population's bits.
    painted: Option<(String, u32)>,
}

impl PlanetCities {
    /// The population the lights are drawn at.
    #[allow(dead_code)] // Read by `map`'s frame test only.
    pub fn drawn_population(&self) -> f32 {
        self.drawn.pop
    }
}

/// Alloc arrays by texture name (`PD_ECFRalloc1`), `None` for a miss. Cleared when the mount changes.
#[derive(Default)]
struct AllocCache(std::collections::HashMap<String, Option<AllocArray>>);

impl AllocCache {
    fn get(&mut self, vfs: &sta_vfs::Vfs, name: &str) -> Option<&AllocArray> {
        self.0
            .entry(name.to_ascii_lowercase())
            .or_insert_with(|| {
                let (path, fmt) = sta_assets::find_texture(vfs, name)?;
                let img = sta_assets::decode_rgba(vfs, &path, fmt).map_err(|e| warn!("{path}: {e}")).ok()?;
                AllocArray::from_rgba(img.width, img.height, &img.pixels)
            })
            .as_ref()
    }
}

/// The alloc picture's sampler: the original's filtering of it is not established; linear is used (the frame test of
/// RND-12 compares it with nearest).
fn alloc_image(a: &AllocArray, data: Vec<u8>) -> Image {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut img = Image::new(
        Extent3d { width: a.width, height: a.height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        ..ImageSamplerDescriptor::linear()
    });
    img
}

/// Each frame: give a tagged planet its two city layers, step what is drawn toward the colony and paint the layers.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_cities(
    mut commands: Commands,
    link: Res<crate::sim_link::SimLink>,
    races: Res<CityRaces>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    vfs: Option<Res<crate::shared::mounted::Mounted>>,
    device: Option<Res<bevy::render::renderer::RenderDevice>>,
    clock: Res<crate::clock::AnimClock>,
    mut cache: ResMut<crate::render::textures::TextureCache>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PlanetMaterial>>,
    mut planets: Query<(Entity, &PlanetColony, &mut PlanetBody, Option<&mut PlanetCities>)>,
    mut layers: Query<&mut Visibility>,
    mut allocs: Local<AllocCache>,
    mut last_tick: Local<Option<sta_sim::Tick>>,
) {
    let Some(vfs) = vfs else { return };
    // The easing runs on simulation time (the sim's ticks run since the last frame), not wall time: it stands while
    // the game is paused or a cutscene holds the sim and follows the game speed.
    let dt = sim_dt(&mut last_tick, clock.tick());
    // A new content mount: the cached alloc pictures and what the layers show are stale.
    let remounted = vfs.is_changed();
    if remounted {
        allocs.0.clear();
    }
    let view = link.curr().clone();
    let heavy = content.as_ref().and_then(|c| c.0.rules().population()).map_or(5000.0, |p| p.levels[3].to_f32());
    let formats = device
        .map(|d| bevy::image::CompressedImageFormats::from_features(d.features()))
        .unwrap_or(bevy::image::CompressedImageFormats::BC);
    for (parent, colony, mut body, cities) in &mut planets {
        let state = colony_state(&view, colony.0);
        let Some(mut cities) = cities else {
            if state.is_some() && body.ground.len() == 2 && body.radius > 0.0 {
                let mut state = PlanetCities { layers: Vec::new(), drawn: Drawn::default(), seen: false, painted: None };
                for h in 0..2 {
                    let params = PlanetParams {
                        mode: Vec4::new(0.0, 0.0, 3.0, 0.0),
                        shine: Vec4::new(GLINT, GLINT_POW, CITY_NIGHT, 1.0),
                        surf_glow: Vec4::new(CITY_COLOUR[0], CITY_COLOUR[1], CITY_COLOUR[2], 0.0),
                        ..base_params()
                    };
                    let material = materials.add(PlanetMaterial {
                        params,
                        texture: None,
                        albedo: None,
                        relief: None,
                        clouds: None,
                        city: None,
                        bump: None, light: None, emission: None, specular: None,
                        alpha: AlphaMode::Blend,
                    });
                    body.materials.push(material.clone());
                    let entity = commands
                        .spawn((
                            Mesh3d(meshes.add(city_half(h, body.radius * CITY_RADIUS))),
                            MeshMaterial3d(material.clone()),
                            Transform::IDENTITY,
                            Visibility::Hidden,
                            ChildOf(parent),
                        ))
                        .id();
                    state.layers.push(CityLayer { material, entity, alloc: None, shown: None });
                }
                commands.entity(parent).insert(state);
            } else if state.is_some() {
                // A planet without the two ground meshes draws no cities, but the engine eases its drawn race and
                // population all the same (on every planet with a team, whatever it draws); its clouds are tinted
                // by them.
                commands.entity(parent).insert(PlanetCities { layers: Vec::new(), drawn: Drawn::default(), seen: false, painted: None });
            }
            continue;
        };
        // The view no longer has the planet (it left the view, or lost its row): hide the layers and forget what was
        // drawn, so a later first sight snaps again.
        let Some((team, actual)) = state else {
            for layer in &mut cities.layers {
                if let Ok(mut v) = layers.get_mut(layer.entity) {
                    *v = Visibility::Hidden;
                }
                layer.shown = None;
            }
            cities.drawn = Drawn::default();
            cities.seen = false;
            cities.painted = None;
            continue;
        };
        if remounted {
            cities.painted = None;
            for layer in &mut cities.layers {
                layer.shown = None;
            }
        }
        if !cities.seen {
            cities.seen = true;
            cities.drawn.snap(team.as_deref(), actual);
        } else {
            cities.drawn.step(team.as_deref(), actual, dt);
        }
        let want = cities.drawn.race.as_deref().and_then(|r| races.get(r).map(|c| (r.to_owned(), c.clone())));
        let shown = want.filter(|_| cities.drawn.pop > 0.0);
        let key = shown.as_ref().map(|(r, _)| (r.clone(), cities.drawn.pop.to_bits()));
        if key == cities.painted {
            continue;
        }
        cities.painted = key;
        let mut loader = crate::render::textures::Loader { vfs: &vfs.0, cache: &mut cache, images: &mut images, formats };
        for h in 0..cities.layers.len() {
            let mut ready = false;
            if let Some((race_key, race)) = &shown {
                let pd = loader.colour(&format!("PD_{}{}", race.texture, h + 1), false);
                let alloc = allocs.get(&vfs.0, &format!("PD_{}alloc{}", race.texture, h + 1)).cloned();
                if let (Some(pd), Some(alloc)) = (pd, alloc) {
                    let data = alloc.paint(cities.drawn.pop, heavy, race.count);
                    let unchanged = cities.layers[h].alloc.is_some() && cities.layers[h].shown.as_ref().is_some_and(|(r, d)| r == race_key && *d == data);
                    if !unchanged {
                        let handle = match cities.layers[h].alloc.clone() {
                            Some(handle) => {
                                if let Some(mut img) = loader.images.get_mut(&handle) {
                                    img.data = Some(data.clone());
                                }
                                handle
                            }
                            None => {
                                let handle = loader.images.add(alloc_image(&alloc, data.clone()));
                                cities.layers[h].alloc = Some(handle.clone());
                                handle
                            }
                        };
                        if let Some(mut m) = materials.get_mut(&cities.layers[h].material) {
                            m.texture = Some(pd);
                            m.city = Some(handle);
                        }
                        cities.layers[h].shown = Some((race_key.clone(), data));
                    }
                    ready = true;
                }
            }
            if !ready {
                cities.layers[h].shown = None;
            }
            if let Ok(mut v) = layers.get_mut(cities.layers[h].entity) {
                *v = if ready { Visibility::Inherited } else { Visibility::Hidden };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::render::space;
    use bevy::camera::primitives::MeshAabb;
    use bevy::prelude::*;

    /// The path `embedded_asset!` registers must be the one the material asks for.
    #[test]
    fn shader_path_matches_embedded_registration() {
        let registered = bevy::asset::embedded_path!("src", "planet.wesl");
        assert_eq!(registered.to_string_lossy().replace('\\', "/"), "sta64_render/render/planet.wesl");
    }

    /// Validate the standalone shader with Bevy's material group and view supplied, as an opaque layer has it (a
    /// blended one is the same without the `OPAQUE_LAYER` block).
    #[test]
    fn planet_shader_validates() {
        let src = include_str!("planet.wesl")
            .replace("constants::MATERIAL_BIND_GROUP", "3")
            .replace("@if(OPAQUE_LAYER)", "")
            .replace(
                "import bevy_pbr::render::mesh_view_bindings::view;",
                "struct ViewStub { world_position: vec3<f32> }\nvar<private> view: ViewStub;",
            );
        let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{e:?}"));
    }

    /// The recipe surface is sampled in the body's frame: a body turned about its pole shows a given surface
    /// point where the turn carries it, so the picture turns with the body; the light stays fixed in the world, so
    /// the lit side does not turn with it (#1047).
    #[test]
    fn a_turned_body_samples_a_turned_direction_and_the_light_stays_in_the_world() {
        use super::{body_axes, body_frame, surface_direction};
        let still = body_axes(Quat::IDENTITY);
        let turn = Quat::from_rotation_y(1.1);
        let turned = body_axes(turn);
        // A fixed point of the surface, at body-frame direction `u`, is at world offset `turn * u` once the body turned.
        for u in [Vec3::new(1.0, 0.2, -0.3), Vec3::new(-0.4, 0.5, 0.8), Vec3::Y] {
            let u = u.normalize();
            let before = surface_direction(&still, u * 500.0);
            let after = surface_direction(&turned, turn * u * 500.0);
            assert!((before - after).length() < 1e-5, "the same surface point samples the same direction: {before} {after}");
        }
        // A world direction that stood over one point now stands over another.
        let w = Vec3::new(0.3, 0.1, 0.9).normalize();
        assert!((surface_direction(&still, w * 500.0) - surface_direction(&turned, w * 500.0)).length() > 0.1);
        // The light is a world vector: in the body's frame it turns the other way, so a surface point's light is the
        // dot of the fixed light with the point's turned world place, and differs from before the turn.
        let light = Vec3::new(0.6, 0.3, -0.7).normalize();
        let point = Vec3::new(-0.2, 0.7, 0.4).normalize();
        let lit_after = body_frame(&turned, light).dot(point);
        assert!((lit_after - light.dot(turn * point)).abs() < 1e-5);
        assert!((lit_after - light.dot(point)).abs() > 0.05);
        // No rotation is all zeros (a body no update has reached): the shader's identity case; identity is the same.
        assert_eq!(body_axes(Quat::IDENTITY)[0].truncate(), Vec3::X);
    }

    /// The cause of the "huge rings": under the map camera's `DepthPrepass` the opaque ground wrote
    /// depth in the prepass and drew nothing in the main pass. Planets take no prepass.
    #[test]
    fn planet_material_takes_no_prepass() {
        assert!(!<super::PlanetMaterial as bevy::pbr::Material>::enable_prepass());
    }

    /// `AlphaMode::Add` is Bevy's premultiplied blend (src + dst * (1 - alpha)): a halo that returns
    /// alpha 1 replaces what is behind it with black instead of adding to it.
    #[test]
    fn halo_adds_with_alpha_zero() {
        let src = include_str!("planet.wesl").replace("\r\n", "\n");
        let halo = src.split("fn halo_light").nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(halo.contains("p.shine.w, 0.0)"), "{halo}");
    }

    /// #1146: a planet whose gate is out of sight is drawn at the out-of-sight fraction of its brightness; in sight
    /// (or with no gate) at full, in both looks.
    #[test]
    fn a_planet_out_of_sight_is_dimmed_and_in_sight_is_not() {
        use super::*;
        for profile in [RenderProfile::Stock, RenderProfile::Refit] {
            let mut app = App::new();
            let mut effects = ProfileEffects::default();
            effects.register_stock(Effect::Scenery);
            app.insert_resource(effects)
                .insert_resource(profile)
                .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 1))
                .init_resource::<Assets<PlanetMaterial>>()
                .add_systems(Update, update);
            let material = |app: &mut App| {
                app.world_mut().resource_mut::<Assets<PlanetMaterial>>().add(PlanetMaterial { params: base_params(), texture: None, albedo: None, relief: None, clouds: None, city: None, bump: None, light: None, emission: None, specular: None, alpha: AlphaMode::Opaque })
            };
            let (a, b, c) = (material(&mut app), material(&mut app), material(&mut app));
            app.world_mut().spawn((Camera3d::default(), GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 10.0))));
            let gate = app.world_mut().spawn(crate::render::fog_objects::OutOfSight).id();
            let live_gate = app.world_mut().spawn_empty().id();
            let body = |h: &Handle<PlanetMaterial>| PlanetBody { materials: vec![h.clone()], ground: vec![], shell: None, ground_name: String::new(), atmo_name: String::new(), applied: None, radius: 1.0 };
            app.world_mut().spawn((GlobalTransform::IDENTITY, body(&a), ChildOf(gate)));
            app.world_mut().spawn((GlobalTransform::IDENTITY, body(&b), ChildOf(live_gate)));
            app.world_mut().spawn((GlobalTransform::IDENTITY, body(&c)));
            app.update();
            let w = |app: &App, h: &Handle<PlanetMaterial>| app.world().resource::<Assets<PlanetMaterial>>().get(h).unwrap().params.shine.w;
            assert_eq!(w(&app, &a), crate::render::fog_objects::ghost::planet_linear(), "{profile:?}: out of sight");
            assert_eq!((w(&app, &b), w(&app, &c)), (1.0, 1.0), "{profile:?}: in sight and with no gate");
            app.world_mut().entity_mut(gate).remove::<crate::render::fog_objects::OutOfSight>();
            app.update();
            assert_eq!(w(&app, &a), 1.0, "{profile:?}: back in sight");
        }
    }

    fn run_update(profile: super::RenderProfile) -> super::PlanetParams {
        run_update_with(profile, Vec3::new(0.0, 0.0, 10.0), false, false)
    }

    /// `own`: the two lights are the map's (`MapLightSource`) and a stray third light (a viewer's or the menu
    /// scene's, brightest of all) is present. `many`: nine more of the map's lights and one that is switched off.
    fn run_update_with(profile: super::RenderProfile, eye: Vec3, own: bool, many: bool) -> super::PlanetParams {
        use super::*;
        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Scenery);
        app.insert_resource(effects)
            .insert_resource(profile)
            .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 1))
            .init_resource::<Assets<PlanetMaterial>>()
            .add_systems(Update, update);
        let handle = app.world_mut().resource_mut::<Assets<PlanetMaterial>>().add(PlanetMaterial {
            params: base_params(),
            texture: None,
            albedo: None,
            relief: None,
            clouds: None,
            city: None,
            bump: None, light: None, emission: None, specular: None,
            alpha: AlphaMode::Opaque,
        });
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::from(Transform::from_translation(eye))));
        let light = |lux: f32, colour: Color, from: Vec3| {
            (DirectionalLight { illuminance: lux, color: colour, ..default() }, GlobalTransform::from(Transform::IDENTITY.looking_to(-from, Vec3::Y)))
        };
        let a = app.world_mut().spawn(light(6000.0, Color::srgb(1.0, 0.5, 0.25), Vec3::Y)).id();
        let b = app.world_mut().spawn(light(1500.0, Color::srgb(0.2, 0.4, 1.0), Vec3::NEG_Y)).id();
        if own {
            for e in [a, b] {
                app.world_mut().entity_mut(e).insert(crate::shared::match_markers::MapLightSource(true));
            }
            app.world_mut().spawn(light(9000.0, Color::WHITE, Vec3::X));
        }
        if many {
            app.insert_resource(GlobalAmbientLight { color: Color::srgb(0.25, 0.5, 0.0), ..default() });
            for direction in [Vec3::Z, Vec3::X, Vec3::NEG_X].into_iter().cycle().take(9) {
                app.world_mut().spawn((light(1500.0, Color::srgb(0.25, 0.5, 0.75), direction), crate::shared::match_markers::MapLightSource(true)));
            }
            app.world_mut().spawn((light(0.0, Color::BLACK, Vec3::NEG_Z), crate::shared::match_markers::MapLightSource(true)));
        }
        app.world_mut().spawn((
            GlobalTransform::IDENTITY,
            PlanetBody { materials: vec![handle.clone()], ground: vec![], shell: None, ground_name: String::new(), atmo_name: String::new(), applied: None, radius: 1.0 },
        ));
        app.update();
        app.world().resource::<Assets<PlanetMaterial>>().get(&handle).unwrap().params
    }

    /// Stock: every map light at its own (sRGB) colour and full weight (the engine's fixed pipeline). Refit
    /// keeps its linear colours, key x1.2 and fill x0.315.
    #[test]
    fn stock_lights_planets_with_both_map_lights_at_full_weight() {
        let stock = run_update(super::RenderProfile::Stock);
        assert_eq!(stock.mode.y, 1.0);
        let (k, f) = (stock.dcol0.truncate(), stock.dcol1.truncate());
        let c = |c: Color| { let l = c.to_srgba(); Vec3::new(l.red, l.green, l.blue) };
        assert!(k.abs_diff_eq(c(Color::srgb(1.0, 0.5, 0.25)), 1e-5), "{k:?}");
        assert!(f.abs_diff_eq(c(Color::srgb(0.2, 0.4, 1.0)), 1e-5), "{f:?}");
        assert!(stock.dvec0.truncate().abs_diff_eq(Vec3::Y, 1e-5) && stock.dvec1.truncate().abs_diff_eq(Vec3::NEG_Y, 1e-5));
        let refit = run_update(super::RenderProfile::Refit);
        assert_eq!((stock.base.w, stock.stock), (0.5, Vec4::new(0.0, 0.0, 0.0, 0.75)), "the engine's planet material; no map, no scene ambient");
        assert_eq!(refit.mode.y, 0.0);
        assert!((refit.dcol0.w - super::SUN).abs() < 1e-6);
        let lin = Color::srgb(0.2, 0.4, 1.0).to_linear();
        assert!((refit.dcol1.x - lin.red * super::FILL).abs() < 1e-5, "Refit keeps linear light colours");
    }

    /// The planet takes the lights the hulls take: with the map's own lights present a stray directional
    /// light does not light planets, and the direction is the hull shader's (`GlobalTransform::back`).
    #[test]
    fn stock_planet_ignores_non_map_lights_refit_keeps_all() {
        let p = run_update_with(super::RenderProfile::Stock, Vec3::new(0.0, 0.0, 10.0), true, false);
        assert!(p.dvec0.truncate().abs_diff_eq(Vec3::Y, 1e-5) && p.dvec1.truncate().abs_diff_eq(Vec3::NEG_Y, 1e-5), "{:?} {:?}", p.dvec0, p.dvec1);
        assert!(p.dcol0.truncate().abs_diff_eq(Vec3::new(1.0, 0.5, 0.25), 1e-5), "the stray 9000 lux light must not be the key");
        let r = run_update_with(super::RenderProfile::Refit, Vec3::new(0.0, 0.0, 10.0), true, false);
        assert!(r.dvec0.truncate().abs_diff_eq(Vec3::X, 1e-5), "Refit keeps every light: the 9000 lux one is the key");
    }

    #[test]
    fn stock_planets_receive_all_eleven_active_map_lights() {
        let p = run_update_with(super::RenderProfile::Stock, Vec3::Z * 10.0, true, true);
        let dirs: Vec<_> = [p.dvec0, p.dvec1].into_iter().chain(p.extra_dvec)
            .filter(|dir| *dir != Vec4::ZERO).collect();
        assert_eq!(dirs.len(), 11);
        assert!(p.stock.abs_diff_eq(Vec4::new(0.25, 0.5, 0.0, 0.75), 1e-5), "the map's ambient is added: {:?}", p.stock);
        for want in [Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::X, Vec3::NEG_X] {
            assert!(dirs.iter().any(|dir| dir.truncate().abs_diff_eq(want, 1e-5)));
        }
        let r = run_update_with(super::RenderProfile::Refit, Vec3::Z * 10.0, true, true);
        assert_eq!(r.extra_dcol, [Vec4::ZERO; super::EXTRA_DIRS]);
    }

    /// Camera state belongs to the render view. Stock shading is view-independent.
    #[test]
    fn planet_material_params_do_not_depend_on_the_camera() {
        for profile in [super::RenderProfile::Stock, super::RenderProfile::Refit] {
            let a = run_update_with(profile, Vec3::new(0.0, 0.0, 10.0), true, false);
            let b = run_update_with(profile, Vec3::new(-300.0, 40.0, -90.0), true, false);
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
        }
        let src = include_str!("planet.wesl").replace("\r\n", "\n");
        let stock = src.split("fn stock(").nth(1).unwrap().split("\n}\n").next().unwrap();
        assert!(!stock.contains("view.world_position"), "the Stock look must not read the camera");
    }

    // ---- Cities (RND-12) ----

    /// The pass's alpha (read from the executable, static): 0.4 x clamp((P - value) k), P = pop / heavy + 1 / k. An empty planet shows nothing
    /// for the stock alloc values (the smallest is 1/34, above 1/k for k = 35), a full one 0x66 everywhere.
    #[test]
    fn city_alpha_follows_the_engines_formula() {
        let (heavy, k) = (5000.0, 35.0);
        assert_eq!(super::city_alpha(1.0 / 34.0, 0.0, heavy, k), 0);
        assert_eq!(super::city_alpha(1.0, heavy, heavy, k), 0x66);
        assert_eq!(super::city_alpha(1.0, heavy * 3.0, heavy, k), 0x66, "above heavy it clamps");
        // Half full: a town whose value is 0.5 is fully on, one at 0.6 is off.
        assert_eq!(super::city_alpha(0.5, 2500.0, heavy, k), 0x66);
        assert_eq!(super::city_alpha(0.6, 2500.0, heavy, k), 0);
        // Inside the ramp 1/k wide below the value's share.
        let mid = super::city_alpha(0.5 + 0.5 / k, 2500.0, heavy, k);
        assert!(mid > 0 && mid < 0x66, "{mid}");
    }

    #[test]
    fn alloc_value_is_the_mean_of_the_channels() {
        let a = super::AllocArray::from_rgba(2, 1, &[255, 255, 255, 255, 0, 0, 0, 255]).unwrap();
        assert_eq!(a.values, vec![1.0, 0.0]);
        assert!(super::AllocArray::from_rgba(0, 1, &[]).is_none());
        assert!(super::AllocArray::from_rgba(2, 2, &[0; 4]).is_none());
        let px = a.paint(5000.0, 5000.0, 35.0);
        assert_eq!(px.len(), 8);
        assert_eq!(&px[..3], &[255, 255, 255]);
        assert_eq!(px[3], 0x66, "a full colony shows its town of value 1");
    }

    /// The drawn population (read from the executable, static) rises 200 a second, snaps down, and a new owner's race waits for the
    /// old one to fade out.
    #[test]
    fn drawn_population_eases_as_the_engine_does() {
        let mut d = super::Drawn::default();
        d.step(None, 1000.0, 1.0);
        assert_eq!(d, super::Drawn::default(), "a neutral planet draws nothing new");
        d.step(Some("fx"), 1000.0, 1.0);
        assert_eq!((d.race.as_deref(), d.pop), (Some("fx"), 200.0));
        for _ in 0..3 {
            d.step(Some("fx"), 1000.0, 1.0);
        }
        assert_eq!(d.pop, 800.0);
        d.step(Some("fx"), 1000.0, 1.0);
        assert_eq!(d.pop, 1000.0);
        d.step(Some("fx"), 100.0, 0.01);
        assert_eq!(d.pop, 100.0, "above the real population it snaps down");
        d.step(Some("other"), 5000.0, 0.25);
        assert_eq!((d.race.as_deref(), d.pop), (Some("fx"), 50.0), "the old race fades first");
        d.step(Some("other"), 5000.0, 0.25);
        assert_eq!((d.race.as_deref(), d.pop), (Some("fx"), 0.0), "the swap needs the population below 0");
        d.step(Some("other"), 5000.0, 0.25);
        assert_eq!((d.race.as_deref(), d.pop), (Some("other"), 0.0));
        d.step(Some("other"), 5000.0, 0.25);
        assert_eq!(d.pop, 50.0);
    }

    fn view_with(owner: sta_sim::PlayerId, pop: Option<i32>, race: Option<&str>) -> sta_sim::WorldView {
        use sta_sim::{EntityId, Fixed};
        let mut v = sta_sim::WorldView::default();
        v.units.push(sta_sim::UnitView {
            id: EntityId(5),
            def: sta_sim::ContentKey::NONE,
            owner,
            pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: sta_sim::view::UnitFlags::SELECTABLE,
            progress: None,
        });
        if let Some(p) = pop {
            v.colonies.push(sta_sim::colony::ColonyView { id: EntityId(5), population: Fixed::from_int(p), max_population: Fixed::from_int(5000), colonizer: None });
        }
        if let Some(r) = race {
            v.attrs.seats.push(sta_sim::attrs::SeatView { player: owner, race: Some(r.into()), ..Default::default() });
        }
        v
    }

    /// The selection logic: an owned, populated planet gives its owner's race and population; an uncolonized one has
    /// population 0; a neutral one no race; a planet the view does not hold nothing.
    /// The clouds are tinted by the race and population the cities are drawn at, not the sim's: a planet just taken
    /// by another race still shows the old race fading out.
    #[test]
    fn the_tint_follows_the_drawn_race_and_population() {
        use sta_sim::{EntityId, PlayerId};
        let v = view_with(PlayerId(1), Some(1000), Some("fx"));
        let cities = |seen| super::PlanetCities {
            layers: Vec::new(),
            drawn: super::Drawn { race: Some("old".into()), pop: 300.0 },
            seen,
            painted: None,
        };
        assert_eq!(super::atmosphere_state(Some(&cities(true)), &v, EntityId(5)), Some((Some("old".into()), 300.0)));
        assert_eq!(super::atmosphere_state(Some(&cities(false)), &v, EntityId(5)), None);
        assert_eq!(super::atmosphere_state(None, &v, EntityId(5)), Some((Some("fx".into()), 1000.0)));
    }

    #[test]
    fn colony_state_reads_owner_race_and_population() {
        use sta_sim::{EntityId, PlayerId};
        let v = view_with(PlayerId(1), Some(1000), Some("fx"));
        assert_eq!(super::colony_state(&v, EntityId(5)), Some((Some("fx".into()), 1000.0)));
        let v = view_with(PlayerId(1), None, Some("fx"));
        assert_eq!(super::colony_state(&v, EntityId(5)), Some((Some("fx".into()), 0.0)));
        let v = view_with(sta_sim::world::NEUTRAL, None, None);
        assert_eq!(super::colony_state(&v, EntityId(5)), Some((None, 0.0)));
        assert_eq!(super::colony_state(&v, EntityId(6)), None);
    }

    /// The races with cities come from the race ODFs' `cityTextureName` and `numCities`; a race that sets the key to
    /// nothing has none; the absence of `numCities` means 10.
    #[test]
    fn city_races_come_from_the_race_odfs() {
        let (races, _) = sta_content::Races::load_with(&mut |name, version| {
            if version != 0 {
                return None;
            }
            match name.trim_end_matches(".odf") {
                "races" => Some("numberofraces=3\nrace0=a\nrace1=b\nrace2=c".into()),
                "a" => Some("name=Alpha\ncityTextureName=\"ECFR\"\nnumCities=35.0".into()),
                "b" => Some("name=beta\ncityTextureName=\"BORG\"".into()),
                "c" => Some("name=gamma\ncityTextureName=\"\"".into()),
                _ => None,
            }
        });
        let cities = super::CityRaces::from_loader(&races, sta_content::Profile::Sta2Classic, &mut |name, version| {
            if version != 0 {
                return None;
            }
            match name.trim_end_matches(".odf") {
                "a" => Some("name=Alpha\ncityTextureName=\"ECFR\"\nnumCities=35.0\nnumCities=12.0".into()),
                "b" => Some("name=beta\ncityTextureName=\"BORG\"".into()),
                "c" => Some("name=gamma\ncityTextureName=\"\"".into()),
                _ => None,
            }
        });
        assert_eq!(cities.get("ALPHA"), Some(&super::CityRace { texture: "ECFR".into(), count: 35.0 }));
        assert_eq!(cities.get("beta"), Some(&super::CityRace { texture: "BORG".into(), count: 10.0 }));
        assert_eq!(cities.get("gamma"), None);
    }

    /// #1790: a race ODF without `cityTextureName` takes the engine's default stem in the Armada II family, none in
    /// STA64's own profile; Armada I reads no such key, so no race there has cities (read from the executable, static).
    #[test]
    fn an_absent_city_texture_takes_the_default_stem_in_the_armada_two_family_only() {
        let load = |name: &str, version: usize| -> Option<String> {
            if version != 0 {
                return None;
            }
            match name.trim_end_matches(".odf") {
                "races" => Some("numberofraces=3\nrace0=a\nrace1=b\nrace2=c".into()),
                "a" => Some("name=alpha\nnumCities=20.0".into()),
                "b" => Some("name=beta\ncityTextureName=\"OWN\"".into()),
                "c" => Some("name=gamma\ncityTextureName=\"\"".into()),
                _ => None,
            }
        };
        let (races, _) = sta_content::Races::load_with(&mut |n, v| load(n, v));
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let cities = super::CityRaces::from_loader(&races, profile, &mut |n, v| load(n, v));
            assert_eq!(cities.get("alpha"), Some(&super::CityRace { texture: super::DEFAULT_CITY_STEM.into(), count: 20.0 }), "{profile:?}");
            assert_eq!(cities.get("beta").map(|c| c.texture.as_str()), Some("OWN"));
            assert_eq!(cities.get("gamma"), None, "{profile:?}: set to nothing, no layer");
        }
        let native = super::CityRaces::from_loader(&races, sta_content::Profile::Native, &mut |n, v| load(n, v));
        assert_eq!((native.get("alpha"), native.get("beta").map(|c| c.texture.as_str())), (None, Some("OWN")));
        let a1 = super::CityRaces::from_loader(&races, sta_content::Profile::Sta1Classic, &mut |n, v| load(n, v));
        assert_eq!((a1.get("alpha"), a1.get("beta")), (None, None), "Armada I has no city layer");
    }

    /// The city layer is a third mesh per hemisphere (mode.z 3) in both looks.
    #[test]
    fn city_shader_has_both_looks() {
        let src = include_str!("planet.wesl");
        assert!(src.contains("fn stock_city") && src.contains("fn city_night") && src.contains("if p.mode.z > 2.5"));
    }

    /// City lights, then clouds, then halo, on a small and a big planet and from every side: the half of the city
    /// layer that faces the camera too.
    #[test]
    fn a_planets_layers_are_drawn_in_a_fixed_order() {
        let bias = |layer: f32| {
            let m = super::PlanetMaterial {
                params: super::PlanetParams { mode: Vec4::new(layer, 0.0, layer, 0.0), ..default() },
                texture: None,
                albedo: None,
                relief: None,
                clouds: None,
                city: None,
                bump: None, light: None, emission: None, specular: None,
                alpha: AlphaMode::Blend,
            };
            <super::PlanetMaterial as bevy::pbr::Material>::depth_bias(&m)
        };
        let (shell, halo, city) = (bias(1.0), bias(2.0), bias(3.0));
        for radius in [1.0, 5000.0] {
            let centre = |mesh: Mesh| Vec3::from(mesh.get_aabb().unwrap().center);
            let shell_at = centre(space::sphere(0, 4, 4, radius * 1.01));
            let halo_at = centre(space::sphere(0, 4, 4, radius * 1.03));
            for city_at in [0, 1].map(|half| centre(super::city_half(half, radius))) {
                for toward_camera in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z, Vec3::ONE.normalize()] {
                    // As the transparent pass sorts: nearer to the camera and a larger bias are drawn later.
                    let place = |centre: Vec3, bias: f32| centre.dot(toward_camera) + bias;
                    let (c, s, h) = (place(city_at, city), place(shell_at, shell), place(halo_at, halo));
                    assert!(c < s && s < h, "radius {radius} from {toward_camera}: {c} {s} {h}");
                }
            }
        }
    }

    // ---- The city layers in a running app (RND-12) ----

    /// An uncompressed top-left 32-bit TGA of our own, for the test mount.
    fn tga(w: u16, h: u16, rgba: &[u8]) -> Vec<u8> {
        let mut out = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        out.extend([w as u8, (w >> 8) as u8, h as u8, (h >> 8) as u8, 32, 0x28]);
        for px in rgba.chunks_exact(4) {
            out.extend([px[2], px[1], px[0], px[3]]);
        }
        out
    }

    /// A mount holding race `TEST`'s textures: a white development picture and a 2x2 alloc picture whose texels have the
    /// values 1.0, 140/255, 0.8 and 0.0.
    fn city_mount(tag: &str) -> sta_vfs::Vfs {
        let dir = std::env::temp_dir().join(format!("sta64-rnd12-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("textures")).unwrap();
        let white = [255u8; 16];
        let alloc: Vec<u8> = [255u8, 140, 204, 0].iter().flat_map(|&v| [v, v, v, 255]).collect();
        for h in 1..=2 {
            std::fs::write(dir.join(format!("textures/PD_TEST{h}.tga")), tga(2, 2, &white)).unwrap();
            std::fs::write(dir.join(format!("textures/PD_TESTalloc{h}.tga")), tga(2, 2, &alloc)).unwrap();
        }
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("test".into(), dir).unwrap();
        vfs
    }

    fn test_races() -> super::CityRaces {
        let (races, _) = sta_content::Races::load_with(&mut |name, version| match (name.trim_end_matches(".odf"), version) {
            ("races", 0) => Some("numberofraces=1\nrace0=a".into()),
            ("a", 0) => Some("name=fx\ncityTextureName=\"TEST\"\nnumCities=10.0".into()),
            _ => None,
        });
        super::CityRaces::from_loader(&races, sta_content::Profile::Native, &mut |name, version| match (name.trim_end_matches(".odf"), version) {
            ("a", 0) => Some("name=fx\ncityTextureName=\"TEST\"\nnumCities=10.0".into()),
            _ => None,
        })
    }

    struct Held(std::sync::Arc<sta_sim::WorldView>);

    impl sta_sim::WorldSource for Held {
        sta_sim::stateless_source!();
        fn view(&self) -> std::sync::Arc<sta_sim::WorldView> {
            self.0.clone()
        }
        fn step(&mut self, _: &[sta_sim::command::Command]) -> sta_sim::TickOutput {
            sta_sim::TickOutput { view: self.0.clone(), events: Vec::new() }
        }
    }

    fn city_app(tag: &str, first: sta_sim::WorldView) -> App {
        planet_app(tag, first, true)
    }

    /// As [`city_app`]; `ground` false: a planet with a cloud shell and no ground.
    fn planet_app(tag: &str, first: sta_sim::WorldView, ground: bool) -> App {
        use super::*;
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<PlanetMaterial>()
            .init_resource::<crate::render::textures::TextureCache>()
            .insert_resource(test_races())
            .insert_resource(crate::shared::mounted::Mounted(city_mount(tag)))
            .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 1))
            .insert_resource(crate::sim_link::SimLink::new(Box::new(Held(std::sync::Arc::new(first))), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)))
            .add_systems(Update, update_cities);
        let mut materials = app.world_mut().resource_mut::<Assets<PlanetMaterial>>();
        let mut add = || materials.add(PlanetMaterial { params: base_params(), texture: None, albedo: None, relief: None, clouds: None, city: None, bump: None, light: None, emission: None, specular: None, alpha: AlphaMode::Opaque });
        let body = if ground {
            let ground: Vec<_> = (0..2).map(|_| add()).collect();
            PlanetBody { materials: ground.clone(), ground, shell: None, ground_name: String::new(), atmo_name: String::new(), applied: None, radius: 1.0 }
        } else {
            let shell = add();
            PlanetBody { materials: vec![shell.clone()], ground: Vec::new(), shell: Some(shell), ground_name: String::new(), atmo_name: String::new(), applied: None, radius: 1.0 }
        };
        app.world_mut().spawn((PlanetColony(sta_sim::EntityId(5)), body));
        app.update();
        app
    }

    /// Mission start: the map load drops the menu scene's sim link while a frame runs. Commands flushed between
    /// the two colony systems must skip the second one, not panic on its missing `Res<SimLink>`.
    #[test]
    fn colony_systems_skip_a_sim_link_dropped_between_them() {
        use super::*;
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<PlanetMaterial>()
            .init_resource::<crate::render::textures::TextureCache>()
            .insert_resource(test_races())
            .insert_resource(crate::shared::mounted::Mounted(city_mount("dropped-link")))
            .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 1))
            .insert_resource(crate::sim_link::SimLink::new(Box::new(Held(std::sync::Arc::new(fx(2500)))), Box::new(sta_sim::command::LocalRouter::new()), sta_sim::PlayerId(0)))
            .add_systems(Update, colony_systems())
            .add_systems(
                Update,
                (|mut commands: Commands| commands.remove_resource::<crate::sim_link::SimLink>())
                    .after(update_cities)
                    .before(tint_atmospheres),
            );
        app.update();
        assert!(app.world().get_resource::<crate::sim_link::SimLink>().is_none());
        app.update();
    }

    fn feed(app: &mut App, view: sta_sim::WorldView) {
        app.world_mut().resource_mut::<crate::sim_link::SimLink>().feed(std::sync::Arc::new(view));
    }

    /// One frame in which the sim ran `ticks` ticks.
    fn frame(app: &mut App, ticks: u32) {
        let mut clock = app.world_mut().resource_mut::<crate::clock::AnimClock>();
        clock.advance_idle(1.0 / 30.0 * ticks.max(1) as f64);
        for _ in 0..ticks {
            clock.ticked();
        }
        app.update();
    }

    fn drawn(app: &mut App) -> super::Drawn {
        app.world_mut().query::<&super::PlanetCities>().single(app.world()).unwrap().drawn.clone()
    }

    fn layer_entities(app: &mut App) -> Vec<Entity> {
        app.world_mut().query::<&super::PlanetCities>().single(app.world()).unwrap().layers.iter().map(|l| l.entity).collect()
    }

    fn layer_image(app: &mut App, h: usize) -> Option<Handle<Image>> {
        app.world_mut().query::<&super::PlanetCities>().single(app.world()).unwrap().layers[h].alloc.clone()
    }

    fn visible(app: &App, e: Entity) -> bool {
        *app.world().get::<Visibility>(e).unwrap() == Visibility::Inherited
    }

    fn fx(pop: i32) -> sta_sim::WorldView {
        view_with(sta_sim::PlayerId(1), Some(pop), Some("fx"))
    }

    /// The first sight of a colony draws it as it is (the coordinator's decision: a loaded save or a joined game does
    /// not fill in); the layers are made, hidden until painted, and painted with the alloc picture's texels for that
    /// population.
    #[test]
    fn a_colony_seen_for_the_first_time_is_drawn_as_it_is() {
        let mut app = city_app("first", fx(2500));
        let layers = layer_entities(&mut app);
        assert_eq!(layers.len(), 2);
        assert!(layers.iter().all(|&e| !visible(&app, e)), "hidden until painted");
        for &e in &layers {
            let mesh = app.world().resource::<Assets<Mesh>>().get(&app.world().get::<Mesh3d>(e).unwrap().0).unwrap();
            assert!(Vec3::from(mesh.get_aabb().unwrap().center).length() < 1e-3, "sorted by the planet's centre");
        }
        frame(&mut app, 0);
        assert_eq!(drawn(&mut app), super::Drawn { race: Some("fx".into()), pop: 2500.0 }, "no fill-in at first sight");
        assert!(layers.iter().all(|&e| visible(&app, e)));
        // P = 2500 / 5000 + 1 / 10 = 0.6: value 1.0 and 0.8 are off, 140/255 is mid-ramp, 0 is fully on (0x66).
        for h in 0..2 {
            let handle = layer_image(&mut app, h).unwrap();
            let img = app.world().resource::<Assets<Image>>().get(&handle).unwrap();
            let data = img.data.clone().unwrap();
            assert_eq!(data, vec![255, 255, 255, 0, 255, 255, 255, 52, 255, 255, 255, 0, 255, 255, 255, 0x66]);
            let layer = app.world_mut().query::<&super::PlanetCities>().single(app.world()).unwrap().layers[h].material.clone();
            let m = app.world().resource::<Assets<super::PlanetMaterial>>();
            assert!(m.get(&layer).unwrap().texture.is_some() && m.get(&layer).unwrap().city.is_some());
        }
    }

    /// A colony founded while the planet is watched fills in at 200 a second of simulation time.
    #[test]
    fn a_colony_founded_while_watched_fills_in_gradually() {
        let mut app = city_app("founded", fx(0));
        frame(&mut app, 0);
        assert_eq!(drawn(&mut app).pop, 0.0);
        let layers = layer_entities(&mut app);
        assert!(layers.iter().all(|&e| !visible(&app, e)), "nothing to show at population 0");
        feed(&mut app, fx(1000));
        frame(&mut app, 30);
        assert_eq!(drawn(&mut app).pop, 200.0);
        assert!(layers.iter().all(|&e| visible(&app, e)));
        frame(&mut app, 30);
        assert_eq!(drawn(&mut app).pop, 400.0);
    }

    /// A planet with clouds and no ground draws no cities but eases its drawn population all the same, so its cloud
    /// tint comes in as a colony grows, as on a planet with ground.
    #[test]
    fn a_planet_without_ground_eases_what_its_clouds_are_tinted_by() {
        let mut app = planet_app("shell-only", fx(0), false);
        frame(&mut app, 0);
        assert!(layer_entities(&mut app).is_empty(), "no city layers without ground");
        feed(&mut app, fx(1000));
        frame(&mut app, 30);
        assert_eq!(drawn(&mut app).pop, 200.0, "eased, not the sim's 1000");
        let cities = app.world_mut().query::<&super::PlanetCities>().single(app.world()).unwrap();
        let view = fx(1000);
        assert_eq!(super::atmosphere_state(Some(cities), &view, sta_sim::EntityId(5)), Some((Some("fx".into()), 200.0)));
    }

    /// An unowned planet seen first, colonized later: still no snap, it fills in.
    #[test]
    fn a_neutral_planet_colonized_later_fills_in() {
        let mut app = city_app("neutral", view_with(sta_sim::world::NEUTRAL, None, None));
        frame(&mut app, 0);
        assert_eq!(drawn(&mut app), super::Drawn::default());
        feed(&mut app, fx(3000));
        frame(&mut app, 30);
        assert_eq!(drawn(&mut app).pop, 200.0, "no snap: it rises by one step");
        frame(&mut app, 30);
        assert_eq!(drawn(&mut app).pop, 400.0);
    }

    /// Simulation time, not wall time: no rise while the sim is paused (wall time runs on), double speed rises twice
    /// as fast per wall second.
    #[test]
    fn the_drawn_population_follows_simulation_time() {
        let mut app = city_app("simtime", fx(0));
        frame(&mut app, 0);
        feed(&mut app, fx(4000));
        for _ in 0..5 {
            frame(&mut app, 0);
        }
        assert_eq!(drawn(&mut app).pop, 0.0, "paused: five wall frames of one tick's length each, no rise");
        // A wall second at normal speed (30 ticks) and at double speed (60 ticks).
        frame(&mut app, 30);
        assert_eq!(drawn(&mut app).pop, 200.0);
        frame(&mut app, 60);
        assert_eq!(drawn(&mut app).pop, 600.0, "double speed rises twice as fast");
    }

    /// A planet that is gone from the view loses its lights, and its next first sight snaps again.
    #[test]
    fn a_planet_that_leaves_the_view_hides_its_cities() {
        let mut app = city_app("gone", fx(2500));
        frame(&mut app, 0);
        let layers = layer_entities(&mut app);
        assert!(layers.iter().all(|&e| visible(&app, e)));
        feed(&mut app, sta_sim::WorldView::default());
        frame(&mut app, 0);
        assert!(layers.iter().all(|&e| !visible(&app, e)));
        assert_eq!(drawn(&mut app), super::Drawn::default());
        feed(&mut app, fx(4000));
        frame(&mut app, 0);
        assert_eq!(drawn(&mut app).pop, 4000.0, "snaps again");
        assert!(layers.iter().all(|&e| visible(&app, e)));
    }

    /// A repaint whose texels are the same uploads nothing; a different one does.
    #[test]
    fn an_unchanged_picture_is_not_uploaded_again() {
        let mut app = city_app("upload", fx(2500));
        frame(&mut app, 0);
        let handle = layer_image(&mut app, 0).unwrap();
        let sentinel = vec![7u8; 16];
        app.world_mut().resource_mut::<Assets<Image>>().get_mut(&handle).unwrap().data = Some(sentinel.clone());
        feed(&mut app, fx(2501));
        frame(&mut app, 1);
        assert_eq!(drawn(&mut app).pop, 2501.0);
        assert_eq!(app.world().resource::<Assets<Image>>().get(&handle).unwrap().data, Some(sentinel), "same texels: skipped");
        feed(&mut app, fx(1000));
        frame(&mut app, 1);
        assert_ne!(app.world().resource::<Assets<Image>>().get(&handle).unwrap().data.as_deref(), Some(&[7u8; 16][..]), "other texels: uploaded");
    }

    /// The remount drops the cached alloc pictures.
    #[test]
    fn a_new_mount_repaints_from_the_new_pictures() {
        let mut app = city_app("remount", fx(2500));
        frame(&mut app, 0);
        let handle = layer_image(&mut app, 0).unwrap();
        let sentinel = vec![7u8; 16];
        app.world_mut().resource_mut::<Assets<Image>>().get_mut(&handle).unwrap().data = Some(sentinel);
        app.world_mut().resource_mut::<crate::shared::mounted::Mounted>().set_changed();
        frame(&mut app, 0);
        assert_ne!(app.world().resource::<Assets<Image>>().get(&handle).unwrap().data.as_deref(), Some(&[7u8; 16][..]));
    }

    /// Races sharing a key answer as `Races::get` does: the playable one, whatever the file order.
    #[test]
    fn a_shared_race_key_prefers_the_playable_definition() {
        let load = |name: &str, version: usize| -> Option<String> {
            if version != 0 {
                return None;
            }
            match name.trim_end_matches(".odf") {
                "races" => Some("numberofraces=2\nrace0=observer\nrace1=federation".into()),
                "observer" => Some("name=federation\ncityTextureName=\"OBS\"".into()),
                "federation" => Some("name=federation\ninstantActionSlot=2\ncityTextureName=\"ECFR\"\nnumCities=35.0".into()),
                _ => None,
            }
        };
        let (races, _) = sta_content::Races::load_with(&mut |n, v| load(n, v));
        let cities = super::CityRaces::from_loader(&races, sta_content::Profile::Sta2Classic, &mut |n, v| load(n, v));
        assert_eq!(cities.get("federation").map(|c| c.texture.as_str()), Some("ECFR"));
        assert_eq!(cities.get("observer").map(|c| c.texture.as_str()), Some("OBS"), "the stem first");
    }

    #[test]
    fn the_first_sight_snaps_only_an_owned_planet() {
        let mut d = super::Drawn::default();
        d.snap(None, 900.0);
        assert_eq!(d, super::Drawn::default());
        d.snap(Some("fx"), 900.0);
        assert_eq!((d.race.as_deref(), d.pop), (Some("fx"), 900.0));
    }

    #[test]
    fn simulation_time_is_the_ticks_since_the_last_frame() {
        let mut last = None;
        assert_eq!(super::sim_dt(&mut last, 100), 0.0);
        assert_eq!(super::sim_dt(&mut last, 100), 0.0, "paused");
        assert!((super::sim_dt(&mut last, 130) - 1.0).abs() < 1e-6);
        assert_eq!(super::sim_dt(&mut last, 5), 0.0, "a new map starts the counter again");
        assert!((super::sim_dt(&mut last, 35) - 1.0).abs() < 1e-6);
    }

    /// The Stock look turns the cloud shell on relative to its ground: the shell's local yaw (relative to the turning
    /// planet) is the factor times the ground's angle, in the ground's sense. The Refit look leaves the shell on the
    /// ground.
    #[test]
    fn stock_clouds_run_ahead_of_the_ground_and_refit_keeps_its_own() {
        use super::*;
        for (profile, stock) in [(RenderProfile::Stock, true), (RenderProfile::Refit, false)] {
            let mut app = App::new();
            let mut effects = ProfileEffects::default();
            effects.register_stock(Effect::Scenery);
            app.insert_resource(effects)
                .insert_resource(profile)
                .insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Bench { step: 1.0 / sta_sim::TICK_HZ as f64 }, 1))
                .add_systems(Update, turn_clouds);
            let shell = app.world_mut().spawn((Transform::IDENTITY, CloudSpin { factor: 0.5, ground_rate: 0.4 })).id();
            for _ in 0..sta_sim::TICK_HZ * 2 {
                let mut clock = app.world_mut().resource_mut::<crate::clock::AnimClock>();
                for _ in 0..clock.begin_frame(0.0) {
                    clock.ticked();
                }
                clock.end_frame();
                app.update();
            }
            // Two seconds of a ground at 0.4 rad/s: 0.8 rad.
            let (axis, angle) = app.world().get::<Transform>(shell).unwrap().rotation.to_axis_angle();
            let signed = if axis.y < 0.0 { -angle } else { angle };
            let want = if stock { 0.5 * 0.8 } else { 0.0 };
            assert!((signed - want).abs() < 1e-3, "{profile:?}: {signed} vs {want}");
        }
    }

    /// The sphere meshes are front-facing from outside (counter-clockwise, Bevy's front), so a planet draws the near
    /// wall of each sphere and the city layer sits just outside the ground. Triangles also wind with their normals.
    #[test]
    fn sphere_meshes_face_outward_and_the_city_layer_sits_outside_the_ground() {
        use bevy::mesh::{Indices, VertexAttributeValues};
        let mesh = crate::render::space::sphere(0, 2, 2, 1.0);
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
        let Some(VertexAttributeValues::Float32x3(nrm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!("normals") };
        let Some(Indices::U32(idx)) = mesh.indices() else { panic!("indices") };
        let mut inward = 0;
        let mut outward = 0;
        for t in idx.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(pos[i as usize]));
            let n = (b - a).cross(c - a);
            if n.length() < 1e-9 {
                continue;
            }
            // Counter-clockwise is front in Bevy: the front's normal is `n`.
            if n.dot(a + b + c) < 0.0 {
                inward += 1;
            } else {
                outward += 1;
            }
            // The stored vertex normals agree with the front.
            assert!(n.dot(Vec3::from(nrm[t[0] as usize])) > 0.0, "normal against the winding");
        }
        assert!(outward > 0 && inward == 0, "inward {inward}, outward {outward}");
        const { assert!(super::CITY_RADIUS > 1.0) };
    }

    /// A cloud shell over a ground takes its recipe surface and keeps blending, so that the Stock look, switched to
    /// later, draws its clouds over the ground; a shell alone stays opaque.
    #[test]
    fn a_recipe_surface_leaves_the_shells_blend_alone() {
        use bevy::ecs::system::RunSystemOnce;
        use super::PlanetMaterial;
        for (ground, blend) in [("rock", AlphaMode::Blend), ("", AlphaMode::Opaque)] {
            let mut w = World::new();
            w.insert_resource(crate::shared::mounted::Mounted(sta_vfs::Vfs::default()));
            let mut surfaces = crate::render::surfaces::Surfaces::default();
            surfaces.insert_ready("clouds");
            w.insert_resource(surfaces);
            w.init_resource::<Assets<PlanetMaterial>>();
            let shell = w.resource_mut::<Assets<PlanetMaterial>>().add(PlanetMaterial {
                params: super::base_params(), texture: None, albedo: None, relief: None, clouds: None, city: None,
                bump: None, light: None, emission: None, specular: None, alpha: blend,
            });
            w.spawn(super::PlanetBody { materials: vec![shell.clone()], ground: vec![], shell: Some(shell.clone()), ground_name: ground.into(), atmo_name: "clouds".into(), applied: None, radius: 1.0 });
            w.run_system_once(super::apply_surfaces).unwrap();
            let m = w.resource::<Assets<PlanetMaterial>>().get(&shell).unwrap();
            assert_eq!(m.params.mode.x, 3.0, "the shell took the recipe surface");
            assert_eq!(m.alpha, blend, "ground {ground:?}");
        }
    }

    // ---- STA64_groundAlphaGlow: which hemispheres may glow ----

    /// A 24-bit TGA of our own: no alpha channel.
    fn tga24(w: u16, h: u16, rgb: &[u8]) -> Vec<u8> {
        let mut out = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        out.extend([w as u8, (w >> 8) as u8, h as u8, (h >> 8) as u8, 24, 0x20]);
        for px in rgb.chunks_exact(3) {
            out.extend([px[2], px[1], px[0]]);
        }
        out
    }

    /// The glow flag each hemisphere's material carries after `spawn`, for a ground whose first half has an alpha
    /// channel and whose second half has none.
    fn glow_flags(key_on: bool, first: &[u8], second: Vec<u8>) -> Vec<f32> {
        use super::*;
        let dir = std::env::temp_dir().join(format!("sta64-groundglow-{key_on}-{}-{}", first[3], std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("textures")).unwrap();
        std::fs::write(dir.join("textures/Glowy1.tga"), tga(2, 2, &first.repeat(4))).unwrap();
        std::fs::write(dir.join("textures/Glowy2.tga"), second).unwrap();
        let mut vfs = sta_vfs::Vfs::default();
        vfs.push_dir("test".into(), dir).unwrap();
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(Assets::<Mesh>::default());
        world.insert_resource(Assets::<PlanetMaterial>::default());
        let parent = world.spawn_empty().id();
        let odf = sta_odf::resolve("p", &mut |_| Some(format!("groundTextureName = Glowy\ngroundDistance = 3\nSTA64_groundAlphaGlow = {}", key_on as u8))).unwrap();
        let mut keys = PlanetKeys::from_odf(&odf);
        keys.atmosphere_texture = String::new();
        let mut cache = crate::render::textures::TextureCache::default();
        let mut images = Assets::<Image>::default();
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<PlanetMaterial>::default();
        let mut loader = crate::render::textures::Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: bevy::image::CompressedImageFormats::NONE };
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        spawn(&mut commands, &mut meshes, &mut materials, &mut loader, &keys, 10.0, None, parent);
        materials.iter().filter(|(_, m)| m.params.mode.x == 0.0 && m.params.mode.z == 0.0 && m.texture.is_some()).map(|(_, m)| m.params.ground_glow.x).collect()
    }

    /// With the key on, only a half whose own texture has an alpha channel glows: a texture without one reads as
    /// alpha 1 and would light the whole planet. With the key off nothing does.
    #[test]
    fn ground_alpha_glow_only_for_a_texture_with_alpha() {
        let no_alpha = || tga24(2, 2, &[10, 20, 30].repeat(4));
        let mut on = glow_flags(true, &[10, 20, 30, 128], no_alpha());
        on.sort_by(f32::total_cmp);
        assert_eq!(on, [0.0, 1.0], "one half with alpha glows, the half without does not");
        assert_eq!(glow_flags(false, &[10, 20, 30, 128], no_alpha()), [0.0, 0.0], "key off: nothing glows");
        // A 32-bit texture whose alpha is 255 everywhere says nothing: it does not glow either.
        assert_eq!(glow_flags(true, &[10, 20, 30, 255], tga(2, 2, &[10, 20, 30, 255].repeat(4))), [0.0, 0.0]);
    }
}
