//! Armada II's flag is a towable craft. The opposing starbase that receives
//! it eliminates the flag's fleet. An unattended flag can be recovered.

use serde::{Deserialize, Serialize};
use sta_content::MapObjective;
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, Tick, Vec3};

use super::Objectives;
use crate::relations::Diplomacy;
use crate::setup::GameSetup;
use crate::view::UnitFlags;
use crate::world::{EntityKind, Fnv, distance_squared};
use crate::{Sim, SimEvent};

const FLAG_ODF: &str = "zflag";
const CAPTURE_RADIUS_SQUARED: u128 = (250u128 << 32).pow(2);
const RECOVER_RADIUS_SQUARED: u128 = (100u128 << 32).pow(2);
const REHOME_RADIUS_SQUARED: u128 = (500u128 << 32).pow(2);
const REHOME_WINDOW: Tick = 15 * TICK_HZ as Tick;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Flag {
    id: EntityId,
    owner: PlayerId,
    home: Vec3,
    recalled_at: Option<Tick>,
    tug: Option<PlayerId>,
}

impl Flag {
    pub(crate) fn hash_into(self, h: &mut Fnv) {
        h.u64(u64::from(self.id.0));
        h.u64(u64::from(self.owner.0));
        for v in [self.home.x, self.home.y, self.home.z] {
            h.u64(v.to_bits() as u64);
        }
        h.u64(self.recalled_at.map_or(0, |tick| tick.saturating_add(1)));
        h.u64(self.tug.map_or(0, |p| u64::from(p.0) + 1));
    }
}

impl Objectives {
    /// The flags still in play, by seat.
    pub(crate) fn match_flag_view(&self) -> Vec<(PlayerId, EntityId)> {
        self.match_flags.iter().filter(|flag| !self.seats.is_out(flag.owner))
            .map(|flag| (flag.owner, flag.id)).collect()
    }

    pub(super) fn hash_match_flags(&self, h: &mut Fnv) {
        if !self.match_flags.is_empty() {
            h.str("capture the flag");
            h.u64(self.match_flags.len() as u64);
            for flag in &self.match_flags {
                flag.hash_into(h);
            }
        }
    }
}

impl Sim {
    pub(crate) fn spawn_match_flags(&mut self, setup: &GameSetup) {
        if setup.content.profile() != sta_content::Profile::Sta2Classic
            || setup.map.objective != MapObjective::CaptureTheFlag
        {
            return;
        }
        let Some(key) = setup.content.key(FLAG_ODF).filter(|&k| setup.content.unit(k).is_some()) else { return };
        let seats = self.players.clone();
        for (owner, _) in seats {
            let Some(start) = setup.map.start_for(owner.0) else { continue };
            if let Some(id) = self.spawn_unqueued_def(key, owner, start.pos, start.heading) {
                let unit = self.units.get_mut(id).expect("flag just spawned");
                unit.flags = unit.flags.with(UnitFlags::ENGINES_OFF, true);
                self.objectives.match_flags.push(Flag { id, owner, home: start.pos, recalled_at: None, tug: None });
            }
        }
    }

    pub(crate) fn is_match_flag(&self, id: EntityId) -> bool {
        self.objectives.match_flags.iter().any(|flag| flag.id == id)
    }

    pub(crate) fn match_flags_valid(&self) -> bool {
        self.objectives.match_flags.is_empty() || (self.content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic)
            && self.objectives.match_flags.windows(2).all(|pair| pair[0].owner < pair[1].owner && pair[0].id < pair[1].id)
            && self.objectives.match_flags.iter().all(|flag| {
                self.players.iter().any(|&(id, _)| flag.owner == id)
                    && flag.recalled_at.is_none_or(|tick| tick <= self.clock)
                    && flag.tug.is_none_or(|tug| self.players.iter().any(|&(p, _)| p == tug))
                    && flag.id != EntityId::NONE && flag.id < self.units.next_id()
                    && self.units.get(flag.id).is_none_or(|unit| {
                        self.content.as_ref().and_then(|db| db.name(unit.def)) == Some(FLAG_ODF)
                    })
            }))
    }

    pub(crate) fn step_match_flags(&mut self) {
        if self.objectives.match_flags.is_empty() { return; }
        let Some(db) = self.content.clone() else { return };
        for index in 0..self.objectives.match_flags.len() {
            let flag = self.objectives.match_flags[index];
            if self.objectives.seats.is_out(flag.owner) { continue; }
            let Some(unit) = self.units.get(flag.id).filter(|u| !u.flags.contains(UnitFlags::DYING)) else {
                self.eliminate_objective_fleet(flag.owner);
                continue;
            };
            let position = unit.pos;
            let teams = Diplomacy::new(&self.players, &self.relations);
            let towing = self.active_tractor_for(&db, flag.id);
            let mut enemy_tug = None;
            if let Some((ship, slot)) = towing && let Some(tug) = self.units.get(ship) {
                if teams.confirmed(flag.owner, tug.owner) == crate::view::Relation::Enemy {
                    enemy_tug = Some(tug.owner);
                } else {
                    self.release_tractor(ship, slot);
                }
            }
            if flag.tug != enemy_tug {
                if let Some(tug) = flag.tug {
                    self.events.push(SimEvent::FlagTowChanged { owner: flag.owner, tug, towing: false });
                }
                if let Some(tug) = enemy_tug {
                    self.events.push(SimEvent::FlagTowChanged { owner: flag.owner, tug, towing: true });
                }
                self.objectives.match_flags[index].tug = enemy_tug;
            }
            if enemy_tug.is_none() && position != flag.home {
                if flag.recalled_at.is_some_and(|tick| self.clock < tick.saturating_add(REHOME_WINDOW))
                    && distance_squared(position, flag.home) < REHOME_RADIUS_SQUARED
                {
                    self.objectives.match_flags[index].home = position;
                } else if self.units.iter().filter(|u| u.kind == EntityKind::Craft && !self.is_match_flag(u.id)
                    && !u.flags.contains(UnitFlags::DYING) && distance_squared(position, u.pos) < RECOVER_RADIUS_SQUARED)
                    .min_by_key(|u| (distance_squared(position, u.pos), u.id)).is_some_and(|u| u.owner == flag.owner)
                {
                    self.objectives.match_flags[index].recalled_at = Some(self.clock);
                    let unit = self.units.get_mut(flag.id).expect("live flag");
                    unit.pos = flag.home;
                    unit.speed = Fixed::ZERO;
                    unit.target = None;
                    self.events.push(SimEvent::FlagRecovered { owner: flag.owner });
                    continue;
                }
            }
            let teams = Diplomacy::new(&self.players, &self.relations);
            let enemy_base = self.units.iter().filter(|u| !u.is_unfinished() && !u.flags.contains(UnitFlags::DYING)
                && db.unit(u.def).is_some_and(|d| d.is_starbase || d.class.0 == "starbase")
                && distance_squared(position, u.pos) <= CAPTURE_RADIUS_SQUARED)
                .min_by_key(|u| (distance_squared(position, u.pos), u.id))
                .map(|base| base.owner)
                .filter(|&owner| !teams.confirmed_ally(flag.owner, owner));
            if let Some(by) = enemy_base {
                self.events.push(SimEvent::FlagCaptured { owner: flag.owner, by });
                self.eliminate_objective_fleet(flag.owner);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A seat that lost everything while nobody can win yet has no flag any more, so none is listed for it.
    #[test]
    fn the_flag_of_a_seat_that_lost_everything_is_not_listed() {
        let mut objectives = Objectives::default();
        for seat in [1, 2] {
            objectives.match_flags.push(Flag { id: EntityId(u32::from(seat)), owner: PlayerId(seat), home: Vec3::ZERO, recalled_at: None, tug: None });
        }
        assert!(objectives.special_mode_on());
        assert_eq!(objectives.match_flag_view().len(), 2);
        objectives.seats.undecided = vec![PlayerId(1)];
        assert_eq!(objectives.match_flag_view(), [(PlayerId(2), EntityId(2))]);
    }
}
