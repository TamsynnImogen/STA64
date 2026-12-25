//! The cutscene as the bridge's screen shows it: a second camera pair renders the scene into a
//! picture of the opening's size.
//!
//! The rule (read from the executable, static; compared on the original): the current camera's pose
//! and vertical field of view, with the opening's aspect. So the screen holds the whole cutscene
//! picture scaled down, and shows more at the sides than the window's own view would at 4:3.

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};

use crate::shared::camera::{BackgroundCamera, MainCamera};
use crate::shared::match_markers::MatchEntity;
use crate::render::nebula_lowres::NebulaLowRes;

// Temporary, until INT-11: moved to `shared/` (ADR 0016 K3, K5).
pub use crate::shared::camera::BridgeCamera;

/// The picture the bridge's cameras render into. It keeps what they last drew while they are off.
#[derive(Resource, Clone)]
pub struct BridgeView {
    pub image: Handle<Image>,
}

/// The size of the picture to draw, in physical pixels; `None` while the screen shows no live scene.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeLive(pub Option<UVec2>);

/// Its background camera.
#[derive(Component)]
pub struct BridgeSky;

pub struct BridgeViewPlugin;

impl Plugin for BridgeViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BridgeLive>()
            .add_systems(Startup, make_view)
            // The main camera has no parent, so its local transform of this frame is its place; before
            // propagation the pair is culled and drawn like any other camera.
            .add_systems(PostUpdate, sync.before(bevy::transform::TransformSystems::Propagate));
    }
}

fn make_view(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else { return };
    let mut image = Image::new_target_texture(16, 8, TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    // As in the action camera: a render target has no `COPY_SRC`, and it is drawn afresh anyway.
    image.copy_on_resize = false;
    commands.insert_resource(BridgeView { image: images.add(image) });
}

/// The main view's projection with the picture's aspect: the vertical field of view stays.
fn for_aspect(main: &Projection, size: UVec2) -> Projection {
    match main {
        Projection::Perspective(p) => Projection::Perspective(PerspectiveProjection { aspect_ratio: size.x as f32 / size.y as f32, ..p.clone() }),
        other => other.clone(),
    }
}

/// Keep the pair at the main camera's pose while the screen is live, and off otherwise.
#[allow(clippy::type_complexity)]
fn sync(
    mut commands: Commands,
    live: Res<BridgeLive>,
    view: Option<Res<BridgeView>>,
    images: Option<ResMut<Assets<Image>>>,
    main: Query<(Entity, &Transform, &Projection, &RenderLayers, Option<&NebulaLowRes>), (MainCamera, Without<BridgeSky>)>,
    backgrounds: Query<(&ChildOf, &RenderLayers), (With<BackgroundCamera>, Without<BridgeSky>)>,
    mut cameras: Query<(Entity, &mut Transform, &mut Projection, &mut Camera, Has<BridgeCamera>, Option<&NebulaLowRes>), Or<(With<BridgeCamera>, With<BridgeSky>)>>,
) {
    let wanted = live.0.filter(|s| s.x > 0 && s.y > 0).zip(view).zip(main.single().ok()).zip(images);
    let Some((((size, view), (main_entity, pose, projection, layers, low)), mut images)) = wanted else {
        for (.., mut camera, _, _) in &mut cameras {
            if camera.is_active {
                camera.is_active = false;
            }
        }
        return;
    };
    if let Some(img) = images.get(&view.image)
        && (img.width(), img.height()) != (size.x, size.y)
        && let Some(mut img) = images.get_mut(&view.image)
    {
        img.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
    }
    let projection = for_aspect(projection, size);
    if cameras.is_empty() {
        let sky_layers = backgrounds.iter().find(|(c, _)| c.parent() == main_entity).map(|(_, l)| l.clone());
        let mut scene = commands.spawn((
            MatchEntity,
            BridgeCamera,
            Camera3d::default(),
            layers.clone(),
            Camera { order: -11, clear_color: ClearColorConfig::None, ..default() },
            RenderTarget::from(view.image.clone()),
            // The nebulae's march stops at the scene's depth.
            DepthPrepass,
            projection.clone(),
            *pose,
        ));
        if let Some(low) = low {
            scene.insert(*low);
        }
        commands.spawn((
            MatchEntity,
            BridgeSky,
            BackgroundCamera,
            Camera3d::default(),
            sky_layers.unwrap_or_else(|| RenderLayers::layer(crate::shared::camera::BACKGROUND_LAYER)),
            Camera { order: -12, ..default() },
            RenderTarget::from(view.image.clone()),
            projection,
            *pose,
        ));
        return;
    }
    for (entity, mut transform, mut own, mut camera, scene, own_low) in &mut cameras {
        if !camera.is_active {
            camera.is_active = true;
        }
        transform.set_if_neq(*pose);
        *own = projection.clone();
        // The gas is drawn as for the main view: by its low-resolution pass when that one uses it.
        if scene && own_low.map(|l| l.divisor) != low.map(|l| l.divisor) {
            match low {
                Some(low) => commands.entity(entity).insert(*low),
                None => commands.entity(entity).remove::<NebulaLowRes>(),
            };
        }
    }
}
