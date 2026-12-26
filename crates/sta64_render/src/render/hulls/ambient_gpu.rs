//! Headless GPU check of the Stock look's hull light under a map with an ambient colour: ordinary, team, flat (model 0)
//! and bump-mapped tiles, facing the light and away from it, each held to the rule's own formula (`stock/hulls.rs`) in
//! an Armada I and an Armada II install. Everything is authored, the texture white. Needs `STA64_GPU_TESTS=1` and a
//! hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frames.
use super::*;
use crate::render::stock::hulls::StockLight;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::RenderPlugin;
use bevy::window::ExitCondition;
use sta_content::Profile;
use std::sync::{Arc, Mutex};

const TILES: u32 = 5;
const TILE: u32 = 32;
const SCENE: Vec3 = Vec3::new(0.3, 0.2, 0.1);
const LIGHT: f32 = 0.5;
const AMBIENT: Vec3 = Vec3::new(0.1, 0.3, 0.2);
const DIFFUSE: Vec3 = Vec3::new(0.4, 0.8, 0.2);
const TEAM: Vec3 = Vec3::new(0.2, 0.6, 1.0);

/// The tiles' colours: columns ordinary, team, flat, flat team, bump-mapped; the upper row faces the light, the lower
/// one faces away. `None` without a hardware adapter.
fn tiles(profile: Profile) -> Option<Vec<[u8; 3]>> {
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
    app.insert_resource(crate::sim_link::ContentRes(Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap())));
    app.insert_resource(crate::shared::settings::Settings { team_colors: true, ..default() });
    app.insert_resource(ClearColor(Color::BLACK));
    app.insert_resource(GlobalAmbientLight { color: Color::srgb(SCENE.x, SCENE.y, SCENE.z), brightness: 250.0, ..default() });
    let (width, height) = (TILES * TILE, 2 * TILE);
    let mut img = Image::new_target_texture(width, height, TextureFormat::Rgba8UnormSrgb, None);
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(img);
    app.world_mut().spawn((
        Camera3d::default(),
        Projection::Orthographic(OrthographicProjection { scaling_mode: ScalingMode::Fixed { width: TILES as f32, height: 2.0 }, ..OrthographicProjection::default_3d() }),
        RenderTarget::from(target.clone()),
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    app.world_mut().spawn((
        DirectionalLight { color: Color::srgb(LIGHT, LIGHT, LIGHT), illuminance: 6000.0, ..default() },
        crate::shared::match_markers::MapLightSource(true),
        Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    let flat_map = Image::new(Extent3d { width: 1, height: 1, depth_or_array_layers: 1 }, TextureDimension::D2, vec![128, 128, 255, 255], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    let flat_map = app.world_mut().resource_mut::<Assets<Image>>().add(flat_map);
    let light = |model| Some(StockLight { ambient: AMBIENT.to_array(), diffuse: DIFFUSE.to_array(), specular: [0.0; 3], power: 1.0, model });
    let team = HullPart { stock: light(1), team: true, team_face: true, ..default() };
    let parts = [
        HullPart { stock: light(1), ..default() },
        team,
        HullPart { stock: light(0), ..default() },
        HullPart { stock: light(0), ..team },
        HullPart { stock: light(1), mapped_bump: true, ..default() },
    ];
    for (row, normal) in [Vec3::Z, Vec3::NEG_Z].into_iter().enumerate() {
        let mesh = Mesh::from(Rectangle::new(1.0, 1.0)).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![normal.to_array(); 4]);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
        for (column, part) in parts.into_iter().enumerate() {
            let source = StandardMaterial {
                base_color: if part.team { Color::srgb(TEAM.x, TEAM.y, TEAM.z) } else { Color::WHITE },
                normal_map_texture: part.mapped_bump.then(|| flat_map.clone()),
                ..default()
            };
            let source = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(source);
            let at = Transform::from_xyz(column as f32 + 0.5 - TILES as f32 / 2.0, 0.5 - row as f32, 0.0);
            app.world_mut().spawn((Mesh3d(mesh.clone()), MeshMaterial3d(source), part, at));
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
        return None;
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
    let frame = out.lock().unwrap().clone().expect("a capture").try_into_dynamic().unwrap().to_rgb8();
    if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = frame.save(format!("{dir}/ambient-{profile:?}.png"));
    }
    let centre = |i: u32| i * TILE + TILE / 2;
    Some((0..2).flat_map(|row| (0..TILES).map(move |column| (column, row))).map(|(x, y)| frame.get_pixel(centre(x), centre(y)).0).collect())
}

#[test]
fn hulls_add_the_ambient_colours_and_a_team_face_takes_the_scenes_alone() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 to run the GPU test");
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic] {
        let Some(got) = tiles(profile) else {
            eprintln!("SKIP: no hardware render adapter available");
            return;
        };
        let ordinary = SCENE + AMBIENT;
        // Armada I has no bump-map rules: its tile is an ordinary one there.
        let bumped = if profile == Profile::Sta1Classic { ordinary } else { Vec3::ZERO };
        let want = [
            ordinary + DIFFUSE * LIGHT, SCENE + TEAM * LIGHT, DIFFUSE, TEAM, bumped + DIFFUSE * LIGHT,
            ordinary, SCENE, DIFFUSE, TEAM, bumped,
        ];
        let names = ["ordinary", "team", "flat", "flat team", "bump-mapped"];
        for (i, (got, want)) in got.iter().zip(want).enumerate() {
            let want = (want.min(Vec3::ONE) * 255.0).to_array().map(|v| v.round() as u8);
            let side = if i < names.len() { "lit" } else { "unlit" };
            assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 2), "{profile:?} {} {side}: drawn {got:?}, expected {want:?}", names[i % names.len()]);
        }
    }
}
