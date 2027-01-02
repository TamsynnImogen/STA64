//! The in-game menu on its own in a bare `App` (a window only where a test needs one): the options that
//! apply without the front end's screens, the Objectives entry, and the layout in every window shape and
//! UI scale. The menu over a match started from the front end is in `game::ingame_menu_tests`.

use bevy::state::app::StatesPlugin;
use bevy::window::{PrimaryWindow, WindowResolution};
use super::*;
use crate::app::configure_sets;
use crate::shared::settings::SettingKey;
use crate::shared::ui_profile::UiProfile;
use crate::ui::theme::click;

fn settle(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn menu(app: &App) -> InGameMenu {
    *app.world().resource::<InGameMenu>()
}

fn button(app: &mut App, act: MenuAct) {
    let e = app.world_mut().query::<(Entity, &MenuAct)>().iter(app.world()).find(|(_, a)| **a == act).unwrap_or_else(|| panic!("no {act:?} button")).0;
    click(app.world_mut(), e);
    settle(app, 3);
}

// Layout
// ---------------------------------------------------------------------------

const WINDOWS: [(&str, u32, u32); 4] = [("21:9", 3440, 1440), ("16:9", 1920, 1080), ("16:10", 1920, 1200), ("4:3", 1600, 1200)];
const SCALES: [f32; 3] = [1.0, 1.25, 1.333];

fn overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x - 0.01 && b.min.x < a.max.x - 0.01 && a.min.y < b.max.y - 0.01 && b.min.y < a.max.y - 0.01
}

fn node_rect(app: &App, e: Entity) -> Rect {
    let n = app.world().get::<Node>(e).unwrap();
    let px = |v: Val| match v {
        Val::Px(p) => p,
        other => panic!("not px: {other:?}"),
    };
    Rect::new(px(n.left), px(n.top), px(n.left) + px(n.width), px(n.top) + px(n.height))
}

fn layout_app(w: u32, h: u32, scale: f32) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.insert_state(AppState::InGame)
        .insert_resource(UiScale(scale))
        .add_plugins(InGameMenuPlugin);
    app.world_mut().spawn((Window { resolution: WindowResolution::new(w, h), ..default() }, PrimaryWindow));
    settle(&mut app, 3);
    app
}

#[test]
fn every_page_fits_every_window_shape_and_ui_scale() {
    use crate::ui::shell_layout::fit_box;
    for (name, w, h) in WINDOWS {
        for scale in SCALES {
            let mut app = layout_app(w, h, scale);
            let b = fit_box(Vec2::new(w as f32 / scale, h as f32 / scale));
            assert_eq!(app.world().resource::<StockBox>().0, b, "{name} x{scale}: the box");
            let theme = app.world().resource::<Theme>().clone();
            for page in [MenuPage::Main, MenuPage::Options, MenuPage::ConfirmExit, MenuPage::ConfirmQuit] {
                let ctx = format!("{page:?} {name} x{scale}");
                *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page };
                settle(&mut app, 3);
                let placed: Vec<(MenuSlot, Entity)> = app.world_mut().query::<(Entity, &MenuPlaced)>().iter(app.world()).map(|(e, p)| (p.0, e)).collect();
                for slot in slots_of(page) {
                    assert!(placed.iter().any(|(s, _)| s == slot), "{ctx}: no {slot:?}");
                }
                let mut rects = Vec::new();
                for (slot, e) in &placed {
                    let r = node_rect(&app, *e);
                    let want = region(*slot).px(b);
                    for (got, exp) in [(r.min.x, want.min.x), (r.min.y, want.min.y), (r.max.x, want.max.x), (r.max.y, want.max.y)] {
                        assert!((got - exp).abs() < 0.01, "{ctx}: {slot:?} {r:?} is not its region {want:?}");
                    }
                    assert!(r.min.x >= 0.0 && r.min.y >= 0.0 && r.max.x <= b.x + 0.01 && r.max.y <= b.y + 0.01, "{ctx}: {slot:?} leaves the box");
                    let is_panel = matches!(slot, MenuSlot::Panel | MenuSlot::OptionsPanel | MenuSlot::ConfirmPanel);
                    if !is_panel {
                        // Controls sit inside their panel and are tall enough for a button.
                        let panel = *placed.iter().find(|(s, _)| matches!(s, MenuSlot::Panel | MenuSlot::OptionsPanel | MenuSlot::ConfirmPanel)).map(|(_, e)| e).unwrap();
                        let pr = node_rect(&app, panel);
                        assert!(r.min.x >= pr.min.x && r.max.x <= pr.max.x && r.min.y >= pr.min.y && r.max.y <= pr.max.y + 0.01, "{ctx}: {slot:?} is outside its panel");
                        if matches!(slot, MenuSlot::Resume | MenuSlot::Options | MenuSlot::Exit | MenuSlot::Quit | MenuSlot::Yes | MenuSlot::No | MenuSlot::OptionsBack) {
                            assert!(r.height() + 0.01 >= theme.button_h, "{ctx}: {slot:?} is {}px high for a {}px button", r.height(), theme.button_h);
                        }
                        rects.push((*slot, r));
                    }
                }
                for (i, (sa, ra)) in rects.iter().enumerate() {
                    for (sb, rb) in &rects[i + 1..] {
                        assert!(!overlap(*ra, *rb), "{ctx}: {sa:?} overlaps {sb:?}");
                    }
                }
            }
        }
    }
}


#[cfg(not(target_os = "android"))]
#[test]
fn direct_match_graphics_options_apply_without_frontend_screens() {
    use crate::ui::options::{SettingToggle, WindowSizeSelect};
    use crate::shared::settings::WindowSize;
    use crate::ui::theme::{DropdownChanged, ToggleChanged};
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.insert_state(AppState::InGame)
        .add_plugins((InGameMenuPlugin, crate::ui::display::DisplayPlugin));
    let window = app.world_mut().spawn((Window {
        resolution: WindowResolution::new(1200, 800), ..default()
    }, PrimaryWindow)).id();
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page: MenuPage::Options };
    app.world_mut().resource_mut::<OptionsTab>().0 = 2;
    for _ in 0..3 { app.update(); }
    let dropdown = app.world_mut().query_filtered::<Entity, With<WindowSizeSelect>>().single(app.world()).unwrap();
    app.world_mut().write_message(DropdownChanged { entity: dropdown, index: 3 });
    for _ in 0..2 { app.update(); }
    assert_eq!(app.world().resource::<Settings>().window_size, WindowSize::R1600x900);
    let w = app.world().get::<Window>(window).unwrap();
    assert_eq!((w.resolution.physical_width(), w.resolution.physical_height()), (1600, 900));
    let toggle = app.world_mut().query::<(Entity, &SettingToggle)>().iter(app.world())
        .find(|(_, key)| key.0 == SettingKey::ShowFps).unwrap().0;
    app.world_mut().write_message(ToggleChanged { entity: toggle, on: true });
    app.update();
    assert!(app.world().resource::<Settings>().show_fps);
}

#[test]
fn direct_match_controls_apply_after_input_and_reset_only_keys() {
    use crate::ui::options::controls::{BindingField, ControlsAct, ControlsDraft};
    use crate::ui::theme::TextField;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.insert_state(AppState::InGame).add_plugins(InGameMenuPlugin);
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page: MenuPage::Options };
    app.world_mut().resource_mut::<OptionsTab>().0 = 3;
    settle(&mut app, 4);
    assert_eq!(app.world().resource::<ControlsDraft>().text.len(), crate::shared::keys::Action::ALL.len());
    let act = |app: &mut App, want| app.world_mut().query::<(Entity, &ControlsAct)>().iter(app.world()).find(|(_, a)| **a == want).unwrap().0;
    for _ in 0..3 {
        let next = act(&mut app, ControlsAct::Next);
        click(app.world_mut(), next);
        settle(&mut app, 2);
    }
    let field = app.world_mut().query::<(Entity, &BindingField)>().iter(app.world()).find(|(_, f)| f.0 == crate::shared::keys::Action::GameMenu).unwrap().0;
    app.world_mut().get_mut::<TextField>(field).unwrap().text = "KeyL".into();
    let apply = act(&mut app, ControlsAct::Apply);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyL);
    click(app.world_mut(), apply);
    app.update();
    assert_eq!(app.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::GameMenu), [KeyCode::KeyL]);
    assert_eq!(menu(&app).page, MenuPage::Options, "new binding must not fire in the Apply frame");
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    let reset = act(&mut app, ControlsAct::Reset);
    app.world_mut().resource_mut::<Settings>().music = 13.0;
    click(app.world_mut(), reset);
    settle(&mut app, 2);
    assert_eq!(app.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::GameMenu), [KeyCode::KeyL]);
    assert_eq!(app.world().resource::<ControlsDraft>().text[crate::shared::keys::Action::ALL.iter().position(|a| *a == crate::shared::keys::Action::GameMenu).unwrap()], "Escape");
    let apply = act(&mut app, ControlsAct::Apply);
    click(app.world_mut(), apply);
    settle(&mut app, 2);
    assert_eq!(app.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::GameMenu), [KeyCode::Escape]);
    assert_eq!(app.world().resource::<Settings>().music, 13.0);
}

#[test]
fn armada_one_mission_pause_menu_opens_objectives_and_skirmish_or_other_profiles_hide_it() {
    use crate::ui::presentation::ObjectivesView;
    use crate::shared::ui_profile::UiProfile;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.insert_state(AppState::InGame)
        .init_resource::<ObjectivesView>()
        .insert_resource(UiProfile::Armada1)
        .add_plugins(InGameMenuPlugin);

    // Non-mission skirmish under Armada I: Objectives entry is hidden.
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page: MenuPage::Main };
    settle(&mut app, 2);
    assert!(app.world_mut().query::<&MenuAct>().iter(app.world()).all(|a| *a != MenuAct::Objectives));

    // Mission under Armada II: Objectives entry is hidden (A2 has its HUD button).
    app.insert_resource(UiProfile::Armada2);
    app.insert_resource(crate::shared::run::MissionRunning);
    settle(&mut app, 2);
    assert!(app.world_mut().query::<&MenuAct>().iter(app.world()).all(|a| *a != MenuAct::Objectives));

    // Mission under Armada I: Objectives entry is shown and opens ObjectivesView while closing the menu.
    app.insert_resource(UiProfile::Armada1);
    settle(&mut app, 2);
    assert!(app.world_mut().query::<&MenuAct>().iter(app.world()).any(|a| *a == MenuAct::Objectives));
    button(&mut app, MenuAct::Objectives);
    assert!(!menu(&app).open, "pause menu closes so ObjectivesView is not obscured");
    assert!(app.world().resource::<ObjectivesView>().visible);
}

/// Where saving is not allowed the Armada II family's entry is dead; Armada I's and STA64's own open the screen that
/// says why.
#[test]
fn a_save_that_is_not_allowed_is_a_dead_entry_in_the_armada_ii_family() {
    for (profile, dead) in [(UiProfile::Armada2, true), (UiProfile::FleetOps, true), (UiProfile::Armada1, false)] {
        for blocked in [false, true] {
            let mut app = layout_app(1280, 720, 1.0);
            app.insert_resource(profile)
                .insert_resource(crate::shared::saves::SaveAvailability(blocked.then_some(crate::shared::saves::SaveBlock::NoJournal)));
            app.world_mut().write_message(OpenInGameMenu);
            settle(&mut app, 3);
            assert!(menu(&app).open);
            let live = app.world_mut().query::<&MenuAct>().iter(app.world()).any(|a| *a == MenuAct::Save);
            assert_eq!(live, !(blocked && dead), "{profile:?}, blocked {blocked}");
            let text = if blocked { "save not allowed" } else { "save game" };
            let mut shown = app.world_mut().query::<&crate::render::sprite_font::SpriteText>();
            assert!(shown.iter(app.world()).any(|t| t.text.eq_ignore_ascii_case(text)), "{profile:?}: the entry stays");
        }
    }
}

#[test]
fn fleet_ops_in_game_menu_and_warning_confirm_stay_inside_4x3_frame() {
    use crate::shared::ui_profile::UiProfile;
    use crate::render::sprite_font::SpriteTextStyle;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.insert_state(AppState::InGame)
        .insert_resource(UiProfile::FleetOps)
        .insert_resource(crate::ui::theme::Theme::from(UiProfile::FleetOps))
        .insert_resource(StockBox(Vec2::new(1920.0, 1080.0)))
        .add_plugins(InGameMenuPlugin);

    let frame = fit_4x3(Vec2::new(1920.0, 1080.0));
    assert!((frame.x - 1440.0).abs() < 0.01 && (frame.y - 1080.0).abs() < 0.01);

    // Main page: Resume at bottom-left, column centred, all inside 4:3 frame.
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page: MenuPage::Main };
    settle(&mut app, 2);
    let resume = fo_region(MenuSlot::Resume).px(frame);
    let options = fo_region(MenuSlot::Options).px(frame);
    assert!(resume.min.x < options.min.x && resume.min.y > options.max.y, "Resume sits bottom-left");

    // Warning confirm modal: centred 438x174, wrapped scalable text lines inside panel.
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page: MenuPage::ConfirmExit };
    settle(&mut app, 2);
    let panel = fo_region(MenuSlot::ConfirmPanel).px(frame);
    for slot in [MenuSlot::ConfirmTitle, MenuSlot::ConfirmLine1, MenuSlot::ConfirmLine2, MenuSlot::Yes, MenuSlot::No] {
        let r = fo_region(slot).px(frame);
        assert!(r.min.x >= panel.min.x && r.min.y >= panel.min.y && r.max.x <= panel.max.x && r.max.y <= panel.max.y, "{slot:?} leaves confirm modal");
    }
    let wrapped_scalable = app.world_mut().query::<&SpriteTextStyle>().iter(app.world()).filter(|t| t.wrap.is_some() && t.scalable).count();
    assert!(wrapped_scalable >= 2, "confirm prompt lines wrap with scalable TTF text");
}

/// The entries that do what an entry of the original's own menu does carry the install's words for it, from the
/// menu's own section; STA64's own entries, a match that is no mission and an install without the section keep
/// STA64's words.
#[test]
fn entries_the_original_menu_has_take_the_installs_words() {
    let dir = std::env::temp_dir().join(format!("sta64-ingame-menu-captions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("label.map"),
        "other_screen {\n+ abort {Elsewhere}\n+ stats {Elsewhere}\n}\nescape_menu {\n+ abort {Blaue T\u{fc}r zu}\n+ exit_to_windows {Gr\u{fc}\u{df}e ans \u{d6}l}\n+ stats {F\u{fc}nf \u{c4}pfel}\n}\n",
    )
    .unwrap();
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("authored".into(), dir.clone()).unwrap();
    let strings = crate::shared::i18n::Strings::load(&vfs, "english");
    assert_eq!(exit_caption(Some(&strings), true), "Blaue T\u{fc}r zu");
    assert_eq!(exit_caption(Some(&strings), false), "Exit to main menu", "the original menu has no such entry outside a mission");
    assert_eq!(quit_caption(Some(&strings)), "Gr\u{fc}\u{df}e ans \u{d6}l");
    assert_eq!(log_caption(Some(&strings)), "F\u{fc}nf \u{c4}pfel");
    assert_eq!((exit_caption(None, true), quit_caption(None), log_caption(None)), ("Exit to main menu".into(), "Quit to desktop".into(), "View Admiral’s Log".into()));
    let _ = std::fs::remove_dir_all(&dir);
}
