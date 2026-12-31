//! What each game does with a craft's systems and pools: how they come back, what a script's write does to them, and
//! what crew and life support take along. The code asks these rules and never the game; a lone difference that one
//! place asks for is a full `match` there. How a weapon hits is in [`super::rules`].
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **M** measured on the running game; **?** kept from before these rules, not established; **ours** STA64's own
//! choice, not chosen from an original.

use sta_content::Profile;

/// What comes back by itself. One enum for several parts, because an engine's update of a craft does them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Regeneration {
    /// Shields alone. Only a generator switched off stops them, and the wait after an emptied pool runs on meanwhile.
    ShieldsAlone,
    /// Hull and shields:
    /// - the hull heals at `healthRate`;
    /// - a generator destroyed, switched off or missing stops the shields, and those left keep absorbing;
    /// - the wait after an emptied pool stands still while the shields could not regenerate.
    HullAndShields,
}

impl Regeneration {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S; the hull measured in Armada II.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::HullAndShields,
            // ? for a unit with shields; its one health pool has its own rule (`a1_compat`).
            Profile::Sta1Classic => Self::ShieldsAlone,
            Profile::Native => Self::ShieldsAlone, // ours
        }
    }
}

/// What a script's damage to a system does beside its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptSystemDamage {
    /// Nothing: the system stays on at zero points, and what goes beyond them is dropped. Phased and invincible craft
    /// take it too.
    PointsAlone,
    /// The craft's own damage routine runs: a phased or invincible craft takes nothing, a system at zero points is
    /// destroyed, and the rest goes to the hull.
    AsAHit,
}

impl ScriptSystemDamage {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::AsAHit,
            Profile::Sta1Classic => Self::PointsAlone, // ?
            Profile::Native => Self::PointsAlone, // ours; that phased and invincible craft take it was not chosen
        }
    }
}

/// How a system is switched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SystemSwitch {
    /// One switch, on or off.
    Single,
    /// Two flags, online and permanently disabled ([`crate::craft_systems`]): a script's `Disable<System>` sets the
    /// second, every repair passes such a system over, an offline system without it comes back by itself, and one
    /// the class has no hit points for starts offline.
    OnlineAndPermanent,
}

impl SystemSwitch {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S, the same code in each
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::OnlineAndPermanent,
            Profile::Sta1Classic => Self::Single, // ?
            Profile::Native => Self::Single, // ours
        }
    }
}

/// Whether a dead system that no hit destroyed goes back on with its first mended point. Else it waits until it is
/// whole: with [`SystemSwitch::OnlineAndPermanent`] it comes back then, with [`SystemSwitch::Single`] it stays off. One
/// a hit destroyed goes back on when it is whole in every original game; Native does not tell the two apart
/// (`casualty.rs`).
pub(crate) fn the_first_mended_point_revives(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic => false, // M
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // S
        Profile::Native => true, // ours
    }
}

/// Whether a craft without life support loses its flat share of the crew even at a loss rate of zero.
pub(crate) fn life_support_drains_at_a_zero_rate(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta1Classic => true,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false,
        // ours, after Armada I
        Profile::Native => true,
    }
}

#[cfg(test)]
#[path = "system_rules_tests.rs"]
mod tests;
