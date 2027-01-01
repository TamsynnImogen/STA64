//! Per-game freighter and economy rules read from the unit data (`sta_content::freight`; read
//! from the executables and the Fleet Operations hooks, static):
//!
//! - Armada II family: a freighter carrying latinum has its speed capped at
//!   `(1 + (speedFractionCarryingLatinum - 1) x load / capacity)` times its speed, applied only
//!   when that cap is not negative and lower than the current one; the cap bounds warp too.
//!   Dying with latinum aboard, it explodes with its self-destruct explosion over a radius of
//!   `load x explosionUnitsPerLatinum` (`Sim::despawn_as`).
//! - Armada II family: a station's `<slot>ConversionRate` above zero banks an unloaded amount of
//!   that slot as `amount x rate` biomatter (the unloading step in `economy`).
//! - Fleet Operations: a destroyed unit costs its owner `destroyed<slot>Cost` of each resource and
//!   `destroyedCrewCost` crew at lethal damage (negative values refund); a pool never goes below
//!   zero.
//! - Fleet Operations Roots: a human player's stop order on a freighter whose
//!   `explosionUnitsPerLatinum` holds the engine's marker value sends it back to mining.

use super::*;

/// Upper bound of a refunded pool, so `Fixed` cannot overflow.
const POOL_LIMIT: i32 = 1_000_000_000;

impl Economy {
    /// `(load, capacity)` of a freighter that carries latinum, idle or working.
    fn latinum_load(&self, db: &ContentDb, units: &Entities, id: EntityId) -> Option<(Fixed, Fixed)> {
        let m = self.miners.get(id).filter(|m| usize::from(m.res) == sta_content::resources::LATINUM && m.cargo > Fixed::ZERO)?;
        let def = units.get(id)?.def;
        let capacity = capacity_for(db, def, m.res, cfg_of(db, def)?.capacity);
        Some((m.cargo, capacity))
    }

    /// Speed caps of the freighters carrying latinum, `(craft, (impulse, warp))` ascending, merged
    /// into `caps` (the nebula caps, ascending): each keeps the lower of the two. The engine lowers
    /// the craft's one speed cap, which bounds warp too, so a laden freighter whose fraction is
    /// under one cannot enter warp and drops out of it (read from the executable, static).
    pub(crate) fn merge_latinum_speed_caps(&self, db: &ContentDb, units: &Entities, caps: &mut Vec<(EntityId, (Fixed, Fixed))>) {
        for (id, _) in self.miners.iter() {
            let Some(rule) = units.get(id).and_then(|u| db.unit(u.def)).and_then(|d| d.latinum_freighter) else { continue };
            let Some((load, capacity)) = self.latinum_load(db, units, id) else { continue };
            let Some(u) = units.get(id).filter(|u| u.kind == EntityKind::Craft) else { continue };
            if capacity <= Fixed::ZERO {
                continue;
            }
            let factor = Fixed::ONE + (rule.speed_fraction - Fixed::ONE) * (load.min(capacity) / capacity);
            let i = caps.binary_search_by_key(&id, |c| c.0);
            let (impulse, warp) = match i {
                Ok(i) => caps[i].1,
                Err(_) => (u.stats.max_speed, u.stats.warp_speed),
            };
            let cap = factor * u.stats.max_speed;
            if cap < Fixed::ZERO || cap >= impulse {
                continue;
            }
            let row = (cap, warp.min(cap));
            match i {
                Ok(i) => caps[i].1 = row,
                Err(i) => caps.insert(i, (id, row)),
            }
        }
    }

    /// The radius a freighter dying now explodes over, when it carries latinum and its data says so.
    pub(crate) fn latinum_blast_radius(&self, db: &ContentDb, units: &Entities, id: EntityId) -> Option<Fixed> {
        let rule = units.get(id).and_then(|u| db.unit(u.def))?.latinum_freighter?;
        let (load, _) = self.latinum_load(db, units, id)?;
        let radius = load * rule.explosion_units;
        (radius > Fixed::ZERO).then_some(radius)
    }

    /// The bank credit of `amount` of `resource` unloaded at a station: `(slot, amount)`, converted
    /// to biomatter when the station's conversion rate for `resource` is above zero.
    pub(super) fn banked(db: &ContentDb, station: ContentKey, resource: u8, amount: Fixed) -> (u8, Fixed) {
        match db.unit(station).and_then(|d| d.freight_conversion).map(|rates| rates[usize::from(resource).min(RESOURCES - 1)]) {
            Some(rate) if rate > Fixed::ZERO => (sta_content::resources::BIOMATTER as u8, amount * rate),
            _ => (resource, amount),
        }
    }

    /// A destroyed unit's `destroyed*Cost` charged to `owner` (Fleet Operations hooks, static):
    /// each pool loses the cost, never below zero; a negative cost refunds, up to the team's maximum. The resource parts are
    /// scaled by the owner's cost factor: the match's unit cost modifier times a computer seat's
    /// cost handicap outside a scripted mission ([`crate::ai_handicap`]), that product rounded to
    /// single precision, each charge in single precision and not truncated; the crew is not
    /// scaled.
    pub(crate) fn charge_destroyed(&mut self, db: Option<&ContentDb>, owner: PlayerId, cost: &sta_content::DestroyedCost) {
        let limit = Fixed::from_int(POOL_LIMIT);
        let factor = self.amount_factor(owner);
        let stock = self.slot(owner);
        for (pool, &c) in stock.iter_mut().zip(&cost.resources) {
            let c = super::seat::scaled_amount(c, factor);
            *pool = (*pool - c).max(Fixed::ZERO).min(limit.max(*pool));
        }
        let paid = *stock;
        if let Some(db) = db {
            *self.slot(owner) = self.within_store(db, owner, paid);
        }
        if cost.crew > Fixed::ZERO {
            self.withdraw_crew(owner, cost.crew);
        } else if cost.crew < Fixed::ZERO
            && let Ok(i) = self.personnel.binary_search_by_key(&owner, |r| r.0)
            && let Some(held) = self.personnel[i].1
        {
            self.personnel[i].1 = Some((held - cost.crew).min(limit.max(held)));
        }
    }
}

impl crate::Sim {
    /// Fleet Operations Roots: every update, each idle freighter whose data carries the marker
    /// and whose seat no computer player runs is ordered to mine without a node: the craft
    /// controller's idle routine does it on every update in its stop state, so after a stop order,
    /// at the end of a move or once built (read from the Roots executable, static). A computer
    /// seat is the engine's AI team: a skirmish computer player or a mission's computer seat
    /// (STA64's AI and idle seats, [`crate::Sim::computer_seat`]; read from the executable,
    /// static), with the AI-team flag a mission script left on the seat deciding instead
    /// ([`crate::ai_team`]). Idle here:
    /// alive and finished, with no order STA64 keeps (course, move target, attack, scripted job,
    /// mining, repair, transport, decommission, rig work, wormhole passage). One with no node to
    /// mine waits where it is and looks again every update (`node_choice`).
    pub(crate) fn resume_mining_when_idle(&mut self) {
        let Some(db) = self.content.clone().filter(|db| FreighterRules::of(db.profile()).marked_freighters_resume_mining) else { return };
        let resume: Vec<(EntityId, PlayerId)> = self.units.iter().filter(|u| {
            u.kind == EntityKind::Craft
                && !self.computer_seat(u.owner)
                && db.unit(u.def).and_then(|d| d.latinum_freighter).is_some_and(|l| l.stop_resumes_mining)
                && !u.flags.contains(crate::view::UnitFlags::DYING)
                && u.progress.is_none_or(|p| p >= Fixed::ONE)
                && u.target.is_none()
                && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                && self.weapons.attack_of(u.id).is_none()
                && self.scripted.job(u.id).is_none()
                && !self.economy.is_mining(u.id)
                && self.repairs.yard_of(u.id).is_none()
                && !self.repairs.guided(u.id)
                && self.transports.target_of(u.id).is_none()
                && self.recycles.job_of(u.id).is_none()
                && !self.production.is_deploying(u.id)
                && !self.production.is_welding(u.id)
                && !self.wormhole_transit.in_transit(u.id)
        }).map(|u| (u.id, u.owner)).collect();
        for (id, owner) in resume {
            self.economy.order_mine(&db, &self.units, owner, &[id], EntityId::NONE);
        }
    }
}
