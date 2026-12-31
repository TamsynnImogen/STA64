//! SIM-19: guarded ownership edits through the shared simulation.
//!
//! Station queues have checked cleanup, including a paid active head.
//! Rig cleanup and typed planet roles share the same transaction. Direct
//! unfinished-child transfer remains unsupported; see OWNERSHIP_TRANSFER.md.

use sta_core::{EntityId, Fixed, PlayerId};

use crate::Sim;
use crate::production::rules::LostJobs;
use crate::view::UnitFlags;
use crate::world::{EntityKind, NEUTRAL};

fn unit_team_change(from: Option<sta_core::TeamId>, to: Option<sta_core::TeamId>) -> bool {
    // A seat unknown to the setup (neutral, script) counts as a team of its own.
    from.is_none() || to.is_none() || from != to
}

impl Sim {
    pub(crate) fn communications_peers(&self, from: PlayerId, to: PlayerId) -> bool {
        from != to && from.is_player() && to.is_player()
            && !self.victory.is_eliminated(to)
            && self.players.iter().any(|&(id, _)| id == from)
            && self.players.iter().any(|&(id, _)| id == to)
    }

    fn gift_recipient(&self, from: PlayerId, to: PlayerId) -> bool {
        self.communications_peers(from, to)
            && self.content.as_deref().is_some_and(|db| db.profile().has_fo_hook())
            && crate::relations::Diplomacy::new(&self.players, &self.relations).confirmed_ally(from, to)
    }

    pub(crate) fn gift_units(&mut self, from: PlayerId, to: PlayerId, ids: &[EntityId]) -> bool {
        let Some(db) = self.content.clone() else { return false; };
        let armada_one = db.profile() == sta_content::Profile::Sta1Classic;
        if armada_one {
            let diplomacy = crate::relations::Diplomacy::new(&self.players, &self.relations);
            if !self.communications_peers(from, to) || self.victory.is_eliminated(from)
                || diplomacy.confirmed(from, to) == crate::view::Relation::Enemy
            {
                return false;
            }
        } else if !self.gift_recipient(from, to) {
            return false;
        }
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let mut accepted = false;
        for id in ids {
            let Some(unit) = self.units.get(id).filter(|u| u.owner == from && !u.is_unfinished()) else { continue };
            let Some(def) = db.unit(unit.def) else { continue };
            if armada_one {
                // Armada I gives completed craft or facilities, excluding
                // starbases. A construction rig can establish a recipient
                // who has neither a rig nor a starbase yet.
                if def.is_starbase || def.class.0 == "constructionrig" && self.units.iter().any(|u| {
                    !u.is_unfinished() && u.hull[0] > Fixed::ZERO && !u.flags.contains(UnitFlags::DYING)
                        && self.perceived_owner(u.id) == Some(to)
                        && db.unit(u.def).is_some_and(|d| d.is_starbase || d.class.0 == "constructionrig")
                }) {
                    continue;
                }
            } else if !def.fleet_policy.gift_allowed.unwrap_or(unit.kind == EntityKind::Craft && !EntityKind::producer_def(def))
                || self.specials.stasis(id, self.clock)
                || !crate::tech::gift_allowed(&db, self, to, def)
            {
                continue;
            }
            let ordinary_identity = self.perceived_owner(id) == Some(from);
            if self.transfer_owner(PlayerId::BENCH, id, to) {
                if armada_one || ordinary_identity { self.set_perceived_owner(id, to); }
                accepted = true;
            }
        }
        accepted
    }

    pub(crate) fn gift_resource(&mut self, from: PlayerId, to: PlayerId, slot: u8, amount: Fixed) -> bool {
        if self.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            return self.gift_a1_resource(from, to, slot, amount);
        }
        if !self.gift_recipient(from, to) || amount <= Fixed::ZERO
            || !self.content.as_deref().is_some_and(|db| db.allows_resource_gift(self.seat_race(from).unwrap_or(""), slot))
        {
            return false;
        }
        let balances = if slot == 4 {
            self.economy.crew_of(from).zip(self.economy.crew_of(to))
        } else {
            let slot = usize::from(slot);
            self.economy.stock_of(from).get(slot).copied().zip(self.economy.stock_of(to).get(slot).copied())
        };
        let Some((source, destination)) = balances.filter(|(source, _)| *source >= amount) else { return false; };
        let Some(received) = destination.to_bits().checked_add(amount.to_bits()).map(Fixed::from_bits) else { return false; };
        if slot == 4 {
            self.economy.edit_team_crew(from, source - amount);
            self.economy.edit_team_crew(to, received);
        } else {
            let slot = usize::from(slot);
            let mut give: [Fixed; crate::economy::RESOURCES] = self.economy.stock_of(from).try_into().expect("fixed stock slots");
            let mut take: [Fixed; crate::economy::RESOURCES] = self.economy.stock_of(to).try_into().expect("fixed stock slots");
            give[slot] = source - amount;
            take[slot] = received;
            // What does not fit into the other team's store is lost.
            if let Some(db) = self.content.as_deref() {
                take = self.economy.within_store(db, to, take);
            }
            self.economy.set_stock(from, give);
            self.economy.set_stock(to, take);
        }
        true
    }

    /// Armada I accepts dilithium and crew gifts between seats with any
    /// diplomatic stance. The requested integer amount is limited by the
    /// sender's live stock. Both banks apply their live capacities (read
    /// from the executable, static).
    fn gift_a1_resource(&mut self, from: PlayerId, to: PlayerId, slot: u8, amount: Fixed) -> bool {
        if !self.communications_peers(from, to) || self.victory.is_eliminated(from) || amount <= Fixed::ZERO {
            return false;
        }
        let requested = Fixed::from_int((amount.to_bits() >> 32) as i32);
        match slot {
            0 => {
                let given = requested.min(self.economy.stock_of(from)[sta_content::resources::DILITHIUM]);
                if given <= Fixed::ZERO { return false; }
                let db = self.content.as_deref();
                self.economy.credit_stock(db, from, slot, -given);
                self.economy.credit_stock(db, to, slot, given);
            }
            4 => {
                let Some((source, destination)) = self.economy.crew_of(from).zip(self.economy.crew_of(to)) else { return false; };
                let given = requested.min(source);
                if given <= Fixed::ZERO { return false; }
                let max = Fixed::from_int(1_000_000_000);
                let from_cap = self.crew_capacity(from).unwrap_or(max);
                let to_cap = self.crew_capacity(to).unwrap_or(max);
                let received = Fixed::from_bits(destination.to_bits().saturating_add(given.to_bits())).min(to_cap);
                self.economy.edit_team_crew(from, (source - given).min(from_cap));
                self.economy.edit_team_crew(to, received);
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn transfer_owner(&mut self, from: PlayerId, id: EntityId, to: PlayerId) -> bool {
        if from != PlayerId::SCRIPT && from != PlayerId::BENCH {
            return false;
        }
        let destination = to == NEUTRAL
            || (to.is_player() && (self.players.is_empty() || self.players.iter().any(|&(p, _)| p == to)));
        if !destination || self.victory.is_eliminated(to) {
            return false;
        }
        let Some(unit) = self.units.get(id) else {
            return false;
        };
        let previous_owner = unit.owner;
        let perceived = self.perceived_owner(id).expect("validated live unit");
        if !crate::perception::representable(perceived) {
            return false;
        }
        let def = self.content.as_deref().and_then(|db| db.unit(unit.def));
        let planet = def.is_some_and(|d| d.planet_role.is_some());
        let background = def.is_some_and(|d| d.planet_role == Some(sta_content::PlanetRole::Background));
        if (!planet && !matches!(unit.kind, EntityKind::Craft | EntityKind::Station))
            || (unit.hull[0] <= Fixed::ZERO && !(background && unit.hull == [Fixed::ZERO; 2]))
            || unit.flags.contains(UnitFlags::DYING)
            || unit.progress.is_some()
            || (!planet && def.is_some_and(|def| def.resource.is_some()))
        {
            return false;
        }
        let Some(production) =
            self.production
                .prepare_transfer(self.content.as_deref(), &self.economy, &self.units, id, unit)
        else {
            return false;
        };

        // All rejection checks precede cleanup, including same-owner requests.
        // Consume the checked production plan; ordinary Stop/cancel has a separate
        // refund contract, particularly for deferred active production.
        let children = self.production.finish_transfer(&mut self.economy, production);
        for child in children {
            self.despawn_removed(child);
        }
        self.weapons.stop_attack(&self.units, from, &[id]);
        self.economy.cancel(self.content.as_deref(), &self.units, from, &[id]);
        self.movement.clear(id);
        self.leave_group(id);
        self.production.clear_builder_rally(id);
        if perceived == to {
            self.perception.remove(id);
        } else {
            self.perception.insert(id, perceived);
        }
        let team_of = |p: PlayerId| self.players.iter().find(|(q, _)| *q == p).map(|(_, t)| *t);
        let new_team = unit_team_change(team_of(previous_owner), team_of(to));
        let unit = self.units.get_mut(id).expect("validated live unit");
        unit.target = None;
        unit.owner = to;
        self.ferengi.remove(id);
        if let Some(db) = self.content.as_deref() {
            self.ferengi.register(db, unit);
        }
        self.part_with_old_side(id, to);
        // An ownership change clears the special-forces flag (SIM-58; read from the executable, static), and the
        // craft's scripted order goes with its old owner's.
        self.clear_scripted(PlayerId::SCRIPT, &[id]);
        self.switches.edit(id, |s| s.special_forces = false);
        if previous_owner != to {
            if !planet && self.content.as_deref().is_some_and(sta_content::ContentDb::has_owner_variants)
                && self.seat_race(previous_owner) != self.seat_race(to)
            {
                self.owner_changes.push(id);
            }
            self.production.clear_officer_upgrades(id);
            self.reset_impulse(id);
            self.alerts.clear_hit(id);
        }
        if new_team && !self.team_changes.contains(&id) {
            self.team_changes.push(id);
        }
        true
    }

    /// Whether the paid jobs of `producer` are refunded in the case `rule` is about.
    pub(crate) fn gives_jobs_back(&self, producer: EntityId, rule: fn(sta_content::Profile) -> LostJobs) -> bool {
        let Some(db) = self.content.as_deref() else { return true };
        let class = self.units.get(producer).and_then(|unit| db.unit(unit.def));
        class.is_none_or(|class| rule(db.profile()).gives_back(db.unit_features(class).pay_on_queue))
    }

    /// The unit left its side for `to`: its pods go with it (but those that outlive a station), and both leave the old
    /// side's business.
    pub(crate) fn part_with_old_side(&mut self, id: EntityId, to: PlayerId) {
        self.leave_old_side(id);
        for pod in self.production.transfer_research_pods(self.content.as_deref(), &mut self.units, id, to) {
            self.leave_old_side(pod);
            self.settle_perceived_owner(pod);
        }
    }

    /// Ends what ties a unit to others of the side it leaves: docks, trade routes, resupply, repairs,
    /// recycling, crew transports, recrewing, colonizing and what it carries through a gate. A saved match is refused where one of them joins
    /// two sides.
    fn leave_old_side(&mut self, id: EntityId) {
        self.weapons.ammunition.forget_markers(id);
        self.watchdog.forget_enemy(id);
        self.economy.remove_docks(id);
        self.economy.remove_trade_entity(&mut self.units, id);
        self.transports.end(id);
        self.recrew.remove(id);
        self.repairs.remove_entity(id);
        self.recycles.remove_entity(id);
        self.colonies_craft_transferred(id);
        // The order it carried to a gate was its old side's, and so is the ward it waits for beyond one.
        self.wormhole_transit.drop_post(id);
        self.wormhole_transit.ahead.remove(&id);
    }

    /// A2FOODFVariants only exchanges live vessel classes of the same
    /// kind. A texture-only suffix, a mine or a planet cannot trigger it.
    pub(crate) fn owner_class(&self, db: &sta_content::ContentDb, key: sta_core::ContentKey, owner: PlayerId) -> sta_core::ContentKey {
        if !db.has_owner_variants() { return key; }
        let Some(race) = self.seat_race(owner) else { return key };
        let target = db.owner_variant(key, race);
        if target == key { return key; }
        let vessel = |k| db.unit(k)
            .filter(|d| d.planet_role.is_none() && d.resource.is_none() && d.a1_officer_upgrade_gain.is_none())
            .map(EntityKind::of_def)
            .filter(|kind| matches!(kind, EntityKind::Craft | EntityKind::Station));
        if vessel(key).is_some_and(|kind| Some(kind) == vessel(target)) { target } else { key }
    }

    /// Boarding updates race and perceived owner after transfer. Wait for
    /// the whole transaction so a second handover still sees the old id.
    pub(crate) fn resolve_owner_changes(&mut self) {
        if self.owner_changes.is_empty() { return; }
        let db = self.content.clone().expect("only queued for mounted variants");
        let mut changes = std::mem::take(&mut self.owner_changes);
        for id in changes.drain(..) {
            let Some(unit) = self.units.get(id) else { continue };
            if unit.hull[0] <= Fixed::ZERO || unit.flags.contains(UnitFlags::DYING) || unit.progress.is_some()
                || self.specials.temporarily_controlled_by(unit, self.clock).is_some()
            {
                continue;
            }
            let key = self.owner_class(&db, unit.def, unit.owner);
            if unit.def == key { continue; }
            // Seen as neutral only for its flight (`warp_in`), which ends with this craft: the successor stays
            // with the side it was given to. The extension builds a new craft and copies no flight (read from
            // its source); that none goes over with the references to the craft is inferred.
            let flying = self.warp_ins.contains(id) && self.perception.get(id) == Some(&NEUTRAL);
            if flying {
                self.perception.remove(id);
            }
            if let Some(new) = self.swap_owner_class(&db, id, key) {
                if flying {
                    self.register_fleet_perception(new);
                }
                for pending in &mut self.team_changes {
                    if *pending == id { *pending = new; }
                }
            }
        }
        self.owner_changes = changes;
    }

    /// SIM-29: after a completed change of team, every special of the unit
    /// whose weapon says `activateOnTeamChange = 1` is engaged for the final
    /// owner on this tick's weapon pass, under the weapon's own rules (energy
    /// cost for a cloak; a refused one is dropped).
    /// Needs `Features::team_change_weapons`. A cloak is engaged (never
    /// toggled off), a point-defence weapon switched on if it is off. Same-team
    /// handovers and units handed to the neutral owner activate nothing (a unit going from the neutral owner to a player counts as a team change); the engine's alliance-only
    /// and race-only changes have no counterpart here.
    pub(crate) fn activate_team_change_weapons(&mut self, db: &sta_content::ContentDb) {
        for id in std::mem::take(&mut self.team_changes) {
            let Some(unit) = self.units.get(id).filter(|u| u.owner.is_player() && u.hull[0] > Fixed::ZERO) else { continue };
            let owner = unit.owner;
            let Some(def) = db.unit(unit.def) else { continue };
            let wanted: Vec<(usize, usize, crate::specials::SpecialKind)> = crate::specials::specials_indexed(db, def)
                .enumerate()
                .filter(|(_, (_, _, w))| w.activate_on_team_change && db.weapon_features(w).team_change_weapons)
                .map(|(slot, (i, kind, _))| (slot, i, kind))
                .collect();
            for (slot, i, kind) in wanted {
                match kind {
                    crate::specials::SpecialKind::Cloak => {
                        self.engage_cloak(db, owner, id);
                    }
                    crate::specials::SpecialKind::PointDefence if !self.weapons.pd_is_on(id, i) => {
                        let (tick, units) = (self.clock, &self.units);
                        self.weapons.order_special(tick, db, units, &mut self.specials, &mut self.rng, &mut self.events, owner, &[id], slot as u8);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Planet contribution only, not total team crew capacity or crew stock.
    /// Derived from immutable definitions and current owners, so repeated swaps
    /// cannot double-credit it and snapshots need no mutable accumulator.
    pub fn planet_crew_capacity(&self, player: PlayerId) -> i64 {
        if !player.is_player() {
            return 0;
        }
        let Some(db) = self.content.as_deref() else { return 0 };
        self.units
            .iter()
            .filter(|u| u.owner == player)
            .filter_map(|u| db.unit(u.def))
            .filter(|d| d.planet_role == Some(sta_content::PlanetRole::Producer))
            .map(|d| i64::from(d.planet_crew_gain))
            .sum()
    }
}

#[cfg(test)]
#[path = "ownership_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ownership_queue_tests.rs"]
mod queue_tests;

#[cfg(test)]
#[path = "ownership_completion_tests.rs"]
mod completion_tests;

#[cfg(test)]
#[path = "ownership_team_change_tests.rs"]
mod team_change_tests;
