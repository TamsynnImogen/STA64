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
