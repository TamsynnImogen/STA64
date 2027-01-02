//! What mission scripts read of producers and how they change a build queue (the Roots loader's
//! producer fields and its `BuildQueue`, #2028 batch R2). Rules STA64 follows (read from the
//! executable, static):
//!
//! - Push: the class goes to the back of the list while the list is under its cap, and nothing
//!   happens at the cap. None of a player order's checks apply (build list, research, officers,
//!   cost) and nothing is charged: the item pays as it starts and waits at the head until it can.
//!   A builder that charges as it queues (`pay_on_queue`) charges nothing at the start either, so
//!   there a pushed item is free. The cap is the list's own ten, whatever limit the class sets for
//!   its player's orders.
//!   At the head it is an unpaid job like any other: it starts once its officers fit and, where
//!   the game tests an unpaid head's technology again before it starts, it is dropped when that
//!   test fails, as in the original (the Fleet Operations 4 and Roots hooks).
//! - Pop and clear unlink list entries. Pop refunds nothing, and neither does clear where a build is
//!   charged as it starts, for what waits has not paid. A builder that charges as it queues gives
//!   back the cost of every waiting entry at a clear, pushed items included. The engine gives back
//!   the build in progress too, which still finishes; here it stays an entry and keeps its cost, so
//!   that a second clear cannot pay it out again.
//!   The list's first entry is the build in progress: the engine keeps building it after its entry is gone and, when it finishes, takes
//!   the next entry off the list in its place. STA64 keeps a started head and takes the entry
//!   behind it (pop) or every other entry (clear), which ends the same way.
//! - Remove cancels one entry as the player's cancel does.
//! - Complete zeroes the build timer, so a build in progress (a yard's head or a rig's weld)
//!   finishes at the next update. With nothing building the engine tries to start the head, which
//!   STA64's production step does every tick anyway.
//!
//! An accepted edit that finds nothing to change is not rejected: the engine's routines return
//! quietly too (an idle rig, an evolver that is not evolving, a push the queue does not take).
//! Only an entity of a class without a build queue is rejected. A push onto a rig or an evolver
//! does nothing yet; in the engine the entry lies in the list and nothing starts it but `complete`
//! (`docs/todo/feat-roots-mission-calls-rest.md`).
//!
//! A row also has what a producer keeps of builds that are over ([`super::memory`]) and where a
//! yard or trading station without a rally point sends its craft.
//!
//! The station rows ([`crate::Sim::producer_rows`]) add the berth and repair parts, and two more
//! script edits act on stations and repair ships:
//!
//! - `BuildFreighter`: the free-freighter routine on demand ([`super::free_unit`]): no cost, no
//!   build time, no cap, its crew taken from the station. It joins no berth line: the engine puts it
//!   in the queue of craft leaving the station, and once clear it goes mining; a station class without a
//!   `freighterName` unit makes nothing.
//! - `RepairTarget`: the repair ship gives one update's beam work to that craft, whatever the
//!   range or its owner, as the engine's one-shot repair pointer does.

use std::collections::BTreeMap;

use sta_content::ContentDb;
use sta_core::{ContentKey, EntityId, Vec3};

use super::{Item, Production, finished, job_ticks};

/// The entries the engine's build list takes from a script (read from the executable, static).
const LIST_CAP: usize = 10;
use crate::command::{BuildQueueEdit, BuildQueueId};
use crate::economy::Economy;
use crate::view::ProducerRow;
use crate::world::{Entities, Entity, EntityKind};

use ProducerRow as Row;

impl Production {
    /// The queue, weld, pod and rally parts of [`crate::view::WorldView::producer_rows`].
    fn fill_producer_rows(
        &self, db: &ContentDb, units: &Entities, bounds: Option<(Vec3, Vec3)>, rows: &mut BTreeMap<EntityId, ProducerRow>,
    ) {
        for (yard, queue) in self.queues.iter() {
            if !units.contains(yard) || queue.is_empty() {
                continue;
            }
            let r = Row::entry(rows, yard);
            r.queue = queue.iter().map(|job| job.def).collect();
            r.building = queue.first().filter(|job| job.started).map(|job| {
                let ticks = job_ticks(db, job, &self.build_times());
                [job.done.min(ticks), ticks]
            });
        }
        for (site, weld) in self.welds.iter() {
            if units.contains(site) && units.contains(weld.builder) {
                let r = Row::entry(rows, weld.builder);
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
            Row::entry(rows, station).pods.push(pod);
        }
        for id in self.rallies.builders() {
            if let Some(at) = units.get(id).and_then(|u| self.rallies.destination(id, u.owner, units)) {
                Row::entry(rows, id).rally = Some(at);
            }
        }
        for station in units.iter().filter(|u| u.kind == EntityKind::Station) {
            if let Some(at) = self.kept_rally(db, station).or_else(|| Self::unset_rally(db, station, bounds)) {
                Row::entry(rows, station.id).default_rally = Some(at);
            }
        }
        for (producer, unit) in self.memory.last_built() {
            Row::entry(rows, producer).last_built = Some(unit);
        }
        for (producer, left) in self.memory.time_left() {
            Row::entry(rows, producer).time_left = left;
        }
    }

    /// A script's push onto `builder`'s queue: no check but the queue's cap, and no charge. A builder
    /// that charges as it queues takes the item for paid.
    fn push_script_item(&mut self, db: &ContentDb, builder: &Entity, what: ContentKey) {
        let Some(def) = db.unit(builder.def).filter(|def| finished(builder) && EntityKind::producer_def(def)) else { return };
        let queued = self.queues.get(builder.id).map_or(0, Vec::len);
        if db.unit(what).is_none() || queued >= LIST_CAP {
            return;
        }
        let Some(id) = self.last_job_id.checked_add(1) else { return };
        self.last_job_id = id;
        let item = Item { id: BuildQueueId(id), def: what, owner: builder.owner, done: 0, started: false, paid: db.unit_features(def).pay_on_queue, ticks: None };
        match self.queues.get_mut(builder.id) {
            Some(queue) => queue.push(item),
            None => { self.queues.insert(builder.id, vec![item]); }
        }
    }

    fn script_edit(&mut self, db: &ContentDb, units: &Entities, eco: &mut Economy, id: EntityId, edit: BuildQueueEdit, dequeued: &mut Vec<ContentKey>) -> bool {
        let Some(builder) = units.get(id) else { return false };
        // The loader gives every producer class a build queue: stations, planets that produce,
        // evolvers (their one-item queue) and construction rigs, welding or not.
        let bound = db.unit(builder.def).is_some_and(|d| {
            d.class.0 == "constructionrig" || finished(builder) && (EntityKind::producer_def(d) || d.is_evolver())
        });
        if !bound && !self.welds.iter().any(|(_, w)| w.builder == id) {
            return false;
        }
        match edit {
            BuildQueueEdit::Push(what) => {
                self.push_script_item(db, builder, what);
            }
            BuildQueueEdit::Pop | BuildQueueEdit::Clear => {
                let charges_queued = db.unit(builder.def).is_some_and(|d| db.unit_features(d).pay_on_queue);
                let Some(queue) = self.queues.get_mut(id) else { return true };
                let keep = usize::from(queue.first().is_some_and(|job| job.started));
                if edit == BuildQueueEdit::Pop {
                    if queue.len() > keep {
                        dequeued.push(queue.remove(keep).def);
                    }
                } else {
                    for job in queue.iter().skip(keep).filter(|job| charges_queued && job.paid) {
                        super::refund(eco, db, units, job.owner, job.def);
                    }
                    dequeued.extend(queue.drain(keep.min(queue.len())..).map(|job| job.def));
                }
                if queue.is_empty() {
                    self.queues.remove(id);
                }
            }
            BuildQueueEdit::Remove(slot) => {
                if let Some((job, what)) = self.queues.get(id).and_then(|q| q.get(slot as usize)).map(|job| (job.id, job.def)) {
                    dequeued.push(what);
                    // A mission's queue edit is not announced: its engine path is not compared. The
                    // refusal of `allowBuildQueuePop` is the player's cancel alone, as at a script's stop.
                    self.remove_build(db, units, eco, builder, slot, job);
                }
            }
            BuildQueueEdit::Complete => {
                let times = self.build_times();
                if let Some(head) = self.queues.get_mut(id).and_then(|q| q.first_mut()).filter(|job| job.started) {
                    head.done = head.done.max(job_ticks(db, head, &times).saturating_sub(1));
                } else if let Some((_, weld)) = self.welds.iter_mut().find(|(_, w)| w.builder == id) {
                    weld.done = weld.done.max(weld.ticks.saturating_sub(1));
                }
            }
        }
        true
    }
}

impl crate::Sim {
    /// [`crate::view::WorldView::producer_rows`].
    pub(crate) fn producer_rows(&self) -> Vec<ProducerRow> {
        let Some(db) = self.content.as_deref() else { return Vec::new() };
        let mut rows = BTreeMap::new();
        self.production.fill_producer_rows(db, &self.units, self.bounds, &mut rows);
        self.economy.fill_berth_rows(&self.units, &mut rows);
        self.fill_repair_rows(db, &mut rows);
        rows.into_values().collect()
    }

    /// [`crate::command::Edit::BuildFreighter`]: a live mining or trading station's free
    /// freighter, made now; the receipt names it.
    pub(crate) fn script_build_freighter(&mut self, request: u64, station: EntityId) -> bool {
        let Some(db) = self.content.clone() else { return false };
        let class = self.units.get(station).and_then(|s| db.unit(s.def)).map(|d| d.class.0.as_str());
        if !matches!(class, Some("mining" | "trading_station")) {
            return false;
        }
        let Some(id) = super::free_unit::spawn(&mut self.units, &db, &mut self.economy, station, &mut self.confinement, &mut self.events) else {
            return false;
        };
        self.absent_systems_off(id);
        // As a free freighter after a weld: the class defaults, then the station's settings. It
        // also takes the station's race override.
        if let Some(unit) = self.units.get(id) {
            self.ferengi.register(&db, unit);
        }
        self.default_autonomy(id);
        self.default_alert(id);
        self.register_fleet_cloak(id);
        self.register_fleet_perception(id);
        self.take_class_label(id);
        let from = self.events.len();
        self.inherit_builder_ai(from, vec![(station, id)]);
        if let Some(race) = self.unit_race(station).map(str::to_owned)
            && !race.trim().is_empty()
            && db.unit(self.units.get(id).expect("spawned").def).is_some_and(|d| !race.trim().eq_ignore_ascii_case(d.race.trim()))
        {
            self.attrs.set_race(id, &race);
        }
        self.cloak_spawned_unit(id);
        self.register_lifecycle(id);
        self.events.push(crate::SimEvent::ScriptSpawned { request, id });
        true
    }

    /// [`crate::command::Edit::BuildQueue`].
    pub(crate) fn edit_build_queue(&mut self, id: EntityId, edit: BuildQueueEdit) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        let mut dequeued = Vec::new();
        let done = self.production.script_edit(db, &self.units, &mut self.economy, id, edit, &mut dequeued);
        self.events.extend(dequeued.into_iter().map(|what| crate::SimEvent::ScriptDequeued { builder: id, what }));
        done
    }
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
