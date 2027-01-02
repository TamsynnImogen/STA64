//! See-through drawings of the Stock look, added and blended as stored numbers (#2949, ADR 0009).
//!
//! The originals add and blend glows in the stored (display) numbers of the frame: two layers of 60 give 120
//! (measured on Armada II and the Roots engine; on model parts also on Armada I and Fleet Operations 4). A camera's
//! picture here is `Rgba8UnormSrgb`, which the GPU blends as light, so the same two layers give 85.
//!
//! [`transparent_pass`] stands in for Bevy's transparent pass in every 3D view. In a view that carries
//! [`StoredBlend`] it draws, in this order:
//!
//! 1. what is blended as light and belongs to the scene (a material of Bevy's own), in Bevy's order;
//! 2. what is blended as stored numbers, in Bevy's order, into a picture of [`STORED_FORMAT`] that starts as a copy
//!    of the scene's and tests against the scene's depth; that picture then becomes the scene's;
//! 3. the overlays (selection marks, bars, hover frames, order lines), blended as light, on top.
//!
//! The HUD is drawn by the same camera after all passes, or by the composite camera (`render_scale.rs`), as in any
//! other look: nothing here lies over it. A view without the component, and a frame with nothing of step 2 in view,
//! is drawn by one pass exactly as Bevy draws it.
//!
//! A material takes part by calling [`specialize`] in its own `specialize` and by writing stored numbers in its
//! shader under `STORED_OUT`. Which view it is drawn in comes with the pipeline key: [`mark_views`] sets one bit
//! Bevy leaves free in the keys of the views that blend so.

use bevy::asset::{AssetServer, embedded_asset, load_embedded_asset};
use bevy::camera::Viewport;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, Transparent3d, main_transparent_pass_3d};
use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy::mesh::BaseMeshPipelineKey;
use bevy::pbr::{MeshPipelineKey, RenderMaterialInstances, ViewKeyCache, check_views_need_specialization};
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::camera::{DirtySpecializations, ExtractedCamera};
use bevy::render::diagnostic::RecordDiagnostics;
use bevy::render::render_phase::{DrawFunctions, PhaseItem, SortedRenderPhase, TrackedRenderPass, ViewSortedRenderPhases};
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, CachedRenderPipelineId, ColorTargetState, ColorWrites,
    CompareFunction, DepthStencilState, FragmentState, LoadOp, MultisampleState, Operations, PipelineCache, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipelineDescriptor, ShaderStages, SpecializedRenderPipeline, SpecializedRenderPipelines, StoreOp,
    TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages, TextureView,
};
use bevy::render::renderer::{RenderAdapter, RenderContext, RenderDevice, ViewQuery};
use bevy::render::sync_world::{MainEntity, MainEntityHashSet, RenderEntity};
use bevy::render::texture::{CachedTexture, TextureCache};
use bevy::render::view::{ExtractedView, RetainedViewEntity, ViewDepthStencilTexture, ViewTarget, prepare_view_targets};
use bevy::render::{Extract, ExtractSchedule, GpuResourceAppExt, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;
use std::ops::Range;

use crate::render::action_camera::OVERLAY_LAYER;
use crate::shared::camera::StillCamera;

/// The picture the stored numbers are added and blended in: 8 bits a channel, written and blended as they are.
pub const STORED_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// The view blends the see-through drawings of our own materials as stored numbers. [`choose`] keeps it on the 3D
/// cameras while the Stock look draws them.
#[derive(Component, Clone, Copy, Debug)]
pub struct StoredBlend;

/// The bit of a mesh pipeline key that says so: the lowest one neither Bevy's mesh pipeline nor its base key uses.
const STORED_KEY: MeshPipelineKey = {
    let free = !(MeshPipelineKey::all().bits() | BaseMeshPipelineKey::all().bits());
    assert!(free != 0, "Bevy's mesh pipeline key has no free bit left");
    MeshPipelineKey::from_bits_retain(1 << free.trailing_zeros())
};

/// For a material's `specialize`: in a view that blends stored numbers, a see-through drawing goes into the picture
/// that holds them, and its shader writes them (`STORED_OUT`).
pub fn specialize(descriptor: &mut RenderPipelineDescriptor, key: MeshPipelineKey) {
    let blend = key & MeshPipelineKey::BLEND_RESERVED_BITS;
    if !key.contains(STORED_KEY) || !(blend == MeshPipelineKey::BLEND_ALPHA || blend == MeshPipelineKey::BLEND_PREMULTIPLIED_ALPHA) {
        return;
    }
    if let Some(f) = descriptor.fragment.as_mut()
        && let Some(Some(target)) = f.targets.first_mut()
    {
        target.format = STORED_FORMAT;
        f.shader_defs.push("STORED_OUT".into());
    }
}

/// Put [`StoredBlend`] on every 3D camera the Stock look's picture is made for: the sky's, the scene's and the action
/// view's. A still camera shows a picture as it is.
#[allow(clippy::type_complexity)]
fn choose(
    mut commands: Commands,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    switches: Option<Res<crate::render::quality::PerfSwitches>>,
    cameras: Query<(Entity, Has<StoredBlend>), (With<Camera3d>, Without<StillCamera>)>,
) {
    let stock = crate::render::post::stock_post(profile.as_deref(), effects.as_deref()) && !switches.is_some_and(|s| s.blend_light);
    for (e, has) in &cameras {
        match (stock, has) {
            (true, false) => {
                commands.entity(e).try_insert(StoredBlend);
            }
            (false, true) => {
                commands.entity(e).try_remove::<StoredBlend>();
            }
            _ => {}
        }
    }
}

pub struct StoredBlendPlugin;

impl Plugin for StoredBlendPlugin {
    fn build(&self, app: &mut App) {
        // An app that draws nothing has nothing to blend.
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "stored_blend.wesl");
        app.add_systems(Update, choose.after_weak(crate::render::profile::ProfileKey));
        let render = app.sub_app_mut(RenderApp);
        // Bevy's pass draws every item into the scene's picture, which an item made for the stored numbers does not
        // fit. Should a Bevy upgrade leave nothing to replace, no view is marked and everything draws as light.
        match render.remove_systems_in_set(Core3d, main_transparent_pass_3d, ScheduleCleanupPolicy::RemoveSystemsOnly) {
            Ok(1..) => {}
            other => {
                warn!("the transparent pass could not be replaced ({other:?}); glows are added as light");
                return;
            }
        }
        render
            .init_resource::<Overlays>()
            .init_gpu_resource::<SpecializedRenderPipelines<Screen>>()
            .add_systems(RenderStartup, init_screen)
            .add_systems(ExtractSchedule, extract)
            .add_systems(
                Render,
                (
                    (unmark_views.before(check_views_need_specialization), mark_views.after(check_views_need_specialization)).in_set(RenderSystems::PrepareAssets),
                    prepare.in_set(RenderSystems::PrepareResources).after(prepare_view_targets),
                ),
            )
            .add_systems(Core3d, transparent_pass.in_set(Core3dSystems::MainPass).after(main_transparent_pass_3d));
    }
}

/// The drawings on the overlay layer.
#[derive(Resource, Default)]
struct Overlays(MainEntityHashSet);

#[allow(clippy::type_complexity)]
fn extract(
    mut commands: Commands,
    mut overlays: ResMut<Overlays>,
    cameras: Extract<Query<(RenderEntity, Has<StoredBlend>), With<Camera3d>>>,
    drawings: Extract<Query<(Entity, &RenderLayers), With<Mesh3d>>>,
) {
    for (e, stored) in &cameras {
        let Ok(mut c) = commands.get_entity(e) else { continue };
        if stored {
            c.insert(StoredBlend);
        } else {
            c.remove::<(StoredBlend, StoredTargets)>();
        }
    }
    overlays.0.clear();
    let layer = RenderLayers::layer(OVERLAY_LAYER);
    overlays.0.extend(drawings.iter().filter(|(_, l)| l.intersects(&layer)).map(|(e, _)| MainEntity::from(e)));
}

/// Take our bit off before Bevy compares each view's key with the one it would make now.
fn unmark_views(mut keys: ResMut<ViewKeyCache>) {
    for key in keys.values_mut() {
        key.remove(STORED_KEY);
    }
}

/// Put our bit on the keys of the views that blend stored numbers, and have a view's drawings specialized again when
/// that changed. A view whose picture is not the plain 8-bit one (HDR, a tonemapper in the shaders) keeps blending as
/// light, and so does one whose sample count the adapter does not have for [`STORED_FORMAT`].
#[allow(clippy::type_complexity)]
fn mark_views(
    views: Query<(&ExtractedView, &Msaa), (With<StoredBlend>, With<ExtractedCamera>)>,
    screen: Option<Res<Screen>>,
    mut keys: ResMut<ViewKeyCache>,
    mut dirty: ResMut<DirtySpecializations>,
    mut marked: Local<HashSet<RetainedViewEntity>>,
) {
    let mut now = HashSet::default();
    for (view, msaa) in &views {
        let id = view.retained_view_entity;
        let Some(key) = keys.get_mut(&id) else { continue };
        let plain = matches!(view.target_format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Bgra8UnormSrgb) && !key.contains(MeshPipelineKey::TONEMAP_IN_SHADER);
        if plain && screen.as_ref().is_some_and(|s| s.samples.contains(&msaa.samples())) {
            key.insert(STORED_KEY);
            now.insert(id);
        }
    }
    dirty.views.extend(now.symmetric_difference(&marked));
    *marked = now;
}

/// The two full-screen steps.
#[derive(Resource)]
struct Screen {
    layout: BindGroupLayoutDescriptor,
    fullscreen: FullscreenShader,
    shader: Handle<Shader>,
    /// The sample counts [`STORED_FORMAT`] can be drawn with here.
    samples: Vec<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Step {
    /// The scene's picture into the stored one, at the start of its pass.
    Store { samples: u32 },
    /// The stored picture back into the scene's.
    Show { samples: u32, format: TextureFormat },
}

fn init_screen(mut commands: Commands, assets: Res<AssetServer>, adapter: Res<RenderAdapter>, fullscreen: Res<FullscreenShader>) {
    let layout = BindGroupLayoutDescriptor::new(
        "stored blend",
        &BindGroupLayoutEntries::single(ShaderStages::FRAGMENT, texture_2d(TextureSampleType::Float { filterable: false })),
    );
    let flags = adapter.get_texture_format_features(STORED_FORMAT).flags;
    let samples = [1, 2, 4, 8].into_iter().filter(|n| flags.sample_count_supported(*n)).collect();
    commands.insert_resource(Screen { layout, fullscreen: fullscreen.clone(), shader: load_embedded_asset!(assets.as_ref(), "stored_blend.wesl"), samples });
}

impl SpecializedRenderPipeline for Screen {
    type Key = Step;

    fn specialize(&self, step: Step) -> RenderPipelineDescriptor {
        let (entry, format, samples, depth) = match step {
            // The pass has the scene's depth attached; this drawing leaves it alone.
            Step::Store { samples } => (
                "store",
                STORED_FORMAT,
                samples,
                Some(DepthStencilState {
                    format: CORE_3D_DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(CompareFunction::Always),
                    stencil: default(),
                    bias: default(),
                }),
            ),
            Step::Show { samples, format } => ("show", format, samples, None),
        };
        RenderPipelineDescriptor {
            label: Some(format!("stored blend {entry}").into()),
            layout: vec![self.layout.clone()],
            vertex: self.fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs: vec![],
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
                constants: vec![],
            }),
            depth_stencil: depth,
            multisample: MultisampleState { count: samples, ..default() },
            ..default()
        }
    }
}

/// A view's stored picture and the steps' pipelines.
#[derive(Component)]
struct StoredTargets {
    picture: CachedTexture,
    /// The multisampled picture, resolved into `picture`.
    sampled: Option<CachedTexture>,
    store: CachedRenderPipelineId,
    /// Into the scene's finished picture, when nothing is drawn after it.
    show: CachedRenderPipelineId,
    /// Into the multisampled one, for the overlays to be drawn on.
    show_under: CachedRenderPipelineId,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn prepare(
    mut commands: Commands,
    views: Query<(Entity, &ExtractedView, &ViewTarget, &Msaa), With<StoredBlend>>,
    phases: Res<ViewSortedRenderPhases<Transparent3d>>,
    keys: Res<ViewKeyCache>,
    screen: Option<Res<Screen>>,
    mut pipelines: ResMut<SpecializedRenderPipelines<Screen>>,
    mut cache: ResMut<PipelineCache>,
    device: Res<RenderDevice>,
    mut textures: ResMut<TextureCache>,
) {
    let Some(screen) = screen else { return };
    for (entity, view, target, msaa) in &views {
        let id = view.retained_view_entity;
        if !keys.get(&id).is_some_and(|k| k.contains(STORED_KEY)) || phases.get(&id).is_none_or(|p| p.items.is_empty()) {
            commands.entity(entity).remove::<StoredTargets>();
            continue;
        }
        let (samples, format) = (msaa.samples(), target.main_texture_format());
        let mut texture = |label, sample_count, usage| {
            let size = target.main_texture().size();
            textures.get(&device, TextureDescriptor { label: Some(label), size, mip_level_count: 1, sample_count, dimension: TextureDimension::D2, format: STORED_FORMAT, usage, view_formats: &[] })
        };
        let picture = texture("stored_blend_picture", 1, TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING);
        let sampled = (samples > 1).then(|| texture("stored_blend_sampled", samples, TextureUsages::RENDER_ATTACHMENT));
        let mut pipeline = |step| {
            let id = pipelines.specialize(&cache, &screen, step);
            // Without these no glow is drawn at all: wait for them, as Bevy does for its own last step.
            cache.block_on_render_pipeline(id);
            id
        };
        let targets = StoredTargets {
            picture,
            sampled,
            store: pipeline(Step::Store { samples }),
            show: pipeline(Step::Show { samples: 1, format }),
            show_under: pipeline(Step::Show { samples, format }),
        };
        commands.entity(entity).insert(targets);
    }
}

/// Where an item of the transparent phase is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// With the scene, blended as light, before the stored numbers.
    Scene,
    Stored,
    /// On top of both, blended as light.
    Top,
}

/// The phase's items by place, as runs of consecutive items that keep Bevy's order.
#[derive(Default, Debug)]
struct Plan {
    scene: Vec<Range<usize>>,
    stored: Vec<Range<usize>>,
    top: Vec<Range<usize>>,
}

/// Sort batches (their length in items and their place, in the phase's order) into a [`Plan`].
fn plan(batches: impl Iterator<Item = (usize, Place)>) -> Plan {
    let mut plan = Plan::default();
    let mut at = 0;
    for (len, place) in batches {
        let runs = match place {
            Place::Scene => &mut plan.scene,
            Place::Stored => &mut plan.stored,
            Place::Top => &mut plan.top,
        };
        match runs.last_mut() {
            Some(last) if last.end == at => last.end = at + len,
            _ => runs.push(at..at + len),
        }
        at += len;
    }
    plan
}

/// The phase's batches with their places. An item Bevy draws without a material (a gizmo) is an overlay: the game's
/// only ones are the strategic view's.
fn batches<'a>(
    phase: &'a SortedRenderPhase<Transparent3d>,
    cache: &'a PipelineCache,
    overlays: &'a Overlays,
    materials: &'a RenderMaterialInstances,
) -> impl Iterator<Item = (usize, Place)> + 'a {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (_, item) = phase.items.get_index(at)?;
        // As Bevy steps through a phase: a batch stands for as many items as its range is long.
        let len = item.batch_range().len().max(1);
        at += len;
        let target = cache.get_render_pipeline_descriptor(item.pipeline).fragment.as_ref().and_then(|f| f.targets.first()).and_then(Option::as_ref);
        let place = if target.is_some_and(|t| t.format == STORED_FORMAT) {
            Place::Stored
        } else if overlays.0.contains(&item.main_entity()) || !materials.instances.contains_key(&item.main_entity()) {
            Place::Top
        } else {
            Place::Scene
        };
        Some((len, place))
    })
}

/// Draw `runs` of a phase's items, as `SortedRenderPhase::render_range` does, with the draw functions prepared once.
fn draw<'w>(pass: &mut TrackedRenderPass<'w>, world: &'w World, view: Entity, phase: &SortedRenderPhase<Transparent3d>, runs: &[Range<usize>]) {
    let functions = world.resource::<DrawFunctions<Transparent3d>>();
    let mut functions = functions.write();
    functions.prepare(world);
    for run in runs {
        let mut at = run.start;
        while at < run.end {
            let Some((_, item)) = phase.items.get_index(at) else { break };
            at += item.batch_range().len().max(1);
            if item.batch_range().is_empty() {
                continue;
            }
            if let Some(function) = functions.get_mut(item.draw_function())
                && let Err(err) = function.draw(world, pass, view, item)
            {
                error!("Error encountered while rendering the transparent phase {err:?}");
                return;
            }
        }
    }
}

/// The transparent pass of a 3D view (module notes).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn transparent_pass(
    world: &World,
    view: ViewQuery<(&ExtractedCamera, &ExtractedView, &ViewTarget, &ViewDepthStencilTexture, Option<&StoredTargets>)>,
    phases: Res<ViewSortedRenderPhases<Transparent3d>>,
    screen: Option<Res<Screen>>,
    cache: Res<PipelineCache>,
    overlays: Res<Overlays>,
    materials: Res<RenderMaterialInstances>,
    mut ctx: RenderContext,
) {
    let entity = view.entity();
    let (camera, extracted, target, depth, targets) = view.into_inner();
    let Some(phase) = phases.get(&extracted.retained_view_entity).filter(|p| !p.items.is_empty()) else { return };
    let viewport: Option<&Viewport> = camera.viewport.as_ref();
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut plan = plan(batches(phase, &cache, &overlays, &materials));
    if plan.stored.is_empty() {
        plan.scene = std::iter::once(0..phase.items.len()).collect();
        plan.top.clear();
    }

    let as_light = |ctx: &mut RenderContext, label: &'static str, runs: &[Range<usize>]| {
        if runs.is_empty() {
            return;
        }
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(target.get_color_attachment())],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        let span = diagnostics.pass_span(&mut pass, label);
        if let Some(viewport) = viewport {
            pass.set_camera_viewport(viewport);
        }
        draw(&mut pass, world, entity, phase, runs);
        span.end(&mut pass);
    };

    as_light(&mut ctx, "main_transparent_pass_3d", &plan.scene);
    if plan.stored.is_empty() {
        return;
    }
    let (Some(targets), Some(screen)) = (targets, screen) else { return };
    let under = !plan.top.is_empty() && targets.sampled.is_some();
    let (Some(store), Some(show)) = (cache.get_render_pipeline(targets.store), cache.get_render_pipeline(if under { targets.show_under } else { targets.show })) else { return };
    let layout = cache.get_bind_group_layout(&screen.layout);
    let group = |ctx: &RenderContext, picture: &TextureView| {
        ctx.render_device().create_bind_group("stored blend", &layout, &[BindGroupEntry { binding: 0, resource: BindingResource::TextureView(picture) }])
    };
    // Every pixel is written before anything is read, so what the pictures held does not matter.
    let fresh = |store| Operations { load: LoadOp::Clear(default()), store };

    {
        let scene = group(&ctx, target.main_texture_view());
        let picture = &targets.picture.default_view;
        let colour = match &targets.sampled {
            Some(sampled) => RenderPassColorAttachment { view: &sampled.default_view, depth_slice: None, resolve_target: Some(picture), ops: fresh(StoreOp::Discard) },
            None => RenderPassColorAttachment { view: picture, depth_slice: None, resolve_target: None, ops: fresh(StoreOp::Store) },
        };
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("stored_blend_pass"),
            color_attachments: &[Some(colour)],
            depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
            ..default()
        });
        let span = diagnostics.pass_span(&mut pass, "stored_blend_pass");
        pass.set_render_pipeline(store);
        pass.set_bind_group(0, &scene, &[]);
        pass.draw(0..3, 0..1);
        if let Some(viewport) = viewport {
            pass.set_camera_viewport(viewport);
        }
        draw(&mut pass, world, entity, phase, &plan.stored);
        span.end(&mut pass);
    }
    {
        let stored = group(&ctx, &targets.picture.default_view);
        let out = target.post_process_write();
        // With overlays to come, their multisampled picture is filled and the resolve writes the scene's, as Bevy's own
        // writeback does.
        let colour = match target.sampled_main_texture_view().filter(|_| under) {
            Some(sampled) => RenderPassColorAttachment { view: sampled, depth_slice: None, resolve_target: Some(out.destination), ops: fresh(StoreOp::Store) },
            None => RenderPassColorAttachment { view: out.destination, depth_slice: None, resolve_target: None, ops: fresh(StoreOp::Store) },
        };
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor { label: Some("stored_blend_show"), color_attachments: &[Some(colour)], ..default() });
        let span = diagnostics.pass_span(&mut pass, "stored_blend_show");
        pass.set_render_pipeline(show);
        pass.set_bind_group(0, &stored, &[]);
        pass.draw(0..3, 0..1);
        span.end(&mut pass);
    }
    as_light(&mut ctx, "overlay_pass", &plan.top);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::profile::{Effect, ProfileEffects, RenderProfile};

    #[test]
    fn items_keep_their_order_within_their_place() {
        use Place::*;
        let p = plan([(1, Scene), (3, Stored), (2, Stored), (1, Top), (1, Scene), (1, Stored), (2, Top)].into_iter());
        assert_eq!(p.scene, [0..1, 7..8]);
        assert_eq!(p.stored, [1..6, 8..9]);
        assert_eq!(p.top, [6..7, 9..11]);
    }

    #[test]
    fn only_a_see_through_drawing_in_a_marked_view_writes_stored_numbers() {
        let drawn = |key: MeshPipelineKey| {
            let target = ColorTargetState { format: TextureFormat::Rgba8UnormSrgb, blend: None, write_mask: ColorWrites::ALL };
            let mut d = RenderPipelineDescriptor { fragment: Some(FragmentState { targets: vec![Some(target)], ..default() }), ..default() };
            specialize(&mut d, key);
            let f = d.fragment.unwrap();
            (f.targets[0].as_ref().unwrap().format, f.shader_defs.len())
        };
        let (light, stored) = ((TextureFormat::Rgba8UnormSrgb, 0), (STORED_FORMAT, 1));
        assert_eq!(drawn(STORED_KEY | MeshPipelineKey::BLEND_ALPHA), stored);
        assert_eq!(drawn(STORED_KEY | MeshPipelineKey::BLEND_PREMULTIPLIED_ALPHA), stored);
        assert_eq!(drawn(STORED_KEY | MeshPipelineKey::MAY_DISCARD), light, "a cut-out part is solid");
        assert_eq!(drawn(MeshPipelineKey::BLEND_ALPHA), light, "another view");
    }

    #[test]
    fn the_stock_looks_cameras_blend_stored_numbers_and_give_it_up_with_the_look() {
        let mut app = App::new();
        let mut effects = ProfileEffects::default();
        effects.register_stock(Effect::Post);
        app.insert_resource(RenderProfile::Stock).insert_resource(effects).add_systems(Update, choose);
        let w = app.world_mut();
        let scene = w.spawn(Camera3d::default()).id();
        let action = w.spawn((Camera3d::default(), crate::shared::camera::ActionCamera)).id();
        let sky = w.spawn((Camera3d::default(), crate::shared::camera::BackgroundCamera)).id();
        let still = w.spawn((Camera3d::default(), StillCamera)).id();
        app.update();
        let has = |app: &App| [scene, action, sky, still].map(|e| app.world().get::<StoredBlend>(e).is_some());
        assert_eq!(has(&app), [true, true, true, false]);
        app.insert_resource(RenderProfile::Refit);
        app.update();
        assert_eq!(has(&app), [false; 4]);
    }
}

#[cfg(test)]
#[path = "stored_blend_gpu.rs"]
mod gpu;
