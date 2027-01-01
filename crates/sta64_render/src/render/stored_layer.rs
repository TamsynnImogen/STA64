//! The stored layer (trial for #2949): see-through drawings of the Stock look added and blended as stored numbers.
//!
//! The originals add and blend glows in the stored (display) numbers of the frame: two layers of 60 give 120. A
//! camera whose picture is `Rgba8UnormSrgb` blends in light, so the same two layers give 85. The layer is a second
//! camera on the scene camera's target that draws only [`STORED_LAYER`]:
//!
//! 1. its picture is `Rgba8Unorm`, cleared to nothing, so the GPU adds and blends the numbers as written;
//! 2. it has the scene camera's target and MSAA, so it tests against the scene's depth without clearing it;
//! 3. a material that draws into it sees the picture's format in its pipeline key ([`stored_out`]) and writes stored
//!    numbers (`STORED_OUT` in its shader). All of them blend "source + destination x (1 - alpha)", so the layer
//!    holds the summed light `S` and the coverage `A`;
//! 4. [`composite`], after the layer's passes, writes `stored(scene) x (1 - A) + S`, clipped at full, to the output.
//!
//! The layer camera's own output is skipped; the composite writes the output in its place. Without a layer camera
//! nothing here runs, and a material in the scene camera's picture draws as before.
//!
//! Trial state: `fx/stock_shots.wesl` knows `STORED_OUT`, and `sprites/sprite.wesl` when [`preview_sprites`] asks for it. The game makes a layer camera only when
//! [`ENV`] asks for one ([`requested`]); nothing a player can set turns it on.

use bevy::asset::{load_embedded_asset, AssetServer};
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{Camera3dDepthLoadOp, CameraOutputMode, ClearColorConfig, CompositingSpace};
use bevy::core_pipeline::core_3d::main_transparent_pass_3d;
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::core_pipeline::FullscreenShader;
use bevy::prelude::*;
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, CachedRenderPipelineId, ColorTargetState, ColorWrites,
    FragmentState, PipelineCache, RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages, SpecializedRenderPipeline,
    SpecializedRenderPipelines, TextureFormat, TextureSampleType,
};
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::sync_world::RenderEntity;
use bevy::render::view::ViewTarget;
use bevy::render::{Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;

use crate::render::fx::stock_shots::StockShotMaterial;
use crate::render::post::{Aa, PostFx};
use crate::render::render_scale::SceneScaled;
pub use crate::shared::camera::StoredLayerCamera;
use crate::shared::camera::{ActionCamera, MainCamera};

/// The render layer of what is drawn in stored numbers. The layer camera draws only this layer; without one the
/// scene camera takes it into its own layers.
pub const STORED_LAYER: usize = 6;

/// The trial's switch: `STA64_STORED_LAYER=1` makes the map's cameras draw through the layer. For headless frames
/// and the frame-time comparison only.
pub const ENV: &str = "STA64_STORED_LAYER";

/// Trial: `STA64_STORED_LAYER_SPRITES=1` also draws sprite nodes (nebula puffs, running lights) and particles through the layer. A
/// switch of its own, so that frames show the shots alone and both; it goes with [`ENV`].
pub fn preview_sprites() -> bool {
    static ON: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var("STA64_STORED_LAYER_SPRITES").as_deref() == Ok("1"));
    *ON
}

/// Trial: particles (a ship's exhaust) are made for the layer when both switches are on at the start; their material is
/// chosen once, so the performance run's toggle does not move it back.
pub fn particles_in_layer() -> bool {
    requested() && preview_sprites()
}

/// Whether the environment asks for the layer.
pub fn requested() -> bool {
    std::env::var(ENV).as_deref() == Ok("1")
}

/// The picture format of the layer camera: 8 bits per channel, written and blended as they are.
pub const LAYER_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// Whether a pipeline for a view of `format` writes stored numbers: a material's `specialize` asks this of
/// `key.mesh_key.target_format()` and sets `STORED_OUT` in its fragment shader.
pub fn stored_out(format: TextureFormat) -> bool {
    format == LAYER_FORMAT
}

/// What a layer camera of the scene camera `scene` is made of, but for its target, MSAA, projection and place:
/// those are the scene camera's. `order` is above the scene camera's.
pub fn camera(scene: Entity, order: isize) -> impl Bundle {
    (
        StoredLayerCamera { scene },
        // Tests against the scene's depth and leaves it as it is.
        Camera3d { depth_load_op: Camera3dDepthLoadOp::Load, ..default() },
        Camera { order, clear_color: ClearColorConfig::Custom(Color::NONE), output_mode: CameraOutputMode::Skip, ..default() },
        // Bevy picks `Rgba8Unorm` for a camera that asks for this; for a 3D camera it changes nothing else.
        CompositingSpace::Srgb,
        Tonemapping::None,
        DebandDither::Disabled,
        RenderLayers::layer(STORED_LAYER),
    )
}

/// Whether the map's scene camera draws its see-through things through the layer. Off unless [`ENV`] is set at the
/// start; the performance run's `stored-layer` toggle sets it too.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct StoredLayerSwitch(pub bool);

/// A drawing [`switch`] moved into the layer, to move it back.
#[derive(Component)]
struct InStoredLayer;

/// A layer camera [`switch`] made, and takes away again.
#[derive(Component)]
struct Switched;

/// The layer camera's order: above the map's scene camera (1).
pub const LAYER_ORDER: isize = 2;

/// Whether the layer may draw: asked for, the Stock picture, and nothing after the scene's passes that works on the
/// scene camera's picture alone (a tonemapper, FXAA or SMAA, a vignette, an exposure, a colour fringe).
fn wanted(on: StoredLayerSwitch, stock: bool, fx: Option<&PostFx>) -> bool {
    on.0 && stock && fx.is_none_or(|fx| fx.tonemapping.is_none() && fx.aa == Aa::Off && !fx.vignette && !fx.auto_exposure && !fx.chromatic)
}

/// Keep a layer camera under every map scene camera while the layer is [`wanted`], with the things that draw in
/// stored numbers on its layer; take both away again when it is not, so that everything draws as without the layer.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn switch(
    mut commands: Commands,
    on: Res<StoredLayerSwitch>,
    fx: Option<Res<PostFx>>,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    scenes: Query<(Entity, &SceneScaled, &bevy::camera::RenderTarget, &Projection, &Msaa), MainCamera>,
    layers: Query<(Entity, &StoredLayerCamera), With<Switched>>,
    drawings: Query<
        (Entity, Option<&RenderLayers>, Has<InStoredLayer>, Has<MeshMaterial3d<StockShotMaterial>>),
        Or<(With<MeshMaterial3d<StockShotMaterial>>, With<MeshMaterial3d<crate::render::sprites::material::SpriteMaterial>>)>,
    >,
    action: Query<(Entity, Option<&RenderLayers>), With<ActionCamera>>,
) {
    let want = wanted(*on, crate::render::post::stock_post(profile.as_deref(), effects.as_deref()), fx.as_deref());
    for (e, layer) in &layers {
        if !want || !scenes.contains(layer.scene) {
            commands.entity(e).try_despawn();
        }
    }
    if want {
        for (scene, scaled, target, projection, msaa) in &scenes {
            if !layers.iter().any(|(_, l)| l.scene == scene) {
                commands.spawn((camera(scene, LAYER_ORDER), Switched, scaled.clone(), target.clone(), projection.clone(), *msaa, ChildOf(scene)));
            }
        }
    }
    for (e, layers, moved, shot) in &drawings {
        // Sprite nodes only when their own switch asks for them.
        if !shot && !preview_sprites() {
            continue;
        }
        let plain = layers.is_none_or(|l| *l == RenderLayers::layer(0));
        if want && !moved && plain {
            commands.entity(e).try_insert((RenderLayers::layer(STORED_LAYER), InStoredLayer));
        } else if !want && moved {
            commands.entity(e).try_remove::<(RenderLayers, InStoredLayer)>();
        }
    }
    // The action view's small picture has no layer of its own: its camera draws the layer's things as before.
    let both = RenderLayers::from_layers(&[0, STORED_LAYER]);
    for (e, layers) in &action {
        if want && layers.is_none_or(|l| *l == RenderLayers::layer(0)) {
            commands.entity(e).try_insert(both.clone());
        } else if !want && layers == Some(&both) {
            commands.entity(e).try_remove::<RenderLayers>();
        }
    }
}

pub struct StoredLayerPlugin;

impl Plugin for StoredLayerPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "stored_layer.wesl");
        if !app.world().contains_resource::<StoredLayerSwitch>() {
            app.insert_resource(StoredLayerSwitch(requested()));
        }
        app.add_systems(Update, switch.after_weak(crate::render::profile::ProfileKey));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render
            .init_gpu_resource::<SpecializedRenderPipelines<StoredPipeline>>()
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(ExtractSchedule, extract)
            .add_systems(Render, prepare.in_set(RenderSystems::Prepare))
            .add_systems(Core3d, composite.in_set(Core3dSystems::PostProcess).after(main_transparent_pass_3d));
    }
}

/// A layer camera in the render world: its scene camera there.
#[derive(Component, Clone, Copy)]
struct LayerOf(Entity);

/// The composite's pipeline for this view's output.
#[derive(Component)]
struct LayerPipeline(CachedRenderPipelineId);

fn extract(mut commands: Commands, layers: Extract<Query<(RenderEntity, &StoredLayerCamera)>>, scenes: Extract<Query<RenderEntity>>) {
    for (e, layer) in &layers {
        let (Ok(mut c), Ok(scene)) = (commands.get_entity(e), scenes.get(layer.scene)) else { continue };
        c.insert(LayerOf(scene));
    }
}

#[derive(Resource)]
struct StoredPipeline {
    layout: BindGroupLayoutDescriptor,
    fullscreen: FullscreenShader,
    shader: Handle<Shader>,
}

fn init_pipeline(mut commands: Commands, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>) {
    let unfilterable = TextureSampleType::Float { filterable: false };
    let layout = BindGroupLayoutDescriptor::new(
        "stored layer composite",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_2d(unfilterable), texture_2d(unfilterable))),
    );
    commands.insert_resource(StoredPipeline { layout, fullscreen: fullscreen.clone(), shader: load_embedded_asset!(assets.as_ref(), "stored_layer.wesl") });
}

impl SpecializedRenderPipeline for StoredPipeline {
    /// The output's format.
    type Key = TextureFormat;

    fn specialize(&self, format: TextureFormat) -> RenderPipelineDescriptor {
        RenderPipelineDescriptor {
            label: Some("stored layer composite".into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: vec![],
                entry_point: Some("composite".into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                constants: vec![],
            }),
            ..default()
        }
    }
}

fn prepare(
    mut commands: Commands,
    views: Query<(Entity, &ViewTarget), With<LayerOf>>,
    pipeline: Option<Res<StoredPipeline>>,
    mut specialized: ResMut<SpecializedRenderPipelines<StoredPipeline>>,
    cache: Res<PipelineCache>,
) {
    let Some(pipeline) = pipeline else { return };
    for (entity, target) in &views {
        let Some(format) = target.out_texture_view_format() else { continue };
        commands.entity(entity).insert(LayerPipeline(specialized.specialize(&cache, &pipeline, format)));
    }
}

/// The scene's picture and the layer, into the output. Both pictures are resolved by now: the scene camera has
/// finished, and the layer's last pass has run.
fn composite(
    view: ViewQuery<(&ViewTarget, &LayerOf, &LayerPipeline)>,
    scenes: Query<&ViewTarget>,
    pipeline: Res<StoredPipeline>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (target, LayerOf(scene), LayerPipeline(id)) = view.into_inner();
    let (Ok(scene), Some(compiled)) = (scenes.get(*scene), cache.get_render_pipeline(*id)) else { return };
    let group = ctx.render_device().create_bind_group(
        "stored layer composite",
        &cache.get_bind_group_layout(&pipeline.layout),
        &[
            BindGroupEntry { binding: 0, resource: BindingResource::TextureView(scene.main_texture_view()) },
            BindGroupEntry { binding: 1, resource: BindingResource::TextureView(target.main_texture_view()) },
        ],
    );
    let Some(out) = target.out_texture_color_attachment(None) else { return };
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let desc = RenderPassDescriptor { label: Some("stored_layer_composite"), color_attachments: &[Some(out)], ..default() };
    let mut pass = ctx.command_encoder().begin_render_pass(&desc);
    let span = diagnostics.pass_span(&mut pass, "stored_layer_composite");
    pass.set_pipeline(compiled);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::profile::{Effect, ProfileEffects, RenderProfile};

    fn stock_effects() -> ProfileEffects {
        let mut e = ProfileEffects::default();
        e.register_stock(Effect::Post);
        e
    }

    #[test]
    fn the_layer_draws_only_when_asked_for_in_the_plain_stock_picture() {
        let (on, off) = (StoredLayerSwitch(true), StoredLayerSwitch(false));
        let plain = PostFx::default();
        assert!(!wanted(off, true, Some(&plain)), "not asked for: the game's picture as it was");
        assert!(wanted(on, true, Some(&plain)));
        assert!(wanted(on, true, Some(&PostFx { bloom: true, ..default() })), "the halo is in the scene's picture before the layer");
        assert!(!wanted(on, false, Some(&plain)), "not the Stock picture");
        for fx in [
            PostFx { tonemapping: Some(Tonemapping::AcesFitted), ..default() },
            PostFx { aa: Aa::Fxaa, ..default() },
            PostFx { vignette: true, ..default() },
            PostFx { auto_exposure: true, ..default() },
            PostFx { chromatic: true, ..default() },
        ] {
            assert!(!wanted(on, true, Some(&fx)), "{fx:?} works on the scene camera's picture alone");
        }
    }

    #[test]
    fn the_switch_makes_the_layer_camera_and_moves_the_shots_and_undoes_both() {
        let mut app = App::new();
        app.insert_resource(StoredLayerSwitch(true)).insert_resource(RenderProfile::Stock).insert_resource(stock_effects()).add_systems(Update, switch);
        let w = app.world_mut();
        let scene = w.spawn((Camera3d::default(), SceneScaled::default(), bevy::camera::RenderTarget::Window(bevy::window::WindowRef::Primary), Msaa::Sample2)).id();
        let shot = w.spawn(MeshMaterial3d::<StockShotMaterial>(Handle::default())).id();
        // A drawing that has layers of its own stays where it is.
        let elsewhere = w.spawn((MeshMaterial3d::<StockShotMaterial>(Handle::default()), RenderLayers::layer(1))).id();
        // A layer camera the switch did not make (a test's) is not its to remove.
        let foreign = w.spawn(camera(scene, 7)).id();
        app.update();
        app.update();
        let w = app.world_mut();
        let made: Vec<(Entity, Entity, Msaa, isize)> = w.query_filtered::<(Entity, &ChildOf, &Msaa, &Camera), With<Switched>>().iter(w).map(|(e, p, m, c)| (e, p.parent(), *m, c.order)).collect();
        assert_eq!(made.len(), 1, "one layer camera per scene camera, also after a second frame");
        assert_eq!((made[0].1, made[0].2, made[0].3), (scene, Msaa::Sample2, LAYER_ORDER), "the scene camera's child, with its MSAA");
        assert_eq!(w.get::<RenderLayers>(shot), Some(&RenderLayers::layer(STORED_LAYER)));
        assert_eq!(w.get::<RenderLayers>(elsewhere), Some(&RenderLayers::layer(1)));
        w.insert_resource(StoredLayerSwitch(false));
        app.update();
        let w = app.world_mut();
        assert_eq!(w.query_filtered::<(), With<Switched>>().iter(w).count(), 0, "switched off: no layer camera of the switch's");
        assert!(w.get::<RenderLayers>(shot).is_none(), "and the shot draws with the scene camera again");
        assert_eq!(w.get::<RenderLayers>(elsewhere), Some(&RenderLayers::layer(1)));
        assert!(w.get_entity(foreign).is_ok(), "another layer camera stays");
    }
}

#[cfg(test)]
#[path = "stored_layer_gpu.rs"]
mod gpu;
