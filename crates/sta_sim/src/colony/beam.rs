//! Stock Armada II beam colonies, read statically from the executable.
//! Ships cleanse foreign planets first, then spend energy to transfer civilians
//! over the beam's authored duration. Several ships of one player may work on one planet. The steering uses STA64's flat approach.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, UnitDef, WeaponDef};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick};

use super::{Colonies, PlanetRow, ShipProc, alive, approach_point, flat, in_colonize_range};
use crate::Sim;
use crate::event::{SimEvent, Target};
use crate::view::UnitFlags;
use crate::world::{Entities, Fnv, NEUTRAL};

const BEAM_ORBIT_RANGE: Fixed = Fixed::from_int(200);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Transfer {
    Cleansing,
    Colonizing { launched: Tick, total: u32, delivered: u32 },
}

pub(crate) type BeamTransfersRec = Vec<(EntityId, Transfer)>;

pub(super) struct Gear<'a> {
    beam: &'a WeaponDef,
    cleansing: (u8, &'a WeaponDef),
}

pub(super) fn gear<'a>(db: &'a ContentDb, def: &UnitDef) -> Option<Gear<'a>> {
    // The colonizing beam runs in the whole Armada II family: the Fleet Operations engines keep the stock
    // colony routines (read from the executables, static).
    if !db.profile().is_armada2() || def.class.0 != "colony" {
        return None;
    }
    let beam = db.weapon(def.hardpoints.first()?.weapon.key)?;
    beam.colonize_beam.filter(|stats| stats.amount > 0 && stats.transfer_ticks > 0)?;
    let name = def.cleansing_weapon.as_deref()?;
    let cleansing = def.hardpoints.iter().enumerate().find_map(|(index, hp)| {
        let weapon = db.weapon(hp.weapon.key)?;
        (weapon.odf == name).then_some((index as u8, weapon))
    })?;
    Some(Gear { beam, cleansing })
}

/// The colony ship may target a foreign planet and cleanse it before beaming down civilians.
pub fn can_cleanse(db: &ContentDb, def: &UnitDef) -> bool {
    gear(db, def).is_some()
}

/// The next whole number, for a crew that moves in whole people.
fn round_up(value: Fixed) -> Fixed {
    const FRACTION: i64 = (1 << 32) - 1;
    Fixed::from_bits(value.to_bits().saturating_add(FRACTION) & !FRACTION)
}

/// Whether a colony beam ship may start: its crew above `crewRedStatus` of its race and its special energy full. A
/// ship without crew counts as fully crewed; pools of `[now, max]`. The order and its cursor ask it (Armada II
/// family, read from the executable, static); pod ships are not asked.
pub fn beam_ship_ready(db: &ContentDb, race: &str, crew: Option<[Fixed; 2]>, energy: Option<[Fixed; 2]>) -> bool {
    let share = crew.filter(|pool| pool[1] > Fixed::ZERO).map_or(Fixed::ONE, |[now, max]| (now / max).min(Fixed::ONE));
    share > crate::combat::boarding::crew_red_status(db, race) && energy.is_none_or(|[now, max]| now >= max)
}

impl Colonies {
    pub(crate) fn beam_rec(&self) -> BeamTransfersRec {
        self.beams.iter().map(|(&id, &phase)| (id, phase)).collect()
    }

    pub(crate) fn restore_beams(&mut self, rows: BeamTransfersRec, units: &Entities, db: Option<&ContentDb>, tick: Tick) -> Option<()> {
        if !rows.windows(2).all(|w| w[0].0 < w[1].0) {
            return None;
        }
        for (ship, phase) in rows {
            let db = db?;
            let rules = gear(db, db.unit(units.get(ship)?.def)?)?;
            let colonize = rules.beam.colonize_beam?;
            if !self.ships.get(&ship)?.active {
                return None;
            }
            if let Transfer::Colonizing { launched, total, delivered } = phase
                && (launched > tick || total == 0 || total > colonize.amount || delivered >= total)
            {
                return None;
            }
            self.beams.insert(ship, phase);
        }
        Some(())
    }

    pub(super) fn hash_beams(&self, hash: &mut Fnv) {
        if self.beams.is_empty() {
            return;
        }
        hash.str("colonizing_beams");
        hash.u64(self.beams.len() as u64);
        for (&ship, &phase) in &self.beams {
            hash.u64(u64::from(ship.0));
            match phase {
                Transfer::Cleansing => hash.u64(0),
                Transfer::Colonizing { launched, total, delivered } => {
                    hash.u64(1);
                    hash.u64(launched);
                    hash.u64(u64::from(total));
                    hash.u64(u64::from(delivered));
                }
            }
        }
    }
}

impl Sim {
    pub(super) fn beam_colony_ready(&self, db: &ContentDb, ship: &crate::world::Entity, def: &UnitDef) -> bool {
        let energy = [self.specials.energy_left(ship.id, def), self.specials.max_energy(ship.id, def)];
        beam_ship_ready(db, self.unit_race(ship.id).unwrap_or(&def.race), ship.crew, Some(energy))
    }

    /// The beams are done: the planet is the ship owner's if anybody `landed`, and the ship's crew above
    /// `crewRedStatus` of its maximum, rounded up, goes down to it; those above the planet's crew limit are lost. The ship stays
    /// (read from the executable, static).
    fn finish_colony_beam(&mut self, id: EntityId, planet: EntityId, landed: bool, db: &ContentDb, rules: &sta_content::PopulationRules) {
        self.colonies.end_process_keeping(id, false, true);
        let (Some(owner), Some(planet_owner)) = (self.units.get(id).map(|u| u.owner), self.units.get(planet).map(|u| u.owner)) else { return };
        if owner != planet_owner && (!landed || !self.hand_planet(planet, owner)) {
            return;
        }
        let red = crate::combat::boarding::crew_red_status(db, self.unit_race(id).unwrap_or_default());
        let Some([now, max]) = self.units.get(id).and_then(|u| u.crew) else { return };
        let going = round_up(now - red * max);
        if going <= Fixed::ZERO {
            return;
        }
        if let Some(ship) = self.units.get_mut(id) {
            ship.crew = Some([(now - going).max(Fixed::ZERO), max]);
        }
        self.add_planet_garrison(planet, going, rules);
    }

    pub(super) fn step_colony_beam(&mut self, id: EntityId, process: ShipProc, db: &ContentDb, rules: &sta_content::PopulationRules, gear: Gear<'_>) {
        let Some(ship) = self.units.get(id).filter(|u| alive(u)) else {
            self.colonies.end_process(id, false);
            return;
        };
        let Some(planet) = self.units.get(process.planet).filter(|u| alive(u)) else {
            self.colonies.end_process(id, false);
            return;
        };
        let (Some(ship_def), Some(planet_def)) = (db.unit(ship.def), db.unit(planet.def)) else { return };
        let (owner, planet_owner) = (ship.owner, planet.owner);
        let (heading, from, to) = (ship.heading, ship.pos, planet.pos);
        let in_arc = |weapon: &sta_content::WeaponDef| {
            !db.rules().custom_fire_arcs() || weapon.custom_arc.is_none_or(|arc| arc.allows(heading, from, to))
        };
        let foreign = planet_owner != NEUTRAL && planet_owner != owner;
        let ship_radius = ship_def.class_radius();
        let planet_radius = planet_def.class_radius();
        let weapons_available = !ship.flags.contains(UnitFlags::WEAPONS_OFF) && !self.specials.stasis(id, self.clock);
        let cap = rules.cap(planet_def.planet_max_population);
        if !in_colonize_range(flat(ship.pos, planet.pos), BEAM_ORBIT_RANGE, planet_radius, ship_radius) {
            if ship.target.is_none() {
                let to = approach_point(planet.pos, ship.pos, ship.heading, planet_radius, ship_radius, BEAM_ORBIT_RANGE);
                self.set_target(id, Some(to));
                self.movement.clear_waypoints(id);
            }
            return;
        }
        let colonizer = self.colonies.row(process.planet).and_then(|row| row.colonizer).filter(|&other| other != id);
        if colonizer.and_then(|other| self.units.get(other)).is_some_and(|other| super::colonizer_bars(true, owner, other.owner)) {
            self.colonies.end_process(id, false);
            self.set_target(id, None);
            return;
        }
        let made_row = !self.colonies.planets.contains_key(&process.planet);
        // Beside another ship of its owner it works without the planet's place for a colonizer, and takes the place
        // when that ship is done.
        self.colonies.planets.entry(process.planet).or_insert(PlanetRow { population: Fixed::ZERO, colonizer: None }).colonizer.get_or_insert(id);
        if !process.active {
            let active = self.colonies.ships.get_mut(&id).expect("colony order is still active");
            active.made_row = made_row;
            active.active = true;
            self.set_target(id, None);
            self.movement.clear_waypoints(id);
        }
        if foreign {
            self.colonies.beams.insert(id, Transfer::Cleansing);
            if weapons_available && self.clock >= process.next_launch {
                let (hardpoint, weapon) = gear.cleansing;
                if !in_arc(weapon) || !self.units.get(id).is_some_and(|ship| self.weapons.ammunition.spend(ship, ship_def, weapon.ammunition_cost)) { return; }
                self.events.push(SimEvent::Fired { shooter: id, weapon: weapon.key, hardpoint, target: Target::Entity(process.planet) });
                self.weapons.launch_cleansing_beam(id, process.planet, weapon, self.clock);
                self.colonies.ships.get_mut(&id).expect("colony order").next_launch = self.clock.saturating_add(weapon.refire.max(1));
            }
            return;
        }
        if matches!(self.colonies.beams.get(&id), Some(Transfer::Cleansing)) {
            self.colonies.beams.remove(&id);
            self.colonies.ships.get_mut(&id).expect("colony order").next_launch = self.clock.saturating_add(u64::from(TICK_HZ) * 2);
            return;
        }
        let beam = gear.beam.colonize_beam.expect("beam gear");
        let duration = beam.transfer_ticks.min(beam.duration.max(1));
        if let Some(Transfer::Colonizing { launched, total, delivered }) = self.colonies.beams.get_mut(&id) {
            let elapsed = self.clock.saturating_sub(*launched).min(duration);
            let transferred = (u128::from(*total) * u128::from(elapsed) / u128::from(beam.transfer_ticks)) as u32;
            let arrived = Fixed::from_int(transferred.saturating_sub(*delivered) as i32);
            if let Some(row) = self.colonies.planets.get_mut(&process.planet) {
                row.population = (row.population + arrived).min(cap);
            }
            if let Some(active) = self.colonies.ships.get_mut(&id) {
                active.colonists_left = (active.colonists_left - arrived).max(Fixed::ZERO);
            }
            *delivered = transferred;
            if elapsed >= duration {
                self.colonies.beams.remove(&id);
            } else {
                return;
            }
        }
        let Some(active) = self.colonies.ships.get(&id).copied() else { return };
        let populated = self.colonies.row(process.planet).is_some_and(|row| row.population >= cap);
        if populated || active.colonists_left < Fixed::ONE {
            self.finish_colony_beam(id, process.planet, true, db, rules);
            return;
        }
        if !weapons_available || self.clock < active.next_launch {
            return;
        }
        self.specials.ensure_pool(id, ship_def);
        let cost = beam.energy_cost.max(Fixed::ZERO);
        if self.specials.energy_of(id).unwrap_or(Fixed::ZERO) < cost {
            self.finish_colony_beam(id, process.planet, active.colonists_left < active.colonists_at_start, db, rules);
            return;
        }
        if !in_arc(gear.beam) || !self.units.get(id).is_some_and(|ship| self.weapons.ammunition.spend(ship, ship_def, gear.beam.ammunition_cost)) { return; }
        if let Some(energy) = self.specials.energy_mut(id) {
            *energy = *energy - cost;
        }
        let total = ((active.colonists_left.to_bits() >> 32) as u32).min(beam.amount);
        self.events.push(SimEvent::Fired { shooter: id, weapon: gear.beam.key, hardpoint: 0, target: Target::Entity(process.planet) });
        self.colonies.beams.insert(id, Transfer::Colonizing { launched: self.clock, total, delivered: 0 });
        self.colonies.ships.get_mut(&id).expect("colony order").next_launch = self.clock.saturating_add(gear.beam.refire.max(1));
    }
}
