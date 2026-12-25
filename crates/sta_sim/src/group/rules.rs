//! What each game does with the groups of one order. The group code asks these rules and never the game. What a
//! header's key sets is in [`sta_content::GroupRules`].
//!
//! Grades: **S** read from the game's executable, static; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// Whether the places of one order's clusters are kept apart where they would overlap ([`super::places`]).
/// Otherwise their distance depends on the number of craft alone (S).
pub(crate) fn cluster_places_are_kept_apart(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic => false, // ours, S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // ours
    }
}
