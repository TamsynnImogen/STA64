//! Effects that take from a unit or give to it every tick: energy, crew, hull and shields.

use super::*;

const SYSTEMS: [Subsystem; 5] = [
    Subsystem::Engines,
    Subsystem::Weapons,
    Subsystem::Shields,
    Subsystem::LifeSupport,
    Subsystem::Sensors,
];

impl Sim {
    /// A shield remodulation's end: the original's timed effect clears the object's invincible
    /// flag as it goes, so an object whose class or mission made it invincible loses that too
    /// (read from the executable, static). A second remodulation still running keeps it covered.
    pub(crate) fn end_remodulation(&mut self, target: EntityId) {
        self.specials.set_invincible(&self.units, target, false);
    }

    pub(super) fn a2_polaron(&mut self, db: &ContentDb, target: EntityId) -> Option<Subsystem> {
        let u = self.units.get(target)?;
        let def = db.unit(u.def)?;
        // Polaron retries random slots, and a ship with none of the rolled
        // systems keeps its existing state.
        let (indices, systems) = ([0, 1, 3, 4], SYSTEMS);
        for _ in 0..5 {
            let index = indices[(self.rng.next_u64() % indices.len() as u64) as usize];
            if def.system_hit_points[index] > Fixed::ZERO {
                return Some(systems[index]);
            }
        }
        None
    }

    pub(super) fn a2_lose_crew(&mut self, id: EntityId, loss: Fixed) {
        if let Some([crew, _]) = self.units.get(id).and_then(|u| u.crew) {
            self.apply_edit(
                PlayerId::SCRIPT,
                &crate::command::Edit::UnitCrew(id, (crew - loss).max(Fixed::ZERO)),
            );
        }
    }

    pub(super) fn a2_drain(&mut self, db: &ContentDb, effect: Effect) -> Option<PlayerId> {
        let A2Effect::MicroDrain { system, per_second } =
            db.weapon(effect.weapon)?.a2_special?.effect
        else {
            return None;
        };
        let amount = per_second / Fixed::from_int(TICK_HZ as i32);
        self.apply_drain(effect, system, amount)
    }

    pub(super) fn apply_drain(&mut self, effect: Effect, system: u32, amount: Fixed) -> Option<PlayerId> {
        if self.specials.stasis(effect.target, self.clock) || amount == Fixed::ZERO {
            return None;
        }
        let id = effect.target;
        // The engine's special-energy drain takes `min(amount, energy)` while energy is above
        // zero, so a negative amount recharges past the maximum, and nothing happens at zero
        // (read from the executable, static).
        if system == 9 {
            if let Some(energy) = self.specials.energy_mut(id).filter(|energy| **energy > Fixed::ZERO) {
                *energy = *energy - amount.min(*energy);
            }
            return None;
        }
        // A negative amount gives back (read from the executable, static): the shield drain adds
        // shields while they are above zero, capped at their maximum; the hull drain heals, capped at
        // the maximum health, with no above-zero test; the crew loss ignores it. Other systems: not
        // traced, dropped (interim).
        if amount < Fixed::ZERO {
            let gain = Fixed::ZERO - amount;
            match system {
                8 => {
                    let u = self.units.get_mut(id)?;
                    let count = if u.shields.directional { 4 } else { 1 };
                    let caps = u.shields.caps();
                    for (shield, cap) in u.shields.now[..count].iter_mut().zip(caps) {
                        if *shield > Fixed::ZERO {
                            *shield = add_capped(*shield, gain, cap);
                        }
                    }
                }
                10 => {
                    let u = self.units.get_mut(id)?;
                    u.hull[0] = add_capped(u.hull[0], gain, u.hull[1]);
                }
                _ => {}
            }
            return None;
        }
        match system {
            7 => self.a2_lose_crew(id, amount),
            8 => {
                let u = self.units.get_mut(id)?;
                let count = if u.shields.directional { 4 } else { 1 };
                for shield in &mut u.shields.now[..count] {
                    *shield = (*shield - amount).max(Fixed::ZERO);
                }
            }
            1 => {
                if let Some(energy) = self.specials.energy_mut(id) {
                    *energy = (*energy - amount).max(Fixed::ZERO);
                }
            }
            // Type 10 takes the same hull-damage path as type 0 (read from the executable, static).
            0 | 10 if !self.units.get(id).is_some_and(|u| self.specials.invincible(self.content.as_deref(), u, self.clock)) => {
                let rules = crate::combat::rules::CannotDieRules::of(self.content.as_deref()?.profile());
                let u = self.units.get_mut(id)?;
                let floor = crate::combat::damage::hull_floor(u, rules).min(u.hull[0]);
                u.hull[0] = (u.hull[0] - amount).max(floor);
                if u.hull[0] == Fixed::ZERO {
                    let owner = u.owner;
                    return self.despawn(id, Some(effect.source)).then_some(owner);
                }
            }
            _ => {}
        }
        None
    }

    pub(super) fn a2_regenerate(&mut self, db: &ContentDb, effect: Effect) -> bool {
        let Some(w) = db.weapon(effect.weapon) else {
            return false;
        };
        let Some(A2Effect::Regeneration(rate)) = w.a2_special.map(|s| s.effect) else {
            return false;
        };
        let id = effect.target;
        let Some(u) = self.units.get(id) else {
            return false;
        };
        if u.hull[0] <= Fixed::ZERO || u.flags.contains(UnitFlags::WEAPONS_OFF) && !super::weapon_hold::overrides(w) {
            return false;
        }
        if self.specials.stasis(id, self.clock) {
            return true;
        }
        let ticks = Fixed::from_int(TICK_HZ as i32);
        let cost = w.energy_cost / ticks;
        if cost > Fixed::ZERO {
            let Some(energy) = self.specials.energy_mut(id) else {
                return false;
            };
            if *energy <= Fixed::ZERO {
                return false;
            }
            *energy = (*energy - cost).max(Fixed::ZERO);
        }
        let full = self.regenerate_once(db, id, rate / ticks);
        !full
            && (cost == Fixed::ZERO || self.specials.energy_of(id).is_some_and(|e| e > Fixed::ZERO))
    }

    /// One tick of a regeneration weapon on the live unit `id`: its systems are repaired, and the hull and each
    /// shield gain `gain`. Whether nothing is missing after it.
    pub(in crate::specials) fn regenerate_once(&mut self, db: &ContentDb, id: EntityId, gain: Fixed) -> bool {
        self.a1_engineering(db, id, Fixed::ZERO);
        let u = self
            .units
            .get_mut(id)
            .expect("engineering repairs a live unit");
        u.hull[0] = add_capped(u.hull[0], gain, u.hull[1]);
        let count = if u.shields.directional { 4 } else { 1 };
        let caps = u.shields.caps();
        let pools = &mut u.shields.now[..count];
        for (now, cap) in pools.iter_mut().zip(caps) {
            *now = add_capped(*now, gain, cap);
        }
        u.hull[0] == u.hull[1] && pools.iter().zip(caps).all(|(&now, cap)| now == cap)
    }
}

pub(super) fn add_capped(value: Fixed, amount: Fixed, max: Fixed) -> Fixed {
    Fixed::from_bits(
        value
            .to_bits()
            .saturating_add(amount.to_bits())
            .clamp(0, max.to_bits().max(0)),
    )
}
