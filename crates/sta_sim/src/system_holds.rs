//! Which systems of a craft something else than a switch or damage has off: a timed effect of a special weapon, or a
//! nebula, a cloak or a transporter's pulse that took the shields down ([`crate::nebula::shields`]). Everything that
//! asks whether a system is off for a time asks here.
//!
//! The Armada II family has one disable timer per system, whatever set it (read from the executables, static; the
//! shield causes under the Fleet Operations hooks from the hooks, static):
//! - **The timer runs** ([`SystemHolds::timed`]): no repair mends the system, a script's question whether it is
//!   disabled says yes, and its icon under the unit is yellow.
//! - **The system is off** ([`SystemHolds::offline`]): also after the timer, until its hit points are full. The
//!   panel, the icon, the model's glow and a hit's location roll go by that.
//!
//! A nebula, a stock cloak and a pulse set the shield generator's timer to a second. A Fleet Operations cloak sets it
//! to one step on every step: the craft's own repair, which comes after the timers and before the effects, finds it
//! over, and everything outside the craft's update finds it running.
//!
//! Armada I: only the timed effects count here. Its nebula and cloak go through a timer too (read from the executable,
//! static), but its measured passive repair does not heed one; see `docs/todo/fix-shield-generator-counts-as-off.md`.

use sta_core::{EntityId, Tick};

use crate::Sim;
use crate::command::Subsystem;
use crate::nebula::NebulaShields;
use crate::specials::Specials;

/// The systems in the order of `UnitDef::system_hit_points`.
pub(crate) const SYSTEMS: [Subsystem; 5] = [Subsystem::Engines, Subsystem::Weapons, Subsystem::Shields, Subsystem::LifeSupport, Subsystem::Sensors];

#[derive(Clone, Copy)]
pub(crate) struct SystemHolds<'a> {
    pub specials: &'a Specials,
    pub shields: &'a NebulaShields,
    /// The clock, for the timed effects.
    pub now: Tick,
}

impl SystemHolds<'_> {
    /// Whether a special weapon's timed effect has `sub` of `id` off.
    fn by_effect(&self, id: EntityId, sub: Subsystem) -> bool {
        match sub {
            Subsystem::Engines => self.specials.engines_held(id, self.now),
            Subsystem::Shields => self.specials.shields_held(id, self.now),
            _ => self.specials.a2_held(id, sub, self.now),
        }
    }

    /// Whether `sub` of `id` is off for one of these causes.
    pub(crate) fn offline(&self, id: EntityId, sub: Subsystem) -> bool {
        self.by_effect(id, sub) || sub == Subsystem::Shields && self.shields.generator_off(id)
    }

    /// Whether the disable timer of `sub` of `id` still runs once step `step` has counted it down.
    pub(crate) fn timed(&self, id: EntityId, sub: Subsystem, step: Tick) -> bool {
        self.by_effect(id, sub) || sub == Subsystem::Shields && self.shields.timer_after(id, step)
    }
}

impl Sim {
    pub(crate) fn system_holds(&self) -> SystemHolds<'_> {
        SystemHolds { specials: &self.specials, shields: &self.nebula_shields, now: self.clock }
    }
}
