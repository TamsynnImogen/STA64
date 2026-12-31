//! Stock Armada II colonizer flight and landing (read from the executable, static).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, PlanetRole, PopulationRules};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Vec3};

use super::{Colonies, PlanetRow, alive, distance, orbit_point, pod_of};
use crate::Sim;
use crate::world::{Entities, Fnv, NEUTRAL};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Flight {
    planet: EntityId,
    owner: PlayerId,
    pos: Vec3,
    payload: Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Landing {
    planet: EntityId,
    initial_clearance: Fixed,
    remaining: Fixed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Flights {
    /// Each craft's pods, oldest first.
    pods: BTreeMap<EntityId, Vec<Flight>>,
    landings: BTreeMap<EntityId, Landing>,
}

impl Flights {
    pub(super) fn is_empty(&self) -> bool {
        self.pods.is_empty() && self.landings.is_empty()
    }

    pub(super) fn launch(&mut self, ship: EntityId, planet: EntityId, owner: PlayerId, pos: Vec3, payload: Fixed) {
        self.pods.entry(ship).or_default().push(Flight { planet, owner, pos, payload });
    }

    pub(super) fn remove_pods(&mut self, ship: EntityId) -> Fixed {
        self.pods.remove(&ship).into_iter().flatten().fold(Fixed::ZERO, |sum, p| sum + p.payload)
    }

    pub(super) fn remove_entity(&mut self, id: EntityId) {
        self.discard_ship(id);
        self.pods.retain(|_, flight| flight.first().is_some_and(|p| p.planet != id));
        self.landings.retain(|_, landing| landing.planet != id);
    }

    pub(super) fn discard_ship(&mut self, id: EntityId) {
        self.pods.remove(&id);
        self.landings.remove(&id);
    }

    pub(super) fn any_landing(&self) -> bool {
        !self.landings.is_empty()
    }

    /// Every pod in flight, by ship, then oldest first ([`crate::appearance::ColonyPodRow`]).
    pub(super) fn pod_rows(&self, db: &ContentDb, units: &Entities) -> Vec<crate::appearance::ColonyPodRow> {
        self.pods.iter().filter_map(|(&ship, pods)| {
            let def = db.unit(units.get(ship)?.def)?;
            Some((ship, pods, pod_of(db, def)?, def.hardpoints.first()?.weapon.key))
        }).flat_map(|(ship, pods, pod, weapon)| pods.iter().filter_map(move |flight| {
            let planet = units.get(flight.planet)?;
            let surface = distance(flight.pos, planet.pos) - db.unit(planet.def)?.class_radius();
            Some(crate::appearance::ColonyPodRow {
                ship, weapon, owner: flight.owner, at: flight.pos, toward: planet.pos, speed: pod.speed,
                scale: slow_fraction(surface, pod.orbit_range),
            })
        })).collect()
    }

    pub(super) fn is_landing(&self, id: EntityId) -> bool {
        self.landings.contains_key(&id)
    }

    /// Each landing colony ship's drawn scale, in entity order: ((clearance left / clearance at the start) * 30 + 1)
    /// / 31, at most 1, the same fraction that slows its descent. The engine puts it on the ship as a scale effect
    /// every update of the landing (read from the Armada II executable, static); drawing only.
    pub(crate) fn landing_scales(&self) -> Vec<(EntityId, Fixed)> {
        self.landings.iter().map(|(&ship, l)| (ship, slow_fraction(l.remaining, l.initial_clearance))).collect()
    }

    pub(super) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() { return; }
        h.str("colony-flights");
        h.u64(self.pods.len() as u64);
        for (ship, pods) in &self.pods {
            h.u64(u64::from(ship.0));
            h.u64(pods.len() as u64);
            for p in pods {
                h.u64(u64::from(p.planet.0));
                h.u64(u64::from(p.owner.0));
                h.fixed(p.pos.x);
                h.fixed(p.pos.y);
                h.fixed(p.pos.z);
                h.fixed(p.payload);
            }
        }
        h.u64(self.landings.len() as u64);
        for (ship, landing) in &self.landings {
            h.u64(u64::from(ship.0));
            h.u64(u64::from(landing.planet.0));
            h.fixed(landing.initial_clearance);
            h.fixed(landing.remaining);
        }
    }
}

impl Colonies {
    pub(crate) fn flight_record(&self) -> &Flights {
        &self.flights
    }

    pub(crate) fn restore_flights(&mut self, flights: Flights, units: &Entities, db: Option<&ContentDb>) -> Option<()> {
        if flights.is_empty() { return Some(()); }
        let db = db?;
        let ship = |id| units.get(id).filter(|u| db.unit(u.def).and_then(|d| pod_of(db, d)).is_some_and(|pod| pod.speed > Fixed::ZERO));
        let planet = |id| units.get(id).and_then(|u| db.unit(u.def)).is_some_and(|d| d.planet_role == Some(PlanetRole::Producer));
        for (&id, landing) in &flights.landings {
            if ship(id).is_none() || !planet(landing.planet) || !self.planets.contains_key(&landing.planet)
                || landing.remaining <= Fixed::ZERO || landing.remaining > landing.initial_clearance
                || self.ships.contains_key(&id)
            {
                return None;
            }
        }
        for (&id, pods) in &flights.pods {
            let owner = ship(id)?.owner;
            let target = flights.landings.get(&id).map(|landing| landing.planet)
                .or_else(|| self.ships.get(&id).filter(|p| p.active).map(|p| p.planet))?;
            if pods.is_empty() || pods.iter().any(|p| p.planet != target || p.owner != owner
                || p.payload <= Fixed::ZERO || p.payload > Fixed::from_int(super::SCRIPT_LIMIT))
            {
                return None;
            }
        }
        self.flights = flights;
        Some(())
    }
}

fn slow_fraction(clearance: Fixed, range: Fixed) -> Fixed {
    if range <= Fixed::ZERO || clearance >= range { return Fixed::ONE; }
    (clearance.max(Fixed::ZERO) / range * Fixed::from_int(30) + Fixed::ONE) / Fixed::from_int(31)
}

/// Maximum crew from the planet's current civilian-population band (native Planet::SetPopulation).
pub(super) fn garrison_limit(population: Fixed, rules: &PopulationRules) -> Fixed {
    let max = if population <= Fixed::ZERO {
        0
    } else if population < Fixed::ONE {
        100
    } else if population < rules.cap(2) {
        1000
    } else if population < rules.cap(3) {
        2000
    } else if population < rules.cap(4) {
        3000
    } else {
        5000
    };
    Fixed::from_int(max)
}

impl Sim {
    pub(super) fn step_colony_flights(&mut self, db: &ContentDb, rules: &PopulationRules) {
        let tick_rate = Fixed::from_int(TICK_HZ as i32);
        for (ship, mut pods) in std::mem::take(&mut self.colonies.flights.pods) {
            let Some(craft) = self.units.get(ship).filter(|u| alive(u)) else { continue };
            let Some(pod) = db.unit(craft.def).and_then(|d| pod_of(db, d)) else { continue };
            pods.retain_mut(|flight| {
                let Some(planet) = self.units.get(flight.planet).filter(|u| alive(u)) else { return false };
                let Some(def) = db.unit(planet.def) else { return false };
                let d = distance(flight.pos, planet.pos);
                let surface = d - def.class_radius();
                let step = (pod.speed / tick_rate) * slow_fraction(surface, pod.orbit_range);
                if surface <= step {
                    // The shields take the pod with everyone aboard (read from the executable, static).
                    let stopped = !pod.ignores_shield && planet.shields.max > Fixed::ZERO && planet.shields.now[0] > Fixed::ZERO;
                    if !stopped && (planet.owner == NEUTRAL || planet.owner == flight.owner) {
                        let row = self.colonies.planets.entry(flight.planet).or_insert(PlanetRow { population: Fixed::ZERO, colonizer: None });
                        row.population = (row.population + flight.payload).max(Fixed::ZERO).min(rules.cap(def.planet_max_population));
                    }
                    return false;
                }
                let ratio = step / d;
                flight.pos = Vec3 {
                    x: flight.pos.x + (planet.pos.x - flight.pos.x) * ratio,
                    y: flight.pos.y + (planet.pos.y - flight.pos.y) * ratio,
                    z: flight.pos.z + (planet.pos.z - flight.pos.z) * ratio,
                };
                true
            });
            if !pods.is_empty() { self.colonies.flights.pods.insert(ship, pods); }
        }

        for (ship, mut landing) in std::mem::take(&mut self.colonies.flights.landings) {
            let Some(craft) = self.units.get(ship).filter(|u| alive(u)) else {
                self.colonies.flights.remove_pods(ship);
                continue;
            };
            let Some(planet) = self.units.get(landing.planet).filter(|u| alive(u)) else {
                self.set_target(ship, None);
                self.colonies.flights.remove_pods(ship);
                continue;
            };
            let radius = db.unit(planet.def).map_or(Fixed::ZERO, sta_content::UnitDef::class_radius);
            let step = Fixed::from_int(10) / tick_rate * slow_fraction(landing.remaining, landing.initial_clearance);
            landing.remaining = landing.remaining - step;
            if landing.remaining <= Fixed::ZERO {
                self.retire(ship);
                continue;
            }
            // Follow the shrinking circle with the ordinary movement model. The descent's
            // remaining clearance is independent of course corrections and avoidance.
            let to = orbit_point(planet.pos, craft.pos, radius + landing.remaining, craft.stats.too_close_to_turn);
            self.set_target(ship, to);
            self.colonies.flights.landings.insert(ship, landing);
        }
    }

    pub(super) fn begin_colony_landing(
        &mut self, ship: EntityId, planet: EntityId, owner: PlayerId, planet_owner: PlayerId,
        clearance: Fixed, rules: &PopulationRules,
    ) {
        self.colonies.end_process_keeping(ship, false, true);
        if planet_owner != owner && !self.hand_planet(planet, owner) {
            self.colonies.flights.remove_pods(ship);
            return;
        }
        if let Some([crew, _]) = self.units.get(ship).and_then(|unit| unit.crew) {
            self.add_planet_garrison(planet, crew, rules);
        }
        if clearance <= Fixed::ZERO {
            self.retire(ship);
        } else {
            self.colonies.flights.landings.insert(ship, Landing { planet, initial_clearance: clearance, remaining: clearance });
        }
    }
}
