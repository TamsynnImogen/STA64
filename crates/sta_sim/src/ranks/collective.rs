//! Awards and advances for an opted-in owner. The shared state survives replacements.
use super::{ContentDb, EntityId, EntityKind, Fixed, PlayerId, RankProgress, Sim, SimEvent, eligible};
use sta_core::ContentKey;

impl RankProgress {
    /// Match the base and final class against the same synchronized technology
    /// state. Unranked products take the ordinary producer path unchanged.
    pub(crate) fn queue_class(&self, db: &ContentDb, owner: PlayerId, requested: ContentKey,
        allowed: impl Fn(ContentKey) -> bool) -> Option<ContentKey> {
        let Some(native) = db.unit(requested)?.rank.as_ref().filter(|rank| rank.level > 0) else { return Some(requested) };
        let chain = db.rank_family(requested)?;
        let level = self.collective.get(&owner).copied().unwrap_or_default().level;
        let index = usize::from(level).max(native.level as usize).min(chain.len()) - 1;
        let resolved = chain[index];
        (allowed(chain[0]) && (resolved == chain[0] || allowed(resolved))).then_some(resolved)
    }
}

impl Sim {
    /// The participating seat's collective level and unspent XP.
    pub fn collective_experience(&self, owner: PlayerId) -> Option<(u8, Fixed)> {
        self.content.as_ref()?.collective_xp_modifier(self.seat_race(owner)?)?;
        let state = self.ranks.collective.get(&owner).copied().unwrap_or_default();
        Some((state.level, state.pool))
    }

    /// Producer admission uses the owner's level and never downgrades an authored product.
    pub(crate) fn collective_product(&mut self, db: &ContentDb, builder: EntityId, requested: ContentKey) -> Option<ContentKey> {
        let unit = self.units.get(builder)?;
        if unit.kind != EntityKind::Station && !db.unit(unit.def).is_some_and(EntityKind::producer_def) { return Some(requested); }
        let owner = unit.owner;
        let Some(modifier) = self.seat_race(owner).and_then(|race| db.collective_xp_modifier(race)) else { return Some(requested) };
        if self.ranks.collective.get(&owner).is_some_and(|state| state.pool > Fixed::ZERO) {
            self.advance_collective_rank(db, owner, modifier);
        }
        self.ranks.queue_class(db, owner, requested, |key| crate::tech::build_allowed(db, self, builder, key))
    }

    pub(super) fn advance_collective_rank(&mut self, db: &ContentDb, owner: PlayerId, modifier: Fixed) {
        self.ranks.observe(db, &self.units);
        let Some(state) = self.ranks.collective.get_mut(&owner) else { return };
        while state.level < 64 && state.pool > Fixed::ZERO {
            let mut cost = 0i128;
            for unit in self.ranks.candidates.iter().filter_map(|&id| self.units.get(id)).filter(|unit| unit.owner == owner && eligible(unit)) {
                let Some(chain) = db.rank_family(unit.def) else { continue };
                let native = db.unit(unit.def).and_then(|def| def.rank.as_ref()).expect("validated rank").level as usize;
                let level = usize::from(state.level).max(native);
                if level < chain.len() {
                    let rule = db.unit(chain[level - 1]).and_then(|def| def.rank.as_ref()).and_then(|r| r.promotion.as_ref()).expect("validated promotion");
                    cost += i128::from(rule.required_xp.to_bits());
                }
            }
            // Scale in wide precision before the comparison. A threshold outside the
            // representable pool cannot be crossed.
            if cost == 0 { break; }
            let threshold = (cost.saturating_mul(i128::from(modifier.to_bits())) >> 32).max(1);
            if threshold > i128::from(state.pool.to_bits()) { break; }
            state.pool = state.pool - Fixed::from_bits(threshold as i64);
            state.level += 1;
        }
    }

    pub(super) fn step_collective_promotions(&mut self, db: &ContentDb) {
        if self.ranks.collective.is_empty() { return; }
        let owners: Vec<_> = self.ranks.collective.keys().copied().collect();
        for owner in owners {
            let Some(modifier) = self.seat_race(owner).and_then(|race| db.collective_xp_modifier(race)) else { continue };
            // A transfer, destruction or completion can change the next threshold between awards.
            self.advance_collective_rank(db, owner, modifier);
            let level = i32::from(self.ranks.collective[&owner].level);
            if level == 1 { continue; }
            let promotions: Vec<_> = self.ranks.candidates.iter().filter_map(|&id| self.units.get(id)).filter(|u| u.owner == owner && eligible(u)).filter_map(|unit| {
                let chain = db.rank_family(unit.def)?;
                let rank = db.unit(unit.def)?.rank.as_ref()?;
                (rank.level < level).then_some(())?;
                Some((unit.id, *chain.get(rank.level as usize)?, rank.promotion.as_ref()?))
            }).collect();
            // Snapshot candidates before replacement so each catches up at most once this tick.
            for (id, key, rule) in promotions {
                if let Some(new) = self.promote_vessel(db, id, key) {
                    self.apply_promotion_stock(owner, rule);
                    self.events.push(SimEvent::RankPromoted { id: new, owner });
                }
            }
        }
    }
}
