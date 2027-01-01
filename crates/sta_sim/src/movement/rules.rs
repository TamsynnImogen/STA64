//! What each game does by itself when craft move. The movement code asks these rules and never the game.
//!
//! The grade stands at each value: **S** read from the game's executable or hook, static; **M** measured on the
//! running game; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// Whether a craft with an ordered attack pattern flies in on a target out of reach at combat speed and never at
/// warp. Where not, it closes in as without a pattern.
pub(crate) fn an_ordered_pattern_closes_in_at_combat_speed(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => false, // it has no attack patterns
        Profile::Sta2Classic => true, // M, S
        // Interim: the originals do as stock Armada II (S, not measured). With the data seen it makes no difference.
        Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Fo4 => false, // M
    }
}

/// Whether an idle craft that is not on hold fire turns to the target it holds in its own pick, in or out of weapon
/// reach, and stays where it is.
pub(crate) fn an_idle_craft_turns_to_its_pick(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => false, // not read
        Profile::Sta2Classic => true, // S
        Profile::Fo3 | Profile::FleetOps4 => true, // S: the engine's routine, which the hooks keep
        // Interim: Roots changes this routine; whether its craft still turns waits for the bench (#2946).
        Profile::Fo4 => false,
    }
}
