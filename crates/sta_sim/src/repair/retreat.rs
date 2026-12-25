//! AI-controlled craft retreat-to-repair (engine rule; read from the executables and hooks, static).
//!
//! - While attacking: an AI-controlled craft retreats to a shipyard if hit by an enemy within the
//!   last second and its health measure is below the race's `retreatStrength`, or otherwise if its
//!   crew share is below the race's `crewRetreatRatio` (for classes with a positive crew cost) and
//!   its team's crew stock exceeds the minimum reserve.
//! - While idle ([`Retreats::WhileAttackingOrIdle`]): the same check without the
//!   recent-hit requirement, using the race's `crewRedStatus` in place of `crewRetreatRatio`.
//!   Not in missions, and not while the craft's own idle pick holds a target, unless it is at green alert.
//! - Measure: the shield or hull ratio ([`RetreatMeasure`]).
//! - While the shield generator is off, where the game keeps the points ([`DownedShieldRules`]), the measure is
//!   instead the shield points recorded when an effect or a script switched it off, or -1 when it was lost to
//!   damage ([`super::downed_shields`]): below the threshold then unless shields were left.
//! - Fallback (`warps_to_base_without_yard` in [`RetreatRules`]): if no eligible repair yard is available (or
//!   `canShipyardRepair = 0`), the craft warps to an open spot at its computer player's current base
//!   site ([`Sim::computer_base_site`]). A side that has founded no base has no fallback: the craft
//!   fights on. Losing the base's stations does not clear the site.
//! - Skips starbases, special-forces craft, craft with a live scripted job (interim),
//!   immobile/dying/unfinished craft, and craft already queued for repair. Armada I applies to
//!   AI-owned craft only until bench-confirmed.

use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::rules::{DownedShieldRules, RetreatMeasure, RetreatRules, Retreats};
use crate::command::{AlertState, Order};
use crate::view::UnitFlags;
use crate::world::{Entity, EntityKind};
use crate::Sim;

/// Enemy hit recency window (1.0 s) for the attacking shield/hull branch (read from the executables, static).
const UNDER_ATTACK_TICKS: u64 = TICK_HZ as u64;

/// Maximum-shield floor (0.01) below which the shield ratio reads as zero (read from the executables, static).
const MIN_SHIELD_MAX: Fixed = Fixed::from_bits(((1i64 << 32) + 50) / 100);

/// Minimum team crew pool required to trigger a crew-ratio retreat (read from the executables, static).
const CREW_POOL_MIN: Fixed = Fixed::from_int(100);

/// Default `crewRedStatus` (0.25) when the race ODF omits it (read from the executables, static).
const DEFAULT_CREW_RED: Fixed = Fixed::from_bits(1 << 30);

/// Within this of its open spot a craft counts as arrived and is not sent again. Accepted difference
/// (docs/DIFFERENCES.md): the original has no such margin and counts the craft itself as an obstacle, so by its code
/// a parked craft still below the threshold keeps moving from spot to spot (read from the executable and the hooks,
/// static; not measured).
const RALLY_ARRIVED_RANGE: Fixed = Fixed::from_int(200);

/// Within this of the base site a craft looks for its spot once a second, each on its own tick: a craft parked beside a
/// crowded base would otherwise search on every tick for as long as it is damaged. STA64's own.
const NEAR_BASE: Fixed = Fixed::from_int(2000);

fn fixed_ratio(num: Fixed, den: Fixed) -> Fixed {
    if den <= Fixed::ZERO {
        return Fixed::ZERO;
    }
    let bits = (i128::from(num.to_bits()) << 32) / i128::from(den.to_bits());
    Fixed::from_bits(bits.clamp(0, i128::from(i64::MAX)) as i64)
}

fn shield_ratio(u: &Entity) -> Fixed {
    if u.shields.max < MIN_SHIELD_MAX {
        return Fixed::ZERO;
    }
    if u.shields.directional {
        let caps = u.shields.caps();
        let max_sum: i128 = caps.iter().map(|c| i128::from(c.to_bits())).sum();
        if max_sum <= 0 {
            return Fixed::ZERO;
        }
        let now_sum: i128 = u.shields.now.iter().map(|n| i128::from(n.to_bits())).sum();
        Fixed::from_bits(((now_sum << 32) / max_sum).clamp(0, i128::from(i64::MAX)) as i64)
    } else {
        fixed_ratio(u.shields.now[0], u.shields.max)
    }
}

fn hull_ratio(u: &Entity) -> Fixed {
    fixed_ratio(u.hull[0], u.hull[1])
}

impl Sim {
    /// Whether the craft of `seat` retreat by themselves: a computer player's, unless a mission script wrote the
    /// seat's AI-team flag, which then decides ([`crate::ai_team`]).
    pub(super) fn retreat_seat(&self, seat: PlayerId) -> bool {
        self.script_ai_team(seat).unwrap_or_else(|| self.ai_seats.contains(&seat))
    }

    /// The open spot at its side's current base the craft `id` falls back to: `None` without a base, and for a craft
    /// that is there already. The craft itself blocks no spot, so a parked one stays.
    fn fallback_spot(&self, db: &sta_content::ContentDb, id: EntityId) -> Option<Vec3> {
        let u = self.units.get(id)?;
        let site = self.computer_base_site(u.owner)?;
        let arrived = |at| crate::combat::weapons::flat(u.pos, at).1 <= RALLY_ARRIVED_RANGE;
        // At the site itself no search is needed.
        if arrived(site) {
            return None;
        }
        let due = (self.clock + u64::from(id.0)).is_multiple_of(u64::from(TICK_HZ));
        if !due && crate::combat::weapons::flat(u.pos, site).1 <= NEAR_BASE {
            return None;
        }
        Some(self.open_spot(db, u.def, id, site)).filter(|&to| !arrived(to))
    }

    /// Evaluate AI-controlled craft for automatic retreat to repair (or FO fallback warp).
    pub(crate) fn step_ai_retreat(&mut self) {
        self.step_downed_shields();
        if self.ai_seats.is_empty() && self.ai_team.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let rules = RetreatRules::of(db.profile());
        if rules.retreats == Retreats::Never {
            return;
        }
        let keeps_downed_shields = DownedShieldRules::of(db.profile()).keeps_points;

        let mut retreaters: Vec<(PlayerId, EntityId, bool)> = Vec::new();
        for u in self.units.iter() {
            if u.kind != EntityKind::Craft
                || u.hull[0] <= Fixed::ZERO
                || u.flags.contains(UnitFlags::DYING)
                || u.is_unfinished()
                || !u.mobile()
                || !self.retreat_seat(u.owner)
                || self.repairs.yard_of(u.id).is_some()
                || self.switches.get(u.id).special_forces
                || self.scripted.job(u.id).is_some()
            {
                continue;
            }
            let Some(def) = db.unit(u.def) else { continue };
            if def.is_starbase {
                continue;
            }
            let attacking = self.weapons.attack_of(u.id).is_some();
            let idle = !attacking
                && u.target.is_none()
                && self.scripted.job(u.id).is_none()
                && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                && !self.production.is_deploying(u.id)
                && !self.production.is_welding(u.id)
                && !self.economy.is_mining(u.id);
            if !attacking && !(idle && rules.retreats == Retreats::WhileAttackingOrIdle && !self.scripted_mission) {
                continue;
            }

            let race = self.unit_race(u.id).unwrap_or("");
            let boarding = db.rules().race_boarding(race);
            let retreat_strength = boarding.retreat_strength;
            let crew_thr = if attacking {
                boarding.crew_retreat_ratio
            } else {
                db.rules().race_repair_of(race).and_then(|r| r.crew_red_status).unwrap_or(DEFAULT_CREW_RED)
            };

            let downed = if keeps_downed_shields { self.downed_shield_measure(u.id) } else { None };
            let measure = downed.unwrap_or_else(|| if rules.measured_by == RetreatMeasure::LargerPool && u.shields.max <= u.hull[1] {
                hull_ratio(u)
            } else {
                shield_ratio(u)
            });
            let under_attack = self.alerts.since_hit(u.id, self.clock).is_some_and(|age| age < UNDER_ATTACK_TICKS);
            let shield_trigger = measure < retreat_strength && (!attacking || under_attack);

            let crew_trigger = if shield_trigger {
                false
            } else {
                let crew_ratio = if def.crew <= Fixed::ZERO {
                    Fixed::ONE
                } else {
                    u.crew
                        .filter(|c| c[1] > Fixed::ZERO)
                        .map_or(Fixed::ONE, |[now, max]| fixed_ratio(now, max).min(Fixed::ONE))
                };
                crew_ratio < crew_thr && self.economy.crew_of(u.owner).is_some_and(|pool| pool > CREW_POOL_MIN)
            };

            if shield_trigger || crew_trigger {
                retreaters.push((u.owner, u.id, idle));
            }
        }

        // Where each would go, before the costlier idle picks: a craft parked at its base with no yard to go to is
        // done here. `None` is a yard.
        let mut leaving: Vec<(PlayerId, EntityId, bool, Option<Vec3>)> = retreaters.into_iter().filter_map(|(owner, id, idle)| {
            if self.finds_yard(&db, id) {
                Some((owner, id, idle, None))
            } else {
                rules.warps_to_base_without_yard.then(|| self.fallback_spot(&db, id)).flatten().map(|to| (owner, id, idle, Some(to)))
            }
        }).collect();

        // An idle craft whose own pick holds a target stays to fire at it, except at green alert.
        if leaving.iter().any(|row| row.2) {
            let picks = self.idle_picks(&db, leaving.iter()
                .filter(|&&(_, id, idle, _)| idle && self.alerts.state(id) != AlertState::Green)
                .map(|row| row.1).collect());
            leaving.retain(|&(_, id, idle, _)| !idle || picks.binary_search_by_key(&id, |row| row.0).is_err());
        }

        for (owner, id, _, spot) in leaving {
            match spot {
                None => { self.apply_repair(owner, &[id], None, false); }
                Some(to) => if self.apply_scripted(owner, &Order::MoveWarp { units: vec![id], to, queue: false }) {
                    self.weapons.stop_attack(&self.units, owner, &[id]);
                },
            }
        }
    }
}
