//! In Armada II's Defend Planet mode each seat must keep the colonizable
//! planet nearest its start. If the map ships with no colonies, those planets
//! start colonized. A seat loses its fleet if it loses its assigned planet.

use std::cmp::Reverse;

use sta_content::{MapObjective, Profile};
use sta_core::{EntityId, Fixed};

use super::Objectives;
use crate::setup::GameSetup;
use crate::view::UnitFlags;
use crate::world::{Fnv, NEUTRAL, distance_squared};
use crate::{Sim, SimEvent};

impl Objectives {
    pub(super) fn hash_defended_planets(&self, h: &mut Fnv) {
        if !self.defended_planets.is_empty() {
            h.str("defend planet");
            h.u64(self.defended_planets.len() as u64);
            for (owner, planet) in &self.defended_planets {
                h.u64(u64::from(owner.0));
                h.u64(u64::from(planet.unwrap_or(EntityId::NONE).0));
            }
        }
    }
}

impl Sim {
    pub(crate) fn init_defended_planets(&mut self, setup: &GameSetup) {
        if setup.content.profile() != Profile::Sta2Classic || setup.map.objective != MapObjective::DefendPlanet {
            return;
        }
        let candidates: Vec<_> = self.units.iter().filter(|unit| {
            setup.content.unit(unit.def).is_some_and(|def| def.planet_colonizable)
        }).map(|unit| (unit.id, unit.pos, unit.owner)).collect();
        let all_neutral = candidates.iter().all(|(_, _, owner)| *owner == NEUTRAL);
        self.objectives.defended_planets = self.players.iter().filter_map(|&(owner, _)| {
            let start = setup.map.start_for(owner.0)?;
            let planet = candidates.iter().min_by_key(|&&(id, pos, _)| {
                (distance_squared(start.pos, pos), Reverse(id))
            }).map(|&(id, _, _)| id);
            Some((owner, planet))
        }).collect();
        if all_neutral {
            for (owner, planet) in self.objectives.defended_planets.clone() {
                if let Some(planet) = planet && self.hand_planet(planet, owner)
                    && let Some(rules) = setup.content.rules().population()
                {
                    self.edit_planet_population(planet, rules.cap(3));
                    self.add_planet_garrison(planet, Fixed::from_int(100), rules);
                }
            }
        }
    }

    pub(crate) fn step_defended_planets(&mut self) {
        for index in 0..self.objectives.defended_planets.len() {
            let (owner, planet) = self.objectives.defended_planets[index];
            let preserved = planet.and_then(|id| self.units.get(id)).is_some_and(|unit| {
                unit.owner == owner && unit.hull[0] > Fixed::ZERO && !unit.flags.contains(UnitFlags::DYING)
            });
            if !preserved && !self.objectives.seats.is_out(owner) {
                self.events.push(SimEvent::DefendedPlanetLost { owner });
                self.eliminate_objective_fleet(owner);
            }
        }
    }

    pub(crate) fn defended_planets_valid(&self) -> bool {
        self.objectives.defended_planets.is_empty() || (
            self.content.as_ref().is_some_and(|db| db.profile() == Profile::Sta2Classic)
                && self.objectives.collect_latinum.is_none() && self.objectives.match_flags.is_empty() && self.objectives.planet_majority.is_none()
                && self.objectives.defended_planets.windows(2).all(|pair| pair[0].0 < pair[1].0)
                && self.objectives.defended_planets.iter().all(|(owner, id)| {
                    self.players.iter().any(|(p, _)| p == owner)
                        && id.is_none_or(|id| id != EntityId::NONE && id < self.units.next_id())
                })
        )
    }
}
