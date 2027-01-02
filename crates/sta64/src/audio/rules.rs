//! What each game says and sounds differently (ADR 0017).

use sta_content::Profile;

/// Whether a hit that names no sound of its own plays STA64's general shield or hull hit. The Armada II family knows no
/// such sound (read from the executable and the hooks, static); Armada I was not read.
pub fn general_hit_sound(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic => true,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    }
}

/// Whether a finished build is announced where it stands; the original games say it as a voice (`super::voices`).
pub fn announces_builds_in_place(profile: Profile) -> bool {
    match profile {
        Profile::Native => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    }
}

/// Whether the computer names the lack a waiting build has, and answers a transport the clicked object refuses (read from
/// the executable, static). Armada I was not read.
pub fn computer_names_refusals(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic => false,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// Whether the hooks' own weapons say their `eventFire` (read from the hooks, static).
pub fn hook_weapons_speak(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => false,
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}
