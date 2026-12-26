//! Armada II family: the shield points a craft had when something disabled its shield generator.
//!
//! The craft keeps the shield points it held when a disable effect or a script took its shields down.
//! While the generator is disabled, the computer player's retreat test compares that record, in points
//! and not as a share of the maximum: [`Sim::step_ai_retreat`]. The test asks for the permanent-disable
//! flag or a running timed disable, never whether the generator is online: one lost to damage, or one
//! the class never had, leaves the usual measure (read from the executables, static; the same routine
//! in every Fleet Operations engine and Roots).
//!
//! A computer seat's craft under an effect is recorded on the tick after the effect landed, any craft
//! at the moment a script switches the generator off. The record goes when the disable ends.
//! Saved in a record appended in the development format, and in the digest once any exists.

use sta_core::{EntityId, Fixed};

use super::rules::DownedShieldRules;
use crate::Sim;
use crate::combat::damage::system;
use crate::command::Subsystem;
use crate::world::{Entities, Entity, Fnv, Table};

/// The recorded points, ascending by craft.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DownedShields(Table<Fixed>);

impl DownedShields {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(id);
    }

    /// Record `points` for `id`; a record it already has stays.
    fn record(&mut self, id: EntityId, points: Fixed) {
        if self.0.get(id).is_none() {
            self.0.insert(id, points);
        }
    }

    /// The snapshot record.
    pub(crate) fn rows(&self) -> Vec<(EntityId, Fixed)> {
        let DownedShields(rows) = self;
        rows.iter().map(|(id, points)| (id, *points)).collect()
    }

    /// `None` unless ascending, without negative points and of units that exist.
    pub(crate) fn from_rows(rows: Vec<(EntityId, Fixed)>, units: &Entities) -> Option<Self> {
        let good = rows.iter().all(|&(id, points)| points >= Fixed::ZERO && units.contains(id));
        good.then_some(())?;
        Table::from_rows(rows).map(Self)
    }

    /// Hash the records, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.0.is_empty() {
            h.str("downed-shields");
            h.u64(self.0.len() as u64);
            for (id, points) in self.0.iter() {
                h.u64(u64::from(id.0));
                h.fixed(*points);
            }
        }
    }
}

/// The craft's shield points over all its facings.
fn points(u: &Entity) -> Fixed {
    if u.shields.directional { u.shields.now.iter().fold(Fixed::ZERO, |sum, now| sum + *now) } else { u.shields.now[0] }
}

impl Sim {
    /// Whether a script has the shield generator of `id` disabled.
    fn generator_disabled(&self, id: EntityId) -> bool {
        self.permanently_disabled(id, system(Subsystem::Shields))
    }

    /// A script is about to switch the shield generator of `id` off.
    pub(crate) fn record_downed_shields(&mut self, id: EntityId) {
        if self.generator_disabled(id) || !self.content.as_deref().is_some_and(|db| DownedShieldRules::of(db.profile()).keeps_points) {
            return;
        }
        if let Some(u) = self.units.get(id) {
            self.downed_shields.record(id, points(u));
        }
    }

    /// Drop the records of generators no longer disabled, and record the computer seats' craft an effect
    /// switched off since the last tick.
    pub(crate) fn step_downed_shields(&mut self) {
        // Armada I's shield disruptor holds shields too, but STA64 keeps no record there (see the rule's note).
        if !self.content.as_deref().is_some_and(|db| DownedShieldRules::of(db.profile()).keeps_points) {
            return;
        }
        for (id, _) in self.downed_shields.rows() {
            if !self.generator_disabled(id) && !self.specials.shields_held(id, self.clock) {
                self.downed_shields.remove(id);
            }
        }
        let held: Vec<(EntityId, Fixed)> = self.units.iter()
            .filter(|u| self.a2_computer_seat(u.owner) && self.specials.shields_held(u.id, self.clock) && !self.generator_disabled(u.id))
            .map(|u| (u.id, points(u)))
            .collect();
        for (id, points) in held {
            self.downed_shields.record(id, points);
        }
    }

    /// A replacement whose generator starts disabled as its source's was keeps the points recorded for the source.
    pub(crate) fn copy_downed_shields(&mut self, source: EntityId, new: EntityId) {
        if let Some(&points) = self.downed_shields.0.get(source)
            && (self.generator_disabled(new) || self.specials.shields_held(new, self.clock))
        {
            self.downed_shields.record(new, points);
        }
    }

    /// What the retreat test reads in place of the shield or hull share while the shield generator of
    /// `id` is disabled: the recorded points, or -1 without a record. `None` while it is not.
    pub(crate) fn downed_shield_measure(&self, id: EntityId) -> Option<Fixed> {
        (self.generator_disabled(id) || self.specials.shields_held(id, self.clock))
            .then(|| self.downed_shields.0.get(id).copied().unwrap_or(-Fixed::ONE))
    }
}
