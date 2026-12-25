//! Which interface is shown.

use bevy::prelude::*;
use sta_content::Profile as GameProfile;

/// The interface in effect. Presentation only: gameplay rules belong to `sta_content::Profile`. Written by
/// `ui::profile` from the mount and the player's preference.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiProfile {
    #[default]
    Lcars,
    /// Armada I's own HUD (UI-19): its panels and fixed control grid.
    Armada1,
    Armada2,
    FleetOps,
}

impl UiProfile {
    pub fn is_stock(self) -> bool {
        self != Self::Lcars
    }

    pub fn from_game(game: GameProfile) -> Self {
        match game {
            GameProfile::Sta2Classic => Self::Armada2,
            // FO 3.x, FO 4 and Roots share the same VCL shell forms, backdrops and button set (static + data).
            GameProfile::Fo3 | GameProfile::Fo4 | GameProfile::FleetOps4 => Self::FleetOps,
            GameProfile::Sta1Classic => Self::Armada1,
            GameProfile::Native => Self::Lcars,
        }
    }
}
