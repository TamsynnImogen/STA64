//! What differs between the games when a craft gets its weapons, and when a script writes its energy.

use sta_content::Profile;

pub(crate) struct WeaponStart {
    /// A special or replacement weapon of a new craft starts on the initial reload of its mount.
    pub specials_wait: bool,
    /// A cannon with a numbered cycle fires its first shot after the cycle's first delay, not after `shotDelay`.
    pub cycle_times_first_shot: bool,
    /// A script's special energy is stored as written, not held within the pool.
    pub energy_as_written: bool,
}

/// The Armada II family: read from the executables and the hooks, static; the first shot measured in Roots.
pub(crate) fn weapon_start(profile: Profile) -> WeaponStart {
    match profile {
        Profile::Native => WeaponStart { specials_wait: false, cycle_times_first_shot: true, energy_as_written: false },
        Profile::Sta1Classic => WeaponStart { specials_wait: false, cycle_times_first_shot: false, energy_as_written: false },
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            WeaponStart { specials_wait: true, cycle_times_first_shot: false, energy_as_written: true }
        }
    }
}

/// A mine waits for an enemy it may take ([`crate::Sim::mine_takes`]) and measures to the unit's hull, not its centre.
pub(crate) fn mine_picks_enemies(profile: Profile) -> bool {
    match profile {
        Profile::Native => false,
        // Every owner but a mutual ally: read from the executable, static; measured.
        Profile::Sta1Classic => false,
        // Read from the executables, static; the hooks leave the search alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}
