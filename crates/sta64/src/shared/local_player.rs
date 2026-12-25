//! Whose match the client shows.

use bevy::prelude::*;
use sta_sim::PlayerId;

/// Whose eyes the map is drawn through. `None` shows every unit in the view; `Some(p)` what
/// `WorldView::visible_to(p)` lists, plus neutral scenery (see `render::units::is_scenery_class`), which stays drawn unseen.
/// Written by `map` (the seat of the match), `frontend::scene` (none in the menu scene) and `bench`.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LocalPlayer(pub Option<PlayerId>);

/// The local player's race, once the match is built: what the HUD and the
/// music are set from. Written by `map`, and by `editor` in a playtest.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct LocalRace {
    pub name: String,
    pub interface: Option<String>,
    pub interface_sprites: Option<String>,
    /// The race ODF's `interfaceSpritesOverrideGlobal` (STA64 extension): its sprite table wins
    /// over the global GUI sprite file.
    pub sprites_override_global: bool,
    /// The gameplay playlist (calm music), empty when the install names none.
    pub music: Vec<String>,
    /// The race ODF's in-game button sounds (`clickSound`, `rolloverSound` or their defaults);
    /// `None` in Armada I, whose engine has no such keys, and for a race the install does not list.
    pub button_sounds: Option<sta_content::RaceButtonSounds>,
}
