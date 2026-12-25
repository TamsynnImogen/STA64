//! Armada II family: the shield points a craft had when something switched its shield generator off.
//!
//! The craft keeps the shield points it held when a disable effect or a script took its shields down;
//! a generator lost to damage leaves none recorded. While the generator is off, the computer
//! player's retreat test compares that record, in points and not as a share of the maximum
//! (read from the executable, static; the Fleet Operations hooks and Roots keep it):
//! [`Sim::step_ai_retreat`].
//!
//! A computer seat's craft under an effect is recorded on the tick after the effect landed, any craft
//! at the moment a script switches the generator off. The record goes when the generator is back.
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
    /// Whether damage or a script has the shield generator of `id` switched off.
    fn generator_off(&self, id: EntityId) -> bool {
        self.subsystems.get(id).is_some_and(|row| row.off & (1 << system(Subsystem::Shields)) != 0)
    }

    /// A script is about to switch the shield generator of `id` off.
    pub(crate) fn record_downed_shields(&mut self, id: EntityId) {
        if self.generator_off(id) || !self.content.as_deref().is_some_and(|db| DownedShieldRules::of(db.profile()).keeps_points) {
            return;
        }
        if let Some(u) = self.units.get(id) {
            self.downed_shields.record(id, points(u));
        }
    }

    /// Drop the records of generators that are back, and record the computer seats' craft an effect
    /// switched off since the last tick.
    pub(crate) fn step_downed_shields(&mut self) {
        // Armada I's shield disruptor holds shields too, and its games keep no such record.
        if !self.content.as_deref().is_some_and(|db| DownedShieldRules::of(db.profile()).keeps_points) {
            return;
        }
        for (id, _) in self.downed_shields.rows() {
            if !self.generator_off(id) && !self.specials.shields_held(id, self.clock) {
                self.downed_shields.remove(id);
            }
        }
        let held: Vec<(EntityId, Fixed)> = self.units.iter()
            .filter(|u| self.a2_computer_seat(u.owner) && self.specials.shields_held(u.id, self.clock) && !self.generator_off(u.id))
            .map(|u| (u.id, points(u)))
            .collect();
        for (id, points) in held {
            self.downed_shields.record(id, points);
        }
    }

    /// A replacement whose generator starts off as its source's did keeps the points recorded for the source.
    pub(crate) fn copy_downed_shields(&mut self, source: EntityId, new: EntityId) {
        if let Some(&points) = self.downed_shields.0.get(source)
            && (self.generator_off(new) || self.specials.shields_held(new, self.clock))
        {
            self.downed_shields.record(new, points);
        }
    }

    /// What the retreat test reads in place of the shield or hull share while the shield generator of
    /// `id` is off: the recorded points, or -1 without a record. `None` while it is on.
    pub(super) fn downed_shield_measure(&self, id: EntityId) -> Option<Fixed> {
        (self.generator_off(id) || self.specials.shields_held(id, self.clock))
            .then(|| self.downed_shields.0.get(id).copied().unwrap_or(-Fixed::ONE))
    }
}
