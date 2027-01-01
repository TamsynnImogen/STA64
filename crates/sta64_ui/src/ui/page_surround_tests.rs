//! What shows around the pages over a match ([`page_surround`](super::shell_layout::page_surround)): laid out as
//! Bevy lays UI out, in wide and narrow windows, with and without the install's pictures.

use std::path::PathBuf;

use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy::ui::UiGlobalTransform;
use bevy::window::PrimaryWindow;

use crate::app::{AppState, configure_sets};
use crate::shared::mounted::Mounted;
use crate::shared::run::{InGameMenu, MenuPage};
use crate::shared::ui_profile::UiProfile;
use crate::ui::ingame_menu::{InGameMenuPlugin, MenuPlaced, MenuRoot, MenuSlot};
use crate::ui::save_menu::{SaveMenuPlugin, SaveMode, SavePlaced, SaveRoot, SaveScreen, SaveSlot};
use crate::ui::shell_art::{A1_LOAD_PICTURE, A2_LOAD_SAVE_PICTURE, FO_LOAD_PICTURE, FO_SAVE_PICTURE, OPTIONS_PICTURE};
use crate::ui::theme::Theme;

#[allow(clippy::duplicate_mod)] // Its users end in two crates.
#[path = "layout_app.rs"]
mod layout_app;

/// Wider than the pictures, as wide, and narrower.
const WINDOWS: [(&str, u32, u32); 4] = [("16:9", 1920, 1080), ("21:9", 3440, 1440), ("4:3", 1600, 1200), ("5:4", 1280, 1024)];
const STOCK: [UiProfile; 3] = [UiProfile::Armada1, UiProfile::Armada2, UiProfile::FleetOps];
const PAGES: [MenuPage; 5] = [MenuPage::Main, MenuPage::Options, MenuPage::Diagnostics, MenuPage::ConfirmExit, MenuPage::ConfirmQuit];

struct Tmp(PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A 4x3 grey true-colour TGA.
fn picture() -> Vec<u8> {
    let mut bytes = vec![0u8; 18];
    bytes[2] = 2;
    bytes[12] = 4;
    bytes[14] = 3;
    bytes[16] = 24;
    bytes[17] = 0x20;
    bytes.extend(std::iter::repeat_n(90u8, 4 * 3 * 3));
    bytes
}

/// An install that has the pictures of the menu and of the save and load screens of every stock look.
fn install_with_pictures(tag: &str) -> (sta_vfs::Vfs, Tmp) {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("sta64-page-surround-{}-{tag}-{nonce}", std::process::id()));
    let data = root.join("Data");
    for stem in [A1_LOAD_PICTURE, OPTIONS_PICTURE, A2_LOAD_SAVE_PICTURE, FO_LOAD_PICTURE, FO_SAVE_PICTURE] {
        let path = data.join(format!("{stem}.tga"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, picture()).unwrap();
    }
    (sta_vfs::Vfs::mount_install(&root, None).unwrap(), Tmp(root))
}

/// The menu and the save screens in a match, in a window of `w` x `h`, in the look of `profile`.
fn rig(profile: Option<UiProfile>, pictures: bool, w: u32, h: u32) -> (App, Option<Tmp>) {
    let mut app = layout_app::ui_layout_app();
    app.add_plugins(StatesPlugin);
    configure_sets(&mut app);
    app.insert_state(AppState::InGame).insert_resource(Assets::<Image>::default());
    if let Some(profile) = profile {
        app.insert_resource(profile).insert_resource(Theme::from(profile));
    }
    let tmp = pictures.then(|| {
        let (vfs, tmp) = install_with_pictures(&format!("{profile:?}-{w}x{h}"));
        app.insert_resource(Mounted(vfs));
        tmp
    });
    app.add_plugins((InGameMenuPlugin, SaveMenuPlugin));
    let size = UVec2::new(w, h);
    app.world_mut().spawn((
        Camera2d,
        Camera {
            computed: ComputedCameraValues { target_info: Some(RenderTargetInfo { physical_size: size, scale_factor: 1.0 }), ..default() },
            viewport: Some(Viewport { physical_size: size, ..default() }),
            ..default()
        },
    ));
    let mut window = Window::default();
    window.resolution.set(w as f32, h as f32);
    app.world_mut().spawn((window, PrimaryWindow));
    (app, tmp)
}

fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

fn show_menu(app: &mut App, page: MenuPage) {
    *app.world_mut().resource_mut::<SaveScreen>() = SaveScreen::default();
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page };
    settle(app);
}

fn show_save_screen(app: &mut App, mode: SaveMode) {
    *app.world_mut().resource_mut::<SaveScreen>() = SaveScreen { open: true, mode, origin: Some(AppState::InGame), ..default() };
    settle(app);
}

/// Where a laid out node is in the window, physical pixels.
fn laid_out(app: &App, e: Entity) -> Rect {
    let node = app.world().get::<ComputedNode>(e).unwrap();
    let centre = app.world().get::<UiGlobalTransform>(e).unwrap().translation;
    Rect::from_center_size(centre, node.size())
}

fn close(a: Rect, b: Rect) -> bool {
    (a.min - b.min).abs().max_element() <= 1.0 && (a.max - b.max).abs().max_element() <= 1.0
}

/// The root of type `R`: where it is, and what it is filled with.
fn root<R: Component>(app: &mut App) -> (Rect, Color) {
    let (e, fill) = app.world_mut().query_filtered::<(Entity, &BackgroundColor), With<R>>().single(app.world()).expect("one root");
    let fill = fill.0;
    (laid_out(app, e), fill)
}

/// The largest 4:3 box in the window, centred: where the original's picture belongs.
fn picture_place(w: u32, h: u32) -> Rect {
    let (w, h) = (w as f32, h as f32);
    let size = Vec2::new(w.min(h * 4.0 / 3.0), h.min(w * 3.0 / 4.0));
    Rect::from_center_size(Vec2::new(w, h) / 2.0, size)
}

#[test]
fn a_page_whose_picture_fills_the_screen_leaves_nothing_of_the_match_around_it() {
    for profile in STOCK {
        for (shape, w, h) in WINDOWS {
            let ctx = format!("{profile:?} {shape}");
            let window = Rect::new(0.0, 0.0, w as f32, h as f32);
            let place = picture_place(w, h);
            let (mut app, _tmp) = rig(Some(profile), true, w, h);
            for page in PAGES {
                show_menu(&mut app, page);
                let (covered, fill) = root::<MenuRoot>(&mut app);
                assert!(close(covered, window), "{ctx} {page:?}: the root is {covered:?}, the window {window:?}");
                assert_eq!(fill, Color::BLACK, "{ctx} {page:?}: the match shows beside the picture");
            }
            // The picture keeps its place: 4:3, centred, as large as the window allows.
            for page in [MenuPage::Main, MenuPage::ConfirmExit] {
                show_menu(&mut app, page);
                let panel = app.world_mut().query::<(Entity, &MenuPlaced)>().iter(app.world()).find(|(_, p)| p.0 == MenuSlot::Panel).expect("the menu's picture").0;
                assert!(app.world().get::<ImageNode>(panel).is_some(), "{ctx} {page:?}: the panel is the picture");
                let at = laid_out(&app, panel);
                assert!(close(at, place), "{ctx} {page:?}: the picture is at {at:?}, not {place:?}");
            }
            for mode in [SaveMode::Save, SaveMode::Load] {
                show_save_screen(&mut app, mode);
                let (covered, fill) = root::<SaveRoot>(&mut app);
                assert!(close(covered, window), "{ctx} {mode:?}: the root is {covered:?}, the window {window:?}");
                assert_eq!(fill, Color::BLACK, "{ctx} {mode:?}: the match shows beside the picture");
                let panel = app.world_mut().query::<(Entity, &SavePlaced)>().iter(app.world()).find(|(_, p)| p.0 == SaveSlot::Panel).expect("the screen's picture").0;
                assert!(app.world().get::<ImageNode>(panel).is_some(), "{ctx} {mode:?}: the panel is the picture");
                let at = laid_out(&app, panel);
                assert!(close(at, place), "{ctx} {mode:?}: the picture is at {at:?}, not {place:?}");
            }
        }
    }
}

#[test]
fn a_window_over_the_match_still_shows_it_dimmed() {
    let (_, w, h) = WINDOWS[0];
    let window = Rect::new(0.0, 0.0, w as f32, h as f32);
    // STA64's own look has panels, no pictures, whatever the install holds; a stock look without its picture too.
    for (profile, pictures, alpha) in [(None, true, 0.55), (None, false, 0.55), (Some(UiProfile::Armada1), false, 0.85), (Some(UiProfile::Armada2), false, 0.85), (Some(UiProfile::FleetOps), false, 0.85)] {
        let ctx = format!("{profile:?}, pictures {pictures}");
        let (mut app, _tmp) = rig(profile, pictures, w, h);
        let dimmed = Color::srgba(0.0, 0.0, 0.0, alpha);
        for page in PAGES {
            show_menu(&mut app, page);
            let (covered, fill) = root::<MenuRoot>(&mut app);
            assert!(close(covered, window), "{ctx} {page:?}: the root takes the pointer in the whole window");
            assert_eq!(fill, dimmed, "{ctx} {page:?}");
        }
        for mode in [SaveMode::Save, SaveMode::Load] {
            show_save_screen(&mut app, mode);
            assert_eq!(root::<SaveRoot>(&mut app).1, dimmed, "{ctx} {mode:?}");
        }
    }
}

#[test]
fn only_a_picture_over_the_whole_design_screen_hides_the_match() {
    use crate::ui::shell_layout::{DESIGN, Grade, Region, page_surround};
    let region = |x, y, w, h| Region { x, y, w, h, grade: Grade::Arranged };
    let whole = region(0.0, 0.0, DESIGN.x, DESIGN.y);
    assert!(whole.is_whole_screen());
    for stock in [true, false] {
        assert_eq!(page_surround(Some(whole), stock), Color::BLACK);
        // A dialog's picture, and a picture that leaves one edge of the screen free.
        for small in [region(210.0, 205.0, 380.0, 190.0), region(0.0, 0.0, DESIGN.x, DESIGN.y - 1.0), region(1.0, 0.0, DESIGN.x - 1.0, DESIGN.y)] {
            assert!(!small.is_whole_screen());
            assert!(page_surround(Some(small), stock).alpha() < 1.0, "{small:?}");
        }
        assert!(page_surround(None, stock).alpha() < 1.0);
    }
}
