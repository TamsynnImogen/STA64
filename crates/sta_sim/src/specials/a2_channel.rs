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

/// Roots: seconds a holding beam's boarding party travels before it reaches its target. The
/// holding beam hit hands this fixed value to the boarding party in the parameter the transporter
/// fills with its action delay; the other games hand it zero (read from the executables, static).
pub(crate) const ROOTS_HOLDING_BEAM_PARTY_FLIGHT_SECONDS: f64 = 1.0;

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
    /// Cast by a converted Mine attack: a neutral target passes (`economy::ships`).
    pub mine: bool,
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
            A2Effect::TractorBeam(tow) if self.is_match_flag(channel.target) => Some(tow * Fixed::from_int(TRACTOR_BREAK_RANGES.0) / Fixed::from_int(TRACTOR_BREAK_RANGES.1)),
            // A tractor beam ends on its own three-dimensional break below, not on the weapon range.
            A2Effect::TractorBeam(_) => None,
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
                channel.mine.then(|| self.perceived_owner(target.id)).flatten(),
            )
            || self.assimilation_refused(rule, channel.target)
            || matches!(rule.effect, A2Effect::TractorBeam(_)) && !self.is_match_flag(channel.target)
                && tractor_broken(source.pos, target.pos, w.range)
        {
            return false;
        }
        // A sustained beam marks its target every update (`combat::invalid_target`); a holding or
        // tractor beam also counts as an enemy hit on it every update.
        self.mark_from_ordnance(db, w, channel.source, channel.target);
        if matches!(rule.effect, A2Effect::HoldingBeam { .. } | A2Effect::TractorBeam(_)) {
            self.stamp_sustained_hit(db, w, channel.source, channel.target);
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
                        // Roots gives the party a fixed flight; the other games none.
                        let flight = if db.profile() == Profile::Fo4 {
                            sta_core::seconds_to_ticks(ROOTS_HOLDING_BEAM_PARTY_FLIGHT_SECONDS)
                        } else {
                            0
                        };
                        let party = Party {
                            arrive: self.clock.saturating_add(flight),
                            seq: 0,
                            target: channel.target,
                            size,
                            strength,
                            race,
                            team: channel.owner,
                            source: channel.source,
                        };
                        if flight == 0 {
                            self.resolve_party(db, party);
                        } else {
                            self.transports.send(party);
                        }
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
                // Armada II family (read from the executables, static; the routine is the same in Roots and
                // the hooks): a tick drains only while the target's remaining shields cover the whole tick's
                // amount; below that the tick drains nothing and the beam ends.
                let gain = rate.max(Fixed::ZERO) / per_tick;
                if gain <= Fixed::ZERO
                    || shield_total(&target.shields) < gain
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
                // Every game sets a three-dimensional tow velocity toward the owner equal to the
                // distance beyond targetRange per second (read from the executables, static; the
                // routine is unchanged in Roots and the hooks).
                use crate::combat::ordnance_motion::{difference, length, travel};
                if db.profile() != Profile::Sta1Classic {
                    // The towed craft drops its own move (STA64: the tow is its only motion).
                    self.set_target(target.id, None);
                    self.movement.clear(target.id);
                }
                let toward = difference(source.pos, target.pos);
                let distance = length(toward);
                let armada1 = db.profile() == Profile::Sta1Classic;
                if let Some(u) = self.units.get_mut(target.id) {
                    let pulled = distance > tow_distance;
                    if pulled {
                        let pull = travel(toward, (Fixed::ONE - tow_distance / distance) / per_tick);
                        u.pos.x = u.pos.x + pull.x;
                        u.pos.y = u.pos.y + pull.y;
                        u.pos.z = u.pos.z + pull.z;
                    }
                    // The tow now supplies the motion. The scalar impulse speed cannot
                    // represent its direction, and would otherwise add a second coast.
                    if pulled || !armada1 {
                        u.speed = Fixed::ZERO;
                        if armada1 {
                            // A1 stores the difference between the drift vector and
                            // forward velocity. Reset both parts when the tow takes over.
                            self.black_hole_drift.remove(target.id);
                        }
                    }
                    if !armada1 {
                        u.omega = Fixed::ZERO;
                    }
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

/// Rule: a tractor beam ends once its target's centre is more than this multiple of the weapon's
/// `range` from its owner's, in three dimensions (Armada II family, read from the executables, static).
/// INTERIM for Armada I, whose tractor beam update has no such test (static).
const TRACTOR_BREAK_RANGES: (i32, i32) = (5, 2);

fn tractor_broken(owner: sta_core::Vec3, target: sta_core::Vec3, range: Fixed) -> bool {
    use crate::combat::ordnance_motion::{difference, length};
    length(difference(target, owner)) > range * Fixed::from_int(TRACTOR_BREAK_RANGES.0) / Fixed::from_int(TRACTOR_BREAK_RANGES.1)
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

pub(in crate::specials) fn shield_room(shields: &Shields) -> Fixed {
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

pub(in crate::specials) fn give_shields(shields: &mut Shields, mut amount: Fixed) {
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
