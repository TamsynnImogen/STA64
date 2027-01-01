//! AI-controlled craft retreat-to-repair (engine rule; read from the executables and hooks, static).
//!
//! - While attacking: an AI-controlled craft retreats to a shipyard if hit by an enemy within the
//!   last second and its health measure is below the race's `retreatStrength`, or otherwise if its
//!   crew share is below the race's `crewRetreatRatio` (for classes with a positive crew cost) and
//!   its team's crew stock exceeds the minimum reserve.
//! - While idle ([`Retreats::WhileAttackingOrIdle`]): the same check without the
//!   recent-hit requirement, using the race's `crewRedStatus` in place of `crewRetreatRatio`.
//!   Not in missions, and not while the craft's own idle pick holds a target, unless it is at green alert.
//!   A craft that is turning into its station or ship is at work: the order home would drop its build (STA64's own).
//! - Measure: the shield or hull ratio ([`RetreatMeasure`]).
//! - While something has the shield generator disabled, where the game keeps the points ([`DownedShieldRules`]), the
//!   measure is instead the shield points recorded for it, or -1 where the cause records none
//!   ([`super::downed_shields`]): a craft in a nebula, under a cloak or at a transfer stays unless its shields were all
//!   but gone, one under a script's switch, or in stock Armada II a timed effect, always leaves. A generator lost to damage or
//!   one the class never had changes nothing. So a class without shield points has a shield ratio of zero
//!   ([`RetreatMeasure::Shields`]) but, where the larger pool counts, its hull ratio. Armada I's craft have one pool,
//!   which STA64 keeps in the hull: its ratio counts ([`RetreatMeasure::OnePool`]).
//! - Fallback (`warps_to_base_without_yard` in [`RetreatRules`]): if no eligible repair yard is available (or
//!   `canShipyardRepair = 0`), the craft warps to an open spot at its computer player's current base
//!   site ([`Sim::computer_base_site`]). A side that has founded no base has no fallback: the craft
//!   fights on. Losing the base's stations does not clear the site.
//! - An attack without a target ([`Sim::attacks_without_a_target`]) is an attack like any other, whoever ordered it:
//!   the attack routine makes this check on every step and asks only for a computer's craft that is not special
//!   forces. A mission script gives attack orders to special-forces craft alone, so those fight on (read from the
//!   executable, static).
//! - A craft the stuck-order watch took out of a yard's line, since it did not get there ([`Sim::end_repair_trip`]),
//!   leaves that yard out until it has moved elsewhere: it takes another, or the fallback, or none. STA64's own.
//! - Whose craft: those of a computer's seat ([`Sim::a2_computer_seat`]), in missions also the mission's own computer
//!   sides. The Armada II family tests the seat's AI-team flag. Armada I tests nothing, so its computer sides are in
//!   either way (read from the executables, static). That its human's craft fight on is STA64's interim choice, not
//!   measured.
//! - A craft that leaves for a yard by this rule is marked in the Armada II family (`marks_the_trip` in
//!   [`RetreatRules`]; the engine's mark is its special-forces flag, set by the repair routine, read from the
//!   executables and hooks, static, by two readers). A fleet's order can call it off its way; marked, it does not leave
//!   a second time, until it has left a yard after a repair or something else ends the mark
//!   ([`super::Repairs::trip_marked`]). A craft that warps to its base for want of a yard carries no mark.
//! - Skips starbases, special-forces craft, craft with another live scripted job (only the attack routine
//!   and the idle one make the check, so a search and destroy, a guard or a patrol fights on: read from the
//!   executable, static),
//!   immobile/dying/unfinished craft, and craft already queued for repair. Armada I applies to
//!   AI-owned craft only until bench-confirmed.

use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::retreat_spots::RetreatSpot;
use super::rules::{DownedShieldRules, RetreatMeasure, RetreatRules, Retreats};
use crate::combat::weapons::flat;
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

/// Within this of its open spot a craft counts as arrived and is not sent. STA64's own, an accepted difference
/// ([`super::retreat_spots`]).
pub(super) const RALLY_ARRIVED_RANGE: Fixed = Fixed::from_int(200);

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
    /// Whether the craft `id` without a yard looks for a spot at its side's current base ([`Sim::computer_base_site`])
    /// on this tick: not without a base, nor once it is there. Each craft looks at most once a second, on a tick of its
    /// own: a search can try every one of its points, and one that a target holds back repeats it. STA64's own; the
    /// original searches on every step.
    fn looks_for_spot(&self, id: EntityId) -> Option<Vec3> {
        let u = self.units.get(id)?;
        let site = self.computer_base_site(u.owner)?;
        let due = (self.clock + u64::from(id.0)).is_multiple_of(u64::from(TICK_HZ));
        (due && !self.retreat_spots.holds(id, site) && flat(u.pos, site).1 > RALLY_ARRIVED_RANGE).then_some(site)
    }

    /// Send the craft `id` to an open spot at the base at `site`. The craft itself blocks no spot; the spots of others
    /// on their way there are taken.
    fn retreat_to_spot(&mut self, db: &sta_content::ContentDb, owner: PlayerId, id: EntityId, site: Vec3) {
        let Some(u) = self.units.get(id) else { return };
        let (def, pos) = (u.def, u.pos);
        let to = self.open_spot_among(db, def, id, site, self.spots_taken(db, id));
        let start = flat(pos, to).1;
        if start <= RALLY_ARRIVED_RANGE {
            self.retreat_spots.take(id, RetreatSpot { site, at: pos, start, parked: true });
        } else if self.apply_scripted(owner, &Order::MoveWarp { units: vec![id], to, queue: false, mode: None }) {
            self.weapons.stop_attack(&self.units, owner, &[id]);
            // As on the trip to a yard ([`Sim::apply_repair`]): a group must not follow its leader home.
            self.leave_group(id);
            self.retreat_spots.take(id, RetreatSpot { site, at: to, start, parked: false });
        }
    }

    /// Evaluate AI-controlled craft for automatic retreat to repair (or FO fallback warp).
    pub(crate) fn step_ai_retreat(&mut self) {
        self.step_retreat_spots();
        if !self.players.iter().any(|&(p, _)| self.a2_computer_seat(p)) {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        self.forget_unreached_yards();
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
                || !self.a2_computer_seat(u.owner)
                || self.repairs.yard_of(u.id).is_some()
                || self.repairs.trip_marked(u.id)
                || self.switches.get(u.id).special_forces
                || self.scripted.job(u.id).is_some() && !self.attacks_without_a_target(u.id)
            {
                continue;
            }
            let Some(def) = db.unit(u.def) else { continue };
            if def.is_starbase {
                continue;
            }
            // An attack without a target is an attack like any other, also between two enemies.
            let attacking = self.weapons.attack_of(u.id).is_some() || self.attacks_without_a_target(u.id);
            let idle = !attacking
                && u.target.is_none()
                && self.scripted.job(u.id).is_none()
                && self.movement.course(u.id).is_none_or(|c| c.waypoints.is_empty())
                && !self.production.is_deploying(u.id)
                && !self.production.is_welding(u.id)
                && !self.production.is_turning(&db, &self.units, u.id)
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
            let by_hull = match rules.measured_by {
                RetreatMeasure::Shields => false,
                RetreatMeasure::OnePool => u.shields.max <= Fixed::ZERO,
                RetreatMeasure::LargerPool => u.shields.max <= u.hull[1],
            };
            let measure = downed.unwrap_or_else(|| if by_hull { hull_ratio(u) } else { shield_ratio(u) });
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

        // Who goes to a yard (`None`) or to the base at a site, before the costlier idle picks: a craft parked at its
        // base with no yard to go to is done here.
        let mut leaving: Vec<(PlayerId, EntityId, bool, Option<Vec3>)> = retreaters.into_iter().filter_map(|(owner, id, idle)| {
            if self.retreat_yard(&db, id).is_some() {
                Some((owner, id, idle, None))
            } else {
                rules.warps_to_base_without_yard.then(|| self.looks_for_spot(id)).flatten().map(|site| (owner, id, idle, Some(site)))
            }
        }).collect();

        // An idle craft whose own pick holds a target stays to fire at it, except at green alert.
        if leaving.iter().any(|row| row.2) {
            let picks = self.idle_picks(&db, leaving.iter()
                .filter(|&&(_, id, idle, _)| idle && self.alerts.state(id) != AlertState::Green)
                .map(|row| row.1).collect());
            leaving.retain(|&(_, id, idle, _)| !idle || picks.binary_search_by_key(&id, |row| row.0).is_err());
        }

        for (owner, id, _, site) in leaving {
            match site {
                // Chosen now: each ship sent makes a yard's line longer for the next.
                None => if let Some(yard) = self.retreat_yard(&db, id) {
                    self.apply_repair(owner, &[id], Some(yard), false);
                    if rules.marks_the_trip && self.repairs.yard_of(id).is_some() {
                        self.repairs.mark_trip(id);
                    }
                },
                Some(site) => self.retreat_to_spot(&db, owner, id, site),
            }
        }
    }
}
