//! AI-controlled craft retreat-to-repair (engine rule; read from the executables and hooks, static).
//!
//! - While attacking: an AI-controlled craft retreats to a shipyard if hit by an enemy within the
//!   last second and its health measure is below the race's `retreatStrength`, or otherwise if its
//!   crew share is below the race's `crewRetreatRatio` (for classes with a positive crew cost) and
//!   its team's crew stock exceeds the minimum reserve.
//! - While idle (Armada II and Fleet Operations profiles only): the same check without the
//!   recent-hit requirement, using the race's `crewRedStatus` in place of `crewRetreatRatio`.
//! - Measure: shield ratio in Armada I and stock Armada II; under the Fleet Operations hooks,
//!   shield ratio when maximum shields exceed maximum hull, otherwise hull ratio.
//! - Fallback: under the Fleet Operations hooks, if no eligible repair yard is available (or
//!   `canShipyardRepair = 0`), the craft warps to the team's most recently founded finished base
//!   (else the team's start position). Interim: what sets the original's point is not established
//!   (bench #1772), so this is STA64's stand-in.
//! - Skips starbases, special-forces craft, craft with a live scripted job (interim),
//!   immobile/dying/unfinished craft, and craft already queued for repair. Armada I applies to
//!   AI-owned craft only until bench-confirmed.

use sta_content::Profile;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ};

use crate::command::Order;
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

/// Arrival margin around the stand-in point so an FO craft already there does not re-issue the warp
/// (STA64's own choice, not read from the original).
const RALLY_ARRIVED_RANGE: Fixed = Fixed::from_int(200);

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
    /// Evaluate AI-controlled craft for automatic retreat to repair (or FO fallback warp).
    pub(crate) fn step_ai_retreat(&mut self) {
        if self.ai_seats.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let profile = db.profile();
        if !matches!(
            profile,
            Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4
        ) {
            return;
        }
        let a1 = profile == Profile::Sta1Classic;
        let fo_hook = profile.has_fo_hook();

        let mut retreaters: Vec<(PlayerId, EntityId)> = Vec::new();
        for u in self.units.iter() {
            if u.kind != EntityKind::Craft
                || u.hull[0] <= Fixed::ZERO
                || u.flags.contains(UnitFlags::DYING)
                || u.is_unfinished()
                || !u.mobile()
                || !self.ai_seats.contains(&u.owner)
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
            if !attacking && !(idle && !a1) {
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

            let measure = if fo_hook && u.shields.max <= u.hull[1] {
                hull_ratio(u)
            } else {
                shield_ratio(u)
            };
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
                retreaters.push((u.owner, u.id));
            }
        }

        for (owner, id) in retreaters {
            if self.apply_repair(owner, &[id], None, false) {
                continue;
            }
            if fo_hook {
                // Interim stand-in: most recently founded finished starbase of the team, else its
                // start position (bench #1772 for what sets the original's point).
                let fallback = self
                    .units
                    .iter()
                    .filter(|y| {
                        y.owner == owner
                            && y.kind == EntityKind::Station
                            && !y.is_unfinished()
                            && !y.flags.contains(UnitFlags::DYING)
                            && db.unit(y.def).is_some_and(|d| d.is_starbase)
                    })
                    .max_by_key(|y| y.id)
                    .map(|y| y.pos)
                    .or_else(|| self.starts.iter().find(|s| PlayerId(s.slot) == owner).map(|s| s.pos));
                if let Some(to) = fallback
                    && self.units.get(id).is_some_and(|u| crate::combat::weapons::flat(u.pos, to).1 > RALLY_ARRIVED_RANGE)
                    && self.apply_scripted(owner, &Order::MoveWarp { units: vec![id], to, queue: false })
                {
                    self.weapons.stop_attack(&self.units, owner, &[id]);
                }
            }
        }
    }
}
