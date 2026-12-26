//! Whose action camera each game has.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original; **?**
//! not established.

use sta_content::Profile;

/// Whether the shot director of Armada II's engine ([`super::a2`]) picks the window's subject and moves its camera. Else both follow
/// the Armada I window's rules: its choice of subject, seen in a fixed oblique frame.
pub(super) fn runs_the_shot_director(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        // ?: the subject as a player of the originals tells it, the camera not measured.
        Profile::Sta1Classic => false,
        Profile::Sta2Classic => true, // S
        // S: the same code, and no hook changes its choice of subject or its framing.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}
