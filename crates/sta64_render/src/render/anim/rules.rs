//! How yards move with their building in each game, and whether a unit's tracks rest while nothing plays them.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// Whether a builder of `class` without `buildAnimation` keeps still while it builds. Every other builder plays its event
/// tracks when a build starts and ends.
pub(super) fn yard_rests_without_the_key(profile: Profile, class: &str) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => class == "shipyard", // S; its starbases: ?
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => matches!(class, "shipyard" | "starbase"), // S
    }
}

/// How a yard whose ODF sets `buildAnimation` moves: when its model stands open, and how it moves between its two ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum YardMotion {
    /// Shut until its first build ends, then open while it does not build. A change moves on from the pose it has.
    AfterFirstBuild,
    /// Open while it does not build. A change moves on from the pose it has.
    WhileIdle,
    /// Open while it does not build, but it stays as it is while a craft it built leaves through its build output. Each
    /// change plays from the end of the motion.
    HeldByLaunch,
}

impl YardMotion {
    pub(super) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Native => Self::WhileIdle, // ours
            Profile::Sta1Classic => Self::AfterFirstBuild, // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::HeldByLaunch, // S
        }
    }
}

/// Whether the repeating tracks of a unit rest on their first key while its `animation` key is off and no event of
/// its own plays them. Every object of the original games is made with its animation switched off unless the key
/// says otherwise (**S**, Armada I and II); only the rocks of an asteroid field never ask the key and always loop
/// (**S**, Armada II; taken for Armada I as well, not read there). STA64's own
/// content keeps looping (**ours**).
pub(super) fn idle_tracks_rest(profile: Profile, class: &str) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => !class.eq_ignore_ascii_case("asteroidfield"), // S
    }
}

/// Whether a station of this class loops its repeating tracks while a freighter is docked and rests them when it
/// leaves, though its ODF names no dock: the starbase and the trading station take freighters through the same
/// routine as the mining stations (**S**, Armada II). STA64's own content is not asked (**ours**).
pub(super) fn docks_freighters(profile: Profile, class: &str) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            class.eq_ignore_ascii_case("starbase") || class.eq_ignore_ascii_case("trading_station") // S
        }
    }
}
