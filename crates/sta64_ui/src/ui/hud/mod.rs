//! The in-game HUD (UI-04), after Refit's `ui/HUD.md`: a resources strip at
//! the top, the minimap (UI-05's radar) at the bottom left, the command grid,
//! and the info panel at three heights; notices (UI-10) hang under the strip.
//!
//! [`HudPlugin`] is for a game mode to add (INT-M3); it does nothing until a
//! [`SimLink`] exists, or a test or frame run writes [`HudFeed`] itself.
//!
//! - **Layout** ([`layout`]): panel sizes come from the race's GUI cfg
//!   ([`HudConfig::gui`], CON-12), places from HUD.md's bottom-row rules.
//! - **Info panel**: one object (low), a builder (middle), a group (high).
//!   A group tile click selects the unit (Shift removes it).
//! - **Grid**: 5 x 3 cells. The top page derives shared actions from owned
//!   units' content capabilities and current flags. The build page lists the
//!   first eligible builder's build list, through the tech
//!   tree ([`TechTree::build_options`](sta_content::TechTree::build_options))
//!   when the content has one, else the def's list; locked entries are shown
//!   disabled, hidden ones left out. A press queues `Order::Build`. A builder
//!   that is not a producer station (a construction rig, a craft by class
//!   label) needs a site: the press arms a [`Placing`] and the next left
//!   click on the map places it. A producer station (starbase, shipyard, by
//!   class label, not by speed) queues in place and takes a rally point.
//! - **Hosting**: the radar and the notices are moved to their HUD.md places.
//!
//! What a game mode must do for it is in the INT-M3 notes of the UI-04 PR:
//! add the plugin after `SimLinkPlugin`, [`map_input_free`] on the selection
//! and order systems, and a `SimLink` with a content resource.

// Wired into the game by INT-M3; until then only the frame runs and tests use it.
#![expect(dead_code, reason = "module-wide for now: this module has items no non-test code uses yet; they are to be removed or given their own expect, item by item")]

mod avatar;
pub(crate) mod cancel;
mod yard_routing;
pub(crate) use avatar::closed as avatar_choice_closed;
mod cinematic;
mod footprint;
pub mod object_footprints;
pub mod frame;
pub mod instance_names;
pub mod ghost;
pub mod gui_sheet;
pub mod placement;
pub mod layout;
pub mod model;
pub(in crate::ui) mod officer_text;
pub mod commands;
pub mod button_border;
pub mod button_face;
pub(crate) mod recharge_fill;
mod panels;
mod portrait;
pub(in crate::ui) mod readouts;
pub mod stock;
mod special_hotkeys;
mod build_hotkeys;
mod cargo_label;
mod status;
mod status_gpu;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use sta_content::GuiLayout;
use sta_sim::command::{CommandKind, Order, Target};
use sta_sim::{ContentKey, EntityId, Vec3 as SimVec3};

pub use layout::{HudLayout, InfoHeight};
pub use panels::HudRoot;
pub use model::{Act, HudFeed, Page};
use model::{Models, TargetMode, UnitOrder, models};
use panels::{GridCell, GridPanel, GroupTile, InfoPanel, ResourceStrip};

use super::notices::{NoticePlugin, NoticeRoot};
use crate::shared::notices::{Notice, Severity};
use super::radar::{RadarPlugin, RadarRoot};
use super::theme::{ButtonClicked, Theme, ThemePlugin};
use crate::app::GameSet;
use crate::input::orders::Aim;
use crate::shared::selection::OrderTargets;
use crate::input::select::{Targetable, pickable, unit_under_where};
use crate::shared::i18n::{tr, trf};
use sta_sim::view::UnitFlags;
use sta_sim::world::EntityKind;
use crate::shared::selection::PatrolPick;
use crate::sim_link::{CommandQueue, ContentRes, OrderIssued, OrderKind, Selection, SelectionChanged, SimLink};

/// What the HUD is drawn from and how it fits the screen.
#[derive(Resource, Clone)]
pub struct HudConfig {
    /// The race's GUI cfg, resolved (CON-12); `None`: stock sizes.
    pub gui: Option<GuiLayout>,
    /// Screen width over height; kept from the window when there is one.
    pub aspect: f32,
    /// How the stock-look HUD sits on a window whose aspect differs from its sheet (the player's
    /// `hud_layout` setting, kept in step by `fit_screen`). The LCARS HUD ignores it.
    pub fit: crate::shared::settings::HudFit,
    /// Scale the UI to the primary window (`UiScale` = height / 1080). Off
    /// when something else sets the scale (the frame runs).
    pub fit_scale: bool,
    /// Print the layout when it changes (HUD.md, "The layout log").
    pub log: bool,
}

impl Default for HudConfig {
    fn default() -> Self {
        HudConfig { gui: None, aspect: 16.0 / 9.0, fit: crate::shared::settings::HudFit::Centred, fit_scale: true, log: false }
    }
}

/// The layout in force.
#[derive(Resource, Clone)]
pub struct HudLayoutRes(pub HudLayout);

/// A construction craft waiting for a site: the next left click on the map
/// sends `Order::Build` with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Armed {
    pub turns: u8,
    pub builder: EntityId,
    pub what: ContentKey,
    pub odf: String,
}

/// The HUD's own state.
#[derive(Resource, Default)]
pub struct HudState {
    pub page: Page,
    /// A build waiting for a site.
    pub placing: Option<Armed>,
    pub targeting: Option<TargetMode>,
    /// The weapon an armed [`TargetMode::Special`] aims ([`HudState::hold_aimed_weapon`]).
    aimed_weapon: Option<ContentKey>,
    /// The armed pick came from a command key: on the next frame it gives its order at once when the object under
    /// the cursor is one the command takes ([`stock::key_executes_at_once`]), else it waits for a click.
    key_pick: bool,
    last_build_yard: Option<EntityId>,
    /// The builds the cancel command took that the view may still show.
    cancelled: cancel::Given,
    /// The points laid for an armed Patrol while the waypoint key is held ([`patrol_waypoints`]).
    pub waypoints: Vec<SimVec3>,
    /// Last selection drawn by either HUD layout. View updates alone do not close a menu.
    selected: Vec<EntityId>,
    drawn: Option<Models>,
    height: Option<InfoHeight>,
    logged: String,
}

impl HudState {
    /// Arms the pick `mode`, in place of any placement. `key_pick` as in the field.
    fn aim(&mut self, feed: &HudFeed, mode: TargetMode, key_pick: bool) {
        self.placing = None;
        self.targeting = Some(mode);
        self.key_pick = key_pick;
        self.aimed_weapon = match mode {
            TargetMode::Special(place) => aimed_weapon(feed, place),
            _ => None,
        };
    }

    /// Keeps an armed special pick on the weapon it was armed with. The palette places of the
    /// Armada II family follow the weapons the selection has, so when a given weapon leaves its
    /// craft, another one can come to its place: the pick moves with its weapon, as a held order
    /// does, or ends when no selected craft has that weapon any more.
    fn hold_aimed_weapon(&mut self, feed: &HudFeed) {
        let (Some(TargetMode::Special(place)), Some(key)) = (self.targeting, self.aimed_weapon) else { return };
        let Some(db) = feed.content.as_deref() else { return };
        let Some(weapon) = db.weapon(key) else { return };
        let mut places = commands::palette_specials(feed);
        places.retain(|s| db.weapon(s.weapon).is_some_and(|w| commands::same_mode(db, w, weapon)));
        if places.iter().any(|s| s.key == place) {
            return;
        }
        self.targeting = places.first().map(|s| TargetMode::Special(s.key));
        if self.targeting.is_none() {
            (self.aimed_weapon, self.key_pick) = (None, false);
        }
    }

    /// Wait for a site for `what`, in place of any armed pick or placement.
    fn arm_placement(&mut self, builder: EntityId, what: ContentKey, odf: String) {
        self.targeting = None;
        self.placing = Some(Armed { turns: 0, builder, what, odf });
    }
}

/// The weapon of the palette place `place` where a craft can lose a special while others stay (Armada II family);
/// elsewhere `None`: a place is a class's own slot.
fn aimed_weapon(feed: &HudFeed, place: u8) -> Option<ContentKey> {
    let weapon = commands::palette_specials(feed).into_iter().find(|s| s.key == place)?.weapon;
    // `weapon_special` finds a craft's weapon by its key in that family only.
    special_hotkeys::weapon_special(feed, weapon).map(|s| s.weapon)
}

/// Marks a feed written by someone else (the frame runs): [`feed_from_link`] leaves it alone.
#[derive(Resource)]
pub struct ExternalFeed;

/// Whether the pointer is over a HUD panel this frame (theme units, from the
/// window cursor), for input to keep clicks off the map.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudPointer(pub bool);

/// Run condition for the map's selection and order systems: the pointer is not
/// over the HUD and no placement is waiting for the click.
pub fn map_input_free(pointer: Option<Res<HudPointer>>, state: Option<Res<HudState>>) -> bool {
    !pointer.is_some_and(|p| p.0) && !state.is_some_and(|s| s.placing.is_some() || s.targeting.is_some())
}

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<ThemePlugin>() {
            app.add_plugins(ThemePlugin);
        }
        // The stock button panel (UI-48) writes these; their own plugins register them too.
        app.add_message::<crate::input::select::CameraFocus>()
            .add_message::<crate::ui::ingame_menu::OpenInGameMenu>();
        if !app.is_plugin_added::<crate::render::sprite_font::SpriteFontPlugin>() {
            app.add_plugins(crate::render::sprite_font::SpriteFontPlugin);
        }
        if !app.is_plugin_added::<NoticePlugin>() {
            app.add_plugins(NoticePlugin);
        }
        if !app.is_plugin_added::<RadarPlugin>() {
            app.add_plugins(RadarPlugin);
        }
        let config = app.world().get_resource::<HudConfig>().cloned().unwrap_or_default();
        app.insert_resource(HudLayoutRes(HudLayout::new(config.gui.as_ref(), config.aspect)))
            .init_resource::<HudConfig>()
            .init_resource::<UiScale>()
            .init_resource::<HudFeed>()
            .init_resource::<HudState>()
            .init_resource::<avatar::ChoiceState>()
            .init_resource::<HudPointer>()
            .init_resource::<crate::ui::cursor::WantedCursor>()
            .init_resource::<crate::shared::selection::HoveredUnit>()
            .init_resource::<stock::StockState>()
            .init_resource::<crate::input::input_map::SpecialControls>()
            .init_resource::<crate::input::input_map::CancelControls>()
            .init_resource::<crate::input::input_map::WithheldStop>()
            .init_resource::<crate::input::input_map::StopControls>()
            .init_resource::<crate::shared::keys::BuildKeys>()
            .init_resource::<stock::buttons::ShowMore>()
            .init_resource::<stock::drift::DriftState>()
            .init_resource::<status::StatusFeed>()
            .init_resource::<status_gpu::StatusUiState>()
            .init_resource::<cinematic::CinematicState>()
            .init_resource::<crate::render::gui_sprites::GuiSkin>()
            .init_resource::<crate::render::gui_sprites::GuiSprites>()
            .init_resource::<ghost::PlacementBounds>()
            .init_resource::<OrderTargets>()
            .init_resource::<CommandQueue>()
            .add_message::<OrderIssued>()
            .add_message::<status_gpu::QueueClick>()
            .add_observer(status_gpu::on_queue_click)
            .add_observer(portrait::on_click)
            .add_message::<SelectionChanged>()
            .init_resource::<Selection>()
            .add_systems(OnEnter(crate::app::AppState::Loading), stock::buttons::reset_more)
            .add_systems(Startup, panels::spawn_root.after(crate::ui::radar::spawn_radar))
            .init_resource::<PatrolPick>()
            .add_systems(Update, hand_patrol_pick.after(GameSet::Interpolate).before(crate::render::strategic::IconKey))
            // Before every reader of a key in `Update`: a selected producer's items take their keys.
            .add_systems(PreUpdate, (
                build_hotkeys::release_keys,
                build_hotkeys::take_keys
                    .run_if(crate::shared::run::menu_closed)
                    .run_if(crate::shared::text_entry::game_input_free)
                    .run_if(crate::shared::run::play_mode)
                    .run_if(not(resource_exists::<crate::shared::run::MenuSceneOpen>))
                    .run_if(not(crate::shared::run::cutscene_running)),
            ).chain().after(bevy::input::InputSystems).after(crate::input::input_map::track_double_clicks).after(crate::shared::text_entry::TextEntryKeys))
            .add_systems(Update, (pointer, special_hotkeys::sync_controls).before(GameSet::Input))
            .add_systems(Update, (stock::range_rings::circles.pipe(stock::range_rings::draw), stock::draw_fire_arcs)
                .run_if(resource_exists::<bevy::gizmos::config::GizmoConfigStore>))
            .add_systems(
                Update,
                (
                    panels::reset_on_theme,
                    panels::spawn_root,
                    feed_from_link.run_if(resource_exists::<SimLink>).run_if(not(resource_exists::<ExternalFeed>)),
                    fit_screen,
                    refresh,
                    (
                        status::sync,
                        stock::refresh,
                        stock::update_values,
                        stock::update_selection_readouts,
                        stock::update_race_icon,
                        readouts::update,
                        stock::update_hull_tints,
                        stock::update_a1_tints,
                        status_gpu::refresh,
                        status_gpu::update_values,
                    ).chain(),
                    (avatar::refresh, stock::active, recharge_fill::update).chain(),
                    (stock::navigate, stock::buttons::press.in_set(crate::ui::presentation::ObjectivesInput)
                        // The last request in a frame moves the camera: a click wins over a spy's report.
                        .after_weak(super::radar_ping::PingUpdate), stock::buttons::apply_more).chain().run_if(avatar::closed).run_if(crate::shared::run::play_mode),
                    panels::update_values.before(super::theme::WidgetPaint),
                    (avatar::press, host).chain().run_if(crate::shared::run::play_mode),
                    crate::input::hover::track.run_if(not(resource_exists::<ExternalFeed>)),
                    stock::infobar::update,
                    stock::apply_cinematic_switch,
                    (
                        press.run_if(not(crate::shared::run::cutscene_running))
                            .run_if(not(in_state(crate::app::AppState::Loading))),
                        status_gpu::press_queue,
                    ).chain().run_if(crate::shared::run::play_mode),
                    (
                        armed_from_minimap.run_if(crate::shared::run::play_mode).run_if(not(crate::shared::run::cutscene_running)).run_if(crate::shared::text_entry::game_input_free),
                        place_on_click.run_if(crate::shared::run::play_mode).run_if(resource_exists::<Aim>).run_if(not(crate::shared::run::cutscene_running)).run_if(crate::shared::text_entry::game_input_free),
                    ).chain().distributive_run_if(crate::shared::run::menu_closed),
                    armed_cursor.run_if(resource_exists::<Aim>)
                        .run_if(not(crate::shared::run::cutscene_running))
                        .run_if(not(resource_exists::<crate::shared::run::MenuSceneOpen>))
                        .run_if(crate::shared::run::menu_closed)
                        .run_if(crate::shared::text_entry::game_input_free),
                    ghost::update_ghost.run_if(crate::shared::run::menu_closed),
                    crate::render::ghost::tint_ghost,
                    (ghost::sync_footprints, object_footprints::sync_object_footprints).chain(),
                    (stock::update_weapon_icon_tint, stock::update_effect_bar, stock::tint_ammunition, stock::shield_ring::update, crate::render::gui_sprites::paint.after(super::theme::WidgetPaint), stock::shield_ring::orient, stock::update_backdrop_fallback, portrait::sync_pickable, stock::update_weapon_icon_visibility, stock::update_effect_bar_visibility).chain(),
                )
                    .chain()
                    .in_set(GameSet::Ui)
                    .after(crate::ui::profile::ProfileSync)
                    .after(crate::ui::radar::RadarUi),
            )
            .add_systems(Update, stock::fit_cell_captions.in_set(GameSet::Ui).after(stock::refresh))
            .add_systems(Update, stock::drift::update.in_set(GameSet::Ui).after(stock::refresh).after(host)
                // A click is taken by the panels where they were drawn, not where they drift to now.
                .after_weak(place_on_click).after_weak(armed_cursor))
            .add_systems(
                Update,
                (cinematic::build, cinematic::show)
                    .chain()
                    .in_set(GameSet::Ui)
                    .after(stock::refresh)
                    .after(crate::render::gui_sprites::paint),
            );
    }
}

/// Copy the game's view, player, selection and content into the feed.
pub fn feed_from_link(link: Res<SimLink>, selection: Res<Selection>, content: Option<Res<ContentRes>>, names: Option<Res<crate::shared::instance_names::InstanceNames>>, strings: Option<Res<crate::shared::i18n::Strings>>, mut feed: ResMut<HudFeed>) {
    feed.view = link.curr().clone();
    feed.names = names.map(|n| n.clone()).unwrap_or_default();
    feed.player = link.player();
    feed.selected.clone_from(&selection.0);
    feed.content = content.map(|c| c.0.clone());
    feed.production = link.production().to_vec();
    if let Some(strings) = strings
        && (strings.is_changed() || feed.is_added())
    {
        feed.texts = strings.game_table();
    }
}

/// Fit the UI to the primary window and keep the layout's aspect.
fn fit_screen(
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    mut config: ResMut<HudConfig>,
    mut layout: ResMut<HudLayoutRes>,
    mut scale: ResMut<UiScale>,
    settings: Option<Res<crate::shared::settings::Settings>>,
) {
    if let Some(s) = settings
        && config.fit != s.hud_fit
    {
        config.fit = s.hud_fit;
    }
    if let Some(w) = window
        && w.height() > 0.0
    {
        let aspect = w.width() / w.height();
        if (config.aspect - aspect).abs() > 1e-3 {
            config.aspect = aspect;
        }
        if config.fit_scale && (scale.0 - w.height() / layout::SCREEN_H).abs() > 1e-4 {
            scale.0 = w.height() / layout::SCREEN_H;
        }
    }
    if config.is_changed() {
        layout.0 = HudLayout::new(config.gui.as_ref(), config.aspect);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh(
    mut commands: Commands,
    theme: Res<Theme>,
    feed: Res<HudFeed>,
    layout: Res<HudLayoutRes>,
    config: Res<HudConfig>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    mut state: ResMut<HudState>,
    mut strip: Query<(Entity, &mut Node, Option<&Children>), (With<ResourceStrip>, Without<InfoPanel>, Without<GridPanel>)>,
    mut info_panel: Query<(Entity, &mut Node, Option<&Children>), (With<InfoPanel>, Without<ResourceStrip>, Without<GridPanel>)>,
    mut grid_panel: Query<(Entity, &mut Node, Option<&Children>), (With<GridPanel>, Without<ResourceStrip>, Without<InfoPanel>)>,
) {
    // A newly selected unit or group always starts at the command menu's top.
    // Both LCARS and stock layouts use this page; stock also resets its palette
    // index when the page changes below.
    if state.selected != feed.selected {
        state.selected.clone_from(&feed.selected);
        state.page = Page::Top;
    }
    // The build page needs a builder; without one it is the top page.
    if state.page == Page::Build && (!commands::shared(&feed).build || model::builder(&feed).is_none()) {
        state.page = Page::Top;
    }
    if state.page == Page::Formations && !commands::shared(&feed).move_order {
        state.page = Page::Top;
    }
    if stock::enabled(profile.as_deref(), &config) {
        state.drawn = None; state.height = None;
        return;
    }
    let now = models(&feed, state.page, layout.0.no_resource, layout.0.no_personnel);
    let height = now.info.height();
    let layout_changed = layout.is_changed() || theme.is_changed() || state.height != height || state.drawn.is_none();
    let drawn = state.drawn.take();
    let l = &layout.0;
    let row = l.bottom_row(height);

    if let Ok((e, mut node, kids)) = strip.single_mut() {
        if layout_changed {
            panels::place(&mut node, l.resources);
        }
        if layout_changed || drawn.as_ref().is_none_or(|d| !panels::same_resources(&d.resources, &now.resources)) {
            clear(&mut commands, kids);
            panels::fill_resources(&mut commands, &theme, e, &now.resources);
        }
    }
    if let Ok((e, mut node, kids)) = info_panel.single_mut() {
        if layout_changed {
            panels::place(&mut node, row.info);
        }
        if layout_changed || drawn.as_ref().is_none_or(|d| !panels::same_info(&d.info, &now.info)) {
            clear(&mut commands, kids);
            panels::fill_info(&mut commands, &theme, e, &now.info, Vec2::new(row.info.w, row.info.h), &feed);
        }
    }
    if let Ok((e, mut node, kids)) = grid_panel.single_mut() {
        if layout_changed {
            panels::place(&mut node, row.grid);
        }
        if layout_changed || drawn.as_ref().is_none_or(|d| d.grid != now.grid) {
            clear(&mut commands, kids);
            panels::fill_grid(&mut commands, &theme, e, &now.grid, &feed);
        }
    }
    if config.log {
        let line = log_line(l, height, state.page, &now, &row);
        if line != state.logged {
            println!("{line}");
            state.logged = line;
        }
    }
    state.height = height;
    state.drawn = Some(now);
}

fn clear(commands: &mut Commands, kids: Option<&Children>) {
    for k in kids.into_iter().flatten() {
        commands.entity(*k).despawn();
    }
}

/// The layout log: one line per change, for the bench and the frame tests.
fn log_line(l: &HudLayout, height: Option<InfoHeight>, page: Page, m: &Models, row: &layout::BottomRow) -> String {
    let r = |r: layout::R| format!("{:.0},{:.0},{:.0},{:.0}", r.x, r.y, r.w, r.h);
    let cells: Vec<String> = m.grid.iter().map(|b| format!("{}:{}", b.cell, b.label)).collect();
    format!(
        "hud layout: screen={:.0}x{:.0} info={} page={:?} resources={} minimap={} grid={} info_rect={} beside={} cells=[{}] strip=[{}]",
        l.screen.x,
        l.screen.y,
        height.map_or("none".to_owned(), |h| format!("{h:?}").to_lowercase()),
        page,
        r(l.resources),
        r(l.minimap),
        r(row.grid),
        r(row.info),
        row.grid_beside,
        cells.join(" "),
        m.resources.iter().map(|e| format!("{}={}", e.name.to_lowercase(), e.text)).collect::<Vec<_>>().join(" "),
    )
}

/// Put the radar and the notices where HUD.md has them.
fn host(
    layout: Res<HudLayoutRes>,
    stock: Res<stock::StockState>,
    mut radar: Query<&mut Node, (With<RadarRoot>, Without<NoticeRoot>)>,
    mut notices: Query<&mut Node, (With<NoticeRoot>, Without<RadarRoot>)>,
) {
    let l = &layout.0;
    for mut n in &mut radar {
        if let Some(layout) = &stock.layout {
            if let Some(r) = layout.panel("minimap") {
                n.left = Val::Px(r.x); n.top = Val::Px(r.y);
                n.bottom = Val::Auto; n.right = Val::Auto;
            }
        } else {
            n.left = Val::Px(l.minimap.x); n.bottom = Val::Px(l.screen.y - l.minimap.bottom());
            n.top = Val::Auto; n.right = Val::Auto;
        }
    }
    for mut n in &mut notices {
        let strip = stock.layout.as_ref().and_then(|g| stock::resource_panels(g).into_iter().map(|r| r.bottom()).reduce(f32::max));
        let top = Val::Px(strip.map_or_else(|| l.notices_top(), |bottom| bottom + 8.0));
        if n.top != top {
            n.top = top;
        }
    }
}

/// Is the window cursor over a HUD panel?
#[allow(clippy::too_many_arguments)] // Bevy injects these system parameters.
fn pointer(
    editing: Option<Res<crate::shared::run::EditorOpen>>,
    radar: Query<&bevy::ui::RelativeCursorPosition, With<RadarRoot>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    scale: Res<UiScale>,
    layout: Res<HudLayoutRes>,
    state: Res<HudState>,
    stock: Res<stock::StockState>,
    status: Res<status_gpu::StatusUiState>,
    avatar: Res<avatar::ChoiceState>,
    mut out: ResMut<HudPointer>,
) {
    if editing.is_some() {
        let over = radar.iter().any(|r| r.cursor_over());
        if out.0 != over { out.0 = over; }
        return;
    }
    let over = avatar.is_open() || window.and_then(|w| w.cursor_position()).is_some_and(|c| {
        let p = c / scale.0.max(1e-3);
        if status.fallback_card().is_some_and(|r| r.contains(p)) { true }
        else if stock.layout.is_some() { stock.solid.iter().any(|r| r.contains(p)) }
        else { layout.0.solid(state.height).iter().any(|r| r.contains(p)) }
    });
    if out.0 != over {
        out.0 = over;
    }
}

fn rotate_placement(feed: &HudFeed, state: &mut HudState, keys: &ButtonInput<KeyCode>) -> bool {
    if !keys.just_pressed(KeyCode::KeyR)
        || keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::AltLeft,
            KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight])
    {
        return false;
    }
    let Some(armed) = state.placing.as_mut() else { return false };
    let eligible = feed.content.as_deref().zip(feed.view.unit(armed.builder)).is_some_and(|(db, builder)| {
        sta_sim::production::site::can_rotate(db, builder.def, armed.what)
    });
    if eligible {
        let step = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) { 3 } else { 1 };
        armed.turns = (armed.turns + step) % 4;
    }
    eligible
}

/// The act a build hotkey presses this frame: the build key opens the build page of a selected builder (or
/// leaves it) unless the key presses an item (`build_keys`), and on the build page an item's own key (its
/// `hotkeyLabel`) builds that item where no input map gives the build keys (`build_hotkeys`).
fn build_hotkey_act(
    feed: &HudFeed,
    stock: Option<&stock::StockState>,
    state: &HudState,
    keys: &ButtonInput<KeyCode>,
    bindings: &crate::shared::keys::KeyBindings,
    build_keys: Option<&crate::shared::keys::BuildKeys>,
) -> Option<Act> {
    use crate::shared::keys::Action;
    let profile = feed.content.as_deref()?.profile();
    let builder = model::builder(feed).filter(|_| commands::shared(feed).build)?;
    if !build_keys.is_some_and(|build| build.take(Action::BuildMenu, bindings, profile)) && bindings.game_just_pressed(Action::BuildMenu, profile, keys) {
        return Some(if state.page == Page::Build { Act::Back } else { Act::OpenBuild });
    }
    (state.page == Page::Build && crate::shared::keys::plain_modifiers(keys) && build_hotkeys::source(stock, feed).is_none())
        .then(|| model::build_item_hotkey(feed, builder, |key| keys.just_pressed(key)))
        .flatten()
}

/// Presses: grid cells and group tiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // group related resources within Bevy's parameter limit
fn press(
    mut clicks: MessageReader<ButtonClicked>,
    cells: Query<&GridCell>,
    tiles: Query<&GroupTile>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    bindings: Option<Res<crate::shared::keys::KeyBindings>>,
    (menu, scene, profile, windows, capture, doubles, withheld): (
        Option<Res<crate::shared::run::InGameMenu>>,
        Option<Res<crate::shared::run::MenuSceneOpen>>,
        Option<Res<crate::shared::ui_profile::UiProfile>>,
        Query<&Window, With<bevy::window::PrimaryWindow>>,
        Option<Res<crate::ui::theme::KitCapture>>,
        Option<Res<crate::input::input_map::DoubleClicks>>,
        Option<ResMut<crate::input::input_map::WithheldStop>>,
    ),
    (feed, stock, avatar, mouse, hovered, paused, build_keys): (
        Res<HudFeed>,
        Option<Res<stock::StockState>>,
        Option<Res<avatar::ChoiceState>>,
        Option<Res<ButtonInput<MouseButton>>>,
        Option<Res<crate::shared::selection::HoveredUnit>>,
        Option<Res<crate::ui::ingame_menu::PlayerPause>>,
        Option<Res<crate::shared::keys::BuildKeys>>,
    ),
    mut state: ResMut<HudState>,
    mut queue: ResMut<CommandQueue>,
    mut issued: MessageWriter<OrderIssued>,
    mut selection: ResMut<Selection>,
    mut changed: MessageWriter<SelectionChanged>,
    mut notices: MessageWriter<Notice>,
    mut targets: ResMut<OrderTargets>,
    mut cheat: Option<ResMut<crate::shared::text_entry::CheatInput>>,
) {
    let withheld = withheld.map(|mut stop| std::mem::take(&mut stop.0)).unwrap_or_default();
    let mut cancelled: Vec<EntityId> = Vec::new();
    if avatar.is_some_and(|state| state.is_open()) || cheat.as_deref().is_some_and(|c| c.open || c.blocked_this_frame) {
        clicks.read().for_each(drop);
        return;
    }
    use crate::shared::keys::Action;
    let command_profile = feed.content.as_deref().map_or(sta_content::Profile::Native, |db| db.profile());
    let hotkeys = (scene.is_none() && menu.as_deref().is_none_or(|menu| !menu.open))
        .then_some(keys.as_deref().zip(bindings.as_deref())).flatten();
    // One of STA64's own keys that presses an item of the selected producers gives only that (`build_hotkeys`).
    let builds = |action: Action| build_keys.as_deref().zip(bindings.as_deref()).is_some_and(|(build, bindings)| build.take(action, bindings, command_profile));
    let pd_hotkey_slot = hotkeys.is_some_and(|(keys, bindings)| !builds(Action::PointDefence) && bindings.game_just_pressed(Action::PointDefence, command_profile, keys))
        .then(|| commands::shared(&feed).specials.into_iter()
            .find(|(_, kind)| *kind == sta_sim::specials::SpecialKind::PointDefence)
            .map(|(slot, _)| slot))
        .flatten();
    let mut clicked_pd_slot = None;
    let mut clicked_rail_position = None;
    let mut clicked_order = false;
    let rotated = hotkeys.is_some_and(|(keys, _)| {
        windows.single().ok().is_none_or(|window| window.focused)
            && capture.as_ref().is_none_or(|capture| !capture.keyboard)
            && rotate_placement(&feed, &mut state, keys)
    });
    // A build hotkey is pressed through the path a click on that button takes.
    let key_act = hotkeys.filter(|_| !rotated).and_then(|(keys, bindings)| build_hotkey_act(&feed, stock.as_deref(), &state, keys, bindings, build_keys.as_deref()));
    let presses: Vec<Option<Entity>> = clicks.read().map(|ButtonClicked(e)| Some(*e)).chain(key_act.is_some().then_some(None)).collect();
    for press in presses {
        let act = match &press {
            Some(e) => {
                if let Ok(GroupTile(id)) = tiles.get(*e) {
                    let shift = keys
                        .as_ref()
                        .is_some_and(|k| k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight));
                    selection.0 = if shift {
                        selection.0.iter().copied().filter(|s| s != id).collect()
                    } else {
                        vec![*id]
                    };
                    changed.write(SelectionChanged);
                    continue;
                }
                let Ok(GridCell(act)) = cells.get(*e) else {
                    continue;
                };
                act
            }
            None => key_act.as_ref().expect("a keyed press carries its act"),
        };
        clicked_order |= matches!(act, Act::Order(_) | Act::Target(_) | Act::NativeOrder(_));
        if let Act::RailSpecial(position) | Act::Target(TargetMode::RailSpecial(position)) = act {
            clicked_rail_position = Some(*position);
        }
        match act {
            Act::OpenBuild => state.page = model::open_build_page(&feed),
            Act::Communications(to) => state.page = Page::Communications(*to),
            Act::ChatTarget(target) => {
                if let Some(input) = cheat.as_deref_mut() {
                    input.chat_target = *target;
                }
            }
            Act::VesselLog => state.page = Page::VesselLog,
            Act::LogVessel(unit) => {
                if feed.view.unit(*unit).is_some_and(|u| u.owner == feed.player && u.flags.contains(sta_sim::view::UnitFlags::SELECTABLE)) {
                    selection.0 = vec![*unit];
                    changed.write(SelectionChanged);
                }
            }
            Act::ConfigureModules(page) if model::module_page_current(&feed, *page) => state.page = Page::Modules(*page),
            Act::OpenNativeMenu(id) => state.page = Page::Native(*id),
            Act::OpenOrders => state.page = Page::Orders,
            Act::OpenFormations if commands::shared(&feed).move_order => state.page = Page::Formations,
            Act::Back => {
                state.page = Page::Top;
                state.placing = None;
                state.targeting = None;
            }
            // A toggle command pressed while its button is active gives its "off" order (stops a running transport)
            // instead of arming a new pick.
            act if let Some(order) = stock::toggles::toggle_off(stock.as_deref(), &feed, act) => {
                state.targeting = None;
                issue_command(order, &mut queue, &mut issued, &mut targets);
            }
            Act::Target(mode) if target_mode_available(&stock::action_feed(stock.as_deref(), &feed, act), *mode) => {
                state.aim(&feed, *mode, false);
                say_armed(&mut notices, *mode);
            }
            Act::Target(TargetMode::Transport) => {
                // Greyed button pressed (or the selection changed): say why nothing was armed.
                let why = if commands::shared(&feed).transport_family { "Cannot transport: no crew to spare" } else { "Transporters are not available in this game yet" };
                notices.write(Notice::new(Severity::Warn, tr(why)));
            }
            Act::Target(TargetMode::TransportAttack) => {
                notices.write(Notice::new(Severity::Warn, tr("Cannot transport attack: no eligible crew to spare")));
            }
            Act::Build {
                builder,
                what,
                odf,
                site: true,
            } => {
                if !commands::shared(&feed).build
                    || model::builder(&feed).is_none_or(|u| u.id != *builder)
                {
                    continue;
                }
                state.arm_placement(*builder, *what, odf.clone());
            }
            Act::NativeOrder(odf) => {
                if let Some(order) = stock.as_deref().and_then(|stock| stock.command(&feed, odf)) {
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
            act @ (Act::Cancel(_) | Act::CancelBuild) if cancel::one_at_a_time(&feed) => {
                for order in cancel::press(&feed, stock.as_deref(), act, &mut state, &queue.0) {
                    cancelled.extend(&order.1);
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
            Act::Stop if cancel::one_at_a_time(&feed) => {
                for order in cancel::stop(&feed, stock.as_deref(), false, &mut state) {
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
            other => {
                if let Act::Special(slot) = other
                    && Some(*slot) == pd_hotkey_slot
                {
                    clicked_pd_slot = Some(*slot);
                }
                let sources = stock::action_feed(stock.as_deref(), &feed, other);
                // Shift with a special's button switches the weapon on (Armada II family; read from the executables
                // and the hooks, static).
                let shift = keys.as_ref().is_some_and(|k| k.pressed(KeyCode::ShiftLeft) || k.pressed(KeyCode::ShiftRight));
                let orders = match other {
                    Act::Special(key) if shift && press.is_some() && commands::shared(&sources).specials.iter().any(|s| s.0 == *key) =>
                        model::special_press(&sources, *key, commands::SpecialPress::SwitchOn),
                    _ => model::press_commands(&sources, other),
                };
                for mut order in orders {
                    if sources.selected == feed.selected {
                        yard_routing::route(&feed, other, &queue.0, &mut state.last_build_yard, &mut order);
                    }
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
        }
    }
    if !clicked_order && !rotated && let Some((keys, bindings)) = hotkeys {
        let actions = [
            (Action::Move, Act::Target(TargetMode::Move)),
            (Action::OrdersMenu, Act::OpenOrders),
            (Action::StandDown, Act::Order(UnitOrder::StandDown)),
            (Action::Repair, Act::Order(UnitOrder::Repair)),
            (Action::PriorityRepair, Act::Order(UnitOrder::PriorityRepair)),
            (Action::Attack, Act::Target(TargetMode::Attack)),
            (Action::Guard, Act::Target(TargetMode::Guard)),
            (Action::Patrol, Act::Target(TargetMode::Patrol)),
            (Action::Scout, Act::Order(UnitOrder::Scout)),
            (Action::Search, Act::Order(UnitOrder::SearchAndDestroy)),
            (Action::Transport, Act::Target(TargetMode::Transport)),
            (Action::HeroTransport, Act::Target(TargetMode::HeroTransport)),
            (Action::Colonize, Act::Target(TargetMode::Colonize)),
            (Action::Decommission, Act::Target(TargetMode::Decommission)),
        ];
        // An Armada II family palette with a command hotkey table takes the palette commands' keys from it; the
        // HUD's own list keeps the rest.
        let table = stock::toggles::hotkey_acts(stock.as_deref(), bindings);
        let has_table = table.is_some();
        let no_mouse = ButtonInput::<MouseButton>::default();
        let no_doubles = crate::input::input_map::DoubleClicks::default();
        let doubles = doubles.as_deref().unwrap_or(&no_doubles);
        let own = actions.into_iter().filter(|(action, _)| !has_table || !action.command_table())
            .map(|(action, act)| (Some(action), (!builds(action) && bindings.game_just_pressed(action, command_profile, keys)).then_some(stock::toggles::Fire::Press), act));
        let listed = table.into_iter().flatten()
            .map(|key| (key.action, key.fires(bindings, command_profile, keys, mouse.as_deref().unwrap_or(&no_mouse), doubles), key.act))
            // A held control's later frames only re-arm a map pick: no order, no toggle (`toggles::Fire`).
            .filter(|(_, fire, act)| *fire != Some(stock::toggles::Fire::Repeat) || stock::toggles::Fire::repeats(act));
        let mut pressed: Vec<(Option<Action>, Act, stock::toggles::Fire)> = Vec::new();
        for (action, fire, act) in own.chain(listed) {
            if let Some(fire) = fire && !pressed.iter().any(|(_, seen, _)| *seen == act) {
                pressed.push((action, act, fire));
            }
        }
        // Every command the key names is tried, as a press of its button; the selection decides which take.
        let mut gave = false;
        let cancels = pressed.iter().any(|(_, act, fire)| *act == Act::CancelBuild && *fire == stock::toggles::Fire::Press);
        for (_, act, fire) in &pressed {
            let repeat = *fire == stock::toggles::Fire::Repeat;
            // A yard has no patrol: the patrol key sets its rally point (STA64's own; the originals give rally its
            // own label on the same key).
            let act = match act {
                Act::Target(TargetMode::Patrol) if !target_mode_available(&feed, TargetMode::Patrol) => Act::Target(TargetMode::Rally),
                act => act.clone(),
            };
            match act {
                Act::OpenOrders => {
                    state.page = Page::Orders;
                    gave = true;
                }
                act if !repeat && let Some(order) = stock::toggles::toggle_off(stock.as_deref(), &feed, &act) => {
                    state.targeting = None;
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                    gave = true;
                }
                Act::Target(mode) if target_mode_available(&stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode)), mode) => {
                    // The pick is armed quietly: `place_on_click` gives the order at once or announces the pick.
                    state.aim(&feed, mode, true);
                    gave = true;
                }
                // A held pair's later frame that cannot re-arm its pick does nothing.
                _ if repeat => {}
                // A cancel ends a build only: an armed pick or placement stays (`cancel`).
                Act::CancelBuild => {
                    for order in cancel::press(&feed, stock.as_deref(), &Act::CancelBuild, &mut state, &queue.0) {
                        cancelled.extend(&order.1);
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                        gave = true;
                    }
                }
                // So does a stop; a producer whose build the same press cancels takes the cancel only.
                Act::Stop if cancel::one_at_a_time(&feed) => {
                    for order in cancel::stop(&feed, stock.as_deref(), cancels, &mut state) {
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                        gave = true;
                    }
                }
                Act::NativeOrder(odf) => {
                    if let Some(order) = stock.as_deref().and_then(|stock| stock.command(&feed, &odf)) {
                        state.placing = None;
                        state.targeting = None;
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                        gave = true;
                    }
                }
                other => {
                    let orders = model::press_commands(&stock::action_feed(stock.as_deref(), &feed, &other), &other);
                    if !orders.is_empty() {
                        state.placing = None;
                        state.targeting = None;
                        gave = true;
                    }
                    for order in orders {
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                    }
                }
            }
        }
        // The input map's build controls, while the match runs (Armada II family; `build_hotkeys`).
        if !paused.as_deref().is_some_and(|p| p.0) && capture.as_ref().is_none_or(|capture| !capture.keyboard) {
            let input = build_hotkeys::Input { keys, mouse: mouse.as_deref().unwrap_or(&no_mouse), doubles, bindings };
            for act in build_hotkeys::presses(stock.as_deref(), &feed, &input, &queue.0) {
                let Act::Build { builder, what, odf, site } = &act else { continue };
                gave = true;
                if *site {
                    state.arm_placement(*builder, *what, odf.clone());
                }
                if build_hotkeys::closes(stock.as_deref(), &feed, state.page, *site) {
                    state.page = Page::Top;
                }
                if *site {
                    continue;
                }
                let alone = HudFeed { selected: vec![*builder], ..feed.clone() };
                for mut order in model::press_commands(&alone, &act) {
                    yard_routing::route(&feed, &act, &queue.0, &mut state.last_build_yard, &mut order);
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                }
            }
        }
        // The input map's special-weapon controls, while the match runs (Armada II family; `special_hotkeys`).
        let mut special_keys = Vec::new();
        if !paused.as_deref().is_some_and(|p| p.0)
            && let Some(map) = stock::toggles::input_map(stock.as_deref())
        {
            let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            let hovered = hovered.as_deref().and_then(|h| h.0);
            for (control, stem) in special_hotkeys::special_controls(map) {
                if control.just_pressed(keys, mouse.as_deref().unwrap_or(&no_mouse), doubles) {
                    special_keys.extend(special_hotkeys::special_hotkey(&feed, &stem, hovered, shift));
                }
            }
        }
        for press in special_keys {
            state.placing = None;
            gave = true;
            match press {
                special_hotkeys::SpecialHotkey::Orders(orders) => {
                    state.targeting = None;
                    for order in orders {
                        issue_command(order, &mut queue, &mut issued, &mut targets);
                    }
                }
                special_hotkeys::SpecialHotkey::Pick(mode) => {
                    state.aim(&feed, mode, true);
                }
            }
        }
        if !gave && pressed.iter().any(|(action, _, fire)| *fire == stock::toggles::Fire::Press && matches!(action, Some(Action::Repair | Action::PriorityRepair))) {
            notices.write(Notice::new(Severity::Warn, tr("Select a ship that can be repaired")));
        }
    }
    for order in cancel::owed(&feed, stock.as_deref(), &withheld, &cancelled, &mut state, &queue.0) {
        issue_command(order, &mut queue, &mut issued, &mut targets);
    }
    if let Some(slot) = pd_hotkey_slot
        && clicked_pd_slot != Some(slot)
    {
        for order in model::press_commands(&feed, &Act::Special(slot)) {
            issue_command(order, &mut queue, &mut issued, &mut targets);
        }
    }
    if (command_profile == sta_content::Profile::Sta1Classic || profile.as_deref() == Some(&crate::shared::ui_profile::UiProfile::Armada1))
        && scene.is_none() && menu.as_deref().is_none_or(|menu| !menu.open)
        && let Some(keys) = keys.as_deref()
    {
        let hotkeys = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5];
        for (index, key) in hotkeys.into_iter().enumerate() {
            if !crate::shared::keys::plain_modifiers(keys) || !keys.just_pressed(key) { continue; }
            let Some(button) = stock::a1::speed::buttons(&feed, None).into_iter()
                .find(|b| b.cell == stock::a1::speed::RAIL_BASE + index && b.look == model::Look::Ready) else { continue };
            let position = match button.act {
                Act::RailSpecial(position) | Act::Target(TargetMode::RailSpecial(position)) => position,
                _ => continue,
            };
            if clicked_rail_position == Some(position) { continue; }
            match button.act {
                Act::Target(mode) => {
                    state.aim(&feed, mode, false);
                }
                act => for order in model::press_commands(&feed, &act) {
                    issue_command(order, &mut queue, &mut issued, &mut targets);
                },
            }
        }
    }
}

/// Says what the armed pick waits for.
fn say_armed(notices: &mut MessageWriter<Notice>, mode: TargetMode) {
    let text = match mode {
        TargetMode::Repair => tr("Repair: click a repair yard, or click empty space to choose a yard"),
        TargetMode::HeroTransport => tr("Click a destination for special transport"),
        _ => trf("{0}: click the map", &[&tr(&format!("{mode:?}"))]),
    };
    notices.write(Notice::new(Severity::Info, text));
}

fn issue_command(
    (kind, units): (CommandKind, Vec<EntityId>),
    queue: &mut CommandQueue,
    issued: &mut MessageWriter<OrderIssued>,
    targets: &mut OrderTargets,
) {
    if matches!(&kind, CommandKind::Order(Order::Stop { .. } | Order::StandDown { .. })) { clear_order_targets(targets, &units); }
    if let CommandKind::Order(o) = &kind
        && let Some(k) = OrderKind::of(o)
    {
        issued.write(OrderIssued { units, kind: k, to: OrderKind::destination(o) });
    }
    queue.0.push(kind);
}

/// Whether the armed pick takes patrol waypoints: Armada I's Patrol. While the waypoint key
/// (Tab) is held the command button lays points; letting it go orders a loop through exactly
/// those points, not the craft's position; a click of the other button is the ordinary pick
/// (measured on the original). Not modelled: points laid before Patrol is armed.
pub(crate) fn patrol_waypoints(feed: &HudFeed, mode: Option<TargetMode>) -> bool {
    mode == Some(TargetMode::Patrol) && feed.content.as_deref().is_some_and(|d| d.profile() == sta_content::Profile::Sta1Classic)
}

fn hand_patrol_pick(hud: Res<HudState>, feed: Res<HudFeed>, mut pick: ResMut<PatrolPick>) {
    pick.set_if_neq(PatrolPick(patrol_waypoints(&feed, hud.targeting)));
}

/// The selected craft a Patrol pick orders.
fn patrol_movers(feed: &HudFeed) -> Vec<EntityId> {
    feed.selected_units().into_iter()
        .filter(|unit| target_user(feed, TargetMode::Patrol, unit))
        .map(|unit| unit.id)
        .collect()
}

/// The click that places an armed build: the point on the ground under the
/// pointer, at the builder's height.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn place_on_click(
    mut state: ResMut<HudState>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    aim: Res<Aim>,
    pointer: Res<HudPointer>,
    feed: Res<HudFeed>,
    mut queue: ResMut<CommandQueue>,
    mut issued: MessageWriter<OrderIssued>,
    units: Targetable,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    mut targets: ResMut<OrderTargets>,
    bounds: Res<ghost::PlacementBounds>,
    placement: ghost::PlacementInputs,
    mut notices: MessageWriter<Notice>,
    (profile, strings, minimap, stock, where_point): (
        Option<Res<crate::shared::ui_profile::UiProfile>>,
        Option<Res<crate::shared::i18n::Strings>>,
        Query<&bevy::ui::RelativeCursorPosition, With<crate::ui::radar::RadarSquare>>,
        Option<Res<stock::StockState>>,
        Option<Res<crate::input::where_point::WherePoint>>,
    ),
) {
    let where_point = where_point.as_deref();
    // A right press on the minimap's square is the command button there (it aims the armed command
    // when released, `armed_from_minimap`), not STA64's cancel of the main view. Only where the aiming applies
    // (`minimap_aims`): on other content the press cancels as before and the click gives the ordinary minimap move.
    let on_minimap = minimap_aims(&feed) && minimap.iter().any(|r| r.cursor_over);
    if state.targeting != Some(TargetMode::Patrol) {
        state.waypoints.clear();
    }
    let laying = patrol_waypoints(&feed, state.targeting) && keys.as_ref().is_some_and(|k| k.pressed(KeyCode::Tab));
    // The command button disarms. Esc does not: it opens the in-game menu, and the command stays armed.
    if buttons
        .as_ref()
        .is_some_and(|b| b.just_pressed(MouseButton::Right) && !on_minimap && !laying)
    {
        state.placing = None;
        state.targeting = None;
        state.key_pick = false;
        return;
    }
    state.hold_aimed_weapon(&feed);
    if let Some(mode) = state.targeting {
        let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
        if !target_mode_available(&feed, mode) {
            state.targeting = None;
            state.key_pick = false;
            return;
        }
        // Armada II: a command key gives its order at once when the object under the cursor (or empty space) is
        // one the command's `dest` takes, else the command waits for a click (read from the executable, static).
        if std::mem::take(&mut state.key_pick) {
            let local = local.as_deref().and_then(|l| l.0);
            if let Some(a) = aim.0.filter(|_| !pointer.0)
                && stock::key_executes_at_once(stock.as_deref(), &feed, &Act::Target(mode),
                    unit_under_where(a.cursor, a.ray, &units, |t| pickable(&feed.view, local, t)))
                && let Some((orders, ids)) = order_at_aim(&feed, mode, a, &units, local, where_point)
            {
                issue_armed(&mut state, &mut queue, &mut issued, &mut targets, orders, ids);
                return;
            }
            say_armed(&mut notices, mode);
        }
        // The waypoint key let go: the patrol loops the points laid.
        if !laying && !state.waypoints.is_empty() {
            let ids = patrol_movers(&feed);
            let points = std::mem::take(&mut state.waypoints);
            let order = Order::Patrol { units: ids.clone(), points };
            issue_armed(&mut state, &mut queue, &mut issued, &mut targets, vec![order], ids);
            return;
        }
        let Some(buttons) = buttons.as_ref() else {
            return;
        };
        if laying && buttons.just_pressed(MouseButton::Right) && !pointer.0 {
            if let Some(at) = aim.0.and_then(|a| order_point(&feed, a, where_point)) {
                state.waypoints.push(at);
            }
            return;
        }
        if !buttons.just_pressed(MouseButton::Left) || pointer.0 {
            return;
        }
        let Some(a) = aim.0 else { return };
        if let Some((orders, ids)) = order_at_aim(&feed, mode, a, &units, local.as_deref().and_then(|l| l.0), where_point) {
            issue_armed(&mut state, &mut queue, &mut issued, &mut targets, orders, ids);
        } else if drops_pick(&feed, mode, a, &units, local.as_deref().and_then(|l| l.0)) {
            state.targeting = None;
        }
        return;
    }
    let Some(armed) = state.placing.clone() else {
        return;
    };
    if !commands::shared(&feed).build || model::builder(&feed).is_none_or(|u| u.id != armed.builder)
    {
        state.placing = None;
        return;
    }
    let Some(buttons) = buttons else { return };
    if !buttons.just_pressed(MouseButton::Left) || pointer.0 {
        return;
    }
    let (Some(a), Some(b)) = (aim.0, feed.view.unit(armed.builder)) else {
        return;
    };
    let Some(at) = ground_point(a.ray, b.pos.y.to_f32()) else { return };
    place_build(&mut state, &feed, &armed, at, &bounds, &placement, &mut queue, &mut issued, &mut targets, &mut notices, profile.as_deref(), strings.as_deref());
}

/// Send the orders of an armed pick, forget the old destination lines and disarm (the one path of the main
/// view's click and the minimap's).
fn issue_armed(state: &mut HudState, queue: &mut CommandQueue, issued: &mut MessageWriter<OrderIssued>, targets: &mut OrderTargets, orders: Vec<Order>, ids: Vec<EntityId>) {
    if let Some(kind) = orders.first().and_then(OrderKind::of) {
        issued.write(OrderIssued { units: ids.clone(), kind, to: orders.first().and_then(OrderKind::destination) });
    }
    // A new order replaces the old destination line (a move sets its own).
    clear_order_targets(targets, &ids);
    for order in orders {
        record_move_target(targets, &order);
        queue.0.push(CommandKind::Order(order));
    }
    state.targeting = None;
}

/// The armed build placed at `at` (the point on the ground at the builder's height): refused with a notice when it
/// is not affordable or the site is refused (the placement stays armed), else sent. The one path of the main view's
/// click and the minimap's.
#[allow(clippy::too_many_arguments)]
fn place_build(
    state: &mut HudState,
    feed: &HudFeed,
    armed: &Armed,
    at: SimVec3,
    bounds: &ghost::PlacementBounds,
    placement: &ghost::PlacementInputs,
    queue: &mut CommandQueue,
    issued: &mut MessageWriter<OrderIssued>,
    targets: &mut OrderTargets,
    notices: &mut MessageWriter<Notice>,
    profile: Option<&crate::shared::ui_profile::UiProfile>,
    strings: Option<&crate::shared::i18n::Strings>,
) {
    if !ghost::affordable(feed, armed) {
        let text = stock::a1::costs::refusal(feed, profile, strings, armed.what)
            .unwrap_or_else(|| tr("Cannot build: not enough resources"));
        notices.write(Notice::new(Severity::Warn, text));
        return;
    }
    // The sim's own rule, as the ghost shows it: a refused site keeps the
    // placement armed so the click can be tried again elsewhere.
    let (site_at, order) = match placement.order(feed, bounds.0.as_ref(), armed, at) {
        Ok(r) => r,
        Err(e) => {
            notices.write(Notice::new(Severity::Warn, tr(ghost::refusal(e))));
            return;
        }
    };
    // The new order's target replaces the destination line of the last one: the site the ghost shows.
    targets.0.insert(armed.builder, site_at);
    queue.0.push(CommandKind::Order(order));
    issued.write(OrderIssued {
        units: vec![armed.builder],
        kind: OrderKind::Build,
        to: None,
    });
    state.placing = None;
}

/// What an armed pick gives when the click is on the minimap at the map point `at` (x, z): the same decision as the
/// main view's click on open ground, with no object (a click over a unit's blip gives the point, never the unit:
/// read from the executable, static). So a command that needs an object (mine, colonize, transport, capture,
/// trade, an entity-aimed special weapon) is refused; a move is a warp move unless `plain` (Alt held, Armada I
/// content: `input::orders::minimap_plain`); an attack is an attack at the point (#1151), and a rally, a repair or
/// decommission "anywhere", a point-aimed special weapon use the ground decision. Patrol uses the map point; Guard needs a ward in the main view.
/// The point's height is `y` ([`crate::input::where_point::WhereRule::minimap_height`]).
pub(crate) fn minimap_target_order(feed: &HudFeed, mode: TargetMode, at: Vec2, y: f32, plain: bool) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let point = SimVec3::from_f32([at.x, y, at.y]);
    let (orders, ids) = target_order(feed, mode, None, Some(point))?;
    if mode != TargetMode::Move || plain {
        return Some((orders, ids));
    }
    let warped = orders
        .into_iter()
        .map(|o| match o {
            Order::Move { units, to, queue, .. } => Order::MoveWarp { units, to, queue },
            other => other,
        })
        .collect();
    Some((warped, ids))
}

/// Whether a click on the minimap aims an armed command: Armada II content only (read from that game's executable
/// only; INTERIM: Armada I's minimap rule is not read, Fleet Operations and Roots draw their minimap through the
/// hook, STA64's own content has no rule yet). Elsewhere the right press cancels the armed command as in the main
/// view and the click gives the ordinary minimap move, as before.
fn minimap_aims(feed: &HudFeed) -> bool {
    feed.content.as_deref().is_some_and(|d| d.profile() == sta_content::Profile::Sta2Classic)
}

/// A right-click on the minimap's map (the command button there) with an armed pick or placement: the armed
/// command is aimed at the map point through [`minimap_target_order`] (or, for a build, the placement rule at the
/// point on the ground at the builder's height: ground only, read from the executable, static). A refused click
/// keeps the command armed and does nothing: STA64's own rule, taken from the main view (what the original does
/// with an invalid action from the minimap is not in the evidence). Only where [`minimap_aims`] says so.
#[allow(clippy::too_many_arguments)]
fn armed_from_minimap(
    mut clicks: MessageReader<crate::ui::radar::RadarClick>,
    mut state: ResMut<HudState>,
    feed: Res<HudFeed>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut queue: ResMut<CommandQueue>,
    mut issued: MessageWriter<OrderIssued>,
    mut targets: ResMut<OrderTargets>,
    bounds: Res<ghost::PlacementBounds>,
    placement: ghost::PlacementInputs,
    mut notices: MessageWriter<Notice>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    strings: Option<Res<crate::shared::i18n::Strings>>,
    stock: Option<Res<stock::StockState>>,
    where_point: Option<Res<crate::input::where_point::WherePoint>>,
) {
    let points: Vec<Vec2> = clicks
        .read()
        .filter(|c| c.button == bevy::picking::pointer::PointerButton::Secondary && c.inside_map)
        .map(|c| c.at)
        .collect();
    let db = feed.content.as_deref();
    if points.is_empty() || !minimap_aims(&feed) {
        return;
    }
    let plain = keys.as_deref().is_some_and(|k| crate::input::orders::minimap_plain(k, db)) || !crate::sim_link::warp_allowed(&feed.view, db);
    state.hold_aimed_weapon(&feed);
    for at in points {
        if let Some(mode) = state.targeting {
            let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
            if !target_mode_available(&feed, mode) {
                state.targeting = None;
                return;
            }
            let rule = crate::input::where_point::WhereRule::of(feed.content.as_deref(), feed.view.attrs.map_depth);
            let y = rule.minimap_height(where_point.as_deref().map_or(0.0, |w| w.y), mode == TargetMode::Move && !plain);
            if let Some((orders, ids)) = minimap_target_order(&feed, mode, at, y, plain) {
                issue_armed(&mut state, &mut queue, &mut issued, &mut targets, orders, ids);
            }
        } else if let Some(armed) = state.placing.clone() {
            if !commands::shared(&feed).build || model::builder(&feed).is_none_or(|u| u.id != armed.builder) {
                state.placing = None;
                return;
            }
            let Some(b) = feed.view.unit(armed.builder) else { return };
            let ground = SimVec3::from_f32([at.x, b.pos.y.to_f32(), at.y]);
            place_build(&mut state, &feed, &armed, ground, &bounds, &placement, &mut queue, &mut issued, &mut targets, &mut notices, profile.as_deref(), strings.as_deref());
        }
    }
}

/// Whether a refused click at `aim` also drops the armed pick: an Armada I transport pick
/// on a transport target that no carrier is in range of (measured on the original).
fn drops_pick(feed: &HudFeed, mode: TargetMode, aim: crate::input::select::AimState, units: &Targetable, local: Option<sta_sim::PlayerId>) -> bool {
    mode == TargetMode::Transport
        && unit_under_where(aim.cursor, aim.ray, units, |t| pickable(&feed.view, local, t)).is_some_and(|target| {
            let carriers = commands::transporters(feed, &feed.own_selection(), false);
            transport_target(feed, target) && !carriers.is_empty() && !carriers.contains(&target)
                && commands::in_transport_range(feed, carriers, target).is_empty()
        })
}

/// The same picked unit, visibility gate and ground height used by a left click and its cursor.
fn order_at_aim(
    feed: &HudFeed,
    mode: TargetMode,
    aim: crate::input::select::AimState,
    units: &Targetable,
    local: Option<sta_sim::PlayerId>,
    where_point: Option<&crate::input::where_point::WherePoint>,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let target = unit_under_where(aim.cursor, aim.ray, units, |t| pickable(&feed.view, local, t));
    target_order(feed, mode, target, order_point(feed, aim, where_point))
}

/// The point an armed pick on open ground is aimed at: the main view's order point with its height
/// (`input::where_point`), or, where the input plugin does not run (a headless render), the point on the plane at
/// the selection's mean height.
fn order_point(feed: &HudFeed, aim: crate::input::select::AimState, where_point: Option<&crate::input::where_point::WherePoint>) -> Option<SimVec3> {
    if let Some(w) = where_point {
        return w.point.map(|p| SimVec3::from_f32(p.to_array()));
    }
    let heights: Vec<f32> = feed.own_selection().iter().filter_map(|id| feed.view.unit(*id).map(|u| u.pos.y.to_f32())).collect();
    let y = if heights.is_empty() { 0.0 } else { heights.iter().sum::<f32>() / heights.len() as f32 };
    ground_point(aim.ray, y)
}

/// The cursor of an armed pick, `valid` when a click would give an order (the table of
/// `input::context::decide`). Armed Attack over open space or an own unit is an attack at that point or on that
/// unit and shows the attack cursor (measured, #1151).
pub(crate) fn armed_cursor_name(mode: TargetMode, valid: bool) -> &'static str {
    use crate::ui::cursor::{CursorAction as A, action_cursor};
    // The action table's rows (Armada II: read from the executable, static); the invalid column when refused.
    let row = match mode {
        TargetMode::Move => Some(A::Go),
        TargetMode::Attack => Some(A::Attack),
        TargetMode::Patrol => Some(A::Patrol),
        TargetMode::Guard => Some(A::Guard),
        TargetMode::Mine => Some(A::Mine),
        TargetMode::Colonize => Some(A::Colonize),
        TargetMode::Transport | TargetMode::HeroTransport => Some(A::Transport),
        TargetMode::TransportAttack => Some(A::TransportAttack),
        TargetMode::Repair | TargetMode::RepairOther => Some(A::RepairOther),
        TargetMode::TradeSource => Some(A::StartTrade),
        TargetMode::TradeDestination => Some(A::EndTrade),
        TargetMode::Rally => Some(A::SetRallyPoint),
        TargetMode::Decommission => Some(A::Decommission),
        TargetMode::Special(_) | TargetMode::WeaponPick(_) | TargetMode::RailSpecial(_) => None,
    };
    match (mode, row, valid) {
        // INTERIM: the table has no invalid name for these two rows (the first row's cursor is drawn for them
        // with Armada II content); the move refusal stays as before for every content until the callers
        // (`input::context`) know the content's profile.
        (TargetMode::Rally | TargetMode::Decommission, _, false) => "c_nomove",
        (_, Some(row), valid) => action_cursor(row, !valid),
        // INTERIM: a special weapon's armed cursor is the attack cursor and its refusal (the original's table has its
        // own special-weapon pair; the Armada I and other games' special abilities are not read).
        (_, None, true) => "c_attack",
        (_, None, false) => "c_noattack",
    }
}

/// Armed picks take precedence over the context cursor, which ran in GameSet::Input.
#[allow(clippy::too_many_arguments)]
fn armed_cursor(
    state: Res<HudState>,
    aim: Res<Aim>,
    pointer: Res<HudPointer>,
    feed: Res<HudFeed>,
    units: Targetable,
    local: Option<Res<crate::shared::local_player::LocalPlayer>>,
    bounds: Res<ghost::PlacementBounds>,
    placement: ghost::PlacementInputs,
    mut wanted: ResMut<crate::ui::cursor::WantedCursor>,
    stock: Option<Res<stock::StockState>>,
    where_point: Option<Res<crate::input::where_point::WherePoint>>,
) {
    if state.targeting.is_none() && state.placing.is_none() { return; }
    if pointer.0 { wanted.0 = crate::ui::cursor::DEFAULT; return; }
    let Some(a) = aim.0 else { wanted.0 = crate::ui::cursor::DEFAULT; return };
    if let Some(mode) = state.targeting {
        let feed = stock::action_feed(stock.as_deref(), &feed, &Act::Target(mode));
        wanted.0 = armed_cursor_name(mode, order_at_aim(&feed, mode, a, &units, local.as_deref().and_then(|l| l.0), where_point.as_deref()).is_some());
    } else if let Some(armed) = state.placing.as_ref() {
        let valid = feed.view.unit(armed.builder)
            .and_then(|b| ground_point(a.ray, b.pos.y.to_f32()))
            .is_some_and(|at| ghost::affordable(&feed, armed)
                && placement.order(&feed, bounds.0.as_ref(), armed, at).is_ok());
        wanted.0 = if valid { "c_build" } else { "c_nobuild" };
    }
}

fn target_user(feed: &HudFeed, mode: TargetMode, unit: &sta_sim::UnitView) -> bool {
    unit.owner == feed.player && model::finished(unit) && unit.hull[0] > sta_sim::Fixed::ZERO
        && !unit.flags.contains(UnitFlags::DYING) && feed.def(unit).is_some_and(|def| match mode {
            TargetMode::Guard | TargetMode::Patrol => commands::can_move(def, unit),
            TargetMode::RepairOther => def.class.0 == "repairship",
            _ => false,
        })
}

/// Whether a special of `kind` is aimed by a map pick and one of `members` (unit and slot) may be ordered to fire it.
fn aimed_ready(feed: &HudFeed, kind: sta_sim::specials::SpecialKind, members: &[(EntityId, u8)]) -> bool {
    matches!(kind, sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam | sta_content::A1SpecialKind::Stasis))
        && feed.content.as_deref().is_some_and(|db| members.iter().any(|&(id, slot)|
            sta_sim::specials::a1_special_ready(&feed.view, db, id, slot)))
        || matches!(kind, sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Entity | sta_content::A2Target::Point))
            && feed.content.as_deref().is_some_and(|db| members.iter().any(|&(id, slot)|
                // Armada II family: a pick starts with any giver, ready or not ([`commands::special_givers`]).
                if db.profile().is_armada2() {
                    sta_sim::specials::a2_special_takes_order(&feed.view, db, id, slot)
                } else {
                    sta_sim::specials::a2_special_ready(&feed.view, db, id, slot)
                }))
        || (kind == sta_sim::specials::SpecialKind::Replace && model::special_targeted(feed, members) == Some(true))
}

fn target_mode_available(feed: &HudFeed, mode: TargetMode) -> bool {
    if matches!(mode, TargetMode::Guard | TargetMode::Patrol | TargetMode::RepairOther) {
        return feed.selected_units().into_iter().any(|unit| target_user(feed, mode, unit));
    }
    let c = commands::shared(feed);
    match mode {
        TargetMode::Move => c.move_order,
        TargetMode::Guard | TargetMode::Patrol | TargetMode::RepairOther => unreachable!("handled above"),
        TargetMode::Attack => c.attack,
        TargetMode::Mine => c.mine,
        TargetMode::Rally => c.rally,
        TargetMode::Colonize => c.colonize,
        TargetMode::Transport => commands::transport_can_aim(feed, &c),
        TargetMode::HeroTransport => feed.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic)
            && feed.selected_units().into_iter().any(|u| u.owner == feed.player && u.hull[0] > sta_core::Fixed::ZERO
                && !u.flags.contains(UnitFlags::DYING) && feed.view.a1_hero_flags.can_arm(u.id)),
        TargetMode::TransportAttack => c.transport_attack_ready,
        TargetMode::Repair => c.repair,
        TargetMode::Decommission => c.decommission,
        TargetMode::RailSpecial(position) => stock::a1::speed::special_can_aim(feed, position),
        TargetMode::Special(key) => c.specials.iter().any(|&(s, kind)| s == key && aimed_ready(feed, kind, &commands::special_members(feed, key))),
        TargetMode::WeaponPick(weapon) => special_hotkeys::weapon_special(feed, weapon)
            .is_some_and(|special| aimed_ready(feed, special.kind, &special.members)),
        TargetMode::TradeSource | TargetMode::TradeDestination => feed.own_selection().iter().any(|id| {
            feed.view.unit(*id).is_some_and(|u| feed.cargo_ship(u))
        }),
    }
}

/// For the headless mission run: the Armada I rail's transport button for `feed`'s selection (its look,
/// `None` without the button) and the orders its pick sends on a click at `target`.
pub fn a1_rail_transport(feed: &HudFeed, target: EntityId) -> (Option<model::Look>, Option<Vec<Order>>) {
    let look = stock::a1::speed::buttons(feed, None).into_iter()
        .find(|b| b.act == Act::Target(TargetMode::Transport)).map(|b| b.look);
    (look, target_order(feed, TargetMode::Transport, Some(target), None).map(|(orders, _)| orders))
}

/// Whether the player may pick `id` to guard: a live craft or station. Armada I takes any owner's,
/// an enemy's included (measured on the original); elsewhere an enemy's is refused, as the sim
/// refuses it. Empty space is no ward: the pick stays armed (measured).
fn guard_ward(feed: &HudFeed, id: EntityId) -> bool {
    let (Some(u), Some(db)) = (feed.view.unit(id), feed.content.as_deref()) else { return false };
    let Some(def) = db.unit(u.def) else { return false };
    sta_sim::orders::can_guard(Some(db), EntityKind::of_def(def), u.def)
        && model::finished(u) && u.hull[0] > sta_sim::Fixed::ZERO
        && !u.flags.contains(UnitFlags::DYING)
        && (db.profile() == sta_content::Profile::Sta1Classic || !enemy_target(feed, u.owner))
}

/// Resolve a grid target against the current view, after capability and ownership checks.
fn target_order(
    feed: &HudFeed,
    mode: TargetMode,
    target: Option<EntityId>,
    point: Option<SimVec3>,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    if !target_mode_available(feed, mode) { return None; }
    let mut ids = feed.own_selection();
    if matches!(mode, TargetMode::Guard | TargetMode::Patrol | TargetMode::RepairOther) {
        ids.retain(|&id| feed.view.unit(id).is_some_and(|u| target_user(feed, mode, u)));
    }
    let orders = match mode {
        TargetMode::Move => {
            // One order for the whole selection: the sim's group record places the craft (the client sends no offsets).
            let picked: Vec<EntityId> = ids.iter().copied().filter(|id| feed.view.unit(*id).is_some()).collect();
            if picked.is_empty() { return None; }
            vec![Order::Move { units: picked, to: point?, queue: false, mode: None }]
        }
        TargetMode::Attack => match target.filter(|&id| !(ids.len() == 1 && ids[0] == id)) {
            Some(id) => {
                let u = feed.view.unit(id)?;
                if u.flags.contains(UnitFlags::DYING) || u.hull[1] <= sta_sim::Fixed::ZERO { return None; }
                let any_owner = feed.content.as_deref().filter(|db| sta_sim::context::armed_attack_takes_any_owner(db.profile()));
                let refused = match any_owner {
                    Some(db) => sta_sim::context::attack_refuses_planet(db, &feed.view, &ids, id),
                    // An own unit is attacked as an enemy is. INTERIM, not established: an ally's or a neutral's stays refused.
                    None => u.owner != feed.player && !enemy_target(feed, u.owner),
                };
                if refused { return None; }
                vec![Order::Attack { units: ids.clone(), target: id }]
            }
            // Open space, or the one selected unit itself: an attack at the point under the pointer (Armada II:
            // the unit's own action over a point in attack mode is an attack at that point, and a unit gives no
            // action over itself, so the point under it is taken; read from the executable, static; the
            // cursor over open space is measured).
            None => vec![Order::AttackPoint { units: ids.clone(), at: point? }],
        },
        TargetMode::Mine => {
            let id = target?;
            let u = feed.view.unit(id)?;
            let db = feed.content.as_deref()?;
            let def = db.unit(u.def)?;
            if def.fleet_policy.ignore_interface { return None; }
            let miners = if !EntityKind::mineable_def(def) {
                // A freighter with a weapon for ships mines an enemy craft by attacking it.
                ids.iter().copied().filter(|&m| sta_sim::context::mines_ships(db, &feed.view, m, id)).collect()
            } else if u.flags.contains(UnitFlags::DYING) {
                return None;
            } else {
                commands::miners(feed, &ids, def)
            };
            if miners.is_empty() { return None; }
            // Only the miners take part: they are the units the order is reported for and whose targets are cleared.
            ids = miners.clone();
            vec![Order::Mine { units: miners, node: id }]
        }
        TargetMode::Colonize => {
            let planet = target?;
            if !colonizable_by(feed, planet) { return None; }
            let mut ships = commands::colony_ships(feed, &ids);
            let target = feed.view.unit(planet)?;
            if target.owner != sta_sim::world::NEUTRAL && target.owner != feed.player {
                let db = feed.content.as_deref()?;
                ships.retain(|&ship| feed.view.unit(ship).and_then(|u| db.unit(u.def))
                    .is_some_and(|def| sta_sim::colony::can_cleanse(db, def)));
            }
            if ships.is_empty() { return None; }
            // Only the colony ships take part, as with Mine.
            ids = ships.clone();
            vec![Order::Colonize { units: ships, planet }]
        }
        TargetMode::Transport | TargetMode::TransportAttack => {
            let id = target?;
            if !transport_target(feed, id) { return None; }
            let attack = mode == TargetMode::TransportAttack;
            // The target is never its own carrier (the sim drops it too); nothing left, nothing to send.
            let carriers: Vec<EntityId> = commands::transporters(feed, &ids, attack)
                .into_iter().filter(|c| *c != id).collect();
            let carriers = commands::in_transport_range(feed, carriers, id);
            if carriers.is_empty() { return None; }
            // The sim checks range, shields and the target's side for both commands.
            ids = carriers.clone();
            vec![Order::Transport { units: carriers, target: id, attack }]
        }
        TargetMode::HeroTransport => {
            let destination = target?;
            let db = feed.content.as_deref()?;
            let source = ids.iter().copied().find(|&source|
                sta_sim::a1_hero_flags::valid_target(&feed.view, db, feed.player, source, destination))?;
            ids = vec![source];
            vec![Order::TransportHero { source, destination }]
        }
        TargetMode::TradeSource | TargetMode::TradeDestination => {
            let id = target?;
            let station = feed.view.unit(id)?;
            let db = feed.content.as_deref()?;
            let station_def = db.unit(station.def)?;
            if !station.owner.is_player() || station.hull[0] <= sta_core::Fixed::ZERO
                || station.flags.contains(UnitFlags::DYING) || !model::finished(station)
                || !feed.can_trade(station) || station_def.trade_station.is_none()
            {
                return None;
            }
            let ships: Vec<EntityId> = ids.iter().copied().filter(|ship| feed.view.unit(*ship).is_some_and(|u| feed.cargo_ship(u))).collect();
            if ships.is_empty() { return None; }
            ids = ships.clone();
            let action = if mode == TargetMode::TradeSource {
                sta_sim::command::TradeAction::Source(id)
            } else {
                sta_sim::command::TradeAction::Destination(id)
            };
            vec![Order::Trade { units: ships, action }]
        }
        TargetMode::Repair => {
            // SIM-41: repair ships aimed at a ship that is not a yard repair it with their beam.
            if let (Some(t), Some(db)) = (target, feed.content.as_deref())
                && !repair_yard(feed, t)
            {
                let rships: Vec<EntityId> = ids.iter().copied().filter(|&id| id != t && feed.view.unit(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.class.0.eq_ignore_ascii_case("repairship"))).collect();
                if !rships.is_empty() {
                    ids = rships.clone();
                    return Some((vec![Order::Repair { units: rships, yard: Some(t) }], ids));
                }
            }
            let ships = commands::repairers(feed, &ids);
            if ships.is_empty() { return None; }
            // A yard under the cursor is the one asked for; anywhere else the sim picks the best (SIM-40).
            // Whether the ship needs repair and the yard repairs is the sim's to judge.
            let yard = target.filter(|&id| repair_yard(feed, id));
            if target.is_some() && yard.is_none() && point.is_none() { return None; }
            ids = ships.clone();
            vec![Order::Repair { units: ships, yard }]
        }
        TargetMode::RepairOther => {
            let target = target?;
            let unit = feed.view.unit(target)?;
            if !sta_sim::context::is_friend(&feed.view, feed.player, unit.owner)
                || unit.hull[0] <= sta_sim::Fixed::ZERO || unit.flags.contains(UnitFlags::DYING)
                || !feed.def(unit).is_some_and(|def| EntityKind::of_def(def) == EntityKind::Craft)
            {
                return None;
            }
            ids.retain(|&id| id != target);
            if ids.is_empty() { return None; }
            vec![Order::Repair { units: ids.clone(), yard: Some(target) }]
        }
        TargetMode::Decommission => {
            // A yard under the cursor is the one asked for; anywhere else the sim picks, or recycles in place.
            let own: Vec<EntityId> = ids.iter().copied().filter(|&id| feed.view.unit(id).is_some_and(|u| u.owner == feed.player)).collect();
            if own.is_empty() { return None; }
            let yard = target.filter(|&id| decommission_yard(feed, id));
            if target.is_some() && yard.is_none() && point.is_none() { return None; }
            ids = own.clone();
            vec![Order::Decommission { units: own, yard }]
        }
        TargetMode::Patrol => {
            // One order a craft: its loop runs between where it is now and the point clicked
            // (measured on the original). Any point on the ground, also over a unit.
            let to = point?;
            let orders: Vec<Order> = ids.iter().filter_map(|&id| feed.view.unit(id))
                .filter(|u| u.pos != to)
                .map(|u| Order::Patrol { units: vec![u.id], points: vec![u.pos, to] })
                .collect();
            if orders.is_empty() { return None; }
            orders
        }
        TargetMode::Guard => {
            let ward = target?;
            if !guard_ward(feed, ward) { return None; }
            let guards: Vec<EntityId> = ids.iter().copied().filter(|&id| id != ward).collect();
            if guards.is_empty() { return None; }
            ids = guards.clone();
            vec![Order::Guard { units: guards, ward }]
        }
        TargetMode::Rally => {
            let at = match target.and_then(|id| feed.view.unit(id).filter(|u| !u.flags.contains(UnitFlags::DYING)).map(|_| id)) {
                Some(id) => Target::Entity(id),
                None => Target::Point(point?),
            };
            vec![Order::Rally { builders: ids.clone(), at }]
        }
        TargetMode::Special(key) => {
            let special = commands::palette_specials(feed).into_iter().find(|s| s.key == key)?;
            return special_target_orders(feed, &special, target, point);
        }
        TargetMode::WeaponPick(weapon) => return special_target_orders(feed, &special_hotkeys::weapon_special(feed, weapon)?, target, point),
        TargetMode::RailSpecial(position) => return stock::a1::speed::special_orders(feed, position, target, point),
    };
    Some((orders, ids))
}

/// The orders a pick of `target` (an object) or `point` gives for the aimed special `special`: its givers,
/// each at its own slot.
fn special_target_orders(
    feed: &HudFeed,
    special: &commands::PaletteSpecial,
    target: Option<EntityId>,
    point: Option<SimVec3>,
) -> Option<(Vec<Order>, Vec<EntityId>)> {
    let kind = special.kind;
    let mut members = commands::special_givers(feed, special, commands::SpecialPress::Aimed);
    let at = match kind {
        sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Stasis) => Target::Point(point?),
        sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Point) => {
            if let Some(target) = target && feed.content.as_deref().is_some_and(|db| {
                members.iter().all(|&(id, slot)| sta_sim::specials::a2_special_can_snap_to_entity(&feed.view, db, id, slot))
            }) {
                Target::Entity(target)
            } else {
                Target::Point(point?)
            }
        }
        sta_sim::specials::SpecialKind::A1(sta_content::A1SpecialKind::Gemini | sta_content::A1SpecialKind::EngineeringTeam) => {
            let id = target?;
            let u = feed.view.unit(id)?;
            if u.flags.contains(UnitFlags::DYING) { return None; }
            Target::Entity(id)
        }
        sta_sim::specials::SpecialKind::A2(sta_content::A2Target::Entity) => {
            let id = target?;
            let u = feed.view.unit(id)?;
            if u.flags.contains(UnitFlags::DYING) { return None; }
            Target::Entity(id)
        }
        _ => match target.and_then(|id| feed.view.unit(id).filter(|u| !u.flags.contains(UnitFlags::DYING)).map(|_| id)) {
            Some(id) => Target::Entity(id),
            None => Target::Point(point?),
        },
    };
    // Armada II family: with two or more units selected, a selected unit that is the pick's target does not fire
    // at itself; the others do (read from the executables and the hooks, static).
    if let Target::Entity(picked) = at
        && feed.content.as_deref().is_some_and(|db| db.profile().is_armada2())
        && feed.own_selection().len() >= 2
    {
        members.retain(|&(id, _)| id != picked);
    }
    if members.is_empty() { return None; }
    if matches!(kind, sta_sim::specials::SpecialKind::A1(_))
        && !members.iter().any(|&(id, slot)| feed.content.as_deref().is_some_and(|db|
            sta_sim::specials::a1_special_target_ok(&feed.view, db, id, slot, at))) {
        return None;
    }
    if matches!(kind, sta_sim::specials::SpecialKind::A2(_))
        && !members.iter().any(|&(id, slot)| feed.content.as_deref().is_some_and(|db|
            sta_sim::specials::a2_special_target_ok(&feed.view, db, id, slot, at))) {
        return None;
    }
    Some((model::special_orders(&members, at), members.iter().map(|&(id, _)| id).collect()))
}

/// A yard the HUD may name in `Order::Decommission`: a live, finished station of the player's own that
/// takes decommissioned ships (`decommissionFacility` as the loader resolves it per profile; the sim's gate, SIM-45, read from the view).
fn decommission_yard(feed: &HudFeed, id: EntityId) -> bool {
    let (Some(db), Some(y)) = (feed.content.as_deref(), feed.view.unit(id)) else { return false };
    !y.flags.contains(UnitFlags::DYING)
        && y.hull[0] > sta_sim::Fixed::ZERO
        && y.progress.is_none_or(|p| p >= sta_sim::Fixed::ONE)
        && y.owner == feed.player
        && db.unit(y.def).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Station && d.repair.decommission_facility == Some(true))
}

/// A live, finished repair yard the selected ships may use.
fn repair_yard(feed: &HudFeed, id: EntityId) -> bool {
    feed.content.as_deref().is_some_and(|db| sta_sim::context::repair_yard_for(db, &feed.view, feed.player, id))
}

/// A live, crew-capable ship or station. Armada I also excludes Gemini copies.
fn transport_target(feed: &HudFeed, target: EntityId) -> bool {
    let (Some(db), Some(t)) = (feed.content.as_deref(), feed.view.unit(target)) else { return false };
    let Some(def) = db.unit(t.def) else { return false };
    !t.flags.contains(UnitFlags::DYING)
        && t.hull[0] > sta_sim::Fixed::ZERO
        && matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station)
        && def.planet_role.is_none()
        && t.crew.is_some_and(|c| c[1] >= sta_sim::Fixed::ONE)
        && (db.profile() != sta_content::Profile::Sta1Classic || feed.view.a1_specials.copies.binary_search(&target).is_err())
}

/// The sim's `Order::Colonize` gate on the planet, read from the view: a live
/// colonizable Producer planet with no colonizer yet. Ship eligibility for
/// colonizing a foreign planet is checked separately.
/// Evidence: the sim's gate (SIM-30), unchanged and shared with the HUD; read from the sim's stated rule.
fn colonizable_by(feed: &HudFeed, planet: EntityId) -> bool {
    let (Some(db), Some(p)) = (feed.content.as_deref(), feed.view.unit(planet)) else { return false };
    !p.flags.contains(UnitFlags::DYING)
        && p.hull[0] > sta_sim::Fixed::ZERO
        && db.unit(p.def).is_some_and(|d| sta_sim::colony::is_colonizable_planet(db, d))
        && !feed.view.colonies.iter().any(|c| c.id == planet && c.colonizer.is_some())
}

fn enemy_target(feed: &HudFeed, owner: sta_sim::PlayerId) -> bool {
    if owner == feed.player || !owner.is_player() { return false; }
    let mine = feed.view.player(feed.player);
    let theirs = feed.view.player(owner);
    if let (Some(m), Some(t)) = (mine, theirs)
        && m.team == t.team { return false; }
    let relation = mine.and_then(|m| m.relations.iter().find(|(id, _)| *id == owner).map(|(_, relation)| *relation))
        .or_else(|| theirs.and_then(|t| t.relations.iter().find(|(id, _)| *id == feed.player).map(|(_, relation)| *relation)));
    match relation {
        Some(sta_sim::view::Relation::Enemy) | None => true,
        Some(_) => false,
    }
}

fn record_move_target(targets: &mut OrderTargets, order: &Order) {
    if let Order::Move { units, to, .. } = order {
        for id in units { targets.0.insert(*id, *to); }
    }
}

fn clear_order_targets(targets: &mut OrderTargets, units: &[EntityId]) {
    for id in units { targets.0.remove(id); }
}

fn ground_point(ray: Ray3d, y: f32) -> Option<SimVec3> {
    let dir = *ray.direction;
    if dir.y.abs() < 1e-4 {
        return None;
    }
    let t = (y - ray.origin.y) / dir.y;
    if t <= 0.0 {
        return None;
    }
    let hit = ray.origin + dir * t;
    Some(SimVec3::from_f32([hit.x, y, -hit.z]))
}

#[cfg(test)]
mod target_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use sta_sim::view::{PlayerView, Relation, UnitView};
    use sta_sim::{Fixed, PlayerId, TeamId, WorldView};
    use std::sync::Arc;
    use crate::input::select::AimState;
    use crate::render::units::SelectRadius;
    use crate::sim_link::SimEntity;
    use crate::sim_link::CommandQueue;

    fn feed(selected: &[u32]) -> HudFeed {
        let db = sta_content::fake::db();
        let make = |id, odf, owner| UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(owner),
            pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        HudFeed {
            view: Arc::new(WorldView { units: vec![make(1, "fx_cruiser", 1), make(2, "fx_miner", 1), make(3, "fx_yard", 1), make(4, "fx_cruiser", 2), make(5, "fx_moon", 255)], ..Default::default() }),
            player: PlayerId(1), selected: selected.iter().copied().map(EntityId).collect(), content: Some(Arc::new(db)), ..Default::default()
        }
    }

    /// `feed` under Armada I's game family.
    fn a1_feed(selected: &[u32]) -> HudFeed {
        let fake = sta_content::fake::db();
        let profile = sta_content::Profile::Sta1Classic;
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        HudFeed { content: Some(Arc::new(builder.build().unwrap())), ..feed(selected) }
    }

    #[test]
    fn patrol_and_guard_picks_give_their_orders_and_cursors() {
        let at = SimVec3::from_f32([10.0, 0.0, 20.0]);
        let p = Some(at);
        for f in [feed(&[1]), a1_feed(&[1])] {
            assert!(target_mode_available(&f, TargetMode::Patrol) && target_mode_available(&f, TargetMode::Guard));
            // Patrol: each craft loops between where it is and the point clicked.
            let (orders, ids) = target_order(&f, TargetMode::Patrol, Some(EntityId(4)), p).unwrap();
            assert!(matches!(orders.as_slice(), [Order::Patrol { units, points }] if units == &[EntityId(1)] && points == &[SimVec3::ZERO, at]), "{orders:?}");
            assert_eq!(ids, [EntityId(1)]);
            // Guard: an own station or craft; empty space and a moon give nothing (the pick stays armed).
            assert!(matches!(target_order(&f, TargetMode::Guard, Some(EntityId(3)), p).unwrap().0.as_slice(),
                [Order::Guard { units, ward: EntityId(3) }] if units == &[EntityId(1)]));
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(2)), p).is_some());
            assert!(target_order(&f, TargetMode::Guard, None, p).is_none());
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(5)), p).is_none());
            assert!(target_order(&f, TargetMode::Guard, Some(EntityId(1)), p).is_none(), "not its own ward");
        }
        // An enemy craft is a ward in Armada I (measured), not elsewhere (the sim refuses it).
        assert!(target_order(&a1_feed(&[1]), TargetMode::Guard, Some(EntityId(4)), p).is_some());
        assert!(target_order(&feed(&[1]), TargetMode::Guard, Some(EntityId(4)), p).is_none());
        // Stations get neither.
        assert!(!target_mode_available(&a1_feed(&[3]), TargetMode::Patrol));
        assert!(!target_mode_available(&a1_feed(&[3]), TargetMode::Guard));
        assert_eq!(armed_cursor_name(TargetMode::Patrol, true), "c_patrol");
        assert_eq!(armed_cursor_name(TargetMode::Guard, true), "c_guard");
        assert_eq!(armed_cursor_name(TargetMode::Guard, false), crate::ui::cursor::FIRST_ROW);
    }

    fn trade_feed() -> HudFeed {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" {
                unit.raw = Arc::new(sta_odf::resolve("fx_cruiser", &mut |_| Some("cargo_ship = 1".into())).unwrap());
                unit.trade_cargo_capacity = Some(Fixed::from_int(150));
            }
            if unit.odf == "fx_yard" {
                unit.trade_station = Some(sta_content::TradeStationDef {
                    transfer_rate: Fixed::ONE, profit_share: Fixed::ZERO, goods: Vec::new(),
                });
            }
            builder = builder.unit(unit);
        }
        let db = Arc::new(builder.build().unwrap());
        let make = |id, odf| UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner: PlayerId(if id == 1 { 1 } else { 2 }),
            pos: SimVec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO,
            hull: [Fixed::ONE; 2], shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        HudFeed {
            view: Arc::new(WorldView { units: vec![make(1, "fx_cruiser"), make(3, "fx_yard")], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        }
    }

    #[test]
    fn authored_start_trade_target_dispatches_in_ecs_to_a_finished_station() {
        use crate::ui::hud::stock::commands::{NativeCommand, NativeCommands};

        let feed = trade_feed();
        let mut native = NativeCommands::default();
        native.groups.push("trade".into());
        native.commands.insert("strade".into(), NativeCommand {
            odf: "strade.odf".into(), command: "START_TRADE".into(), button: "strade".into(),
            preferred: Some([0, 0]), menu: Some("trade".into()), source: vec!["cargo_ship".into()], param: None,
            ..Default::default()
        });
        let authored = stock::buttons(&feed, Page::Native(0), &native);
        assert!(authored.iter().any(|button| button.act == Act::Target(TargetMode::TradeSource)));

        let mut app = click_app(feed, HudState { targeting: Some(TargetMode::TradeSource), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(3)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Trade { units, action: sta_sim::command::TradeAction::Source(EntityId(3)) })]
                if units == &[EntityId(1)]));

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::TradeDestination);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset(MouseButton::Left);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Trade { units, action: sta_sim::command::TradeAction::Destination(EntityId(3)) })]
                if units == &[EntityId(1)]));
    }

    fn player(id: u8, team: u8, relation: Option<Relation>) -> PlayerView {
        PlayerView { crew: None, id: PlayerId(id), team: TeamId(team), resources: Vec::new(), officers: [Fixed::ZERO; 2], eliminated: false,
            relations: relation.map(|r| vec![(PlayerId(if id == 1 { 2 } else { 1 }), r)]).unwrap_or_default() }
    }

    fn mine_available(f: &HudFeed) -> bool { target_mode_available(f, TargetMode::Mine) }

    #[test]
    fn roots_transport_attack_uses_only_ready_zero_weld_carriers() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Fo4)
            .features(sta_content::Profile::Fo4.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.transport.welding_anim_speed = Some(Fixed::ZERO); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1, 2]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let view = Arc::make_mut(&mut f.view);
        view.units[0].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
        view.units[1].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
        view.units[3].crew = Some([Fixed::from_int(30), Fixed::from_int(50)]);
        view.units[3].shields = [[Fixed::from_int(50), Fixed::from_int(50)]; 4];
        view.players = vec![player(1, 1, None), player(2, 2, None)];
        assert_eq!(armed_cursor_name(TargetMode::TransportAttack, true), "c_capture");
        assert_eq!(armed_cursor_name(TargetMode::TransportAttack, false), "c_nocapture");
        assert!(matches!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(4)), None),
            Some((orders, ids)) if ids == vec![EntityId(1)]
                && matches!(orders.as_slice(), [Order::Transport { units, target: EntityId(4), attack: true }] if units == &[EntityId(1)])));
        assert!(matches!(target_order(&f, TargetMode::Transport, Some(EntityId(4)), None),
            Some((orders, _)) if matches!(orders.as_slice(), [Order::Transport { attack: false, .. }])));
        f.selected = vec![EntityId(2)];
        assert!(!target_mode_available(&f, TargetMode::TransportAttack));
        assert!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(4)), None).is_none());
        f.selected = vec![EntityId(1)];
        assert!(target_order(&f, TargetMode::TransportAttack, Some(EntityId(1)), None).is_none());
    }

    #[test]
    fn repair_targets_a_repair_yard_or_lets_the_sim_choose() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" { unit.repair.repair_facility = Some(true); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1, 3]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        assert!(target_mode_available(&f, TargetMode::Repair), "a craft that can move is selected");
        // The yard under the cursor is named; only the craft of the mixed selection go.
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(3)), p), Some((orders, ids))
            if ids == vec![EntityId(1)] && matches!(orders.as_slice(), [Order::Repair { units, yard: Some(EntityId(3)) }] if units == &[EntityId(1)])));
        // Open space: the sim picks the best yard.
        assert!(matches!(target_order(&f, TargetMode::Repair, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Repair { yard: None, .. }])));
        // An enemy ship is no yard: the sim picks instead.
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Repair { yard: None, .. }])));
        // A station alone cannot go to a yard.
        assert!(!target_mode_available(&feed(&[3]), TargetMode::Repair));
        assert_eq!(armed_cursor_name(TargetMode::Repair, true), "c_repair");
    }

    #[test]
    fn stock_a2_repair_and_priority_repair_both_dispatch_directly() {
        use crate::shared::keys::KeyBindings;
        let mut feed = feed(&[1]);
        let fake = feed.content.take().unwrap();
        let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic);
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        feed.content = Some(Arc::new(builder.build().unwrap()));
        let mut app = click_app(feed, HudState::default(), 0.0);
        app.add_message::<ButtonClicked>()
            .add_message::<SelectionChanged>()
            .init_resource::<KeyBindings>()
            .init_resource::<Selection>();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyR);
        app.world_mut().run_system_once(press).unwrap();
        assert_eq!(app.world().resource::<HudState>().targeting, None);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Repair { yard: None, .. })]));

        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ShiftLeft);
        app.world_mut().run_system_once(press).unwrap();
        assert_eq!(app.world().resource::<HudState>().targeting, None);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::PriorityRepair { yard: None, .. })]));
    }

    /// SIM-45: DECOMMISSION names a decommission yard under the cursor, else lets the sim choose.
    #[test]
    fn decommission_targets_a_yard_or_lets_the_sim_choose() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" { unit.repair.decommission_facility = Some(true); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        assert!(target_mode_available(&f, TargetMode::Decommission));
        assert!(matches!(target_order(&f, TargetMode::Decommission, Some(EntityId(3)), p), Some((orders, ids))
            if ids == vec![EntityId(1)] && matches!(orders.as_slice(), [Order::Decommission { units, yard: Some(EntityId(3)) }] if units == &[EntityId(1)])));
        assert!(matches!(target_order(&f, TargetMode::Decommission, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Decommission { yard: None, .. }])));
        // An enemy's ship is no yard: the sim picks.
        assert!(matches!(target_order(&f, TargetMode::Decommission, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Decommission { yard: None, .. }])));
        assert_eq!(armed_cursor_name(TargetMode::Decommission, true), "c_decommission");
    }

    /// SIM-41: a repair ship aimed at a ship that is not a yard is sent to repair it; aimed at a yard it
    /// goes there itself.
    #[test]
    fn repair_ships_aimed_at_a_ship_repair_it() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_yard" { unit.repair.repair_facility = Some(true); }
            if unit.odf == "fx_cruiser" { unit.class = sta_content::ClassLabel::new("repairship"); }
            builder = builder.unit(unit);
        }
        let mut f = feed(&[1]);
        f.content = Some(Arc::new(builder.build().unwrap()));
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(4)), p), Some((orders, ids))
            if ids == vec![EntityId(1)] && matches!(orders.as_slice(), [Order::Repair { units, yard: Some(EntityId(4)) }] if units == &[EntityId(1)])));
        // At a yard it is a yard repair as before.
        assert!(matches!(target_order(&f, TargetMode::Repair, Some(EntityId(3)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Repair { yard: Some(EntityId(3)), .. }])));
    }


    #[test]
    fn target_actions_make_supported_orders() {
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        let f = feed(&[1]);
        assert!(matches!(target_order(&f, TargetMode::Move, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Move { units, to, .. }] if units == &[EntityId(1)] && Some(*to) == p)));
        assert!(matches!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Attack { target: EntityId(4), .. }])));
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(99)), p).is_none());
        // #1151: open space, and the one selected unit itself, are an attack at the point.
        for target in [None, Some(EntityId(1))] {
            assert!(matches!(target_order(&f, TargetMode::Attack, target, p), Some((orders, ids))
                if ids == [EntityId(1)] && matches!(orders.as_slice(), [Order::AttackPoint { units, at }] if units == &[EntityId(1)] && Some(*at) == p)));
        }
        assert!(target_order(&f, TargetMode::Attack, None, None).is_none(), "no point under the pointer");
        // An own unit other than the one selected is attacked (#1151, measured).
        assert!(matches!(target_order(&f, TargetMode::Attack, Some(EntityId(2)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Attack { target: EntityId(2), .. }])));
        let f = feed(&[2]);
        assert!(matches!(target_order(&f, TargetMode::Mine, Some(EntityId(5)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Mine { node: EntityId(5), .. }])));
        assert!(target_order(&f, TargetMode::Mine, Some(EntityId(4)), p).is_none());
        // A mixed selection: Mine is offered and only the miner receives the order.
        let f = feed(&[1, 2]);
        assert!(mine_available(&f));
        assert!(matches!(target_order(&f, TargetMode::Mine, Some(EntityId(5)), p), Some((orders, ids)) if ids == [EntityId(2)] && matches!(orders.as_slice(), [Order::Mine { units, node: EntityId(5) }] if units == &[EntityId(2)])));
        // No miner among the selection: no order.
        assert!(target_order(&feed(&[1]), TargetMode::Mine, Some(EntityId(5)), p).is_none());
        let f = feed(&[3]);
        assert!(matches!(target_order(&f, TargetMode::Rally, None, p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Rally { builders, at: Target::Point(_) }] if builders == &[EntityId(3)])));
        assert!(matches!(target_order(&f, TargetMode::Rally, Some(EntityId(4)), p), Some((orders, _)) if matches!(orders.as_slice(), [Order::Rally { at: Target::Entity(EntityId(4)), .. }])));
    }

    #[test]
    fn armed_mining_orders_only_the_mobile_freighters_that_can_handle_the_resource() {
        let mut f = feed(&[2, 6]);
        let fake = f.content.take().unwrap();
        let profile = sta_content::Profile::Sta2Classic;
        let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
        for weapon in fake.weapons() {
            builder = builder.weapon(weapon.clone());
        }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_miner" {
                let mut other = unit.clone();
                other.odf = "fx_other_miner".into();
                builder = builder.unit(other);
                unit.mining_resources = Some([false, true, false, false]);
            }
            builder = builder.unit(unit);
        }
        let db = Arc::new(builder.build().unwrap());
        let mut other = f.view.unit(EntityId(2)).unwrap().clone();
        other.id = EntityId(6);
        other.def = db.key("fx_other_miner").unwrap();
        other.flags = other.flags.with(UnitFlags::BUILDING, true);
        Arc::make_mut(&mut f.view).units.push(other);
        f.content = Some(db);
        assert!(mine_available(&f));
        assert!(target_order(&f, TargetMode::Mine, Some(EntityId(5)), None).is_none());

        let other = Arc::make_mut(&mut f.view).units.last_mut().unwrap();
        other.flags = other.flags.with(UnitFlags::BUILDING, false);
        let (orders, ids) = target_order(&f, TargetMode::Mine, Some(EntityId(5)), None).unwrap();
        assert_eq!(ids, [EntityId(6)]);
        assert_eq!(orders, [Order::Mine { units: vec![EntityId(6)], node: EntityId(5) }]);
    }

    #[test]
    fn a_move_of_several_is_one_order_and_updates_and_clears_waypoint_cache() {
        let mut f = feed(&[1, 2]);
        Arc::make_mut(&mut f.view).units[1].pos = SimVec3::from_f32([100.0, 0.0, 0.0]);
        let to = SimVec3::from_f32([1000.0, 0.0, 0.0]);
        let (orders, ids) = target_order(&f, TargetMode::Move, None, Some(to)).unwrap();
        assert_eq!(ids, [EntityId(1), EntityId(2)]);
        assert_eq!(orders, [Order::Move { units: vec![EntityId(1), EntityId(2)], to, queue: false, mode: None }]);
        let mut cache = crate::shared::selection::OrderTargets::default();
        for order in &orders { record_move_target(&mut cache, order); }
        assert_eq!(cache.0.get(&EntityId(1)), Some(&to));
        assert_eq!(cache.0.get(&EntityId(2)), Some(&to));
        clear_order_targets(&mut cache, &ids);
        assert!(cache.0.is_empty());
    }

    #[test]
    fn attack_rejects_known_allies_and_neutral_relations() {
        let mut f = feed(&[1]);
        let p = Some(SimVec3::ZERO);
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, None), player(2, 1, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "same team");
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(Relation::Ally)), player(2, 2, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "ally relation");
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(Relation::Neutral)), player(2, 2, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "neutral relation");
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(Relation::Enemy)), player(2, 2, None)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_some());
        Arc::make_mut(&mut f.view).units.iter_mut().find(|u| u.id == EntityId(4)).unwrap().owner = sta_sim::PlayerId(253);
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none(), "nonplayer neutral");
    }

    /// The Armada II family's armed Attack takes a unit of any owner, so its cursor gives no disguise
    /// away; a planet only with a craft that may attack planets.
    #[test]
    fn armed_attack_takes_every_owner_in_the_armada_two_family() {
        use sta_content::Profile;
        let p = Some(SimVec3::ZERO);
        let fake = sta_content::fake::db();
        for profile in Profile::ALL {
            for bombards in [false, true] {
                let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
                for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
                for unit in fake.units() {
                    let mut unit = unit.clone();
                    unit.stats.can_attack_planets = Some(bombards);
                    if unit.odf == "fx_moon" { unit.class.0 = "planet".into(); }
                    builder = builder.unit(unit);
                }
                let mut f = HudFeed { content: Some(Arc::new(builder.build().unwrap())), ..feed(&[1]) };
                let takes = |f: &HudFeed, id| target_order(f, TargetMode::Attack, Some(EntityId(id)), p).is_some();
                for relation in [Relation::Ally, Relation::Neutral, Relation::Enemy] {
                    Arc::make_mut(&mut f.view).players = vec![player(1, 1, Some(relation)), player(2, 2, None)];
                    assert_eq!(takes(&f, 4), profile.is_armada2() || relation == Relation::Enemy, "{profile:?} {relation:?}");
                }
                assert_eq!(takes(&f, 5), profile.is_armada2() && bombards, "{profile:?}: a planet, bombards {bombards}");
            }
        }
    }

    #[test]
    fn stale_and_disabled_selection_cannot_emit_target_orders() {
        let p = Some(SimVec3::ZERO);
        let mut f = feed(&[1]);
        Arc::make_mut(&mut f.view).units[0].flags = UnitFlags::SELECTABLE.with(UnitFlags::ENGINES_OFF, true);
        assert!(target_order(&f, TargetMode::Move, None, p).is_none());
        f.selected = vec![EntityId(99)];
        assert!(target_order(&f, TargetMode::Attack, Some(EntityId(4)), p).is_none());
        f.selected = vec![EntityId(3)];
        Arc::make_mut(&mut f.view).units[2].owner = PlayerId(2);
        assert!(target_order(&f, TargetMode::Rally, None, p).is_none());
    }

    #[test]
    fn armed_cursor_uses_the_click_order_and_respects_capture() {
        let mut world = World::new();
        world.insert_resource(feed(&[1]));
        world.insert_resource(HudState { targeting: Some(TargetMode::Attack), ..Default::default() });
        world.insert_resource(HudPointer(false));
        world.insert_resource(ghost::PlacementBounds::default());
        world.insert_resource(crate::ui::cursor::WantedCursor::default());
        let aim = AimState {
            cursor: Vec2::ZERO,
            ray: Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::NEG_Y),
            clip_from_world: Mat4::IDENTITY,
            size: Vec2::new(800.0, 600.0),
        };
        world.insert_resource(Aim(Some(aim)));
        world.spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));

        let check = |world: &mut World, expected| {
            world.resource_mut::<crate::ui::cursor::WantedCursor>().0 = "c_wormin";
            world.run_system_once(armed_cursor).unwrap();
            assert_eq!(world.resource::<crate::ui::cursor::WantedCursor>().0, expected);
        };
        check(&mut world, "c_attack");
        // A dying unit is not under the pointer: the click is an attack at the point there (#1151), as the cursor says.
        Arc::make_mut(&mut world.resource_mut::<HudFeed>().view).units[3].flags = UnitFlags::DYING;
        check(&mut world, "c_attack");
        // With no own selection nothing is offered.
        world.resource_mut::<HudFeed>().selected.clear();
        check(&mut world, "c_noattack");
        // HUD capture and missing aim force the normal pointer, even if Input ran with stale capture.
        world.resource_mut::<HudPointer>().0 = true;
        check(&mut world, crate::ui::cursor::DEFAULT);
        world.resource_mut::<HudPointer>().0 = false;
        world.resource_mut::<Aim>().0 = None;
        check(&mut world, crate::ui::cursor::DEFAULT);
    }

    #[test]
    fn armed_cursor_names_track_the_order_gate() {
        let p = Some(SimVec3::from_f32([10.0, 0.0, 20.0]));
        for (feed, mode, target, valid, refused) in [
            (feed(&[1]), TargetMode::Move, None, "c_move", "c_nomove"),
            (feed(&[1]), TargetMode::Attack, Some(EntityId(4)), "c_attack", "c_noattack"),
            (feed(&[2]), TargetMode::Mine, Some(EntityId(5)), "c_mining", "c_nomining"),
            (feed(&[3]), TargetMode::Rally, None, "c_rally", "c_nomove"),
        ] {
            assert_eq!(armed_cursor_name(mode, target_order(&feed, mode, target, p).is_some()), valid);
            assert_eq!(armed_cursor_name(mode, target_order(&feed, mode, Some(EntityId(99)), None).is_some()), refused);
        }
        let stale = feed(&[99]);
        assert_eq!(armed_cursor_name(TargetMode::Attack, target_order(&stale, TargetMode::Attack, Some(EntityId(4)), p).is_some()), "c_noattack");
    }

    /// The armed picks' cursors are the action table's rows, valid or refused; the exceptions are the named INTERIM ones.
    #[test]
    fn armed_cursors_are_the_action_tables_rows_except_the_named_interim_ones() {
        use crate::ui::cursor::{CursorAction as A, FIRST_ROW, action_cursor};
        for (mode, row) in [
            (TargetMode::Move, A::Go), (TargetMode::Attack, A::Attack), (TargetMode::Mine, A::Mine), (TargetMode::Colonize, A::Colonize),
            (TargetMode::Transport, A::Transport), (TargetMode::TransportAttack, A::TransportAttack), (TargetMode::Repair, A::RepairOther),
            (TargetMode::TradeSource, A::StartTrade), (TargetMode::TradeDestination, A::EndTrade),
        ] {
            assert_eq!((armed_cursor_name(mode, true), armed_cursor_name(mode, false)), (action_cursor(row, false), action_cursor(row, true)), "{mode:?}");
        }
        // The valid cursors of rally and decommission are the table's; their refusal is not (INTERIM, named in the code).
        assert_eq!(armed_cursor_name(TargetMode::Rally, true), action_cursor(A::SetRallyPoint, false));
        assert_eq!(armed_cursor_name(TargetMode::Decommission, true), action_cursor(A::Decommission, false));
        for mode in [TargetMode::Rally, TargetMode::Decommission] {
            assert_ne!(armed_cursor_name(mode, false), FIRST_ROW, "{mode:?}: today's refusal, not yet the table's first row");
        }
        // A special weapon keeps the attack pair (INTERIM).
        assert_eq!(armed_cursor_name(TargetMode::Special(0), true), action_cursor(A::Attack, false));
        assert_eq!(armed_cursor_name(TargetMode::Special(0), false), action_cursor(A::Attack, true));
    }

    #[test]
    fn multi_yard_clicks_dispatch_one_order_each_through_the_build_palette() {
        let mut feed = feed(&[3, 2, 1]);
        let db = feed.content.as_deref().unwrap().clone();
        let yard = db.key("fx_yard").unwrap();
        for unit in &mut Arc::make_mut(&mut feed.view).units[..3] {
            unit.def = yard;
        }
        let rules = db.rules().clone().with_a2fo_yard_routing(true);
        let what = db.key("fx_cruiser").unwrap();
        feed.content = Some(Arc::new(db.with_rules(rules)));
        let mut app = click_app(feed, HudState::default(), 0.0);
        app.add_message::<ButtonClicked>()
            .add_message::<SelectionChanged>()
            .init_resource::<Selection>();
        let world = app.world_mut();
        let build = world.spawn(GridCell(Act::Build {
            builder: EntityId(3), what, odf: "fx_cruiser".into(), site: false,
        })).id();
        let cancel = world.spawn(GridCell(Act::Cancel(EntityId(3)))).id();
        for _ in 0..5 {
            world.write_message(ButtonClicked(build));
        }
        world.write_message(ButtonClicked(cancel));
        world.run_system_once(press).unwrap();
        let sent = &world.resource::<CommandQueue>().0;
        assert_eq!(sent.len(), 6);
        for (order, id) in sent.iter().zip([3, 2, 1, 3, 2]) {
            assert_eq!(*order, CommandKind::Order(Order::Build { builder: EntityId(id), what, at: None }));
        }
        assert_eq!(sent[5], CommandKind::Order(Order::Stop { units: vec![EntityId(3)] }));
    }

    fn click_app(feed: HudFeed, state: HudState, x: f32) -> App {
        let mut app = App::new();
        app.add_message::<OrderIssued>()
            .add_message::<Notice>()
            .insert_resource(feed)
            .insert_resource(state)
            .insert_resource(Aim(Some(AimState {
                cursor: Vec2::ZERO,
                ray: Ray3d::new(Vec3::new(x, 100.0, 0.0), Dir3::NEG_Y),
                clip_from_world: Mat4::IDENTITY,
                size: Vec2::new(800.0, 600.0),
            })))
            .insert_resource(HudPointer(false))
            .init_resource::<ghost::PlacementBounds>()
            .init_resource::<crate::ui::cursor::WantedCursor>()
            .init_resource::<CommandQueue>()
            .init_resource::<OrderTargets>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ButtonInput<KeyCode>>();
        app
    }

    #[test]
    fn armed_attack_cursor_and_click_agree_on_valid_and_refused_targets() {
        let mut app = click_app(feed(&[1]), HudState { targeting: Some(TargetMode::Attack), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Attack { target: EntityId(4), .. })]));
        assert!(app.world().resource::<HudState>().targeting.is_none());

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        // A dying unit is not under the pointer: cursor and click agree on an attack at the point (#1151).
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[3].flags = UnitFlags::DYING;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::AttackPoint { .. })]));
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);

        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[3].flags = UnitFlags::SELECTABLE;
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).visibility = vec![(PlayerId(1), vec![EntityId(1)])];
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(1))));
        // An enemy the player does not see is not under the pointer: the click is on open space, an attack at the
        // point (#1151), and the cursor says so.
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::AttackPoint { units, .. })] if units == &[EntityId(1)]));
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);

        // A stale selection is cleared by the existing click path before presentation.
        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(99)];
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<HudState>().targeting.is_none());
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);
        app.world_mut().resource_mut::<HudFeed>().selected = vec![EntityId(1)];
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Attack), "Esc is the menu's key");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<HudState>().targeting.is_none());
    }

    /// Esc disarms nothing, so the command button must, in every profile, for a command and for a placement.
    #[test]
    fn a_right_click_disarms_a_command_and_a_placement_in_every_profile() {
        use sta_content::Profile;
        for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
            let mut feed = feed(&[1]);
            let fake = feed.content.take().unwrap();
            let mut builder = sta_content::ContentDb::builder().profile(profile).features(profile.features());
            for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
            for unit in fake.units() { builder = builder.unit(unit.clone()); }
            feed.content = Some(Arc::new(builder.build().unwrap()));
            let what = feed.content.as_ref().unwrap().key("fx_station").unwrap();
            let placing = || Some(Armed { turns: 0, builder: EntityId(1), what, odf: "fx_station".into() });
            for state in [
                HudState { targeting: Some(TargetMode::Attack), ..Default::default() },
                HudState { targeting: Some(TargetMode::Move), ..Default::default() },
                HudState { placing: placing(), ..Default::default() },
            ] {
                let mut app = click_app(feed.clone(), state, 500.0);
                app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
                app.world_mut().run_system_once(place_on_click).unwrap();
                let state = app.world().resource::<HudState>();
                assert!(state.targeting.is_none() && state.placing.is_none(), "{profile:?}");
                assert!(app.world().resource::<CommandQueue>().0.is_empty(), "{profile:?}: the cancel gives no order");
            }
        }
    }

    #[test]
    fn armada_one_patrol_waypoints_are_laid_with_tab_held_and_looped_on_release() {
        let aim = |app: &mut App, x: f32| app.world_mut().resource_mut::<Aim>().0.as_mut().unwrap().ray = Ray3d::new(Vec3::new(x, 100.0, 0.0), Dir3::NEG_Y);
        let right = |app: &mut App| {
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
            app.world_mut().run_system_once(place_on_click).unwrap();
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().reset_all();
        };
        let armed = || HudState { targeting: Some(TargetMode::Patrol), ..Default::default() };
        let mut app = click_app(a1_feed(&[1]), armed(), 300.0);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
        right(&mut app);
        aim(&mut app, 500.0);
        right(&mut app);
        assert!(app.world().resource::<CommandQueue>().0.is_empty(), "nothing is ordered while the key is held");
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Patrol));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Tab);
        app.world_mut().run_system_once(place_on_click).unwrap();
        let laid = [SimVec3::from_f32([300.0, 0.0, 0.0]), SimVec3::from_f32([500.0, 0.0, 0.0])];
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Patrol { units, points })] if units == &[EntityId(1)] && points[..] == laid),
            "{:?}", app.world().resource::<CommandQueue>().0);
        assert!(app.world().resource::<HudState>().targeting.is_none());

        // Without the key, and on other content with it, the command button cancels as before.
        for (feed, tab) in [(a1_feed(&[1]), false), (feed(&[1]), true)] {
            let mut app = click_app(feed, armed(), 300.0);
            if tab {
                app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Tab);
            }
            right(&mut app);
            assert!(app.world().resource::<HudState>().targeting.is_none() && app.world().resource::<CommandQueue>().0.is_empty());
        }
    }

    /// The rally point is set only through the armed Rally command: the rally cursor shows, one left
    /// click on the map queues the rally and disarms, and a right-click cancels without an order. INTERIM, not established: what cancels the armed command in the original, and whether a
    /// click on a unit sets the rally on that unit (STA64 does, as today). Armada I and the Fleet
    /// Operations family follow this rule until shown otherwise.
    #[test]
    fn armed_rally_shows_its_cursor_and_one_left_click_sets_the_point_and_disarms() {
        let mut app = click_app(feed(&[3]), HudState { targeting: Some(TargetMode::Rally), ..Default::default() }, 500.0);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_rally");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(
            app.world().resource::<CommandQueue>().0.as_slice(),
            [CommandKind::Order(Order::Rally { builders, at: Target::Point(_) })] if builders == &[EntityId(3)]
        ));
        assert!(app.world().resource::<HudState>().targeting.is_none());

        // Disarmed: the next click gives nothing more.
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().clear();
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());

        // A right-click cancels without an order.
        let mut app = click_app(feed(&[3]), HudState { targeting: Some(TargetMode::Rally), ..Default::default() }, 500.0);
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<HudState>().targeting.is_none());
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }

    /// The feed of `feed()` under Armada II's profile (the minimap's armed rule is read for that game only).
    fn a2_feed(selected: &[u32]) -> HudFeed {
        let mut f = feed(selected);
        let fake = f.content.as_ref().unwrap().clone();
        let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(sta_content::Profile::Sta2Classic.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        f.content = Some(Arc::new(builder.build().unwrap()));
        f
    }

    fn minimap_app(feed: HudFeed, state: HudState) -> App {
        let mut app = click_app(feed, state, 0.0);
        app.add_message::<crate::ui::radar::RadarClick>()
            .init_resource::<crate::shared::keys::KeyBindings>()
            .add_systems(Update, armed_from_minimap);
        app
    }

    fn minimap_click(app: &mut App, button: bevy::picking::pointer::PointerButton, inside_map: bool) {
        app.world_mut().write_message(crate::ui::radar::RadarClick { at: Vec2::new(300.0, 400.0), button, inside_map });
        app.update();
    }

    /// Each armed command through the minimap: the ground decision of the main view with no object (read from the
    /// executable, static). A move is a warp move, an attack is an attack at the point, a rally and the point-aimed
    /// commands are the ground decision's; every command that needs an object is refused and stays armed.
    #[test]
    fn armed_commands_from_the_minimap_follow_the_ground_decision_and_object_commands_stay_refused() {
        let at = Vec2::new(300.0, 400.0);
        let f = a2_feed(&[1]);
        let (orders, _) = minimap_target_order(&f, TargetMode::Move, at, 0.0, false).unwrap();
        assert!(matches!(orders.as_slice(), [Order::MoveWarp { units, to, queue: false }] if units == &[EntityId(1)] && *to == SimVec3::from_f32([300.0, 0.0, 400.0])), "{orders:?}");
        let (orders, _) = minimap_target_order(&f, TargetMode::Move, at, 0.0, true).unwrap();
        assert!(matches!(orders.as_slice(), [Order::Move { .. }]), "a plain move when Alt is held: {orders:?}");
        let y = a2_feed(&[3]);
        assert!(matches!(minimap_target_order(&y, TargetMode::Rally, at, 0.0, false), Some((orders, _)) if matches!(orders.as_slice(), [Order::Rally { at: Target::Point(_), .. }])));
        assert!(matches!(minimap_target_order(&f, TargetMode::Attack, at, 0.0, false), Some((orders, _))
            if matches!(orders.as_slice(), [Order::AttackPoint { units, at }] if units == &[EntityId(1)] && *at == SimVec3::from_f32([300.0, 0.0, 400.0]))));
        // Object commands: no click on the minimap names an object.
        for (selected, mode) in [(&[2][..], TargetMode::Mine), (&[1], TargetMode::Transport), (&[1], TargetMode::TransportAttack), (&[1], TargetMode::Colonize), (&[1], TargetMode::TradeSource), (&[1], TargetMode::TradeDestination)] {
            assert!(minimap_target_order(&a2_feed(selected), mode, at, 0.0, false).is_none(), "{mode:?} needs an object");
        }
    }

    /// Warp off (the mission switch the view carries): the armed move aimed from the minimap is the plain
    /// move, not a warp move (#1102); with warp on it is the warp move, as above.
    #[test]
    fn an_armed_move_from_the_minimap_is_plain_when_warp_is_off() {
        use bevy::picking::pointer::PointerButton::Secondary;
        for (warp, want_warp) in [(true, true), (false, false)] {
            let mut feed = a2_feed(&[1]);
            Arc::make_mut(&mut feed.view).attrs.mission_switches.allow_warp = warp;
            let mut app = minimap_app(feed, HudState { targeting: Some(TargetMode::Move), ..Default::default() });
            minimap_click(&mut app, Secondary, true);
            let queue = app.world().resource::<CommandQueue>().0.clone();
            match queue.as_slice() {
                [CommandKind::Order(Order::MoveWarp { .. })] => assert!(want_warp, "warp {warp}"),
                [CommandKind::Order(Order::Move { .. })] => assert!(!want_warp, "warp {warp}"),
                other => panic!("warp {warp}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_right_click_on_the_minimap_aims_the_armed_command_and_a_refused_one_stays_armed() {
        use bevy::picking::pointer::PointerButton::{Primary, Secondary};
        let mut app = minimap_app(a2_feed(&[1]), HudState { targeting: Some(TargetMode::Move), ..Default::default() });
        // Not the command button, or a point in a strip beside the map: nothing.
        minimap_click(&mut app, Primary, true);
        minimap_click(&mut app, Secondary, false);
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Move));
        minimap_click(&mut app, Secondary, true);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::MoveWarp { units, .. })] if units == &[EntityId(1)]));
        assert!(app.world().resource::<HudState>().targeting.is_none(), "the command is spent");
        // Alt held: the plain move.
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Move);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::AltLeft);
        minimap_click(&mut app, Secondary, true);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Move { .. })]));
        // An armed mine: the point names no object, so it is refused and stays armed.
        let mut app = minimap_app(a2_feed(&[2]), HudState { targeting: Some(TargetMode::Mine), ..Default::default() });
        minimap_click(&mut app, Secondary, true);
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Mine));
        // A rally from a producer.
        let mut app = minimap_app(a2_feed(&[3]), HudState { targeting: Some(TargetMode::Rally), ..Default::default() });
        minimap_click(&mut app, Secondary, true);
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Rally { builders, at: Target::Point(_) })] if builders == &[EntityId(3)]));
        // Armada I and the other games' content keep refusing (INTERIM: their minimap rule is not read).
        let mut app = minimap_app(feed(&[1]), HudState { targeting: Some(TargetMode::Move), ..Default::default() });
        minimap_click(&mut app, Secondary, true);
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert_eq!(app.world().resource::<HudState>().targeting, Some(TargetMode::Move));
    }

    /// A right press over the minimap's square does not cancel the armed command on Armada II content (it is the
    /// command button there); anywhere else it still does, and on other content it cancels as on main (the click
    /// then gives the ordinary minimap move).
    #[test]
    fn a_right_press_over_the_minimap_keeps_the_armed_command() {
        for (a2, over, armed_after) in [(true, true, true), (true, false, false), (false, true, false), (false, false, false)] {
            let feed = if a2 { a2_feed(&[1]) } else { feed(&[1]) };
            let mut app = click_app(feed, HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 0.0);
            app.world_mut().spawn((crate::ui::radar::RadarSquare, bevy::ui::RelativeCursorPosition { cursor_over: over, ..Default::default() }));
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Right);
            app.world_mut().run_system_once(place_on_click).unwrap();
            assert_eq!(app.world().resource::<HudState>().targeting.is_some(), armed_after, "pointer over the minimap: {over}");
        }
    }

    /// The minimap's own order system (`GameSet::Input`) and the armed-command system (`GameSet::Ui`) in the real
    /// set order: a build placed from the minimap is not followed by a move that replaces it. The click is read by
    /// the first system while the placement is still armed, so that one gives nothing; the second places the build.
    #[test]
    fn a_build_placed_from_the_minimap_is_not_followed_by_a_move_in_the_real_schedule() {
        use crate::app::{GameSet, configure_sets};
        use sta_sim::{MoveStats, Sim};
        let mut sim = Sim::new(1);
        let id = sim.spawn(0, SimVec3::ZERO, (Fixed::ZERO, Fixed::ONE), MoveStats::from_f32(140.0, 100.0, 1.0, 1.0, 1.0));
        assert_eq!(id, EntityId(1), "the first unit of the sim is the builder of the feed");
        let mut f = feed(&[1]);
        let fake = f.content.as_ref().unwrap().clone();
        let mut builder = sta_content::ContentDb::builder().profile(sta_content::Profile::Sta2Classic).features(sta_content::Profile::Sta2Classic.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.build.list = vec![sta_content::DefRef::new("fx_station")]; }
            builder = builder.unit(unit);
        }
        let db = builder.build().unwrap();
        let what = db.key("fx_station").unwrap();
        f.content = Some(Arc::new(db));
        f.player = PlayerId(0);
        let view = Arc::make_mut(&mut f.view);
        view.units[0].owner = PlayerId(0);
        view.players = vec![player(0, 0, None)];
        view.players[0].resources = vec![Fixed::from_int(3000)];
        let armed = Armed { turns: 0, builder: id, what, odf: "fx_station".into() };
        let mut app = click_app(f, HudState { placing: Some(armed), ..Default::default() }, 0.0);
        configure_sets(&mut app);
        app.add_message::<crate::ui::radar::RadarClick>()
            .init_resource::<crate::shared::keys::KeyBindings>()
            .init_resource::<crate::input::where_point::WherePoint>()
            .init_resource::<crate::shared::run::CineractiveState>()
            .insert_resource(Selection(vec![id]))
            .insert_resource(SimLink::new(Box::new(sim), Box::new(sta_sim::command::LocalRouter::new()), PlayerId(0)))
            .add_systems(Update, (crate::input::orders::radar_order.in_set(GameSet::Input), armed_from_minimap.in_set(GameSet::Ui)));
        app.world_mut().write_message(crate::ui::radar::RadarClick { at: Vec2::new(300.0, 400.0), button: bevy::picking::pointer::PointerButton::Secondary, inside_map: true });
        for _ in 0..3 {
            app.update();
        }
        let queue = &app.world().resource::<CommandQueue>().0;
        assert!(matches!(queue.as_slice(), [CommandKind::Order(Order::Build { builder: EntityId(1), .. })]), "only the build, no move after it: {queue:?}");
        assert!(app.world().resource::<HudState>().placing.is_none());
    }

    #[test]
    fn armed_attack_reaches_seen_target_behind_unseen_resource_and_refuses_seen_resource() {
        let mut f = feed(&[1]);
        Arc::make_mut(&mut f.view).visibility = vec![(PlayerId(1), vec![EntityId(1), EntityId(4)])];
        let mut app = click_app(f, HudState { targeting: Some(TargetMode::Attack), ..Default::default() }, 0.0);
        app.insert_resource(crate::shared::local_player::LocalPlayer(Some(PlayerId(1))));
        app.world_mut().spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().spawn((SimEntity(EntityId(5)), SelectRadius(10.0), GlobalTransform::from(Transform::from_xyz(0.0, 50.0, 0.0))));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_attack");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Attack { target: EntityId(4), .. })]));

        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Attack);
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).visibility[0].1.push(EntityId(5));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_noattack");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }

    #[test]
    fn placement_rotates_once_per_key_press_and_commits_its_facing() {
        let mut feed = feed(&[1]);
        let db = feed.content.as_ref().unwrap();
        feed.content = Some(Arc::new((**db).clone().with_rules(db.rules().clone().with_a2fo_station_rotation(true))));
        let what = feed.content.as_ref().unwrap().key("fx_station").unwrap();
        let mut state = HudState {
            placing: Some(Armed { turns: 0, builder: EntityId(1), what, odf: "fx_station".into() }),
            ..Default::default()
        };
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::KeyR);
        assert!(rotate_placement(&feed, &mut state, &keys));
        assert_eq!(state.placing.as_ref().unwrap().turns, 1);
        keys.clear_just_pressed(KeyCode::KeyR);
        assert!(!rotate_placement(&feed, &mut state, &keys));
        assert_eq!(state.placing.as_ref().unwrap().turns, 1);

        keys.release(KeyCode::KeyR);
        keys.press(KeyCode::ShiftLeft);
        keys.press(KeyCode::KeyR);
        assert!(rotate_placement(&feed, &mut state, &keys));
        assert_eq!(state.placing.as_ref().unwrap().turns, 0);
        keys.release(KeyCode::KeyR);
        keys.press(KeyCode::KeyR);
        assert!(rotate_placement(&feed, &mut state, &keys));
        let at = SimVec3::from_f32([1_000.0, 0.0, 2_000.0]);
        let (_, order) = ghost::build_order(&feed, None, state.placing.as_ref().unwrap(), at).unwrap();
        assert!(matches!(order, Order::BuildFacing { builder: EntityId(1), what: def, at: pos, turns: 3 } if def == what && pos == at));
        assert!(!rotate_placement(&a1_feed(&[1]), &mut state, &keys));
    }

    #[test]
    fn armed_build_cursor_and_click_agree_on_site_and_cost() {
        let mut f = feed(&[1]);
        let fake = f.content.as_ref().unwrap();
        let mut builder = sta_content::ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() {
            let mut unit = unit.clone();
            if unit.odf == "fx_cruiser" { unit.build.list = vec![sta_content::DefRef::new("fx_station")]; }
            builder = builder.unit(unit);
        }
        let db = builder.build().unwrap();
        assert_eq!(f.view.unit(EntityId(1)).unwrap().def, db.key("fx_cruiser").unwrap());
        f.content = Some(Arc::new(db));
        Arc::make_mut(&mut f.view).players = vec![player(1, 1, None)];
        Arc::make_mut(&mut f.view).players[0].resources = vec![Fixed::from_int(3000)];
        let what = f.content.as_ref().unwrap().key("fx_station").unwrap();
        let armed = Armed { turns: 0, builder: EntityId(1), what, odf: "fx_station".into() };
        let mut app = click_app(f, HudState { placing: Some(armed.clone()), ..Default::default() }, 1000.0);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_build");

        app.world_mut().resource_mut::<Aim>().0.as_mut().unwrap().ray = Ray3d::new(Vec3::new(0.0, 100.0, 0.0), Dir3::NEG_Y);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nobuild");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert!(app.world().resource::<HudState>().placing.is_some());

        app.world_mut().resource_mut::<Aim>().0.as_mut().unwrap().ray = Ray3d::new(Vec3::new(1000.0, 100.0, 0.0), Dir3::NEG_Y);
        let lo = SimVec3::from_f32([-500.0, -500.0, -500.0]);
        let hi = SimVec3::from_f32([500.0, 500.0, 500.0]);
        app.world_mut().resource_mut::<ghost::PlacementBounds>().0 = Some((lo, hi));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nobuild");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        app.world_mut().resource_mut::<ghost::PlacementBounds>().0 = None;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_build");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Build { builder: EntityId(1), what: w, .. })] if *w == what));
        assert!(app.world().resource::<HudState>().placing.is_none());

        app.world_mut().resource_mut::<HudState>().placing = Some(armed);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).players[0].resources[0] = Fixed::ZERO;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nobuild");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
        assert!(app.world().resource::<HudState>().placing.is_some());
    }

    #[test]
    fn armed_cursor_update_obeys_input_capture_guards() {
        let mut app = click_app(feed(&[1]), HudState { targeting: Some(TargetMode::Move), ..Default::default() }, 1000.0);
        app.add_systems(Update, armed_cursor
            .run_if(not(crate::shared::run::cutscene_running))
            .run_if(crate::shared::run::menu_closed)
            .run_if(crate::shared::text_entry::game_input_free));
        let name = |app: &App| app.world().resource::<crate::ui::cursor::WantedCursor>().0;
        app.update();
        assert_eq!(name(&app), "c_move");
        let menu = crate::shared::run::InGameMenu { open: true, ..Default::default() };
        app.insert_resource(menu);
        app.world_mut().resource_mut::<crate::ui::cursor::WantedCursor>().0 = crate::ui::cursor::DEFAULT;
        app.update();
        assert_eq!(name(&app), crate::ui::cursor::DEFAULT);
        app.world_mut().resource_mut::<crate::shared::run::InGameMenu>().open = false;
        app.insert_resource(crate::shared::text_entry::CheatInput { open: true, ..default() });
        app.update();
        assert_eq!(name(&app), crate::ui::cursor::DEFAULT);
        app.world_mut().resource_mut::<crate::shared::text_entry::CheatInput>().open = false;
        let cine = crate::shared::run::CineractiveState { on: true, ..Default::default() };
        app.insert_resource(cine);
        app.update();
        assert_eq!(name(&app), crate::ui::cursor::DEFAULT);
        app.world_mut().resource_mut::<crate::shared::run::CineractiveState>().on = false;
        app.update();
        assert_eq!(name(&app), "c_move");
    }

    #[test]
    fn transport_cursor_and_click_share_the_ready_carrier_and_target_gates() {
        let fake = sta_content::fake::db();
        let mut builder = sta_content::ContentDb::builder()
            .profile(sta_content::Profile::Sta2Classic)
            .features(sta_content::Profile::Sta2Classic.features());
        for weapon in fake.weapons() { builder = builder.weapon(weapon.clone()); }
        for unit in fake.units() { builder = builder.unit(unit.clone()); }
        let db = Arc::new(builder.build().unwrap());
        let mut f = feed(&[1]);
        f.content = Some(db);
        let view = Arc::make_mut(&mut f.view);
        view.units[0].crew = Some([Fixed::from_int(40), Fixed::from_int(50)]);
        view.units[3].crew = Some([Fixed::from_int(30), Fixed::from_int(50)]);
        view.players = vec![player(1, 1, None), player(2, 2, None)];
        let mut app = click_app(f, HudState { targeting: Some(TargetMode::Transport), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(4)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_transport");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Transport { target: EntityId(4), .. })]));

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Transport);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[3].crew = None;
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_notransport");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }

    #[test]
    fn colonize_cursor_and_click_share_the_planet_gate() {
        use sta_content::{ColonizePodDef, ContentDb, DefRef, Hardpoint, PlanetRole, PopulationRules, Rules, UnitDef, WeaponDef, WeaponKind};
        let mut pod = WeaponDef::new("ui_pod", "colonizerpod", WeaponKind::Projectile);
        pod.colonize = Some(ColonizePodDef { party_size: Fixed::from_int(100), orbit_range: Fixed::from_int(150) });
        let mut ship = UnitDef::new("ui_colony", "colony");
        ship.movement.max_speed = Fixed::ONE;
        ship.hardpoints = vec![Hardpoint { weapon: DefRef::new("ui_pod"), node: "hp01".into(), arc: None }];
        ship.raw = Arc::new(sta_odf::resolve("s", &mut |_| Some("colony_ship = 1".into())).unwrap());
        let mut planet = UnitDef::new("ui_planet", "planet");
        planet.planet_role = Some(PlanetRole::Producer);
        planet.planet_colonizable = true;
        planet.planet_max_population = 1;
        let rules = Rules::default().with_population(PopulationRules {
            levels: [Fixed::from_int(1000), Fixed::from_int(2000), Fixed::from_int(3000), Fixed::from_int(5000)],
            civilian_rate_modifier: Fixed::from_f64(0.2),
        });
        let db = Arc::new(ContentDb::builder().weapon(pod).unit(ship).unit(planet).build().unwrap().with_rules(rules));
        let unit = |id, odf, owner| UnitView {
            id: EntityId(id), def: db.key(odf).unwrap(), owner, pos: SimVec3::ZERO,
            heading: (Fixed::ZERO, Fixed::ONE), speed: Fixed::ZERO, hull: [Fixed::ONE; 2],
            shields: [[Fixed::ZERO; 2]; 4], crew: None, energy: None, autonomy: None,
            flags: UnitFlags::SELECTABLE, progress: None,
        };
        let f = HudFeed {
            view: Arc::new(WorldView { units: vec![unit(1, "ui_colony", PlayerId(1)), unit(2, "ui_planet", sta_sim::world::NEUTRAL)], ..Default::default() }),
            player: PlayerId(1), selected: vec![EntityId(1)], content: Some(db), ..Default::default()
        };
        let mut app = click_app(f, HudState { targeting: Some(TargetMode::Colonize), ..Default::default() }, 0.0);
        app.world_mut().spawn((SimEntity(EntityId(2)), SelectRadius(10.0), GlobalTransform::default()));
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_colonize");
        app.world_mut().resource_mut::<ButtonInput<MouseButton>>().press(MouseButton::Left);
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(matches!(app.world().resource::<CommandQueue>().0.as_slice(), [CommandKind::Order(Order::Colonize { planet: EntityId(2), .. })]));

        app.world_mut().resource_mut::<HudState>().targeting = Some(TargetMode::Colonize);
        app.world_mut().resource_mut::<CommandQueue>().0.clear();
        Arc::make_mut(&mut app.world_mut().resource_mut::<HudFeed>().view).units[1].owner = PlayerId(2);
        app.world_mut().run_system_once(armed_cursor).unwrap();
        assert_eq!(app.world().resource::<crate::ui::cursor::WantedCursor>().0, "c_nocolonize");
        app.world_mut().run_system_once(place_on_click).unwrap();
        assert!(app.world().resource::<CommandQueue>().0.is_empty());
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod colonize_tests;
#[cfg(test)]
mod transport_tests;
#[cfg(test)]
mod recrew_tests;
#[cfg(test)]
mod pd_tests;
#[cfg(test)]
mod special_hotkey_tests;
