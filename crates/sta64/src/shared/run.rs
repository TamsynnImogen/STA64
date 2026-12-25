//! What is running: the front end's flow, a cutscene, the map editor. Run conditions that systems all over the
//! client share.

use bevy::prelude::*;

use crate::app::AppState;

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
