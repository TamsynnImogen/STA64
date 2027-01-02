//! Headless GPU check of hull damage on authored hull quads: a part with a slot of marks shows one where it is, on the
//! side it was struck, glows while fresh and not when cold, and a part without a tag next to it draws pixel for pixel
//! as with the option off. Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the
//! frames.
use super::*;
use crate::render::hulls::{HullMaterial, HullPlugin, HullView, hull_material};
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::Mutex;

const SIZE: u32 = 256;

fn shoot(app: &mut App, target: &Handle<Image>, name: &str) -> Vec<u8> {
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
    let frame = out.lock().unwrap().clone().expect("a capture").data.expect("pixels");
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let img = Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, frame.clone(), TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
        if let Ok(d) = img.try_into_dynamic() {
            let _ = d.to_rgb8().save(format!("{dir}/hull-damage-{name}.png"));
        }
    }
    frame
}

/// The mean of the colour over the square of half side 6 pixels round `x`, `y`.
fn mean(frame: &[u8], x: u32, y: u32) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for (y, x) in (y - 6..y + 6).flat_map(|y| (x - 6..x + 6).map(move |x| (y, x))) {
        let i = ((y * SIZE + x) * 4) as usize;
        sum += Vec3::new(frame[i].into(), frame[i + 1].into(), frame[i + 2].into());
    }
    sum / 144.0
}

#[test]
fn a_mark_shows_on_its_part_alone_and_cools() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
            .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    app.add_message::<SimMsg>().add_plugins(HullPlugin);
    app.finish();
    app.cleanup();
    app.insert_resource(ClearColor(Color::BLACK));
    app.insert_resource(GlobalAmbientLight { color: Color::WHITE, brightness: 100.0, ..default() });
    let mut img = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    app.world_mut().spawn((Camera3d::default(), RenderTarget::from(target.clone()), Msaa::Off, Tonemapping::None, Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y)));
    app.world_mut().spawn((DirectionalLight { illuminance: 9000.0, ..default() }, Transform::from_xyz(1.0, 2.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let quad = app.world_mut().resource_mut::<Assets<Mesh>>().add(Rectangle::new(1.9, 1.9));
    let view = app.world().resource::<HullView>().clone();
    let source = StandardMaterial { base_color: Color::srgb(0.7, 0.7, 0.72), ..default() };
    let material = app.world_mut().resource_mut::<Assets<HullMaterial>>().add(hull_material(&source, &HullPart::default(), &view));
    // Three parts that share one material: metal, living, untouched.
    let parts = [-1.0, 1.0].map(|x| app.world_mut().spawn((Mesh3d(quad.clone()), MeshMaterial3d(material.clone()), HullPart::default(), Transform::from_xyz(x, 1.0, 0.0))).id());
    app.world_mut().spawn((Mesh3d(quad.clone()), MeshMaterial3d(material.clone()), HullPart::default(), Transform::from_xyz(0.0, -1.0, 0.0)));
    for _ in 0..12 {
        app.update();
    }
    let adapter = app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()
        .or_else(|| app.get_sub_app(RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()));
    if adapter.is_none_or(|a| crate::shared::adapter::is_software_adapter(a.device_type, &a.name)) {
        eprintln!("SKIP: no hardware adapter available");
        return;
    }
    let clean = shoot(&mut app, &target, "off");

    app.insert_resource(HullDamage(true));
    let show = |app: &mut App, normal: Vec3, heat: f32, name: &str| {
        for (living, part) in [(false, parts[0]), (true, parts[1])] {
            let on = OnPart { part, at: Vec3::ZERO, normal, up: Vec3::Y, scale: 1.0 };
            let mark = Mark { on: vec![on], struck: part, radius: 0.8, born: 0.0, heat, seed: 11.0, share: 0.2, left: 0.2, open: 1.0 };
            let unit = app.world_mut().spawn(HullMarks { marks: vec![mark], model: 0, settled: true, missing: 0.0, living, random: Random(1), changed: true }).id();
            app.world_mut().entity_mut(unit).insert(Name::new("unit"));
        }
        for _ in 0..3 {
            app.update();
        }
        let frame = shoot(app, &target, name);
        let units: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<HullMarks>>().iter(app.world()).collect();
        units.into_iter().for_each(|u| { app.world_mut().despawn(u); });
        app.update();
        app.update();
        frame
    };
    let cold = show(&mut app, Vec3::Z, 0.0, "cold");
    let fresh = show(&mut app, Vec3::Z, 1.0, "fresh");
    let far = show(&mut app, Vec3::NEG_Z, 1.0, "far-side");
    let after = shoot(&mut app, &target, "after");

    // Half a world unit is 30.9 pixels at the quads' distance; their middles are two of those out.
    let (metal, living) = ((66, 66), (190, 66));
    for (at, what) in [(metal, "metal"), (living, "living")] {
        let (bare, cold, fresh) = (mean(&clean, at.0, at.1), mean(&cold, at.0, at.1), mean(&fresh, at.0, at.1));
        eprintln!("{what}: clean {bare} cold {cold} fresh {fresh}");
        assert!(cold.length() < bare.length() * 0.6, "{what}: the cold mark is dark");
        assert!(fresh.x > cold.x + 8.0 && fresh.x > fresh.z, "{what}: the fresh one glows");
        assert!((mean(&far, at.0, at.1) - bare).length() < 1.0, "{what}: the far side of the hull stays clean");
    }
    // The lower half holds the part without marks.
    let lower = (SIZE * SIZE * 2) as usize;
    for (frame, what) in [(&cold, "cold"), (&fresh, "fresh")] {
        assert!(frame[lower..] == clean[lower..], "{what}: the part without marks changed");
    }
    assert!(after == clean, "without marks every pixel is as before");
}
