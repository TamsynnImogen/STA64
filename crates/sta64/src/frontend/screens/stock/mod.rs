//! The stock-layout front end (UI-22): main, single player, Instant Action (game
//! setup) and options. The main page follows the Fleet Ops navigation column.
//! Other screens use the Armada II shell regions where they fit STA64's controls.
//! The active mount supplies the optional shell art. Replaces
//! UI-07's layouts as the default ([`ScreenLayout::Stock`]); map select and mod
//! select keep UI-07's list screens, and [`ScreenLayout::Plain`] keeps the old
//! layouts of every screen.
//!
//! - [`layout`]: the regions (design 800x600) and how they fit a window; each is
//!   graded *measured* (Refit's bench on Armada II) or *arranged* (ours, not measured).
//! - Game setup: a dropdown per seat for who plays, the side (every playable faction
//!   of the install, in its skirmish order) and the team; the map's labels and a
//!   preview of its start positions; match mode outside the seat rows, resources
//!   and officer limit beside the preview and on Advanced;
//!   Launch writes [`StartGame`](super::StartGame) with the draft's `GameSetup`.
//! - Texts: the mounted `label.map` key where there is one, else translated English.

use bevy::math::Vec2;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

pub mod layout;
mod main_menu;
mod graphics;
pub(super) mod a2_options;
pub(super) mod fo_options;
pub(crate) mod controls;
pub use graphics::{GraphicsInfo, GraphicsPart};
mod screens;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod gpu;

pub use layout::{Grade, Region, Slot};
pub(crate) use screens::{CaptionBox, fit_captions};
pub use screens::{Placed, SeatDrop, StockBoxNode, cap, options_body, preview_dots, race_ids, spawn};
pub(crate) use main_menu::paint as paint_main_menu;
pub(crate) use main_menu::PictureCard;
#[cfg(test)]
pub(crate) use main_menu::{MainMenuLabel, PictureCardHoverLabel};

use super::{Col, Screen, ScreenData, SeatControl, SetupDraft};
use crate::ui::theme::DropdownChanged;

/// Which layouts the front end shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenLayout {
    /// The stock games' arrangement (UI-22).
    #[default]
    Stock,
    /// UI-07's LCARS-panel layouts.
    Plain,
}

/// Whether the stock layout has this screen (the others keep UI-07's).
pub fn covers(screen: Screen) -> bool {
    matches!(screen, Screen::Main | Screen::SinglePlayer | Screen::Setup | Screen::Advanced | Screen::Settings | Screen::SettingsPage(_))
}

/// The size of the box the stock screens are laid out in, logical px: the window
/// divided by the UI scale, fitted ([`layout::fit_box`]).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct StockBox(pub Vec2);

impl Default for StockBox {
    fn default() -> Self {
        StockBox(Vec2::new(1440.0, 1080.0))
    }
}

/// The in-game options panel's selected tab, kept across rebuilds.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct OptionsTab(pub usize);

/// The seat dropdown that had keyboard focus when a choice rebuilt the screen.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Refocus(pub Option<(usize, Col)>);

pub(crate) fn track_tab(mut changes: MessageReader<crate::ui::theme::TabChanged>, mut tab: ResMut<OptionsTab>) {
    for c in changes.read() {
        if tab.0 != c.index {
            tab.0 = c.index;
        }
    }
}

/// Give a rebuilt seat dropdown the focus its predecessor had.
pub(super) fn restore_focus(mut want: ResMut<Refocus>, seats: Query<(Entity, &SeatDrop)>, mut focus: ResMut<crate::ui::theme::KitFocus>) {
    let Some((row, col)) = want.0 else { return };
    if let Some((e, _)) = seats.iter().find(|(_, d)| d.row == row && d.col == col) {
        focus.0 = Some(e);
        want.0 = None;
    }
}

pub(crate) fn track_box(window: Query<&Window, With<PrimaryWindow>>, scale: Option<Res<UiScale>>, mut out: ResMut<StockBox>) {
    let Ok(w) = window.single() else { return };
    let s = scale.map_or(1.0, |s| s.0).max(0.01);
    let want = layout::fit_box(Vec2::new(w.width() / s, w.height() / s));
    if want != Vec2::ZERO && out.0 != want {
        out.0 = want;
    }
}

/// A seat's dropdown changed: the draft follows.
pub(super) fn on_dropdowns(mut changes: MessageReader<DropdownChanged>, seats: Query<&SeatDrop>, data: Res<ScreenData>, draft: Option<ResMut<SetupDraft>>, mut refocus: ResMut<Refocus>) {
    let Some(mut draft) = draft else { return };
    for c in changes.read() {
        let Ok(&SeatDrop { row, col }) = seats.get(c.entity) else { continue };
        refocus.0 = Some((row, col));
        match col {
            Col::Control => {
                if let Some(&control) = SeatControl::choices(draft.observing).get(c.index) {
                    set_control(&mut draft, row, control);
                }
            }
            Col::Race => {
                if draft.assault_lock(&data, row).is_some_and(|lock| lock.race.is_some()) { continue; }
                let race = match c.index.checked_sub(1) {
                    Some(index) => data.races_for_map(draft.map).get(index).cloned(),
                    None => Some(super::data::RANDOM_SIDE.to_owned()),
                };
                if let (Some(id), Some(seat)) = (race, draft.seats.get_mut(row)) {
                    seat.race = id;
                }
            }
            Col::Team => {
                if c.index >= draft.seats.len() || !draft.assault_lock(&data, row).is_some_and(|lock| lock.team.is_some()) {
                    draft.choose_team(row, c.index);
                } else if draft.observer_row() == Some(row) {
                    draft.set_observing(false);
                }
            }
        }
    }
}

/// Give seat `row` the control `to`, keeping one player: taking the player's seat
/// hands the old one to a computer, and a player stepping off passes the role to the
/// next seat (a lone seat stays the player).
pub fn set_control(draft: &mut SetupDraft, row: usize, to: SeatControl) {
    draft.select_control(row, to);
}

/// Live display information. Device and backend selection belongs to renderer startup.
#[allow(clippy::too_many_arguments)]
pub(crate) fn read_graphics_info(
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    windows: Query<&bevy::window::OnMonitor, With<PrimaryWindow>>,
    monitors: Query<&bevy::window::Monitor>,
    quality: Option<Res<crate::render::quality::RenderQuality>>,
    post: Option<Res<crate::render::post::PostFx>>,
    data: Option<Res<crate::frontend::screens::ScreenData>>,
    mut info: ResMut<GraphicsInfo>,
) {
    let team_colors = data.is_some_and(|d| crate::render::team_colour_option::offered(d.content.profile()));
    let mut next = GraphicsInfo { team_colors, ..default() };
    if let Some(adapter) = adapter {
        next.adapter = adapter.name.clone();
        next.renderer = format!("{:?}", adapter.backend);
    }
    if let Ok(on_monitor) = windows.single()
        && let Ok(monitor) = monitors.get(on_monitor.0)
    {
            next.monitor = format!("{} - {} x {}", monitor.name.as_deref().unwrap_or("Current display"), monitor.physical_width, monitor.physical_height);
    }
    if let Some(q) = quality {
        next.quality_active = true;
        next.msaa = q.msaa;
        next.shadows = q.shadows;
    }
    if let Some(fx) = post {
        next.post_active = true;
        next.bloom = fx.bloom;
        next.post_aa = match fx.aa {
            crate::render::post::Aa::Off => None,
            crate::render::post::Aa::Fxaa => Some("FXAA".to_owned()),
            crate::render::post::Aa::Smaa => Some("SMAA".to_owned()),
        };
    }
    if *info != next { *info = next; }
}

/// The reference uses checkbox marks over the scene, without filled button rows.
#[allow(clippy::type_complexity)]
pub(crate) fn paint_graphics_checks(mut checks: Query<&mut BackgroundColor, (With<crate::ui::theme::Checkbox>, Or<(With<crate::frontend::screens::view::SettingToggle>, With<crate::frontend::screens::view::WindowedMode>)>)>) {
    for mut background in &mut checks { background.0 = Color::NONE; }
}
