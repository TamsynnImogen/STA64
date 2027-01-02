//! The shield points a craft had when something disabled its shield generator (Armada I and the Armada II family).
//!
//! While the generator is disabled, the computer player's retreat test compares this record, in points and not as a
//! share of the maximum: [`Sim::step_ai_retreat`]. The test asks for the permanent-disable flag or a running disable
//! timer, never whether the generator is online: one lost to damage, or one the class never had, leaves the usual
//! measure (read from the executables, static; the same routine in every Fleet Operations engine and Roots).
//!
//! Only some causes record the points; without a record the test reads -1, always too low (read from the executables
//! and the hooks, static):
//! - A shield-disabling nebula, a cloak and a transporter's pulse: [`crate::nebula::shields`] remembers the points for
//!   the return, and the test reads them there.
//! - A timed weapon effect that takes the shields down: under the Fleet Operations hooks it records them again on every
//!   tick it runs, so the test reads the real points; in stock Armada II it records nothing. STA64 leaves the pool as it
//!   is during such an effect, so nothing is recorded ([`TimedShieldEffect`]).
//! - A script's switch records nothing.
//!
//! Armada I compares the points of its one pool in the same way (read from the executable, static). STA64 has the record
//! for a nebula and a cloak, which hold the pool at zero ([`crate::nebula::shields`]).
//!
//! A nebula, a stock cloak and a pulse run the disable timer for a second after their last tick, a Fleet Operations
//! cloak for a single step (read from the hooks, static; measured in Roots). A record stays until the shields return, so a later cause
//! meanwhile keeps the first points. Shields that are back before the timer is over read -1 for the rest of it.

use sta_core::{EntityId, Fixed};

use super::rules::{DownedShieldRules, TimedShieldEffect};
use crate::Sim;
use crate::combat::damage::system;
use crate::command::Subsystem;
use crate::world::Entity;

/// The craft's shield points over all its facings.
fn points(u: &Entity) -> Fixed {
    if u.shields.directional { u.shields.now.iter().fold(Fixed::ZERO, |sum, now| sum + *now) } else { u.shields.now[0] }
}

impl Sim {
    /// `transferStats` under the Fleet Operations hooks: a replacement takes the source's record, in proportion to the
    /// two maximums, and what its disable timer has left, but not the countdown to the return: its shields come back on
    /// its first step (read from the hooks, static).
    pub(crate) fn copy_downed_shields(&mut self, source: &Entity, new: EntityId) {
        let Some(max) = self.units.get(new).map(|u| u.shields.max) else { return };
        let points = self.nebula_shields.recorded(source.id).filter(|_| source.shields.max > Fixed::ZERO)
            .map(|points| points.map(|p| p / source.shields.max * max));
        let timer = self.nebula_shields.off_until(source.id).filter(|&end| end > self.clock);
        if points.is_some() || timer.is_some() {
            self.nebula_shields.hand_over(new, points, timer, self.clock);
        }
    }

    /// What the retreat test reads in place of the shield or hull share while the shield generator of
    /// `id` is disabled: the recorded points, or -1 without a record. `None` while it is not.
    pub(crate) fn downed_shield_measure(&self, id: EntityId) -> Option<Fixed> {
        // Every timed shield disable STA64 has today takes the shields down. The stock effect that only switches the
        // generator off (`shieldgendisruptor`) records nothing in any game (S): it must not count here once it exists.
        let rule = self.content.as_deref().map_or(TimedShieldEffect::NotAsked, |db| DownedShieldRules::of(db.profile()).timed_effect);
        let effect = rule != TimedShieldEffect::NotAsked && self.specials.shields_held(id, self.clock);
        let disabled = self.permanently_disabled(id, system(Subsystem::Shields))
            || effect
            || self.nebula_shields.pool_held(id)
            || self.nebula_shields.off_until(id).is_some_and(|end| self.clock <= end);
        let records = effect && rule == TimedShieldEffect::Records;
        disabled.then(|| {
            let sum = |points: [Fixed; 4]| points.into_iter().fold(Fixed::ZERO, |sum, p| sum + p);
            let live = || self.units.get(id).filter(|_| records).map(points);
            self.nebula_shields.recorded(id).map(sum).or_else(live).unwrap_or(-Fixed::ONE)
        })
    }
}
