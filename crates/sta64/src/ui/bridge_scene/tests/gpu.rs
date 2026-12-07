//! Opt-in windowless pixel check of the bridge scene on authored art and an authored clip colour
//! (`STA64_GPU_TESTS=1`; `STA64_UI_CAPTURE_DIR` keeps the PNGs, which show authored test art only).
//! The scene is drawn through the real [`drive`] system at the window sizes of the player's playtests
//! (physical pixels, with the UI scale `height / 1080` the game uses) and read back.

use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::{RenderPlugin, render_resource::{Extent3d, TextureDimension, TextureFormat}};
use bevy::window::{ExitCondition, WindowResolution};

use super::*;

/// Authored cfg: five pieces around a window-coloured piece at the Federation clip rectangle.
const ART_CFG: &str = r#"
f_bridgeBackground = "f_bridge_panel"
f_bridgeBackgroundSize = 7
f_bridgeBackground_0 = 0 0 640 10
f_bridgeBackground_1 = 0 10 107 200
f_bridgeBackground_2 = 107 10 113 200
f_bridgeBackground_3 = 220 10 400 200
f_bridgeBackground_4 = 620 10 20 200
f_bridgeBackground_5 = 0 210 213 270
f_bridgeBackground_6 = 213 210 427 270
f_bridgeLayer0Rect = 360 240 80 40
f_bridgeLayer0Sprite = "panel_light"
f_bridgeLayer1Rect = 400 240 40 40
f_bridgeLayer1Sprite = "panel_sweep"
"#;

const GREY: [u8; 3] = [200, 200, 200];
const CLIP: [u8; 3] = [0, 255, 0];
const SPACE: [u8; 3] = [90, 0, 0];
const LIGHT: [u8; 3] = [180, 0, 0];
const SWEEP: [u8; 3] = [0, 170, 0];
/// The test scene: a square of this side, this far from a camera of this vertical field of view.
const CUBE: f32 = 2.0;
const DISTANCE: f32 = 5.0;
const FOV: f32 = 0.8;

fn solid_tga(rgb: [u8; 3]) -> Vec<u8> {
    let mut bytes = vec![0u8; 18];
    bytes[2] = 2;
    bytes[12] = 1;
    bytes[14] = 1;
    bytes[16] = 24;
    bytes[17] = 0x20;
    bytes.extend_from_slice(&[rgb[2], rgb[1], rgb[0]]);
    bytes
}

/// Draws the scene at `physical` and returns the frame.
fn render(physical: UVec2, scale_factor: f32, live: bool) -> bevy::image::Image {
    let mut spr: String = (0..7).map(|i| format!("f_bridge_panel.{i} {} 0 0 1 1\n", if i == 3 { "win" } else { "tile" })).collect();
    spr.push_str("@tmaterial=interface\npanel_light light 0 0 1 1\n@tmaterial=additive\npanel_sweep sweep 0 0 1 1\n");
    let (vfs, _tmp) = mount(&[
        ("sprites/gui_global.spr", spr.into_bytes()),
        ("textures/rgb/tile.tga", solid_tga(GREY)),
        ("textures/rgb/win.tga", solid_tga([255, 0, 255])),
        ("textures/rgb/light.tga", solid_tga(LIGHT)),
        ("textures/rgb/sweep.tga", solid_tga(SWEEP)),
    ]);
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::gilrs::GilrsPlugin>()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.add_plugins(AdditiveImagePlugin);
    let logical = (physical.as_vec2() / scale_factor).round().as_uvec2();
    app.world_mut().spawn((
        Window { resolution: WindowResolution::new(logical.x, logical.y).with_scale_factor_override(scale_factor), ..default() },
        PrimaryWindow,
    ));
    let (gui, _) = sta_content::GuiCfg::parse("synthetic.cfg", ART_CFG);
    app.insert_resource(UiScale(physical.y as f32 / 1080.0))
        .insert_resource(Mounted(vfs))
        .insert_resource(HudConfig { gui: Some(gui.layout((640, 480))), ..default() })
        .insert_resource(BridgeState { race: Some(1), shown: true, ..default() })
        .insert_resource(CineractiveState { on: live, skippable: false })
        .init_resource::<view::BridgeLive>()
        .init_resource::<Movies>()
        .init_resource::<BridgeArt>()
        .init_resource::<BridgeOverlay>();
    let mut images = app.world_mut().resource_mut::<Assets<Image>>();
    let clip = Image::new_fill(
        Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[CLIP[0], CLIP[1], CLIP[2], 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    let handle = images.add(clip);
    let mut target = Image::new_target_texture(physical.x, physical.y, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = images.add(target);
    app.insert_resource(BridgeScreen { image: handle.clone() });
    app.add_systems(Update, drive);
    if live {
        // A test scene: a flat cube in front of the cutscene's camera, which itself draws nowhere.
        app.add_plugins(view::BridgeViewPlugin).insert_resource(ClearColor(Color::srgb_u8(SPACE[0], SPACE[1], SPACE[2])));
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(CUBE, CUBE, 0.001));
        let flat = StandardMaterial { base_color: Color::srgb_u8(CLIP[0], CLIP[1], CLIP[2]), unlit: true, ..default() };
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(flat);
        app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
        app.world_mut().spawn((
            Camera3d::default(),
            Camera { is_active: false, ..default() },
            RenderLayers::layer(0),
            Projection::Perspective(PerspectiveProjection { fov: FOV, ..default() }),
            Transform::from_xyz(0.0, 0.0, DISTANCE),
        ));
    }
    app.world_mut().spawn((Camera2d, bevy::ui::IsDefaultUiCamera, Camera { clear_color: ClearColorConfig::Custom(Color::srgb(0.0, 0.0, 1.0)), ..default() }, RenderTarget::from(target.clone()), Msaa::Off));
    if !live {
        app.world_mut().resource_mut::<Movies>().queue_for_test(PlayMovie { id: MovieId(1), name: "x".into(), target: MovieTarget::Panel(handle), skippable: false, plays: 1 });
    }
    app.finish();
    app.cleanup();
    for _ in 0..12 {
        app.update();
    }
    let frames = Arc::new(Mutex::new(Vec::<bevy::image::Image>::new()));
    let output = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        output.lock().unwrap().push(shot.image.clone());
    });
    for _ in 0..90 {
        app.update();
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let frame = frames.lock().unwrap().first().cloned().expect("bridge scene GPU capture");
    frame
}

fn near(p: &image::Rgba<u8>, c: [u8; 3]) -> bool {
    (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() <= 3)
}

fn behind_opening(size: UVec2, x: u32, y: u32) -> [u8; 3] {
    let fit = SceneFit::new(size.as_vec2(), CANVAS);
    let (x, y) = (x as f32, y as f32);
    let inside = |r: R| x >= r.x && x < r.right() && y >= r.y && y < r.bottom();
    if inside(fit.place([400.0, 240.0, 40.0, 40.0])) {
        [LIGHT[0], SWEEP[1], 0]
    } else if inside(fit.place([360.0, 240.0, 80.0, 40.0])) {
        LIGHT
    } else if inside(fit.group()) {
        GREY
    } else {
        [0, 0, 0]
    }
}

#[test]
fn the_scene_is_centred_seamless_and_the_clip_fills_only_the_opening() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 (and STA64_UI_CAPTURE_DIR to keep the frames)");
        return;
    }
    // The player's window (a 1.25 scale factor on his display), the sheet's aspect, 16:9, a fractional scale, a tall window.
    for (size, factor) in [
        (UVec2::new(3440, 1440), 1.25),
        (UVec2::new(1280, 960), 1.0),
        (UVec2::new(1920, 1080), 1.0),
        (UVec2::new(1001, 777), 1.0),
        (UVec2::new(800, 1280), 1.0),
    ] {
        let rgba = render(size, factor, false).try_into_dynamic().expect("frame").to_rgba8();
        if let Ok(dir) = std::env::var("STA64_UI_CAPTURE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            rgba.save(std::path::Path::new(&dir).join(format!("bridge-scene-{}x{}.png", size.x, size.y))).unwrap();
        }
        let l = layout(size.as_vec2(), Some(1), CANVAS);
        let (g, m) = (l.group, l.movie);
        let (mut cmin, mut cmax, mut clip_n) = ((u32::MAX, u32::MAX), (0u32, 0u32), 0u32);
        for (x, y, p) in rgba.enumerate_pixels() {
            let in_clip = (x as f32) >= m.x && (x as f32) < m.right() && (y as f32) >= m.y && (y as f32) < m.bottom();
            if near(p, CLIP) {
                clip_n += 1;
                cmin = (cmin.0.min(x), cmin.1.min(y));
                cmax = (cmax.0.max(x), cmax.1.max(y));
            }
            let want = if in_clip { CLIP } else { behind_opening(size, x, y) };
            assert!(near(p, want), "{size}: pixel ({x},{y}) is {p:?}, wanted {want:?} (group {g:?}, clip {m:?})");
        }
        // The clip's pixels are exactly the opening, drawn once.
        assert_eq!((cmin.0 as f32, cmin.1 as f32), (m.x, m.y), "{size}");
        assert_eq!(((cmax.0 + 1) as f32, (cmax.1 + 1) as f32), (m.right(), m.bottom()), "{size}");
        assert_eq!(clip_n as f32, m.w * m.h, "{size}");
    }
}

/// #1343: the cutscene in the opening, at 4:3, wide, ultrawide and tall: the same share of the
/// opening's height as of a full view's (the vertical field of view), square pixels, centred, and
/// nothing of the scene outside the opening.
#[test]
fn the_live_cutscene_fills_the_opening_and_nothing_else() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 (and STA64_UI_CAPTURE_DIR to keep the frames)");
        return;
    }
    for (size, factor) in [(UVec2::new(1280, 960), 1.0), (UVec2::new(1920, 1080), 1.0), (UVec2::new(3440, 1440), 1.25), (UVec2::new(800, 1280), 1.0)] {
        let rgba = render(size, factor, true).try_into_dynamic().expect("frame").to_rgba8();
        if let Ok(dir) = std::env::var("STA64_UI_CAPTURE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            rgba.save(std::path::Path::new(&dir).join(format!("bridge-live-{}x{}.png", size.x, size.y))).unwrap();
        }
        let l = layout(size.as_vec2(), Some(1), CANVAS);
        let m = l.movie;
        let (mut min, mut max) = (Vec2::MAX, Vec2::ZERO);
        for (x, y, p) in rgba.enumerate_pixels() {
            let at = Vec2::new(x as f32, y as f32);
            let inside = |r: R| at.x >= r.x && at.x < r.right() && at.y >= r.y && at.y < r.bottom();
            // The square is lit flat green; the view's default tonemapper dims it.
            if inside(m) && p[1] > 100 && p[1] > p[0].saturating_mul(2) {
                min = min.min(at);
                max = max.max(at + 1.0);
            }
            if inside(m) {
                // The edge of the square may be a blend of the two colours.
                assert!(near(p, SPACE) || p[1] > 3, "{size}: ({x},{y}) is {p:?} in the opening");
            } else {
                assert!(near(p, behind_opening(size, x, y)), "{size}: ({x},{y}) is {p:?} outside the opening");
            }
        }
        let want = m.h * CUBE / (2.0 * DISTANCE * (FOV / 2.0).tan());
        let (seen, centre) = (max - min, (min + max) / 2.0);
        assert!((seen.x - want).abs() <= 2.0 && (seen.y - want).abs() <= 2.0, "{size}: square {seen}, wanted {want}");
        assert!((centre - Vec2::new(m.x + m.w / 2.0, m.y + m.h / 2.0)).abs().max_element() <= 1.5, "{size}: centre {centre}");
    }
}
