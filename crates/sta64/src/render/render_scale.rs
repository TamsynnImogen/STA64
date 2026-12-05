//! The 3D render scale (#1141): the map's scene drawn at a lower resolution than the window and
//! scaled up to it, while the HUD, text and menus stay at the window's own resolution.
//!
//! The cost of the 3D view on a high-density display grows with its pixel count (transparent
//! nebula layers drawn over each other, multisampled passes and their writeback). With a scale
//! below 1 the map's two window cameras (the background camera and the scene camera,
//! [`crate::map`]) draw into one shared offscreen image of the scaled size, and a composite camera
//! lays that image over the window with a linear filter. The composite camera is the window's
//! highest-order camera, so the UI (the HUD, text, menus, the strategic view's symbols) is drawn
//! by it, at the window's resolution, over the scaled picture.
//!
//! The image's render target carries a scale factor that makes its logical size the window's
//! logical size: everything that works in logical pixels with the scene camera (the cursor's ray,
//! world-to-screen positions of bars, rings and markers, the strategic view) sees the same numbers
//! as when the camera draws to the window. At scale 1 the cameras draw to the window directly, as
//! before, and there is no composite camera.
//!
//! What draws with the scene camera is scaled with it: the overlay layer (selection rings, hull
//! and shield bars, the grid), which is part of the 3D scene, not of the UI.
//!
//! The headless frame and performance runs draw the same way into their offscreen image
//! (`bench/pair_view.rs` makes that image the cameras' output); its scale factor is 1, so
//! [`RenderScale::Automatic`] draws them at full size.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{CameraUpdateSystems, ClearColorConfig, ImageRenderTarget, RenderTarget};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::window::{PrimaryWindow, WindowRef};

/// The layer of the composite picture; only the composite camera draws it.
pub const COMPOSITE_LAYER: usize = 28;
/// The composite camera's order: above the map's scene camera (1), so the UI is drawn by it.
pub const COMPOSITE_ORDER: isize = 2;

/// The player's choice: the resolution the 3D view is drawn at.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderScale {
    /// The display's logical resolution on a high-density display (one 3D pixel per point, as a
    /// display at scale 1 draws), the window's own resolution otherwise.
    #[default]
    Automatic,
    /// This percentage of the window's resolution per axis (100: the window's own).
    Percent(u8),
}

impl RenderScale {
    /// The choices the options screen offers, in its order.
    pub const ALL: [RenderScale; 4] = [RenderScale::Automatic, RenderScale::Percent(100), RenderScale::Percent(75), RenderScale::Percent(50)];

    /// The settings file's value.
    pub fn key(self) -> String {
        match self {
            RenderScale::Automatic => "auto".to_owned(),
            RenderScale::Percent(p) => p.to_string(),
        }
    }

    /// The settings file's value read back: `auto` or a percentage the screen offers.
    pub fn from_key(key: &str) -> Option<RenderScale> {
        Self::ALL.into_iter().find(|s| s.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The options screen's text for the choice (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            RenderScale::Automatic => "Automatic",
            RenderScale::Percent(100) => "Native",
            RenderScale::Percent(75) => "75%",
            RenderScale::Percent(50) => "50%",
            RenderScale::Percent(_) => "Custom",
        }
    }

    /// The fraction of the output's physical resolution (per axis) the 3D view is drawn at, for
    /// an output of this scale factor.
    pub fn factor(self, scale_factor: f32) -> f32 {
        match self {
            RenderScale::Automatic if scale_factor > 1.0 => 1.0 / scale_factor,
            RenderScale::Automatic => 1.0,
            RenderScale::Percent(p) => f32::from(p.clamp(10, 100)) / 100.0,
        }
    }

    /// The startup choice from the environment (`STA64_RENDER_SCALE=auto|100|75|50`), for runs
    /// with no settings file (the performance runs); unset or unknown: automatic.
    pub fn from_env() -> RenderScale {
        std::env::var("STA64_RENDER_SCALE").ok().and_then(|v| RenderScale::from_key(&v)).unwrap_or_default()
    }
}

/// The scaled picture for an output of `physical` pixels at `scale_factor`: its size, and the
/// scale factor of its render target that gives it the output's logical size. `None` when the
/// 3D view is drawn at the output's own size (or the output has none yet).
pub fn plan(physical: UVec2, scale_factor: f32, scale: RenderScale) -> Option<(UVec2, f32)> {
    if physical.x == 0 || physical.y == 0 {
        return None;
    }
    let factor = scale.factor(scale_factor);
    let size = (physical.as_vec2() * factor).round().as_uvec2().max(UVec2::ONE);
    if size == physical {
        return None;
    }
    // Logical width of the picture = the output's: size.x / s = physical.x / scale_factor.
    Some((size, scale_factor * size.x as f32 / physical.x as f32))
}

/// A camera that draws the 3D view to `output` (a window, or the headless runs' image), through
/// the scaled picture when the render scale asks for one. The plugin owns its `RenderTarget`.
#[derive(Component, Clone, Debug)]
pub struct SceneScaled {
    pub output: RenderTarget,
}

impl Default for SceneScaled {
    fn default() -> Self {
        SceneScaled { output: RenderTarget::Window(WindowRef::Primary) }
    }
}

/// The camera that lays the scaled picture over the output (and draws the UI).
#[derive(Component)]
pub struct CompositeCamera;

/// The composite camera's picture of the scaled image.
#[derive(Component)]
pub struct CompositePicture;

/// The scaled picture, while one is drawn.
#[derive(Resource, Default)]
pub struct ScenePicture {
    pub image: Option<Handle<Image>>,
}

/// The camera the UI over the 3D view is drawn by: the composite camera while the scene is
/// scaled, else the scene camera itself.
pub fn ui_camera(composite: &Query<Entity, With<CompositeCamera>>, scene: Entity) -> Entity {
    composite.iter().next().unwrap_or(scene)
}

pub struct RenderScalePlugin;

impl Plugin for RenderScalePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<RenderScale>() {
            app.insert_resource(RenderScale::from_env());
        }
        app.init_resource::<ScenePicture>().add_systems(PostUpdate, fit.before(CameraUpdateSystems));
    }
}

/// Whether two render targets are the same (`RenderTarget` has no `PartialEq`).
pub fn same_target(a: &RenderTarget, b: &RenderTarget) -> bool {
    match (a, b) {
        (RenderTarget::Window(WindowRef::Primary), RenderTarget::Window(WindowRef::Primary)) => true,
        (RenderTarget::Window(WindowRef::Entity(x)), RenderTarget::Window(WindowRef::Entity(y))) => x == y,
        (RenderTarget::Image(x), RenderTarget::Image(y)) => x == y,
        (RenderTarget::TextureView(x), RenderTarget::TextureView(y)) => x == y,
        (RenderTarget::None { size: x }, RenderTarget::None { size: y }) => x == y,
        _ => false,
    }
}

/// The output's physical size and scale factor.
fn output_size(output: &RenderTarget, primary: Option<&Window>, windows: &Query<&Window>, images: Option<&Assets<Image>>) -> Option<(UVec2, f32)> {
    match output {
        RenderTarget::Window(WindowRef::Primary) => primary.map(|w| (w.physical_size(), w.scale_factor())),
        RenderTarget::Window(WindowRef::Entity(e)) => windows.get(*e).ok().map(|w| (w.physical_size(), w.scale_factor())),
        RenderTarget::Image(t) => images?.get(&t.handle).map(|i| (i.size(), t.scale_factor)),
        _ => None,
    }
}

fn new_picture(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = ImageSampler::linear();
    // Drawn afresh every frame: a resize need not copy the old texture (the copy would also need
    // `COPY_SRC`, which a render target made here lacks; see `action_camera.rs`).
    image.copy_on_resize = false;
    image
}

/// Point the scaled cameras at the output or at the scaled picture, keep the picture at the
/// output's size times the render scale (a window resize or a move to a screen of another scale
/// factor changes it), and keep the composite camera while a picture is drawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn fit(
    mut commands: Commands,
    scale: Res<RenderScale>,
    mut picture: ResMut<ScenePicture>,
    mut images: Option<ResMut<Assets<Image>>>,
    primary: Query<&Window, With<PrimaryWindow>>,
    windows: Query<&Window>,
    mut cameras: Query<(&SceneScaled, &mut RenderTarget, &mut Projection), Without<CompositeCamera>>,
    mut composite: Query<(Entity, &mut RenderTarget), (With<CompositeCamera>, Without<SceneScaled>)>,
    mut sprites: Query<(Entity, &mut Sprite), With<CompositePicture>>,
) {
    let output = cameras.iter().next().map(|(s, ..)| s.output.clone());
    let size = output.as_ref().and_then(|o| output_size(o, primary.single().ok(), &windows, images.as_deref()));
    // A minimised window (no pixels): everything stays as it is for when the window comes back.
    if size.is_some_and(|(p, _)| p.x == 0 || p.y == 0) {
        return;
    }
    let planned = size.and_then(|(physical, sf)| plan(physical, sf, *scale).map(|p| (physical, sf, p)));
    let (Some(output), Some((physical, sf, (scaled, picture_sf))), Some(images)) = (output.clone(), planned, images.as_mut()) else {
        // Drawn at the output's own size (or no map cameras): the cameras draw to their output.
        for (s, mut target, mut projection) in &mut cameras {
            if !same_target(&target, &s.output) {
                *target = s.output.clone();
                // A changed target is not one of the camera system's triggers; a changed projection is.
                projection.set_changed();
            }
        }
        for e in composite.iter().map(|(e, _)| e).chain(sprites.iter().map(|(e, _)| e)) {
            commands.entity(e).despawn();
        }
        picture.image = None;
        return;
    };
    let handle = match picture.image.clone() {
        Some(h) if images.contains(&h) => h,
        _ => {
            let h = images.add(new_picture(scaled));
            picture.image = Some(h.clone());
            h
        }
    };
    if let Some(img) = images.get(&handle)
        && img.size() != scaled
        && let Some(mut img) = images.get_mut(&handle)
    {
        img.resize(Extent3d { width: scaled.x, height: scaled.y, depth_or_array_layers: 1 });
    }
    let want = RenderTarget::Image(ImageRenderTarget { handle: handle.clone(), scale_factor: picture_sf });
    for (_, mut target, mut projection) in &mut cameras {
        if !same_target(&target, &want) {
            *target = want.clone();
            projection.set_changed();
        }
    }
    let logical = physical.as_vec2() / sf;
    if composite.is_empty() {
        commands.spawn((
            CompositeCamera,
            Camera2d,
            Camera { order: COMPOSITE_ORDER, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
            output.clone(),
            Msaa::Off,
            // The picture is already tonemapped and dithered by the scene camera.
            Tonemapping::None,
            DebandDither::Disabled,
            RenderLayers::layer(COMPOSITE_LAYER),
        ));
        commands.spawn((
            CompositePicture,
            Sprite { image: handle, custom_size: Some(logical), ..default() },
            Transform::IDENTITY,
            RenderLayers::layer(COMPOSITE_LAYER),
        ));
        return;
    }
    for (_, mut target) in &mut composite {
        if !same_target(&target, &output) {
            *target = output.clone();
        }
    }
    for (_, mut sprite) in &mut sprites {
        if sprite.custom_size != Some(logical) {
            sprite.custom_size = Some(logical);
        }
        if sprite.image != handle {
            sprite.image = handle.clone();
        }
    }
}

#[cfg(test)]
#[path = "render_scale_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "render_scale_gpu.rs"]
mod gpu;
