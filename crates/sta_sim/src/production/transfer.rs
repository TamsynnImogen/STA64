//! Checked queue/deploy/weld ownership cleanup (SIM-19).

use super::Production;
use super::rules::BuildCrewRules;
use crate::command::TeamOp;
use crate::economy::{Economy, RESOURCES};
use crate::view::UnitFlags;
use crate::world::{Entities, Entity, EntityKind};
use sta_content::ContentDb;
use sta_core::{EntityId, Fixed, PlayerId};

/// Validated, single-use cleanup. No simulation step may intervene between
/// preparation and consumption. This plan is neither persisted nor cloned.
pub(crate) struct TransferPlan {
    builder: EntityId,
    attached_yards: Vec<EntityId>,
    refund: Option<(PlayerId, [Fixed; RESOURCES + 4])>,
    crew_refund: Option<(PlayerId, Fixed)>,
    /// `Some` where a refund looks at the crew capacity: how, and that capacity, taken before the transfer.
    crew_add: Option<(TeamOp, Option<Fixed>)>,
    /// The old owner's store maxima ([`Economy::store_cap`]).
    store_caps: [Option<Fixed>; RESOURCES],
    material_slots: usize,
    children: Vec<EntityId>,
}

impl Production {
    pub(crate) fn prepare_transfer(
        &self,
        db: Option<&ContentDb>,
        eco: &Economy,
        units: &Entities,
        id: EntityId,
        unit: &Entity,
    ) -> Option<TransferPlan> {
        if self.welds.get(id).is_some() {
            return None;
        }
        let crew_rules = db.map(|db| BuildCrewRules::of(db.profile()));
        let mut plan = TransferPlan {
            builder: id,
            attached_yards: Vec::new(),
            refund: None,
            crew_refund: None,
            crew_add: db.zip(crew_rules.and_then(|rules| rules.refund.op()))
                .map(|(db, op)| (op, eco.crew_capacity(units, db, unit.owner))),
            material_slots: if eco.extra.contains_key(&unit.owner) { RESOURCES + 4 } else { RESOURCES },
            store_caps: std::array::from_fn(|i| db.and_then(|db| eco.store_cap(db, unit.owner, i as u8))),
            children: Vec::new(),
        };
        let stock = eco.build_funds(unit.owner);
        let mut balance = std::array::from_fn(|i| stock.get(i).copied().unwrap_or(Fixed::ZERO));
        if let Some(deploy) = self.deploys.get(id) {
            if unit.kind != EntityKind::Craft || deploy.owner != unit.owner {
                return None;
            }
            let def = db?.unit(deploy.def)?;
            if deploy.paid {
                plan.credit(&mut balance, unit.owner, &eco.build_cost(unit.owner, &def.build.cost), true)?;
                plan.owe_crew(unit.owner, crew_rules?.charge.of_build(def, eco.uses_crew(unit.owner)))?;
            }
        }
        for (child, weld) in self.welds.iter().filter(|(_, w)| w.builder == id) {
            let child_unit = units.get(child)?;
            let def = db?.unit(child_unit.def)?;
            // Core creates and pays a weld together, with the same immutable
            // definition and owner as the builder. No supported edit changes
            // those while unfinished. This checks that model invariant, not a
            // recovered historical payment receipt from an arbitrary save.
            if unit.kind != EntityKind::Craft
                || child == id
                || child_unit.owner != unit.owner
                || child_unit.flags.contains(UnitFlags::DYING)
                || child_unit.progress.is_none_or(|p| p < Fixed::ZERO || p >= Fixed::ONE)
                || weld.ticks != super::ticks_of(db?, child_unit.def, &self.build_times(), child_unit.owner)
                || weld.done >= weld.ticks
                || self.queues.get(child).is_some()
                || self.deploys.get(child).is_some()
                || self.welds.iter().any(|(_, w)| w.builder == child)
            {
                return None;
            }
            let done = i32::try_from(weld.done).ok()?;
            let ticks = i32::try_from(weld.ticks).ok()?;
            if child_unit.progress != Some(Fixed::from_int(done) / Fixed::from_int(ticks)) {
                return None;
            }
            let prepaid = db?.unit_features(db?.unit(unit.def)?).pay_on_queue;
            plan.credit(&mut balance, unit.owner, &eco.build_cost(unit.owner, &def.build.cost), prepaid)?;
            if prepaid {
                plan.owe_crew(unit.owner, crew_rules?.charge.of_build(def, eco.uses_crew(unit.owner)))?;
            }
            plan.children.push(child);
        }
        self.check_transfer_queue(db, crew_rules, eco, unit, &mut plan, &mut balance)?;
        // Attached yards are producers in their own right. Validate the
        // entire complex against one pre-transfer balance before mutating it.
        for (child, link) in self.research.iter() {
            if link.station != id { continue; }
            let yard = units.get(child)?;
            // One that stays with the old owner keeps its jobs.
            if !db?.unit(yard.def).is_some_and(|u| u.class.0 == "shipyard" && !u.fleet_policy.keep_research) { continue; }
            if yard.owner != unit.owner { return None; }
            self.check_transfer_queue(db, crew_rules, eco, yard, &mut plan, &mut balance)?;
            plan.attached_yards.push(child);
        }
        Some(plan)
    }

    fn check_transfer_queue(
        &self, db: Option<&ContentDb>, crew_rules: Option<&BuildCrewRules>, eco: &Economy, unit: &Entity,
        plan: &mut TransferPlan, balance: &mut [Fixed; RESOURCES + 4],
    ) -> Option<()> {
        let id = unit.id;
        let Some(queue) = self.queues.get(id) else {
            return Some(());
        };
        if unit.kind != EntityKind::Station && !db?.unit(unit.def).is_some_and(EntityKind::producer_def) {
            return None;
        }
        for (index, item) in queue.iter().enumerate() {
            if item.owner != unit.owner {
                return None;
            }
            let def = db?.unit(item.def)?;
            if item.started {
                if index != 0 || !item.paid || item.done >= super::job_ticks(db?, item, &self.build_times()) {
                    return None;
                }
            } else if item.done != 0 {
                return None;
            }
            if !item.paid {
                continue;
            }
            let refundable = if item.started {
                let db = db?;
                let builder = db.unit(unit.def)?;
                if !EntityKind::producer_def(builder) {
                    return None;
                }
                // Native ownership clear forfeits a deferred active charge;
                // FO's precharged queue-clear loop includes the active head.
                // Even done=0 has already crossed the payment boundary.
                db.unit_features(builder).pay_on_queue
            } else {
                // Preserve the unstarted stage's explicit paid-receipt rule.
                true
            };
            plan.credit(balance, unit.owner, &eco.build_cost(unit.owner, &def.build.cost), refundable)?;
            if refundable {
                plan.owe_crew(unit.owner, crew_rules?.charge.of_build(def, eco.uses_crew(unit.owner)))?;
            }
        }
        Some(())
    }

    pub(crate) fn finish_transfer(&mut self, eco: &mut Economy, plan: TransferPlan) -> Vec<EntityId> {
        self.lose_queue(plan.builder);
        for yard in plan.attached_yards {
            self.lose_queue(yard);
            self.clear_builder_rally(yard);
        }
        self.deploys.remove(plan.builder);
        for &child in &plan.children {
            if let Some(weld) = self.welds.remove(child) {
                self.memory.stopped(plan.builder, weld.ticks.saturating_sub(weld.done));
            }
        }
        if let Some((owner, stock)) = plan.refund {
            eco.set_stock(owner, std::array::from_fn(|i| stock[i]));
            if let Some(extra) = eco.extra.get_mut(&owner) {
                *extra = std::array::from_fn(|i| stock[RESOURCES + i]);
            }
        }
        if let Some((owner, crew)) = plan.crew_refund {
            match plan.crew_add {
                Some((op, capacity)) => super::apply_build_crew(eco, owner, crew, capacity, op),
                None => super::officer_upgrades::credit_crew(eco, owner, crew),
            }
        }
        plan.children
    }
}

/// A producer's queue taken out without a refund (SIM-46), see [`super::rules::LostJobs`]; put back when the boarders'
/// transfer is refused.
pub(crate) struct ForfeitedQueue(Option<Vec<super::Item>>);

impl Production {
    /// Take `id`'s queue; a build in progress stops.
    fn lose_queue(&mut self, id: EntityId) -> Option<Vec<super::Item>> {
        let queue = self.queues.remove(id)?;
        if let Some(head) = queue.first() {
            self.memory.dropped(id, head);
        }
        Some(queue)
    }

    pub(crate) fn take_queue(&mut self, id: EntityId) -> ForfeitedQueue {
        ForfeitedQueue(self.lose_queue(id))
    }

    pub(crate) fn restore_queue_after_refused_capture(&mut self, id: EntityId, queue: ForfeitedQueue) {
        if let Some(q) = queue.0 {
            if q.first().is_some_and(|job| job.started) {
                self.memory.started(id);
            }
            self.queues.insert(id, q);
        }
    }
}

impl TransferPlan {
    /// Add a refunded job's crew to what the old owner gets back; `None` on overflow.
    fn owe_crew(&mut self, owner: PlayerId, crew: Fixed) -> Option<()> {
        if crew != Fixed::ZERO {
            let owed = self.crew_refund.map_or(Fixed::ZERO, |(_, paid)| paid);
            self.crew_refund = Some((owner, Fixed::from_bits(owed.to_bits().checked_add(crew.to_bits())?)));
        }
        Some(())
    }

    fn credit(
        &mut self,
        balance: &mut [Fixed; RESOURCES + 4],
        owner: PlayerId,
        costs: &[Fixed],
        refundable: bool,
    ) -> Option<()> {
        for (slot, &cost) in costs.iter().enumerate() {
            if cost <= Fixed::ZERO {
                continue;
            }
            // Even forfeited payments must fit the supported ledger. Never
            // credit a neutral or reserved owner through a player-slot alias.
            if slot >= self.material_slots || !owner.is_player() {
                return None;
            }
            if refundable {
                let sum = Fixed::from_bits(balance[slot].to_bits().checked_add(cost.to_bits())?);
                balance[slot] = self.store_caps.get(slot).copied().flatten().map_or(sum, |cap| sum.min(cap));
                self.refund = Some((owner, *balance));
            }
        }
        Some(())
    }
}
