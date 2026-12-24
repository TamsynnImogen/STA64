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

/// Whether an attack that is under way, ordered or picked, ends when its target loses the last of its crew: the
/// attacks of a human's units. A computer's go on, and so do those that [`DerelictPicks`] exempts.
pub(crate) fn a_lost_crew_ends_a_humans_attack(profile: Profile) -> bool {
    match profile {
        // Measured, both kinds of seat; the exempt race and search and destroy read from the executable, static.
        Profile::Fo4 => true,
        // Read from the executable, static: the Fleet Operations hooks leave the test alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => true,
        // Every attack ends there, a computer's too (`Sim::a1_drop_attacks_on`).
        Profile::Sta1Classic => false,
        // Ours, not chosen.
        Profile::Native => false,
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
