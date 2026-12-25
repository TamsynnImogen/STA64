//! How a yard whose ODF sets `buildAnimation` moves with its building in each game.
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
