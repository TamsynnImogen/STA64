//! Optional real-GPU regression for the render scale (#1141): at 50% the 3D view is drawn into a picture of half
//! the output's size and laid over the output, the UI over it stays at the output's resolution, and the
//! picture shows the same scene as at native scale. `STA64_GPU_TESTS=1` and a hardware adapter.
use super::*;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::ui::UiTargetCamera;
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const W: u32 = 256;
const H: u32 = 160;
/// The UI column's x, in output pixels.
const COLUMN: u32 = 101;

fn shoot(app: &mut App, target: &Handle<Image>, name: &str) -> image::RgbaImage {
    let out = Arc::new(Mutex::new(None::<Image>));
    let sink = Arc::clone(&out);
    app.world_mut().spawn(Screenshot::image(target.clone())).observe(move |shot: On<ScreenshotCaptured>| {
        *sink.lock().unwrap() = Some(shot.image.clone());
    });
    for _ in 0..60 {
        app.update();
        if out.lock().unwrap().is_some() {
            break;
        }
    }
    let image = out.lock().unwrap().clone().expect("a capture");
    let dynamic = image.try_into_dynamic().unwrap();
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        dynamic.save(std::path::Path::new(&dir).join(format!("render-scale-{name}.png"))).unwrap();
    }
    dynamic.to_rgba8()
}

fn is_magenta(p: &[u8; 4]) -> bool {
    p[0] > 100 && p[2] > 100 && u16::from(p[1]) * 2 < u16::from(p[0])
}

fn is_white(p: &[u8; 4]) -> bool {
    p[0] > 240 && p[1] > 240 && p[2] > 240
}

#[test]
fn a_half_scale_scene_is_laid_over_the_output_under_a_full_resolution_ui_on_gpu() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let _serial = crate::bench::frames::gpu_serial();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .set(ImagePlugin::default_linear())
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.insert_resource(ClearColor(Color::BLACK)).insert_resource(RenderScale::Percent(100)).add_plugins(RenderScalePlugin);
    let mut out = Image::new_target_texture(W, H, TextureFormat::Rgba8UnormSrgb, None);
    out.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let out = app.world_mut().resource_mut::<Assets<Image>>().add(out);
    let output = RenderTarget::from(out.clone());
    // The map's pair: a background camera that clears and a scene camera drawn over it, multisampled as the map's.
    let eye = Transform::from_xyz(0.0, 0.0, 120.0).looking_at(Vec3::ZERO, Vec3::Y);
    app.world_mut().spawn((Camera3d::default(), Camera { order: 0, ..default() }, SceneScaled { output: output.clone() }, Tonemapping::None, RenderLayers::layer(1), eye));
    let scene = app
        .world_mut()
        .spawn((Camera3d::default(), Camera { order: 1, clear_color: ClearColorConfig::None, ..default() }, SceneScaled { output }, Tonemapping::None, eye))
        .id();
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(30.0, 30.0, 30.0));
    let magenta = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(1.0, 0.0, 1.0), unlit: true, ..default() });
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(magenta), Transform::from_rotation(Quat::from_rotation_y(0.4))));
    app.finish();
    app.cleanup();
    for _ in 0..4 {
        app.update();
    }
    let adapter = app
        .world()
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .cloned()
        .or_else(|| app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()));
    let Some(adapter) = adapter else {
        eprintln!("SKIP: no render adapter available");
        return;
    };
    if crate::bench::frames::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return;
    }
    // A one-pixel UI column over the view, drawn by the camera that draws the HUD.
    let column = app
        .world_mut()
        .spawn((
            Node { position_type: PositionType::Absolute, left: Val::Px(COLUMN as f32), top: Val::Px(0.0), width: Val::Px(1.0), height: Val::Percent(100.0), ..default() },
            BackgroundColor(Color::WHITE),
            UiTargetCamera(scene),
        ))
        .id();
    let aim_ui = |app: &mut App| {
        let camera = app.world_mut().run_system_once(move |c: Query<Entity, With<CompositeCamera>>| ui_camera(&c, scene)).unwrap();
        app.world_mut().entity_mut(column).insert(UiTargetCamera(camera));
        for _ in 0..8 {
            app.update();
        }
    };
    aim_ui(&mut app);
    let native = shoot(&mut app, &out, "native");
    assert!(app.world().resource::<ScenePicture>().image.is_none(), "native: no picture");

    *app.world_mut().resource_mut::<RenderScale>() = RenderScale::Percent(50);
    app.update();
    aim_ui(&mut app);
    let picture = app.world().resource::<ScenePicture>().image.clone().expect("50%: a picture");
    let scaled = shoot(&mut app, &out, "scaled");
    let size = app.world().resource::<Assets<Image>>().get(&picture).map(Image::size);
    assert_eq!(size, Some(UVec2::new(W / 2, H / 2)), "the 3D view is drawn at half size");
    assert_eq!(app.world().get::<Camera>(scene).unwrap().physical_target_size(), Some(UVec2::new(W / 2, H / 2)));
    assert_eq!((scaled.width(), scaled.height()), (W, H));

    let count = |img: &image::RgbaImage| img.pixels().filter(|p| is_magenta(&p.0)).count() as f32;
    let (n, s) = (count(&native), count(&scaled));
    assert!(n > 2000.0 && (s - n).abs() / n < 0.1, "the same scene, laid over the whole output: native {n} px, scaled {s} px");
    // The UI stays sharp: exactly one white column, at the output's resolution, over both pictures.
    for (img, name) in [(&native, "native"), (&scaled, "scaled")] {
        for y in [4, H / 2, H - 4] {
            assert!(is_white(&img.get_pixel(COLUMN, y).0), "{name}: the UI column at y {y}");
            for x in [COLUMN - 1, COLUMN + 1] {
                assert!(!is_white(&img.get_pixel(x, y).0), "{name}: the UI column is one pixel wide (x {x}, y {y})");
            }
        }
    }
}

use bevy::ecs::system::RunSystemOnce;
