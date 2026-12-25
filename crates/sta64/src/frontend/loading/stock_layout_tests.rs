//! The stock loading screen laid out by Bevy's own UI layout, without a renderer: where its
//! picture, bar and tip land in physical pixels, for the window's shapes, sizes and scale factors.

use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
use bevy::ui::UiGlobalTransform;

use super::loading_stock::tests::{WINDOWS, grid, mount, strips};
use super::loading_stock::{BarCfg, LoadScreenCfg, TipCfg, TipLayout};
use super::*;

#[allow(clippy::duplicate_mod)] // Its two users end in two crates.
#[path = "../../../../sta64_ui/src/ui/layout_app.rs"]
mod layout_app;

/// What the camera systems do in the game: a camera's target is the window.
fn size_cameras(window: Single<&Window, With<PrimaryWindow>>, mut cameras: Query<&mut Camera>) {
    for mut camera in &mut cameras {
        let target_info = Some(RenderTargetInfo { physical_size: window.physical_size(), scale_factor: window.scale_factor() });
        camera.computed = ComputedCameraValues { target_info, ..default() };
    }
}

fn resize(app: &mut App, [w, h]: [f32; 2], scale: f32) {
    let mut window = app.world_mut().query_filtered::<&mut Window, With<PrimaryWindow>>().single_mut(app.world_mut()).unwrap();
    window.resolution.set_scale_factor_override(Some(scale));
    window.resolution.set_physical_resolution(w as u32, h as u32);
}

fn write_png(path: &std::path::Path, width: u32, height: u32) {
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), width, height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&vec![90; (width * height * 3) as usize]).unwrap();
}

fn cfg() -> LoadScreenCfg {
    LoadScreenCfg {
        bar: BarCfg { rect: [0.2, 0.9, 0.6, 0.04], ..default() },
        tip_layout: TipLayout { text_pos: [0.25, 0.1], text_width: 0.5, sprite_pos: [0.1, 0.05], sprite_size: 0.08 },
        tips: vec![Some(TipCfg { text_key: Some("Invented advice".into()), sprite: None })],
    }
}

/// The game's loading screen half way through a load, on a mount with an authored texture per
/// quad, none of the shape of its quad.
fn rig(quads: Vec<LogoQuad>, size: [f32; 2], scale: f32) -> (App, std::path::PathBuf) {
    rig_with(quads, size, scale, &[], false)
}

/// [`rig`] with more files in the mount, and the texture of the test model if asked for.
fn rig_with(quads: Vec<LogoQuad>, size: [f32; 2], scale: f32, files: &[(String, Vec<u8>)], sky_texture: bool) -> (App, std::path::PathBuf) {
    let (root, mut vfs) = mount(&[("info.ini", "[Mod]\nProfile=fo3\n")], &[]);
    std::fs::create_dir_all(root.join("tiles/textures")).unwrap();
    for (i, q) in quads.iter().enumerate() {
        write_png(&root.join(format!("tiles/textures/{}.png", q.texture)), 8 + 24 * (i as u32 % 2), 16);
    }
    for (name, bytes) in files {
        let path = root.join("tiles").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    if sky_texture {
        write_png(&root.join("tiles/textures/skin.png"), 8, 8);
    }
    vfs.push_dir("tiles".into(), root.join("tiles")).unwrap();
    let mut app = layout_app::ui_layout_app();
    crate::app::configure_sets(&mut app);
    app.init_resource::<Assets<Image>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .insert_resource(Mounted(vfs))
        .insert_resource(crate::shared::ui_profile::UiProfile::FleetOps)
        .add_plugins(LoadingPlugin)
        .add_systems(PostUpdate, size_cameras.before(UiSystems::Prepare));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    resize(&mut app, size, scale);
    app.update();
    app.world_mut().resource_mut::<StockLoadScreen>().plan = Some(StockPlan { cfg: cfg(), tip: Some(0), quads, hold_secs: None });
    app.world_mut().write_message(LoadReport::finished(LoadStage::Mount));
    app.update();
    (app, root)
}

/// `[left, top, right, bottom]` of a laid out node, physical pixels.
fn edges(node: &ComputedNode, at: &UiGlobalTransform) -> [f32; 4] {
    let (min, max) = (at.translation - node.size() * 0.5, at.translation + node.size() * 0.5);
    [min.x, min.y, max.x, max.y]
}

fn check_tiles(app: &mut App, quads: &[LogoQuad], window: [f32; 2], scale: f32) {
    let mut found = 0;
    let mut query = app.world_mut().query::<(&StockPictureTile, &ComputedNode, &UiGlobalTransform, &ImageNode)>();
    for (tile, node, at, image) in query.iter(app.world()) {
        assert!(quads.contains(&tile.0));
        assert!(matches!(image.image_mode, NodeImageMode::Stretch), "the texture fills its tile");
        let [l, t, w, h] = tile.0.pixels(window);
        assert_eq!(edges(node, at), [l, t, l + w, t + h], "{} at {window:?}, scale {scale}", tile.0.texture);
        found += 1;
    }
    assert_eq!(found, quads.len(), "{window:?}");
}

/// From the first frame on, and through every resize while the load runs: the tiles are where the
/// geometry puts them, to the pixel, whatever the scale factor. Neighbours therefore meet
/// (`loading_stock`'s `tiles_meet_without_gap_or_overlap`).
#[test]
fn the_picture_is_laid_out_on_its_pixels_and_follows_a_resize() {
    for quads in [grid(3, 2, 250.0), strips()] {
        let (mut app, root) = rig(quads.clone(), [1280.0, 720.0], 1.0);
        check_tiles(&mut app, &quads, [1280.0, 720.0], 1.0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for window in WINDOWS {
                resize(&mut app, window, scale);
                app.update();
                check_tiles(&mut app, &quads, window, scale);
            }
        }
        std::fs::remove_dir_all(root).ok();
    }
}

/// The sky model the mount has stands behind the picture, on the screen's own layer, seen straight
/// ahead; nothing opaque lies between it and the tiles. It goes with the screen. Without the model
/// the sides stay black.
#[test]
fn the_mounts_sky_model_shows_beside_the_picture() {
    let sod = crate::render::model_scene::sod_with_texture_materials(&["default", "default"]);
    let files = [(format!("sod/{}.sod", loading_stock::SKY_MODEL), sod)];
    let (mut app, root) = rig_with(grid(3, 2, 250.0), [2560.0, 1080.0], 1.0, &files, true);
    app.update();
    app.update();
    let world = app.world_mut();
    let sky = world.query_filtered::<Entity, With<LoadingSky>>().single(world).expect("one sky");
    let parts: Vec<Entity> = world.query::<&Children>().query(world).iter_descendants(sky).collect();
    assert!(parts.iter().filter(|e| world.get::<Mesh3d>(**e).is_some()).count() >= 2, "the model's meshes are there");
    for part in parts {
        assert_eq!(world.get::<RenderLayers>(part), Some(&RenderLayers::layer(LOADING_LAYER)));
    }
    let (camera, view) = world.query_filtered::<(&Transform, &Projection), With<LoadingCamera>>().single(world).unwrap();
    assert_eq!(*camera, Transform::IDENTITY, "it does not turn");
    assert!(matches!(view, Projection::Perspective(p) if p.fov == loading_stock::PICTURE_FOV));
    let covers = world.query::<(&ComputedNode, &BackgroundColor)>().iter(world).any(|(node, colour)| node.size() == Vec2::new(2560.0, 1080.0) && colour.0.alpha() > 0.0);
    assert!(!covers, "no backdrop hides the sky");
    world.resource_mut::<LoadProgress>().dismiss();
    app.update();
    app.update();
    let world = app.world_mut();
    assert_eq!(world.query_filtered::<(), With<LoadingSky>>().iter(world).count(), 0);
    std::fs::remove_dir_all(root).ok();

    let (mut app, root) = rig(grid(3, 2, 250.0), [2560.0, 1080.0], 1.0);
    let world = app.world_mut();
    assert_eq!(world.query_filtered::<(), With<LoadingSky>>().iter(world).count(), 0);
    let camera = world.query_filtered::<&Camera, With<LoadingCamera>>().single(world).unwrap();
    assert!(matches!(camera.clear_color, ClearColorConfig::Custom(c) if c == Color::BLACK));
    std::fs::remove_dir_all(root).ok();
}

/// A mount may have the model (or the game's folder does) and not its texture: no white sides then.
#[test]
fn a_sky_without_its_texture_is_not_drawn() {
    let sod = crate::render::model_scene::sod_with_texture_materials(&["default"]);
    let files = [(format!("sod/{}.sod", loading_stock::SKY_MODEL), sod)];
    for (texture, skies) in [(true, 1), (false, 0)] {
        let (mut app, root) = rig_with(grid(3, 2, 250.0), [2560.0, 1080.0], 1.0, &files, texture);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query_filtered::<(), With<LoadingSky>>().iter(world).count(), skies, "texture: {texture}");
        assert_eq!(world.query::<&Mesh3d>().iter(world).count(), skies, "texture: {texture}");
        std::fs::remove_dir_all(root).ok();
    }
}

/// The bar and the tip's column are fractions of the window, not of the picture, and the tip wraps
/// to its column.
#[test]
fn bar_and_tip_follow_the_window() {
    let (mut app, root) = rig(grid(3, 2, 250.0), [1280.0, 720.0], 1.0);
    let close = |got: f32, want: f32, what: &str| assert!((got - want).abs() <= 1.0, "{what}: {got}, not {want}");
    for [w, h] in WINDOWS {
        resize(&mut app, [w, h], 1.0);
        app.update();
        app.update(); // the bar takes the size of the frame before
        let fraction = app.world().resource::<LoadProgress>().fraction();
        let (node, at) = app.world_mut().query_filtered::<(&ComputedNode, &UiGlobalTransform), With<StockBarFill>>().single(app.world()).unwrap();
        let [l, t, r, b] = edges(node, at);
        close(l, 0.2 * w, "bar left");
        close(t, 0.9 * h, "bar top");
        close(r, (0.2 + 0.6 * fraction) * w, "bar right");
        close(b, 0.94 * h, "bar bottom");
        let (style, column) = app.world_mut().query_filtered::<(&SpriteTextStyle, &ChildOf), With<SpriteText>>().single(app.world()).unwrap();
        assert!(style.wrap_parent);
        let column = column.parent();
        let (node, at) = app.world_mut().query::<(&ComputedNode, &UiGlobalTransform)>().get(app.world(), column).unwrap();
        let [l, t, r, _] = edges(node, at);
        close(l, 0.25 * w, "tip left");
        close(t, 0.1 * h, "tip top");
        close(r, 0.75 * w, "tip right");
    }
    std::fs::remove_dir_all(root).ok();
}
