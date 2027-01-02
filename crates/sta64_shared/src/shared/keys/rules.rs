//! What differs between the games in STA64's own default keys.

use bevy::prelude::KeyCode;
use sta_content::Profile;

/// The content whose keys are shown where no game is asked: STA64's own (STA64's own choice).
pub(super) const NO_GAME: Profile = Profile::Native;

/// The default key that selects the next ship (read from data).
pub(super) fn next_ship(profile: Profile) -> &'static [KeyCode] {
    match profile {
        Profile::Sta1Classic => &[KeyCode::KeyN],
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => &[KeyCode::BracketLeft],
        Profile::Fo4 => &[KeyCode::KeyW],
    }
}
