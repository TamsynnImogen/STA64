//! Armada II family: the shield points a craft had when something disabled its shield generator.
//!
//! While the generator is disabled, the computer player's retreat test compares this record, in points and not as a
//! share of the maximum: [`Sim::step_ai_retreat`]. The test asks for the permanent-disable flag or a running disable
//! timer, never whether the generator is online: one lost to damage, or one the class never had, leaves the usual
//! measure (read from the executables, static; the same routine in every Fleet Operations engine and Roots).
//!
//! Only some causes record the points; without a record the test reads -1, always too low (read from the executables
//! and the hooks, static):
//! - A shield-disabling nebula, a stock cloak and a transporter's pulse: [`crate::nebula::shields`] remembers the
//!   points for the return, and the test reads them there.
//! - A Fleet Operations cloak that takes the shields down: recorded here.
//! - A timed weapon effect that takes the shields down: under the Fleet Operations hooks it records them again on every
//!   tick it runs, so the test reads the real points; in stock Armada II it records nothing. STA64 leaves the pool as it
//!   is during such an effect, so nothing is kept here ([`DownedShieldRules::timed_effects_record`]).
//! - A script's switch records nothing.
//!
//! A nebula, a stock cloak and a pulse run the disable timer for a second after their last tick, a Fleet Operations
//! cloak for a single step (read from the hooks, static; measured in Roots). A record stays until the shields return, so a later cause
//! meanwhile keeps the first points. Shields that are back before the timer is over read -1 for the rest of it.
//!
//! Saved in a record appended in the development format, and in the digest once any exists.

use sta_core::{EntityId, Fixed, Tick};

use super::rules::DownedShieldRules;
use crate::Sim;
use crate::combat::damage::system;
use crate::command::Subsystem;
use crate::world::{Entities, Entity, Fnv, Table};

/// The hooks' cloak runs the disable timer for one step beyond its last.
const CLOAK_OFF_TIME: Tick = 1;

/// What a Fleet Operations cloak left of one craft's shields.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Record {
    points: [Fixed; 4],
    /// The last tick the disable timer runs.
    off_until: Tick,
}

/// The snapshot row: craft, points by facing, last tick of the disable timer.
pub(crate) type DownedShieldRow = (EntityId, [Fixed; 4], Tick);

/// The records, ascending by craft.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DownedShields(Table<Record>);

impl DownedShields {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(id);
    }

    /// The points on record.
    pub(crate) fn recorded(&self, id: EntityId) -> Option<[Fixed; 4]> {
        self.0.get(id).map(|r| r.points)
    }

    /// The snapshot record.
    pub(crate) fn rows(&self) -> Vec<DownedShieldRow> {
        let DownedShields(rows) = self;
        rows.iter().map(|(id, &Record { points, off_until })| (id, points, off_until)).collect()
    }

    /// `None` unless ascending, without negative points, with no timer longer than [`CLOAK_OFF_TIME`] and of units that
    /// exist.
    pub(crate) fn from_rows(rows: Vec<DownedShieldRow>, units: &Entities, now: Tick) -> Option<Self> {
        let good = rows.iter().all(|&(id, points, off_until)| points.iter().all(|&p| p >= Fixed::ZERO) && off_until <= now.saturating_add(CLOAK_OFF_TIME) && units.contains(id));
        good.then_some(())?;
        Table::from_rows(rows.into_iter().map(|(id, points, off_until)| (id, Record { points, off_until })).collect()).map(Self)
    }

    /// Hash the records, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.0.is_empty() {
            h.str("downed-shields");
            h.u64(self.0.len() as u64);
            for (id, &Record { points, off_until }) in self.0.iter() {
                h.u64(u64::from(id.0));
                points.into_iter().for_each(|p| h.fixed(p));
                h.u64(off_until);
            }
        }
    }
}

/// The craft's shield points over all its facings.
fn points(u: &Entity) -> Fixed {
    if u.shields.directional { u.shields.now.iter().fold(Fixed::ZERO, |sum, now| sum + *now) } else { u.shields.now[0] }
}

impl Sim {
    /// The shield points on record for `id`: a Fleet Operations cloak's, or those that wait for their return.
    fn recorded_shields(&self, id: EntityId) -> Option<[Fixed; 4]> {
        self.downed_shields.recorded(id).or_else(|| self.nebula_shields.recorded(id))
    }

    /// The last tick the disable timer of a recording cause runs on `id`.
    fn shield_timer(&self, id: EntityId) -> Option<Tick> {
        self.downed_shields.0.get(id).map(|r| r.off_until).max(self.nebula_shields.off_until(id))
    }

    /// A Fleet Operations cloak is about to take the shields of `id` down on this tick.
    pub(crate) fn record_downed_shields(&mut self, id: EntityId) {
        let Some(points) = self.recorded_shields(id).or_else(|| self.units.get(id).map(|u| u.shields.now)) else { return };
        self.downed_shields.0.insert(id, Record { points, off_until: self.clock + CLOAK_OFF_TIME });
    }

    /// Drop the records whose timer is over and whose shields the cloak no longer holds.
    pub(crate) fn step_downed_shields(&mut self) {
        for (id, _, off_until) in self.downed_shields.rows() {
            if self.clock > off_until && !self.specials.cloak_shield_held(id, self.clock) {
                self.downed_shields.remove(id);
            }
        }
    }

    /// `transferStats` under the Fleet Operations hooks: a replacement takes the source's record, in proportion to the
    /// two maximums, and what its disable timer has left, but not the countdown to the return: its shields come back on
    /// its first step (read from the hooks, static).
    pub(crate) fn copy_downed_shields(&mut self, source: &Entity, new: EntityId) {
        let Some(max) = self.units.get(new).map(|u| u.shields.max) else { return };
        let points = self.recorded_shields(source.id).filter(|_| source.shields.max > Fixed::ZERO)
            .map(|points| points.map(|p| p / source.shields.max * max));
        let timer = self.shield_timer(source.id).filter(|&end| end > self.clock);
        if points.is_some() || timer.is_some() {
            self.nebula_shields.hand_over(new, points, timer, self.clock);
        }
    }

    /// What the retreat test reads in place of the shield or hull share while the shield generator of
    /// `id` is disabled: the recorded points, or -1 without a record. `None` while it is not.
    pub(crate) fn downed_shield_measure(&self, id: EntityId) -> Option<Fixed> {
        // Every timed shield disable STA64 has today takes the shields down. The stock effect that only switches the
        // generator off (`shieldgendisruptor`) records nothing in any game (S): it must not count here once it exists.
        let effect = self.specials.shields_disabled(id, self.clock);
        let disabled = self.permanently_disabled(id, system(Subsystem::Shields))
            || effect
            || self.shield_timer(id).is_some_and(|end| self.clock <= end);
        let records = effect && self.content.as_deref().is_some_and(|db| DownedShieldRules::of(db.profile()).timed_effects_record);
        disabled.then(|| {
            let sum = |points: [Fixed; 4]| points.into_iter().fold(Fixed::ZERO, |sum, p| sum + p);
            let live = || self.units.get(id).filter(|_| records).map(points);
            self.recorded_shields(id).map(sum).or_else(live).unwrap_or(-Fixed::ONE)
        })
    }
}
