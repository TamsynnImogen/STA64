//! What differs between the games in the cinematic window.

use sta_content::Profile;

/// Whether the game's window can show the still picture instead of the live one, which is what the "Cinematic window"
/// setting chooses.
pub(super) fn has_still_option(profile: Profile) -> bool {
    match profile {
        // Read from the executable, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Armada I's window has no still picture under the live one.
        Profile::Sta1Classic => false,
        // It has no stock interface layout.
        Profile::Native => false,
    }
}
