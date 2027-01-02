//! What is running: the front end's flow, a cutscene, the map editor. Run conditions that systems all over the
//! client share.

use bevy::prelude::*;

use crate::app::AppState;
use crate::engine::lifecycle::Lifecycle;

/// Present when the app runs the front end flow (the map view then waits for the
/// loading screen instead of building at start). Written once, at the start, by `game::flow`.
#[derive(Resource)]
pub struct Flow;

/// Whether the map view's systems run: always outside the front end flow, and
/// from loading to the match's end inside it.
pub fn match_running(state: Option<Res<State<AppState>>>, flow: Option<Res<Flow>>) -> bool {
    match (flow, state) {
        (Some(_), Some(s)) => matches!(s.get(), AppState::Loading | AppState::InGame),
        _ => true,
    }
}

/// Cineractive mode as the script set it. Written by `ui::presentation`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CineractiveState {
    pub on: bool,
    pub skippable: bool,
}

/// The one "a cutscene is running" predicate: the announcement and acknowledgement voices
/// (`audio::voices`), the "construction complete" advisor lines (`audio::sfx`), the event
/// log's notices (`ui::notices::events_to_notices`) and the player's selection and orders
/// (`input`, the HUD's buttons) all ask it, so those cannot disagree. The notification
/// feeds and HUD also respect it in `sync_notification_visibility` and
/// `game::flow::show_match_ui`. True while a script's cineractive is on.
/// Fleet Operations Roots' intros declare theirs the same way (`Cineractive.active`), so no
/// separate input-lock call exists to honour; whether the original also locks selection is
/// not measured (Cedric's playtest reports ships selectable and speaking in that intro).
pub fn cutscene_running(cine: Option<Res<CineractiveState>>) -> bool {
    cine.is_some_and(|c| c.on)
}

/// The map editor is open over the match: the sim stands still and the editor has the map's input. Inserted and
/// removed by `editor`, together with its own state.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorOpen;

/// The match is played, not edited.
pub fn play_mode(editor: Option<Res<EditorOpen>>) -> bool {
    editor.is_none()
}

/// The page of the menu that is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuPage {
    #[default]
    Main,
    Options,
    Diagnostics,
    /// "Leave this match?"
    ConfirmExit,
    /// "Quit to the desktop?"
    ConfirmQuit,
}

/// Whether the menu is open and where it is. Always present once the plugin is added; closed
/// outside a match. Written by `ui::ingame_menu`.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InGameMenu {
    pub open: bool,
    pub page: MenuPage,
}

/// The mission's window (briefing, objectives or a message) is over the match. While it shows it owns the pointer
/// and keys and holds a match that is not networked (Armada II family: seen on the bench). Written by
/// `ui::presentation`.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MissionWindow(pub bool);

/// Run condition for the map's input systems: neither the menu nor the mission's window is over the match.
pub fn menu_closed(menu: Option<Res<InGameMenu>>, window: Option<Res<MissionWindow>>) -> bool {
    !menu.is_some_and(|m| m.open) && !window.is_some_and(|w| w.0)
}

/// Shared F11 debug overlay state: hidden by default in matches, visible in the bare map viewer.
/// Written by `map::hud_toggle`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugOverlay(pub bool);

/// A campaign mission is running, from its start request to the debrief. Inserted and removed by
/// `game::mission_host`, together with its own `MissionRun`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissionRunning;

/// The match is a network game. Inserted and removed by `game::net_match`, together with the match's peer (`NetGame`).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetGameRunning;

/// The menu scene is open: the ships on the map are the front end's picture, not a match. Inserted and removed by
/// `frontend::scene`, together with its own `MenuScene`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSceneOpen;

/// What the match was set up to show from the start. Inserted by `game` with the match's `ActiveMatch` and removed
/// with it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchFogLifted {
    pub fog: bool,
    pub shroud: bool,
}

/// A movie plays in a panel of the HUD, or waits for one. Written by `media`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelMovie(pub bool);

/// The map picker opens authored placements for sandbox test play. Inserted and removed by `editor`.
#[derive(Resource)]
pub struct AuthoringRun;

/// Leave the match for the front end. Read by `game::flow`.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaveMatch;

/// The name of the map the match is played on. Inserted by `game` with the match's `ActiveMatch` and removed with it.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MatchMap(pub String);

/// The setup of the network game, whose link keeps no replay. Inserted and removed by `game::net_match`, together with
/// the match's peer (`NetGame`).
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct NetSetup {
    pub map: String,
    pub races: Vec<(sta_sim::PlayerId, String)>,
}

/// Whether the client runs. Absent on desktop, so ordinary desktop scheduling is unchanged. Written by `platform`.
#[derive(Resource)]
pub struct LifecycleGate(pub Lifecycle);

impl LifecycleGate {
    pub fn is_foreground(&self) -> bool {
        self.0 == Lifecycle::Running
    }
}

/// Run condition: the client is not suspended.
pub fn foreground(gate: Option<Res<LifecycleGate>>) -> bool {
    gate.is_none_or(|gate| gate.is_foreground())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The systems behind this condition (the map's clicks and keys, the HUD's, the camera's) rest under either.
    #[test]
    fn the_menu_and_the_missions_window_each_hold_the_players_input() {
        #[derive(Resource, Default)]
        struct Ran(u32);
        let mut app = App::new();
        app.init_resource::<Ran>().add_systems(Update, (|mut ran: ResMut<Ran>| ran.0 += 1).run_if(menu_closed));
        app.update();
        assert_eq!(app.world().resource::<Ran>().0, 1, "neither is there");
        for (menu, window, runs) in [(false, true, 0), (true, false, 0), (false, false, 1)] {
            app.insert_resource(Ran::default()).insert_resource(InGameMenu { open: menu, ..default() }).insert_resource(MissionWindow(window));
            app.update();
            assert_eq!(app.world().resource::<Ran>().0, runs, "menu {menu}, window {window}");
        }
    }
}
