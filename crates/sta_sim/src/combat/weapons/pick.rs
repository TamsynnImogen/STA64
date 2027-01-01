//! Whom a mount fires at: the ordered target, the guarded one, or the unit's own pick.

use super::*;

/// Whether `t` is within the longest regular weapon range of `u`, or a node of such a weapon reaches it (Armada I).
pub(super) fn guns_reach(db: &ContentDb, u: &Entity, t: &Entity) -> bool {
    db.unit(u.def).and_then(|d| crate::movement::approach::attack_range(db, d)).is_some_and(|r| flat(u.pos, t.pos).1 <= r)
        || super::fire_node::a_node_reaches(db, u, t, false) == Some(true)
}

impl Weapons {
    pub(super) fn guard_target(&self, id: EntityId) -> Option<EntityId> {
        self.guard_fire.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.guard_fire[i].1)
    }

    /// The order's target the regular weapons of `id` fire at: its attack order's, else the
    /// target its held commanded special gives them, unless the unit holds its fire
    /// (`Opportunity::No`; STA64's choice, not traced in the original).
    ///
    /// After a beneficial special the attack order's target may be replaced
    /// ([`Weapons::beneficial_pick`]); the replacement is fired at only while opportunity fire
    /// is allowed. The same holds for the enemy an attack without a target took (`Weapons::unordered`).
    pub(super) fn ordered_target(&self, id: EntityId, opportunity: Opportunity) -> Option<EntityId> {
        if opportunity == Opportunity::No && self.unordered.binary_search(&id).is_ok() {
            return None;
        }
        if let Some(&t) = self.attack.get(id) {
            return match self.beneficial_pick(id) {
                None => Some(t),
                Some(pick) => pick.filter(|_| opportunity != Opportunity::No),
            };
        }
        if opportunity == Opportunity::No {
            return None;
        }
        self.special_fire.binary_search_by_key(&id, |r| r.0).ok().map(|i| self.special_fire[i].1)
    }

    /// Whether `u` is the fire target of `t`: its ordered target or the one it holds, within
    /// its reach or that of one of its nodes (Armada I).
    pub(super) fn fires_at(&self, db: &ContentDb, t: &Entity, u: &Entity, alerts: &crate::alert::Alerts) -> bool {
        (self.attack.get(t.id) == Some(&u.id) || alerts.aim_of(t.id) == Some(u.id))
            && guns_reach(db, t, u)
    }

    /// The target a mount of `u` shoots at, if any: the ordered one when it
    /// can be hit, else (when `opportunity`, the alert gate) the nearest enemy that can.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick<'a>(
        &self,
        db: &ContentDb,
        u: &Entity,
        range: Fixed,
        arc: ArcGate,
        // Whether the weapon reaches the target, and a node of the mount can fire at it (`fire_node`).
        clear: &dyn Fn(&Entity) -> bool,
        lists: &mut crate::combat::target_lists::TargetLists<'a>,
        seen: Option<&[EntityId]>,
        derelicts: super::targeting::Derelicts<'_>,
        (opportunity, alerts): (Opportunity, &crate::alert::Alerts),
        masked: Option<&sta_content::WeaponDef>,
        primary_only: bool,
        // `(reach, best)` of an earlier mount of `u` this tick: the best-scoring candidate
        // depends on the unit and the reach only, not on the mount.
        scored: &mut Option<(Fixed, Option<EntityId>)>,
    ) -> Option<&'a Entity> {
        let (units, teams, perception) = (lists.units, lists.teams, lists.perception);
        // A cloaked unit is only a target for mutual allies (SIM-63).
        let unseen = |t: &Entity| seen.is_none() && t.flags.contains(UnitFlags::CLOAKED) && !teams.confirmed_ally(t.owner, u.owner);
        // A craft fires its regular weapons at the target of its attack order whoever owns it or seems to,
        // without the `targetAllied...` keys (read from the executable, static; an own ship measured in stock
        // Armada II). A freighter has no such fire: its Mine attack keeps the keys.
        let freighter = db.unit(u.def).is_some_and(|d| d.miner);
        let commanded = |t: &Entity| self.attack.get(u.id) == Some(&t.id) && !freighter;
        // SIM-73 `weapon_target_masks` (off by default): what this weapon may be fired at.
        let allowed = |t: &Entity| {
            masked.is_none_or(|w| {
                let perceived = perception.get(t.id).copied().unwrap_or(t.owner);
                let (me, them) = (Side::of(u, u.owner), Side::of(t, perceived));
                let stance = if teams.units_enemy(me, them) {
                    super::hit_roll::Stance::Enemy
                } else if teams.units_ally(me, them) && !commanded(t) {
                    super::hit_roll::Stance::Ally
                } else {
                    super::hit_roll::Stance::Neutral
                };
                super::hit_roll::can_target(db, w, u, t, stance)
            })
        };
        // Under the population rules no weapon fires at an unowned planet, also on an attack
        // order (measured, stock Armada II 1.1, with a mission-script order; a player's click
        // was not measured).
        let unowned_planet = |t: &Entity| {
            t.owner == crate::world::NEUTRAL && db.rules().population().is_some() && db.unit(t.def).is_some_and(|d| d.planet_role.is_some())
        };
        let hittable = |t: &Entity| {
            t.id != u.id
                && allowed(t)
                && !unowned_planet(t)
                && seen.is_none_or(|ids| ids.binary_search(&t.id).is_ok())
                && !unseen(t)
                && !self.screened(u.id, t.id)
                && t.hull[1] > Fixed::ZERO
                && !t.flags.contains(UnitFlags::DYING)
                && arc.allows(u, t.pos)
                && clear(t)
        };
        // Armada II family: no regular fire at a target marked invalid for the unit's team, the
        // guard's and the ordered target included (read from the executable, static).
        let invalid = |t: &Entity| self.invalid_for(t.id, u.owner);
        if let Some(t) = self.guard_target(u.id).and_then(|t| units.get(t)).filter(|t| hittable(t) && !invalid(t)) {
            return Some(t);
        }
        if let Some(t) = self.ordered_target(u.id, opportunity).and_then(|t| units.get(t)) {
            if invalid(t) {
                return None;
            }
            // SIM-36: on Roots a weapon that cannot reach the ordered target
            // fires at another enemy in range (measured; stock does not). A freighter on its Mine attack
            // never does: its controller fires no regular weapon by itself (read from the executable, static).
            if hittable(t) || primary_only || freighter || !db.features().attack_opportunity_fire {
                return hittable(t).then_some(t);
            }
        }
        let ordered = self.ordered_target(u.id, opportunity);
        if !teams.is_seat(u.owner) || opportunity == Opportunity::No {
            return None;
        }
        // Armada I yellow (and a cloaked red) returns fire only.
        let returns = |t: &Entity| opportunity != Opportunity::Attackers || self.fires_at(db, t, u, alerts);
        // With the owner's list of enemies: `targeting::candidate`.
        let may_pick = |t: &Entity| {
            super::targeting::unit_may_pick(db, u, t, teams, perception, derelicts) && !db.unit(t.def).is_some_and(|d| d.invalid_as_target)
        };
        // SIM-36 `target_score`: one target per craft, the best-scoring enemy
        // within its longest regular weapon range; this weapon fires at it
        // when it can (see `targeting`). Armada II family: the best-scoring enemy within the
        // scan radius, kept even out of reach, so a better target just out of reach holds fire
        // while a worse one sits in reach (read from the executable, static; not measured).
        if let Some(def) = db.unit(u.def).filter(|d| db.unit_features(d).target_score) {
            let reach = crate::movement::approach::attack_range(db, def).unwrap_or(range);
            let looks = IdleFire::of(db.profile());
            let (reach, fire) = match looks {
                IdleFire::WithinScanRadius => (super::targeting::scan_radius(def, reach), false),
                IdleFire::WithinWeaponRange => (reach, true),
            };
            let best = match *scored {
                Some((r, best)) if r == reach => best.and_then(|id| units.get(id)),
                _ => {
                    // A planet in the way does not count here: the best one is held, and the shot waits
                    // for a clear line (`clear`; Armada II family, read from the executable, static).
                    // The ordered target stays a candidate there (Roots, closing on it out of
                    // reach): when it scores best, the fire is held (read from the executable,
                    // static). Armada I and Native leave it out.
                    let left_out = |t: &Entity| looks == IdleFire::WithinWeaponRange && Some(t.id) == ordered;
                    let candidates = lists.enemies(u.owner, seen).iter().copied().filter(|t| {
                        (fire || super::targeting::in_scan_reach(db, u, t, reach))
                            && !left_out(t)
                            && may_pick(t)
                            && !self.screened(u.id, t.id)
                            && returns(t)
                            && !invalid(t)
                    });
                    let best = if fire {
                        // Armada I: one that fires at the unit from beyond that range is answered by a node that reaches it.
                        let answers = |t: &Entity| self.fires_at(db, t, u, alerts) && super::fire_node::a_node_reaches(db, u, t, false) == Some(true);
                        super::targeting::best_of(db, u, candidates.filter(|t| in_fire_reach(db, u, t, reach) || answers(t)))
                    } else {
                        super::targeting::best(db, u, reach, candidates)
                    };
                    *scored = Some((reach, best.map(|t| t.id)));
                    best
                }
            };
            return best.filter(|t| hittable(t));
        }
        let mut best: Option<(Fixed, &Entity)> = None;
        for &t in lists.enemies(u.owner, seen) {
            if !may_pick(t) || !hittable(t) || !returns(t) || invalid(t) {
                continue;
            }
            let d = flat(u.pos, t.pos).1;
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, t));
            }
        }
        best.map(|b| b.1)
    }
}
