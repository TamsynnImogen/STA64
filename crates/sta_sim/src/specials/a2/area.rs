//! Area launchers: whom one shot around the launcher or the target takes.

use super::*;

/// Does this special look for its targets around its caster by `hitCondition`? One that needs a target does too,
/// where the click only starts it ([`super::rules::area_launcher_searches_itself`]).
pub(super) fn area_search(db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef) -> bool {
    w.area_launcher && match rule.target {
        A2Target::Immediate => true,
        A2Target::Entity => super::rules::area_launcher_searches_itself(db.profile()),
        A2Target::Point => false,
    }
}

impl Sim {
    /// Whom an area launcher on `caster` hits: up to `maxTargets` in its range, nearest first, by its `hitCondition`;
    /// `validTargets` counts for each of them (the area missile measured in Roots; the rest read from the hooks, static).
    pub(super) fn area_launcher_targets(&self, db: &ContentDb, w: &WeaponDef, rule: A2SpecialDef, caster: &Entity) -> Vec<EntityId> {
        let dip = Diplomacy::new(&self.players, &self.relations);
        let mut targets: Vec<_> = self.units.iter()
            .filter(|t| {
                let relation = dip.view(caster.owner, t.owner);
                let condition = hit_condition(db, w, rule.hit_condition, relation, t);
                t.id != caster.id
                    && condition != Condition::Skip
                    && special_in_reach(db, caster, t, w.range)
                    && judged(db, w, rule, caster, t, relation, Some(condition), false)
                    && !passes_over(db.profile(), w, rule.hit_condition, relation, self.specials.cloak_state(t.id), self.marked_for(caster, t))
                    && crate::combat::hit_roll::valid_target(db, w, t)
            })
            .map(|t| (flat(caster.pos, t.pos).1, t.id))
            .collect();
        targets.sort_unstable();
        targets.into_iter().take(rule.max_targets as usize).map(|(_, id)| id).collect()
    }
}
