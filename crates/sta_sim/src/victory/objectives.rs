//! What decides a match, as one part of [`Sim`](crate::Sim): who is out, the map's victory mode and the
//! flags that are carried.
//!
//! The fields are open to the `victory` folder only. The rest of the simulation asks the questions below,
//! and the compiler refuses anything else. The rules that need no units are methods here: they take what
//! they look at (the seats, a stock, a planet's owner), so that a test needs no match. Those that
//! read or move units are methods of `Sim` in the files of this folder.

use std::collections::BTreeMap;

use sta_content::{MapObjective, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Tick};

use super::{ArmadaOneVictory, Assault, CollectLatinum, PlanetMajority, Victory, VictoryRec, a1_hero_flags, capture_flag};
use crate::relations::Diplomacy;
use crate::setup::{ArmadaOneDiplomacy, GameSetup};
use crate::world::Fnv;

#[derive(Debug, Clone, Default)]
pub(crate) struct Objectives {
    /// The eliminated seats, and Armada I's multiplayer outcome.
    pub(super) seats: Victory,
    pub(super) collect_latinum: Option<CollectLatinum>,
    /// Capture the Flag: the flag of each seat.
    pub(super) match_flags: Vec<capture_flag::Flag>,
    /// The named flags of Armada I mission scripts. They end no match by themselves.
    pub(super) a1_hero_flags: Vec<a1_hero_flags::Flag>,
    /// Colonize Planets.
    pub(super) planet_majority: Option<PlanetMajority>,
    /// Defend Planet: the planet each seat must keep.
    pub(super) defended_planets: Vec<(PlayerId, Option<EntityId>)>,
    pub(super) assault: Option<Assault>,
}

/// The state as a snapshot holds it. `snapshot` places each row in the file.
pub(crate) struct ObjectivesRec {
    pub eliminated: VictoryRec,
    pub undecided: Vec<PlayerId>,
    pub armada_one: Option<ArmadaOneVictory>,
    pub collect_latinum: Option<CollectLatinum>,
    pub match_flags: Vec<capture_flag::Flag>,
    pub a1_hero_flags: Vec<a1_hero_flags::Flag>,
    pub planet_majority: Option<PlanetMajority>,
    pub defended_planets: Vec<(PlayerId, Option<EntityId>)>,
    pub assault: Option<Assault>,
}

impl Objectives {
    /// The modes the setup alone decides. Those about units on the map follow once they are placed
    /// (`spawn_match_flags`, `init_planet_majority`, `init_defended_planets`).
    pub(crate) fn of(setup: &GameSetup) -> Self {
        let mut new = Self::default();
        match (setup.content.profile(), &setup.map.objective) {
            (Profile::Sta1Classic, _) => {
                new.seats.armada_one = setup.options.armada_one_diplomacy.map(ArmadaOneVictory::new);
            }
            (Profile::Sta2Classic, MapObjective::CollectLatinum { goal }) => new.collect_latinum = CollectLatinum::new(*goal),
            (Profile::Sta2Classic, MapObjective::Assault { duration, .. }) => {
                new.assault = Some(Assault { duration: *duration, winners: None });
            }
            _ => {}
        }
        new
    }

    #[cfg(test)]
    pub(crate) fn set_latinum_goal(&mut self, goal: Fixed) {
        self.collect_latinum = CollectLatinum::new(goal);
    }

    #[cfg(test)]
    pub(crate) fn eliminate(&mut self, player: PlayerId, events: &mut Vec<crate::SimEvent>) {
        self.seats.eliminate(player, events);
    }

    /// Whether the map has a victory mode of its own, next to the elimination of the others.
    pub(crate) fn special_mode_on(&self) -> bool {
        self.collect_latinum.is_some() || !self.match_flags.is_empty() || self.planet_majority.is_some()
            || !self.defended_planets.is_empty() || self.assault.is_some()
    }

    /// Whether the players may change their stances: not in Armada I's Teams mode.
    pub(crate) fn stances_may_change(&self) -> bool {
        self.seats.armada_one.is_none_or(|mode| mode.mode == ArmadaOneDiplomacy::Alliances)
    }

    /// Who is out, to read.
    pub(crate) fn seats(&self) -> &Victory {
        &self.seats
    }

    pub(crate) fn collect_latinum(&self) -> Option<&CollectLatinum> {
        self.collect_latinum.as_ref()
    }

    pub(crate) fn planet_majority(&self) -> Option<&PlanetMajority> {
        self.planet_majority.as_ref()
    }

    pub(crate) fn defended_planets(&self) -> &[(PlayerId, Option<EntityId>)] {
        &self.defended_planets
    }

    pub(crate) fn assault(&self) -> Option<&Assault> {
        self.assault.as_ref()
    }

    /// The winning seats, by the first of the modes that has a result (module docs of `victory`).
    pub(crate) fn winners(&self, diplomacy: Diplomacy<'_>) -> Option<Vec<PlayerId>> {
        let latched = self.collect_latinum.as_ref().and_then(|mode| mode.winners.as_ref())
            .or_else(|| self.planet_majority.as_ref().and_then(|mode| mode.winners.as_ref()))
            .or_else(|| self.assault.as_ref().and_then(|mode| mode.winners.as_ref()));
        latched.cloned().or_else(|| self.seats.winners(diplomacy))
    }

    /// Armada I Alliances mode: `player` opts in to (or out of) a shared allied win.
    /// Refused (false) outside that mode, after the game is decided, and for an idle
    /// or unknown seat.
    pub(super) fn set_allied_victory(
        &mut self, player: PlayerId, allow: bool, players: &[(PlayerId, TeamId)], idle: &[PlayerId],
    ) -> bool {
        let Some(mode) = &mut self.seats.armada_one else { return false };
        if mode.mode != ArmadaOneDiplomacy::Alliances || mode.winners.is_some() || !player.is_player()
            || idle.binary_search(&player).is_ok() || !players.iter().any(|&(p, _)| p == player)
        {
            return false;
        }
        mode.set_consent(player, allow);
        true
    }

    /// Armada II Assault: once the deadline has passed with no winner by elimination,
    /// team 0's remaining active seats win. `clock` is the tick that ends now.
    pub(super) fn check_assault(&mut self, clock: Tick, diplomacy: Diplomacy<'_>, idle: &[PlayerId]) {
        let Some(mode) = self.assault.as_mut().filter(|mode| mode.winners.is_none() && mode.duration > Fixed::ZERO) else { return };
        let elapsed = i128::from(clock.saturating_add(1)) * i128::from(Fixed::ONE.to_bits());
        let deadline = i128::from(mode.duration.to_bits()) * i128::from(TICK_HZ);
        if elapsed <= deadline || self.seats.winners(diplomacy).is_some() {
            return;
        }
        let winners: Vec<_> = diplomacy.players.iter().filter_map(|&(p, team)| {
            (team == TeamId(0) && !self.seats.is_eliminated(p) && idle.binary_search(&p).is_err()).then_some(p)
        }).collect();
        if !winners.is_empty() {
            mode.winners = Some(winners);
        }
    }

    /// Latches the first team whose non-eliminated seats own [`PlanetMajority::required`] of the
    /// starting planets. `owner` is `None` for a planet that is gone or dying: it does not count.
    pub(super) fn check_planet_majority(
        &mut self, players: &[(PlayerId, TeamId)], owner: impl Fn(EntityId) -> Option<PlayerId>,
    ) {
        let Some(mode) = self.planet_majority.as_mut().filter(|mode| mode.winners.is_none()) else { return };
        let mut totals = BTreeMap::<TeamId, usize>::new();
        for owner in mode.planets.iter().filter_map(|&id| owner(id)) {
            let Some((_, team)) = players.iter().find(|&&(p, _)| p == owner) else { continue };
            if self.seats.is_eliminated(owner) { continue; }
            let count = totals.entry(*team).or_default();
            *count += 1;
            if *count >= mode.required() {
                mode.winners = Some(players.iter().filter_map(|&(p, t)| {
                    (t == *team && !self.seats.is_eliminated(p)).then_some(p)
                }).collect());
                break;
            }
        }
    }

    /// Latches every active seat of each team whose combined Latinum stock has reached
    /// the goal. Eliminated and idle seats neither count towards a total nor win.
    pub(super) fn check_collect_latinum(
        &mut self, players: &[(PlayerId, TeamId)], idle: &[PlayerId], stock: impl Fn(PlayerId) -> Fixed,
    ) {
        let Some(mode) = self.collect_latinum.as_mut().filter(|mode| mode.winners.is_none()) else { return };
        let active = |player: PlayerId| !self.seats.is_eliminated(player) && idle.binary_search(&player).is_err();
        let mut totals = BTreeMap::<TeamId, i128>::new();
        for &(player, team) in players.iter().filter(|(p, _)| active(*p)) {
            *totals.entry(team).or_default() += i128::from(stock(player).to_bits());
        }
        let goal = i128::from(mode.goal.to_bits());
        let winners: Vec<_> = players.iter().filter_map(|&(player, team)| {
            (active(player) && totals.get(&team).is_some_and(|&stock| stock >= goal)).then_some(player)
        }).collect();
        if !winners.is_empty() {
            mode.winners = Some(winners);
        }
    }

    /// Into the match digest, all but the planet majority, which has a later place there. The order is fixed.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        // Every field is named, so that a new one does not compile until it is decided here.
        let Self { seats: _, collect_latinum: _, match_flags: _, a1_hero_flags: _, planet_majority: _, defended_planets: _, assault: _ } = self;
        self.hash_seats_and_latinum(h);
        self.hash_match_flags(h);
        self.hash_defended_planets(h);
        self.hash_assault(h);
        self.hash_a1_hero_flags(h);
    }

    /// Into the roster's section digest, which has an order of its own.
    pub(crate) fn hash_into_roster(&self, h: &mut Fnv) {
        // Every field is named, as in `hash_into`.
        let Self { seats: _, collect_latinum: _, match_flags: _, a1_hero_flags: _, planet_majority: _, defended_planets: _, assault: _ } = self;
        self.hash_seats_and_latinum(h);
        self.hash_match_flags(h);
        self.hash_a1_hero_flags(h);
        self.hash_defended_planets(h);
        self.hash_assault(h);
        self.hash_planet_majority(h);
    }

    fn hash_seats_and_latinum(&self, h: &mut Fnv) {
        if !self.seats.is_empty() {
            self.seats.hash_into(h);
        }
        if let Some(mode) = &self.collect_latinum {
            mode.hash_into(h);
        }
    }

    fn hash_assault(&self, h: &mut Fnv) {
        if let Some(mode) = &self.assault {
            mode.hash_into(h);
        }
    }

    pub(crate) fn hash_planet_majority(&self, h: &mut Fnv) {
        if let Some(mode) = &self.planet_majority {
            mode.hash_into(h);
        }
    }

    pub(crate) fn to_rec(&self) -> ObjectivesRec {
        let Self { seats, collect_latinum, match_flags, a1_hero_flags, planet_majority, defended_planets, assault } = self;
        ObjectivesRec {
            eliminated: seats.to_rec(),
            undecided: seats.undecided().to_vec(),
            armada_one: seats.armada_one,
            collect_latinum: collect_latinum.clone(),
            match_flags: match_flags.clone(),
            a1_hero_flags: a1_hero_flags.clone(),
            planet_majority: planet_majority.clone(),
            defended_planets: defended_planets.clone(),
            assault: assault.clone(),
        }
    }

    /// Takes the saved rows as they are; the snapshot then asks `Sim` whether they can be true
    /// (`armada_one_victory_valid`, `undecided_seats_valid`, `match_modes_fault`).
    pub(crate) fn from_rec(rec: ObjectivesRec) -> Self {
        let ObjectivesRec {
            eliminated, undecided, armada_one, collect_latinum, match_flags, a1_hero_flags, planet_majority, defended_planets, assault,
        } = rec;
        let seats = Victory { undecided, armada_one, ..Victory::from_rec(&eliminated) };
        Self { seats, collect_latinum, match_flags, a1_hero_flags, planet_majority, defended_planets, assault }
    }
}

#[cfg(test)]
#[path = "objectives_tests.rs"]
mod tests;
