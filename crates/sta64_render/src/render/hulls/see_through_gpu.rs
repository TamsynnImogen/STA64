//! Headless GPU check of additive and blended model parts under the Stock look, through the game's own conversion
//! ([`super::apply`]). Everything is authored: flat textures whose alpha is 0, about one half or 255, and quads whose
//! normals face the light, stand at 60 degrees to it or point away from it.
//! Rule (measured on Armada II and the Roots engine): an additive part adds the same colour whatever its texture's
//! alpha holds, additive and blended parts take the scene's light, and lighting model 0 stays flat. A fading unit's
//! additive parts add that much less light (STA64's own rule, not measured).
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
/// The unlit surface behind the lowest row.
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

fn flat_texture(alpha: u8) -> Image {
    let [r, g, b] = COLOUR;
    Image::new_fill(Extent3d { width: 4, height: 4, depth_or_array_layers: 1 }, TextureDimension::D2, &[r, g, b, alpha], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

/// The textures' colour as light scaled by `opacity`, in the frame's numbers.
fn faded(opacity: f32) -> [u8; 3] {
    let [r, g, b] = COLOUR;
    let c = Color::srgb_u8(r, g, b).to_linear() * opacity;
    let c = Srgba::from(c);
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
    assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2), "{what}: drawn {got:?}, expected {want:?}");
}

#[test]
fn additive_parts_ignore_the_textures_alpha_and_take_the_light() {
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
    // The fades, in the game's order.
    app.add_systems(Update, fade::apply.after(HullApply));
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
    let textures = [0u8, 128, 255].map(|a| app.world_mut().resource_mut::<Assets<Image>>().add(flat_texture(a)));
    let normals = [Vec3::Z, Vec3::new(0.75f32.sqrt(), 0.0, 0.5), Vec3::NEG_Z];
    let quads = normals.map(|n| {
        let mesh = Mesh::from(Rectangle::new(1.5, 1.5)).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![n.to_array(); 4]);
        app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh)
    });
    let mut part = |x: f32, y: f32, texture: usize, normal: usize, blend: HullBlend, model: u8| {
        let (alpha_mode, unlit) = if blend == HullBlend::Add { (AlphaMode::Add, true) } else { (AlphaMode::Blend, false) };
        let std = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color_texture: Some(textures[texture].clone()), alpha_mode, unlit, ..default() });
        let light = StockLight { ambient: [0.0; 3], diffuse: if model == 0 { [0.5; 3] } else { [1.0; 3] }, specular: [0.0; 3], power: 1.0, model };
        app.world_mut().spawn((Mesh3d(quads[normal].clone()), MeshMaterial3d(std), HullPart { stock: Some(light), blend, ..default() }, Transform::from_xyz(x, y, 0.0))).id()
    };
    // Columns: the texture's alpha. Rows from the top: additive facing the light, at 60 degrees, away from it;
    // additive with model 0, away from the light; blended, facing the light, in front of the unlit surface.
    const X: [f32; 3] = [-3.0, -1.0, 1.0];
    const Y: [f32; 5] = [4.0, 2.0, 0.0, -2.0, -4.0];
    for (texture, x) in X.into_iter().enumerate() {
        for (normal, y) in Y.into_iter().take(3).enumerate() {
            part(x, y, texture, normal, HullBlend::Add, 1);
        }
        part(x, Y[3], texture, 2, HullBlend::Add, 0);
        part(x, Y[4], texture, 0, HullBlend::Alpha, 1);
    }
    // Last column: additive before the unlit surface; blended and opaque in alpha, away from the light and model 0.
    part(3.0, Y[4], 0, 0, HullBlend::Add, 1);
    part(3.0, Y[0], 2, 2, HullBlend::Alpha, 1);
    part(3.0, Y[1], 2, 2, HullBlend::Alpha, 0);
    // Two additive parts of a unit at half opacity, the textures' alpha 0 and 255.
    let fading = [part(3.0, Y[2], 0, 0, HullBlend::Add, 1), part(3.0, Y[3], 2, 0, HullBlend::Add, 1)];
    let unit = app.world_mut().spawn((crate::render::fx::specials::UnitFade { cloak: 0.5, build: 1.0 }, Transform::default(), Visibility::default())).id();
    for p in fading {
        app.world_mut().entity_mut(p).insert(ChildOf(unit));
    }
    let plane = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(SPAN, 1.9));
    let [r, g, b] = BEHIND;
    let behind = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb_u8(r, g, b), unlit: true, ..default() });
    app.world_mut().spawn((Mesh3d(plane), MeshMaterial3d(behind), Transform::from_xyz(0.0, Y[4], -1.0)));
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
            let _ = d.to_rgb8().save(format!("{dir}/see-through.png"));
        }
    }
    let half = COLOUR.map(|c| c / 2);
    for (x, alpha) in X.into_iter().zip([0, 128, 255]) {
        assert_near(at(&frame, x, Y[0]), COLOUR, &format!("additive, alpha {alpha}, facing the light"));
        assert_near(at(&frame, x, Y[1]), half, &format!("additive, alpha {alpha}, at 60 degrees"));
        assert_near(at(&frame, x, Y[2]), [0; 3], &format!("additive, alpha {alpha}, away from the light"));
        assert_near(at(&frame, x, Y[3]), half, &format!("additive, alpha {alpha}, model 0 away from the light"));
    }
    assert_near(at(&frame, X[0], Y[4]), BEHIND, "blended with alpha 0");
    assert_near(at(&frame, X[2], Y[4]), COLOUR, "blended with full alpha");
    let mixed = at(&frame, X[1], Y[4]);
    assert!((20..COLOUR[0]).contains(&mixed[0]) && (COLOUR[2] + 10..BEHIND[2]).contains(&mixed[2]), "blended with half alpha: {mixed:?}");
    let added = at(&frame, 3.0, Y[4]);
    assert_near([added[0], added[1], 0], [COLOUR[0], COLOUR[1], 0], "additive with alpha 0 over a surface");
    assert!(added[2] >= BEHIND[2], "an additive part covers nothing: {added:?}");
    assert_near(at(&frame, 3.0, Y[0]), [0; 3], "blended, away from the light");
    assert_near(at(&frame, 3.0, Y[1]), half, "blended, model 0 away from the light");
    assert_near(at(&frame, 3.0, Y[2]), faded(0.5), "additive, alpha 0, its unit at half opacity");
    assert_near(at(&frame, 3.0, Y[3]), faded(0.5), "additive, alpha 255, its unit at half opacity");
}
