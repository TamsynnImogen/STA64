//! What each game takes of the special weapons that the Fleet Operations hooks add. The code asks these rules and never
//! the game.
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **?** kept from before these rules, not established; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;

/// The hooks' weapon classes and their effects work: the impact effects of the universal ordnance, a cloak that starts
/// by itself, sleepers, repairs, cloak modes, granted weapons and rams.
pub(super) fn has_the_hooks_weapons(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // The hooks add them.
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        Profile::Native => false, // ours
    }
}

/// Units report the timed effects on them for the hooks' effect bar ([`super::Specials::effect_bar_rows`]).
pub(super) fn has_an_effect_bar(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // The hooks add it.
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        Profile::Native => false, // ours
    }
}

/// Roots: the `affectedSystems` value that stands for every effect.
pub(super) const ROOTS_EVERY_EFFECT: u16 = 99;

/// The `affectedSystems` value with which a universal ordnance applies every effect whose percent is not zero once,
/// with its time, instead of rolling that many times.
pub(super) fn every_effect_value(profile: Profile) -> Option<u16> {
    match profile {
        Profile::Fo4 => Some(ROOTS_EVERY_EFFECT), // S
        Profile::Fo3 | Profile::FleetOps4 => None, // S: they roll.
        // They do not have the ordnance.
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => None,
    }
}

/// A craft that a universal ordnance's boarding party takes by fighting is invulnerable for a time.
pub(super) fn a_taken_craft_is_invulnerable(profile: Profile) -> bool {
    match profile {
        // S: the hooks' own party does it, not the engine's transporter, commando or holding beam.
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // They do not have the ordnance.
        Profile::Native | Profile::Sta1Classic | Profile::Sta2Classic => false,
    }
}

/// A craft whose weapons go down has what it runs switched off once, the weapons with `overrideSubSystem` too, and is
/// remembered for it ([`super::weapon_hold`]).
pub(super) fn an_outage_switches_off_once(profile: Profile) -> bool {
    match profile {
        // S, all three alike
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // The hooks add the key.
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        Profile::Native => false, // ours
    }
}

#[cfg(test)]
#[path = "hook_rules_tests.rs"]
mod tests;
