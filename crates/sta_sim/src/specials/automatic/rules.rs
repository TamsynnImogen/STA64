//! What differs between the games when a computer player, or a craft on its own, chooses a special weapon.
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **?** kept from before these rules, not established; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;
use sta_core::Fixed;

/// Which engine's choice runs: what it assesses, whom it picks and how it scores. One enum, because each engine's
/// routines do all of it together; what one of the Armada II family does otherwise has a rule of its own below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    /// None: nothing is chosen, and a mission's settings for it are refused.
    None,
    /// Armada I's:
    /// - no craft under a full cloak chooses, nor one that something else holds;
    /// - a craft of a computer player chooses, unless it is special forces or on another task; an attack without a
    ///   target lets every craft choose;
    /// - it assesses a fixed distance, needs an enemy there, and leaves derelicts out; only a point defence that is on
    ///   stops it (the original asks every special: a gap of STA64's);
    /// - a team waits between casts, whoever plays it;
    /// - picks and scores take the health pool for the shields and `intrinsicValue` for the threat; the effect says
    ///   whether an ally is picked; of equal scores the lowest id wins (?);
    /// - an effect without a score of Armada I's is never chosen, nor a weapon that needs a point;
    /// - the cast asks the weapon's reach again.
    Armada1,
    /// The Armada II family's:
    /// - a craft under a cloak chooses among its `cloakEnable` specials;
    /// - autonomy, energy and the way still to go say whether a craft chooses; a station with no attack under way
    ///   only by [`every_idle_station_chooses`];
    /// - it assesses the larger of scan and weapon range, with nobody there too, and counts derelicts; any special
    ///   that is on stops it ([`HOOK_NOT_IN_USE_CLASSES`]);
    /// - a human's craft do not wait;
    /// - picks and scores take the shields and the engine's threat score; the weapon's target keys say whether an
    ///   ally is picked; of equal scores the first candidate wins; `AItargetLocation` asks for a place, and the shot
    ///   follows the unit it was chosen for;
    /// - a craft in danger or attacking scores higher;
    /// - the cast fires with no distance test; the score asks for the reach ([`enemy_special_asks_centre_reach`]).
    Armada2,
}

impl Choice {
    pub(super) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Native => Self::None, // ours
            Profile::Sta1Classic => Self::Armada1, // S, but where a part says otherwise
            // S; the hooks and Roots leave the choice as stock Armada II has it.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::Armada2,
        }
    }
}

/// The weapon classes of which one that is on does not count as a special in use, as the craft's cloak does not.
pub(super) const HOOK_NOT_IN_USE_CLASSES: [&str; 4] = ["replaceweapon", "utilityweapon", "resourceweapon", "cloakingdevicecontrol"];

pub(super) fn not_in_use_classes(profile: Profile) -> &'static [&'static str] {
    match profile {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => &HOOK_NOT_IN_USE_CLASSES, // S
        // They do not have the classes.
        Profile::Sta1Classic | Profile::Sta2Classic => &[],
        Profile::Native => &[], // not asked
    }
}

/// Every station of a computer player chooses while it is idle; else only one of the class
/// [`STOCK_IDLE_CASTING_STATION`].
pub(super) fn every_idle_station_chooses(profile: Profile) -> bool {
    match profile {
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true, // S: the hooks remove the class test
        Profile::Sta2Classic => false, // S
        // Not asked: their choice has no such test.
        Profile::Native | Profile::Sta1Classic => false,
    }
}

/// The station class whose idle update runs the choice in stock Armada II.
pub(super) const STOCK_IDLE_CASTING_STATION: &str = "sensor";

/// The growing-field cannon's score per point of the assessed enemies' summed `attackPower`.
pub(super) fn growing_field_power_weight(profile: Profile) -> Fixed {
    match profile {
        Profile::Fo4 => Fixed::from_f64(0.2), // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => Fixed::from_f64(0.1), // S
        // Not asked: they do not score it.
        Profile::Native | Profile::Sta1Classic => Fixed::from_f64(0.1),
    }
}

/// The pick of the ally with the lowest shield fraction passes over cloaked allies and those without shields.
pub(super) fn the_weakest_ally_is_uncloaked_and_shielded(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true, // S
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // ?
        Profile::Native => false, // not asked
    }
}

/// How the holding beam scores a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HoldingBeamScore {
    /// By the target's shields, crew and `intrinsicValue`.
    TargetsWorth,
    /// By the boarding party against the target's crew.
    PartyAgainstCrew {
        /// The score of a caster that no computer player controls; without one it does not cast.
        for_a_human: Option<Fixed>,
    },
}

impl HoldingBeamScore {
    pub(super) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Sta2Classic | Profile::Fo3 => Self::TargetsWorth, // S
            Profile::FleetOps4 => Self::PartyAgainstCrew { for_a_human: Some(Fixed::from_f64(0.75)) }, // S
            // S: it stores the low byte of a team test's register instead of the constant: zero for the first four
            // seats, a tiny positive value after them. STA64 takes zero (no cast) for every seat.
            Profile::Fo4 => Self::PartyAgainstCrew { for_a_human: None },
            // Not asked: they do not score it.
            Profile::Native | Profile::Sta1Classic => Self::TargetsWorth,
        }
    }
}

/// A shield remodulation that needs no target scores its caster, as the targeted one scores its target.
pub(super) fn a_targetless_remodulation_scores_its_caster(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true, // S
        // ?: they would score a missing unit; STA64 never casts it there.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // not asked
    }
}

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

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
