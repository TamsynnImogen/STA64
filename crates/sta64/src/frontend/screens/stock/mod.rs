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

use bevy::prelude::*;

pub mod layout;
mod main_menu;
pub(super) mod a2_options;
pub(super) mod fo_options;
mod screens;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod gpu;

pub use layout::{Grade, Region, Slot};
// Temporary, until INT-11: moved to `ui/` (ADR 0016 K3, K5).
pub(crate) use crate::ui::options::{controls, graphics, read_graphics_info};
pub use crate::ui::options::{GraphicsInfo, GraphicsPart, OptionsTab};
pub use crate::ui::shell_layout::StockBox;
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

/// The seat dropdown that had keyboard focus when a choice rebuilt the screen.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Refocus(pub Option<(usize, Col)>);

/// Give a rebuilt seat dropdown the focus its predecessor had.
pub(super) fn restore_focus(mut want: ResMut<Refocus>, seats: Query<(Entity, &SeatDrop)>, mut focus: ResMut<crate::ui::theme::KitFocus>) {
    let Some((row, col)) = want.0 else { return };
    if let Some((e, _)) = seats.iter().find(|(_, d)| d.row == row && d.col == col) {
        focus.0 = Some(e);
        want.0 = None;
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
                    Some(index) => data.races().get(index).cloned(),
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

/// The shared Graphics page offers Team Colors where the mounted game has the option.
pub(crate) fn offer_team_colors(data: Option<Res<ScreenData>>, mut info: ResMut<GraphicsInfo>) {
    let team_colors = data.is_some_and(|d| crate::render::team_colour_option::offered(d.content.profile()));
    if info.team_colors != team_colors { info.team_colors = team_colors; }
}

pub(super) fn open_controls(mut commands: Commands) {
    commands.insert_resource(controls::ControlsPageOpen);
}

pub(super) fn close_controls(mut commands: Commands) {
    commands.remove_resource::<controls::ControlsPageOpen>();
}
