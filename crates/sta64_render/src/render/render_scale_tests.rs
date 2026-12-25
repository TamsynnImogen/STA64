//! The render scale's plan and its cameras, without a GPU (#1141).

use super::*;
use bevy::ecs::system::RunSystemOnce;
use bevy::render::texture::ManualTextureViews;
use bevy::window::{WindowCreated, WindowResized, WindowResolution, WindowScaleFactorChanged};

#[test]
fn automatic_draws_a_high_density_display_at_its_logical_size_and_others_at_their_own() {
    assert_eq!(plan(UVec2::new(2560, 1600), 2.0, RenderScale::Automatic), Some((UVec2::new(1280, 800), 1.0)));
    assert_eq!(plan(UVec2::new(1920, 1080), 1.0, RenderScale::Automatic), None);
    // A fractional scale factor: the logical size, rounded.
    let (size, sf) = plan(UVec2::new(2400, 1500), 1.25, RenderScale::Automatic).unwrap();
    assert_eq!(size, UVec2::new(1920, 1200));
    assert!((sf - 1.0).abs() < 1e-6);
}

#[test]
fn a_chosen_percentage_scales_each_axis_and_keeps_the_logical_size() {
    assert_eq!(plan(UVec2::new(2560, 1600), 2.0, RenderScale::Percent(100)), None, "native: the window itself");
    let (size, sf) = plan(UVec2::new(1920, 1080), 1.0, RenderScale::Percent(50)).unwrap();
    assert_eq!((size, sf), (UVec2::new(960, 540), 0.5));
    let (size, sf) = plan(UVec2::new(2560, 1600), 2.0, RenderScale::Percent(75)).unwrap();
    assert_eq!(size, UVec2::new(1920, 1200));
    // The picture's logical size is the window's (1280 x 800 points).
    assert!((size.as_vec2() / sf - Vec2::new(1280.0, 800.0)).abs().max_element() < 0.01);
    assert_eq!(plan(UVec2::ZERO, 2.0, RenderScale::Percent(50)), None, "a minimised window has no picture");
}

#[test]
fn the_choices_read_back_from_their_keys() {
    for s in RenderScale::ALL {
        assert_eq!(RenderScale::from_key(&s.key()), Some(s));
    }
    assert_eq!(RenderScale::from_key("AUTO"), Some(RenderScale::Automatic));
    assert_eq!(RenderScale::from_key("33"), None);
}

/// A window app with the camera system (target sizes, projections) and the render scale.
fn app(physical: (u32, u32), scale_factor: f32, scale: RenderScale) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<Image>()
        .init_resource::<ManualTextureViews>()
        .add_message::<WindowResized>()
        .add_message::<WindowCreated>()
        .add_message::<WindowScaleFactorChanged>()
        .insert_resource(scale)
        .add_plugins(RenderScalePlugin)
        .add_systems(PostUpdate, bevy::render::camera::camera_system.in_set(CameraUpdateSystems));
    app.world_mut().spawn((
        Window { resolution: WindowResolution::new(physical.0, physical.1).with_scale_factor_override(scale_factor), ..default() },
        PrimaryWindow,
    ));
    app
}

fn eye() -> Transform {
    Transform::from_xyz(0.0, 3000.0, 6000.0).looking_at(Vec3::ZERO, Vec3::Y)
}

/// The map's scene and background cameras, as `map::setup` makes them, and a reference camera that draws
/// straight to the window.
fn cameras(app: &mut App) -> (Entity, Entity, Entity) {
    let scene = app.world_mut().spawn((Camera3d::default(), Camera { order: 1, ..default() }, SceneScaled::default(), eye())).id();
    let background = app.world_mut().spawn((Camera3d::default(), Camera { order: 0, ..default() }, SceneScaled::default(), eye())).id();
    let reference = app.world_mut().spawn((Camera3d::default(), Camera { order: -5, is_active: false, ..default() }, eye())).id();
    (scene, background, reference)
}

fn target(app: &App, e: Entity) -> RenderTarget {
    app.world().get::<RenderTarget>(e).unwrap().clone()
}

fn picture_size(app: &App) -> Option<UVec2> {
    let h = app.world().resource::<ScenePicture>().image.clone()?;
    app.world().resource::<Assets<Image>>().get(&h).map(Image::size)
}

fn composites(app: &mut App) -> Vec<(RenderTarget, isize)> {
    let mut q = app.world_mut().query_filtered::<(&RenderTarget, &Camera), With<CompositeCamera>>();
    q.iter(app.world()).map(|(t, c)| (t.clone(), c.order)).collect()
}

#[test]
fn on_a_high_density_window_both_cameras_share_one_picture_at_the_logical_size() {
    let mut app = app((2560, 1600), 2.0, RenderScale::Automatic);
    let (scene, background, _) = cameras(&mut app);
    app.update();
    let RenderTarget::Image(t) = target(&app, scene) else { panic!("the scene camera draws into the picture: {:?}", target(&app, scene)) };
    assert!(same_target(&target(&app, background), &RenderTarget::Image(t.clone())), "one shared picture");
    assert_eq!(t.scale_factor, 1.0);
    assert_eq!(picture_size(&app), Some(UVec2::new(1280, 800)));
    let c = composites(&mut app);
    assert!(c.len() == 1 && same_target(&c[0].0, &RenderTarget::Window(WindowRef::Primary)) && c[0].1 == COMPOSITE_ORDER, "one composite camera on the window");
    let mut sprites = app.world_mut().query_filtered::<&Sprite, With<CompositePicture>>();
    let sprite = sprites.single(app.world()).unwrap();
    assert_eq!(sprite.custom_size, Some(Vec2::new(1280.0, 800.0)), "the picture covers the window's logical size");
    assert_eq!(sprite.image, t.handle);
    let mut composite = app.world_mut().query_filtered::<Entity, With<CompositeCamera>>();
    let composite = composite.single(app.world()).unwrap();
    let found = app.world_mut().run_system_once(move |composite: Query<Entity, With<CompositeCamera>>| ui_camera(&composite, scene)).unwrap();
    assert_eq!(found, composite, "the UI over the view goes to the composite camera");
}

#[test]
fn at_native_scale_the_cameras_draw_to_the_window_and_no_composite_is_made() {
    let mut app = app((2560, 1600), 2.0, RenderScale::Percent(100));
    let (scene, background, _) = cameras(&mut app);
    app.update();
    assert!(same_target(&target(&app, scene), &RenderTarget::Window(WindowRef::Primary)));
    assert!(same_target(&target(&app, background), &RenderTarget::Window(WindowRef::Primary)));
    assert!(composites(&mut app).is_empty());
    assert!(app.world().resource::<ScenePicture>().image.is_none());
    let found = app.world_mut().run_system_once(move |composite: Query<Entity, With<CompositeCamera>>| ui_camera(&composite, scene)).unwrap();
    assert_eq!(found, scene, "no composite: the UI stays on the scene camera");
}

/// The cursor's ray and the world-to-screen positions (bars, rings, markers, symbols) are the same whether the
/// scene camera draws to the window or into the scaled picture: the picture has the window's logical size.
#[test]
fn the_cursor_ray_and_screen_positions_do_not_change_with_the_scale() {
    for scale in [RenderScale::Automatic, RenderScale::Percent(75), RenderScale::Percent(50)] {
        let mut app = app((2560, 1600), 2.0, scale);
        let (scene, _, reference) = cameras(&mut app);
        app.update();
        app.update();
        assert!(matches!(target(&app, scene), RenderTarget::Image(_)), "{scale:?}: scaled");
        let gt = GlobalTransform::from(eye());
        let (cam, refc) = (app.world().get::<Camera>(scene).unwrap(), app.world().get::<Camera>(reference).unwrap());
        assert_eq!(cam.logical_viewport_size(), Some(Vec2::new(1280.0, 800.0)), "{scale:?}");
        for cursor in [Vec2::new(0.0, 0.0), Vec2::new(640.0, 400.0), Vec2::new(101.5, 733.25), Vec2::new(1279.0, 799.0)] {
            let (a, b) = (cam.viewport_to_world(&gt, cursor).unwrap(), refc.viewport_to_world(&gt, cursor).unwrap());
            assert!(a.origin.distance(b.origin) < 1e-2 && a.direction.dot(*b.direction) > 1.0 - 1e-6, "{scale:?} {cursor}: {a:?} vs {b:?}");
        }
        for p in [Vec3::ZERO, Vec3::new(1200.0, 0.0, -800.0), Vec3::new(-2500.0, 100.0, 900.0)] {
            let (a, b) = (cam.world_to_viewport(&gt, p).unwrap(), refc.world_to_viewport(&gt, p).unwrap());
            assert!(a.distance(b) < 0.01, "{scale:?} {p}: {a} vs {b}");
        }
    }
}

/// A resize, a move to a screen of another scale factor and a change of the setting follow at once.
#[test]
fn the_picture_follows_window_resizes_scale_factor_changes_and_the_setting() {
    let mut app = app((2560, 1600), 2.0, RenderScale::Automatic);
    let (scene, _, _) = cameras(&mut app);
    app.update();
    assert_eq!(picture_size(&app), Some(UVec2::new(1280, 800)));
    let mut windows = app.world_mut().query::<&mut Window>();
    windows.single_mut(app.world_mut()).unwrap().resolution.set_physical_resolution(1600, 1000);
    app.update();
    assert_eq!(picture_size(&app), Some(UVec2::new(800, 500)), "resized");
    assert_eq!(app.world().get::<Camera>(scene).unwrap().logical_viewport_size(), Some(Vec2::new(800.0, 500.0)));
    // A minimised window keeps the picture and its composite for when it comes back.
    windows.single_mut(app.world_mut()).unwrap().resolution.set_physical_resolution(0, 0);
    app.update();
    assert_eq!(composites(&mut app).len(), 1);
    assert_eq!(picture_size(&app), Some(UVec2::new(800, 500)));
    windows.single_mut(app.world_mut()).unwrap().resolution.set_physical_resolution(1600, 1000);
    // Moved to a scale-1 screen: Automatic draws at the window's own size.
    windows.single_mut(app.world_mut()).unwrap().resolution.set_scale_factor_override(Some(1.0));
    app.update();
    assert!(same_target(&target(&app, scene), &RenderTarget::Window(WindowRef::Primary)));
    assert!(composites(&mut app).is_empty());
    assert_eq!(app.world().get::<Camera>(scene).unwrap().logical_viewport_size(), Some(Vec2::new(1600.0, 1000.0)), "the camera's size follows the target change");
    let mut sprites = app.world_mut().query_filtered::<(), With<CompositePicture>>();
    assert_eq!(sprites.iter(app.world()).count(), 0, "the composite picture goes with its camera");
    // The player picks 50%.
    *app.world_mut().resource_mut::<RenderScale>() = RenderScale::Percent(50);
    app.update();
    assert_eq!(picture_size(&app), Some(UVec2::new(800, 500)));
    let RenderTarget::Image(t) = target(&app, scene) else { panic!("scaled") };
    assert_eq!(t.scale_factor, 0.5);
    assert_eq!(app.world().get::<Camera>(scene).unwrap().logical_viewport_size(), Some(Vec2::new(1600.0, 1000.0)));
}

/// The headless frame and performance runs: the output is their offscreen image (scale factor 1), so
/// Automatic draws at full size and a chosen percentage draws through the picture into that image.
#[test]
fn an_offscreen_output_is_scaled_into_the_same_image() {
    let mut app = app((640, 400), 1.0, RenderScale::Automatic);
    let out = app.world_mut().resource_mut::<Assets<Image>>().add(new_picture(UVec2::new(2560, 1600)));
    let scene = app.world_mut().spawn((Camera3d::default(), SceneScaled { output: RenderTarget::from(out.clone()) }, eye())).id();
    app.update();
    assert!(same_target(&target(&app, scene), &RenderTarget::from(out.clone())), "automatic at scale factor 1: the image itself");
    *app.world_mut().resource_mut::<RenderScale>() = RenderScale::Percent(50);
    app.update();
    assert_eq!(picture_size(&app), Some(UVec2::new(1280, 800)));
    let c = composites(&mut app);
    assert!(c.len() == 1 && same_target(&c[0].0, &RenderTarget::from(out)) && c[0].1 == COMPOSITE_ORDER);
}

/// With the map's cameras gone (the match ended) the composite camera goes too.
#[test]
fn the_composite_goes_with_the_map_cameras() {
    let mut app = app((2560, 1600), 2.0, RenderScale::Automatic);
    let (scene, background, reference) = cameras(&mut app);
    app.update();
    assert_eq!(composites(&mut app).len(), 1);
    for e in [scene, background, reference] {
        app.world_mut().despawn(e);
    }
    app.update();
    assert!(composites(&mut app).is_empty());
    assert!(app.world().resource::<ScenePicture>().image.is_none());
}
