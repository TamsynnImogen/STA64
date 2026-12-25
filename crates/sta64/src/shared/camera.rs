//! The cameras more than one part of the client asks for: the main camera and what tells it from the
//! others. The systems that move them stay with their owners.

use bevy::prelude::*;

/// The render layer of what is drawn before the scene: the sky, the starfield and
/// the background objects. Stock draws them, then clears the depth for the scene, so
/// they never hide it; here the background camera draws this layer and the main
/// camera draws the scene over it with its own depth.
pub const BACKGROUND_LAYER: usize = 1;

/// The camera that draws [`BACKGROUND_LAYER`], a child of the main camera. The action view, the bridge's
/// screen and the bench give their own scene cameras one too, and the shadow camera carries the marker to
/// stay out of the queries for the scene's camera. Set at the spawn by `map`, `render::action_camera`,
/// `render::shadows`, `ui::bridge_scene::view` and `bench::frames`.
#[derive(Component)]
pub struct BackgroundCamera;

/// The scene camera of the action view (not the map's [`MainCamera`]). Set at the spawn by
/// `render::action_camera`.
#[derive(Component)]
pub struct ActionCamera;

/// The scene camera of the bridge's screen (not the map's [`MainCamera`]). Set at the spawn by
/// `ui::bridge_scene::view`.
#[derive(Component)]
pub struct BridgeCamera;

/// The camera of the loading screen's own scene (not the map's [`MainCamera`]). Set at the spawn by
/// `frontend::loading`.
#[derive(Component)]
pub(crate) struct LoadingCamera;

/// A camera that looks straight ahead, as the original does on the content's own loading screen.
/// It shows textures untouched in every look, so the post effects leave it alone. Set by `frontend::loading`.
#[derive(Component)]
pub(crate) struct StillCamera;

/// The main (scene) camera, for queries that want the one camera the player moves.
pub type MainCamera = (
    With<Camera3d>,
    Without<BackgroundCamera>,
    Without<ActionCamera>,
    Without<BridgeCamera>,
    Without<LoadingCamera>,
);

/// The far plane of the cameras that draw the map.
pub(crate) const SCENE_FAR: f32 = 400_000.0;

/// Where an orbiting camera looks from. Written by the camera input of `viewer` and `map`, `input` (the scripted
/// and the tactical camera, centring on a selected group), `render::fx::stock_rumble` (the shake), `save` (a load)
/// and `bench`.
#[derive(Component)]
pub struct Orbit {
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub home: (Vec3, f32),
}
