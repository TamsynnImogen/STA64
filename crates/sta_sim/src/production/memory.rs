//! What a producer keeps of builds that are over, for mission scripts (the Roots loader's
//! `lastBuilt` and `BuildQueue.timeRemaining`). Rules STA64 follows (read from the executable,
//! static):
//!
//! - A producer remembers the unit it last finished, whoever ordered it and whether a script was
//!   there to see it.
//! - Its build timer counts down with the build. A finished build leaves it at zero; one that is
//!   stopped leaves the time it had left, until the next build starts.
//!
//! Nothing in the simulation reads either. They are saved with it and in its digest, so a script
//! reads the same on every machine and after a load.

use sta_core::EntityId;

use super::Item;
use crate::world::{Entities, Fnv, Table};

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Memory {
    /// The unit each producer last finished; gone with either of the two.
    last_built: Table<EntityId>,
    /// The ticks a stopped build had left, by producer; never zero.
    time_left: Table<u64>,
}

/// The snapshot record: `(producer, unit it last finished)` and `(producer, ticks left)`, ascending.
pub(crate) type MemoryRec = (Vec<(EntityId, EntityId)>, Vec<(EntityId, u64)>);

impl Memory {
    pub(super) fn is_empty(&self) -> bool {
        self.last_built.is_empty() && self.time_left.is_empty()
    }

    pub(super) fn built(&mut self, producer: EntityId, unit: EntityId) {
        self.last_built.insert(producer, unit);
    }

    /// `producer` starts a build: its timer is that build's.
    pub(super) fn started(&mut self, producer: EntityId) {
        self.time_left.remove(producer);
    }

    /// The build `producer` had in progress stops with `left` ticks to go.
    pub(super) fn stopped(&mut self, producer: EntityId, left: u64) {
        if left > 0 {
            self.time_left.insert(producer, left);
        }
    }

    /// [`Self::stopped`] for a job taken off a queue; one that had not started leaves the timer alone.
    pub(super) fn dropped(&mut self, producer: EntityId, job: &Item) {
        if let Some(ticks) = job.ticks.filter(|_| job.started) {
            self.stopped(producer, ticks.saturating_sub(job.done));
        }
    }

    /// `id` left the match.
    pub(super) fn forget(&mut self, id: EntityId) {
        self.last_built.remove(id);
        self.time_left.remove(id);
        let makers: Vec<_> = self.last_built.iter().filter(|(_, unit)| **unit == id).map(|(maker, _)| maker).collect();
        for maker in makers {
            self.last_built.remove(maker);
        }
    }

    pub(super) fn last_built(&self) -> impl Iterator<Item = (EntityId, EntityId)> + '_ {
        self.last_built.iter().map(|(producer, unit)| (producer, *unit))
    }

    pub(super) fn time_left(&self) -> impl Iterator<Item = (EntityId, u64)> + '_ {
        self.time_left.iter().map(|(producer, left)| (producer, *left))
    }

    pub(super) fn rec(&self) -> MemoryRec {
        let Memory { last_built, time_left } = self;
        (last_built.iter().map(|(id, unit)| (id, *unit)).collect(), time_left.iter().map(|(id, left)| (id, *left)).collect())
    }

    /// `None` unless the rows ascend, are of units in the match, and no time left is zero.
    pub(super) fn from_rec((last_built, time_left): MemoryRec, units: &Entities) -> Option<Memory> {
        if !last_built.iter().all(|&(producer, unit)| units.contains(producer) && units.contains(unit))
            || !time_left.iter().all(|&(producer, left)| units.contains(producer) && left > 0)
        {
            return None;
        }
        Some(Memory { last_built: Table::from_rows(last_built)?, time_left: Table::from_rows(time_left)? })
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("producer-memory");
        h.u64(self.last_built.len() as u64);
        for (producer, unit) in self.last_built() {
            h.u64(u64::from(producer.0));
            h.u64(u64::from(unit.0));
        }
        h.u64(self.time_left.len() as u64);
        for (producer, left) in self.time_left() {
            h.u64(u64::from(producer.0));
            h.u64(left);
        }
    }
}
