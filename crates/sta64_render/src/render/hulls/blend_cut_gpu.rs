//! Headless GPU check of the cut-out and of the fixed half under the Stock look, through the game's own conversion
//! ([`super::apply`]). Everything is authored: flat textures of one colour whose alpha is 0, 119, 136 or 255, on quads
//! that face the light, in front of an unlit surface.
//! Rules: a cut-out part drops the texels under half alpha and draws the others whole (measured on Armada I, Armada II,
//! Fleet Operations 4 and Roots); a `translucent` part covers by one half whatever its texture's alpha holds (same
//! games); a blended table entry of a model file before 1.7 covers by the alpha and drops the texels under one half
//! (read from the executables, static).
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frame.
use super::*;
use crate::render::stock::hulls::StockLight;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::RenderPlugin;
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const SIZE: u32 = 160;
/// The view is this many units wide and high.
const SPAN: f32 = 10.0;
/// The textures' colour (invented).
const COLOUR: [u8; 3] = [120, 80, 40];
/// The unlit surface behind every part.
const BEHIND: [u8; 3] = [0, 0, 200];

fn shoot(app: &mut App, target: &Handle<Image>) -> Vec<u8> {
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
    image.data.expect("pixels")
}

/// The textures' colour over the surface behind at `opacity`, blended as light, in the frame's numbers.
fn over(opacity: f32) -> [u8; 3] {
    let light = |[r, g, b]: [u8; 3]| Color::srgb_u8(r, g, b).to_linear();
    let c = Srgba::from(light(COLOUR) * opacity + light(BEHIND) * (1.0 - opacity));
    [c.red, c.green, c.blue].map(|v| (v * 255.0).round() as u8)
}

/// The colour drawn at world point `(x, y)`.
fn at(frame: &[u8], x: f32, y: f32) -> [u8; 3] {
    let px = |v: f32| ((v / SPAN + 0.5) * SIZE as f32) as u32;
    let i = ((px(-y) * SIZE + px(x)) * 4) as usize;
    [frame[i], frame[i + 1], frame[i + 2]]
}

#[track_caller]
fn assert_near(got: [u8; 3], want: [u8; 3], what: &str) {
    assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 3), "{what}: drawn {got:?}, expected {want:?}");
}

#[test]
fn parts_are_cut_at_half_alpha_and_translucent_ones_cover_by_one_half() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.add_plugins(HullPlugin);
    app.finish();
    app.cleanup();
    app.insert_resource(crate::render::profile::RenderProfile::Stock);
    app.insert_resource(ClearColor(Color::BLACK));
    app.insert_resource(GlobalAmbientLight { color: Color::BLACK, brightness: 0.0, ..default() });
    let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    app.world_mut().spawn((
        Camera3d::default(),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: SPAN, height: SPAN }, ..OrthographicProjection::default_3d() }),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        DepthPrepass,
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // One white light shining along -z, onto the quads' faces.
    app.world_mut().spawn((DirectionalLight { color: Color::WHITE, illuminance: 6000.0, ..default() }, Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y)));
    const ALPHAS: [u8; 4] = [0, 119, 136, 255];
    let [r, g, b] = COLOUR;
    let textures = ALPHAS.map(|a| {
        let image = Image::new_fill(Extent3d { width: 4, height: 4, depth_or_array_layers: 1 }, TextureDimension::D2, &[r, g, b, a], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    });
    let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(1.5, 1.5));
    let light = StockLight { ambient: [0.0; 3], diffuse: [1.0; 3], specular: [0.0; 3], power: 1.0, model: 1 };
    // Columns: the texture's alpha. Rows from the top: cut out; translucent; a blended table entry that also tests;
    // an ordinary blended part.
    const X: [f32; 4] = [-3.0, -1.0, 1.0, 3.0];
    const Y: [f32; 4] = [3.0, 1.0, -1.0, -3.0];
    let rows = [
        (AlphaMode::Mask(0.5), HullBlend::Solid, false),
        (AlphaMode::Blend, HullBlend::Half, false),
        (AlphaMode::Blend, HullBlend::Alpha, true),
        (AlphaMode::Blend, HullBlend::Alpha, false),
    ];
    for (y, (alpha_mode, blend, tested)) in Y.into_iter().zip(rows) {
        for (x, texture) in X.into_iter().zip(&textures) {
            let std = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color_texture: Some(texture.clone()), alpha_mode, ..default() });
            app.world_mut().spawn((Mesh3d(quad.clone()), MeshMaterial3d(std), HullPart { stock: Some(light), blend, tested, ..default() }, Transform::from_xyz(x, y, 0.0)));
        }
    }
    let plane = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(SPAN, SPAN));
    let [r, g, b] = BEHIND;
    let behind = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb_u8(r, g, b), unlit: true, ..default() });
    app.world_mut().spawn((Mesh3d(plane), MeshMaterial3d(behind), Transform::from_xyz(0.0, 0.0, -1.0)));
    for _ in 0..12 {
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
    if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return;
    }
    let frame = shoot(&mut app, &target);
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, frame.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        if let Ok(d) = img.try_into_dynamic() {
            let _ = d.to_rgb8().save(format!("{dir}/blend-cut.png"));
        }
    }
    for (x, alpha) in X.into_iter().zip(ALPHAS) {
        let kept = alpha >= 128;
        let share = f32::from(alpha) / 255.0;
        assert_near(at(&frame, x, Y[0]), if kept { COLOUR } else { BEHIND }, &format!("cut out, alpha {alpha}"));
        assert_near(at(&frame, x, Y[1]), over(0.5), &format!("translucent, alpha {alpha}"));
        assert_near(at(&frame, x, Y[2]), if kept { over(share) } else { BEHIND }, &format!("a blended table entry, alpha {alpha}"));
        assert_near(at(&frame, x, Y[3]), over(share), &format!("blended, alpha {alpha}"));
    }
}
