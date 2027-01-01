//! What the map draws differently in each game (ADR 0017).

use sta_content::Profile;

/// Whether a mission script's call for a new background also builds the stars again from the starfield ODF it names
/// (read from the executable, static). Armada I's scripts have no such call.
pub fn scripts_replace_the_stars(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic => false,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}
