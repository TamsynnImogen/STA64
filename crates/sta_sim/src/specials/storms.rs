//! Ion storms beyond the weapon that raises one ([`super::stock`]).
//!
//! - **Every storm lives the same life** ([`rules::every_storm_runs_its_life`]): it grows, holds for its `lifeTimer`,
//!   shrinks and goes, whoever made it. One a map, a script or a replacement placed has no weapon's effect to time it:
//!   its pending expiry (`start_effects`) does, and its phase follows from the steps it has left.
//! - **A new storm closes those it overlaps** ([`rules::a_new_storm_closes_others`]): every other storm whose centre
//!   lies inside the new one's `effectRadius`, whatever its height, starts to shrink at once from the size it has.

use sta_content::ContentDb;
use sta_content::stock_special::{FieldKind, Hazard, StormGrowth};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick, Vec3};

use super::field_time::{field, storm_hold};
use super::stock::Status;
use super::Shot;
use crate::Sim;
use crate::specials::rules;
use crate::world::{Entity, NEUTRAL};

/// The hazard and growth of `unit`, if it is an ion storm.
fn storm_of(db: &ContentDb, unit: &Entity) -> Option<(Hazard, StormGrowth)> {
    let hazard = db.unit(unit.def)?.special_hazard?;
    Some((hazard, hazard.storm?))
}

/// The count at which a storm that holds for `hold` steps and has `left` steps to live is drawn. It never has fewer
/// steps left than its count, so one that was told to close early shrinks from the count it had.
fn count_with_left(storm: &StormGrowth, hold: Tick, left: Tick) -> Tick {
    let grown = storm.life(hold).saturating_sub(left).saturating_add(1);
    grown.min(Tick::from(storm.steps) + 1).min(left).max(1)
}

/// The start and end of a weapon's storm that begins to shrink at `now`. Its phases follow from the two, so one that is
/// still growing gets the start a storm without a hold would have had. In the first moments of a match that start would
/// lie before the match; the storm then goes on time but is drawn growing.
fn closing(storm: &StormGrowth, started: Tick, until: Tick, now: Tick) -> (Tick, Tick) {
    let Some(count) = storm.count_at(now.saturating_sub(started), storm_hold(storm, started, until)) else { return (started, until) };
    let end = now.saturating_add(Tick::from(count));
    if until <= end {
        return (started, until);
    }
    let grown = count > storm.steps;
    (if grown { started } else { end.saturating_sub(storm.life(0)) }, end)
}

/// `at` lies less than `radius` from `centre` on the map plane.
fn under(centre: Vec3, radius: Fixed, at: Vec3) -> bool {
    let square = |v: Fixed| i128::from(v.to_bits()) * i128::from(v.to_bits());
    square(at.x - centre.x) + square(at.z - centre.z) < square(radius)
}

/// The steps from its appearance to its removal of an object of class `def` that is an ion storm no weapon made.
pub(crate) fn placed_storm_life(db: &ContentDb, def: &sta_content::UnitDef) -> Option<Tick> {
    let hazard = def.special_hazard.filter(|_| rules::every_storm_runs_its_life(db.profile()))?;
    Some(hazard.storm?.life(hazard.lifetime))
}

impl Sim {
    /// The storms no weapon made, with the steps each has left.
    fn placed_storms<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = (&'a Entity, Hazard, StormGrowth, Tick)> + 'a {
        let live = rules::every_storm_runs_its_life(db.profile());
        self.start_effects.expiries().filter(move |_| live).filter_map(move |(id, at)| {
            let unit = self.units.get(id)?;
            let (mut hazard, storm) = storm_of(db, unit)?;
            // A script's write of the storm's counter replaces its class's hold.
            hazard.lifetime = self.script_fields.storm_holds.get(&id).copied().unwrap_or(hazard.lifetime);
            Some((unit, hazard, storm, at.saturating_sub(self.clock)))
        })
    }

    /// Each storm no weapon made with its phase as the loader numbers it and the steps it still holds.
    pub(super) fn placed_storm_counts<'a>(&'a self, db: &'a ContentDb) -> impl Iterator<Item = (EntityId, u8, Tick)> + 'a {
        self.placed_storms(db).map(|(unit, hazard, storm, left)| {
            let (grow, hold) = (Tick::from(storm.steps), hazard.lifetime);
            let age = storm.life(hold).saturating_sub(left);
            let (state, held) = if left <= grow {
                (1, 0)
            } else if age <= grow {
                (3, hold)
            } else {
                (2, grow.saturating_add(hold).saturating_sub(age))
            };
            (unit.id, state, held)
        })
    }

    /// A script writes the counter of a storm no weapon made: it holds `steps` more (from the end
    /// of its growth while it grows). False for a shrinking one and for anything else.
    pub(super) fn time_placed_storm(&mut self, db: &ContentDb, id: EntityId, steps: Tick) -> bool {
        let found = self.placed_storms(db).find(|(unit, ..)| unit.id == id).map(|(_, hazard, storm, left)| (hazard.lifetime, storm, left));
        let Some((hold, storm, left)) = found else { return false };
        let grow = Tick::from(storm.steps);
        if left <= grow {
            return false;
        }
        let age = storm.life(hold).saturating_sub(left);
        let new = if age <= grow { steps } else { (age - grow).saturating_add(steps) };
        // The storm appeared `storm.life(hold)` steps before it goes; only the hold moves its end.
        let end = self.clock.saturating_add(left).saturating_add(new).saturating_sub(hold);
        self.script_fields.storm_holds.insert(id, new);
        self.start_effects.move_expiry(id, end)
    }

    /// The model scale of every field that has one of its own, by unit.
    pub(crate) fn field_scales(&self, db: &ContentDb) -> Vec<(EntityId, Fixed)> {
        let mut scales = self.specials.field_model_scales(db, &self.units, self.clock);
        scales.extend(self.placed_storms(db).map(|(unit, hazard, storm, left)| {
            let count = count_with_left(&storm, hazard.lifetime, left);
            (unit.id, storm.step_size * Fixed::from_int(i32::try_from(count).unwrap_or(i32::MAX)))
        }));
        scales.sort_unstable_by_key(|row| row.0);
        scales
    }

    /// The damage of the storms no weapon made: what a weapon's storm does, by nobody. A shrinking one does none.
    /// INTERIM: without a weapon there is no casualty law, so it takes shields and hull but no crew.
    pub(crate) fn step_placed_storms(&mut self, db: &ContentDb) {
        let harming: Vec<(Shot, Hazard)> = self.placed_storms(db)
            .filter(|(_, _, storm, left)| *left > Tick::from(storm.steps))
            .map(|(unit, hazard, _, left)| {
                // The storm's own class stands for the weapon: a hit without one is an explosion ring's.
                let shot = Shot {
                    source: EntityId::NONE, owner: NEUTRAL, target: unit.id, weapon: unit.def, at: unit.pos,
                    expires: self.clock.saturating_add(left), aim: EntityId::NONE,
                };
                (shot, hazard)
            })
            .collect();
        for (shot, hazard) in harming {
            self.stock_area_damage(shot, hazard.radius, hazard.damage / Fixed::from_int(TICK_HZ as i32), |_| true);
        }
    }

    /// `new` has just appeared: if it is an ion storm, those it overlaps start to shrink.
    pub(crate) fn close_overlapped_storms(&mut self, db: &ContentDb, new: EntityId) {
        if !rules::a_new_storm_closes_others(db.profile()) {
            return;
        }
        let Some((centre, radius)) = self.units.get(new).and_then(|u| Some((u.pos, storm_of(db, u)?.0.radius))) else { return };
        let now = self.clock;
        let units = &self.units;
        let overlapped = |id: EntityId| units.get(id).filter(|u| id != new && under(centre, radius, u.pos)).and_then(|u| storm_of(db, u));
        for effect in &mut self.specials.a2.effects {
            let Some((FieldKind::IonStorm, started)) = field(db, effect) else { continue };
            let Some((_, storm)) = overlapped(effect.target) else { continue };
            let (started, until) = closing(&storm, started, effect.until, now);
            effect.status = super::Status::Stock(Status::Field { started });
            effect.until = until;
        }
        let ends: Vec<(EntityId, Tick)> = self.placed_storms(db)
            .filter(|(unit, ..)| overlapped(unit.id).is_some())
            .map(|(unit, hazard, storm, left)| (unit.id, now.saturating_add(count_with_left(&storm, hazard.lifetime, left))))
            .collect();
        for (id, at) in ends {
            self.start_effects.move_expiry(id, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closing storm shrinks one count per step from the count it has, whatever phase it was in.
    #[test]
    fn a_closing_storm_shrinks_from_its_count() {
        let storm = StormGrowth::new(Some(5.0), None);
        let (born, hold) = (100, 10);
        let until = born + storm.life(hold);
        for (age, counts) in [(0, vec![1]), (2, vec![3, 2, 1]), (4, vec![5, 4, 3, 2, 1]), (9, vec![5, 4, 3, 2, 1]), (16, vec![3, 2, 1])] {
            let now = born + age;
            let (started, end) = closing(&storm, born, until, now);
            assert!(started <= now && end > started, "a snapshot takes it");
            let drawn: Vec<u32> = (now..end).map(|t| storm.count_at(t - started, storm_hold(&storm, started, end)).unwrap()).collect();
            assert_eq!(drawn, counts, "aged {age}");
            // The same storm without a weapon, by its steps left.
            let left = storm.life(hold) - age;
            let count = count_with_left(&storm, hold, left);
            let drawn: Vec<u32> = (1..=count).rev().map(|left| count_with_left(&storm, hold, left) as u32).collect();
            assert_eq!(drawn, counts, "aged {age}, placed");
        }
    }
}
