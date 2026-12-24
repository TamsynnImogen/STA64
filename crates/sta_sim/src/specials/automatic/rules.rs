//! What differs between the games when a computer player, or a craft on its own, chooses a special weapon.

use sta_content::Profile;

/// A special that only does damage has a score, so the choice can fall on it.
pub(super) fn scores_damage_specials(profile: Profile) -> bool {
    match profile {
        // The computer's choice does not run here.
        Profile::Native => false,
        // Not read.
        Profile::Sta1Classic => false,
        // The score every ordnance class without one of its own has: read from the executables, static; no hook
        // changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}
