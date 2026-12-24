//! What differs between the games when a unit chooses a target on its own.

use sta_content::Profile;

/// Whose own picks leave derelicts alone. An attack order on a derelict is not a pick and always fires.
pub(crate) struct DerelictPicks {
    pub humans_leave: bool,
    pub computers_leave: bool,
    /// A unit on search and destroy takes them all the same.
    pub searching_takes: bool,
    /// The units of this race take them too.
    pub race_takes: Option<&'static str>,
    /// The enemy slots of an automatic special follow the same rule.
    pub specials_leave: bool,
}

/// The race the Armada II family's target choice exempts, by the engine's fixed lookup name (read from the
/// executable, static).
const DERELICT_HUNTERS: &str = "species8472";

pub(crate) fn derelict_picks(profile: Profile) -> DerelictPicks {
    match profile {
        // Ours, not chosen.
        Profile::Native => DerelictPicks { humans_leave: false, computers_leave: false, searching_takes: false, race_takes: None, specials_leave: false },
        // Read from the executable, static; humans measured. Search and destroy and the specials were not compared.
        Profile::Sta1Classic => DerelictPicks { humans_leave: true, computers_leave: false, searching_takes: false, race_takes: None, specials_leave: false },
        // Read from the executable, static; measured in Roots, but for the exempt race and a computer's units.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            DerelictPicks { humans_leave: true, computers_leave: true, searching_takes: true, race_takes: Some(DERELICT_HUNTERS), specials_leave: true }
        }
    }
}

/// Whether every own pick of a target (assist, guard, attack without a target, search and destroy) leaves out a
/// unit inside a hiding nebula the picker is outside of, not only the idle one.
pub(crate) fn every_pick_asks_the_nebula(profile: Profile) -> bool {
    match profile {
        // Ours, not chosen.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executable, static.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}
