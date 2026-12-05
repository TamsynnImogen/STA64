//! Opt-in windowless menu captures, with optional mounts for artwork and fonts.

use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::{RenderPlugin, view::screenshot::{Screenshot, ScreenshotCaptured}};
use bevy::window::ExitCondition;

use super::{OptionsTab, StockBox, layout};
use crate::app::{AppState, configure_sets};
use crate::frontend::screens::{ActiveMod, OptionsPage, Screen, ScreenData, ScreensCamera, ScreensConfig, ScreensPlugin};
use crate::ui::profile::{UiProfile, UiProfilePlugin};

fn capture(size: UVec2, name: &str, mod_title: Option<&str>, mounted: Option<sta_vfs::Vfs>, screen: Screen, shell_art: Option<sta_vfs::Vfs>) {
    let ingame = name.starts_with("ingame");
    let check_shell_art = shell_art.is_some();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
        .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
        .disable::<bevy::gilrs::GilrsPlugin>()
        .disable::<bevy::winit::WinitPlugin>()
        .disable::<bevy::log::LogPlugin>());
    configure_sets(&mut app);
    let scale = if name.contains("compact") { 1.0 } else { size.y as f32 / 1080.0 };
    let mut data = ScreenData::fake();
    if let Some(title) = mod_title {
        data.mods[0].name = title.into();
    }
    app.insert_resource(UiProfile::Armada2)
        .insert_resource(UiScale(scale))
        .insert_resource(StockBox(layout::fit_box(Vec2::new(size.x as f32, size.y as f32) / scale)))
        .insert_resource(data)
        .insert_resource(ActiveMod(mod_title.map(|_| "fx_balance".into())))
        .insert_resource(OptionsTab(2))
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, start: screen, ..default() })
        .insert_state(if ingame { AppState::InGame } else { AppState::FrontEnd })
        .add_plugins(UiProfilePlugin);
    if let Some(vfs) = mounted {
        app.insert_resource(crate::viewer::Mounted(vfs));
    }
    if let Some(vfs) = shell_art {
        app.insert_resource(crate::frontend::shell_art::ShellArtSource(vfs));
    }
    let mut image = Image::new_target_texture(size.x, size.y, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    let clear = if check_shell_art { Color::srgb_u8(20, 70, 120) } else { Color::BLACK };
    let mut camera = app.world_mut().spawn((bevy::ui::IsDefaultUiCamera,
        Camera { clear_color: ClearColorConfig::Custom(clear), ..default() },
        RenderTarget::from(target.clone()), Msaa::Off));
    if check_shell_art {
        camera.insert((Camera3d::default(), bevy::core_pipeline::tonemapping::Tonemapping::None));
    } else {
        camera.insert(Camera2d);
    }
    let camera = camera.id();
    app.insert_resource(ScreensCamera(camera)).add_plugins(ScreensPlugin);
    if ingame {
        app.add_plugins(crate::ui::ingame_menu::InGameMenuPlugin)
            .insert_resource(crate::ui::ingame_menu::InGameMenu { open: true, page: crate::ui::ingame_menu::MenuPage::Options });
    }
    app.finish();
    app.cleanup();
    for _ in 0..24 {
        app.update();
    }
    let frames = Arc::new(Mutex::new(Vec::<Image>::new()));
    let output = Arc::clone(&frames);
    app.world_mut().spawn(Screenshot::image(target)).observe(move |shot: On<ScreenshotCaptured>| {
        output.lock().unwrap().push(shot.image.clone());
    });
    for _ in 0..90 {
        app.update();
        if !frames.lock().unwrap().is_empty() {
            break;
        }
    }
    let image = frames.lock().unwrap().first().cloned().expect("main-menu GPU capture");
    let dynamic = image.try_into_dynamic().expect("main-menu GPU image conversion");
    let rgba = dynamic.to_rgba8();
    let lit = rgba.pixels().filter(|p| p[0] > 30 || p[1] > 30 || p[2] > 30).count();
    let gold = rgba.pixels().filter(|p| p[0] > 150 && p[1] > 80 && p[2] < 120).count();
    assert!(lit > 2500, "{name}: missing menu text ({lit} visible pixels)");
    if check_shell_art {
        let clear = rgba.get_pixel(4, 5);
        assert_eq!(clear.0, [20, 70, 120, 255], "{name}: the cutout shows the 3D camera");
        let (x, y) = match screen {
            Screen::Setup => (418, 587),
            Screen::Advanced => (400, 516),
            Screen::Settings => (715, 230),
            _ => unreachable!(),
        };
        assert_ne!(rgba.get_pixel(x, y), clear, "{name}: art should be visible over the camera");
    } else if screen == Screen::Main {
        // A short active-mod name has fewer gold glyph pixels than the old fixed title.
        assert!(gold > 800, "{name}: missing title/divider ({gold} gold pixels)");
        if size == UVec2::new(1920, 1080) {
            let stock = app.world().resource::<StockBox>().0;
            let count_ink = |slot, filter: fn(&image::Rgba<u8>) -> bool| {
                let rect = layout::region(slot).px(stock);
                let inset = (Vec2::new(size.x as f32, size.y as f32) / scale - stock) * 0.5;
                let min = (rect.min + inset) * scale;
                let max = (rect.max + inset) * scale;
                rgba.enumerate_pixels().filter(|(x, y, pixel)| {
                    (*x as f32) >= min.x && (*x as f32) < max.x
                        && (*y as f32) >= min.y && (*y as f32) < max.y
                        && filter(pixel)
                }).count()
            };
            let title = count_ink(layout::Slot::MainTitle, |p| p[0] > 150 && p[1] > 80 && p[2] < 120);
            assert!(title > 500, "{name}: missing active-mod title ({title} gold pixels)");
            let first = count_ink(layout::Slot::MainSinglePlayer, |p| p[0] > 140 && p[1] > 140 && p[2] > 140);
            assert!(first > 100, "{name}: missing ink in the first Fleet Ops button region ({first} pixels)");
        }
    } else {
        if ingame {
            assert_eq!(app.world().resource::<OptionsTab>().0, 2);
        }
        let controls = app.world_mut().query::<&crate::frontend::screens::view::SettingToggle>()
            .iter(app.world()).count();
        assert_eq!(controls, 6);
        let mut areas = app.world_mut().query::<(&super::GraphicsPart, &ComputedNode, &bevy::ui::UiGlobalTransform)>();
        let rects: Vec<_> = areas.iter(app.world()).map(|(p, node, transform)| (*p, Rect::from_center_size(transform.translation, node.size()))).collect();
        let bounds = |part| rects.iter().find(|(p, _)| *p == part).expect("graphics region").1;
        let toggles = bounds(super::GraphicsPart::Toggles);
        let detail = bounds(super::GraphicsPart::Detail);
        let footer = bounds(super::GraphicsPart::Footer);
        assert!(toggles.max.y <= detail.min.y + 1.0, "{name}: options overlap detail controls");
        assert!(detail.max.y <= footer.min.y + 1.0, "{name}: detail controls overlap footer");
        let bottom = if ingame { 532.0 } else { 560.0 } / 600.0 * size.y as f32;
        assert!(footer.max.y < bottom, "{name}: graphics controls extend into Previous Menu ({footer:?}, {bottom})");

        let body = layout::region(layout::Slot::OptionsBody).px(app.world().resource::<StockBox>().0);
        let inset = (Vec2::new(size.x as f32, size.y as f32) / scale - app.world().resource::<StockBox>().0) * 0.5;
        let start = (body.min + inset) * scale;
        let end = (body.max + inset) * scale;
        let ink = rgba.enumerate_pixels().filter(|(x,y,p)|
            *x >= start.x as u32 && *x < end.x as u32 && *y >= start.y as u32 && *y < end.y as u32
                && p[0] > 140 && p[1] > 140 && p[2] > 140).count();
        assert!(ink > 200, "{name}: graphics controls have no visible label ink ({ink})");
    }
    if let Ok(dir) = std::env::var("STA64_UI_CAPTURE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let prefix = if check_shell_art { "shell-art" } else if screen == Screen::Main { "main-menu" } else { "graphics-options" };
        dynamic.save(std::path::Path::new(&dir).join(format!("{prefix}-{name}.png"))).unwrap();
    }
}

#[test]
fn main_menu_renders_without_a_window() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 and optionally STA64_UI_CAPTURE_DIR");
        return;
    }
    for (size, name) in [
        (UVec2::new(1920, 1080), "16x9"),
        (UVec2::new(1280, 960), "4x3"),
        (UVec2::new(3440, 1440), "ultrawide"),
    ] {
        capture(size, name, None, None, Screen::Main, None);
    }
    capture(UVec2::new(1920, 1080), "short-mod", Some("Roots"), None, Screen::Main, None);
    capture(UVec2::new(1920, 1080), "long-mod", Some("Expanded Fleet Operations and Starship Construction Project"), None, Screen::Main, None);
    if let Some(found) = crate::testsupport::find(sta_testkit::Kind::Any) {
        let vfs = sta_vfs::Vfs::mount_install(&found.root, found.active_mod.as_deref())
            .expect("main-menu capture install mount");
        capture(UVec2::new(1920, 1080), "mounted", None, Some(vfs), Screen::Main, None);
    }
}


#[test]
fn graphics_options_render_without_a_window() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        eprintln!("SKIP: set STA64_GPU_TESTS=1 and optionally STA64_UI_CAPTURE_DIR");
        return;
    }
    for (size, name) in [
        (UVec2::new(1920, 1080), "16x9"),
        (UVec2::new(800, 600), "compact"),
        (UVec2::new(800, 600), "ingame-compact"),
        (UVec2::new(1920, 1080), "ingame"),
        (UVec2::new(1280, 960), "4x3"),
        (UVec2::new(3440, 1440), "ultrawide"),
    ] {
        capture(size, name, None, None, Screen::SettingsPage(OptionsPage::Graphics), None);
    }
    if let Some(found) = crate::testsupport::find(sta_testkit::Kind::Any) {
        let vfs = sta_vfs::Vfs::mount_install(&found.root, found.active_mod.as_deref())
            .expect("graphics capture install mount");
        capture(UVec2::new(1920, 1080), "mounted", None, Some(vfs), Screen::SettingsPage(OptionsPage::Graphics), None);
    }
}

#[test]
fn armada_ii_art_blends_over_the_menu_camera_with_roots_mounted() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        return;
    }
    let Some(roots) = crate::testsupport::find(sta_testkit::Kind::ModFamily) else { return };
    let Some(a2) = crate::testsupport::find(sta_testkit::Kind::StockSecond) else { return };
    let game = sta_vfs::Vfs::mount_install(&roots.root, roots.active_mod.as_deref()).unwrap();
    let art = sta_vfs::Vfs::mount_install(&a2.root, a2.active_mod.as_deref()).unwrap();
    for (name, screen) in [
        ("setup-compact", Screen::Setup),
        ("advanced-compact", Screen::Advanced),
        ("options-compact", Screen::Settings),
    ] {
        capture(UVec2::new(800, 600), name, None, Some(game.clone()), screen, Some(art.clone()));
    }
}
