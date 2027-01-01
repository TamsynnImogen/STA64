//! What differs between the games when a craft carries out an order of its own accord. The order code asks these rules
//! and never the game.
//!
//! **S**: read from the game's executable or hook, static; **?**: not compared; **ours**: STA64's own choice.

use sta_content::Profile;

/// What a craft on the scout order minds besides an enemy hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ScoutCaution {
    /// It flees from an armed enemy it could fight, before any hit.
    pub(super) flees_an_armed_enemy: bool,
    /// A person's scout never heads for a point in a nebula that does damage or switches shields off. A computer
    /// player's does not look.
    pub(super) persons_avoid_harmful_nebulae: bool,
}

/// Whether a script's go command toward an object goes to wherever the object is ([`super::follow`]); else it is a move
/// to where the object was when it was given.
pub(super) fn goes_after_objects(profile: Profile) -> bool {
    match profile {
        Profile::Native => false,      // ours
        Profile::Sta1Classic => false, // ?
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

impl ScoutCaution {
    pub(super) fn of(profile: Profile) -> Self {
        let minds = match profile {
            Profile::Native => false,      // ours
            Profile::Sta1Classic => false, // ?
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
        };
        Self { flees_an_armed_enemy: minds, persons_avoid_harmful_nebulae: minds }
    }
}
