//! Opt-in windowless menu captures, with optional mounts for artwork and fonts.

use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::{RenderPlugin, view::screenshot::{Screenshot, ScreenshotCaptured}};
use bevy::window::ExitCondition;

use super::layout;
use crate::ui::{options::OptionsTab, shell_layout::StockBox};
use crate::app::{AppState, configure_sets};
use crate::frontend::screens::{ActiveMod, Col, SetupDraft, Screen, ScreenData, ScreensConfig, ScreensPlugin};
use crate::ui::{options::OptionsPage, shell_layout::ScreensCamera};
use crate::ui::profile::UiProfilePlugin;
use crate::shared::ui_profile::UiProfile;

fn capture(size: UVec2, name: &str, mod_title: Option<&str>, mounted: Option<sta_vfs::Vfs>, screen: Screen, shell_art: Option<sta_vfs::Vfs>) {
    capture_with_data(size, name, mod_title, mounted, screen, shell_art, None);
}

fn capture_with_data(
    size: UVec2, name: &str, mod_title: Option<&str>, mounted: Option<sta_vfs::Vfs>,
    screen: Screen, shell_art: Option<sta_vfs::Vfs>, setup: Option<(&ScreenData, Option<Col>)>,
) {
    let (setup, open) = setup.map_or((None, None), |(data, open)| (Some(data), open));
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
    // The fake database exercises Native, even with a classic backdrop and fonts.
    let setup_profile = setup.map(|data| data.content.profile());
    let mut data = setup.cloned().unwrap_or_else(ScreenData::fake);
    if let Some(title) = mod_title {
        data.mods[0].name = title.into();
    }
    if setup.is_some() {
        // Let ProfileSync choose both the profile and its theme from the mount.
        app.insert_resource(crate::shared::i18n::Strings::load(mounted.as_ref().unwrap(), "english"));
    } else {
        app.insert_resource(UiProfile::Armada2);
    }
    app
        .insert_resource(UiScale(scale))
        .insert_resource(StockBox(layout::fit_box(Vec2::new(size.x as f32, size.y as f32) / scale)))
        .insert_resource(data)
        .insert_resource(ActiveMod(mod_title.map(|_| "fx_balance".into())))
        .insert_resource(OptionsTab(2))
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, start: screen, ..default() })
        .insert_state(if ingame { AppState::InGame } else { AppState::FrontEnd })
        .add_plugins(UiProfilePlugin);
    if let Some(vfs) = mounted {
        app.insert_resource(crate::shared::mounted::Mounted(vfs));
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
            .insert_resource(crate::shared::run::InGameMenu { open: true, page: crate::shared::run::MenuPage::Options });
    }
    app.finish();
    app.cleanup();
    for _ in 0..24 {
        app.update();
    }
    if let Some(col) = open {
        open_list(&mut app, name, col);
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
    // Before the checks, so that a failed one can be looked at.
    if let Ok(dir) = std::env::var("STA64_UI_CAPTURE_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let prefix = if check_shell_art { "shell-art" } else if setup_profile.is_some() { "instant-action" } else if screen == Screen::Main { "main-menu" } else { "graphics-options" };
        dynamic.save(std::path::Path::new(&dir).join(format!("{prefix}-{name}.png"))).unwrap();
    }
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
    } else if let Some(profile) = setup_profile {
        use crate::frontend::screens::Act;
        use layout::Slot;
        let regions: Vec<_> = app.world_mut()
            .query::<(&super::Placed, &ComputedNode, &bevy::ui::UiGlobalTransform)>()
            .iter(app.world()).map(|(slot, node, transform)| {
                (slot.0, Rect::from_center_size(transform.translation, node.size()))
            }).collect();
        let bounds = |slot| {
            let rect = regions.iter().find(|(s, _)| *s == slot).expect("setup region").1;
            assert!(rect.width() > 0.0 && rect.height() > 0.0 && rect.min.min_element() >= -1.0);
            assert!(rect.max.cmple(size.as_vec2() + Vec2::ONE).all(), "{name}: {slot:?} clipped");
            rect
        };
        let mut boxes = app.world_mut().query::<(&ComputedNode, &Children, &super::CaptionBox)>();
        for (area, children, style) in boxes.iter(app.world()) {
            for child in children {
                if let Some(label) = app.world().get::<ComputedNode>(*child) {
                    let scale = app.world().get::<UiTransform>(*child).unwrap().scale;
                    assert!((label.size() * scale).cmple(area.size() + Vec2::ONE).all(),
                        "{name}: caption exceeds the control");
                    if matches!(style, super::CaptionBox::ArmadaOneButton) {
                        let inner = area.content_box().size();
                        let ink = label.size() * scale;
                        assert!(ink.x + (ink.y * 0.5).min(inner.x * 0.25) <= inner.x + 1.0,
                            "{name}: text touches the Armada I button bevel ({ink:?} in {inner:?})");
                    }
                }
            }
        }
        if profile == sta_content::Profile::Sta1Classic {
            let fields = crate::frontend::a1_start::FIELDS;
            let mut slots = if screen == Screen::Setup {
                vec![Slot::Advanced, Slot::DefaultSettings, Slot::SaveSettings, Slot::LoadSettings, Slot::ArmadaOneTech]
            } else {
                vec![Slot::AdvancedSpeed, Slot::AdvancedTechLevel, Slot::AdvancedDirectorsCut, Slot::AdvancedClose]
            };
            slots.extend(fields.map(|field| if screen == Screen::Setup {
                Slot::ArmadaOneStart(field)
            } else {
                Slot::AdvancedArmadaOneStart(field)
            }));
            for (i, &slot) in slots.iter().enumerate() {
                let rect = bounds(slot);
                for &other in &slots[..i] {
                    assert!(rect.intersect(bounds(other)).is_empty(), "{name}: {slot:?} overlaps {other:?}");
                }
            }
        }
        if screen == Screen::Setup {
            let launch = bounds(Slot::Launch);
            if !matches!(profile, sta_content::Profile::Sta1Classic | sta_content::Profile::Native) {
                let map = bounds(Slot::SelectMap);
                let mut controls = app.world_mut().query::<(&Act, &Children)>();
                let (_, children) = controls.iter(app.world()).find(|(a, _)| **a == Act::PickMap).unwrap();
                let text = children[0];
                let centre = app.world().get::<bevy::ui::UiGlobalTransform>(text).unwrap().translation;
                let width = app.world().get::<ComputedNode>(text).unwrap().size().x
                    * app.world().get::<UiTransform>(text).unwrap().scale.x;
                assert!(centre.x - width / 2.0 >= map.min.x + map.height() * 1.5 - 1.0,
                    "{name}: the label overlaps the map icon");
            }
            if profile == sta_content::Profile::Sta2Classic {
                assert!(bounds(Slot::SetupBack).max.x <= launch.min.x);
                assert!(launch.max.x <= bounds(Slot::SetupLoad).min.x);
            }
        } else {
            let data = app.world().resource::<ScreenData>();
            let expected = data.warp_offered();
            assert_eq!(regions.iter().any(|(slot, _)| *slot == Slot::AdvancedOfficers),
                data.show_officer_limit && profile != sta_content::Profile::Sta1Classic);
            let warp = app.world_mut().query::<&Act>().iter(app.world()).filter(|a| **a == Act::ToggleWarp).count();
            assert_eq!(warp, usize::from(expected), "{name}: Warp controls");
            if expected {
                bounds(Slot::AdvancedDirectorsCut);
            }
            let steppers = app.world_mut().query::<(&Act, &ComputedNode, &bevy::ui::UiGlobalTransform)>()
                .iter(app.world()).filter(|(a, ..)| matches!(a, Act::SetBuildTime(_)))
                .map(|(_, n, t)| Rect::from_center_size(t.translation, n.size())).collect::<Vec<_>>();
            if sta_content::build_time::range(profile).is_some() {
                let row = bounds(Slot::AdvancedBuildTime);
                assert_eq!(steppers.len(), 2);
                for button in steppers {
                    assert!(button.width() > 0.0 && button.height() > 0.0);
                    assert!(row.contains(button.center()), "{name}: {button:?} outside {row:?}");
                }
                for (slot, rect) in &regions {
                    if matches!(slot, Slot::AdvancedSpeed | Slot::AdvancedResources | Slot::AdvancedTechLevel
                        | Slot::AdvancedOfficers | Slot::AdvancedDirectorsCut | Slot::AdvancedDefault) {
                        assert!(rect.intersect(row).is_empty(), "{name}: build time overlaps {slot:?}");
                    }
                }
            } else {
                assert!(steppers.is_empty());
            }
            let tech = bounds(Slot::AdvancedTechLevel);
            for (slot, rect) in &regions {
                if matches!(slot, Slot::AdvancedSpeed | Slot::AdvancedResources | Slot::AdvancedOfficers | Slot::AdvancedBuildTime) {
                    assert!(rect.intersect(tech).is_empty(), "{name}: tech level overlaps {slot:?}");
                }
            }
        }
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
        use crate::shared::settings::SettingKey;
        let controls: Vec<_> = app.world_mut().query::<&crate::ui::options::SettingToggle>()
            .iter(app.world()).map(|toggle| toggle.0).collect();
        let expected = [SettingKey::Vsync, SettingKey::ShowFps, SettingKey::Shadows, SettingKey::Bloom,
            SettingKey::LcarsUi, SettingKey::CinematicWindow, SettingKey::StrategicIcons, SettingKey::HullDamage];
        // The in-game panel builds all its pages, so the Game page's box is there too.
        let expected: Vec<SettingKey> = expected.into_iter().chain(ingame.then_some(SettingKey::Intro)).collect();
        for &key in &expected {
            assert!(controls.contains(&key), "{name}: missing graphics switch {key:?}");
        }
        assert_eq!(controls.len(), expected.len(), "{name}: unexpected or duplicated switch");
        let mut areas = app.world_mut().query::<(&crate::ui::options::GraphicsPart, &ComputedNode, &bevy::ui::UiGlobalTransform)>();
        let rects: Vec<_> = areas.iter(app.world()).map(|(p, node, transform)| (*p, Rect::from_center_size(transform.translation, node.size()))).collect();
        let bounds = |part| rects.iter().find(|(p, _)| *p == part).expect("graphics region").1;
        let toggles = bounds(crate::ui::options::GraphicsPart::Toggles);
        let detail = bounds(crate::ui::options::GraphicsPart::Detail);
        let footer = bounds(crate::ui::options::GraphicsPart::Footer);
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
}

/// Open a list of the first seat's row, the team list on the map with the most seats.
fn open_list(app: &mut App, name: &str, col: Col) {
    use crate::ui::theme::{DropdownPopup, ScrollArea, kit_click};
    if col == Col::Team {
        let data = app.world().resource::<ScreenData>().clone();
        let map = (0..data.maps.len()).max_by_key(|&i| data.maps[i].def.starts.len()).expect("a map");
        app.world_mut().resource_mut::<SetupDraft>().set_map(&data, map);
        for _ in 0..12 {
            app.update();
        }
    }
    let field = super::tests::dropdown_of(app, 0, col);
    kit_click(app.world_mut(), field);
    for _ in 0..12 {
        app.update();
    }
    let area = *app.world_mut().query_filtered::<&ScrollArea, With<DropdownPopup>>().single(app.world()).expect("the open list");
    eprintln!("{name}: {} of {} rows shown", area.rows, area.count);
    assert_eq!(area.rows, area.count, "{name}: the list has room for every row");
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
    if let Some(found) = sta_testkit::find(sta_testkit::Kind::Any) {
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
        (UVec2::new(1920, 1080), "ingame"),
        (UVec2::new(1024, 768), "1024"),
        (UVec2::new(1280, 720), "720p"),
        (UVec2::new(1280, 960), "4x3"),
        (UVec2::new(1920, 1200), "16x10"),
        (UVec2::new(2560, 1440), "1440p"),
        (UVec2::new(3440, 1440), "ultrawide"),
        (UVec2::new(3840, 2160), "uhd"),
    ] {
        capture(size, name, None, None, Screen::SettingsPage(OptionsPage::Graphics), None);
    }
    if let Some(found) = sta_testkit::find(sta_testkit::Kind::Any) {
        let vfs = sta_vfs::Vfs::mount_install(&found.root, found.active_mod.as_deref())
            .expect("graphics capture install mount");
        capture(UVec2::new(1920, 1080), "mounted", None, Some(vfs), Screen::SettingsPage(OptionsPage::Graphics), None);
    }
    // The smallest in-game panel has less space than the front-end page.
    capture(UVec2::new(800, 600), "ingame-compact", None, None, Screen::SettingsPage(OptionsPage::Graphics), None);
}

#[test]
fn armada_ii_art_blends_over_the_menu_camera_with_roots_mounted() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") {
        return;
    }
    let Some(roots) = sta_testkit::find(sta_testkit::Kind::ModFamily) else { return };
    let Some(a2) = sta_testkit::find(sta_testkit::Kind::StockSecond) else { return };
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

#[test]
fn mounted_setup_and_advanced_controls_fit_compact_and_wide_displays() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") { return; }
    let Some(found) = sta_testkit::find(sta_testkit::Kind::Any) else { return };
    let (game, _) = sta_content::profile::mount_install(&found.root, found.active_mod.as_deref()).unwrap();
    let mut catalogue = crate::map::Catalogue::default();
    let data = crate::game::flow::front_end_data(&game, &mut catalogue, Some(&found.root)).unwrap().screens;
    for (suffix, size) in [("compact", UVec2::new(800, 600)), ("wide", UVec2::new(1920, 1080))] {
        for (name, screen) in [("setup", Screen::Setup), ("advanced", Screen::Advanced)] {
            capture_with_data(size, &format!("{name}-{suffix}"), None, Some(game.clone()), screen, None, Some((&data, None)));
        }
    }
}

#[test]
fn open_side_and_team_lists_show_every_row_of_the_mounted_content() {
    if std::env::var("STA64_GPU_TESTS").as_deref() != Ok("1") { return; }
    let Some(found) = sta_testkit::find(sta_testkit::Kind::Any) else { return };
    let (game, _) = sta_content::profile::mount_install(&found.root, found.active_mod.as_deref()).unwrap();
    let mut catalogue = crate::map::Catalogue::default();
    let data = crate::game::flow::front_end_data(&game, &mut catalogue, Some(&found.root)).unwrap().screens;
    for (suffix, size) in [("compact", UVec2::new(800, 600)), ("wide", UVec2::new(1920, 1080)), ("ultrawide", UVec2::new(3440, 1440))] {
        for (name, col) in [("sides", Col::Race), ("teams", Col::Team)] {
            capture_with_data(size, &format!("{name}-{suffix}"), None, Some(game.clone()), Screen::Setup, None, Some((&data, Some(col))));
        }
    }
}
