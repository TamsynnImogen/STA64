//! What each game does when a special weapon is ordered, reloads, flies, holds a beam or runs on. The code asks these
//! rules and never the game. The rules for a cloak and for the automatic choice have files of their own; the ones a
//! special asks before it goes on are in [`super::rules`].
//!
//! A value without its evidence in words carries a grade: **S** read from the game's executable or hook, static;
//! **?** kept from before these rules, not established; **ours** STA64's own choice, not chosen from an original.

use sta_content::Profile;
use sta_core::Tick;

/// How a laid mine flies at the unit it has picked. One enum, because each engine's routine does its parts together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MineFlight {
    /// Like any special's shot: over the plane, straight at the unit's centre.
    Plain,
    /// As [`Self::Plain`], but at the hit location the mine rolls (`mines::aim_offset`).
    PlainToALocation,
    /// By an engine's routine, once armed, in space:
    /// - it flies at its top speed and turns to the unit's centre by at most `omegaTurn`;
    /// - the health pool stands for the shield it meets.
    Turning,
    /// By an engine's routine, once armed, in space:
    /// - it speeds up by `shotAccel` and heads at once for the hit location it rolls;
    /// - it meets the unit's shield;
    /// - it also hits when the unit is just one step away.
    SpeedingUp,
}

impl MineFlight {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Sta1Classic => Self::Turning,    // S
            Profile::Sta2Classic => Self::SpeedingUp, // S
            // S for the hit location; the plain flight ?
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::PlainToALocation,
            Profile::Native => Self::Plain, // ours
        }
    }

    /// The mine flies by an engine's routine (`mines::MineMotion`).
    pub(crate) fn is_an_engines(self) -> bool {
        match self {
            Self::Turning | Self::SpeedingUp => true,
            Self::Plain | Self::PlainToALocation => false,
        }
    }
}

/// A reflector whose reflection ratio is zero is only a switch: it has no shield effect and no sound, and a yard repeats
/// its build while such a missile reflector is on ([`super::Specials::repeat_build_active`]).
pub(crate) fn a_zero_reflector_is_a_switch(profile: Profile) -> bool {
    match profile {
        // S, both in the executable; the look matches a yard with it on in play.
        Profile::Fo4 => true,
        // S: the hooks only wrap the stock end of a build, and the stock reflector has no such test.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// Seconds a boarding party of Roots' holding beam is on its way: the beam's hit hands this fixed value to the party in
/// the parameter the transporter fills with its action delay. The others hand it zero.
pub(crate) const ROOTS_HOLDING_BEAM_PARTY_FLIGHT_SECONDS: f64 = 1.0;

/// How long a holding beam's boarding party is on its way; at zero it boards on the spot.
pub(crate) fn holding_beam_party_flight(profile: Profile) -> Tick {
    match profile {
        // S
        Profile::Fo4 => sta_core::seconds_to_ticks(ROOTS_HOLDING_BEAM_PARTY_FLIGHT_SECONDS),
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => 0, // S
        Profile::Sta1Classic => 0, // ?
        Profile::Native => 0, // ours
    }
}

/// A craft in a tractor beam loses its course, its speed and its turn as long as the beam holds it. Else it loses its
/// speed only while the beam pulls it, with a black hole's drift, and keeps its course.
pub(crate) fn a_tow_takes_the_crafts_motion(profile: Profile) -> bool {
    match profile {
        // ours: the tow is the craft's only motion.
        Profile::Native | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ?: it keeps the drift beside the craft's own velocity.
        Profile::Sta1Classic => false,
    }
}

/// What a transwarp drive does that is launched at an object (its launcher's `targetLocation` clear).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriveAtAnObject {
    /// The order is refused.
    Refused,
    /// The caster jumps to the object's place at the jump, re-read then; with the object gone it stops where it is.
    FollowsIt,
    /// The caster jumps to the world's origin, forced onto the map.
    JumpsToTheOrigin,
}

impl DriveAtAnObject {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            // S: with the object gone the hooks fall back to the weapon's target, else the caster's own place.
            Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self::FollowsIt,
            // S: it reads only its target point, which such a launch leaves at zero; a defect kept.
            Profile::Sta2Classic => Self::JumpsToTheOrigin,
            Profile::Sta1Classic => Self::Refused, // ?
            Profile::Native => Self::FollowsIt, // ours, after the hooks
        }
    }
}

/// A micro drain's shot has a flight of its own; else it chases its target as any special's shot does. One rule for
/// its parts, because the engine's routine does them together:
/// - without a tick of `lifeSpan` it expires at its first update, before it moves or hits;
/// - it turns to its target led by the target's velocity every tick, and flies on along its front once the target is
///   lost.
pub(crate) fn a_micro_drain_flies_its_own_way(profile: Profile) -> bool {
    match profile {
        // S; the Fleet Operations engines, their hooks and Roots leave the routines alone.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// Whether the sim follows artillery rounds in flight: only an ordnance defence that takes them needs it.
pub fn follows_artillery(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true, // S
        Profile::Fo3 | Profile::FleetOps4 => false, // S: their ordnance defence does not take them.
        // They do not have the ordnance defence.
        Profile::Sta1Classic | Profile::Sta2Classic => false,
        Profile::Native => false, // ours
    }
}

/// A shield remodulation that is cast without a target works on its own carrier.
pub(crate) fn a_targetless_remodulation_takes_its_carrier(profile: Profile) -> bool {
    match profile {
        // Read from the engine's change notes, data.
        Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // ?
        Profile::Native => false, // ours
    }
}

/// How a special that is switched on and off takes orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ToggleOrders {
    /// An order at a target meets a special that is on ([`crate::Sim::a2_toggle_refire`]); else it is refused.
    pub taken_while_on: bool,
    /// Some weapon classes drop a switch-off while their shot timer runs ([`crate::Sim::a2_switch_off_dropped`]).
    pub switch_off_waits_for_the_reload: bool,
}

impl ToggleOrders {
    pub(crate) fn of(profile: Profile) -> Self {
        match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => Self {
                taken_while_on: true, // S
                // S; the hooks and Roots leave the test as it is.
                switch_off_waits_for_the_reload: true,
            },
            Profile::Sta1Classic => Self {
                taken_while_on: false, // ?
                switch_off_waits_for_the_reload: false, // ?
            },
            // ours
            Profile::Native => Self { taken_while_on: false, switch_off_waits_for_the_reload: false },
        }
    }
}

/// A special reloads by the shot timer of every weapon: `shotDelay` with a jitter, the team's reload modifier and the
/// crew's factor. Else it takes plain `shotDelay`.
pub(crate) fn a_special_reloads_as_a_shot(profile: Profile) -> bool {
    match profile {
        // S for the toggled beams, inferred for the other classes that reset the shot timer.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// A special's `regularWeaponDelay` also delays the craft's point defence, not only its regular weapons.
pub(crate) fn a_special_delays_point_defence(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo4 => true,
        // S: their point defence never reads the reload that grows.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false,
        Profile::Sta1Classic => false, // ?: its own cycle does not start later
        Profile::Native => false, // ours
    }
}

/// A station may switch a speed boost on, as a ship does.
pub(crate) fn stations_may_boost(profile: Profile) -> bool {
    match profile {
        // S: the weapon has no station test.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// A speed boost with a negative `speedModifier` makes its object build faster by the factor's magnitude
/// ([`super::Specials::build_boost`]).
pub(crate) fn a_negative_boost_speeds_building(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Fo4 => true,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => false, // ?
        Profile::Sta1Classic => false, // ?
        Profile::Native => false, // ours
    }
}

/// Roots: the `hitChanceMod` value that makes a ranged affector switch itself off when nobody near it is under attack.
pub(crate) const AURA_AUTO_OFF_MODE: i32 = 3;

/// What a ranged affector (an aura) does beside its effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AffectorRules {
    /// The pulse timer runs at twice its rate through its last part (`stock::AURA_AUTO_OFF_WINDOW_SECONDS`).
    pub hurries_to_its_pulse: bool,
    /// The `hitChanceMod` value with which it switches itself off when nobody near it is under attack.
    pub auto_off_mode: Option<i32>,
    /// The `avoidanceClass` values of the allies the weapon enhancer passes over.
    pub enhancer_skips: &'static [i32],
    /// The same for the sensor scrambler.
    pub scrambler_skips: &'static [i32],
}

impl AffectorRules {
    pub(crate) fn of(profile: Profile) -> Self {
        /// The affector as the engines before Roots have it.
        const PLAIN: AffectorRules = AffectorRules {
            hurries_to_its_pulse: false, auto_off_mode: None, enhancer_skips: &[], scrambler_skips: &[],
        };
        match profile {
            // S
            Profile::Fo4 => Self {
                hurries_to_its_pulse: true,
                auto_off_mode: Some(AURA_AUTO_OFF_MODE),
                enhancer_skips: &[124, 125],
                scrambler_skips: &[123, 124],
            },
            // S: they read `avoidanceClass` for obstacle avoidance only.
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 => PLAIN,
            Profile::Sta1Classic => PLAIN, // ?
            Profile::Native => PLAIN, // ours
        }
    }
}

/// An utritium ball is drawn at the scale its weapon gives (`WeaponDef::a1_utritium_scale`).
pub(crate) fn an_utritium_ball_is_scaled(profile: Profile) -> bool {
    match profile {
        Profile::Sta1Classic => true, // ?
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // ?
        Profile::Native => false, // ours
    }
}

/// A mission script may open a transwarp gate's exit beyond the playable map.
pub(crate) fn a_script_may_place_a_gate_off_the_map(profile: Profile) -> bool {
    match profile {
        // Read from data: a stock mission does.
        Profile::Sta1Classic => true,
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => false, // ?
        Profile::Native => false, // ours
    }
}

/// A quantum singularity that finds no spot for its gate still costs its energy and its reload time.
pub(crate) fn a_singularity_without_a_spot_is_spent(profile: Profile) -> bool {
    match profile {
        // No such weapon.
        Profile::Sta1Classic => false, // S
        Profile::Sta2Classic => true, // S
        // Taken from stock Armada II.
        Profile::Fo3 | Profile::FleetOps4 => true, // ?
        // Its engine stops before it pays, and the weapon tries again.
        Profile::Fo4 => false, // S
        Profile::Native => true, // ours
    }
}

#[cfg(test)]
#[path = "weapon_rules_tests.rs"]
mod tests;
