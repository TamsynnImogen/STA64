//! The in-game menu in a bare `App` (no window or GPU unless a layout test makes a window, no audio
//! device): open and close, the pause, the options panel's settings, Exit and what it leaves behind,
//! and the layout in every window shape and UI scale. The mission abandon is in
//! `game::mission_tests`.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::state::app::StatesPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, WindowResolution};
use sta_sim::Sim;
use sta_sim::command::LocalRouter;

use super::*;
use crate::app::configure_sets;
use crate::audio::{Mixer, MusicConfig, NullAudio};
use crate::frontend::loading::LoadingPlugin;
use crate::frontend::scene::{MenuMap, MenuScene, MenuSceneConfig, MenuSceneCorePlugin};
use crate::frontend::screens::{Act, Screen, ScreenData, ScreensConfig, ScreensPlugin, SettingKey};
use crate::game::flow::{ActiveMatch, FlowPlugin, MenuSceneSource};
use crate::game::LocalRace;
use crate::sim_link::SimLink;
use crate::input::where_point::WaypointPath;
use crate::ui::hud::HudState;
use crate::ui::hud::model::TargetMode;
use crate::ui::theme::click;

/// The map view's part, as in `game::flow_tests`: make the sim from the setup once the scene is gone.
fn build_match(mut commands: Commands, active: Res<ActiveMatch>, link: Option<Res<SimLink>>, scene: Option<Res<MenuScene>>) {
    if !active.requested || link.is_some() || scene.is_some() {
        return;
    }
    let (sim, _) = Sim::from_setup_with_warnings(&active.setup);
    commands.insert_resource(SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), active.local.expect("test setup has a player")));
    commands.insert_resource(LocalRace { name: "built".into(), interface: None, interface_sprites: None, music: Vec::new(), sprites_override_global: false, button_sounds: None });
}

fn app() -> App {
    let (null, _log) = NullAudio::new();
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::panic)
        .add_plugins((MinimalPlugins, StatesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(0.1)))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_non_send(Mixer::new(Box::new(null)))
        .insert_resource(crate::audio::AudioTestTones(true));
    configure_sets(&mut app);
    let data = ScreenData::fake();
    let scene = MenuSceneConfig::new(data.content.clone(), MenuMap::builtin(), sta_content::fake::two_bases());
    app.insert_resource(data)
        .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, ..default() })
        .insert_resource(MenuSceneSource(scene))
        .insert_resource(MusicConfig { menu: vec!["audio-test:100".into()], calm: vec!["audio-test:200".into()], ..default() })
        .insert_resource(AnimClock::new(crate::clock::ClockMode::Wall, 0))
        .init_resource::<crate::render::particles::Particles>()
        .add_plugins((
            FlowPlugin,
            crate::sim_link::SimLinkPlugin,
            MenuSceneCorePlugin,
            ScreensPlugin,
            LoadingPlugin,
            crate::audio::AudioPlugin::default(),
            crate::input::InputPlugin,
            crate::ui::hud::HudPlugin,
            InGameMenuPlugin,
        ))
        .add_systems(OnEnter(AppState::FrontEnd), crate::map::clear_match)
        .add_systems(Update, build_match.run_if(resource_exists::<ActiveMatch>));
    app
}

fn settle(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn state(app: &App) -> AppState {
    *app.world().resource::<State<AppState>>().get()
}

fn until(app: &mut App, max: usize, done: impl Fn(&App) -> bool) {
    for _ in 0..max {
        if done(app) {
            return;
        }
        app.update();
    }
    panic!("not reached in {max} frames (state {:?})", state(app));
}

fn press_act(app: &mut App, want: Act) {
    let e = app.world_mut().query::<(Entity, &Act)>().iter(app.world()).find(|(_, a)| **a == want).unwrap_or_else(|| panic!("no {want:?}")).0;
    click(app.world_mut(), e);
    settle(app, 3);
}

/// Instant Action from the front end's screens to a running match.
fn start_match(app: &mut App) {
    settle(app, 4);
    press_act(app, Act::Goto(Screen::Setup));
    press_act(app, Act::Launch);
    until(app, 300, |a| state(a) == AppState::InGame);
    settle(app, 3);
}

fn key(app: &mut App, k: KeyCode) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(k);
    // One frame: nothing in this bare app clears `just_pressed`, so a second would be a second press.
    settle(app, 1);
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(k);
    keys.clear();
    settle(app, 1);
}

fn menu(app: &App) -> InGameMenu {
    *app.world().resource::<InGameMenu>()
}

fn button(app: &mut App, act: MenuAct) {
    let e = app.world_mut().query::<(Entity, &MenuAct)>().iter(app.world()).find(|(_, a)| **a == act).unwrap_or_else(|| panic!("no {act:?} button")).0;
    click(app.world_mut(), e);
    settle(app, 3);
}

fn tick_digest(app: &App) -> (u64, u64) {
    let link = app.world().resource::<SimLink>();
    (link.curr().tick, link.curr().digest)
}

/// Every (tick, digest) the match shows for `frames` frames.
fn run_recording(app: &mut App, frames: usize, into: &mut BTreeMap<u64, u64>) {
    for _ in 0..frames {
        app.update();
        let (t, d) = tick_digest(app);
        into.insert(t, d);
    }
}

fn menu_roots(app: &mut App) -> usize {
    app.world_mut().query::<&MenuRoot>().iter(app.world()).count()
}

#[test]
fn escape_opens_and_closes_the_menu_and_steps_back_one_page() {
    let mut app = app();
    assert!(!menu(&app).open, "closed before a match");
    start_match(&mut app);
    assert!(!menu(&app).open);
    key(&mut app, KeyCode::Escape);
    assert_eq!(menu(&app), InGameMenu { open: true, page: MenuPage::Main });
    assert_eq!(menu_roots(&mut app), 1);
    button(&mut app, MenuAct::Options);
    assert_eq!(menu(&app).page, MenuPage::Options);
    key(&mut app, KeyCode::Escape);
    assert_eq!(menu(&app), InGameMenu { open: true, page: MenuPage::Main }, "Esc goes back a page");
    key(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open);
    assert_eq!(menu_roots(&mut app), 0);
    // Resume closes it too, and the open request is the HUD button's way in.
    app.world_mut().write_message(OpenInGameMenu);
    settle(&mut app, 2);
    assert!(menu(&app).open);
    button(&mut app, MenuAct::Resume);
    assert!(!menu(&app).open);
    assert_eq!(state(&app), AppState::InGame);
}

/// The menu's key closes an open dropdown list first and leaves the page with the next press; the kit, which
/// gets the same key later in the frame, must not undo that (Space opens a focused, closed list).
#[test]
fn the_menu_key_closes_an_open_options_list_before_it_leaves_the_page() {
    use crate::frontend::screens::view::WindowSizeSelect;
    use crate::ui::theme::{DropdownPopup, KitFocus, kit_click};
    use bevy::input::keyboard::{Key, KeyboardInput};
    for (menu_key, logical) in [
        (KeyCode::Escape, Key::Escape), (KeyCode::KeyL, Key::Character("l".into())), (KeyCode::Space, Key::Space),
    ] {
        let mut app = app();
        start_match(&mut app);
        let mut bindings = app.world_mut().resource_mut::<KeyBindings>();
        // Space is one of the Stop key's defaults.
        bindings.rebind(Action::Stop, KeyCode::KeyS);
        bindings.rebind(Action::GameMenu, menu_key);
        assert!(bindings.conflict().is_none(), "a player can bind {menu_key:?}");
        let press = |app: &mut App| {
            app.world_mut().write_message(KeyboardInput {
                key_code: menu_key,
                logical_key: logical.clone(),
                state: bevy::input::ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            key(app, menu_key);
        };
        press(&mut app);
        app.world_mut().resource_mut::<OptionsTab>().0 = 2;
        button(&mut app, MenuAct::Options);
        let field = app.world_mut().query_filtered::<Entity, With<WindowSizeSelect>>().single(app.world()).unwrap();
        app.world_mut().resource_mut::<KitFocus>().0 = Some(field);
        kit_click(app.world_mut(), field);
        settle(&mut app, 2);
        let lists = |app: &mut App| app.world_mut().query::<&DropdownPopup>().iter(app.world()).count();
        assert_eq!(lists(&mut app), 1);
        let selected = app.world().get::<Dropdown>(field).unwrap().selected;

        press(&mut app);
        assert_eq!(lists(&mut app), 0, "{menu_key:?} closes the list");
        assert!(menu(&app).open && menu(&app).page == MenuPage::Options, "{menu_key:?} keeps the page");
        assert_eq!(app.world().get::<Dropdown>(field).unwrap().selected, selected, "nothing is chosen");
        press(&mut app);
        assert!(menu(&app).open && menu(&app).page == MenuPage::Main, "{menu_key:?} then leaves the page");
    }
}

/// Give the player a selected craft that can move and build a station, and hold the world still.
fn select_a_builder(app: &mut App, profile: sta_content::Profile) -> sta_sim::EntityId {
    use sta_sim::Fixed;
    let fake = app.world().resource::<ScreenData>().content.clone();
    let mut db = sta_content::ContentDb::builder().profile(profile).features(profile.features());
    for weapon in fake.weapons() {
        db = db.weapon(weapon.clone());
    }
    for unit in fake.units() {
        let mut unit = unit.clone();
        if unit.odf == "fx_cruiser" {
            unit.build.list = vec![sta_content::DefRef::new("fx_station")];
        }
        db = db.unit(unit);
    }
    let db = db.build().unwrap();
    let id = sta_sim::EntityId(9000);
    let mut link = app.world_mut().resource_mut::<SimLink>();
    let mut view = (**link.real_curr()).clone();
    view.units.push(sta_sim::view::UnitView {
        id, def: db.key("fx_cruiser").unwrap(), owner: link.player(),
        pos: sta_sim::Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
        hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
        flags: sta_sim::view::UnitFlags::SELECTABLE, progress: None,
    });
    link.feed(std::sync::Arc::new(view));
    app.insert_resource(crate::sim_link::BenchDriven);
    app.insert_resource(crate::sim_link::ContentRes(std::sync::Arc::new(db)));
    app.world_mut().resource_mut::<crate::sim_link::Selection>().0 = vec![id];
    settle(app, 2);
    id
}

#[test]
fn one_escape_opens_the_menu_over_an_armed_command_which_is_still_armed_afterwards() {
    let mut app = app();
    start_match(&mut app);
    select_a_builder(&mut app, sta_content::Profile::Native);
    app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Move);
    settle(&mut app, 2);
    let armed = |app: &App| app.world().resource::<HudState>().targeting == Some(TargetMode::Move);
    assert!(armed(&app), "waiting for a click");
    key(&mut app, KeyCode::Escape);
    assert!(menu(&app).open, "the first press opens the menu");
    assert!(armed(&app));
    // The press that closes the menu does not disarm either.
    key(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open);
    settle(&mut app, 2);
    assert!(armed(&app));
    // Nor does the HUD's menu button, or Resume, whose click is not the command's.
    app.world_mut().write_message(OpenInGameMenu);
    settle(&mut app, 2);
    assert!(menu(&app).open && armed(&app));
    button(&mut app, MenuAct::Resume);
    assert!(!menu(&app).open && armed(&app));
    assert!(app.world().resource::<crate::input::orders::OrderTargets>().0.is_empty(), "nothing was ordered");
}

#[test]
fn one_escape_opens_the_menu_over_a_placement_and_keeps_it() {
    let mut app = app();
    start_match(&mut app);
    let builder = select_a_builder(&mut app, sta_content::Profile::Native);
    let what = app.world().resource::<crate::sim_link::ContentRes>().0.key("fx_station").unwrap();
    let armed = crate::ui::hud::Armed { turns: 1, builder, what, odf: "fx_station".into() };
    app.world_mut().resource_mut::<HudState>().placing = Some(armed.clone());
    settle(&mut app, 2);
    for open in [true, false] {
        key(&mut app, KeyCode::Escape);
        settle(&mut app, 2);
        assert_eq!(menu(&app).open, open);
        assert_eq!(app.world().resource::<HudState>().placing.as_ref(), Some(&armed));
    }
}

/// Points laid with the waypoint key held go out when it is let go, but not when that happens under the menu.
#[test]
fn laid_waypoints_are_dropped_when_the_menu_opens_and_give_no_order_on_return() {
    let at = sta_sim::Vec3::from_f32([500.0, 0.0, 300.0]);
    for patrol in [false, true] {
        let mut app = app();
        start_match(&mut app);
        select_a_builder(&mut app, if patrol { sta_content::Profile::Sta1Classic } else { sta_content::Profile::Native });
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        if patrol {
            app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Patrol);
            app.world_mut().resource_mut::<HudState>().waypoints.push(at);
        } else {
            app.world_mut().resource_mut::<WaypointPath>().points.push((at, false));
        }
        let laid = |app: &App| app.world().resource::<HudState>().waypoints.len() + app.world().resource::<WaypointPath>().points.len();
        settle(&mut app, 2);
        assert_eq!(laid(&app), 1, "kept while the key is held");
        key(&mut app, KeyCode::Escape);
        assert!(menu(&app).open);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Tab);
        settle(&mut app, 1);
        button(&mut app, MenuAct::Resume);
        assert!(!menu(&app).open);
        settle(&mut app, 2);
        assert_eq!(laid(&app), 0);
        // The world is held still, so an order given would still be queued.
        assert!(app.world().resource::<crate::sim_link::CommandQueue>().0.is_empty(), "patrol {patrol}");
        assert_eq!(app.world().resource::<HudState>().targeting, patrol.then_some(TargetMode::Patrol), "still armed");
    }
}

/// A cutscene keeps the key: Esc is its skip, not the menu's.
#[test]
fn escape_in_a_cutscene_does_not_open_the_menu() {
    let mut app = app();
    start_match(&mut app);
    app.insert_resource(crate::ui::presentation::CineractiveState { on: true, ..default() });
    key(&mut app, KeyCode::Escape);
    assert!(app.world().resource::<crate::ui::presentation::CineractiveState>().on, "the press fell into the cutscene");
    assert!(!menu(&app).open);
    // The same press opens the menu once the cutscene is over: nothing else held it back.
    app.world_mut().resource_mut::<crate::ui::presentation::CineractiveState>().on = false;
    key(&mut app, KeyCode::Escape);
    assert!(menu(&app).open);
}

/// Escape leaves a decided match; in a session started from the map editor, where elimination ends nothing,
/// it opens the menu. It must always do one of the two.
#[test]
fn escape_works_after_a_side_is_eliminated_in_a_match_and_in_an_editor_session() {
    menu_key_after_an_elimination(&[Session::Match, Session::TestPlay, Session::Editing]);
}

#[test]
fn a_rebound_menu_key_leaves_a_decided_match() {
    menu_key_after_an_elimination(&[Session::ReboundKey]);
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Session { Match, ReboundKey, TestPlay, Editing }

fn menu_key_after_an_elimination(sessions: &[Session]) {
    for &session in sessions {
        let mut app = app();
        start_match(&mut app);
        // The view below is not replaced by the next tick's.
        app.insert_resource(crate::sim_link::BenchDriven);
        let mut view = (**app.world().resource::<SimLink>().real_curr()).clone();
        let me = app.world().resource::<SimLink>().player();
        for p in view.players.iter_mut().filter(|p| p.id != me) {
            p.eliminated = true;
        }
        assert!(crate::game::verdict(&view, me).is_some());
        app.world_mut().resource_mut::<SimLink>().feed(std::sync::Arc::new(view));
        match session {
            Session::Match => {}
            Session::ReboundKey => app.world_mut().resource_mut::<KeyBindings>().rebind(Action::GameMenu, KeyCode::F9),
            Session::TestPlay => app.insert_resource(crate::editor::AuthoringRun).update(),
            Session::Editing => app.init_resource::<crate::shared::run::EditorOpen>().update(),
        }
        if session == Session::ReboundKey {
            key(&mut app, KeyCode::Escape);
            assert_eq!(state(&app), AppState::InGame, "Esc is no longer the key");
            key(&mut app, KeyCode::F9);
        } else {
            key(&mut app, KeyCode::Escape);
        }
        settle(&mut app, 2);
        if matches!(session, Session::Match | Session::ReboundKey) {
            assert!(!menu(&app).open);
            assert_eq!(state(&app), AppState::FrontEnd, "{session:?}: the menu's key leaves a decided match");
        } else {
            assert!(menu(&app).open, "{session:?}");
            assert_eq!(state(&app), AppState::InGame, "{session:?}");
        }
    }
}

#[test]
fn the_menu_is_not_opened_in_the_front_end_or_by_a_rebound_key() {
    let mut app = app();
    settle(&mut app, 4);
    key(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open, "the front end has its own screens");
    start_match(&mut app);
    app.world_mut().resource_mut::<KeyBindings>().rebind(Action::GameMenu, KeyCode::F9);
    key(&mut app, KeyCode::Escape);
    assert!(!menu(&app).open, "Esc is no longer the key");
    key(&mut app, KeyCode::F9);
    assert!(menu(&app).open);
}

#[test]
fn single_player_pauses_and_resumes_on_the_same_digests() {
    let mut app = app();
    start_match(&mut app);
    // A reference run of the same match, never interrupted.
    let mut reference = BTreeMap::new();
    let mut other = self::app();
    start_match(&mut other);
    run_recording(&mut other, 40, &mut reference);

    let mut seen = BTreeMap::new();
    run_recording(&mut app, 10, &mut seen);
    key(&mut app, KeyCode::Escape);
    assert!(app.world().resource::<AnimClock>().paused());
    let held = tick_digest(&app);
    settle(&mut app, 25);
    assert_eq!(tick_digest(&app), held, "no tick while the menu is open");
    button(&mut app, MenuAct::Resume);
    assert!(!app.world().resource::<AnimClock>().paused());
    run_recording(&mut app, 30, &mut seen);
    assert!(tick_digest(&app).0 > held.0, "the sim runs again");
    // Ticks of the two runs line up by number; every one both saw has the same digest.
    let both: Vec<_> = seen.iter().filter(|(t, _)| reference.contains_key(*t)).collect();
    assert!(both.len() > 20, "{} common ticks", both.len());
    for (t, d) in both {
        assert_eq!(reference[t], *d, "tick {t}");
    }
}

#[test]
fn a_networked_match_is_never_paused() {
    let mut app = app();
    start_match(&mut app);
    app.insert_resource(NetworkedMatch);
    let before = tick_digest(&app).0;
    key(&mut app, KeyCode::Escape);
    assert!(menu(&app).open);
    assert!(!app.world().resource::<AnimClock>().paused());
    settle(&mut app, 10);
    assert!(tick_digest(&app).0 > before, "lockstep goes on behind the menu");
}

#[test]
fn the_pause_key_holds_a_single_player_match_and_continue_resumes_it() {
    let mut app = app();
    start_match(&mut app);
    key(&mut app, KeyCode::Pause);
    assert!(app.world().resource::<PlayerPause>().0);
    assert!(app.world().resource::<AnimClock>().paused());
    let held = tick_digest(&app);
    settle(&mut app, 20);
    assert_eq!(tick_digest(&app), held, "no tick while paused");
    let ok = app.world_mut().query_filtered::<Entity, With<crate::ui::pause_box::UnpauseButton>>().iter(app.world()).next();
    // The box needs the theme; without one the key toggles back.
    match ok {
        Some(e) => {
            click(app.world_mut(), e);
            settle(&mut app, 3);
        }
        None => key(&mut app, KeyCode::Pause),
    }
    assert!(!app.world().resource::<PlayerPause>().0);
    assert!(!app.world().resource::<AnimClock>().paused());
    settle(&mut app, 10);
    assert!(tick_digest(&app).0 > held.0, "the sim runs again");
    // Networked: the key does nothing.
    app.insert_resource(NetworkedMatch);
    key(&mut app, KeyCode::Pause);
    assert!(!app.world().resource::<PlayerPause>().0);
}

#[test]
fn the_options_panel_changes_a_volume_and_the_settings_store_saves_it() {
    use crate::frontend::screens::stock::controls::{BindingField, ControlsAct, ControlsDraft};
    use crate::ui::theme::TextField;
    let dir = crate::frontend::campaign::tests::temp_dir("ingame-menu-settings");
    let path = dir.join(crate::ui::settings::FILE_NAME);
    let mut app = app();
    app.add_plugins(crate::ui::settings::SettingsPlugin { path: Some(path.clone()), install_root: None, lcars_forced: false, intro_forced: false });
    app.world_mut().resource_mut::<crate::ui::settings::SettingsStore>().delay = 0.0;
    app.init_resource::<crate::audio::Volumes>();
    start_match(&mut app);
    key(&mut app, KeyCode::Escape);
    button(&mut app, MenuAct::Options);
    let slider = app.world_mut().query::<(Entity, &crate::frontend::screens::view::SettingSlider)>().iter(app.world()).find(|(_, k)| k.0 == SettingKey::MusicVolume).map(|(e, _)| e).expect("the panel has the music slider");
    app.world_mut().write_message(crate::ui::theme::SliderChanged { entity: slider, value: 12.0 });
    settle(&mut app, 4);
    assert_eq!(app.world().resource::<Settings>().music, 12.0);
    assert!((app.world().resource::<crate::audio::Volumes>().music - 0.12).abs() < 1e-6, "the slider reaches the mixer's volume");
    let text = std::fs::read_to_string(&path).expect("the settings file was written");
    let (stored, warnings) = crate::ui::settings::Stored::parse(&text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(stored.settings.music, 12.0, "{text}");
    assert_eq!(stored.bindings.keys(Action::GameMenu), [KeyCode::Escape]);
    let control_button = |app: &mut App, want| app.world_mut().query::<(Entity, &ControlsAct)>().iter(app.world()).find(|(_, a)| **a == want).unwrap().0;
    let field = |app: &mut App, action| app.world_mut().query::<(Entity, &BindingField)>().iter(app.world()).find(|(_, f)| f.0 == action).unwrap().0;
    for _ in 0..3 {
        let next = control_button(&mut app, ControlsAct::Next);
        click(app.world_mut(), next);
        settle(&mut app, 2);
    }
    let game_menu = field(&mut app, Action::GameMenu);
    app.world_mut().get_mut::<TextField>(game_menu).unwrap().text = "KeyL".into();
    let apply = control_button(&mut app, ControlsAct::Apply);
    click(app.world_mut(), apply);
    settle(&mut app, 4);
    let (saved, warnings) = crate::ui::settings::Stored::parse(&std::fs::read_to_string(&path).unwrap());
    assert!(warnings.is_empty());
    assert_eq!(saved.bindings.keys(Action::GameMenu), [KeyCode::KeyL]);
    assert_eq!(saved.settings.music, 12.0);
    let applied_text = std::fs::read_to_string(&path).unwrap();

    let game_menu = field(&mut app, Action::GameMenu);
    app.world_mut().get_mut::<TextField>(game_menu).unwrap().text = "KeyR, NotAKey".into();
    let apply = control_button(&mut app, ControlsAct::Apply);
    click(app.world_mut(), apply);
    settle(&mut app, 4);
    assert_eq!(app.world().resource::<KeyBindings>().keys(Action::GameMenu), [KeyCode::KeyL]);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), applied_text, "invalid Apply must not rewrite settings");
    assert!(app.world().resource::<ControlsDraft>().error.as_ref().unwrap().contains("NotAKey"));

    let reset = control_button(&mut app, ControlsAct::Reset);
    click(app.world_mut(), reset);
    settle(&mut app, 2);
    button(&mut app, MenuAct::Back);
    assert_eq!(app.world().resource::<KeyBindings>().keys(Action::GameMenu), [KeyCode::KeyL]);
    button(&mut app, MenuAct::Options);
    assert_eq!(app.world().resource::<ControlsDraft>().text[Action::ALL.iter().position(|a| *a == Action::GameMenu).unwrap()], "KeyL");
    let reset = control_button(&mut app, ControlsAct::Reset);
    click(app.world_mut(), reset);
    settle(&mut app, 2);
    let apply = control_button(&mut app, ControlsAct::Apply);
    click(app.world_mut(), apply);
    settle(&mut app, 4);
    let (saved, warnings) = crate::ui::settings::Stored::parse(&std::fs::read_to_string(&path).unwrap());
    assert!(warnings.is_empty());
    assert_eq!(saved.bindings.keys(Action::GameMenu), [KeyCode::Escape]);
    assert_eq!(saved.settings.music, 12.0);
    let _ = std::fs::remove_dir_all(dir);
}

/// Match-scoped things a test can plant: a map entity, a unit entity and a sim id's entity.
fn plant(app: &mut App) {
    let e = app.world_mut().spawn(crate::map::MatchEntity).id();
    let u = app.world_mut().spawn(crate::render::units::FromView).id();
    app.world_mut().resource_mut::<crate::sim_link::SimEntities>().0.insert(sta_sim::EntityId(9999), u);
    let _ = e;
    app.world_mut().resource_mut::<crate::input::select::ControlGroups>().groups[0] = vec![sta_sim::EntityId(1)];
    app.world_mut().resource_mut::<crate::input::orders::OrderTargets>().0.insert(sta_sim::EntityId(1), sta_sim::Vec3::from_f32([0.0; 3]));
}

fn match_scoped(app: &mut App) -> usize {
    let w = app.world_mut();
    w.query::<&crate::map::MatchEntity>().iter(w).count()
        + w.query::<&crate::render::units::FromView>().iter(w).filter(|_| w.get_resource::<MenuScene>().is_none()).count()
        + w.query::<&MenuRoot>().iter(w).count()
}

#[test]
fn exit_to_the_main_menu_leaves_nothing_of_the_match_and_the_next_match_is_a_fresh_one() {
    let mut app = app();
    start_match(&mut app);
    let mut first = BTreeMap::new();
    run_recording(&mut app, 30, &mut first);
    plant(&mut app);
    assert!(match_scoped(&mut app) >= 2);
    key(&mut app, KeyCode::Escape);
    button(&mut app, MenuAct::AskExit);
    assert_eq!(menu(&app).page, MenuPage::ConfirmExit);
    assert_eq!(state(&app), AppState::InGame, "asks first");
    button(&mut app, MenuAct::Confirm);
    settle(&mut app, 4);
    assert_eq!(state(&app), AppState::FrontEnd);
    assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Main);
    // Everything of the match is gone.
    assert_eq!(menu(&app), InGameMenu::default());
    assert!(!app.world().resource::<AnimClock>().paused());
    assert_eq!(app.world_mut().query::<&crate::map::MatchEntity>().iter(app.world()).count(), 0);
    assert!(!app.world().resource::<crate::sim_link::SimEntities>().0.contains_key(&sta_sim::EntityId(9999)));
    assert_eq!(menu_roots(&mut app), 0);
    assert!(app.world().resource::<crate::input::select::ControlGroups>().groups.iter().all(Vec::is_empty));
    assert!(app.world().resource::<crate::input::orders::OrderTargets>().0.is_empty());
    assert!(!app.world().contains_resource::<ActiveMatch>());
    assert!(!app.world().contains_resource::<ActiveMatch>());
    assert!(app.world().resource::<crate::sim_link::Selection>().0.is_empty());
    assert!(app.world().contains_resource::<MenuScene>(), "the menu scene is back");

    // A second match: the first ticks have the digests of the first one (a fresh run's).
    start_match(&mut app);
    assert!(!menu(&app).open);
    let mut second = BTreeMap::new();
    run_recording(&mut app, 30, &mut second);
    let common: Vec<_> = second.iter().filter(|(t, _)| first.contains_key(*t)).collect();
    assert!(common.len() > 20, "{} common ticks", common.len());
    for (t, d) in common {
        assert_eq!(first[t], *d, "tick {t} differs from the first match's");
    }
    // The menu works in the second match.
    key(&mut app, KeyCode::Escape);
    assert!(menu(&app).open);
}

#[test]
fn quit_to_desktop_asks_and_then_exits_the_app() {
    let mut app = app();
    start_match(&mut app);
    key(&mut app, KeyCode::Escape);
    button(&mut app, MenuAct::AskQuit);
    assert_eq!(menu(&app).page, MenuPage::ConfirmQuit);
    key(&mut app, KeyCode::Escape);
    assert_eq!(menu(&app).page, MenuPage::Main, "Esc on a question is No");
    button(&mut app, MenuAct::AskQuit);
    #[derive(Resource, Default)]
    struct Exits(usize);
    app.init_resource::<Exits>().add_systems(Last, |mut e: ResMut<Exits>, mut m: MessageReader<AppExit>| e.0 += m.read().count());
    button(&mut app, MenuAct::Confirm);
    assert_eq!(app.world().resource::<Exits>().0, 1, "AppExit was written once");
    assert_eq!(state(&app), AppState::InGame, "quitting does not leave the match first");
}

#[test]
fn switching_mod_after_exiting_a_match_and_starting_another_works() {
    use crate::frontend::screens::ModChosen;
    let mut app = app();
    start_match(&mut app);
    key(&mut app, KeyCode::Escape);
    button(&mut app, MenuAct::AskExit);
    button(&mut app, MenuAct::Confirm);
    settle(&mut app, 4);
    assert_eq!(state(&app), AppState::FrontEnd);
    // The choice of a mod, as the screen writes it; without a `FlowConfig` the remount waits, which
    // must not take any system of the menu down.
    app.world_mut().write_message(ModChosen(None));
    settle(&mut app, 4);
    start_match(&mut app);
    key(&mut app, KeyCode::Escape);
    assert!(menu(&app).open);
    button(&mut app, MenuAct::Resume);
    assert!(!menu(&app).open);
}

// ---------------------------------------------------------------------------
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
    use crate::frontend::screens::stock::layout::fit_box;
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
    use crate::frontend::screens::{WindowSize, view::{SettingToggle, WindowSizeSelect}};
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
    assert!(!app.is_plugin_added::<ScreensPlugin>());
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
    use crate::frontend::screens::stock::controls::{BindingField, ControlsAct, ControlsDraft};
    use crate::ui::theme::TextField;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    configure_sets(&mut app);
    app.insert_state(AppState::InGame).add_plugins(InGameMenuPlugin);
    *app.world_mut().resource_mut::<InGameMenu>() = InGameMenu { open: true, page: MenuPage::Options };
    app.world_mut().resource_mut::<OptionsTab>().0 = 3;
    settle(&mut app, 4);
    assert!(!app.is_plugin_added::<ScreensPlugin>());
    assert_eq!(app.world().resource::<ControlsDraft>().text.len(), Action::ALL.len());
    let act = |app: &mut App, want| app.world_mut().query::<(Entity, &ControlsAct)>().iter(app.world()).find(|(_, a)| **a == want).unwrap().0;
    for _ in 0..3 {
        let next = act(&mut app, ControlsAct::Next);
        click(app.world_mut(), next);
        settle(&mut app, 2);
    }
    let field = app.world_mut().query::<(Entity, &BindingField)>().iter(app.world()).find(|(_, f)| f.0 == Action::GameMenu).unwrap().0;
    app.world_mut().get_mut::<TextField>(field).unwrap().text = "KeyL".into();
    let apply = act(&mut app, ControlsAct::Apply);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyL);
    click(app.world_mut(), apply);
    app.update();
    assert_eq!(app.world().resource::<KeyBindings>().keys(Action::GameMenu), [KeyCode::KeyL]);
    assert_eq!(menu(&app).page, MenuPage::Options, "new binding must not fire in the Apply frame");
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
    let reset = act(&mut app, ControlsAct::Reset);
    app.world_mut().resource_mut::<Settings>().music = 13.0;
    click(app.world_mut(), reset);
    settle(&mut app, 2);
    assert_eq!(app.world().resource::<KeyBindings>().keys(Action::GameMenu), [KeyCode::KeyL]);
    assert_eq!(app.world().resource::<ControlsDraft>().text[Action::ALL.iter().position(|a| *a == Action::GameMenu).unwrap()], "Escape");
    let apply = act(&mut app, ControlsAct::Apply);
    click(app.world_mut(), apply);
    settle(&mut app, 2);
    assert_eq!(app.world().resource::<KeyBindings>().keys(Action::GameMenu), [KeyCode::Escape]);
    assert_eq!(app.world().resource::<Settings>().music, 13.0);
}

/// The stock button panel's second row can be hidden with its "more" button; Esc (the menu key) opens
/// the menu all the same, so the player never loses it.
#[test]
fn escape_opens_the_menu_while_the_button_panels_second_row_is_hidden() {
    let mut app = app();
    start_match(&mut app);
    app.world_mut().resource_mut::<crate::ui::hud::stock::buttons::ShowMore>().0 = false;
    settle(&mut app, 2);
    key(&mut app, KeyCode::Escape);
    assert_eq!(menu(&app), InGameMenu { open: true, page: MenuPage::Main });
}

/// The second row starts hidden at each match (stated by a player).
#[test]
fn a_new_match_hides_the_second_row_again() {
    let mut app = app();
    start_match(&mut app);
    assert!(!app.world().resource::<crate::ui::hud::stock::buttons::ShowMore>().0, "hidden at the first match");
    app.world_mut().resource_mut::<crate::ui::hud::stock::buttons::ShowMore>().0 = true;
    // What entering the loading state of a match runs.
    app.world_mut().run_schedule(OnEnter(AppState::Loading));
    assert!(!app.world().resource::<crate::ui::hud::stock::buttons::ShowMore>().0, "hidden again after a new match loads");
}

#[test]
fn armada_one_mission_pause_menu_opens_objectives_and_skirmish_or_other_profiles_hide_it() {
    use crate::game::mission_host::MissionRun;
    use crate::ui::presentation::ObjectivesView;
    use crate::ui::profile::UiProfile;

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
    app.insert_resource(MissionRun {
        campaign: "test".into(),
        mission: 0,
        began: true,
        outcome: None,
        close_at: None,
        leaving: false,
        errors_seen: 0,
        blocked: None,
    });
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

#[test]
fn fleet_ops_in_game_menu_and_warning_confirm_stay_inside_4x3_frame() {
    use crate::ui::profile::UiProfile;
    use crate::ui::sprite_font::SpriteTextStyle;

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
