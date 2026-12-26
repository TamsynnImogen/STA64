//! What differs between the games in the weapon pictures of a selected ship.

use sta_content::Profile;

/// How a picture shows a wait longer than the class's `shotDelay` (a reload slowed by the crew or an effect).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LongWait {
    /// The warning colour, alternating with the bare underlay.
    Warns,
    /// As a ready weapon.
    LooksReady,
}

pub(super) fn long_wait(profile: Profile) -> LongWait {
    match profile {
        // Read from the hooks, static.
        Profile::Fo3 | Profile::FleetOps4 => LongWait::Warns,
        // Read from the hook's patch, static.
        Profile::Fo4 => LongWait::LooksReady,
        // They draw no weapon pictures.
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => LongWait::LooksReady,
    }
}

/// The `buttonSlot` with which a weapon's picture takes the layout's `systemIconHealthyColor` as its ready colour;
/// `None` where no slot does.
pub(super) fn system_colour_slot(profile: Profile) -> Option<i64> {
    match profile {
        // Read from the hook and the executable, static.
        Profile::Fo4 => Some(-1),
        // Read from the hooks, static.
        Profile::Fo3 | Profile::FleetOps4 => None,
        // They draw no weapon pictures.
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => None,
    }
}
