//! Which games draw their special weapons' ordnance in a way of its own.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original; **?**
//! not established.

use sta_content::Profile;

/// Whether the special weapons' ordnance classes have looks of their own ([`super::special_look`],
/// [`super::model_spec`]). Else they keep the drawing STA64 gives any weapon.
pub(super) fn special_classes_have_looks(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        // Interim: these drawings have not been read there.
        Profile::Sta1Classic => false, // ?
        // The Fleet Operations engines keep Armada II's drawing code; their hooks change only where a transwarp drive's
        // model faces.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

/// Whether a commando team in flight is its own model ([`super::COMMANDO_CLASS`]), not STA64's bolt.
pub(super) fn a_commando_team_flies_as_its_model(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

/// Whether `ignoreShield` keeps the energy-shield converter from raising its shield effect, and damage on shield
/// inversion's ordnance makes the effect at its target the plain shield hit ([`super::ShieldBeam`]). Else the converter
/// does not read the key and the damage plays no part.
pub(super) fn roots_shield_beams(profile: Profile) -> bool {
    match profile {
        // These two games have no such effects ([`special_classes_have_looks`]).
        Profile::Native | Profile::Sta1Classic => false,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // S
        Profile::Fo4 => true, // S
    }
}

/// Whether a flying shot (a pulse, a bolt, a torpedo) ends where its course to its aim node meets its target's raised
/// shield, unless its ordnance sets `ignoreShield` ([`super::projectile_end`]). Else it is drawn on to the node.
pub(super) fn shots_stop_at_the_shield(profile: Profile) -> bool {
    match profile {
        // Unchanged: no rule of STA64's own was chosen for its own content yet.
        Profile::Native => false, // ours
        // Not read there.
        Profile::Sta1Classic => false, // ?
        // The flying ordnance classes test the shield ellipsoid on their way; the hooks patch none of it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

/// Whether a shot that missed its hit roll is drawn past its target ([`super::miss_aim`]): a flying shot straight on
/// until its life ends, a beam to the weapon's range for the header's miss time. Else it is drawn to its target, with
/// no hit.
pub(super) fn missed_shots_fly_past(profile: Profile) -> bool {
    match profile {
        // STA64's own content: a shot that does nothing is not drawn into its target.
        Profile::Native => true, // ours
        // Not read there: today's drawing stays.
        Profile::Sta1Classic => false, // ?
        // A missed roll makes the ordnance without a target, aimed beside it; the hooks patch none of it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

/// Whether a miss of any weapon class is drawn flying past. Else only a class whose miss leaves the ship is
/// (`sta_sim::combat::hit_roll::miss_leaves_the_ship`), and the miss of any other class draws no shot at all.
pub(super) fn a_miss_of_any_class_is_drawn(profile: Profile) -> bool {
    match profile {
        // STA64's own content names no such classes.
        Profile::Native => true, // ours
        // Not read there, and not asked: its misses keep today's drawing ([`missed_shots_fly_past`]).
        Profile::Sta1Classic => true, // ?
        // Only the cannon and launcher classes have a miss of their own; the others fire nothing.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // S
    }
}

/// What decides whether the player may see a shot in flight, where a fog of war hides anything at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShotSight {
    /// Asked every frame: its living shooter, else its living target, is in sight; failing both, only a shot within the
    /// object culling distance whose own place is in sight. A target in a nebula that hides its contents does not count
    /// for a shooter outside one.
    Parties,
    /// The shooter was in sight when it fired, or the shot's own place is now.
    ShooterAtFire,
}

pub(super) fn shot_sight(profile: Profile) -> ShotSight {
    match profile {
        Profile::Native => ShotSight::ShooterAtFire, // ours
        Profile::Sta1Classic => ShotSight::ShooterAtFire, // ?
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => ShotSight::Parties, // S
    }
}
