//! What each game does with a cloak and with what its craft may do under it. The code asks these rules and never the
//! game. What a special asks before it goes on is in [`super::rules::special_gate`].
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **?** kept from before these rules, not established; **ours** STA64's own choice, not chosen from an original.

use sta_content::{ContentDb, Profile, UnitDef};

/// What the weapons and the switched-on specials of a craft do under its cloak, whose hold keeps the weapons off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnderCloak {
    /// Point defence does not read the hold ([`super::Specials::point_defence_under_cloak`]).
    pub point_defence_ignores_the_hold: bool,
    /// Switching a point defence on asks the full-cloak gate of the specials ([`super::cloak_lets_special`]).
    pub point_defence_asks_the_gate: bool,
    /// A boost or an aura that is on runs on; else the hold ends it.
    pub boosts_and_auras_run_on: bool,
    /// The start of an engage switches off what is switched on ([`crate::Sim::toggle_off_for_cloak`]).
    pub engage_switches_off: bool,
    /// The hold follows the cloak and the weapons from tick to tick: weapons that come back on under a cloak (a
    /// repair, a script) are held anew, and a cloak that no longer disables them lets go.
    pub hold_is_renewed: bool,
    /// A weapons system that was destroyed keeps the weapons off until repair has made it whole, not only while it
    /// has no points left.
    pub destroyed_weapons_wait_for_whole: bool,
}

impl UnderCloak {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self {
                // The hooks' ordnance defence: M in Roots from a full cloak, for an ordinary cloaker and the class that
                // fires from its cloak; derived for the other two, whose hook has the same class (S). Stock Armada II,
                // and any toggled one: ?. INTERIM: not measured while the cloak engages or disengages.
                point_defence_ignores_the_hold: true,
                point_defence_asks_the_gate: true, // S
                boosts_and_auras_run_on: true, // ?
                // S; which devices do it is in the caller.
                engage_switches_off: true,
                hold_is_renewed: true, // ?
                destroyed_weapons_wait_for_whole: true, // S
            },
            Profile::Sta1Classic => Self {
                point_defence_ignores_the_hold: false, // ?
                point_defence_asks_the_gate: false, // ?
                boosts_and_auras_run_on: false, // ?
                engage_switches_off: false, // ?
                hold_is_renewed: false, // ?
                destroyed_weapons_wait_for_whole: false, // ?
            },
            // ours
            Profile::Native => Self {
                point_defence_ignores_the_hold: false,
                point_defence_asks_the_gate: false,
                boosts_and_auras_run_on: false,
                engage_switches_off: false,
                hold_is_renewed: false,
                destroyed_weapons_wait_for_whole: false,
            },
        }
    }
}

/// What ends a cloak that is still engaging. Else the engage runs to its end first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EndsAnEngage {
    /// A decloak order: it finishes the engage and starts a full disengage.
    pub a_decloak_order: bool,
    /// A nebula with `disableCloak`.
    pub a_nebula: bool,
}

impl EndsAnEngage {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S: the hooks replace the engine's decloak, for every device; the nebula calls the same one.
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self { a_decloak_order: true, a_nebula: true },
            // S: the plain decloak acts on a full cloak only, and the nebula calls it every pass.
            Profile::Sta2Classic => Self { a_decloak_order: false, a_nebula: false },
            Profile::Sta1Classic => Self {
                a_decloak_order: false, // S
                a_nebula: true, // INTERIM, ?: its nebula's call is not traced
            },
            // ours
            Profile::Native => Self { a_decloak_order: false, a_nebula: true },
        }
    }
}

/// A mine's target search skips a craft in every cloak state, not only under a full cloak.
pub(crate) fn mines_skip_a_changing_cloak(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// A craft whose cloaking device has a `stepSize` of zero engages its cloak as it comes into being
/// ([`crate::Sim::cloak_spawned_unit`]).
pub(crate) fn a_stepless_cloak_engages_at_once(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // ?
        Profile::Native => false, // ours
    }
}

/// The `avoidanceClass` whose units Roots lets fire from a full cloak.
pub(crate) const ROOTS_FIRE_FROM_CLOAK_CLASS: i32 = 151;

/// The `avoidanceClass` whose units fire their regular weapons from a full cloak and stay cloaked. Special weapons keep
/// their own cloak gate (`cloakEnable`).
pub(crate) fn fire_from_cloak_class(profile: Profile) -> Option<i32> {
    match profile {
        // S: the fully-cloaked test reads false for such a unit in regular and artillery fire, in the attack order and
        // where an area weapon asks `hitCloaked`.
        Profile::Fo4 => Some(ROOTS_FIRE_FROM_CLOAK_CLASS),
        // S: they read the key for obstacle avoidance only.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => None,
        // ours
        Profile::Native => None,
    }
}

pub(super) fn is_of_class(def: &UnitDef, class: Option<i32>) -> bool {
    class.is_some() && def.stats.avoidance_class == class
}

/// The view names the craft whose weapons only their cloak holds, for the specials that pass the hold
/// ([`super::passes_cloak_hold`]).
pub(crate) fn the_view_names_cloak_holds(db: &ContentDb) -> bool {
    match db.profile() {
        // S: the special gate tests the full cloak alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // S: a `cloakEnable` special passes. Recordings of the earlier rule replay with it.
        Profile::Sta1Classic => !db.rules().legacy_a1_cloaked_specials(),
        // ours
        Profile::Native => false,
    }
}

/// The end of a cloak, or of its hold, switches the weapons on even when their system is destroyed or the craft
/// derelict.
pub(crate) fn the_hold_lifts_over_dead_weapons(db: &ContentDb) -> bool {
    match db.profile() {
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // ?
        // ?: it does not either, but recordings of the earlier rule replay with it.
        Profile::Sta1Classic => db.rules().legacy_a1_cloaked_specials(),
        // ours
        Profile::Native => false,
    }
}

/// How a computer player's craft cloak on their own ([`super::computer_cloak`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ComputerCloak {
    /// No roll while an enemy's hit is younger than this, in ticks.
    pub quiet: u64,
    /// A cloaked craft on a move decloaks while it or an ally in scanner range is under attack.
    pub shows_itself_for_allies: bool,
}

pub(crate) fn computer_cloak(profile: Profile) -> Option<ComputerCloak> {
    let second = u64::from(sta_core::TICK_HZ);
    match profile {
        // S; the hooks leave the routine alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => Some(ComputerCloak { quiet: second, shows_itself_for_allies: false }),
        // S
        Profile::Fo4 => Some(ComputerCloak { quiet: 3 * second, shows_itself_for_allies: true }),
        // INTERIM, ?: it reads the same `RTS_CFG.h` entries, its routine is not compared.
        Profile::Sta1Classic => None,
        // ours: a computer's craft cloak only on an order.
        Profile::Native => None,
    }
}

/// An attack order without a target decloaks a fully cloaked craft as one on a target does.
pub(crate) fn a_free_attack_decloaks(profile: Profile) -> bool {
    match profile {
        // M: an attack at a point, and one whose target the press of the cloak's button cleared. S: its attack routine
        // does not ask for a commanded target.
        Profile::Fo4 => true,
        // S: the routine asks for one; no hook changes it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// The press of the cloak's button ends an attack the craft took up itself. An ordered one goes on without its target
/// everywhere in the Armada II family (`orders::special_press`).
pub(crate) fn a_cloak_press_ends_an_own_attack(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true, // M
        // It makes no difference to the cloak: an attack without a target leaves it on (M for stock, both attacks).
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Sta1Classic => false, // the press is no command there
        Profile::Native => false, // ours
    }
}

/// A cloak of the engine's own devices (not the Fleet Operations one) holds the weapons only while it is full: while it
/// engages and disengages they fire for an attack order ([`super::Specials::fights_on_orders_only`]).
pub(crate) fn only_a_full_cloak_holds_the_weapons(profile: Profile) -> bool {
    match profile {
        // M for the ordinary device: an ordered attack goes on firing through the engage, and its first shot falls as
        // the disengage starts. S for the other devices: the fire gates read one cloak state that all of them share.
        Profile::Fo4 => true,
        // M for stock's disengage (the first shot falls as it ends), S.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// An ordered attack pattern skips the part of the attack that closes in under the cloak: the craft decloaks at any
/// distance.
pub(crate) fn an_ordered_pattern_decloaks_from_afar(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => true,
        // ?: its craft close in as without a pattern (measured).
        Profile::Fo4 => false,
        Profile::Sta1Classic => false, // it has no attack patterns
        Profile::Native => false, // ours
    }
}

/// The Fleet Operations cloak of a computer's craft has no recloak wait when it takes both the weapons and the shields.
pub(crate) fn a_computers_full_cloak_skips_the_recloak_wait(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // They do not have the device.
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        Profile::Native => false, // ours
    }
}

#[cfg(test)]
#[path = "cloak_rules_tests.rs"]
mod tests;
