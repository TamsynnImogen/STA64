//! What differs between the games when the player selects and presses a command's key.

use sta_content::Profile;

/// The selection rules of one game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectRules {
    /// The selection is empty after a cutscene starts; elsewhere it stays, inert.
    pub cutscene_clears: bool,
    /// A box keeps only units whose class has `preferredSelect` on, once it caught one.
    pub box_prefers: bool,
}

impl SelectRules {
    pub fn of(profile: Profile) -> Self {
        match profile {
            // Read from the executable, static. The key is not read.
            Profile::Sta1Classic => Self { cutscene_clears: false, box_prefers: false },
            // Read from the executable, static. The key is not read.
            Profile::Sta2Classic => Self { cutscene_clears: true, box_prefers: false },
            // As Armada II; the key is read by all three hooks, alike (static).
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self { cutscene_clears: true, box_prefers: true },
            // STA64's own choice: a scene takes nothing from the player.
            Profile::Native => Self { cutscene_clears: false, box_prefers: false },
        }
    }
}

/// Whether the HUD's command palette gives the stop command, and the install's input map the keys of the palette's
/// commands (read from the executable, static). Elsewhere STA64's own keys give the orders.
pub(super) fn palette_commands(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// Whether the pointer resting on a nebula shows its tooltip. Armada II and the engines built on it pick a nebula for
/// the tooltip alone; Armada I leaves it out of the pick altogether (read from the executables, static). Native takes
/// the later games' rule.
pub(super) fn nebula_tooltips(profile: Profile) -> bool {
    match profile {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 | Profile::Native => true,
        Profile::Sta1Classic => false,
    }
}
/// The running game's profile; STA64's own before content is there.
pub fn profile_of(content: Option<&sta_content::ContentDb>) -> Profile {
    content.map_or(Profile::Native, |db| db.profile())
}

/// Whether a drag box, and the key for all ships on screen, takes yards too and prefers warships.
pub fn box_takes_producers(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true,
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
    }
}

/// Whether the input map's order words press the buttons of the control panel's page (`ui::hud::stock::a1::keys`).
pub fn page_words(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic => true,
        Profile::Native | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
    }
}

