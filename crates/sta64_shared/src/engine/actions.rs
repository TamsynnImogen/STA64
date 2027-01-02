//! Stable settings vocabulary, independent of physical keys and GUI capture.

use sta_sim::movement::{FORM_COLUMN, FORM_LINE, FORM_WEDGE};

/// A bindable action. The file names are the [`Action::name`]s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// Held: clicks and group keys add to the selection or group.
    AddModifier,
    /// Held with a digit: assign the selection to that control group.
    GroupModifier,
    /// Held with a digit: select the group and centre the camera at once
    /// (stock's Shift+N, moved to Alt by QOL-4).
    CentreModifier,
    /// Select every own unit of the selected units' class.
    SelectType,
    /// A control group by its place, 0 to 9: the groups of the keys 1 to 9 and 0 ([`group_digit`]).
    Group(u8),
    /// Stop the selected units.
    Stop,
    StandDown,
    Move,
    OrdersMenu,
    Repair,
    PriorityRepair,
    Attack,
    Guard,
    Patrol,
    Scout,
    Search,
    Transport,
    HeroTransport,
    Colonize,
    Decommission,
    /// Toggle the selected units' point defence (UI-31).
    PointDefence,
    /// Set the selection's formation: one of the `movement::FORM_*` kinds.
    Formation(u8),
    /// Held with `GroupModifier` (Ctrl): write a playtest capture folder (TOOL-14).
    Capture,
    /// Open the in-game menu (UI-34). The stock games bind `mainMenu` to Esc.
    GameMenu,
    /// Held with a reveal key to toggle a client-only visibility layer.
    RevealModifier,
    /// Toggle the fog of war while the reveal modifier is held.
    RevealFog,
    /// Toggle the shroud while the reveal modifier is held.
    RevealShroud,
    /// Pause or resume a single-player match (UI-48; the stock games bind
    /// `pauseGame` to the Pause key).
    PauseGame,
    /// `select_next_ship` (UI-32): on Roots every damaged combat ship on screen, elsewhere the
    /// next own ship. Stock A2 binds it to `[` and Roots to W.
    SelectNextShip,
    /// Held with the reveal modifier: cycle the map grid's mode (grid, grid with height bars, none). STA64's own
    /// binding (interim); Alt+G by default.
    GridToggle,
    /// Toggle the cinematic view (stock `Input.map` binds it to CapsLock).
    ToggleTactical,
    /// Held while giving a group move order to flip between formation and group move
    /// (ADR 0011 G4; `Input.map` binds `control` to Control in all four games).
    MoveModeModifier,
    /// Show or leave the build page (stock `toggle_build`, B in every game).
    BuildMenu,
    /// Recrew the selected stations. Only the Armada II family's command hotkey table gives it a command
    /// (`ui::hud::stock::toggles`); `Input.map` binds it to R, on Roots to Q.
    Recrew,
    /// Held: right-clicks lay the points of a move path instead of moving; letting go sends the path, one order
    /// per point, each after the one before (the originals' `enter_waypoint`, on Tab). Tab also cycles the strategic icons when no point was laid while it was held.
    EnterWaypoint,
    /// Held without a mouse button: the order point stays put and moving the mouse up or down raises or lowers
    /// it. Only while "Shift queues orders (legacy)" is on (`KeyBindings::shift_queues`); otherwise Shift
    /// ([`Action::AddModifier`]) lifts the point, as in Armada II. STA64's own binding: the backquote key.
    HeightModifier,
    // The actions below have no default key: the install's input map gives one, or the player.
    /// Select the own units on screen.
    SelectAll,
    /// Select the next idle own combat ship, and likewise for the three below.
    NextCombatShip,
    NextNonCombatShip,
    NextConstructionShip,
    NextTradeStation,
    /// Show the next unit of the selection.
    FocusNext,
    /// Take the selected units out of every control group.
    LeaveGroups,
    /// Step the HUD through its hidden states.
    HideHud,
    /// Put the camera's angle and distance back.
    ResetView,
    /// Show the player's start with the view reset.
    CentreStart,
    /// Write a picture of the screen.
    Screenshot,
    /// Write a picture of the screen without the HUD.
    CleanScreenshot,
    /// Save the running match at once.
    QuickSave,
}

/// The control groups there are: one per digit key.
pub const GROUPS: usize = 10;

/// The number of the group at `place`: the digit of its key in the fresh bindings, so 1 to 9 and then 0 (read from the
/// executables of the Armada II family, static).
pub fn group_digit(place: u8) -> u8 {
    (place + 1) % GROUPS as u8
}

impl Action {
    pub const ALL: [Action; 60] = [
        Action::AddModifier,
        Action::GroupModifier,
        Action::CentreModifier,
        Action::SelectType,
        Action::Group(0),
        Action::Group(1),
        Action::Group(2),
        Action::Group(3),
        Action::Group(4),
        Action::Group(5),
        Action::Group(6),
        Action::Group(7),
        Action::Group(8),
        Action::Group(9),
        Action::Stop,
        Action::StandDown,
        Action::Formation(FORM_LINE),
        Action::Formation(FORM_COLUMN),
        Action::Formation(FORM_WEDGE),
        Action::Capture,
        Action::GameMenu,
        Action::RevealModifier,
        Action::RevealFog,
        Action::RevealShroud,
        Action::PauseGame,
        Action::SelectNextShip,
        Action::PointDefence,
        Action::GridToggle,
        Action::ToggleTactical,
        Action::MoveModeModifier,
        Action::Move,
        Action::OrdersMenu,
        Action::Repair,
        Action::PriorityRepair,
        Action::Attack,
        Action::Guard,
        Action::Patrol,
        Action::Scout,
        Action::Search,
        Action::Transport,
        Action::HeroTransport,
        Action::Colonize,
        Action::Decommission,
        Action::BuildMenu,
        Action::Recrew,
        Action::EnterWaypoint,
        Action::HeightModifier,
        Action::SelectAll,
        Action::NextCombatShip,
        Action::NextNonCombatShip,
        Action::NextConstructionShip,
        Action::NextTradeStation,
        Action::FocusNext,
        Action::LeaveGroups,
        Action::HideHud,
        Action::ResetView,
        Action::CentreStart,
        Action::Screenshot,
        Action::CleanScreenshot,
        Action::QuickSave,
    ];

    pub fn name(self) -> String {
        match self {
            Action::AddModifier => "add_modifier".into(),
            Action::GroupModifier => "group_modifier".into(),
            Action::CentreModifier => "centre_modifier".into(),
            Action::SelectType => "select_type".into(),
            Action::Group(n) => format!("group{}", group_digit(n)),
            Action::Stop => "stop".into(),
            Action::StandDown => "stand_down".into(),
            Action::Move => "move".into(),
            Action::OrdersMenu => "orders_menu".into(),
            Action::Repair => "repair".into(),
            Action::PriorityRepair => "priority_repair".into(),
            Action::Attack => "attack".into(),
            Action::Guard => "guard".into(),
            Action::Patrol => "patrol".into(),
            Action::Scout => "scout".into(),
            Action::Search => "search".into(),
            Action::Transport => "transport".into(),
            Action::HeroTransport => "hero_transport".into(),
            Action::Colonize => "colonize".into(),
            Action::Decommission => "decommission".into(),
            Action::PointDefence => "point_defence".into(),
            Action::Formation(FORM_LINE) => "formation_line".into(),
            Action::Formation(FORM_COLUMN) => "formation_column".into(),
            Action::Formation(_) => "formation_wedge".into(),
            Action::Capture => "capture".into(),
            Action::GameMenu => "game_menu".into(),
            Action::RevealModifier => "reveal_modifier".into(),
            Action::RevealFog => "reveal_fog".into(),
            Action::RevealShroud => "reveal_shroud".into(),
            Action::PauseGame => "pause_game".into(),
            Action::SelectNextShip => "select_next_ship".into(),
            Action::GridToggle => "grid_toggle".into(),
            Action::ToggleTactical => "toggle_tactical".into(),
            Action::MoveModeModifier => "move_mode_modifier".into(),
            Action::BuildMenu => "build_menu".into(),
            Action::Recrew => "recrew".into(),
            Action::EnterWaypoint => "enter_waypoint".into(),
            Action::HeightModifier => "height_modifier".into(),
            Action::SelectAll => "select_all".into(),
            Action::NextCombatShip => "next_combat_ship".into(),
            Action::NextNonCombatShip => "next_non_combat_ship".into(),
            Action::NextConstructionShip => "next_construction_ship".into(),
            Action::NextTradeStation => "next_trade_station".into(),
            Action::FocusNext => "focus_next".into(),
            Action::LeaveGroups => "leave_groups".into(),
            Action::HideHud => "hide_hud".into(),
            Action::ResetView => "reset_view".into(),
            Action::CentreStart => "centre_start".into(),
            Action::Screenshot => "screenshot".into(),
            Action::CleanScreenshot => "clean_screenshot".into(),
            Action::QuickSave => "quick_save".into(),
        }
    }

    /// Whether an Armada II family palette with a command hotkey table gives this action's command
    /// (`ui::hud::stock::toggles`).
    pub fn command_table(self) -> bool {
        matches!(self, Action::Transport | Action::Attack | Action::Guard | Action::Patrol | Action::Repair
            | Action::PriorityRepair | Action::Scout | Action::Search | Action::Decommission | Action::Recrew)
    }

    pub fn from_name(s: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_persisted_action_has_a_distinct_reversible_name() {
        for action in Action::ALL {
            assert_eq!(Action::from_name(&action.name()), Some(action));
        }
        assert_eq!(Action::from_name("group0"), Some(Action::Group(9)), "the group of the zero key");
        assert_eq!(Action::from_name("group10"), None);
    }
}
