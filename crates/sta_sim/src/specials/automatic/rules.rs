//! What differs between the games when a computer player, or a craft on its own, chooses a special weapon.

use sta_content::Profile;

/// A special that only does damage has a score, so the choice can fall on it.
pub(super) fn scores_damage_specials(profile: Profile) -> bool {
    match profile {
        // The computer's choice does not run here.
        Profile::Native => false,
        // Not read.
        Profile::Sta1Classic => false,
        // The score every ordnance class without one of its own has: read from the executables, static; no hook
        // changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// A special at an enemy scores only with the enemy within its `range`, centre to centre, though the shot itself reaches
/// from surface to surface. A launcher with a score of its own does not ask.
pub(super) fn enemy_special_asks_centre_reach(profile: Profile) -> bool {
    match profile {
        // The computer's choice does not run here.
        Profile::Native => false,
        // Not compared.
        Profile::Sta1Classic => false,
        // Read from the executables, static; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
    }
}

/// How the choice scores switching a point defence laser on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PointDefenceScore {
    /// The choice does not run here: `sta_ai` switches it on by a rule of its own.
    NotChosen,
    /// Three quarters after a recent enemy hit; else half the assessed enemies' summed `attackPower`.
    HitOrEnemyPower,
    /// A half to one, drawn, after a recent enemy hit; else none.
    DrawnAfterHit,
}

/// Armada II family: how near the end of its course a moving or guarding craft at high special weapon autonomy must be
/// before it chooses a special, units (read from the executable, static).
pub(super) const CHOICE_NEAR_GOAL: i32 = 750;

/// The allies a craft must have near before the choice switches its point defence on, besides itself.
pub(super) const POINT_DEFENCE_ALLIES: usize = 3;

pub(super) fn point_defence_score(profile: Profile) -> PointDefenceScore {
    match profile {
        Profile::Native => PointDefenceScore::NotChosen,
        // Read from the executable, static.
        Profile::Sta1Classic => PointDefenceScore::HitOrEnemyPower,
        // Read from the executables, static; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => PointDefenceScore::DrawnAfterHit,
    }
}

/// An ordnance defence without a `specialEnergyCost` has the full score whoever is near and without a hit, so the choice
/// switches it on as soon as its craft may choose.
pub(super) fn free_ordnance_defence_always_on(profile: Profile) -> bool {
    match profile {
        // They do not have the class.
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => false,
        // Read from the hooks, static.
        Profile::Fo3 | Profile::FleetOps4 => false,
        // Read from the hooks, static; at high special weapon autonomy measured, with no enemy near.
        Profile::Fo4 => true,
    }
}
