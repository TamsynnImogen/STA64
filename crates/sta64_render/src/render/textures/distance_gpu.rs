//! Headless GPU check of textures at a distance, through the game's own loading. Everything is authored: a fine checker
//! in block-compressed files of one level, and an uncompressed file whose small levels have another colour than its
//! large ones, each drawn so small that several texels fall on a pixel.
//! Rule (read from the Fleet Operations hooks, static): missing levels are made, so the checker is an even grey; levels
//! in the file are shown. In STA64's own mods the one-level checker stays one level, which also shows that the scene
//! would flicker without them.
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frame.
use super::distance::tests::{Pictures, dds_file};
use super::*;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::RenderPlugin;
use bevy::render::renderer::{RenderAdapterInfo, RenderDevice};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use sta_assets::dds::{DdsKind, encode};
use sta_vfs::PictureSearch;
use std::sync::{Arc, Mutex};

/// The view is this many pixels and units wide and high.
const SIZE: u32 = 96;
/// Texels of a texture's side, and the pixels it is drawn on: about nine texels on each.
const TEXELS: u32 = 128;
const DRAWN: f32 = 14.0;

#[test]
fn distant_textures_are_drawn_from_their_smaller_levels() {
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
    app.finish();
    app.cleanup();
    let adapter = app
        .world()
        .get_resource::<RenderAdapterInfo>()
        .cloned()
        .or_else(|| app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<RenderAdapterInfo>().cloned()));
    let Some(adapter) = adapter.filter(|a| !crate::shared::adapter::is_software_adapter(a.device_type, &a.name)) else {
        eprintln!("SKIP: no hardware adapter available");
        return;
    };
    let formats = app.world().get_resource::<RenderDevice>().map_or(CompressedImageFormats::NONE, |d| CompressedImageFormats::from_features(d.features()));
    if !formats.contains(CompressedImageFormats::BC) {
        eprintln!("SKIP: {} takes no block-compressed textures", adapter.name);
        return;
    }

    // Cells of two texels, black and white.
    let pixels = (0..TEXELS * TEXELS).flat_map(|i| if (i % TEXELS / 2 + i / TEXELS / 2).is_multiple_of(2) { [255; 4] } else { [0, 0, 0, 255] }).collect();
    let checker = Rgba { width: TEXELS, height: TEXELS, has_alpha: true, pixels };
    // Red in the three largest levels, green below (blue first in the file).
    let coded: Vec<u8> = (0..8).flat_map(|l| (if l < 3 { [0, 0, 255, 255] } else { [0, 255, 0, 255] }).repeat(((TEXELS >> l) * (TEXELS >> l)) as usize)).collect();
    let pictures = Pictures::new("gpu", &[
        ("one.dds", dds_file(Some(b"DXT1"), TEXELS, 1, &encode(DdsKind::Bc1, &checker))),
        ("five.dds", dds_file(Some(b"DXT5"), TEXELS, 1, &encode(DdsKind::Bc3, &checker))),
        ("coded.dds", dds_file(None, TEXELS, 8, &coded)),
    ]);

    app.insert_resource(ClearColor(Color::BLACK));
    let mut target = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    target.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    app.world_mut().spawn((
        Camera3d::default(),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: SIZE as f32, height: SIZE as f32 }, ..OrthographicProjection::default_3d() }),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(DRAWN, DRAWN));
    const X: [f32; 3] = [-30.0, 0.0, 30.0];
    for (y, search) in [(20.0, PictureSearch::FleetOperations), (-20.0, PictureSearch::Own)] {
        let vfs = pictures.mount(search);
        let mut cache = TextureCache::default();
        for (x, name) in X.into_iter().zip(["one", "five", "coded"]) {
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            let texture = Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats }.colour(name, false).expect(name);
            let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color_texture: Some(texture), unlit: true, ..default() });
            app.world_mut().spawn((Mesh3d(quad.clone()), MeshMaterial3d(material), Transform::from_xyz(x, y, 0.0)));
        }
    }
    for _ in 0..12 {
        app.update();
    }
    let shot = Arc::new(Mutex::new(None::<Image>));
    let sink = Arc::clone(&shot);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |captured: On<ScreenshotCaptured>| {
        *sink.lock().unwrap() = Some(captured.image.clone());
    });
    for _ in 0..60 {
        app.update();
        if shot.lock().unwrap().is_some() {
            break;
        }
    }
    let frame = shot.lock().unwrap().take().expect("a capture");
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(picture) = frame.clone().try_into_dynamic() {
            let _ = picture.to_rgb8().save(format!("{dir}/textures-at-a-distance.png"));
        }
    }
    let data = frame.data.expect("pixels");
    // The pixels well inside the quad at `(x, y)`.
    let inside = |x: f32, y: f32| -> Vec<[u8; 3]> {
        let (cx, cy) = ((x + SIZE as f32 / 2.0) as u32, (SIZE as f32 / 2.0 - y) as u32);
        (cy - 4..cy + 4).flat_map(|py| (cx - 4..cx + 4).map(move |px| ((py * SIZE + px) * 4) as usize)).map(|i| [data[i], data[i + 1], data[i + 2]]).collect()
    };
    for (x, name) in X.into_iter().zip(["BC1", "BC3"]) {
        let even = inside(x, 20.0);
        assert!(even.iter().flatten().all(|c| c.abs_diff(128) <= 8), "{name}: not an even grey: {even:?}");
        let restless = inside(x, -20.0);
        let (low, high) = restless.iter().fold((255, 0), |(low, high), p| (p[0].min(low), p[0].max(high)));
        assert!(high - low > 60, "{name}: one level is uneven at this size, or the scene shows nothing: {low}..{high}");
    }
    assert!(inside(X[2], 20.0).iter().all(|&[r, g, b]| r < 8 && g > 247 && b < 8), "the file's small levels are shown");
    assert!(inside(X[2], -20.0).iter().all(|&[r, g, b]| r > 247 && g < 8 && b < 8), "an own mod's are made from the largest");
}
