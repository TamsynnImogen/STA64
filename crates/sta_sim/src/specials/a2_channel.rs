//! Sustained Armada II beams. The activation path owns their initial cost and
//! visual event; this path advances only the live transfer/boarding effect.

use serde::{Deserialize, Serialize};
use sta_content::{A2Effect, ContentDb, Profile};
use sta_core::{ContentKey, EntityId, Fixed, PlayerId, TICK_HZ, Tick};

use super::{add_capped, target_ok, weapon_at_with};
use crate::Sim;
use crate::combat::boarding::{Party, race_strength};
use crate::command::Subsystem;
use crate::relations::Diplomacy;
use crate::view::UnitFlags;
use crate::world::Shields;

/// The borg bore's beam length: three-dimensional, start to end.
fn bore_length(from: sta_core::Vec3, to: sta_core::Vec3) -> Fixed {
    use crate::combat::ordnance_motion::{difference, length};
    length(difference(to, from))
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct Channel {
    pub source: EntityId,
    pub owner: PlayerId,
    pub target: EntityId,
    pub weapon: ContentKey,
    pub slot: u8,
    pub until: Tick,
    pub next_pulse: Tick,
    pub holding: bool,
}

impl Sim {
    /// Returns false when the beam must be removed. Target and source state is
    /// rechecked each tick because either can change while the beam is active.
    pub(super) fn step_a2_channel(&mut self, db: &ContentDb, channel: &mut Channel) -> bool {
        if self.clock >= channel.until || channel.source == channel.target {
            return false;
        }
        let Some(source) = self.units.get(channel.source).cloned() else {
            return false;
        };
        let Some(target) = self.units.get(channel.target).cloned() else {
            return false;
        };
        let Some(source_def) = db.unit(source.def) else {
            return false;
        };
        let Some((_, w, rule)) = weapon_at_with(db, source_def, channel.slot, self.specials.assimilated(source.id)) else {
            return false;
        };
        let reach = match rule.effect {
            A2Effect::TractorBeam(tow) if self.is_match_flag(channel.target) => Some(tow * Fixed::from_int(5) / Fixed::from_int(2)),
            // The stock beams other than the bio pulse end on their own per-class distance rule
            // ([`Sim::step_stock_beam`]), not on the weapon range centre to centre.
            A2Effect::Stock(sta_content::stock_special::StockSpecial::Beam { effect, .. })
                if !matches!(effect, sta_content::stock_special::Beam::BioPulse { .. }) => None,
            _ => Some(w.range),
        };
        if w.key != channel.weapon
            || channel.holding != matches!(rule.effect, A2Effect::HoldingBeam { .. })
            || source.owner != channel.owner
            || source.hull[0] <= Fixed::ZERO
            || source.is_unfinished()
            || source.flags.contains(UnitFlags::WEAPONS_OFF)
            || self.specials.stasis(channel.source, self.clock)
            || self.specials.stasis(channel.target, self.clock)
            || self
                .specials
                .a2_held(channel.source, Subsystem::Weapons, self.clock)
            || !target_ok(
                db,
                w,
                rule,
                &source,
                &target,
                Diplomacy::new(&self.players, &self.relations),
                reach,
            )
            || self.assimilation_refused(rule, channel.target)
        {
            return false;
        }

        let per_tick = Fixed::from_int(TICK_HZ as i32);
        match rule.effect {
            A2Effect::HoldingBeam {
                interval, party, ..
            } => {
                if !self.a2_channel_energy(channel.source, w.energy_cost / per_tick) {
                    return false;
                }
                if self.clock >= channel.next_pulse {
                    let available = source.crew.map_or(Fixed::ZERO, |c| {
                        (c[0] - Fixed::from_int(5)).max(Fixed::ZERO)
                    });
                    let size = party.max(Fixed::ZERO).min(available);
                    if size > Fixed::ZERO && target.crew.is_some_and(|c| c[1] > Fixed::ZERO) {
                        let race = self.unit_race(channel.source).unwrap_or("").to_owned();
                        let strength = race_strength(db, &race);
                        self.a2_lose_crew(channel.source, size);
                        // The holding beam delivers boarders directly. The
                        // normal transport shield gate is intentionally skipped.
                        self.resolve_party(
                            db,
                            Party {
                                arrive: self.clock,
                                seq: 0,
                                target: channel.target,
                                size,
                                strength,
                                race,
                                team: channel.owner,
                                source: channel.source,
                            },
                        );
                    }
                    channel.next_pulse = self.clock.saturating_add(interval.max(1));
                }
            }
            A2Effect::AutoAssimilator { rate, attack_range } => {
                let amount = rate.max(Fixed::ZERO) / per_tick;
                let available = target.crew.map_or(Fixed::ZERO, |c| c[0]);
                if amount <= Fixed::ZERO
                    || available <= Fixed::ZERO
                    || !self.a2_channel_energy(channel.source, w.energy_cost / per_tick)
                {
                    return false;
                }
                // The bore's hit measures the beam, start to end, after the tick's energy is
                // paid; longer than `attackRange`, the beam is destroyed (every game, read from
                // the executables, static). INTERIM: the start is the caster's centre, not
                // its hardpoint.
                if bore_length(source.pos, target.pos) > attack_range {
                    return false;
                }
                let taken = amount.min(available);
                self.a2_lose_crew(channel.target, taken);
                let room = source
                    .crew
                    .map_or(Fixed::ZERO, |c| (c[1] - c[0]).max(Fixed::ZERO));
                let aboard = taken.min(room);
                if aboard > Fixed::ZERO
                    && let Some(u) = self.units.get_mut(channel.source)
                    && let Some([now, max]) = u.crew
                {
                    u.crew = Some([add_capped(now, aboard, max), max]);
                }
                let excess = taken - aboard;
                if excess > Fixed::ZERO {
                    let stock = self.economy.crew_of(channel.owner).unwrap_or(Fixed::ZERO);
                    self.economy.edit_team_crew(
                        channel.owner,
                        add_capped(stock, excess, Fixed::from_int(1_000_000_000)),
                    );
                }
            }
            A2Effect::ShieldProjector(rate) => {
                let amount = rate.max(Fixed::ZERO) / per_tick;
                let room = shield_room(&target.shields);
                let energy = self
                    .specials
                    .energy_of(channel.source)
                    .unwrap_or(Fixed::ZERO);
                let gain = amount.min(room).min(energy);
                if gain <= Fixed::ZERO {
                    return false;
                }
                if let Some(pool) = self.specials.energy_mut(channel.source) {
                    *pool = (*pool - gain).max(Fixed::ZERO);
                }
                if let Some(u) = self.units.get_mut(channel.target) {
                    give_shields(&mut u.shields, gain);
                }
            }
            A2Effect::ShieldInversion(rate) => {
                let amount = rate.max(Fixed::ZERO) / per_tick;
                let gain = amount.min(shield_total(&target.shields));
                if gain <= Fixed::ZERO
                    || !self.a2_channel_energy(channel.source, w.energy_cost / per_tick)
                {
                    return false;
                }
                if let Some(u) = self.units.get_mut(channel.target) {
                    take_shields(&mut u.shields, gain);
                }
                if let Some(u) = self.units.get_mut(channel.source) {
                    give_shields(&mut u.shields, gain);
                }
            }
            A2Effect::TractorBeam(tow_distance) => {
                if !self.tractor_target_disabled(db, w, &source, channel.target) {
                    return false;
                }
                if db.profile() == Profile::Sta1Classic {
                    // The original sets a three-dimensional tow velocity equal to the distance
                    // beyond targetRange per second (read from the executable, static).
                    use crate::combat::ordnance_motion::{difference, length, travel};
                    let toward = difference(source.pos, target.pos);
                    let distance = length(toward);
                    if distance > tow_distance && let Some(u) = self.units.get_mut(target.id) {
                        let pull = travel(toward, (Fixed::ONE - tow_distance / distance) / per_tick);
                        u.pos.x = u.pos.x + pull.x;
                        u.pos.y = u.pos.y + pull.y;
                        u.pos.z = u.pos.z + pull.z;
                        // The tow now supplies the motion. The scalar impulse speed cannot
                        // represent its direction, and would otherwise add a second coast.
                        u.speed = Fixed::ZERO;
                    }
                    return true;
                }
                let (ahead, distance) = crate::combat::weapons::flat(target.pos, source.pos);
                let clearance = self.body_radius(source.def) + self.body_radius(target.def);
                let desired = tow_distance.max(clearance);
                let pull = (distance - desired).max(Fixed::ZERO);
                self.set_target(target.id, None);
                self.movement.clear(target.id);
                if let Some(u) = self.units.get_mut(target.id) {
                    u.pos.x = u.pos.x + ahead.0 * pull;
                    u.pos.z = u.pos.z + ahead.1 * pull;
                    u.speed = Fixed::ZERO;
                    u.omega = Fixed::ZERO;
                }
            }
            A2Effect::Stock(sta_content::stock_special::StockSpecial::Beam { effect, drain, reach }) => {
                return self.step_stock_beam(db, w, channel, &source, &target, (effect, drain, reach));
            }
            _ => return false,
        }
        true
    }

    pub(super) fn a2_channel_energy(&mut self, source: EntityId, cost: Fixed) -> bool {
        if cost <= Fixed::ZERO {
            return true;
        }
        let Some(pool) = self.specials.energy_mut(source) else {
            return false;
        };
        if *pool < cost {
            return false;
        }
        *pool = *pool - cost;
        true
    }
}

fn count(shields: &Shields) -> usize {
    if shields.directional { 4 } else { 1 }
}

fn shield_total(shields: &Shields) -> Fixed {
    shields.now[..count(shields)]
        .iter()
        .copied()
        .fold(Fixed::ZERO, |sum, n| sum + n.max(Fixed::ZERO))
}

fn shield_room(shields: &Shields) -> Fixed {
    shields.now[..count(shields)]
        .iter()
        .copied()
        .fold(Fixed::ZERO, |sum, n| {
            sum + (shields.max - n).max(Fixed::ZERO)
        })
}

// A channel moves a total amount, rather than one full rate per facing.
// Ascending facing order makes directional transfers deterministic.
fn take_shields(shields: &mut Shields, mut amount: Fixed) {
    let n = count(shields);
    for pool in &mut shields.now[..n] {
        let taken = amount.min(*pool);
        *pool = *pool - taken;
        amount = amount - taken;
        if amount <= Fixed::ZERO {
            break;
        }
    }
}

fn give_shields(shields: &mut Shields, mut amount: Fixed) {
    let n = count(shields);
    let caps = shields.caps();
    for (pool, cap) in shields.now[..n].iter_mut().zip(caps) {
        let gain = amount.min((cap - *pool).max(Fixed::ZERO));
        *pool = add_capped(*pool, gain, cap);
        amount = amount - gain;
        if amount <= Fixed::ZERO {
            break;
        }
    }
}

#[cfg(test)]
#[path = "a2_channel_tests.rs"]
mod tests;
