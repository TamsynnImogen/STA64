//! Frame capture for `--headless --frames <ticks>` (docs/TESTBENCH.md, "Frames").
//!
//! A windowless render app: one camera draws into an offscreen [`Image`], and
//! a [`Screenshot`] of that image is written as a PNG when the bench reaches
//! each requested tick. The bench holds the sim still while a frame settles
//! and is read back, so the frame is of exactly that tick whatever the GPU's
//! speed, and the same scene gives the same pixels on every run.
//!
//! What is drawn are stand-in shapes (a sphere for anything the sim calls a
//! resource, a box for the rest, in the owner's colour) placed from the bench
//! `WorldView`: the bench runs on fake content and has no install to load
//! models from. The stand-ins exercise the whole capture path (clock,
//! offscreen target, readback, encoding); the game's own renderers join the
//! headless app when they can run without an install.
//!
//! A session (`--control stdio --frame-dir D`, no `--frames`) draws the same way
//! when asked: the `frame NAME` command holds the sim, lets the picture settle
//! for the same [`SETTLE`] frames and writes `D/NAME.png` from the same target,
//! so a session frame at tick T is the `--frames T` frame of the same scene,
//! camera and render settings. The command's answer line is printed once the
//! file is written.
//!
//! No adapter (no GPU, no software Vulkan): `sta64` exits [`NO_ADAPTER`] and
//! says so, and callers skip rather than fail.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use sta_bench::parse::{BenchCommand, Target, parse_command};
use sta_sim::{EntityId, Tick};

use super::BenchRes;
use crate::app::LaunchConfig;

/// Exit code for "no GPU adapter here"; the test bench treats it as a skip.
pub const NO_ADAPTER: i32 = 77;

/// Frames held at tick 0 before anything is captured, so the first draw is
/// not racing asset and pipeline setup.
const WARMUP: u32 = 5;
/// Frames the picture is held still before a capture is requested.
const SETTLE: u32 = 8;

/// Where the bench's frames go and when.
#[derive(Resource)]
pub struct Capture {
    ticks: Vec<Tick>,
    dir: PathBuf,
    target: Handle<Image>,
    next: usize,
    warmup: u32,
    settle: u32,
    waiting: bool,
    saved: Arc<AtomicUsize>,
    /// Session mode: frames are asked for by `frame NAME`, not by tick.
    on_demand: bool,
    request: Option<String>,
    /// A second picture written beside every frame, as `<frame>-action.png`: the action window's
    /// (`pair_view::ACTION_VIEW`).
    beside: Option<Handle<Image>>,
}

/// What the capture lets this frame do.
pub enum Gate {
    /// Run ticks, but stop at this one.
    Run(Tick),
    /// Do not tick: a frame is settling or being read back.
    Hold,
}

impl Capture {
    pub fn new(cfg: &LaunchConfig, images: &mut Assets<Image>) -> Capture {
        let (w, h) = cfg.frame_size.unwrap_or((640, 360));
        let mut img = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        img.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let mut ticks = cfg.frames.clone();
        ticks.sort_unstable();
        ticks.dedup();
        Capture {
            ticks,
            dir: cfg.frame_dir.clone().unwrap_or_else(|| PathBuf::from("frames")),
            target: images.add(img),
            next: 0,
            warmup: WARMUP,
            settle: SETTLE,
            waiting: false,
            saved: Arc::new(AtomicUsize::new(0)),
            on_demand: cfg.frames.is_empty(),
            request: None,
            beside: None,
        }
    }

    /// Whether this capture answers `frame NAME` (a session) rather than a tick list.
    pub fn on_demand(&self) -> bool {
        self.on_demand
    }

    /// A `frame NAME` request is still being drawn or written; the session reads
    /// no further command until it is answered.
    pub fn pending(&self) -> bool {
        self.request.is_some()
    }

    /// `frame NAME`: the picture at the tick the bench is on now.
    pub fn request(&mut self, name: &str) -> Result<(), String> {
        if !self.on_demand {
            return Err("frame: this run captures at the ticks of --frames".into());
        }
        if self.request.is_some() {
            return Err("frame: another frame is still being drawn".into());
        }
        self.request = Some(name.to_owned());
        self.settle = SETTLE;
        Ok(())
    }

    /// Write `image` beside every frame from now on, as `<frame>-action.png`.
    pub fn write_beside(&mut self, image: Handle<Image>) {
        self.beside = Some(image);
    }

    /// Whether a second picture is written beside the frames.
    pub fn has_beside(&self) -> bool {
        self.beside.is_some()
    }

    /// Ask for the second picture of the frame `stem`; it is read back in the same frame as the first.
    fn shoot_beside(&self, stem: &str, commands: &mut Commands) {
        if let Some(image) = &self.beside {
            commands.spawn(Screenshot::image(image.clone())).observe(save_to_disk(self.dir.join(format!("{stem}-action.png"))));
        }
    }

    /// The image the frames are read from.
    pub fn target(&self) -> &Handle<Image> {
        &self.target
    }

    /// The last tick a frame is asked at.
    pub fn last_tick(&self) -> Tick {
        self.ticks.last().copied().unwrap_or(0)
    }

    pub fn done(&self) -> bool {
        if self.on_demand {
            return self.request.is_none();
        }
        self.next >= self.ticks.len()
    }

    /// Decide this frame; spawns the screenshot when its tick is reached.
    pub fn gate(&mut self, tick: Tick, commands: &mut Commands) -> Gate {
        if self.warmup > 0 {
            self.warmup -= 1;
            return Gate::Hold;
        }
        if self.waiting {
            if self.saved.load(Ordering::Acquire) > self.next {
                self.waiting = false;
                self.next += 1;
                self.settle = SETTLE;
                self.request = None;
            } else {
                return Gate::Hold;
            }
        }
        if self.on_demand {
            let Some(name) = self.request.clone() else { return Gate::Run(Tick::MAX) };
            if self.settle > 0 {
                self.settle -= 1;
                return Gate::Hold;
            }
            let path = self.dir.join(format!("{name}.png"));
            let _ = std::fs::create_dir_all(&self.dir);
            self.shoot_beside(&name, commands);
            let saved = self.saved.clone();
            let shown = path.clone();
            commands
                .spawn(Screenshot::image(self.target.clone()))
                .observe(save_to_disk(path))
                .observe(move |c: On<ScreenshotCaptured>| {
                    println!("frame {name} tick {tick} {} pixels {:016x}", shown.display(), fnv(c.image.data.as_deref().unwrap_or(&[])));
                    saved.fetch_add(1, Ordering::Release);
                });
            self.waiting = true;
            return Gate::Hold;
        }
        let Some(&at) = self.ticks.get(self.next) else {
            return Gate::Run(Tick::MAX);
        };
        if tick < at {
            return Gate::Run(at);
        }
        if self.settle > 0 {
            self.settle -= 1;
            return Gate::Hold;
        }
        let path = self.dir.join(format!("tick-{at:06}.png"));
        let _ = std::fs::create_dir_all(&self.dir);
        self.shoot_beside(&format!("tick-{at:06}"), commands);
        let saved = self.saved.clone();
        let shown = path.clone();
        commands
            .spawn(Screenshot::image(self.target.clone()))
            .observe(save_to_disk(path))
            .observe(move |c: On<ScreenshotCaptured>| {
                println!("frame tick {at} {} pixels {:016x}", shown.display(), fnv(c.image.data.as_deref().unwrap_or(&[])));
                saved.fetch_add(1, Ordering::Release);
            });
        self.waiting = true;
        Gate::Hold
    }
}

/// FNV-1a over the pixels: the "same frame" check the runner prints.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// The proxy camera, from the scene's `Camera=` and later `orbit` / `camera`.
#[derive(Resource)]
pub struct View {
    orbit: Option<(Target, f32, f32, f32)>,
    eye: Option<(Vec3, Target)>,
    /// `at <time> orbit|camera ...` lines: the camera they set from that tick on (the
    /// lines arrive together, the bench runs each when its tick comes).
    timed: Vec<(u64, BenchCommand)>,
}

impl View {
    pub fn new(scene_camera: Option<&BenchCommand>) -> View {
        let mut v = View { orbit: None, eye: None, timed: Vec::new() };
        if let Some(c) = scene_camera {
            v.apply(c);
        }
        v
    }

    fn apply(&mut self, c: &BenchCommand) {
        match c {
            BenchCommand::Orbit { target, yaw, pitch, distance } => {
                self.orbit = Some((target.clone(), *yaw as f32, *pitch as f32, *distance as f32));
                self.eye = None;
            }
            BenchCommand::Camera { eye, look } => {
                self.eye = Some((Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32), look.clone()));
                self.orbit = None;
            }
            _ => {}
        }
    }

    /// Whether the scene (or a command) has put the camera somewhere.
    pub(super) fn is_set(&self) -> bool {
        self.orbit.is_some() || self.eye.is_some() || !self.timed.is_empty()
    }

    /// Where the scene's camera is: `(eye, look-at)` in render space (the sim's Z
    /// mirrored), from the bench's current objects; `None` when no camera is set or
    /// its target is not an object of the bench (yet). The same pose for the stand-in
    /// frames and for the install's (`pair_view`).
    pub(super) fn pose(&self, bench: &sta_bench::run::Bench) -> Option<(Vec3, Vec3)> {
        if !self.timed.is_empty() {
            // The camera as the timed lines due by now left it.
            let mut now = View { orbit: self.orbit.clone(), eye: self.eye.clone(), timed: Vec::new() };
            let mut due: Vec<&(u64, BenchCommand)> = self.timed.iter().filter(|(t, _)| *t <= bench.tick()).collect();
            due.sort_by_key(|(t, _)| *t);
            for (_, c) in due {
                now.apply(c);
            }
            return now.pose(bench);
        }
        let resolve = |t: &Target| match t {
            Target::Point(p) => Some(Vec3::new(p[0] as f32, p[1] as f32, -p[2] as f32)),
            Target::Object(n) => {
                let id = bench.resolve(n).ok()?;
                let u = bench.view().units.iter().find(|u| u.id == id)?;
                Some(Vec3::new(fixed(u.pos.x), fixed(u.pos.y), -fixed(u.pos.z)))
            }
        };
        if let Some((target, yaw, pitch, dist)) = &self.orbit {
            resolve(target).map(|c| {
                let (y, p) = (yaw.to_radians(), pitch.to_radians());
                (c + *dist * Vec3::new(y.sin() * p.cos(), p.sin(), -y.cos() * p.cos()), c)
            })
        } else if let Some((eye, look)) = &self.eye {
            resolve(look).map(|c| (Vec3::new(eye.x, eye.y, -eye.z), c))
        } else {
            None
        }
    }

    /// Note a command line's effect on the camera (the bench itself answers
    /// "ok (no renderer at tier 1)" for these).
    pub fn observe(&mut self, line: &str) {
        if let Ok(Some(c)) = parse_command(line) {
            match c.at {
                Some(at) if matches!(c.command, BenchCommand::Orbit { .. } | BenchCommand::Camera { .. }) => {
                    self.timed.push((at.ticks(sta_core::TICK_HZ), c.command));
                }
                // A plain line is due at once, before the timed ones (a plain line after a
                // timed one that is already due does not override it; pairs use timed lines).
                _ if matches!(c.command, BenchCommand::Orbit { .. } | BenchCommand::Camera { .. }) => self.timed.push((0, c.command)),
                _ => self.apply(&c.command),
            }
        }
    }
}

/// A stand-in for one sim object.
#[derive(Component)]
struct Proxy;

#[derive(Resource, Default)]
struct Proxies(BTreeMap<EntityId, Entity>);

#[derive(Component)]
struct FrameCamera;

fn fixed(f: sta_sim::Fixed) -> f32 {
    (f.to_bits() as f64 / 4_294_967_296.0) as f32
}

pub fn add(app: &mut App, cfg: &LaunchConfig, scene_camera: Option<BenchCommand>) {
    let capture = Capture::new(cfg, &mut app.world_mut().resource_mut::<Assets<Image>>());
    let target = capture.target.clone();
    app.insert_resource(capture)
        .insert_resource(View::new(scene_camera.as_ref()))
        .init_resource::<Proxies>()
        .insert_resource(GlobalAmbientLight { brightness: 300.0, ..default() })
        .add_systems(Startup, move |mut commands: Commands| {
            // The stand-in scene is drawn by the frame camera over a ground camera (a child, so it follows the frame
            // camera's pose) that draws the fog and shroud layers under it, as the map view does (#1145). The
            // ground camera clears the target; the frame camera draws over its picture.
            commands
                .spawn((
                    Camera3d::default(),
                    Camera { order: 0, clear_color: ClearColorConfig::None, ..default() },
                    RenderTarget::from(target.clone()),
                    Msaa::Off,
                    FrameCamera,
                    Transform::default(),
                ))
                .with_child((
                    Camera3d::default(),
                    crate::shared::camera::BackgroundCamera,
                    Camera { order: -1, ..default() },
                    RenderTarget::from(target.clone()),
                    Msaa::Off,
                    RenderLayers::layer(crate::render::action_camera::GROUND_LAYER),
                ));
            commands.spawn((
                DirectionalLight { illuminance: 8000.0, shadow_maps_enabled: false, ..default() },
                Transform::from_xyz(1.0, 2.0, 1.5).looking_at(Vec3::ZERO, Vec3::Y),
            ));
        })
        .add_systems(Update, sync_world.after(crate::app::GameSet::Bench));
}

/// `STA64_UI_RADAR=1`: the UI-05 radar over the frame, fed from the bench's
/// view (player 1, the scenes' own team, with the bench's fake content).
pub fn add_radar(app: &mut App, cfg: &LaunchConfig) {
    use crate::ui::radar::{RadarFeed, add_frame_overlay};
    let target = app.world().resource::<Capture>().target.clone();
    add_frame_overlay(app, target, cfg.frame_size.unwrap_or((640, 360)).1);
    // The bench's link speaks for player 0; the radar follows the feed below, as player 1.
    app.insert_resource(crate::ui::hud::ExternalFeed);
    let content = Arc::new(sta_bench::run::fake_content());
    app.add_systems(
        Update,
        (move |bench: ResMut<BenchRes>, mut feed: ResMut<RadarFeed>| {
            let mut bench = bench;
            feed.view = bench.0.get().view().clone();
            feed.player = sta_sim::PlayerId(1);
            feed.content = Some(content.clone());
        })
        .after(crate::app::GameSet::Bench)
        .before(crate::app::GameSet::Ui),
    );
}

/// `STA64_UI_LOADING=1`: the UI-08 loading screen over the frame
/// (`crate::frontend::loading` has the other switches).
pub fn add_loading(app: &mut App, cfg: &LaunchConfig) {
    let target = app.world().resource::<Capture>().target.clone();
    crate::frontend::loading::add_frame_overlay(app, target, cfg.frame_size.unwrap_or((640, 360)));
}

/// `STA64_UI_SCREEN=<name>`: a front-end screen (UI-07) over the frame, on fake content;
/// `crate::frontend::screens::frame` has the names.
pub fn add_screen(app: &mut App, cfg: &LaunchConfig, screen: crate::frontend::screens::frame::Target) {
    let target = app.world().resource::<Capture>().target.clone();
    crate::frontend::screens::frame::add_overlay(app, screen, target, cfg.frame_size.unwrap_or((640, 360)), cfg);
}

/// `STA64_UI_HUD=1`: the UI-04 HUD over the frame (with the radar and notices it
/// hosts), fed from the bench's view as player 1 on the bench's fake content;
/// `crate::ui::hud::frame` has the other switches.
pub fn add_hud(app: &mut App, cfg: &LaunchConfig) {
    use crate::ui::hud::{HudFeed, HudState, Page, frame};
    use crate::ui::radar::RadarFeed;
    let target = app.world().resource::<Capture>().target.clone();
    frame::add_overlay(app, target, cfg.frame_size.unwrap_or((640, 360)));
    let content = Arc::new(sta_bench::run::fake_content());
    let names = frame::select_names();
    let open = frame::open_build();
    app.add_systems(
        Update,
        (move |bench: ResMut<BenchRes>,
               mut hud: ResMut<HudFeed>,
               mut radar: ResMut<RadarFeed>,
               mut state: ResMut<HudState>| {
            let mut bench = bench;
            let bench = bench.0.get();
            let selected: Vec<EntityId> = names.iter().filter_map(|n| bench.resolve(n).ok()).collect();
            hud.view = bench.view().clone();
            hud.player = sta_sim::PlayerId(1);
            hud.content = Some(content.clone());
            hud.selected.clone_from(&selected);
            radar.view = hud.view.clone();
            radar.player = hud.player;
            radar.content = hud.content.clone();
            radar.selected = selected;
            if open {
                // The HUD returns to its top page when the fixture selection first arrives.
                state.page = Page::Build;
            }
        })
        .after(crate::app::GameSet::Bench)
        .before(crate::app::GameSet::Ui),
    );
}

#[allow(clippy::too_many_arguments)]
fn sync_world(
    mut commands: Commands,
    bench: ResMut<BenchRes>,
    view: Res<View>,
    mut proxies: ResMut<Proxies>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut transforms: Query<&mut Transform, (With<Proxy>, Without<FrameCamera>)>,
    mut camera: Query<&mut Transform, With<FrameCamera>>,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    fog: Option<Res<crate::render::fog::FogState>>,
) {
    let mut bench = bench;
    let bench = bench.0.get();
    let world = bench.view().clone();
    // With the scene's fog (`Fog=1`) the stand-ins are drawn as the game draws: only the units the local player's
    // side sees (#1145: the layers no longer hide the rest).
    let seen: Option<std::collections::BTreeSet<EntityId>> = match (local.as_deref().and_then(|l| l.0), fog) {
        (Some(p), Some(_)) if !world.visibility.is_empty() => Some(world.visible_to(p).into_iter().map(|u| u.id).collect()),
        _ => None,
    };
    let alive: Vec<EntityId> = world.units.iter().filter(|u| seen.as_ref().is_none_or(|s| s.contains(&u.id))).map(|u| u.id).collect();
    proxies.0.retain(|id, e| {
        let keep = alive.contains(id);
        if !keep {
            commands.entity(*e).despawn();
        }
        keep
    });
    for u in world.units.iter().filter(|u| alive.contains(&u.id)) {
        // Render space, as the game's (`to_bevy`): the sim's Z runs the other way.
        let pos = Vec3::new(fixed(u.pos.x), fixed(u.pos.y), -fixed(u.pos.z));
        let yaw = fixed(u.heading.0).atan2(-fixed(u.heading.1));
        let t = Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw));
        if let Some(&e) = proxies.0.get(&u.id) {
            if let Ok(mut tr) = transforms.get_mut(e) {
                *tr = t;
            }
            continue;
        }
        let is_body = bench.sim.unit(u.id).is_some_and(|e| format!("{:?}", e.kind) == "Resource");
        let (mesh, colour) = if is_body {
            (meshes.add(Sphere::new(250.0).mesh().ico(5).unwrap()), Color::srgb(0.35, 0.55, 0.75))
        } else {
            let hue = 360.0 * f32::from(u.owner.0 % 8) / 8.0;
            (meshes.add(Cuboid::new(60.0, 30.0, 140.0)), Color::hsl(hue, 0.6, 0.55))
        };
        let e = commands
            .spawn((Proxy, Mesh3d(mesh), MeshMaterial3d(materials.add(colour)), t))
            .id();
        proxies.0.insert(u.id, e);
    }
    let Ok(mut cam) = camera.single_mut() else { return };
    let placed = if view.is_set() { view.pose(bench) } else { Some((Vec3::new(0.0, 600.0, -900.0), Vec3::ZERO)) };
    if let Some((eye, look)) = placed {
        *cam = Transform::from_translation(eye).looking_at(look, Vec3::Y);
    }
}
