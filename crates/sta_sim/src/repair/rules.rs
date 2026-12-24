//! What differs between the games in repair and the retreat to it.

use sta_content::Profile;

/// Whether a craft keeps the shield points it had when its shield generator was switched off
/// ([`super::downed_shields`]; read from the executables and the hooks, static).
pub(super) fn keeps_downed_shields(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Native => false,
    }
}
