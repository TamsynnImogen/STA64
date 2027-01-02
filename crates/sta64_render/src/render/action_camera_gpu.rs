//! Optional real-GPU regression for the action camera (UI-53): the picture shows the subject and
//! none of the overlay layer (rings, bars, grid), while the map camera shows both.
use super::*;
use bevy::camera::RenderTarget;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use std::sync::{Arc, Mutex};

fn count(image: &image::RgbaImage, f: impl Fn(&[u8; 4]) -> bool) -> usize {
    image.pixels().filter(|p| f(&p.0)).count()
}

fn is_magenta(p: &[u8; 4]) -> bool {
    p[0] > 100 && p[2] > 100 && u16::from(p[1]) * 2 < u16::from(p[0])
}

fn shoot(app: &mut App, target: &Handle<Image>) -> image::RgbaImage {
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
        dynamic.save(std::path::Path::new(&dir).join(format!("action-{}.png", target.id().to_string().chars().take(8).collect::<String>()))).unwrap();
    }
    dynamic.to_rgba8()
}

#[test]
fn the_action_picture_shows_the_subject_and_leaves_the_overlay_layer_out_on_gpu() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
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
    app.insert_resource(ClearColor(Color::BLACK)).insert_resource(SimEntities::default()).add_plugins((bevy::app::HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate), ActionCameraPlugin));
    // The client's post writer, in the Stock look: no tonemapper on the main view, and so none on the picture.
    app.insert_resource(crate::render::profile::RenderProfile::Stock)
        .insert_resource({
            let mut e = crate::render::profile::ProfileEffects::default();
            e.register_stock(crate::render::profile::Effect::Post);
            e
        })
        .add_plugins(crate::render::post::PostFxPlugin { initial: crate::render::post::PostFx::default() });

    let mut main_image = Image::new_target_texture(256, 192, TextureFormat::Rgba8UnormSrgb, None);
    main_image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let main_target = app.world_mut().resource_mut::<Assets<Image>>().add(main_image);
    // The map camera: far above, looking down; it draws the overlay layer too.
    app.world_mut().spawn((
        Camera3d::default(),
        RenderLayers::from_layers(&[0, OVERLAY_LAYER]),
        RenderTarget::from(main_target.clone()),
        Msaa::Off,
        Transform::from_xyz(0.0, 400.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z),
    ));
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 20.0, 20.0));
    let flat = |c: Color| StandardMaterial { base_color: c, unlit: true, ..default() };
    let magenta = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(flat(Color::srgb(1.0, 0.0, 1.0)));
    let green = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(flat(Color::srgb(0.0, 1.0, 0.0)));
    // The subject, and an overlay piece on the ground next to it, as a selection ring is.
    let unit = app.world_mut().spawn((Mesh3d(mesh.clone()), MeshMaterial3d(magenta), Transform::from_xyz(0.0, 0.0, 0.0), SelectRadius(14.0))).id();
    app.world_mut().spawn((
        Overlay { unit: EntityId(1), kind: crate::render::overlays::OverlayKind::Ring },
        Mesh3d(mesh),
        MeshMaterial3d(green),
        Transform::from_xyz(0.0, 0.0, 0.0).with_scale(Vec3::new(3.0, 0.2, 3.0)),
    ));
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(1), unit);
    app.world_mut().resource_mut::<ActionCandidates>().idle = vec![EntityId(1)];
    // The map camera must satisfy `MainCamera`; the node that asks for the picture has a size.
    app.world_mut().spawn((ActionPicture, InheritedVisibility::VISIBLE, ComputedNode { size: Vec2::new(226.0, 160.0), ..default() }));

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
        eprintln!("SKIP: no render adapter available");
        return;
    };
    if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return;
    }
    let view = app.world().resource::<ActionView>().image.clone();
    let is_green = |p: &[u8; 4]| p[1] > 100 && p[1] > p[0].saturating_mul(2) && p[1] > p[2].saturating_mul(2);
    let main = shoot(&mut app, &main_target);
    assert!(count(&main, is_magenta) > 50, "the map camera sees the subject");
    assert!(count(&main, is_green) > 0, "the map camera draws the overlay layer");
    let action = shoot(&mut app, &view);
    assert_eq!((action.width(), action.height()), (226, 160), "the picture follows the node");
    let seen = count(&action, is_magenta);
    assert!(seen > 400, "the subject is framed in the picture ({seen} px)");
    assert_eq!(count(&action, is_green), 0, "overlay pieces are not in the picture");
    // The same flat colour reads the same in both: the picture is not tonemapped in Stock.
    let brightest = |img: &image::RgbaImage| img.pixels().filter(|p| is_magenta(&p.0)).map(|p| p.0).max_by_key(|p| u16::from(p[0]) + u16::from(p[2])).unwrap();
    let (m, a) = (brightest(&main), brightest(&action));
    assert!((0..3).all(|i| m[i].abs_diff(a[i]) <= 2), "flat subject: main {m:?}, picture {a:?}");
}

fn set_visible(app: &mut App, picture: Entity, visible: bool) {
    app.world_mut().entity_mut(picture).insert(if visible { InheritedVisibility::VISIBLE } else { InheritedVisibility::HIDDEN });
}

fn set_node_size(app: &mut App, picture: Entity, size: Vec2) {
    app.world_mut().entity_mut(picture).insert(ComputedNode { size, ..default() });
}

/// A resized picture (the node changed size) and a hidden then shown one (a cineractive) both
/// render the subject. Resizing the target must not ask the GPU to copy the old texture.
#[test]
fn the_action_picture_survives_a_resize_and_a_hide_and_show_on_gpu() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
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
    app.insert_resource(ClearColor(Color::BLACK)).insert_resource(SimEntities::default()).add_plugins((bevy::app::HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate), ActionCameraPlugin));
    app.world_mut().spawn((Camera3d::default(), Camera { is_active: false, ..default() }, Transform::from_xyz(0.0, 400.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z)));
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 20.0, 20.0));
    let magenta = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(1.0, 0.0, 1.0), unlit: true, ..default() });
    let unit = app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(magenta), Transform::default(), SelectRadius(14.0))).id();
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(1), unit);
    app.world_mut().resource_mut::<ActionCandidates>().idle = vec![EntityId(1)];
    let picture = app.world_mut().spawn((ActionPicture, InheritedVisibility::VISIBLE, ComputedNode { size: Vec2::new(226.0, 160.0), ..default() })).id();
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
        eprintln!("SKIP: no render adapter available");
        return;
    };
    if crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name) {
        eprintln!("SKIP: only a software adapter is available ({})", adapter.name);
        return;
    }
    eprintln!("adapter: {}", adapter.name);
    let view = app.world().resource::<ActionView>().image.clone();
    let assert_picture = |app: &mut App, size: (u32, u32), stage: &str| {
        let image = app.world().resource::<Assets<Image>>().get(&view).expect("action target exists");
        assert_eq!((image.width(), image.height()), size, "{stage}: target follows the node");
        assert!(!image.copy_on_resize, "{stage}: resizing must not copy the old target");
        let shot = shoot(app, &view);
        assert_eq!((shot.width(), shot.height()), size, "{stage}: rendered target size");
        let seen = count(&shot, is_magenta);
        assert!(seen > 400, "{stage}: the subject is framed in the picture ({seen} px)");
    };
    assert_picture(&mut app, (226, 160), "initial");
    // The node changes size.
    set_node_size(&mut app, picture, Vec2::new(300.0, 120.0));
    for _ in 0..8 {
        app.update();
    }
    assert_picture(&mut app, (300, 120), "resized");
    // A cineractive hides the HUD; the picture comes back, and at another size.
    let cameras = |app: &mut App| -> Vec<(Entity, bool)> {
        let mut q = app.world_mut().query_filtered::<(Entity, &Camera), Or<(With<ActionCamera>, With<ActionSky>)>>();
        let mut v: Vec<_> = q.iter(app.world()).map(|(e, c)| (e, c.is_active)).collect();
        v.sort();
        v
    };
    let shown = cameras(&mut app);
    assert_eq!(shown.len(), 3, "a scene, a ground and a sky camera");
    assert!(shown.iter().all(|c| c.1), "on while the picture is shown");
    set_visible(&mut app, picture, false);
    for _ in 0..4 {
        app.update();
    }
    let hidden = cameras(&mut app);
    assert_eq!(hidden.iter().map(|c| c.0).collect::<Vec<_>>(), shown.iter().map(|c| c.0).collect::<Vec<_>>(), "the cameras are kept while the picture is hidden");
    assert!(hidden.iter().all(|c| !c.1), "and switched off");
    set_visible(&mut app, picture, true);
    set_node_size(&mut app, picture, Vec2::new(200.0, 140.0));
    for _ in 0..8 {
        app.update();
    }
    assert_picture(&mut app, (200, 140), "shown again");
    assert_eq!(cameras(&mut app), shown, "the same cameras, on again");
}

/// In every game on Armada II's engine the window shows a craft the player sees, here another side's, which the Armada
/// I window's rules never show.
#[test]
fn the_shot_directors_picture_shows_a_craft_in_sight_in_every_armada_two_game_on_gpu() {
    use sta_content::{ContentDb, Profile};
    use sta_sim::{MoveStats, PlayerId, Sim, Vec3 as SimVec3, command::LocalRouter};
    if !sta_testkit::gpu_tests() {
        return;
    }
    let _serial = sta_testkit::gpu_serial();
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>(),
        );
        let mut sim = Sim::new(1);
        let place = [600.0, 0.0, -400.0];
        let id = sim.spawn(1, SimVec3::from_f32(place), (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(SimEntities::default())
            .insert_resource(AnimClock::default())
            .insert_resource(ContentRes(Arc::new(ContentDb::builder().profile(profile).build().unwrap())))
            .insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0)))
            .add_plugins((bevy::app::HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate), ActionCameraPlugin));
        app.world_mut().spawn((Camera3d::default(), Camera { is_active: false, ..default() }, Transform::from_xyz(0.0, 400.0, 0.0).looking_to(Vec3::NEG_Y, Vec3::NEG_Z)));
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 20.0, 20.0));
        let magenta = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(1.0, 0.0, 1.0), unlit: true, ..default() });
        let unit = app.world_mut().spawn((Mesh3d(mesh), MeshMaterial3d(magenta), Transform::from_translation(crate::render::units::to_bevy(place)), SelectRadius(14.0))).id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(id, unit);
        app.world_mut().spawn((ActionPicture, InheritedVisibility::VISIBLE, ComputedNode { size: Vec2::new(226.0, 160.0), ..default() }));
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
        let Some(adapter) = adapter.filter(|a| !crate::shared::adapter::is_software_adapter(a.device_type, &a.name)) else {
            eprintln!("SKIP: no hardware render adapter available");
            return;
        };
        assert_eq!(app.world().resource::<ActionSubject>().0, Some(id), "{profile:?}: the craft in sight is the subject");
        let view = app.world().resource::<ActionView>().image.clone();
        let shot = shoot(&mut app, &view);
        if let Ok(dir) = std::env::var("STA64_GPU_OUT") {
            shot.save(std::path::Path::new(&dir).join(format!("director-{profile:?}.png"))).unwrap();
        }
        // The middle of the picture is the subject.
        assert!(is_magenta(&shot.get_pixel(113, 80).0), "{profile:?}: the subject is in the middle ({})", adapter.name);
        eprintln!("{profile:?}: {} px of the subject", count(&shot, is_magenta));
    }
}

/// What stands behind the scene in the world (the star shell, a background object) is drawn in the picture from
/// the action camera's own eye: the map camera moving changes nothing there, the action camera moving shows
/// parallax. The sky, which follows the map camera, stays behind them.
#[test]
fn the_pictures_backdrop_follows_the_action_camera_alone_on_gpu() {
    use crate::render::space;
    use crate::shared::camera::BACKGROUND_LAYER;
    use crate::shared::match_markers::BackgroundObject;
    use bevy::ecs::system::RunSystemOnce;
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
    app.insert_resource(ClearColor(Color::BLACK)).insert_resource(SimEntities::default()).add_plugins((bevy::app::HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate), ActionCameraPlugin));

    let mut main_image = Image::new_target_texture(64, 64, TextureFormat::Rgba8UnormSrgb, None);
    main_image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let main_target = app.world_mut().resource_mut::<Assets<Image>>().add(main_image);
    let projection = Projection::Perspective(PerspectiveProjection { far: crate::shared::camera::SCENE_FAR, ..default() });
    let place = |eye: Vec3| Transform::from_translation(eye).looking_at(Vec3::ZERO, Vec3::Y);
    // The map's pair: the scene camera and its background camera, a child.
    let main = app
        .world_mut()
        .spawn((Camera3d::default(), Camera { order: 1, clear_color: ClearColorConfig::None, ..default() }, RenderTarget::from(main_target.clone()), Msaa::Off, projection.clone(), place(Vec3::new(0.0, 400.0, 300.0))))
        .with_child((
            crate::shared::camera::BackgroundCamera,
            Camera3d::default(),
            Camera { order: 0, ..default() },
            RenderTarget::from(main_target.clone()),
            Msaa::Off,
            projection,
            RenderLayers::from_layers(&[BACKGROUND_LAYER, BACKDROP_LAYER]),
        ))
        .id();

    let flat = |app: &mut App, c: Color| app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: c, unlit: true, cull_mode: None, ..default() });
    let (magenta, green, blue) = (flat(&mut app, Color::srgb(1.0, 0.0, 1.0)), flat(&mut app, Color::srgb(0.0, 1.0, 0.0)), flat(&mut app, Color::srgb(0.0, 0.0, 0.4)));
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 20.0, 20.0));
    // The sky: a box about the map camera, as `sky_follows_camera` keeps it.
    let sky = app.world_mut().spawn((Mesh3d(mesh.clone()), MeshMaterial3d(blue), RenderLayers::layer(BACKGROUND_LAYER), Transform::from_xyz(0.0, 400.0, 300.0).with_scale(Vec3::splat(5000.0)))).id();
    let unit = app.world_mut().spawn((Mesh3d(mesh.clone()), MeshMaterial3d(magenta), Transform::default(), SelectRadius(14.0))).id();
    app.world_mut().resource_mut::<SimEntities>().0.insert(EntityId(1), unit);
    app.world_mut().resource_mut::<ActionCandidates>().idle = vec![EntityId(1)];
    // A background object beyond the subject, off to one side.
    let pose = frame(Vec3::ZERO, 14.0);
    let beyond = pose.forward().as_vec3() * 400.0 + pose.right().as_vec3() * 110.0;
    app.world_mut()
        .spawn((BackgroundObject, Transform::from_translation(beyond), Visibility::default()))
        .with_child((Mesh3d(mesh), MeshMaterial3d(green), Transform::from_scale(Vec3::splat(2.0))));
    // The star shell about the map centre, on a root that starts on the sky's layer as the map's does; the
    // star picture is nowhere, so the stars are plain white squares.
    app.world_mut()
        .run_system_once(|mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>| {
            let table = sta_assets::a2fmt::spr::SpriteTable::load("sprites.spr", |_| Some(b"sprite_table\n@tmaterial=additive\n@reference=128\nbstar.0 fxstar 0 0 16 16\n".to_vec()));
            let root = commands.spawn((bevy::app::Propagate(RenderLayers::layer(BACKGROUND_LAYER)), Transform::default(), Visibility::default())).id();
            let mut cache = crate::render::textures::TextureCache::default();
            let vfs = sta_vfs::Vfs::default();
            let mut loader = crate::render::textures::Loader { vfs: &vfs, cache: &mut cache, images: &mut images, formats: bevy::image::CompressedImageFormats::NONE };
            let sizing = space::StarSizing { size: 40.0, size_variation: 0.0, distance: 3000.0, distance_variation: 500.0 };
            space::starfield_shell(&mut commands, &mut meshes, &mut materials, &mut loader, sta_content::Profile::Sta2Classic, &table, &[("bstar.0".to_owned(), 600, 1.0)], &[sizing; 3], 1, root);
        })
        .unwrap();
    app.world_mut().spawn((ActionPicture, InheritedVisibility::VISIBLE, ComputedNode { size: Vec2::new(226.0, 160.0), ..default() }));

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
    let Some(_) = adapter.filter(|a| !crate::shared::adapter::is_software_adapter(a.device_type, &a.name)) else {
        eprintln!("SKIP: no hardware render adapter available");
        return;
    };
    let view = app.world().resource::<ActionView>().image.clone();
    let is_star = |p: &[u8; 4]| p[0] > 150 && p[1] > 150;
    let is_object = |p: &[u8; 4]| p[1] > 150 && p[0] < 80;
    let stars = |img: &image::RgbaImage| img.pixels().map(|p| is_star(&p.0)).collect::<Vec<_>>();
    let first = shoot(&mut app, &view);
    assert!(count(&first, is_star) > 30, "stars in the picture ({} px)", count(&first, is_star));
    assert!(count(&first, is_object) > 100, "the background object ({} px)", count(&first, is_object));
    assert!(count(&first, |p| p[2] > 80 && p[0] < 40 && p[1] < 40) > 1000, "the sky behind them");

    // The map camera goes elsewhere, and the sky with it.
    let eye = Vec3::new(900.0, 700.0, -600.0);
    app.world_mut().entity_mut(main).insert(place(eye));
    app.world_mut().get_mut::<Transform>(sky).unwrap().translation = eye;
    for _ in 0..8 {
        app.update();
    }
    let moved_map = shoot(&mut app, &view);
    let changed = first.pixels().zip(moved_map.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(changed, 0, "the map camera's place does not show in the picture");

    // The subject goes elsewhere, and the action camera with it: the subject stays in the middle, the stars move.
    app.world_mut().get_mut::<Transform>(unit).unwrap().translation = Vec3::new(500.0, 0.0, -300.0);
    for _ in 0..8 {
        app.update();
    }
    let moved_action = shoot(&mut app, &view);
    assert!(count(&moved_action, is_star) > 30, "stars from the new place");
    let moved = stars(&first).iter().zip(stars(&moved_action)).filter(|(a, b)| **a != *b).count();
    assert!(moved > count(&first, is_star) / 2, "the stars show parallax ({moved} px differ)");
}
