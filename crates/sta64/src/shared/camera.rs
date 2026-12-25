//! The cameras more than one part of the client asks for: the main camera and what tells it from the
//! others. The systems that move them stay with their owners.

use bevy::prelude::*;

/// The render layer of what is drawn before the scene: the sky, the starfield and
/// the background objects. Stock draws them, then clears the depth for the scene, so
/// they never hide it; here the background camera draws this layer and the main
/// camera draws the scene over it with its own depth.
pub const BACKGROUND_LAYER: usize = 1;

/// The camera that draws [`BACKGROUND_LAYER`], a child of the main camera.
#[derive(Component)]
pub struct BackgroundCamera;

/// The scene camera of the action view (not the map's [`MainCamera`]).
#[derive(Component)]
pub struct ActionCamera;

/// The scene camera of the bridge's screen (not the map's [`MainCamera`]).
#[derive(Component)]
pub struct BridgeCamera;

/// The camera of the loading screen's own scene (not the map's [`MainCamera`]).
#[derive(Component)]
pub(crate) struct LoadingCamera;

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

/// Where an orbiting camera looks from: written by the camera input of the viewer, the map and the cineractives.
#[derive(Component)]
pub struct Orbit {
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub home: (Vec3, f32),
}
