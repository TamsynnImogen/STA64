//! What the after-match log makes of a craft or station that takes another's place.
//!
//! The Fleet Operations hooks give each new craft either the old one's log entry or an entry of its
//! own (`replacementRegisterAsNew`, `replacementCreationType`). An entry that goes on keeps the class
//! it was opened with, and whatever befalls the new craft is written to it. A replacement never ends
//! the old craft's entry (read from the hooks, static). The engine's own changes of class do end it;
//! they report themselves with [`SimEvent::Transformed`](crate::SimEvent::Transformed).
//!
//! The log itself is the client's. The simulation keeps the links, because a loaded match must go on
//! under the same entries ([`crate::view::RefitRecord`]).

mod rules;
#[cfg(test)]
mod tests;

use sta_content::{ContentDb, def::LogOrigin};
use sta_core::EntityId;

use crate::Sim;
use crate::view::RefitRecord;
use crate::world::{Entity, EntityKind};
use rules::{ShipLogRules, Successor};

/// The log entry of a craft that takes another's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogEntry {
    /// The old craft's.
    GoesOn,
    /// Its own, opened with this origin.
    New(LogOrigin),
}

impl Sim {
    /// Notes whose log entry `new` goes by, now that it takes the place of `source`. Only craft and
    /// stations have entries, so what takes the place of anything else opens its own (read from the
    /// hooks, static).
    pub(crate) fn log_successor(&mut self, db: &ContentDb, source: &Entity, new: EntityId, entry: LogEntry) {
        if ShipLogRules::of(db.profile()).successor == Successor::NotRecorded { return; }
        let listed = |unit: &Entity| matches!(unit.kind, EntityKind::Craft | EntityKind::Station);
        let Some(unit) = self.units.get(new).filter(|u| listed(u)) else { return };
        let entry = if entry == LogEntry::GoesOn && !listed(source) { LogEntry::New(LogOrigin::Built) } else { entry };
        let log = &mut self.fleet_ops4.rules.refit_log;
        let (log_id, class, origin) = match entry {
            LogEntry::GoesOn => {
                let (id, class) = log.get(&source.id).map_or((source.id, source.def), |row| (row.log_id, row.entry));
                (id, class, LogOrigin::Built)
            }
            LogEntry::New(origin) => (new, unit.def, origin),
        };
        log.insert(new, RefitRecord {
            source: source.id, vessel: new, log_id, entry: class, owner: unit.owner, definition: unit.def, clock: self.clock, origin,
        });
    }
}
