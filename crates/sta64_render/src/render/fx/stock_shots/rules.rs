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
