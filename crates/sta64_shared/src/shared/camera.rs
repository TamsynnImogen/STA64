//! The cameras more than one part of the client asks for: the main camera and what tells it from the
//! others. The systems that move them stay with their owners.

use bevy::prelude::*;
use sta_mission::cineractive::{Cineractive, V3};
use sta_sim::EntityId;

/// The render layer of what is drawn before the scene: the sky, the starfield and
/// the background objects. Stock draws them, then clears the depth for the scene, so
/// they never hide it; here the background camera draws this layer and the main
/// camera draws the scene over it with its own depth.
pub const BACKGROUND_LAYER: usize = 1;

/// The layer of what is drawn behind the scene but stands at a place in the world: the Stock look's star shell
/// and the background objects. The map's background camera draws it together with [`BACKGROUND_LAYER`]. It is a
/// layer of its own for the action view, which draws these from its own eye, while it draws the sky, a picture
/// that has directions only, from the map camera's place.
pub const BACKDROP_LAYER: usize = 6;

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
pub struct LoadingCamera;

/// A camera that looks straight ahead, as the original does on the content's own loading screen.
/// It shows textures untouched in every look, so the post effects leave it alone. Set by `frontend::loading`.
#[derive(Component)]
pub struct StillCamera;

/// The main (scene) camera, for queries that want the one camera the player moves.
pub type MainCamera = (
    With<Camera3d>,
    Without<BackgroundCamera>,
    Without<ActionCamera>,
    Without<BridgeCamera>,
    Without<LoadingCamera>,
);

/// The far plane of the cameras that draw the map.
pub const SCENE_FAR: f32 = 400_000.0;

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

/// A camera pose, as the map's `Orbit` holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub focus: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
}

/// The pose that looks from `from` at `at` (Bevy space), as `Orbit` places the camera:
/// `from = focus + R(yaw, pitch) * (0, 0, dist)`.
pub fn pose_looking(from: Vec3, at: Vec3) -> Pose {
    let d = from - at;
    let flat = d.x.hypot(d.z);
    Pose { focus: at, yaw: d.x.atan2(d.z), pitch: d.y.atan2(flat).clamp(-1.5, 1.5), dist: d.length().max(0.01) }
}

/// Where `pose` puts the camera.
pub fn camera_translation(p: &Pose) -> Vec3 {
    p.focus + Quat::from_euler(EulerRot::YXZ, p.yaw, -p.pitch, 0.0) * Vec3::new(0.0, 0.0, p.dist)
}

/// Where a unit is and the way it faces, in the shot model's space.
pub type Place = (V3, V3);

/// The scripted camera's state. Written by `input::camera_cinematic`.
#[derive(Resource, Default, Debug, Clone)]
pub struct CinematicCamera {
    /// Cineractive mode is on: the shot, not the player, has the camera.
    pub locked: bool,
    /// The pose to give back when it ends.
    pub saved: Option<Pose>,
    /// The pose the camera is held at (the last one the shots gave).
    pub target: Option<Pose>,
    /// Shots placed (cuts and moves), for tests and the bench.
    pub shots: u32,
    /// When (real seconds) the last shot outside a cineractive moved the camera.
    pub loose_at: Option<f32>,
    /// The shot model, fed the same requests as the mission's.
    pub model: Cineractive,
    /// The last place of each unit the running shot follows.
    pub last: Vec<(EntityId, Place)>,
}

/// The tactical camera's default pitch, this fraction of a right angle (read from the executable, static).
pub const DEFAULT_TACTICAL_PITCH: f32 = 0.275 * std::f32::consts::FRAC_PI_2;

/// The player's tactical camera: on while it has a shot. Written by `input::camera_tactical`; the HUD's button asks
/// for a swap.
#[derive(Resource, Default)]
pub struct TacticalView {
    pub shot: Option<TacticalShot>,
    pub framing: Option<TacticalFraming>,
    pub toggle_requested: bool,
}

impl TacticalView {
    pub fn is_active(&self) -> bool {
        self.shot.is_some()
    }

    pub fn request_toggle(&mut self) {
        self.toggle_requested = true;
    }

    /// Whether a swap was requested since the last call (for tests).
    pub fn take_toggle_request(&mut self) -> bool {
        std::mem::take(&mut self.toggle_requested)
    }

    /// A view with the tactical camera on at the origin (for tests: stands in for the player's switch).
    pub fn active_for_test() -> Self {
        let framing = TacticalFraming { yaw: 0.0, pitch: DEFAULT_TACTICAL_PITCH, zoom: 10.0 };
        Self { shot: Some(TacticalShot::enter(Vec3::ZERO, framing)), framing: Some(framing), toggle_requested: false }
    }
}

/// Run condition: the overview camera, not the tactical one, has the view.
pub fn overview_active(view: Option<Res<TacticalView>>) -> bool {
    !view.is_some_and(|view| view.is_active())
}

/// How the tactical camera looks at its subject.
#[derive(Clone, Copy)]
pub struct TacticalFraming {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
}

/// Where the tactical camera looks, and the unit it follows.
pub struct TacticalShot {
    pub focus: Vec3,
    pub subject: Option<EntityId>,
    pub framing: TacticalFraming,
}

impl TacticalShot {
    pub fn enter(focus: Vec3, framing: TacticalFraming) -> Self {
        Self {
            focus,
            subject: None,
            framing,
        }
    }

    pub fn pose(&self) -> Pose {
        // The tactical camera's pose takes yaw, pitch and zoom, and scales zoom by 100
        // (read from the executable, static).
        Pose {
            focus: self.focus,
            yaw: self.framing.yaw,
            pitch: self.framing.pitch,
            dist: self.framing.zoom * 100.0,
        }
    }
}

/// The box the player's cameras keep their focus in: no limit until a map is loaded, then the map with a margin.
/// Written by `map`.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct FocusBounds {
    pub lo: Vec3,
    pub hi: Vec3,
}

impl Default for FocusBounds {
    fn default() -> Self {
        FocusBounds { lo: Vec3::splat(-1e9), hi: Vec3::splat(1e9) }
    }
}

impl FocusBounds {
    pub fn clamp(&self, focus: Vec3) -> Vec3 {
        focus.clamp(self.lo, self.hi)
    }
}

/// The player's orbiting camera is placed in this set (`viewer::orbit_camera`), for what must see this frame's
/// camera.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OrbitCamera;

/// Which mouse buttons orbit and pan the camera. The viewer uses left/right;
/// the map uses middle to orbit and keeps left/right for selecting and orders. Inserted by
/// `map` and the bench.
#[derive(Resource, Clone, Copy)]
pub struct OrbitButtons {
    pub rotate: MouseButton,
    pub pan: Option<MouseButton>,
}
