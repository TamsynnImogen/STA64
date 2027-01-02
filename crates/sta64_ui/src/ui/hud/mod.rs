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
mod cinematic;
mod footprint;
pub mod hide;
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
mod pick;
mod portrait;
mod press;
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
use sta_sim::{ContentKey, EntityId, Vec3 as SimVec3};

use model::{Models, TargetMode, models};
use panels::{GridPanel, InfoPanel, ResourceStrip};
use pick::{armed_cursor, armed_from_minimap, drop_on_new_selection, enemy_target, ground_point, hand_patrol_pick, place_on_click, special_target_orders, target_mode_available, target_user};
use press::press;
pub use layout::{HudLayout, InfoHeight};
pub use model::{Act, HudFeed, Page};
pub use panels::HudRoot;
pub(crate) use avatar::closed as avatar_choice_closed;
pub use pick::a1_rail_transport;
pub(crate) use pick::armed_cursor_name;

use super::notices::{NoticePlugin, NoticeRoot};
use super::radar::{RadarPlugin, RadarRoot};
use super::theme::{Theme, ThemePlugin};
use crate::app::GameSet;
use crate::input::orders::Aim;
use crate::shared::selection::{OrderTargets, PatrolPick};
use crate::sim_link::{CommandQueue, ContentRes, OrderIssued, OrderRefused, Selection, SelectionChanged, SimLink};

#[cfg(test)]
use panels::GridCell;
#[cfg(test)]
use pick::target_order;
#[cfg(test)]
use crate::sim_link::OrderKind;
#[cfg(test)]
use crate::shared::i18n::tr;
#[cfg(test)]
use crate::shared::notices::Notice;
#[cfg(test)]
use super::theme::ButtonClicked;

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
    /// The points laid for an armed Patrol while the waypoint key is held ([`pick::patrol_waypoints`]).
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

/// The lines the HUD draws on the map around a craft or the placement ghost: the range rings and the fire arc
/// preview. They are drawn at the end of the frame, once the craft and the ghost stand where this frame shows them.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MapLines;

/// [`MapLines`] comes after this frame's transforms (the placement ghost moved in `Update`, each drawn craft moved
/// by the interpolation), so a ring does not trail what it surrounds by a frame.
fn order_map_lines(app: &mut App) {
    app.configure_sets(PostUpdate, MapLines.after(bevy::transform::TransformSystems::Propagate));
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
            .init_resource::<crate::shared::selection::HoveredNebula>()
            .init_resource::<stock::StockState>()
            .init_resource::<stock::avatar_box::Avatar>()
            .init_resource::<crate::input::input_map::SpecialControls>()
            .init_resource::<crate::input::input_map::OrderControls>()
            .init_resource::<crate::input::input_map::StopControls>()
            .init_resource::<crate::input::map_keys::FileControls>()
            .init_resource::<crate::shared::keys::BuildKeys>()
            .init_resource::<crate::input::view_keys::HudHidden>()
            .init_resource::<hide::HideForPicture>()
            .add_systems(PostUpdate, hide::apply.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate))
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
            .add_message::<OrderRefused>()
            .add_message::<status_gpu::QueueClick>()
            .add_observer(status_gpu::on_queue_click)
            .add_observer(portrait::on_click)
            .add_message::<SelectionChanged>()
            .init_resource::<Selection>()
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
            // Before this frame's click asks what the pointer is on.
            .add_systems(Update, crate::input::hover::track.run_if(not(resource_exists::<ExternalFeed>))
                .in_set(GameSet::Input).in_set(crate::app::InputStep::Orders)
                .after(crate::input::orders::aim).before(crate::input::select::select_keys))
            .add_systems(PostUpdate, (stock::range_rings::circles.pipe(stock::range_rings::draw), stock::draw_fire_arcs)
                .in_set(MapLines)
                .run_if(resource_exists::<bevy::gizmos::config::GizmoConfigStore>));
        order_map_lines(app);
        app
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
                        (stock::refresh, stock::avatar_box::update).chain(),
                        stock::update_values,
                        stock::update_selection_readouts,
                        stock::update_race_icon,
                        readouts::update,
                        stock::update_hull_tints,
                        (stock::update_a1_tints, stock::tint_resource_icons).chain(),
                        status_gpu::refresh,
                        status_gpu::update_values,
                    ).chain(),
                    (avatar::refresh, stock::active, recharge_fill::update).chain(),
                    (stock::navigate, stock::buttons::press.in_set(crate::ui::presentation::ObjectivesInput)
                        // The last request in a frame moves the camera: a click wins over a spy's report.
                        .after_weak(super::radar_ping::PingUpdate), stock::buttons::apply_more).chain().run_if(avatar::closed).run_if(crate::shared::run::play_mode),
                    panels::update_values.before(super::theme::WidgetPaint),
                    (avatar::press, host).chain().run_if(crate::shared::run::play_mode),
                    stock::infobar::update,
                    stock::apply_cinematic_switch,
                    (
                        drop_on_new_selection,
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
                    (stock::update_weapon_icon_tint, stock::update_effect_bar, stock::tint_ammunition, stock::shield_ring::select_quad_art, stock::shield_ring::update, stock::shield_values::update, crate::render::gui_sprites::paint.after(super::theme::WidgetPaint), stock::shield_ring::orient, stock::update_backdrop_fallback, portrait::sync_pickable, stock::update_weapon_icon_visibility, stock::update_effect_bar_visibility).chain(),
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
    feed.weapon_waits.clear();
    if let [unit] = selection.0[..] {
        feed.weapon_waits.extend(link.weapon_waits(unit));
    }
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
    hidden: Option<Res<crate::input::view_keys::HudHidden>>,
    mut out: ResMut<HudPointer>,
) {
    if editing.is_some() {
        let over = radar.iter().any(|r| r.cursor_over());
        if out.0 != over { out.0 = over; }
        return;
    }
    let over = avatar.is_open() || window.and_then(|w| w.cursor_position()).is_some_and(|c| {
        let p = c / scale.0.max(1e-3);
        // Hidden panels take no clicks; the minimap may still be there (a hidden one is under no pointer, `hide`).
        if hidden.as_deref().is_some_and(|hidden| hidden.panels()) { return radar.iter().any(|r| r.cursor_over()); }
        if status.fallback_card().is_some_and(|r| r.contains(p)) { true }
        else if stock.layout.is_some() { stock.solid.iter().any(|r| r.contains(p)) }
        else { layout.0.solid(state.height).iter().any(|r| r.contains(p)) }
    });
    if out.0 != over {
        out.0 = over;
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
