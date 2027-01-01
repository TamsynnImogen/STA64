//! What each game does by itself at an alert level. The alert code asks these rules and never the game.
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **M** measured on the running game; **?** kept from before these rules, not established; **ours** STA64's own
//! choice, not chosen from an original.

use sta_content::Profile;

/// What an idle craft of a seat no human drives does at red, before any help for others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComputerAtRed {
    Nothing,
    /// Attacks the nearest enemy it may fire at, a little inside its attack range, else its last attacker
    /// ([`super::a1`]).
    Engages,
    /// Attacks the best target within its scan radius, else its last attacker ([`super::a2`]). Not while it is
    /// cloaked, nor as a scout whose seat has scouts out.
    Pursues,
    /// The same, cloaked craft and those scouts too.
    PursuesCloakedToo,
}

impl ComputerAtRed {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Native => Self::Nothing, // ours
            Profile::Sta1Classic => Self::Engages, // S, M
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => Self::Pursues, // S
            Profile::Fo4 => Self::PursuesCloakedToo, // S: its engine dropped both tests
        }
    }
}

/// Whether an order to yellow or green ends the attack of the unit.
pub(crate) fn a_lower_alert_ends_the_attack(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => true, // S, M
        // Their alert order forgets the ordered target instead ([`an_alert_order_forgets_the_ordered_target`]).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // S
    }
}

/// Whether an alert order of any level, red too, makes the unit forget the target it was ordered to attack: its
/// attack goes on without one. Every command of the Armada II engines resets the ordered target as it is taken;
/// the orders to yellow and green also let go of what the unit is engaging, so it picks again. The Fleet
/// Operations hooks and Roots leave the routine as it is.
pub(crate) fn an_alert_order_forgets_the_ordered_target(profile: Profile) -> bool {
    match profile {
        Profile::Native | Profile::Sta1Classic => false, // ours; S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S
    }
}

/// Whether an idle craft on green flees to a yard when it or a friend near it is hit ([`super::a1`]).
pub(crate) fn idle_green_craft_flee(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => true, // S, M
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // ?
    }
}

/// Whether a player's order to guard sets the guards to red.
pub(crate) fn a_guard_order_sets_red(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => true, // ?
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // ?
    }
}

/// Whether a unit at yellow, and a cloaked one at red, fires by itself only at an enemy that fires at it. Else yellow
/// fires at any enemy for a while after a hit, and the cloak changes nothing.
pub(crate) fn a_wary_unit_returns_fire_only(profile: Profile) -> bool {
    match profile {
        Profile::Native => false, // ours
        Profile::Sta1Classic => true, // S, M
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // S
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
