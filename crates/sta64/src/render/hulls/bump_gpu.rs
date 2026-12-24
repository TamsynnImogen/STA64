//! Headless GPU check of the light on bump-mapped hulls: tiles of a constant slope under one light, each held
//! to the rule's own formula. The normal is (red, green, blue) of a Direct3D normal map along the directions in
//! which u and v grow and the surface normal; the colour is the material's diffuse times N.L, with no strength
//! factor and no ambient light (measured on Armada II and the Roots engine). A height map's normal is (-dh/du, -dh/dv, 1).
//! Everything is authored. Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT`
//! keeps the frame.
use super::*;
use crate::render::mapped::HullMaps;
use crate::render::stock::hulls::StockLight;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::RenderPlugin;
use bevy::window::ExitCondition;
use sta_assets::Rgba;
use std::sync::{Arc, Mutex};

const SIZE: u32 = 256;
/// Tiles per row, one world unit apart; the camera shows exactly the grid.
const GRID: usize = 6;
const DIFFUSE: f32 = 0.8;
/// A tile's size: not square, so u and v stretch differently over it.
const TILE: Vec2 = Vec2::new(0.9, 0.6);
const BACK: &str = "back face";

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

/// A constant Direct3D normal map leaning `u` and `v` degrees towards +u and +v, uploaded as the loader does.
fn slope(u: f32, v: f32) -> (Image, Vec3) {
    let n = Vec3::new(u.to_radians().sin(), v.to_radians().sin(), 0.0);
    let n = n.with_z((1.0 - n.length_squared()).sqrt());
    let texel = ((n * 0.5 + 0.5) * 255.0).round();
    (normal_map([texel.x as u8, texel.y as u8, texel.z as u8]), n)
}

fn normal_map(texel: [u8; 3]) -> Image {
    let mut px = Rgba { width: 8, height: 8, has_alpha: false, pixels: [texel[0], texel[1], texel[2], 255].repeat(64) };
    sta_assets::pixels::convert_direct3d_normal_map(&mut px);
    crate::render::textures::upload(&sta_assets::pixels::generate_normal_mips(&px), false)
}

/// A height ramp of `step` per texel along u.
fn ramp(step: i32) -> (Image, Vec3) {
    let px = Rgba { width: 32, height: 32, has_alpha: false, pixels: (0..1024).flat_map(|i| [(i % 32 * step).rem_euclid(256) as u8, 0, 0, 255]).collect() };
    let normal = sta_assets::pixels::height_to_normal(&px);
    let n = Vec3::new(-2.0 * step as f32 / 255.0, 0.0, 1.0).normalize();
    (crate::render::textures::upload(&sta_assets::pixels::generate_normal_mips(&normal), false), n)
}

#[test]
fn relief_is_lit_from_the_side_the_light_is_on() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = crate::bench::frames::gpu_serial();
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
    // White scene ambient and a grey material ambient: a bump-mapped part must take none of it.
    app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 100.0, ..default() });
    let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    app.world_mut().spawn((
        Camera3d::default(),
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::Fixed { width: GRID as f32, height: GRID as f32 },
            ..OrthographicProjection::default_3d()
        }),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        // Far off, so the eye is square to every tile (the highlight).
        Transform::from_xyz(0.0, 0.0, 200.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    // Towards the light: from the left and above, in front of the tiles.
    let light = Vec3::new(-0.6, 0.5, 0.0);
    let light = light.with_z((1.0 - light.length_squared()).sqrt());
    app.world_mut().spawn((DirectionalLight { color: Color::WHITE, illuminance: 6000.0, ..default() }, Transform::from_translation(light).looking_at(Vec3::ZERO, Vec3::Y)));

    // (name, map, the normal in (u, v, out), the UVs' transform, a specular map)
    let mut tiles: Vec<(String, Option<Image>, Vec3, Mat2, bool)> = Vec::new();
    for a in [0.0, 15.0, -15.0, 30.0, -30.0] {
        let (map, n) = slope(a, 0.0);
        tiles.push((format!("u{a:+}"), Some(map), n, Mat2::IDENTITY, false));
        let (map, n) = slope(0.0, a);
        tiles.push((format!("v{a:+}"), Some(map), n, Mat2::IDENTITY, false));
    }
    for (name, mirror) in [("mirrored u", Vec2::new(-1.0, 1.0)), ("mirrored v", Vec2::new(1.0, -1.0)), ("mirrored u and v", -Vec2::ONE)] {
        for a in [25.0, -25.0] {
            let (map, n) = slope(a, 0.4 * a);
            tiles.push((format!("{name} {a:+}"), Some(map), n, Mat2::from_diagonal(mirror), false));
        }
    }
    // Turned and skewed UVs: the directions of u and v are no longer the tile's own, nor square to each other.
    let (map, n) = slope(25.0, -15.0);
    tiles.push(("turned".into(), Some(map.clone()), n, Mat2::from_angle(0.7), false));
    tiles.push(("skewed".into(), Some(map.clone()), n, Mat2::from_cols(Vec2::X, Vec2::new(0.4, 1.0)), false));
    // Seen from behind (a two-sided part): turned about the upright axis, so u runs to the left.
    tiles.push((BACK.into(), Some(map), n, Mat2::IDENTITY, false));
    for step in [8, -8] {
        let (map, n) = ramp(step);
        tiles.push((format!("height step {step:+}"), Some(map), n, Mat2::IDENTITY, false));
    }
    // A grey normal map holds no direction: black, not lit as some slope.
    tiles.push(("grey".into(), Some(normal_map([128; 3])), Vec3::ZERO, Mat2::IDENTITY, false));
    let half = (light + Vec3::Z).normalize();
    // The normal half way to the light in (u, v, out), and the opposite slope: only the first shines.
    for (name, sign) in [("shine", 1.0), ("no shine", -1.0)] {
        let n = Vec3::new(half.x * sign, -half.y * sign, half.z);
        let texel = ((n * 0.5 + 0.5) * 255.0).round();
        for spec in [false, true] {
            tiles.push((format!("{name} {spec}"), Some(normal_map([texel.x as u8, texel.y as u8, texel.z as u8])), n, Mat2::IDENTITY, spec));
        }
    }
    tiles.push(("no map".into(), None, Vec3::Z, Mat2::IDENTITY, false));
    assert!(tiles.len() <= GRID * GRID);

    let white = Image::new(Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, TextureDimension::D2, vec![255; 4], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    let white = app.world_mut().resource_mut::<Assets<Image>>().add(white);
    let centre = |i: usize| ((i % GRID) as f32 + 0.5, (i / GRID) as f32 + 0.5);
    for (i, (name, map, _, uv_of, spec)) in tiles.iter().enumerate() {
        let mut mesh = Mesh::from(Rectangle::from_size(TILE));
        if let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
            for uv in uvs {
                *uv = (*uv_of * (Vec2::from(*uv) - 0.5) + 0.5).to_array();
            }
        }
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        let map = map.clone().map(|m| app.world_mut().resource_mut::<Assets<Image>>().add(m));
        let part = HullPart {
            mapped_bump: map.is_some(),
            stock: Some(StockLight { ambient: [0.2; 3], diffuse: [DIFFUSE; 3], specular: [0.0; 3], power: 1.0, model: 1 }),
            ..default()
        };
        let source = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { normal_map_texture: map, double_sided: true, cull_mode: None, ..default() });
        let (x, y) = centre(i);
        let at = Transform::from_xyz(x - GRID as f32 / 2.0, GRID as f32 / 2.0 - y, 0.0);
        let at = if name == BACK { at.with_rotation(Quat::from_rotation_y(std::f32::consts::PI)) } else { at };
        let mut tile = app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(source), part, at));
        if *spec {
            tile.insert(HullMaps { specular: Some(white.clone()), emissive: None });
        }
    }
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
    if crate::bench::frames::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return;
    }
    let frame = shoot(&mut app, &target);
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, frame.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        if let Ok(d) = img.try_into_dynamic() {
            let _ = d.to_rgb8().save(format!("{dir}/bump-tiles.png"));
        }
    }
    let shown = |i: usize| {
        let (x, y) = centre(i);
        let scale = SIZE as f32 / GRID as f32;
        frame[(((y * scale) as u32 * SIZE + (x * scale) as u32) * 4) as usize]
    };
    let mut wrong = Vec::new();
    for (i, (name, map, n, uv_of, spec)) in tiles.iter().enumerate() {
        // The way over the tile (right, down) along which only u, or only v, grows.
        let way = Mat2::from_diagonal(TILE) * uv_of.inverse();
        let side = if name == BACK { -1.0 } else { 1.0 };
        let along = |c: Vec2| Vec3::new(c.x * side, -c.y, 0.0).normalize();
        let normal = along(way.x_axis) * n.x + along(way.y_axis) * n.y + Vec3::Z * n.z;
        // Shorter or longer only where u and v are not square to each other; the light takes it as it is.
        let ambient = if map.is_some() { 0.0 } else { 0.2 };
        let want = 255.0 * (ambient + DIFFUSE * normal.dot(light).max(0.0)).min(1.0);
        let got = f32::from(shown(i));
        eprintln!("{name}: {got}, want {want:.0}{}", if *spec { " plus the highlight" } else { "" });
        if !*spec && (got - want).abs() > 3.0 {
            wrong.push(format!("{name}: {got}, want {want:.0}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
    let tile = |name: &str| i32::from(shown(tiles.iter().position(|t| t.0 == name).unwrap()));
    assert!(tile("shine true") > tile("shine false") + 20, "a specular map's highlight sits on the slope that faces half way to the light");
    assert!(tile("no shine true") <= tile("no shine false") + 2, "and not on the opposite slope");
}
