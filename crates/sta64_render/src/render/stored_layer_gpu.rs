//! Headless GPU check of the stored layer: overlapping additive and blended quads of the shots' material, drawn by
//! a layer camera over a scene camera, give the sums the original engines give. Everything is authored: flat
//! textures, flat plates.
//! Rule (measured on Armada II and the Roots engine): see-through drawings add and blend the frame's stored
//! numbers, each channel clipped at full on its own.
//! It also shows what the layer rests on: the layer camera gets a picture that blends numbers as written, it tests
//! against the scene camera's depth (a plate in front hides the quads), with and without MSAA, and what is solid
//! comes out byte for byte as without the layer.
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frames.
use super::*;
use crate::render::fx::stock_shots::{ShotParams, StockShotMaterial, StockShotsMaterialPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::render::render_resource::{Extent3d, TextureDimension};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::RenderPlugin;
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const SIZE: u32 = 240;
/// The view is this many units wide and high.
const SPAN: f32 = 12.0;
/// The additive quads' colour (invented).
const GLOW: [u8; 3] = [60, 90, 120];
/// The blended quads' colour; their texture's alpha is [`HALF`].
const VEIL: [u8; 3] = [200, 200, 200];
const HALF: u8 = 128;
/// The unlit surface behind the lower row.
const GREY: [u8; 3] = [128, 128, 128];
/// The solid plate in front of the right half of every cell.
const PLATE: [u8; 3] = [40, 160, 90];
/// Cell centres: four columns, the upper row over black, the lower over grey.
const X: [f32; 4] = [-4.5, -1.5, 1.5, 4.5];
/// The factor of the tinted glows, which fill the gap between the rows.
const TINT: [f32; 3] = [1.0, 0.5, 0.25];
/// Where they are: three of them on one place, over black.
const TINTED: Vec2 = Vec2::new(0.0, 0.0);
const Y: [f32; 2] = [3.0, -3.0];

fn flat(colour: [u8; 3], alpha: u8) -> Image {
    let [r, g, b] = colour;
    Image::new_fill(Extent3d { width: 4, height: 4, depth_or_array_layers: 1 }, TextureDimension::D2, &[r, g, b, alpha], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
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

/// The scene drawn with or without the layer camera, or `None` without a hardware adapter.
fn frame(msaa: Msaa, layer: bool) -> Option<Vec<u8>> {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.add_plugins((StockShotsMaterialPlugin, StoredLayerPlugin));
    app.finish();
    app.cleanup();
    app.insert_resource(ClearColor(Color::BLACK));
    let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    let lens = || {
        (
            Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: SPAN, height: SPAN }, ..OrthographicProjection::default_3d() }),
            RenderTarget::from(target.clone()),
            msaa,
            Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        )
    };
    // Without the layer camera the scene camera draws the layer's things itself, as the game does.
    let scene_layers = if layer { RenderLayers::layer(0) } else { RenderLayers::from_layers(&[0, STORED_LAYER]) };
    let scene = app.world_mut().spawn((Camera3d::default(), Camera { order: 0, ..default() }, Tonemapping::None, scene_layers, lens())).id();
    if layer {
        app.world_mut().spawn((camera(scene, 1), lens()));
    }
    let quad = {
        let mut mesh = Mesh::from(Rectangle::new(2.6, 2.6));
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4]);
        app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh)
    };
    let mut material = |colour: [u8; 3], alpha: u8, blended: bool| {
        let texture = app.world_mut().resource_mut::<Assets<Image>>().add(flat(colour, alpha));
        let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::new(0.0, 0.0, 0.0, if blended { 1.0 } else { 0.0 }), tint: Vec4::ONE };
        app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params, texture })
    };
    // The additive texture's alpha is 0: an additive drawing covers nothing whatever its alpha holds.
    let glow = material(GLOW, 0, false);
    let veil = material(VEIL, HALF, true);
    let mut z = 0.0;
    let mut put = |x: f32, y: f32, glows: usize, veiled: bool| {
        for _ in 0..glows {
            z += 0.01;
            app.world_mut().spawn((Mesh3d(quad.clone()), MeshMaterial3d(glow.clone()), Transform::from_xyz(x, y, z), RenderLayers::layer(STORED_LAYER)));
        }
        if veiled {
            // In front of the glows of its cell, so it is drawn after them.
            app.world_mut().spawn((Mesh3d(quad.clone()), MeshMaterial3d(veil.clone()), Transform::from_xyz(x, y, 0.5), RenderLayers::layer(STORED_LAYER)));
        }
    };
    // Upper row, over black: one, two and three glows; two glows under a veil.
    put(X[0], Y[0], 1, false);
    put(X[1], Y[0], 2, false);
    put(X[2], Y[0], 3, false);
    put(X[3], Y[0], 2, true);
    // Lower row, over grey: one and two glows; a veil alone (its right half over black); a glow under a veil.
    put(X[0], Y[1], 1, false);
    put(X[1], Y[1], 2, false);
    put(X[2], Y[1], 0, true);
    put(X[3], Y[1], 1, true);
    // Three tinted glows on one place, over black (a shockwave ring is such a stack).
    let strip = {
        let mut mesh = Mesh::from(Rectangle::new(4.0, 1.0));
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 4]);
        app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh)
    };
    let tinted = {
        let texture = app.world_mut().resource_mut::<Assets<Image>>().add(flat(GLOW, 255));
        let params = ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::ZERO, tint: Vec3::from(TINT).extend(1.0) };
        app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params, texture })
    };
    for i in 0..3 {
        app.world_mut().spawn((Mesh3d(strip.clone()), MeshMaterial3d(tinted.clone()), Transform::from_translation(TINTED.extend(0.6 + 0.01 * i as f32)), RenderLayers::layer(STORED_LAYER)));
    }
    let mut solid = |size: Vec2, at: Vec3, colour: [u8; 3]| {
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(size.x, size.y));
        let [r, g, b] = colour;
        let m = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb_u8(r, g, b), unlit: true, ..default() });
        app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(m), Transform::from_translation(at)));
    };
    // The grey surface ends under the middle of the veil-only cell.
    solid(Vec2::new(SPAN / 2.0 + X[2], 5.0), Vec3::new((X[2] - SPAN / 2.0) / 2.0, Y[1], -1.0), GREY);
    solid(Vec2::new(3.0, 5.0), Vec3::new(X[3], Y[1], -1.0), GREY);
    for x in X {
        for y in Y {
            // The right third of each cell, in front of everything.
            solid(Vec2::new(0.8, 2.6), Vec3::new(x + 0.9, y, 2.0), PLATE);
        }
    }
    for _ in 0..12 {
        app.update();
    }
    let adapter = app
        .world()
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .cloned()
        .or_else(|| app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()))?;
    if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return None;
    }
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
    let data = out.lock().unwrap().clone().expect("a capture").data.expect("pixels");
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, data.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        if let Ok(d) = img.try_into_dynamic() {
            let _ = d.to_rgb8().save(format!("{dir}/stored-layer-{}-msaa{}.png", if layer { "on" } else { "off" }, msaa.samples()));
        }
    }
    Some(data)
}

/// The stored numbers of `under` seen through a veil of [`VEIL`] at [`HALF`].
fn veiled(under: [u8; 3]) -> [u8; 3] {
    let a = HALF as f32 / 255.0;
    [0, 1, 2].map(|i| (under[i] as f32 * (1.0 - a) + VEIL[i] as f32 * a).round() as u8)
}

fn check(msaa: Msaa) {
    let (Some(on), Some(off)) = (frame(msaa, true), frame(msaa, false)) else {
        eprintln!("SKIP: no hardware render adapter");
        return;
    };
    let n = msaa.samples();
    // The see-through part of a cell is left of its centre, the plate right of it.
    let glow = |f: &[u8], col: usize, row: usize| at(f, X[col] - 0.5, Y[row]);
    // With the layer: sums of the stored numbers, clipped per channel.
    assert_near(glow(&on, 0, 0), [60, 90, 120], &format!("msaa {n}: one glow on black"));
    assert_near(glow(&on, 1, 0), [120, 180, 240], &format!("msaa {n}: two glows on black"));
    assert_near(glow(&on, 2, 0), [180, 255, 255], &format!("msaa {n}: three glows on black"));
    assert_near(glow(&on, 0, 1), [188, 218, 248], &format!("msaa {n}: one glow on grey"));
    assert_near(glow(&on, 1, 1), [248, 255, 255], &format!("msaa {n}: two glows on grey"));
    // A tint multiplies the stored numbers, and the stack adds the products: three times (60, 45, 30).
    assert_near(at(&on, TINTED.x, TINTED.y), [180, 135, 90], &format!("msaa {n}: three tinted glows on black"));
    // A veil blends the stored numbers behind it with its own.
    assert_near(glow(&on, 3, 0), veiled([120, 180, 240]), &format!("msaa {n}: a veil over two glows on black"));
    assert_near(glow(&on, 2, 1), veiled(GREY), &format!("msaa {n}: a veil over grey"));
    assert_near(at(&on, X[2] + 0.25, Y[1]), veiled([0; 3]), &format!("msaa {n}: a veil over black"));
    assert_near(glow(&on, 3, 1), veiled([188, 218, 248]), &format!("msaa {n}: a veil over a glow on grey"));
    // The scene's depth holds for the layer: the plate hides what is behind it.
    for (col, x) in X.into_iter().enumerate() {
        for (row, y) in Y.into_iter().enumerate() {
            assert_eq!(at(&on, x + 0.9, y), PLATE, "msaa {n}: the plate of cell {col},{row} hides the layer's quads");
        }
    }
    // Control, without the layer: the same quads blend as light.
    assert_near(glow(&off, 0, 0), [60, 90, 120], &format!("msaa {n}, no layer: one glow on black"));
    assert_near(glow(&off, 1, 0), [85, 125, 165], &format!("msaa {n}, no layer: two glows on black"));
    // What no see-through quad touches is the same picture, byte for byte.
    let mut solid_pixels = 0;
    for py in 0..SIZE {
        for px in 0..SIZE {
            let (x, y) = ((px as f32 + 0.5) / SIZE as f32 * SPAN - SPAN / 2.0, SPAN / 2.0 - (py as f32 + 0.5) / SIZE as f32 * SPAN);
            // Outside every quad by a margin, or well inside a plate.
            let in_quad = X.iter().any(|cx| (x - cx).abs() < 1.4) && Y.iter().any(|cy| (y - cy).abs() < 1.4);
            let in_plate = X.iter().any(|cx| (x - cx - 0.9).abs() < 0.3) && Y.iter().any(|cy| (y - cy).abs() < 1.2);
            let in_strip = (x - TINTED.x).abs() < 2.2 && (y - TINTED.y).abs() < 0.7;
            if (in_quad && !in_plate) || in_strip {
                continue;
            }
            let i = ((py * SIZE + px) * 4) as usize;
            assert_eq!(on[i..i + 3], off[i..i + 3], "msaa {n}: solid pixel {px},{py} differs with the layer");
            solid_pixels += 1;
        }
    }
    assert!(solid_pixels > (SIZE * SIZE / 3) as usize, "the comparison covers the solid parts");
}

#[test]
fn overlapping_glows_add_their_stored_numbers_in_the_layer() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    check(Msaa::Off);
}

#[test]
fn the_layer_holds_under_multisampling() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    check(Msaa::Sample4);
}
