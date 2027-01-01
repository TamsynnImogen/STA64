//! Headless GPU check that what faces the camera faces the camera that draws it ([`super::facing`]).
//!
//! Two cameras at a right angle look at three authored things: a sprite node that is a board (red, through the
//! sprite looks' material and `face_camera`), and a batch mesh of the stock shots' material holding a
//! screen-aligned square (green) and a ribbon (blue), laid out on the CPU for the map camera. Each view must see all
//! three face on; with the flat quad in the board's place the second view sees it edge on (the positive control,
//! which is also the proof that the board mesh leaves the map view's picture as it was, byte for byte); turning
//! the map camera must leave the second view's picture as it was.
//!
//! Needs `STA64_GPU_TESTS=1` and a hardware adapter; skips otherwise. `STA64_GPU_OUT` keeps the frames.
use super::material::{SpriteMaterialPlugin, SpriteSlots};
use super::*;
use crate::render::fx::stock_shots::{ShotParams, StockShotMaterial, StockShotsMaterialPlugin};
use crate::shared::camera::ActionCamera;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::RenderPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::render::storage::ShaderBuffer;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

const W: u32 = 256;
const H: u32 = 192;
/// Both cameras stand this far from the origin.
const DISTANCE: f32 = 100.0;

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
        dynamic.save(std::path::Path::new(&dir).join(format!("facing-{name}.png"))).unwrap();
    }
    dynamic.to_rgba8()
}

/// Width and height in pixels of the box around the pixels where channel `c` leads.
fn extent(image: &image::RgbaImage, c: usize) -> (u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in image.enumerate_pixels() {
        let others = (0..3).filter(|&k| k != c).map(|k| p.0[k]).max().unwrap_or(0);
        if p.0[c] > 100 && others < 60 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x0 == u32::MAX { (0, 0) } else { (x1 - x0, y1 - y0) }
}

/// Pixels per world unit at the origin, for a camera [`DISTANCE`] away (the default vertical field of view).
fn pixels_per_unit() -> f32 {
    H as f32 * 0.5 / (DISTANCE * (std::f32::consts::FRAC_PI_4 * 0.5).tan())
}

fn near(got: (u32, u32), want: (f32, f32)) -> bool {
    let k = pixels_per_unit();
    (got.0 as f32 - want.0 * k).abs() <= 3.0 && (got.1 as f32 - want.1 * k).abs() <= 3.0
}

/// The batch mesh: a square of half size 5 about the origin and a ribbon 4 wide from (0, -30, 0) to (0, -15, 0), both
/// laid out for an eye on +z, as the stock shots' batches are, with what says how they face the camera.
fn batch() -> Mesh {
    use crate::render::fx::stock_shots::{billboard_corners, ribbon_corners};
    let eye = Vec3::new(0.0, 0.0, DISTANCE);
    let (a, b) = (Vec3::new(0.0, -30.0, 0.0), Vec3::new(0.0, -15.0, 0.0));
    let mut pos: Vec<[f32; 3]> = billboard_corners(Vec3::ZERO, Vec3::X, Vec3::Y, 5.0).map(|c| c.to_array()).to_vec();
    pos.extend(ribbon_corners(eye, a, b, 4.0).map(|c| c.to_array()));
    let lay = vec![
        [0.0, 0.0, 0.0, facing::BATCH_BOARD],
        [0.0, 0.0, 0.0, facing::BATCH_BOARD],
        [0.0, 0.0, 0.0, facing::BATCH_BOARD],
        [0.0, 0.0, 0.0, facing::BATCH_BOARD],
        [a.x, a.y, a.z, facing::RIBBON],
        [b.x, b.y, b.z, facing::RIBBON],
        [b.x, b.y, b.z, facing::RIBBON],
        [a.x, a.y, a.z, facing::RIBBON],
    ];
    let off = vec![[-5.0, 5.0], [5.0, 5.0], [5.0, -5.0], [-5.0, -5.0], [2.0, 0.0], [2.0, 0.0], [-2.0, 0.0], [-2.0, 0.0]];
    let mut along = vec![[0.0, 0.0, 1.0]; 4];
    along.extend([(b - a).to_array(); 4]);
    let mut col = vec![[0.0, 1.0, 0.0, 1.0]; 4];
    col.extend([[0.0, 0.0, 1.0, 1.0]; 4]);
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, along)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, lay)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, off)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(vec![0, 2, 1, 0, 3, 2, 4, 6, 5, 4, 7, 6]))
}

#[test]
fn every_view_sees_what_faces_the_camera_face_on_on_gpu() {
    if !sta_testkit::gpu_tests() {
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
    app.insert_resource(ClearColor(Color::BLACK)).add_plugins((SpriteMaterialPlugin, StockShotsMaterialPlugin));
    let slots = SpriteSlots::new(&mut app.world_mut().resource_mut::<Assets<ShaderBuffer>>());
    app.insert_resource(slots).add_systems(Update, face_camera);

    let target = |app: &mut App| {
        let mut image = Image::new_target_texture(W, H, TextureFormat::Rgba8UnormSrgb, None);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    };
    let (map_target, second_target) = (target(&mut app), target(&mut app));
    let look = |from: Vec3| Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y);
    let map_camera = app
        .world_mut()
        .spawn((Camera3d::default(), RenderTarget::from(map_target.clone()), Msaa::Off, Tonemapping::None, look(Vec3::new(0.0, 0.0, DISTANCE))))
        .id();
    // The second view stands at a right angle to the map camera's. It is not the map's camera.
    app.world_mut().spawn((Camera3d::default(), ActionCamera, RenderTarget::from(second_target.clone()), Msaa::Off, Tonemapping::None, look(Vec3::new(DISTANCE, 0.0, 0.0))));

    // The sprite node: a red board 20 by 8 above the origin, under a turned and scaled parent.
    let (flat, board) = {
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        (meshes.add(unit_quad()), meshes.add(facing::board_quad()))
    };
    let red = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.0, 0.0),
        unlit: true,
        double_sided: true,
        cull_mode: None,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let parent = app.world_mut().spawn((Transform::from_xyz(0.0, 20.0, 0.0).with_rotation(Quat::from_rotation_y(0.7)).with_scale(Vec3::splat(2.0)), Visibility::default())).id();
    let node = app
        .world_mut()
        .spawn((
            Mesh3d(board.clone()),
            MeshMaterial3d(red.clone()),
            Transform::from_scale(Vec3::new(10.0, 4.0, 1.0)),
            Visibility::default(),
            SpriteFx { node_anim: None, sprite: "authored".into(), colour: [1.0, 0.0, 0.0], material: red },
            Billboard,
            ChildOf(parent),
        ))
        .id();
    assert!(app.world().get::<MeshMaterial3d<material::SpriteMaterial>>(node).is_some(), "the node draws through its look");

    // The batch: a green square and a blue ribbon.
    let white = Image::new(Extent3d { width: 2, height: 2, depth_or_array_layers: 1 }, TextureDimension::D2, vec![255u8; 16], TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    let texture = app.world_mut().resource_mut::<Assets<Image>>().add(white);
    let shots = app.world_mut().resource_mut::<Assets<StockShotMaterial>>().add(StockShotMaterial { params: ShotParams { rect: Vec4::new(0.0, 0.0, 1.0, 1.0), flags: Vec4::ZERO, tint: Vec4::ONE }, texture });
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(batch());
    app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(shots), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling));

    app.finish();
    app.cleanup();
    for _ in 0..12 {
        app.update();
    }
    let adapter = app
        .world()
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .cloned()
        .or_else(|| app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()));
    let Some(adapter) = adapter else {
        sta_testkit::skip("no render adapter available");
        return;
    };
    if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        sta_testkit::skip("only a software adapter is available");
        return;
    }

    let (red_size, green_size, blue_size) = ((20.0, 8.0), (10.0, 10.0), (4.0, 15.0));
    let face_on = |image: &image::RgbaImage, view: &str| {
        for (c, want, what) in [(0, red_size, "the sprite board"), (1, green_size, "the batch square"), (2, blue_size, "the ribbon")] {
            let got = extent(image, c);
            assert!(near(got, want), "{view}: {what} covers {got:?} pixels, face on it covers {:?}", (want.0 * pixels_per_unit(), want.1 * pixels_per_unit()));
        }
    };
    let map_view = shoot(&mut app, &map_target, "map");
    let second_view = shoot(&mut app, &second_target, "second");
    face_on(&map_view, "the map view");
    face_on(&second_view, "the second view");

    // The flat quad in the board's place: the map view's picture is the same to the byte (the board's vertex stage
    // kept the CPU's layout there), and the second view sees the quad as the CPU turned it, edge on.
    app.world_mut().entity_mut(node).insert(Mesh3d(flat));
    for _ in 0..3 {
        app.update();
    }
    let map_flat = shoot(&mut app, &map_target, "map-flat-quad");
    let second_flat = shoot(&mut app, &second_target, "second-flat-quad");
    assert!(map_flat.as_raw() == map_view.as_raw(), "the board mesh changed the map view's picture");
    let edge_on = extent(&second_flat, 0);
    assert!((edge_on.0 as f32) < red_size.0 * pixels_per_unit() * 0.75, "a quad turned to the map camera is not face on in the second view: {edge_on:?}");
    app.world_mut().entity_mut(node).insert(Mesh3d(board));

    // The map camera turns: the second view's picture stays, the map view still sees everything face on
    // (the batch was laid out for where the camera stood before: its vertex stage lays it out again).
    let away = Vec3::new(-0.6, 0.3, 0.74).normalize() * DISTANCE;
    app.world_mut().entity_mut(map_camera).insert(look(away));
    for _ in 0..3 {
        app.update();
    }
    let second_after = shoot(&mut app, &second_target, "second-after-turn");
    let differing = second_after.pixels().zip(second_view.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "turning the map camera changed {differing} pixels of the second view");
    let map_after = shoot(&mut app, &map_target, "map-after-turn");
    assert!(extent(&map_after, 0).0 > 0 && extent(&map_after, 1).0 > 0 && extent(&map_after, 2).0 > 0, "the turned map view lost something");
    let square = extent(&map_after, 1);
    assert!(near(square, green_size), "the turned map view: the batch square covers {square:?} pixels");
}

/// A cut-out quad writes the depth prepass with Bevy's own vertex stage, so under a prepass its main pass keeps the
/// CPU's layout even where the view would turn it (the map camera is a frame ahead of the CPU): the picture is the
/// default stage's, with no part lost to its own prepass. Without a prepass the view turns it face on.
#[test]
fn a_cut_out_board_under_a_depth_prepass_stays_as_the_prepass_drew_it_on_gpu() {
    if !sta_testkit::gpu_tests() {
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
    app.insert_resource(ClearColor(Color::BLACK));
    facing::register(&mut app);
    let mut target = || {
        let mut image = Image::new_target_texture(W, H, TextureFormat::Rgba8UnormSrgb, None);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    };
    let (with, without) = (target(), target());
    let look = Transform::from_xyz(0.0, 0.0, DISTANCE).looking_at(Vec3::ZERO, Vec3::Y);
    app.world_mut().spawn((Camera3d::default(), bevy::core_pipeline::prepass::DepthPrepass, RenderTarget::from(with.clone()), Msaa::Off, Tonemapping::None, look));
    app.world_mut().spawn((Camera3d::default(), RenderTarget::from(without.clone()), Msaa::Off, Tonemapping::None, look));
    // A red board 20 by 20, turned 50 degrees away from both views.
    let (flat, board) = {
        let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
        (meshes.add(unit_quad()), meshes.add(facing::board_quad()))
    };
    let red = app.world_mut().resource_mut::<Assets<facing::FacingMaterial>>().add(facing::FacingMaterial {
        base: StandardMaterial { base_color: Color::srgb(1.0, 0.0, 0.0), unlit: true, cull_mode: None, alpha_mode: AlphaMode::Mask(0.5), ..default() },
        extension: facing::ViewFacing {},
    });
    let turned = Transform::from_rotation(Quat::from_rotation_y(50f32.to_radians())).with_scale(Vec3::new(20.0, 20.0, 1.0));
    let node = app.world_mut().spawn((Mesh3d(board), MeshMaterial3d(red), turned, bevy::camera::visibility::NoFrustumCulling)).id();
    app.finish();
    app.cleanup();
    for _ in 0..12 {
        app.update();
    }
    let adapter = app.get_sub_app(bevy::render::RenderApp).and_then(|r| r.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned()).or_else(|| app.world().get_resource::<bevy::render::renderer::RenderAdapterInfo>().cloned());
    if adapter.is_none_or(|a| crate::shared::adapter::is_software_adapter(a.device_type, &a.name)) {
        sta_testkit::skip("no hardware adapter");
        return;
    }
    let held = shoot(&mut app, &with, "prepass");
    let free = shoot(&mut app, &without, "no-prepass");
    app.world_mut().entity_mut(node).insert(Mesh3d(flat));
    for _ in 0..3 {
        app.update();
    }
    let cpu = shoot(&mut app, &with, "prepass-flat-quad");
    let differing = held.pixels().zip(cpu.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(differing, 0, "under a prepass the board differs from the quad as the CPU laid it in {differing} pixels");
    assert!(near(extent(&free, 0), (20.0, 20.0)), "without a prepass the view turns the board face on: {:?}", extent(&free, 0));
    assert!(extent(&held, 0).0 < extent(&free, 0).0 * 3 / 4, "{:?} {:?}", extent(&held, 0), extent(&free, 0));
}
