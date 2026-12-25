//! Whose match the client shows.

use bevy::prelude::*;
use sta_sim::PlayerId;

/// Whose eyes the map is drawn through. `None` shows every unit in the view; `Some(p)` what
/// `WorldView::visible_to(p)` lists, plus neutral scenery (see `render::units::is_scenery_class`), which stays drawn unseen.
/// Written by `map` (the seat of the match), `frontend::scene` (none in the menu scene) and `bench`.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LocalPlayer(pub Option<PlayerId>);
