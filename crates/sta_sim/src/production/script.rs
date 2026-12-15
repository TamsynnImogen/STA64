//! What mission scripts read of producers and how they change a build queue (the Roots loader's
//! producer fields and its `BuildQueue`, #2028 batch R2). Rules STA64 follows (read from the
//! executable, static):
//!
//! - Push: the engine appends the class to the list (at most ten entries) and charges nothing.
//!   STA64 admits it through the producer's ordinary queue rules (its queue limit, research and
//!   officer-upgrade checks), charging only where queueing charges.
//! - Pop and clear unlink list entries and refund nothing. The list's first entry is the build in
//!   progress: the engine keeps building it after its entry is gone and, when it finishes, takes
//!   the next entry off the list in its place. STA64 keeps a started head and takes the entry
//!   behind it (pop) or every other entry (clear), which ends the same way.
//! - Remove cancels one entry as the player's cancel does.
//! - Complete zeroes the build timer, so a build in progress (a yard's head or a rig's weld)
//!   finishes at the next update. With nothing building the engine tries to start the head, which
//!   STA64's production step does every tick anyway.
//!
//! An accepted edit that finds nothing to change is not rejected: the engine's routines return
//! quietly too. Only an entity that is no producer (and welds nothing) is rejected.

use std::collections::BTreeMap;

use sta_content::ContentDb;
use sta_core::EntityId;

use super::{Production, finished, ticks_of};
use crate::command::BuildQueueEdit;
use crate::economy::Economy;
use crate::view::ProducerRow;
use crate::world::{Entities, EntityKind};

fn row(rows: &mut BTreeMap<EntityId, ProducerRow>, id: EntityId) -> &mut ProducerRow {
    rows.entry(id).or_insert_with(|| ProducerRow { id, ..ProducerRow::default() })
}

impl Production {
    /// [`crate::view::WorldView::producer_rows`].
    pub(crate) fn producer_rows(&self, db: &ContentDb, units: &Entities) -> Vec<ProducerRow> {
        let mut rows = BTreeMap::new();
        for (yard, queue) in self.queues.iter() {
            if !units.contains(yard) || queue.is_empty() {
                continue;
            }
            let r = row(&mut rows, yard);
            r.queue = queue.iter().map(|job| job.def).collect();
            r.building = queue.first().filter(|job| job.started).map(|job| {
                let ticks = ticks_of(db, job.def);
                [job.done.min(ticks), ticks]
            });
        }
        for (site, weld) in self.welds.iter() {
            if units.contains(site) && units.contains(weld.builder) {
                let r = row(&mut rows, weld.builder);
                r.welding = Some(site);
                r.building = Some([weld.done.min(weld.ticks), weld.ticks]);
            }
        }
        let mut pods: Vec<_> = self.research.iter()
            .filter(|(pod, link)| units.contains(*pod) && units.contains(link.station))
            .map(|(pod, link)| (link.station, link.slot, pod))
            .collect();
        pods.sort_unstable();
        for (station, _, pod) in pods {
            row(&mut rows, station).pods.push(pod);
        }
        for id in self.rallies.builders() {
            if let Some(at) = units.get(id).and_then(|u| self.rallies.destination(id, u.owner, units)) {
                row(&mut rows, id).rally = Some(at);
            }
        }
        rows.into_values().collect()
    }

    fn script_edit(&mut self, db: &ContentDb, units: &Entities, eco: &mut Economy, id: EntityId, edit: BuildQueueEdit) -> bool {
        let Some(builder) = units.get(id) else { return false };
        let welding = self.welds.iter().any(|(_, w)| w.builder == id);
        if !welding && !(finished(builder) && db.unit(builder.def).is_some_and(EntityKind::producer_def)) {
            return false;
        }
        match edit {
            BuildQueueEdit::Push(what) => {
                self.push_build_item(db, units, eco, id, what);
            }
            BuildQueueEdit::Pop | BuildQueueEdit::Clear => {
                let Some(queue) = self.queues.get_mut(id) else { return true };
                let keep = usize::from(queue.first().is_some_and(|job| job.started));
                if edit == BuildQueueEdit::Pop {
                    if queue.len() > keep {
                        queue.remove(keep);
                    }
                } else {
                    queue.truncate(keep);
                }
                if queue.is_empty() {
                    self.queues.remove(id);
                }
            }
            BuildQueueEdit::Remove(slot) => {
                if let Some(job) = self.queues.get(id).and_then(|q| q.get(slot as usize)).map(|job| job.id) {
                    self.cancel_build(db, eco, builder, slot, job);
                }
            }
            BuildQueueEdit::Complete => {
                if let Some(head) = self.queues.get_mut(id).and_then(|q| q.first_mut()).filter(|job| job.started) {
                    head.done = head.done.max(ticks_of(db, head.def).saturating_sub(1));
                } else if let Some((_, weld)) = self.welds.iter_mut().find(|(_, w)| w.builder == id) {
                    weld.done = weld.done.max(weld.ticks.saturating_sub(1));
                }
            }
        }
        true
    }
}

impl crate::Sim {
    /// [`crate::command::Edit::BuildQueue`].
    pub(crate) fn edit_build_queue(&mut self, id: EntityId, edit: BuildQueueEdit) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        self.production.script_edit(db, &self.units, &mut self.economy, id, edit)
    }
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
