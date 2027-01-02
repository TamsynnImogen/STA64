//! Whose action camera each game has.
//!
//! **S** means read from the game's executable, static; **ours** STA64's own choice, not chosen from an original; **?**
//! not established.

use sta_content::Profile;

/// What a game sets on the shot director of Armada II's engine ([`super::a2`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DirectorRules {
    /// How long the wide shot lasts that opens every switch to another scene, seconds.
    pub master_secs: f32,
    /// The far plane of the window's own camera. The game sets it every frame, whatever its `ART_CFG.h` says.
    pub far_plane: f32,
}

/// The shot director that picks the window's subject and moves its camera, or none: then both follow the Armada I
/// window's rules, its choice of subject seen in a fixed oblique frame.
pub(super) fn shot_director(profile: Profile) -> Option<DirectorRules> {
    let armada_two = DirectorRules {
        master_secs: 1.0,  // S
        far_plane: 1000.0, // S
    };
    match profile {
        Profile::Native => None, // ours
        // ?: the subject as a player of the originals tells it, the camera not measured.
        Profile::Sta1Classic => None,
        Profile::Sta2Classic => Some(armada_two),
        // S: the same code with another length for the wide shot.
        Profile::Fo3 => Some(DirectorRules { master_secs: 10.0, ..armada_two }),
        // S: the same code, and no hook changes it.
        Profile::FleetOps4 | Profile::Fo4 => Some(armada_two),
    }
}
