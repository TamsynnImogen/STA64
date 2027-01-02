//! The front-end screens (UI-07): main, single player, game setup (Instant
//! Action) with map select, settings and mod select, in the LCARS kit
//! (UI-03), laid out as Refit's `ui/MENUS.md` lists them.
//!
//! - **State.** [`Screen`] is the screen shown while `AppState::FrontEnd`;
//!   set `NextState<Screen>` to go to one. Each screen's widgets are spawned
//!   when it is entered and again when what it shows changes.
//! - **In.** [`ScreenData`] (content, maps, mods) is the host's to insert;
//!   [`SetupDraft`], [`Settings`], [`SelectedMod`] and [`Browse`] are the
//!   player's choices, kept here.
//! - **Out.** Launch writes [`StartGame`] with a [`GameSetup`]; Use mod writes
//!   [`ModChosen`]; Exit writes `AppExit`. INT-M4 connects the first two to the
//!   match start and the remount. Nothing here changes `AppState`.
//! - **Camera.** The plugin spawns a 2D camera unless [`ScreensConfig::own_camera`]
//!   is off (the menu scene, UI-06, has the camera then).

#![expect(dead_code, reason = "module-wide for now: this module has items no non-test code uses yet; they are to be removed or given their own expect, item by item")]
#![allow(unused_imports)]

use bevy::ecs::schedule::SystemCondition;
use bevy::prelude::*;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::window::PrimaryWindow;
use sta_sim::setup::GameSetup;

use super::match_options;

mod data;
mod mod_actions;
mod mod_manager;
mod mod_pictures;
pub mod frame;
pub(crate) mod preview;
mod presets;
pub mod stock;
#[cfg(test)]
mod tests;
pub(crate) mod view;

use crate::frontend::lobby::MpAct;
pub use crate::frontend::lobby::{LobbyPlugin, MpFields, Multiplayer, NetGameReady, NetLaunch};
pub use data::{
    ActiveMod, Browse, MAX_SEATS, MapEntry, ModEntry, ModLaunchOptions, SKIRMISH_AI, ScreenData, Seat, SeatControl,
    SelectedMod, SetupDraft, SetupFog,
};
#[cfg(test)]
use crate::shared::settings::{SettingKey, WindowSize};
use crate::shared::settings::Settings;
pub use view::{Act, ScreenRoot};
use crate::ui::options::OptionsPage;
use crate::ui::shell_layout::ScreensCamera;

use crate::app::{AppState, GameSet};
use crate::ui::theme::{ButtonClicked, CheckboxChanged, DropdownChanged, ListSelected, SliderChanged, ThemePlugin, ToggleChanged};
use crate::ui::options::{SettingsControlsPlugin, on_settings, read_graphics_info};
use view::{EditorMapList, MapList, ModList, ScrollBox};

/// The screen shown in `AppState::FrontEnd`.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Screen {
    #[default]
    Main,
    SinglePlayer,
    /// Game setup, as Instant Action opens it.
    Setup,
    /// Instant Action match options.
    Advanced,
    MapSelect,
    /// Pick an installed BZN/SOL to open in the map editor.
    MapEditorPicker,
    Settings,
    SettingsPage(OptionsPage),
    ModSelect,
    /// A campaign's mission list (UI-25, `frontend::campaign`).
    Missions,
    /// A mission's briefing (UI-25).
    Briefing,
    /// What follows a mission (UI-25).
    Debrief,
    /// The player's name and the relay (UI-11, `frontend::lobby`).
    Multiplayer,
    /// Open a room (UI-11).
    HostGame,
    /// Join a room by its code (UI-11).
    JoinGame,
    /// The room: seat table, chat, launch (UI-11).
    Lobby,
}

/// The screen map select returns to: Game Setup for Instant Action, the lobby for a host
/// choosing the room's map (UI-11).
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapReturn(pub Screen);

impl Default for MapReturn {
    fn default() -> Self {
        MapReturn(Screen::Setup)
    }
}

/// Where the open list (map or mod select) is scrolled, in logical pixels.
/// Kept here because the screen is drawn again whenever the pick changes.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct ListScroll {
    pub offset: f32,
    /// The box's height as last laid out; 0 before the first layout.
    pub view_h: f32,
    /// Bring the picked row into view once the box has a size.
    pub pending: bool,
}

/// VFS paths for the editor picker, separate from playable `ScreenData::maps`.
#[derive(Resource, Debug, Clone, Default)]
pub(crate) struct EditorMapPicker {
    pub maps: Vec<String>,
    pub selected: usize,
}

/// The scroll offset that shows row `index` (of `count`, `row_h` tall each) in
/// a box `view_h` tall, moving `offset` as little as possible.
pub fn reveal(offset: f32, index: usize, count: usize, row_h: f32, view_h: f32) -> f32 {
    let top = index as f32 * row_h;
    let mut o = offset;
    if top < o {
        o = top;
    } else if top + row_h > o + view_h {
        o = top + row_h - view_h;
    }
    o.clamp(0.0, (count as f32 * row_h - view_h).max(0.0))
}

/// A game setup column that a click steps through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Col {
    Control,
    Race,
    Team,
}

/// Launch was pressed: start a match from this setup. INT-M4 connects it to
/// INT-M3's match start (loading screen, then `AppState::InGame`).
#[derive(Message, Debug, Clone)]
pub struct StartGame(pub GameSetup, pub crate::clock::MatchSpeed, pub Option<crate::shared::team_colours::TeamColours>, pub SetupFog, pub Option<sta_sim::PlayerId>);

/// Use mod was pressed: `Some(folder)` for a mod, `None` for the base game.
/// The host remounts the install with it (`Vfs::mount_install`'s `active_mod`).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct ModChosen(pub Option<String>);

/// How the plugin sits in the host.
#[derive(Resource, Debug, Clone)]
pub struct ScreensConfig {
    /// Stock arrangement (UI-22, default) or UI-07's plain layouts.
    pub layout: stock::ScreenLayout,
    /// Spawn a 2D camera while in the front end.
    pub own_camera: bool,
    /// Scale the UI to the primary window (`UiScale` = height / 1080).
    pub fit_scale: bool,
    /// The screen shown when the front end is entered.
    pub start: Screen,
}

impl Default for ScreensConfig {
    fn default() -> Self {
        ScreensConfig { layout: stock::ScreenLayout::Stock, own_camera: true, fit_scale: true, start: Screen::Main }
    }
}

pub struct ScreensPlugin;

impl Plugin for ScreensPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ThemePlugin>() {
            app.add_plugins(ThemePlugin);
        }
        if !app.world().contains_resource::<ScreenData>() {
            let empty = sta_content::ContentDb::builder().build().expect("empty content");
            app.insert_resource(ScreenData { content: std::sync::Arc::new(empty), races: std::sync::Arc::new(sta_content::Races::default()), colours: Default::default(), show_officer_limit: true, show_warp: true, show_map_depth: true, cinematic_window: false, single_player: true, maps: Vec::new(), mods: Vec::new(), base_name: None, base_version: None });
        }
        if !app.world().contains_resource::<State<AppState>>() {
            app.init_state::<AppState>();
        }
        if !app.is_plugin_added::<SettingsControlsPlugin>() {
            app.add_plugins(SettingsControlsPlugin);
        }
        app.add_systems(Update, mod_actions::on_external_actions.in_set(GameSet::Ui)
            // A key's click reaches it in the next frame, as the row it was made on.
            .before_weak(on_keys).run_if(in_state(AppState::FrontEnd)));
        app.init_state::<Screen>()
            .init_resource::<ScreensConfig>()
            .init_resource::<Settings>()
            .init_resource::<crate::ui::profile::UiPreference>()
            .init_resource::<preview::PreviewCache>()
            .init_resource::<SelectedMod>()
            .init_resource::<ActiveMod>()
            .init_resource::<Browse>()
            .init_resource::<ModLaunchOptions>()
            .init_resource::<MapReturn>()
            .init_resource::<ListScroll>()
            .init_resource::<EditorMapPicker>()
            .init_resource::<crate::ui::shell_layout::StockBox>()
            .init_resource::<stock::Refocus>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<MouseWheel>()
            .add_message::<StartGame>()
            .add_message::<ModChosen>()
            .add_message::<crate::frontend::campaign::StartMission>()
            .add_plugins(crate::frontend::lobby::LobbyPlugin)
            .add_systems(Startup, make_draft)
            .add_systems(OnEnter(AppState::FrontEnd), enter_front_end)
            .add_systems(OnEnter(Screen::SettingsPage(OptionsPage::Controls)), stock::open_controls)
            .add_systems(OnExit(Screen::SettingsPage(OptionsPage::Controls)), stock::close_controls)
            .add_systems(Update, stock::offer_graphics_switches.before(read_graphics_info))
            .add_systems(OnEnter(Screen::MapSelect), open_list)
            .add_systems(OnEnter(Screen::ModSelect), open_list)
            .add_message::<crate::editor::OpenMap>()
            .add_systems(OnEnter(Screen::MapEditorPicker), (open_list, load_editor_maps).chain())
            .add_systems(
                Update,
                (fit_scale, crate::ui::shell_layout::track_box, follow_data, on_keys, on_wheel, track_scroll, on_buttons, on_lists, crate::frontend::campaign::on_buttons, stock::on_dropdowns, stock::on_depth_slider, rebuild, crate::frontend::campaign::rebuild.before(crate::ui::theme::KitSet), stock::restore_focus, (crate::frontend::lobby::drive, crate::frontend::lobby::on_buttons, crate::frontend::lobby::on_dropdowns, crate::frontend::lobby::on_text, crate::frontend::lobby::sync_map, crate::frontend::lobby::rebuild.before(crate::ui::theme::KitSet), 
                    // A field gets its focus back after the kit handled this frame's keys.
                    crate::frontend::lobby::restore_focus.after_weak(crate::ui::theme::KitSet)).chain())
                    .chain()
                    .in_set(GameSet::Ui)
                    .after(crate::ui::profile::ProfileSync)
                    .after(on_settings)
                    .run_if(in_state(AppState::FrontEnd)),
            )
            .add_systems(Update, stock::fit_captions
                .in_set(GameSet::Ui)
                .after(rebuild)
                .run_if(in_state(AppState::FrontEnd)))
            .add_systems(Update, stock::paint_main_menu
                .in_set(GameSet::Ui)
                .after(rebuild)
                .after(crate::ui::theme::WidgetPaint)
                .after(crate::ui::theme::KitSet)
                .run_if(in_state(AppState::FrontEnd)))
            .init_resource::<crate::ui::shell_art::ShellArt>()
            .init_resource::<crate::frontend::shell_art::A2HoverBikState>()
            .init_resource::<crate::frontend::shell_art::ShellIdleBikState>()
            .init_resource::<crate::frontend::shell_art::A2MainFlareState>()
            .add_systems(Update, (crate::frontend::shell_art::load_art, crate::frontend::shell_art::sync_dropdown_skins)
                .chain()
                .in_set(GameSet::Ui)
                .after(rebuild)
                .before(crate::ui::theme::KitSet)
                .run_if(in_state(AppState::FrontEnd)))
            .add_systems(Update, (crate::frontend::shell_art::sync_backdrop, crate::frontend::shell_art::fit_backdrops, crate::frontend::shell_art::sync_advanced_backdrop, crate::frontend::shell_art::sync_mission_backdrop, crate::frontend::shell_art::sync_a2_main_cluster, crate::frontend::shell_art::sync_a2_single_overlays, crate::frontend::shell_art::sync_idle_biks, // After media has drawn the frame and reported a play's end, so the strip is hidden in the
                    // frame the ended movie's picture went dark.
                    crate::frontend::shell_art::play_a2_main_flare.after(crate::media::drive), crate::frontend::shell_art::sync_a2_hover_biks, crate::frontend::shell_art::paint_buttons, crate::frontend::shell_art::sync_options_sliders)
                .chain()
                .in_set(GameSet::Ui)
                .after(rebuild)
                .after(crate::frontend::campaign::rebuild)
                .after(crate::frontend::lobby::rebuild)
                .after(stock::paint_main_menu)
                .run_if(in_state(AppState::FrontEnd)))
            .add_systems(Update, crate::frontend::shell_art::paint_sprite_buttons
                .in_set(GameSet::Ui)
                .after(crate::ui::theme::KitSet)
                .after(crate::frontend::campaign::rebuild)
                .after(rebuild)
                .run_if(in_state(AppState::FrontEnd)))
            .add_systems(OnExit(AppState::FrontEnd), (crate::frontend::shell_art::stop_a2_hover_biks, crate::frontend::shell_art::stop_idle_biks))
            .add_systems(Update, stock::a2_options::play_sound_preview
                .in_set(GameSet::Ui)
                .after(crate::ui::theme::KitSet)
                .run_if(in_state(Screen::SettingsPage(OptionsPage::Sound))))
            .add_systems(Update, preview::sync_preview
                .in_set(GameSet::Ui)
                .after(rebuild)
                .run_if(in_state(AppState::FrontEnd)))
            .add_systems(Update, mod_pictures::show_mod_pictures
                .in_set(GameSet::Ui)
                .after(rebuild)
                .run_if(in_state(AppState::FrontEnd)));
    }
}

fn make_draft(mut commands: Commands, data: Res<ScreenData>, draft: Option<Res<SetupDraft>>) {
    if draft.is_none() {
        commands.insert_resource(SetupDraft::new(&data));
    }
}

pub(crate) fn enter_front_end(mut commands: Commands, config: Res<ScreensConfig>, theme: Res<crate::ui::theme::Theme>, mut next: ResMut<NextState<Screen>>) {
    next.set(config.start);
    if config.own_camera {
        commands.spawn((Camera2d, Camera { clear_color: ClearColorConfig::Custom(theme.panel), ..default() }, DespawnOnExit(AppState::FrontEnd)));
    }
}

fn fit_scale(config: Res<ScreensConfig>, window: Query<&Window, With<PrimaryWindow>>, scale: Option<ResMut<UiScale>>) {
    let (true, Ok(w), Some(mut scale)) = (config.fit_scale, window.single(), scale) else { return };
    let want = w.height() / 1080.0;
    if (scale.0 - want).abs() > 1e-4 {
        scale.0 = want;
    }
}

/// New maps from the host: keep the draft inside them.
fn follow_data(data: Res<ScreenData>, draft: Option<ResMut<SetupDraft>>, mut browse: ResMut<Browse>, mut first: Local<bool>) {
    if !std::mem::replace(&mut *first, true) || !data.is_changed() {
        return;
    }
    if let Some(mut draft) = draft {
        let map = draft.map;
        draft.set_map(&data, map);
    }
    browse.map = browse.map.min(data.maps.len().saturating_sub(1));
    browse.mod_row = browse.mod_row.min(data.mods.len());
}

/// A list opens at the top, then moves to show the pick.
fn open_list(mut scroll: ResMut<ListScroll>) {
    scroll.offset = 0.0;
    scroll.pending = true;
}

fn load_editor_maps(mounted: Option<Res<crate::shared::mounted::Mounted>>, mut picker: ResMut<EditorMapPicker>) {
    let mut maps = mounted.map_or_else(Vec::new, |mounted| {
        mounted.0.list("bzn").into_iter()
            .filter(|path| path.ends_with(".bzn") || path.ends_with(".sol"))
            .collect()
    });
    maps.extend(crate::editor::saved_map_paths());
    maps.sort();
    maps.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    picker.maps = maps;
    picker.selected = picker.selected.min(picker.maps.len().saturating_sub(1));
}

/// Keys in the lists: Up, Down, PageUp, PageDown, Home and End move the pick
/// and keep it in view; Enter takes it; Esc leaves without taking it. They
/// press the screen's own buttons, so a key does what the click does.
#[allow(clippy::too_many_arguments)]
fn on_keys(
    focus: Option<Res<crate::ui::theme::KitFocus>>,
    new_fields: Query<(), With<view::NewMapField>>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    boxes: Query<&ScrollBox>,
    acts: Query<(Entity, &Act)>,
    room_acts: Query<(Entity, &MpAct)>,
    lists: Query<&crate::ui::theme::Dropdown>,
    mut browse: ResMut<Browse>,
    mut editor_picker: ResMut<EditorMapPicker>,
    mut scroll: ResMut<ListScroll>,
    mut clicks: MessageWriter<ButtonClicked>,
) {
    // An open dropdown list takes the keys; its Escape closes the list, not the screen.
    if lists.iter().any(|list| list.open) {
        return;
    }
    if *screen.get() == Screen::Lobby {
        // The options' dialog over the room; the room itself keeps Escape for its fields.
        if keys.just_pressed(KeyCode::Escape)
            && let Some((e, _)) = room_acts.iter().find(|(_, act)| **act == MpAct::Option(Act::CloseAdvanced(false)))
        {
            clicks.write(ButtonClicked(e));
        }
        return;
    }
    if *screen.get() == Screen::Advanced {
        if keys.just_pressed(KeyCode::Escape)
            && let Some((e, _)) = acts.iter().find(|(_, act)| **act == Act::CloseAdvanced(false))
        {
            clicks.write(ButtonClicked(e));
        }
        return;
    }
    if matches!(screen.get(), Screen::Settings | Screen::SettingsPage(_)) {
        let back = if matches!(screen.get(), Screen::SettingsPage(_)) { Screen::Settings } else { Screen::Main };
        if keys.just_pressed(KeyCode::Escape)
            && let Some((entity, _)) = acts.iter().find(|(_, act)| **act == Act::Goto(back))
        {
            clicks.write(ButtonClicked(entity));
        }
        return;
    }
    if focus.and_then(|f| f.0).is_some_and(|e| new_fields.contains(e)) && !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    let (take, back) = match screen.get() {
        Screen::MapSelect => (Act::TakeMap, Act::Goto(Screen::Setup)),
        Screen::MapEditorPicker => (Act::OpenEditorMap, Act::Goto(Screen::Main)),
        Screen::ModSelect => (Act::UseMod, Act::Goto(Screen::Main)),
        _ => return,
    };
    let press = |want: Act| acts.iter().find(|(_, a)| **a == want).map(|(e, _)| e);
    if keys.just_pressed(KeyCode::Escape) {
        if let Some(e) = press(back) {
            clicks.write(ButtonClicked(e));
        }
        return;
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        if let Some(e) = press(take) {
            clicks.write(ButtonClicked(e));
        }
        return;
    }
    let Ok(b) = boxes.single() else { return };
    if b.count == 0 {
        return;
    }
    let page = if scroll.view_h > 0.0 { (scroll.view_h / b.row_h).floor().max(1.0) as usize } else { 10 };
    let last = b.count - 1;
    let cur = b.selected.unwrap_or(0).min(last);
    let want = if keys.just_pressed(KeyCode::ArrowDown) {
        (cur + 1).min(last)
    } else if keys.just_pressed(KeyCode::ArrowUp) {
        cur.saturating_sub(1)
    } else if keys.just_pressed(KeyCode::PageDown) {
        (cur + page).min(last)
    } else if keys.just_pressed(KeyCode::PageUp) {
        cur.saturating_sub(page)
    } else if keys.just_pressed(KeyCode::Home) {
        0
    } else if keys.just_pressed(KeyCode::End) {
        last
    } else {
        return;
    };
    let row = match screen.get() {
        Screen::MapSelect => &mut browse.map,
        Screen::MapEditorPicker => &mut editor_picker.selected,
        _ => &mut browse.mod_row,
    };
    if *row != want || b.selected.is_none() {
        *row = want;
    }
    if scroll.view_h > 0.0 {
        scroll.offset = reveal(scroll.offset, want, b.count, b.row_h, scroll.view_h);
    } else {
        scroll.pending = true;
    }
}

/// The mouse wheel scrolls the open list.
fn on_wheel(mut wheel: MessageReader<MouseWheel>, boxes: Query<&ScrollBox>, mut scroll: ResMut<ListScroll>) {
    let Ok(b) = boxes.single() else {
        wheel.clear();
        return;
    };
    for w in wheel.read() {
        let dy = match w.unit {
            MouseScrollUnit::Line => w.y * b.row_h * 3.0,
            MouseScrollUnit::Pixel => w.y,
        };
        let max = (b.count as f32 * b.row_h - scroll.view_h).max(0.0);
        scroll.offset = (scroll.offset - dy).clamp(0.0, max);
    }
}

/// Keep the box's scroll and [`ListScroll`] in step: the offset goes to the
/// box, and the box's laid-out height comes back.
fn track_scroll(mut boxes: Query<(&ScrollBox, &ComputedNode, &mut ScrollPosition)>, mut scroll: ResMut<ListScroll>) {
    let Ok((b, node, mut pos)) = boxes.single_mut() else { return };
    let view_h = node.size.y * node.inverse_scale_factor;
    if view_h > 0.0 && (scroll.view_h - view_h).abs() > 0.01 {
        scroll.view_h = view_h;
    }
    if scroll.pending && view_h > 0.0 {
        scroll.pending = false;
        if let Some(i) = b.selected {
            scroll.offset = reveal(scroll.offset, i, b.count, b.row_h, view_h);
        }
    }
    if (pos.0.y - scroll.offset).abs() > 0.01 {
        // The wheel and keys write `offset`.
        pos.0.y = scroll.offset;
    }
}

pub(crate) fn menu_random() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos() as u64);
    crate::clock::splitmix64(now)
}

type EditorPickerInputs<'w, 's> = (
    MessageWriter<'w, crate::editor::OpenMap>, Res<'w, EditorMapPicker>, Option<Res<'w, crate::shared::mounted::Mounted>>,
    Query<'w, 's, (&'static view::NewMapField, &'static crate::ui::theme::TextField)>,
);

#[allow(clippy::too_many_arguments)]
pub(crate) fn on_buttons(
    mut clicks: MessageReader<ButtonClicked>,
    acts: Query<&Act>,
    mut next: ResMut<NextState<Screen>>,
    mut data: ResMut<ScreenData>,
    draft: Option<ResMut<SetupDraft>>,
    mut browse: ResMut<Browse>,
    mut selected: ResMut<SelectedMod>,
    mut start: MessageWriter<StartGame>,
    mut chosen: MessageWriter<ModChosen>,
    mut exit: MessageWriter<AppExit>,
    screen: Res<State<Screen>>,
    mut map_return: ResMut<MapReturn>,
    mut notices: Option<ResMut<Messages<crate::shared::notices::Notice>>>,
    launch_options: Res<ModLaunchOptions>,
    flow: Option<Res<crate::game::flow::FlowConfig>>,
    (mut open_editor, picker, mounted, fields): EditorPickerInputs<'_, '_>,
) {
    use crate::shared::notices::{Notice, Severity};
    let Some(mut draft) = draft else { return };
    for ButtonClicked(e) in clicks.read() {
        let Ok(&act) = acts.get(*e) else { continue };
        let mut options = draft.options.clone();
        if match_options::change(act, &data, &mut options) {
            if draft.options != options {
                draft.options = options;
            }
            continue;
        }
        match act {
            Act::Goto(s) => {
                if s == Screen::Advanced && *screen.get() == Screen::Setup {
                    let backup = (draft.options.clone(), draft.speed);
                    draft.advanced_backup = Some(backup);
                }
                // Map select's Cancel goes back to whoever opened it.
                if *screen.get() == Screen::MapSelect && s == Screen::Setup {
                    next.set(std::mem::take(&mut *map_return).0);
                } else {
                    next.set(s);
                }
            }
            Act::PickMap => {
                if let Some(mount) = &mounted
                    && let Some(row) = data.maps.iter().position(|map| crate::game::random_map::seed(&map.def.name).is_some())
                {
                    let (index, _) = sta_content::OdfIndex::build(&mount.0);
                    let map = crate::game::random_map::preview(&mount.0, &index, &data.content, menu_random() as u32);
                    data.maps[row] = MapEntry::new(map);
                }
                browse.map = draft.map;
                browse.lobby_maps = false;
                *map_return = MapReturn::default();
                next.set(Screen::MapSelect);
            }
            Act::PickEditorMap => next.set(Screen::MapEditorPicker),
            Act::CreateEditorMap => {
                use view::NewMapField::*;
                let field = |key| fields.iter().find(|(k, _)| **k == key).map_or("", |(_, v)| v.text.as_str());
                match crate::editor::new_map::request(field(Name), field(Width), field(Depth)) {
                    Ok(request) => { open_editor.write(request); }
                    Err(error) => if let Some(notices) = &mut notices {
                        notices.write(Notice::new(Severity::Bad, error));
                    },
                }
            }
            Act::OpenEditorMap => {
                if let Some(path) = picker.maps.get(picker.selected) {
                    open_editor.write(crate::editor::OpenMap(path.clone()));
                }
            }
            Act::PickMod => {
                browse.mod_row = selected.0.as_ref().and_then(|f| data.mods.iter().position(|m| m.folder.eq_ignore_ascii_case(f))).map_or(0, |i| i + 1);
                browse.mod_no_intro = launch_options.no_intro;
                browse.mod_no_ai = launch_options.no_ai;
                next.set(Screen::ModSelect);
            }
            Act::TakeMap => {
                draft.set_map(&data, browse.map);
                next.set(std::mem::take(&mut *map_return).0);
            }
            Act::UseMod => {
                let folder = if browse.mod_row == 0 {
                    None
                } else {
                    let Some(entry) = data.mods.get(browse.mod_row - 1).filter(|m| m.blocked.is_none()) else { continue };
                    Some(entry.folder.clone())
                };
                if flow.is_none() {
                    selected.0.clone_from(&folder);
                    next.set(Screen::Main);
                }
                chosen.write(ModChosen(folder));
            }
            Act::ToggleModNoIntro => browse.mod_no_intro = !browse.mod_no_intro,
            Act::ToggleModNoAi => browse.mod_no_ai = !browse.mod_no_ai,
            Act::CreateModShortcut | Act::VisitModWebsite => {}
            Act::Cycle(row, Col::Control) => draft.cycle_control(row),
            Act::Cycle(row, Col::Race) => draft.cycle_race(&data, row),
            Act::Cycle(row, Col::Team) => {
                if !draft.assault_lock(&data, row).is_some_and(|lock| lock.team.is_some()) {
                    draft.cycle_team(row);
                }
            }
            // `match_options::change` carried these out.
            Act::CycleResources | Act::ArmadaOneStart(_) | Act::CycleTechLevel | Act::CycleOfficerLimit
            | Act::ToggleDirectorsCut | Act::ToggleWarp | Act::ToggleFerengi | Act::ToggleAutoSpecials
            | Act::CycleMapDepth | Act::SetBuildTime(_) | Act::SetSlider(..) => {}
            Act::CycleMatchSpeed => draft.speed = draft.speed.next(),
            Act::CycleFog => draft.fog = draft.fog.next(),
            Act::ToggleRandomPlacement => {
                if !data.maps.get(draft.map).is_some_and(|map| matches!(map.def.objective, sta_content::MapObjective::Assault { .. })) {
                    draft.toggle_placement();
                }
            }
            Act::TogglePreview => draft.preview_visible = !draft.preview_visible,
            Act::CycleStartMarkers => draft.cycle_start_markers(),
            Act::SaveSetup | Act::LoadSetup => {
                let result = if act == Act::SaveSetup {
                    presets::save(&draft, &data).map(|()| "Game settings saved")
                } else {
                    presets::load(&data).map(|saved| {
                        *draft = saved;
                        "Game settings loaded"
                    })
                };
                let (severity, message) = match result {
                    Ok(text) => (Severity::Info, crate::shared::i18n::tr(text)),
                    Err(error) => (Severity::Bad, error),
                };
                if let Some(notices) = &mut notices {
                    notices.write(Notice::new(severity, message));
                }
            }
            Act::PickTeamColour(index) => draft.pick_colour(&data, index),
            Act::RandomTeamColour => {
                let swatches = data.colours.swatches();
                let selected = draft.active_swatch(&data);
                let choices: Vec<_> = (0..swatches.len()).filter(|&i| Some(i) != selected).collect();
                if !choices.is_empty() {
                    let index = (menu_random() % choices.len() as u64) as usize;
                    draft.pick_colour(&data, choices[index]);
                }
            }
            Act::CloseAdvanced(accept) => {
                if let Some((options, speed)) = draft.advanced_backup.take() && !accept {
                    draft.options = options;
                    draft.speed = speed;
                }
                next.set(Screen::Setup);
            }
            Act::DefaultOptions => {
                draft.options = match_options::defaults(&data);
                draft.speed = crate::clock::MatchSpeed::Normal;
                if *screen.get() == Screen::Setup {
                    draft.fog = SetupFog::default();
                    draft.random_placement = false;
                    draft.preview_visible = true;
                    draft.start_markers = Default::default();
                }
            }
            Act::Launch => {
                let mut launch = draft.clone();
                let random_side = data.races_for_map(launch.map).len() > 1 && launch.seats.iter().any(|seat| seat.race == data::RANDOM_SIDE);
                if launch.random_placement || random_side {
                    launch.seed = menu_random();
                }
                if let Some(mut setup) = launch.to_setup(&data) {
                    if launch_options.no_ai {
                        for player in &mut setup.players {
                            if matches!(player.control, sta_sim::setup::Control::Ai(_)) {
                                player.control = sta_sim::setup::Control::Idle;
                            }
                        }
                    }
                    start.write(StartGame(setup, launch.speed, launch.launch_colours(&data), launch.fog, launch.mcp_player(&data)));
                }
            }
            Act::Exit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

fn on_lists(mut picks: MessageReader<ListSelected>, maps: Query<(), With<MapList>>, mods: Query<(), With<ModList>>, editor_maps: Query<(), With<EditorMapList>>, mut browse: ResMut<Browse>, mut picker: ResMut<EditorMapPicker>) {
    for p in picks.read() {
        if maps.contains(p.list) {
            browse.map = p.index;
        } else if mods.contains(p.list) {
            browse.mod_row = p.index;
        } else if editor_maps.contains(p.list) {
            picker.selected = p.index;
        }
    }
}

/// Draw the current screen again when the screen or what it shows changed.
/// Settings are not a trigger: the sliders and toggles move themselves.
#[allow(clippy::too_many_arguments)]
fn rebuild(
    mut commands: Commands,
    roots: Query<Entity, With<ScreenRoot>>,
    screen: Res<State<Screen>>,
    theme: Res<crate::ui::theme::Theme>,
    data: Res<ScreenData>,
    draft: Option<Res<SetupDraft>>,
    browse: Res<Browse>,
    presentation: (Res<Settings>, Option<Res<crate::ui::options::GraphicsInfo>>),
    mod_state: (Res<SelectedMod>, Res<ActiveMod>),
    camera: Option<Res<ScreensCamera>>,
    (scroll, editor_picker): (Res<ListScroll>, Res<EditorMapPicker>),
    config: Res<ScreensConfig>,
    stock_box: Res<crate::ui::shell_layout::StockBox>,
    options: (Res<crate::ui::options::controls::ControlsDraft>, Res<crate::ui::options::controls::ControlsRender>),
    strings: Option<Res<crate::shared::i18n::Strings>>,
    (campaigns, log): (Option<Res<crate::frontend::campaign::Campaigns>>, Option<Res<crate::ui::admirals_log::AdmiralsLog>>),
) {
    let (settings, graphics) = presentation;
    let (controls, controls_render) = options;
    let (selected, active_mod) = mod_state;
    let Some(draft) = draft else { return };
    if !(screen.is_changed() || graphics.as_ref().is_some_and(|g| g.is_changed()) || campaigns.as_ref().is_some_and(|c| c.is_changed()) || draft.is_changed() || browse.is_changed() || editor_picker.is_changed() || selected.is_changed() || active_mod.is_changed() || data.is_changed() || theme.is_changed() || stock_box.is_changed() || config.is_changed() || strings.as_ref().is_some_and(|s| s.is_changed()) || controls_render.is_changed()) {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    let ctx = view::Ctx { theme: &theme, data: &data, strings: strings.as_deref(), draft: &draft, browse: &browse, settings: &settings, controls: &controls, selected: &selected, active_mod: &active_mod, scroll: &scroll, layout: config.layout, stock_box: stock_box.0, graphics: graphics.as_deref(), campaigns: campaigns.as_deref(), editor_maps: &editor_picker.maps, editor_map_selected: editor_picker.selected, admirals_log: log.as_deref().is_some_and(crate::ui::admirals_log::AdmiralsLog::has_last) };
    view::spawn(&mut commands, *screen.get(), &ctx, camera.map(|c| c.0));
}
