//! What the computer player does differently in each game. The code asks these rules and never the game; a lone
//! difference that one place asks for is a full `match` there. Which special weapons a computer player's units use is
//! a rule of the simulation (`sta_sim`'s `specials`), not of this planner.
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **?** kept from before these rules, not established; **ours** STA64's own choice.

use sta_content::Profile;

/// Which planner a computer seat runs. One enum for several parts, because an engine brings them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Planner {
    /// STA64's own: waves that grow, and guards at the stations.
    Plain,
    /// Armada I's, on top of the waves: a strategy cycle timed by the plan, attack goals drawn from the enemy's units
    /// and the moon sites, support forces that explore and escort, and every enemy craft as a possible target.
    ArmadaOne,
    /// The Armada II family's: a strategic map, distress calls, and in a skirmish the posture that picks the plan
    /// files and orders the all-out attack.
    Strategic,
}

impl Planner {
    pub(super) fn of(profile: Profile) -> Self {
        match profile {
            // S for the cycle, the goals and who is escorted; ? for the exploring force, how escorts are picked, and
            // every enemy craft as a target.
            Profile::Sta1Classic => Self::ArmadaOne,
            // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::Strategic,
            Profile::Native => Self::Plain, // ours
        }
    }
}

/// Whether the Fleet Operations hooks' changes to the strategic planner apply:
/// - its map weighs a unit by hull and shields, not hull alone, and passes over cloaked craft and those the hooks
///   leave out of victory;
/// - a craft at warp answers no distress call;
/// - a craft on its way to repair is not sent to defend its fleet.
pub(super) fn has_the_hooks_planner_changes(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta2Classic => false,
        // They have no strategic planner.
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// Whether an order a mission script gives a ship stands against the computer player's own of the same update: the
/// engine runs its computer players before the script, and a craft takes the last order it got.
pub(super) fn a_scripts_order_stands(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// Whether the computer player has the simulation flag the craft it takes out of its planner as special forces.
pub(super) fn flags_its_special_forces(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// Whether the plan a computer player works by can switch the tech test off for the units of its build list
/// (`checkTechnologyAvailable = 0`). The seat then tells the simulation, which tests the build as well.
pub(super) fn plan_can_skip_the_tech_test(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // S: it has no such key
        Profile::Native => false, // ours
    }
}

/// Whether the freighters a computer player builds are rows of its plan's build list like any other class, in the list's
/// order. Elsewhere, and without a list, it keeps a number of them that STA64 chose and builds them first.
pub(super) fn lists_its_freighters(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // not read
        Profile::Native => false, // ours
    }
}

/// How a computer player founds bases to build its stations at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BaseRules {
    /// Bases it can hold: a number from here on founds none.
    pub slots: usize,
    /// A resource object with nothing left of the wanted resource can still get a base.
    pub at_empty_resources: bool,
}

impl BaseRules {
    /// `None`: every station goes round the seat's start.
    pub(super) fn of(profile: Profile) -> Option<Self> {
        match profile {
            // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => Some(Self { slots: 10, at_empty_resources: false }),
            // S
            Profile::Fo4 => Some(Self { slots: 11, at_empty_resources: true }),
            Profile::Sta1Classic => None, // not read
            Profile::Native => None, // ours
        }
    }
}

/// Whether an all-out attack blows up the seat's craft that cannot join it (derelict, or without engines or life
/// support). Elsewhere they are left alone.
pub(super) fn scuttles_the_unfit(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => true,
        Profile::Fo4 => false, // S: its engine dropped it
        // They have no all-out attack.
        Profile::Sta1Classic | Profile::Native => false,
    }
}

/// Whose times and choices the strategic planner's fleets and posture follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tuning {
    /// Stock Armada II's, which the hooks keep.
    Stock,
    /// Roots':
    /// - attack fleets do not wait before they move, siege fleets gather for less time and closer together, and look
    ///   for stations again much sooner;
    /// - explore fleets search and destroy instead of scouting;
    /// - a colony ship leaves its fleet when it takes a colonize order;
    /// - the all-out attack comes a little later and leaves build yards and fighters out, the endgame comes sooner,
    ///   and an easy seat has plan files of its own.
    Roots,
}

impl Tuning {
    pub(super) fn of(profile: Profile) -> Self {
        match profile {
            // S
            Profile::Fo4 => Self::Roots,
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => Self::Stock,
            // They have no strategic planner.
            Profile::Sta1Classic | Profile::Native => Self::Stock,
        }
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
