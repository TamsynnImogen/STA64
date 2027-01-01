//! The race a planet last lived under (the Roots loader's `Planet.oldRace`).
//!
//! Every Armada II engine keeps a race and a drawn population on a planet and moves both at each update
//! while someone holds it (read from the executable and the loader source, static): the first holder's
//! race is taken at once, with nobody drawn. Under that race the drawn population rises to the planet's
//! at [`MORPH_RATE`] and falls to it at once. Under a holder of another race it falls at that rate, and
//! only once it is gone does the planet take the new race. So `oldRace` names the last holder's race
//! for as long as its people take to leave. A planet nobody holds keeps what it has.
//!
//! The client draws a planet's cities by the same rule from what it sees (`sta64_render`); this is the match's
//! own count, which a script may act on.

use std::collections::BTreeMap;

use sta_content::Profile;
use sta_core::{EntityId, Fixed, TICK_HZ};

use crate::Sim;
use crate::world::{Entities, Fnv, NEUTRAL};

/// People a second: `cfgPLANET_POP_MORPH_RATE`, which no game's `RTS_CFG.h` sets, so the executable's own value
/// (read from the executable, static).
const MORPH_RATE: i32 = 200;

/// The class label of the engine's planets, which carry the race.
const PLANET_CLASS: &str = "planet";

/// Whether a script of `profile` can ask for the race; where none can, nothing is counted.
fn is_asked(profile: Profile) -> bool {
    match profile {
        Profile::Fo4 => true,
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Native => false,
    }
}

/// One planet's race and the people still drawn under it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    race: String,
    people: Fixed,
}

impl Row {
    /// One update under a holder of race `holder`, with `population` on the planet.
    fn step(&mut self, holder: &str, population: Fixed) {
        let step = Fixed::from_int(MORPH_RATE) / Fixed::from_int(TICK_HZ as i32);
        if self.race.eq_ignore_ascii_case(holder) {
            // `<`: at exactly one step short the engine adds the step, which comes to the same.
            self.people = if population - self.people < step { population } else { self.people + step };
            return;
        }
        self.people = self.people - step;
        if self.people < Fixed::ZERO {
            *self = Row { race: holder.to_owned(), people: Fixed::ZERO };
        }
    }
}

/// Every planet that was ever held, ascending id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LastRaces(BTreeMap<EntityId, Row>);

/// The snapshot record: planet, race, people.
pub(crate) type Rows = Vec<(EntityId, String, Fixed)>;

impl LastRaces {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn forget(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    /// Each planet's race, ascending id, for the mission view.
    pub(crate) fn races(&self) -> Vec<(EntityId, String)> {
        self.0.iter().map(|(&id, row)| (id, row.race.clone())).collect()
    }

    pub(crate) fn rows(&self) -> Rows {
        self.0.iter().map(|(&id, Row { race, people })| (id, race.clone(), *people)).collect()
    }

    /// `None` for rows out of order, of a unit that is gone, without a race or with fewer than no people.
    pub(crate) fn restore(rows: Rows, units: &Entities) -> Option<LastRaces> {
        let valid = rows.windows(2).all(|w| w[0].0 < w[1].0)
            && rows.iter().all(|(id, race, people)| units.contains(*id) && !race.is_empty() && *people >= Fixed::ZERO);
        valid.then(|| LastRaces(rows.into_iter().map(|(id, race, people)| (id, Row { race, people })).collect()))
    }

    /// Nothing is hashed while empty.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("last-races-v1");
        h.u64(self.0.len() as u64);
        for (id, Row { race, people }) in &self.0 {
            h.u64(u64::from(id.0));
            h.str(race);
            h.fixed(*people);
        }
    }
}

impl Sim {
    /// One update of every held planet's race, after the colonies' own.
    pub(crate) fn step_last_races(&mut self) {
        let Some(db) = self.content.clone().filter(|db| is_asked(db.profile())) else { return };
        let mut rows = std::mem::take(&mut self.last_races);
        for unit in self.units.iter().filter(|u| u.owner != NEUTRAL) {
            if !db.unit(unit.def).is_some_and(|def| def.class.0.eq_ignore_ascii_case(PLANET_CLASS)) {
                continue;
            }
            let Some(race) = self.seat_race(unit.owner).filter(|race| !race.is_empty()) else { continue };
            let population = self.colonies.planets.get(&unit.id).map_or(Fixed::ZERO, |row| row.population);
            rows.0.entry(unit.id)
                .or_insert_with(|| Row { race: race.to_owned(), people: Fixed::ZERO })
                .step(race, population);
        }
        self.last_races = rows;
    }
}

#[cfg(test)]
#[path = "last_race_tests.rs"]
mod tests;
