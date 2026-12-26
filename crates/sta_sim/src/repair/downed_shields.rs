//! Armada II family: the shield points a craft had when something disabled its shield generator.
//!
//! While the generator is disabled, the computer player's retreat test compares this record, in points and not as a
//! share of the maximum: [`Sim::step_ai_retreat`]. The test asks for the permanent-disable flag or a running disable
//! timer, never whether the generator is online: one lost to damage, or one the class never had, leaves the usual
//! measure (read from the executables, static; the same routine in every Fleet Operations engine and Roots).
//!
//! Only some causes record the points; without a record the test reads -1, always too low (read from the executables
//! and the hooks, static):
//! - A shield-disabling nebula and a stock cloak: [`crate::nebula::shields`] remembers the points for the return, and
//!   the test reads them there.
//! - A transporter's pulse and a Fleet Operations cloak that takes the shields down: recorded here.
//! - A timed weapon effect and a script's switch record nothing.
//!
//! Each of the recording causes runs the disable timer for [`OFF_TIME`] after its last tick. A record stays until the
//! shields return, so a later cause meanwhile keeps the first points. With a wait of zero (`shieldDelay`,
//! `decloakShieldDelay`) they return at once, before the timer is over: the rest of it reads -1.
//!
//! Saved in a record appended in the development format, and in the digest once any exists.

use sta_core::{EntityId, Fixed, Tick};

use super::rules::DownedShieldRules;
use crate::Sim;
use crate::combat::damage::system;
use crate::command::Subsystem;
use crate::nebula::shields::OFF_TIME;
use crate::world::{Entities, Entity, Fnv, Table};

/// What one craft's generator was left with.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Record {
    points: Fixed,
    /// The last tick the points are read; the shields have returned after it. `Tick::MAX` while they wait.
    kept_until: Tick,
    /// The last tick the disable timer runs.
    off_until: Tick,
}

/// The snapshot row: craft, points, last tick they are read, last tick of the disable timer.
pub(crate) type DownedShieldRow = (EntityId, Fixed, Tick, Tick);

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

    /// The shields of `id` returned at `now` while the disable timer still runs until `off_until`: nothing is recorded.
    /// Points another cause still keeps stand.
    pub(crate) fn returned(&mut self, id: EntityId, now: Tick, off_until: Tick) {
        if self.kept(id, now + 1).is_some() {
            return;
        }
        self.0.insert(id, Record { points: Fixed::ZERO, kept_until: now, off_until });
    }

    /// The points on record at `now`.
    fn kept(&self, id: EntityId, now: Tick) -> Option<Fixed> {
        self.0.get(id).filter(|r| now <= r.kept_until).map(|r| r.points)
    }

    /// The snapshot record.
    pub(crate) fn rows(&self) -> Vec<DownedShieldRow> {
        let DownedShields(rows) = self;
        rows.iter().map(|(id, &Record { points, kept_until, off_until })| (id, points, kept_until, off_until)).collect()
    }

    /// `None` unless ascending, without negative points, with no timer longer than [`OFF_TIME`] and of units that exist.
    pub(crate) fn from_rows(rows: Vec<DownedShieldRow>, units: &Entities, now: Tick) -> Option<Self> {
        let good = rows.iter().all(|&(id, points, _, off_until)| points >= Fixed::ZERO && off_until <= now.saturating_add(OFF_TIME) && units.contains(id));
        good.then_some(())?;
        Table::from_rows(rows.into_iter().map(|(id, points, kept_until, off_until)| (id, Record { points, kept_until, off_until })).collect()).map(Self)
    }

    /// Hash the records, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.0.is_empty() {
            h.str("downed-shields");
            h.u64(self.0.len() as u64);
            for (id, &Record { points, kept_until, off_until }) in self.0.iter() {
                h.u64(u64::from(id.0));
                h.fixed(points);
                h.u64(kept_until);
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
    fn keeps_downed_shields(&self) -> bool {
        self.content.as_deref().is_some_and(|db| DownedShieldRules::of(db.profile()).keeps_points)
    }

    /// Whether a recording cause still holds the shields of `id` down, so that its first record stands.
    fn shields_wait(&self, id: EntityId) -> bool {
        self.transports.carrier_held(id) || self.specials.cloak_shield_held(id, self.clock) || self.nebula_shields.recorded(id).is_some()
    }

    /// The shield points on record for `id`, here or for the return after a nebula or a stock cloak.
    fn recorded_shields(&self, id: EntityId) -> Option<Fixed> {
        self.downed_shields.kept(id, self.clock).or_else(|| self.nebula_shields.recorded(id))
    }

    /// The last tick the disable timer of a recording cause runs on `id`.
    fn shield_timer(&self, id: EntityId) -> Option<Tick> {
        self.downed_shields.0.get(id).map(|r| r.off_until).max(self.nebula_shields.off_until(id, self.clock))
    }

    /// A transporter's pulse or a Fleet Operations cloak is about to take the shields of `id` down on this tick; they
    /// wait `delay` for their return.
    pub(crate) fn record_downed_shields(&mut self, id: EntityId, delay: Tick) {
        if !self.keeps_downed_shields() {
            return;
        }
        let first = if self.shields_wait(id) {
            self.downed_shields.0.get(id).map(|r| r.points).or_else(|| self.nebula_shields.recorded(id))
        } else {
            None
        };
        let Some(points) = first.or_else(|| self.units.get(id).map(points)) else { return };
        let kept_until = if delay == 0 { self.clock + 1 } else { Tick::MAX };
        self.downed_shields.0.insert(id, Record { points, kept_until, off_until: self.clock + OFF_TIME });
    }

    /// Drop the records whose timer is over and whose shields are back.
    pub(crate) fn step_downed_shields(&mut self) {
        for (id, _, _, off_until) in self.downed_shields.rows() {
            if self.clock > off_until && !self.shields_wait(id) {
                self.downed_shields.remove(id);
            }
        }
    }

    /// `transferStats` under the Fleet Operations hooks: a replacement takes the source's record, in proportion to the
    /// two maximums, and what its disable timer has left, but not the wait for the return: its shields come back on its
    /// first step (read from the hooks, static).
    pub(crate) fn copy_downed_shields(&mut self, source: &Entity, new: EntityId) {
        let Some(off_until) = self.shield_timer(source.id).filter(|&end| end > self.clock) else { return };
        let Some(max) = self.units.get(new).map(|u| u.shields.max) else { return };
        let (points, kept_until) = match self.recorded_shields(source.id) {
            Some(points) if source.shields.max > Fixed::ZERO => (points / source.shields.max * max, self.clock + 1),
            _ => (Fixed::ZERO, self.clock),
        };
        self.downed_shields.0.insert(new, Record { points, kept_until, off_until });
    }

    /// What the retreat test reads in place of the shield or hull share while the shield generator of
    /// `id` is disabled: the recorded points, or -1 without a record. `None` while it is not.
    pub(crate) fn downed_shield_measure(&self, id: EntityId) -> Option<Fixed> {
        let disabled = self.permanently_disabled(id, system(Subsystem::Shields))
            || self.specials.shields_disabled(id, self.clock)
            || self.shield_timer(id).is_some_and(|end| self.clock <= end);
        disabled.then(|| self.recorded_shields(id).unwrap_or(-Fixed::ONE))
    }
}
