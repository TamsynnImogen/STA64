//! How a yard whose ODF sets `buildAnimation` moves with its building in each game, and whether a unit's tracks rest
//! while nothing plays them.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// When a yard's model stands open, and how it moves between its two ends.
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

/// Classes of map scenery whose repeating tracks keep looping in every game (**interim**): the rule below is read
/// for every object alike, but what these draw was not followed in the executables of the Fleet Operations games
/// (their nebulae and effect balls carry slow tracks) nor compared on screen, and a planet or a wreck that stops
/// would be seen at once. To be settled by a measurement.
const LOOPING_SCENERY: [&str; 5] = ["planet", "planet_obj", "nebula_obj", "u_ball_obj", "background_obj"];

/// Whether the repeating tracks of a unit rest on their first key while its `animation` key is off and no event of
/// its own plays them. Every object of the original games is made with its animation switched off unless the key
/// says otherwise (**S**, Armada I and II); only the rocks of an asteroid field never ask the key and always loop
/// (**S**, Armada II; taken for Armada I as well, not read there). Map scenery keeps looping for now
/// ([`LOOPING_SCENERY`]). STA64's own content keeps looping (**ours**).
pub(super) fn idle_tracks_rest(profile: Profile, class: &str) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => {
            !class.eq_ignore_ascii_case("asteroidfield") && !LOOPING_SCENERY.iter().any(|scenery| class.eq_ignore_ascii_case(scenery)) // S; scenery interim
        }
    }
}
