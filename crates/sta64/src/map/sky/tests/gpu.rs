//! Headless GPU check of a layered sky with stars, on an authored model (no game data): an opaque cube, an
//! additive sheet inside it over the left half of the view, and one star on each side at the starfield's radius.
//! The additive sheet must add onto the cube, and neither may hide a star; the cube's corners lie past the
//! camera's far plane and are drawn all the same.
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frame.
use super::{STARFIELD_RADIUS, cube, model, scale, square};
use crate::render::model_scene::{self, SpawnCtx};
use crate::render::textures::{Loader, TextureCache};
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const SIZE: u32 = 128;

#[test]
fn stars_show_through_a_blended_sky_layer() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _gpu = crate::bench::frames::gpu_serial();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.insert_resource(ClearColor(Color::BLACK));
    let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    app.world_mut().spawn((
        Camera3d::default(),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        // A far plane nearer than the sky: nothing may be clipped or culled by it.
        Projection::Perspective(PerspectiveProjection { near: 1.0, far: 120_000.0, ..default() }),
        Transform::IDENTITY,
    ));
    // Model z is mirrored on spawn: +z here is in front of the camera.
    let left = square(200.0, 200.0).map(|[x, y, z]| [(x - 200.0) * 0.5, y, z]);
    let sky = model(&[("alphathreshold", cube(400.0)), ("additive", vec![left])]);
    app.add_systems(
        Startup,
        move |mut commands: Commands,
              mut meshes: ResMut<Assets<Mesh>>,
              mut materials: ResMut<Assets<StandardMaterial>>,
              mut images: ResMut<Assets<Image>>| {
            let root = commands.spawn((Transform::from_scale(Vec3::splat(scale(&sky))), Visibility::default())).id();
            let (vfs, sprites) = (sta_vfs::Vfs::default(), Default::default());
            let mut cache = TextureCache::default();
            let mut ctx = SpawnCtx {
                commands: &mut commands,
                meshes: &mut meshes,
                materials: &mut materials,
                textures: Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: bevy::image::CompressedImageFormats::NONE },
                team: Color::WHITE,
                borg: false,
                sprites: &sprites,
                damage: crate::render::model_scene::DamageNodes::LeftOut,
                normal_maps: false,
                parts: None,
                model_key: "sky".into(),
                unlit: true,
                scale: 1.0,
                diffuse_tint: false,
            };
            model_scene::spawn(&mut ctx, &sky, root);
            let star = meshes.add(Rectangle::new(6000.0, 6000.0));
            let blue = materials.add(StandardMaterial { base_color: Color::linear_rgb(0.0, 0.0, 0.5), unlit: true, alpha_mode: AlphaMode::Add, ..default() });
            for x in [-15_000.0, 15_000.0] {
                commands.spawn((Mesh3d(star.clone()), MeshMaterial3d(blue.clone()), Transform::from_xyz(x, 0.0, -STARFIELD_RADIUS)));
            }
        },
    );
    app.finish();
    app.cleanup();
    app.update();
    // The model has no textures: colour the opaque shell green and the additive sheet red.
    let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
    let ids: Vec<_> = materials.ids().collect();
    for id in ids {
        let mut m = materials.get_mut(id).expect("a material");
        if m.base_color == Color::WHITE {
            m.base_color = if m.alpha_mode == AlphaMode::Add { Color::linear_rgb(0.5, 0.0, 0.0) } else { Color::linear_rgb(0.0, 0.5, 0.0) };
        }
    }
    for _ in 0..12 {
        app.update();
    }
    let out = Arc::new(Mutex::new(None::<Image>));
    let sink = Arc::clone(&out);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        *sink.lock().unwrap() = Some(shot.image.clone());
    });
    for _ in 0..60 {
        app.update();
        if out.lock().unwrap().is_some() {
            break;
        }
    }
    let image = out.lock().unwrap().clone().expect("a capture");
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        image.clone().try_into_dynamic().expect("an image").to_rgb8().save(format!("{dir}/sky-layers.png")).expect("save");
    }
    let frame = image.data.expect("pixels");
    let lit = |x: u32, y: u32| {
        let i = ((y * SIZE + x) * 4) as usize;
        [0, 1, 2].map(|c| frame[i + c] > 100)
    };
    assert_eq!(lit(20, 20), [true, true, false], "the sheet adds onto the shell");
    assert_eq!(lit(108, 20), [false, true, false], "the shell alone");
    assert_eq!(lit(126, 1), [false, true, false], "a corner of the view");
    assert_eq!(lit(41, 64), [true, true, true], "a star behind both layers' distances shows");
    assert_eq!(lit(87, 64), [false, true, true], "a star over the shell shows");
}
