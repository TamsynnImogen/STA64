//! Opt-in, windowless hardware check of the real selection overlay renderer.

use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::window::ExitCondition;
use sta_sim::command::{Command, LocalRouter};
use sta_sim::{
    ContentKey, EntityId, Fixed, PlayerId, TickOutput, UnitView, WorldSource, WorldView,
};

use super::{BarFill, ModelBounds, OverlayCounts, OverlaysPlugin};
use crate::app::configure_sets;
use crate::render::units::{HullShare, SelectRadius, TeamColour};
use crate::sim_link::{Selection, SimEntities, SimLink};

const SIZE: UVec2 = UVec2::new(1280, 720);
const UNIT: EntityId = EntityId(1);

struct FrozenWorldSource(Arc<WorldView>);

impl WorldSource for FrozenWorldSource {
    sta_sim::stateless_source!();
    fn view(&self) -> Arc<WorldView> {
        self.0.clone()
    }

    fn step(&mut self, _: &[Command]) -> TickOutput {
        TickOutput {
            view: self.0.clone(),
            events: Vec::new(),
        }
    }
}

#[derive(Debug)]
struct Band {
    top: u32,
    bottom: u32,
    width: u32,
}

fn gauge_band(image: &image::RgbaImage, blue: bool) -> Band {
    // The ring is below the actor. Restrict this independent framebuffer
    // measurement to the space above its centre; no projected geometry helper
    // is consulted here.
    let mut rows = Vec::new();
    for y in 260..355 {
        let mut first = None;
        let mut last = 0;
        for x in 400..880 {
            let p = image.get_pixel(x, y);
            let match_colour = if blue {
                p[2] > 95 && p[2] > p[0].saturating_add(45) && p[2] > p[1].saturating_add(20)
            } else {
                p[1] > 95 && p[1] > p[0].saturating_add(45) && p[1] > p[2].saturating_add(20)
            };
            if match_colour {
                first.get_or_insert(x);
                last = x;
            }
        }
        if let Some(first) = first
            && last - first >= 8
        {
            rows.push((y, last - first + 1));
        }
    }
    assert!(
        !rows.is_empty(),
        "missing visible {} gauge pixels",
        if blue { "shield" } else { "hull" }
    );
    let top = rows.first().unwrap().0;
    let bottom = rows.last().unwrap().0;
    assert!(
        bottom - top <= 3,
        "{} gauge is taller than about 2 pixels: {rows:?}",
        if blue { "shield" } else { "hull" }
    );
    Band {
        top,
        bottom,
        width: rows.iter().map(|(_, width)| *width).max().unwrap(),
    }
}

fn capture(app: &mut App, target: &Handle<Image>, label: &str) -> image::RgbaImage {
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let output = Arc::clone(&frames);
    app.world_mut()
        .spawn(Screenshot::image(target.clone()))
        .observe(move |shot: On<ScreenshotCaptured>| {
            output.lock().unwrap().push(shot.image.clone());
        });
    for _ in 0..60 {
        app.update();
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let shot = frames
        .lock()
        .unwrap()
        .first()
        .cloned()
        .unwrap_or_else(|| panic!("missing {label} GPU image"));
    let dynamic = shot.try_into_dynamic().expect("GPU image conversion");
    if let Ok(dir) = std::env::var("STA64_OVERLAY_CAPTURE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        dynamic
            .save(std::path::Path::new(&dir).join(format!("overlay-{label}.png")))
            .unwrap();
    }
    dynamic.to_rgba8()
}

#[test]
fn selection_gauges_render_in_screen_pixels_on_hardware() {
    if !sta_testkit::gpu_tests() {
        return;
    }

    let unit = UnitView {
        id: UNIT,
        def: ContentKey::NONE,
        owner: PlayerId(1),
        pos: sta_sim::Vec3::ZERO,
        heading: (Fixed::ONE, Fixed::ZERO),
        speed: Fixed::ZERO,
        hull: [Fixed::from_int(1), Fixed::from_int(2)],
        shields: [[Fixed::from_int(1), Fixed::from_int(4)]; 4],
        crew: None,
        energy: None, autonomy: None,
        flags: Default::default(),
        progress: None,
    };
    let view = Arc::new(WorldView {
        units: vec![unit],
        ..default()
    });
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(RenderPlugin {
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>(),
    );
    configure_sets(&mut app);
    app.insert_resource(ClearColor(Color::BLACK))
        .init_resource::<SimEntities>()
        .insert_resource(Selection(vec![UNIT]))
        .insert_resource(SimLink::new(
            Box::new(FrozenWorldSource(view)),
            Box::new(LocalRouter::new()),
            PlayerId(1),
        ))
        .add_plugins(OverlaysPlugin);

    let mut image = Image::new_target_texture(
        SIZE.x,
        SIZE.y,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    );
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            Camera::default(),
            RenderTarget::from(target.clone()),
            Msaa::Off,
            Transform::from_xyz(0.0, 0.0, 180.0).looking_at(Vec3::ZERO, Vec3::Y),
        ))
        .id();
    let mesh = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(40.0, 24.0, 20.0));
    let material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.5, 0.5, 0.5),
            unlit: true,
            ..default()
        });
    let root = app
        .world_mut()
        .spawn((
            Transform::default(),
            Visibility::Inherited,
            ModelBounds {
                min: Vec3::new(-20.0, -12.0, -10.0),
                max: Vec3::new(20.0, 12.0, 10.0),
            },
            SelectRadius(24.0),
            HullShare(0.5),
            TeamColour(Color::srgb(1.0, 1.0, 0.0)),
        ))
        .with_children(|children| {
            children.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
        })
        .id();
    app.world_mut()
        .resource_mut::<SimEntities>()
        .0
        .insert(UNIT, root);

    app.finish();
    app.cleanup();
    for _ in 0..16 {
        app.update();
    }
    let adapter = app
        .world()
        .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
        .cloned()
        .or_else(|| {
            app.get_sub_app(bevy::render::RenderApp).and_then(|render| {
                render
                    .world()
                    .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
                    .cloned()
            })
        })
        .expect("overlay GPU test requires a render adapter");
    assert!(
        !crate::shared::adapter::is_software_adapter(adapter.device_type, &adapter.name),
        "overlay GPU test requires hardware; found {}",
        adapter.name
    );
    eprintln!("overlay GPU adapter: {}", adapter.name);

    assert_eq!(app.world().resource::<OverlayCounts>().bars, 2);
    let mut fills = app.world_mut().query::<&BarFill>();
    let mut shares: Vec<_> = fills.iter(app.world()).map(|fill| fill.share).collect();
    shares.sort_by(f32::total_cmp);
    assert_eq!(shares, [0.25, 0.5]);

    let mut widths = Vec::new();
    for (label, distance) in [("near", 180.0), ("far", 450.0)] {
        app.world_mut()
            .get_mut::<Transform>(camera)
            .unwrap()
            .translation
            .z = distance;
        for _ in 0..12 {
            app.update();
        }
        let rgba = capture(&mut app, &target, label);
        let hull = gauge_band(&rgba, false);
        let shield = gauge_band(&rgba, true);
        assert!(
            shield.bottom + 1 < hull.top,
            "{label}: shield and hull gauges lack a pixel gap: {shield:?} {hull:?}"
        );
        let actor = rgba.get_pixel(SIZE.x / 2, SIZE.y / 2);
        assert!(
            actor[0] > 55
                && actor[0] < 225
                && actor[0].abs_diff(actor[1]) < 12
                && actor[1].abs_diff(actor[2]) < 12,
            "{label}: gray actor missing at centre: {actor:?}"
        );
        for y in 355..365 {
            for x in 610..670 {
                let p = rgba.get_pixel(x, y);
                assert!(
                    p[1] <= p[0].saturating_add(45) && p[2] <= p[0].saturating_add(45),
                    "{label}: gauge crosses actor centre at ({x},{y})"
                );
            }
        }
        widths.push((hull.width, shield.width));
        eprintln!("{label}: hull={hull:?} shield={shield:?}");
    }
    assert!(
        widths[1].0 < widths[0].0 && widths[1].1 < widths[0].1,
        "gauge widths did not shrink with distance: {widths:?}"
    );
}

/// RND-37: the Armada I marker in a windowless frame, against the same scene under another UI
/// profile. Set `STA64_GPU_TESTS=1 STA64_TEST_A1_INSTALL=<Armada I root>`; `STA64_OVERLAY_CAPTURE_DIR`
/// keeps the frames locally (they show game art: never commit them).
#[test]
fn installed_armada1_marker_renders_under_the_unit_on_hardware() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 STA64_TEST_A1_INSTALL=<Armada I root>");
        return;
    }
    let Some(install) = std::env::var_os("STA64_TEST_A1_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_A1_INSTALL=<Armada I root>");
        return;
    };
    let mut frames = Vec::new();
    for (label, profile) in [("marker", crate::shared::ui_profile::UiProfile::Armada1), ("plain", crate::shared::ui_profile::UiProfile::Armada2)] {
        let unit = UnitView {
            id: UNIT,
            def: ContentKey::NONE,
            owner: PlayerId(1),
            pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ONE, Fixed::ZERO),
            speed: Fixed::ZERO,
            hull: [Fixed::from_int(1), Fixed::from_int(1)],
            shields: [[Fixed::ZERO, Fixed::ZERO]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: Default::default(),
            progress: None,
        };
        let view = Arc::new(WorldView { units: vec![unit], ..default() });
        let vfs = sta_vfs::Vfs::mount_install(std::path::Path::new(&install), None).expect("installed A1 VFS");
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>(),
        );
        configure_sets(&mut app);
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(profile)
            .insert_resource(crate::shared::mounted::Mounted(vfs))
            .init_resource::<SimEntities>()
            .insert_resource(Selection(vec![UNIT]))
            .insert_resource(SimLink::new(Box::new(FrozenWorldSource(view)), Box::new(LocalRouter::new()), PlayerId(1)))
            .add_plugins(OverlaysPlugin);
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.world_mut().spawn((
            Camera3d::default(),
            Camera::default(),
            RenderTarget::from(target.clone()),
            Msaa::Off,
            Transform::from_xyz(0.0, 90.0, 150.0).looking_at(Vec3::new(0.0, -10.0, 0.0), Vec3::Y),
        ));
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 8.0, 40.0));
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.55), unlit: true, ..default() });
        let root = app
            .world_mut()
            .spawn((Transform::from_rotation(Quat::from_rotation_y(0.6)), Visibility::Inherited, SelectRadius(24.0), HullShare(1.0), TeamColour(Color::srgb(1.0, 1.0, 0.0))))
            .with_children(|c| {
                c.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
            })
            .id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(UNIT, root);
        app.finish();
        app.cleanup();
        for _ in 0..24 {
            app.update();
        }
        let rgba = capture(&mut app, &target, label);
        frames.push(rgba);
    }
    // Below the unit, where the marker lies: neutral grey light in the marker frame, none in the other.
    let lit = |img: &image::RgbaImage| {
        let mut n = 0;
        let mut neutral = 0;
        for y in 380..720 {
            for x in 300..980 {
                let p = img.get_pixel(x, y);
                if p[0] > 40 {
                    n += 1;
                    if p[0].abs_diff(p[1]) < 14 && p[1].abs_diff(p[2]) < 14 {
                        neutral += 1;
                    }
                }
            }
        }
        (n, neutral)
    };
    let (marker, plain) = (lit(&frames[0]), lit(&frames[1]));
    eprintln!("marker frame lit/neutral {marker:?}, plain frame {plain:?}");
    assert!(marker.0 > 800, "the marker should light many pixels below the unit: {marker:?}");
    assert!(marker.1 * 10 > marker.0 * 9, "the untinted marker is neutral grey: {marker:?}");
    assert!(plain.1 * 3 < marker.1, "under the Armada II profile there is no grey marker, only the team ring: {plain:?} against {marker:?}");
}

/// The Roots bracket in a windowless frame: a selected unit shows its bars alone, a hovered one the bracket, twice as
/// wide with twice the `shieldScale`; the same content under the Fleet Operations 3.x profile, which does not read the
/// key, shows the bracket at its plain size.
/// Set `STA64_GPU_TESTS=1 STA64_TEST_ROOTS_INSTALL=<Roots root>`; the captures show game art, never commit them.
#[test]
fn installed_roots_bracket_shows_on_hover_at_the_shield_scale_on_hardware() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 STA64_TEST_ROOTS_INSTALL=<Roots root>");
        return;
    }
    let Some(install) = std::env::var_os("STA64_TEST_ROOTS_INSTALL") else {
        eprintln!("SKIP: set STA64_TEST_ROOTS_INSTALL=<Roots root>");
        return;
    };
    let (vfs, _) = sta_content::profile::mount_install(std::path::Path::new(&install), None).expect("installed Roots VFS");
    let index = sta_content::OdfIndex::build(&vfs).0;
    let race = sta_content::Races::load(&vfs, &index).0.iter().map(|r| r.name.clone())
        .find(|n| sta_assets::find_model(&vfs, &format!("select_{n}")).is_some()).expect("a race with a selection model");
    let sprites = Arc::new(sta_assets::load_sprite_table(&vfs));
    use sta_content::Profile::{Fo3, Fo4};
    // The columns lit below the unit's bars.
    let width = |img: &image::RgbaImage| {
        let lit = |x: &u32| (200..SIZE.y).any(|y| img.get_pixel(*x, y).0[..3].iter().any(|c| *c > 40));
        (0..SIZE.x).rev().find(lit).unwrap_or(0) as i32 - (0..SIZE.x).find(lit).unwrap_or(0) as i32
    };
    let mut widths = Vec::new();
    for (label, profile, hovered, scale) in [
        ("roots-selected", Fo4, false, "1"),
        ("roots-hovered", Fo4, true, "1"),
        ("roots-hovered-double", Fo4, true, "2"),
        ("fo3-hovered-double", Fo3, true, "2"),
    ] {
        let mut def = sta_content::UnitDef::new("tx_craft", "craft");
        def.raw = Arc::new(sta_odf::resolve("tx_craft", &mut |_| Some(format!("shieldScale = {scale}\n"))).unwrap());
        def.stats.shield_scale = def.raw.f32("shieldScale").map(|s| sta_sim::Fixed::from_f64(f64::from(s)));
        let db = sta_content::ContentDb::builder().profile(profile).unit(def).build().unwrap();
        let mut unit = UnitView {
            id: UNIT,
            def: db.key("tx_craft").unwrap(),
            owner: PlayerId(1),
            pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ONE, Fixed::ZERO),
            speed: Fixed::ZERO,
            hull: [Fixed::from_int(1), Fixed::from_int(1)],
            shields: [[Fixed::ZERO, Fixed::ZERO]; 4],
            crew: None,
            energy: Some([Fixed::from_int(5), Fixed::from_int(5)]),
            autonomy: None,
            flags: Default::default(),
            progress: None,
        };
        unit.shields[0] = [Fixed::from_int(4), Fixed::from_int(4)];
        let view = Arc::new(WorldView { units: vec![unit], ..default() });
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>(),
        );
        configure_sets(&mut app);
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(crate::shared::ui_profile::UiProfile::FleetOps)
            .insert_resource(crate::shared::mounted::Mounted(vfs.clone()))
            .insert_resource(crate::render::sprites::SpriteTables(sprites.clone()))
            .insert_resource(crate::sim_link::ContentRes(Arc::new(db)))
            .insert_resource(crate::shared::local_player::LocalRace { name: race.clone(), interface: None, interface_sprites: None, music: Vec::new(), sprites_override_global: false, button_sounds: None })
            .init_resource::<SimEntities>()
            .insert_resource(Selection(if hovered { vec![] } else { vec![UNIT] }))
            .insert_resource(super::HoveredUnit(hovered.then_some(UNIT)))
            .insert_resource(SimLink::new(Box::new(FrozenWorldSource(view)), Box::new(LocalRouter::new()), PlayerId(1)))
            .add_plugins(OverlaysPlugin);
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.world_mut().spawn((
            Camera3d::default(),
            Camera::default(),
            RenderTarget::from(target.clone()),
            Msaa::Off,
            Transform::from_xyz(0.0, 90.0, 150.0).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        let size = Vec3::new(20.0, 8.0, 40.0);
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::from_size(size));
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.55), unlit: true, ..default() });
        let root = app
            .world_mut()
            .spawn((Transform::from_rotation(Quat::from_rotation_y(0.6)), Visibility::Inherited, SelectRadius(24.0), HullShare(1.0), TeamColour(Color::srgb(1.0, 1.0, 0.0))))
            .with_children(|c| {
                c.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
            })
            .id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(UNIT, root);
        app.finish();
        app.cleanup();
        for _ in 0..24 {
            app.update();
        }
        widths.push(width(&capture(&mut app, &target, label)));
    }
    eprintln!("lit widths {widths:?}");
    let [selected, hovered, double, fo3] = widths[..] else { panic!() };
    assert!(hovered > selected, "only the hovered unit has the bracket: {widths:?}");
    assert!((f64::from(double) / f64::from(hovered) - 2.0).abs() < 0.05, "twice the scale, twice the width: {widths:?}");
    assert_eq!(fo3, hovered, "no other game reads the key: {widths:?}");
}

/// The row of system icons under an own ship that is neither hovered nor selected, in a windowless Roots frame: the
/// shields destroyed, the sensors switched off, the weapons under repair. With `STA64_TEST_ROOTS_INSTALL=<Roots root>`
/// also with the installed icons; those captures show game art, never commit them.
#[test]
fn failed_systems_show_under_an_own_ship_on_hardware() {
    use super::systems::{SystemIcon, SystemIconStyle};
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1");
        return;
    }
    let (folder, authored) = super::systems::tests::authored_icons("gpu", |_| 255);
    let installed = std::env::var_os("STA64_TEST_ROOTS_INSTALL")
        .map(|root| sta_content::profile::mount_install(std::path::Path::new(&root), None).expect("installed Roots VFS").0);
    for (label, vfs) in [("systems-authored", Some(authored)), ("systems-roots", installed)] {
        let Some(vfs) = vfs else { continue };
        let db = sta_content::ContentDb::builder().profile(sta_content::Profile::Fo4).unit(sta_content::UnitDef::new("tx_craft", "craft")).build().unwrap();
        let unit = UnitView {
            id: UNIT,
            def: db.key("tx_craft").unwrap(),
            owner: PlayerId(1),
            pos: sta_sim::Vec3::ZERO,
            heading: (Fixed::ONE, Fixed::ZERO),
            speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4],
            crew: None,
            energy: None,
            autonomy: None,
            flags: Default::default(),
            progress: None,
        };
        let mut view = WorldView { units: vec![unit], ..default() };
        let system = |enabled, now| Some(sta_sim::appearance::SystemAppearance { enabled, health: [Fixed::from_int(now), Fixed::from_int(4)] });
        // Engines, weapons, shields, life support, sensors.
        view.appearance.systems = vec![(UNIT, [system(true, 4), system(false, 2), system(false, 0), system(true, 1), system(false, 4)])];
        view.attrs.held_systems = vec![(UNIT, 1 << 4)];
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::log::LogPlugin>(),
        );
        configure_sets(&mut app);
        app.insert_resource(ClearColor(Color::BLACK))
            .insert_resource(crate::shared::ui_profile::UiProfile::FleetOps)
            .insert_resource(crate::shared::mounted::Mounted(vfs))
            .insert_resource(crate::sim_link::ContentRes(Arc::new(db)))
            .insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(1))))
            .init_resource::<SimEntities>()
            .insert_resource(Selection(vec![]))
            .insert_resource(super::HoveredUnit(None))
            .insert_resource(SimLink::new(Box::new(FrozenWorldSource(Arc::new(view))), Box::new(LocalRouter::new()), PlayerId(1)))
            .add_plugins(OverlaysPlugin);
        let mut image = Image::new_target_texture(SIZE.x, SIZE.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
        image.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.world_mut().spawn((
            Camera3d::default(),
            Camera::default(),
            bevy::ui::IsDefaultUiCamera,
            RenderTarget::from(target.clone()),
            Msaa::Off,
            Transform::from_xyz(0.0, 90.0, 150.0).looking_at(Vec3::ZERO, Vec3::Y),
        ));
        let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::new(20.0, 8.0, 40.0));
        let material = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { base_color: Color::srgb(0.5, 0.5, 0.55), unlit: true, ..default() });
        let root = app
            .world_mut()
            .spawn((Transform::default(), Visibility::Inherited, SelectRadius(24.0), HullShare(1.0), TeamColour(Color::WHITE)))
            .with_children(|c| {
                c.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::default()));
            })
            .id();
        app.world_mut().resource_mut::<SimEntities>().0.insert(UNIT, root);
        assert_eq!(*app.world().resource::<SystemIconStyle>(), SystemIconStyle::default());
        app.finish();
        app.cleanup();
        for _ in 0..24 {
            app.update();
        }
        let shot = capture(&mut app, &target, label);
        let mut icons: Vec<_> = app.world_mut().query::<(&SystemIcon, &Node)>().iter(app.world()).map(|(i, n)| (i.place, n.clone())).collect();
        icons.sort_by_key(|(place, _)| *place);
        assert_eq!(icons.iter().map(|(place, _)| *place).collect::<Vec<_>>(), [0, 3, 4], "shields, sensors and weapons; the damaged life support works");
        if label != "systems-authored" {
            continue;
        }
        // A point of the icon at a quarter (left) or three quarters (right) of its width.
        let at = |i: usize, x: f32| {
            let (Val::Px(left), Val::Px(top), Val::Px(w), Val::Px(h)) = (icons[i].1.left, icons[i].1.top, icons[i].1.width, icons[i].1.height) else { panic!() };
            shot.get_pixel((left + w * x) as u32, (top + h * 0.5) as u32).0
        };
        let near = |a: [u8; 4], b: [u8; 3]| a[..3].iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3);
        assert!(near(at(0, 0.25), [255, 0, 0]) && near(at(0, 0.75), [255, 0, 0]), "destroyed: red all over, {:?}", at(0, 0.25));
        assert!(near(at(2, 0.25), [255, 0, 0]) && near(at(2, 0.75), [51; 3]), "half repaired: {:?} {:?}", at(2, 0.25), at(2, 0.75));
        assert!(near(at(1, 0.25), [255, 255, 0]) || near(at(1, 0.25), [51; 3]), "switched off, yellow or between two blinks: {:?}", at(1, 0.25));
    }
    let _ = std::fs::remove_dir_all(folder);
}
