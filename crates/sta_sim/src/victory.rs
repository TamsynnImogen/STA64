//! Victory and elimination (SIM-13).
//!
//! Rules:
//! - A seat is *alive* while it owns at least one craft or finished station. Resources,
//!   projectiles and props never count, nor does a station under construction, which is no craft in the
//!   originals until it is finished (read from the executables, static).
//! - Elimination is checked for a seat on the tick it loses a unit to damage,
//!   or after a command batch transfers away one of its craft/stations.
//!   Capture candidates require a configured seat; same-batch recovery survives
//!   (so a seat that starts with nothing is never eliminated). When the seat
//!   has no craft or station left, it gets one [`SimEvent::PlayerEliminated`]
//!   and joins the eliminated set for good.
//! - A derelict does not keep its seat in the match, nor does a replacement result still warping in
//!   (it has no side until it arrives): outside scripted missions the originals leave both out of
//!   their last-seat test, which they run on every update (Armada I, the Armada II family; read from
//!   the executables, static). Such a seat is *stranded*. While the other seats still fight each
//!   other it is only left out: it keeps its orders and counts again once one of its derelicts is
//!   crewed or a result arrives. Once the seats that do count are all allied the match is over, and
//!   the stranded seats are eliminated then ([`Sim::check_stranded_seats`]). With stranded seats
//!   alone left nobody has won and the match goes on (Armada II family; read from the executable,
//!   static): a seat that then loses everything, its last derelict towed away included, is
//!   *undecided*. It is eliminated once a seat counts again, or once no seat has anything left.
//!   The test runs at the end of the tick, after the match modes that eliminate a seat.
//! - The game is over when at most one team has seats left that are not
//!   eliminated, and at least one seat has been eliminated.
//!   The seam has no game-over event, so [`Sim::winners`] is the query.
//! - Commands from eliminated seats are rejected.
//!
//! Stock Armada II's Collect Latinum maps also end when a team's combined
//! available Latinum reaches the amount in its map metadata.
//! Colonize Planets maps end when a team owns a majority of the playable
//! planets present at map load.
//!
//! Profile differences: Collect Latinum, Colonize Planets and Assault are
//! Armada II (`Sta2Classic`) modes, set up from the map's objective; Armada I
//! (`Sta1Classic`) multiplayer uses [`ArmadaOneVictory`], where the surviving
//! seats win once they are all mutual allies (and, in Alliances mode, have all
//! agreed to share the win). Each of these modes latches its first result:
//! once its `winners` is set it never changes. Elimination is permanent too, but
//! the elimination result is worked out afresh on each query.
//!
//! [`Sim::winners`] asks the modes in a fixed order (Collect Latinum, Colonize
//! Planets, Assault, then elimination) and returns the first result. Every
//! mode's state is in the digest (`hash_into`) and the snapshot. The `valid`
//! checks reject a restored snapshot whose mode state could not have come from
//! play: wrong profile, unsorted or unknown seats, a result without a deadline.
//!
//! All of it is one part of the simulation, [`Objectives`]. Only this folder reaches its fields.
//!
//! [`Sim::winners`]: crate::Sim::winners

pub mod a1_hero_flags;
pub(crate) mod capture_flag;
mod defend_planet;
mod objectives;

pub(crate) use objectives::{Objectives, ObjectivesRec};

use crate::event::SimEvent;
use crate::setup::ArmadaOneDiplomacy;
use crate::warp_in::WarpIns;
use crate::world::{Entities, EntityKind, Fnv};
use serde::{Deserialize, Serialize};
use crate::relations::Diplomacy;
use sta_core::{EntityId, Fixed, PlayerId, TeamId};

/// The set of planets the match started with and its first majority result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanetMajority {
    planets: Vec<EntityId>,
    pub winners: Option<Vec<PlayerId>>,
}

impl PlanetMajority {
    /// Planets a team must own to win: a strict majority of those present at map load.
    pub fn required(&self) -> usize {
        self.planets.len() / 2 + 1
    }

    pub(crate) fn valid(&self, sim: &crate::Sim) -> bool {
        sim.content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic)
            && self.planets.windows(2).all(|pair| pair[0] < pair[1])
            && self.planets.iter().all(|id| *id != EntityId::NONE && *id < sim.units.next_id())
            && self.winners.as_ref().is_none_or(|winners| {
                !winners.is_empty() && winners.windows(2).all(|pair| pair[0] < pair[1])
                    && winners.iter().all(|p| sim.players.iter().any(|(id, _)| p == id))
            })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("colonize planets");
        h.u64(self.planets.len() as u64);
        for planet in &self.planets {
            h.u64(u64::from(planet.0));
        }
        let winners = self.winners.as_deref().unwrap_or_default();
        h.u64(winners.len() as u64);
        for winner in winners {
            h.u64(u64::from(winner.0));
        }
    }
}

/// Armada II Assault. Team 0 survives the deadline or wins through elimination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assault {
    pub duration: Fixed,
    pub winners: Option<Vec<PlayerId>>,
}

impl Assault {
    /// Snapshot check: Armada II only, a non-negative deadline, and a result only when
    /// there is a deadline, naming team 0 seats in ascending order.
    pub(crate) fn valid(&self, sim: &crate::Sim) -> bool {
        self.duration >= Fixed::ZERO
            && sim.content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic)
            && self.winners.as_ref().is_none_or(|winners| {
                self.duration > Fixed::ZERO && !winners.is_empty()
                    && winners.windows(2).all(|pair| pair[0] < pair[1])
                    && winners.iter().all(|p| sim.players.contains(&(*p, TeamId(0))))
            })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("assault");
        h.u64(self.duration.to_bits() as u64);
        let winners = self.winners.as_deref().unwrap_or_default();
        h.u64(winners.len() as u64);
        for winner in winners {
            h.u64(u64::from(winner.0));
        }
    }
}

/// A map-authored Collect Latinum game. The first result is permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectLatinum {
    pub goal: Fixed,
    /// All active seats on the qualifying teams, sorted by seat id.
    pub winners: Option<Vec<PlayerId>>,
}

impl CollectLatinum {
    /// The mode for a map whose goal is positive; a zero or negative goal means no such mode.
    pub(crate) fn new(goal: Fixed) -> Option<Self> {
        (goal > Fixed::ZERO).then_some(Self { goal, winners: None })
    }

    pub(crate) fn valid(&self, players: &[(PlayerId, TeamId)]) -> bool {
        self.goal > Fixed::ZERO
            && self.winners.as_ref().is_none_or(|winners| {
                !winners.is_empty()
                    && winners.windows(2).all(|w| w[0] < w[1])
                    && winners.iter().all(|p| players.iter().any(|(id, _)| p == id))
            })
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.str("collect latinum");
        h.u64(self.goal.to_bits() as u64);
        if let Some(winners) = &self.winners {
            h.u64(winners.len() as u64);
            for player in winners {
                h.u64(u64::from(player.0));
            }
        } else {
            h.u64(0);
        }
    }
}

/// The eliminated seats, ascending id. In the digest once non-empty.
#[derive(Debug, Clone, Default)]
pub struct Victory {
    eliminated: Vec<PlayerId>,
    /// Seats that lost everything while only stranded seats were left, ascending: out once somebody
    /// has won. Saved in a record of its own, and in the digest once any exists.
    undecided: Vec<PlayerId>,
    pub(crate) armada_one: Option<ArmadaOneVictory>,
}

/// Armada I multiplayer outcome. The original latches the surviving seats
/// when they are all mutual allies and, in Alliances mode, have all opted in
/// to an allied win (read from the executable, static).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmadaOneVictory {
    pub mode: ArmadaOneDiplomacy,
    consent: u8,
    pub winners: Option<u8>,
}

impl ArmadaOneVictory {
    fn seat_bit(player: PlayerId) -> u8 {
        1_u8.checked_shl(u32::from(player.0)).unwrap_or(0)
    }

    /// Whether `player` may share an allied win: always in Teams mode, and in
    /// Alliances mode only once the seat has opted in.
    pub fn allows(&self, player: PlayerId) -> bool {
        player.is_player() && (self.mode == ArmadaOneDiplomacy::Teams || self.consent & Self::seat_bit(player) != 0)
    }

    /// Whether `player` is among the winners; `None` while the game is not over.
    pub fn won(&self, player: PlayerId) -> Option<bool> {
        self.winners.map(|mask| mask & Self::seat_bit(player) != 0)
    }

    pub(crate) fn new(mode: ArmadaOneDiplomacy) -> Self {
        Self { mode, consent: 0, winners: None }
    }

    fn set_consent(&mut self, player: PlayerId, allow: bool) {
        let bit = Self::seat_bit(player);
        self.consent = if allow { self.consent | bit } else { self.consent & !bit };
    }

    pub(crate) fn valid(&self, sim: &crate::Sim) -> bool {
        if !sim.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic) {
            return false;
        }
        let active = sim.players.iter().filter(|(p, _)| sim.idle_seats.binary_search(p).is_err())
            .fold(0, |mask, &(p, _)| mask | Self::seat_bit(p));
        (self.mode == ArmadaOneDiplomacy::Alliances || self.consent == 0)
            && self.consent & !active == 0
            && self.winners.is_none_or(|winners| winners & !active == 0
                && (winners.count_ones() < 2 || self.mode == ArmadaOneDiplomacy::Teams || winners & !self.consent == 0))
    }
}

/// Snapshot row (SIM-10 must carry it).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VictoryRec {
    pub eliminated: Vec<u8>,
}

impl Victory {
    /// Nothing recorded yet: no seat eliminated and no Armada I mode. An empty one is left
    /// out of the digest.
    pub fn is_empty(&self) -> bool {
        self.eliminated.is_empty() && self.undecided.is_empty() && self.armada_one.is_none()
    }

    /// Whether `p` has lost everything: eliminated, or waiting for the match to be decided.
    pub(crate) fn is_out(&self, p: PlayerId) -> bool {
        self.is_eliminated(p) || self.undecided.contains(&p)
    }

    /// The undecided seats for the snapshot.
    pub(crate) fn undecided(&self) -> &[PlayerId] {
        &self.undecided
    }

    /// Snapshot check of the undecided seats: ascending, of `players` and not eliminated.
    fn undecided_valid(&self, players: &[(PlayerId, TeamId)]) -> bool {
        self.undecided.windows(2).all(|w| w[0] < w[1])
            && self.undecided.iter().all(|&p| players.iter().any(|&(id, _)| id == p) && !self.is_eliminated(p))
    }

    /// Whether `p` has been eliminated (permanent).
    pub fn is_eliminated(&self, p: PlayerId) -> bool {
        self.eliminated.binary_search(&p).is_ok()
    }

    /// The eliminated seats, ascending id.
    pub fn eliminated(&self) -> &[PlayerId] {
        &self.eliminated
    }

    /// Whether `p` still owns a craft or a finished station, derelict or not, or has one warping in.
    fn has_assets(
        units: &Entities, db: Option<&sta_content::ContentDb>, flights: &WarpIns, p: PlayerId,
        previous: &impl Fn(&crate::world::Entity) -> Option<PlayerId>,
    ) -> bool {
        flights.any_of(p) || units.iter().any(|u| Self::counts_as_asset(db, u) && previous(u).unwrap_or(u.owner) == p)
    }

    /// Whether the unit keeps its owner alive: a craft or finished station whose definition
    /// does not exclude it from victory (`fleet_policy.excluded_from_victory`).
    pub(crate) fn counts_as_asset(db: Option<&sta_content::ContentDb>, unit: &crate::world::Entity) -> bool {
        matches!(unit.kind, EntityKind::Craft | EntityKind::Station) && !unit.is_unfinished()
            && !db.and_then(|db| db.unit(unit.def)).is_some_and(|def| def.fleet_policy.excluded_from_victory)
    }

    /// Eliminate those of `lost` (seats that lost a unit this tick) that have
    /// nothing left, ascending id, once each. `undecided`: only stranded seats are left, so they
    /// wait for the match to be decided ([`crate::Sim::only_stranded_seats_left`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step(
        &mut self,
        units: &Entities,
        db: Option<&sta_content::ContentDb>,
        flights: &WarpIns,
        lost: &mut Vec<PlayerId>,
        undecided: bool,
        events: &mut Vec<SimEvent>,
        previous: impl Fn(&crate::world::Entity) -> Option<PlayerId>,
    ) {
        lost.sort();
        lost.dedup();
        for &p in lost.iter() {
            if self.is_eliminated(p) || Self::has_assets(units, db, flights, p, &previous) {
                continue;
            }
            self.take_out(p, undecided, events);
        }
    }

    /// Takes `player` out: eliminated, or `undecided` while nobody can win.
    fn take_out(&mut self, player: PlayerId, undecided: bool, events: &mut Vec<SimEvent>) {
        if !undecided {
            self.eliminate(player, events);
        } else if let Err(at) = self.undecided.binary_search(&player) {
            self.undecided.insert(at, player);
        }
    }

    /// Marks `player` eliminated and emits [`SimEvent::PlayerEliminated`], once; a
    /// repeated call does nothing.
    pub(crate) fn eliminate(&mut self, player: PlayerId, events: &mut Vec<SimEvent>) {
        if let Err(at) = self.eliminated.binary_search(&player) {
            self.eliminated.insert(at, player);
            events.push(SimEvent::PlayerEliminated { player });
        }
    }

    /// The seats of the one team left, once the game is over.
    pub fn winners(&self, dip: Diplomacy<'_>) -> Option<Vec<PlayerId>> {
        let players = dip.players;
        if let Some(mode) = self.armada_one {
            return mode.winners.map(|mask| players.iter().filter_map(|&(p, _)| {
                (mask & ArmadaOneVictory::seat_bit(p) != 0).then_some(p)
            }).collect());
        }
        if self.eliminated.is_empty() {
            return None;
        }
        // Over when every pair of survivors are mutual allies (confirmed Ally,
        // read from the executable); without mission relations that is one team.
        let alive: Vec<PlayerId> = players.iter().filter(|(p, _)| !self.is_eliminated(*p)).map(|&(p, _)| p).collect();
        if alive.iter().any(|&a| alive.iter().any(|&b| !dip.confirmed_ally(a, b))) {
            return None;
        }
        Some(alive)
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        h.u64(self.eliminated.len() as u64);
        for p in &self.eliminated {
            h.u64(p.0 as u64);
        }
        if !self.undecided.is_empty() {
            h.str("undecided seats");
            h.u64(self.undecided.len() as u64);
            for p in &self.undecided {
                h.u64(u64::from(p.0));
            }
        }
        if let Some(mode) = self.armada_one {
            h.str("Armada I multiplayer diplomacy");
            h.u64(u64::from(mode.mode == ArmadaOneDiplomacy::Teams));
            h.u64(u64::from(mode.consent));
            h.u64(mode.winners.map_or(0, |mask| u64::from(mask) + 1));
        }
    }

    /// The eliminated seats for the snapshot. The Armada I mode is not part of this row.
    pub fn to_rec(&self) -> VictoryRec {
        let Victory {
            eliminated,
            // Records of their own.
            undecided: _,
            armada_one: _,
        } = self;
        VictoryRec {
            eliminated: eliminated.iter().map(|p| p.0).collect(),
        }
    }

    /// Rebuilds from a snapshot row, sorting and de-duplicating the seats.
    pub fn from_rec(r: &VictoryRec) -> Victory {
        let mut eliminated: Vec<PlayerId> = r.eliminated.iter().map(|&p| PlayerId(p)).collect();
        eliminated.sort();
        eliminated.dedup();
        Victory { eliminated, undecided: Vec::new(), armada_one: None }
    }
}

impl crate::Sim {
    /// [`Objectives::set_allied_victory`] for the seats of this match.
    pub(crate) fn set_allied_victory(&mut self, player: PlayerId, allow: bool) -> bool {
        self.objectives.set_allied_victory(player, allow, &self.players, &self.idle_seats)
    }

    /// Armada I: latches the winners once at most one seat has finished, living craft
    /// or stations, or once all such seats are mutual allies (in Alliances mode, all
    /// opted in). Idle seats are left out.
    pub(crate) fn check_armada_one_victory(&mut self) {
        let Some(mode) = &mut self.objectives.seats.armada_one else { return };
        if mode.winners.is_some() {
            return;
        }
        let configured = self.players.iter().filter(|(p, _)| self.idle_seats.binary_search(p).is_err())
            .fold(0, |mask, &(p, _)| mask | ArmadaOneVictory::seat_bit(p));
        let alive = self.units.iter().filter(|u| Victory::counts_as_asset(self.content.as_deref(), u)
            && !u.flags.contains(crate::view::UnitFlags::DYING)
            // The original skips derelicts here (read from the executable, static).
            && !self.subsystems.get(u.id).is_some_and(|row| row.derelict))
            .fold(0, |mask, u| mask | ArmadaOneVictory::seat_bit(u.owner)) & configured;
        if alive.count_ones() > 1 {
            if mode.mode == ArmadaOneDiplomacy::Alliances && alive & !mode.consent != 0 {
                return;
            }
            let dip = Diplomacy::new(&self.players, &self.relations);
            let survivors = self.players.iter().filter(|(p, _)| alive & ArmadaOneVictory::seat_bit(*p) != 0);
            if survivors.clone().any(|&(a, _)| survivors.clone().any(|&(b, _)| !dip.confirmed_ally(a, b))) {
                return;
            }
        }
        mode.winners = Some(alive);
    }

    /// The seats not eliminated, as (stranded, in play) (module docs); a seat that never had
    /// anything, so that it was never taken out, counts as in play. `None` where no seat can be
    /// stranded: without a derelict or a flight, in a scripted mission, whose script alone ends it,
    /// under [`ArmadaOneVictory`], which has its own test, and in Native, which keeps STA64's rule
    /// that a derelict counts.
    fn seat_standing(&self) -> Option<(Vec<PlayerId>, Vec<PlayerId>)> {
        let db = self.content.as_deref().filter(|db| db.profile().is_original_game())?;
        if self.scripted_mission || self.objectives.seats.armada_one.is_some() {
            return None;
        }
        let owner = |unit: &crate::world::Entity| self.specials.temporarily_controlled_by(unit, self.clock).unwrap_or(unit.owner);
        let derelict = |id| self.subsystems.get(id).is_some_and(|row| row.derelict);
        let assets = || self.units.iter().filter(|unit| Victory::counts_as_asset(Some(db), unit));
        if self.warp_ins.is_empty() && !assets().any(|unit| derelict(unit.id)) {
            return None;
        }
        Some(self.players.iter().map(|&(p, _)| p)
            .filter(|&p| !self.objectives.seats.is_out(p))
            .partition(|&p| !assets().any(|unit| !derelict(unit.id) && owner(unit) == p) && self.has_assets(p)))
    }

    fn has_assets(&self, player: PlayerId) -> bool {
        Victory::has_assets(&self.units, self.content.as_deref(), &self.warp_ins, player,
            &|u: &crate::world::Entity| self.specials.temporarily_controlled_by(u, self.clock))
    }

    /// Armada II family: whether, without those of `lost` that have nothing left, only stranded
    /// seats are left, so that nobody can win now (module docs).
    pub(crate) fn only_stranded_seats_left(&self, lost: &[PlayerId]) -> bool {
        self.content.as_deref().is_some_and(|db| db.profile().is_armada2())
            && self.seat_standing().is_some_and(|(stranded, in_play)| {
                !stranded.is_empty() && in_play.iter().all(|p| lost.contains(p) && !self.has_assets(*p))
            })
    }

    /// Eliminates the undecided and the stranded seats (module docs): the former once a seat is in
    /// play again or none has anything left, the latter once the seats in play are all allied.
    pub(crate) fn check_stranded_seats(&mut self) {
        let mut undecided = std::mem::take(&mut self.objectives.seats.undecided);
        undecided.retain(|&p| !self.has_assets(p));
        self.objectives.seats.undecided = undecided;
        let standing = self.seat_standing();
        if !standing.as_ref().is_some_and(|(stranded, in_play)| in_play.is_empty() && !stranded.is_empty()) {
            for player in std::mem::take(&mut self.objectives.seats.undecided) {
                self.objectives.seats.eliminate(player, &mut self.events);
            }
        }
        let Some((stranded, in_play)) = standing else { return };
        let dip = Diplomacy::new(&self.players, &self.relations);
        if in_play.is_empty() || in_play.iter().any(|&a| in_play.iter().any(|&b| !dip.confirmed_ally(a, b))) {
            return;
        }
        for player in stranded {
            self.objectives.seats.eliminate(player, &mut self.events);
        }
    }

    /// Eliminates those of `lost` (the seats that just lost a unit) that have nothing left.
    pub(crate) fn eliminate_lost_seats(&mut self, mut lost: Vec<PlayerId>) {
        let undecided = self.only_stranded_seats_left(&lost);
        self.objectives.seats.step(&self.units, self.content.as_deref(), &self.warp_ins, &mut lost, undecided, &mut self.events,
            |u| self.specials.temporarily_controlled_by(u, self.clock));
    }

    /// Eliminates `player` if the craft or station just taken from it without a fight was its last.
    pub(crate) fn check_robbed_seat(&mut self, player: PlayerId) {
        if self.players.iter().any(|&(p, _)| p == player) {
            self.eliminate_lost_seats(vec![player]);
        }
    }

    /// Whether `p` has been eliminated.
    pub fn is_eliminated(&self, p: PlayerId) -> bool {
        self.objectives.seats.is_eliminated(p)
    }

    /// The winning seats once only one team is left, else `None`.
    pub fn winners(&self) -> Option<Vec<PlayerId>> {
        self.objectives.winners(Diplomacy::new(&self.players, &self.relations))
    }

    /// Snapshot check of Armada I's multiplayer outcome.
    pub(crate) fn armada_one_victory_valid(&self) -> bool {
        self.objectives.seats.armada_one.is_none_or(|mode| mode.valid(self))
    }

    /// Snapshot check: undecided seats are an Armada II family rule.
    pub(crate) fn undecided_seats_valid(&self) -> bool {
        let seats = &self.objectives.seats;
        (seats.undecided.is_empty() || self.content.as_deref().is_some_and(|db| db.profile().is_armada2()))
            && seats.undecided_valid(&self.players)
    }

    /// Snapshot check of the map's victory mode: at most one is on, and its state is possible. The name of
    /// what is wrong, else `None`. (The Latinum goal has its own check before the match is put together.)
    pub(crate) fn match_modes_fault(&self) -> Option<&'static str> {
        let Objectives { collect_latinum, match_flags, planet_majority, defended_planets, assault, .. } = &self.objectives;
        if !self.match_flags_valid() || collect_latinum.is_some() && !match_flags.is_empty() {
            return Some("invalid Capture the Flag state");
        }
        if planet_majority.as_ref().is_some_and(|mode| {
            !mode.valid(self) || collect_latinum.is_some() || !match_flags.is_empty()
        }) {
            return Some("invalid Colonize Planets state");
        }
        if !self.defended_planets_valid() {
            return Some("invalid Defend Planet state");
        }
        if assault.as_ref().is_some_and(|mode| {
            !mode.valid(self) || collect_latinum.is_some() || planet_majority.is_some()
                || !match_flags.is_empty() || !defended_planets.is_empty()
        }) {
            return Some("invalid Assault state");
        }
        None
    }

    /// What of the recorded setup (`save`) is not the victory mode this match plays, else `None`.
    pub(crate) fn recorded_mode_mismatch(&self, options: &crate::setup::GameOptions, map: &sta_content::MapDef) -> Option<&'static str> {
        let a1_diplomacy = options.armada_one_diplomacy.filter(|_| self.armada1());
        if a1_diplomacy != self.objectives.seats.armada_one.map(|mode| mode.mode) {
            return Some("the Armada I multiplayer diplomacy mode differs");
        }
        let goal = match map.objective {
            sta_content::MapObjective::CollectLatinum { goal }
                if goal > Fixed::ZERO && self.content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic) => Some(goal),
            _ => None,
        };
        if goal != self.objectives.collect_latinum.as_ref().map(|mode| mode.goal) {
            return Some("the map's Latinum goal differs");
        }
        if map.objective != sta_content::MapObjective::CaptureTheFlag && !self.objectives.match_flags.is_empty() {
            return Some("the map has no Capture the Flag rule");
        }
        if map.objective != sta_content::MapObjective::ColonizePlanets && self.objectives.planet_majority.is_some() {
            return Some("the map has no Colonize Planets rule");
        }
        if map.objective != sta_content::MapObjective::DefendPlanet && !self.objectives.defended_planets.is_empty() {
            return Some("the map has no Defend Planet rule");
        }
        let duration = match map.objective {
            sta_content::MapObjective::Assault { duration, .. }
                if self.content.as_ref().is_some_and(|db| db.profile() == sta_content::Profile::Sta2Classic) => Some(duration),
            _ => None,
        };
        if duration != self.objectives.assault.as_ref().map(|mode| mode.duration) {
            return Some("the map's Assault deadline differs");
        }
        None
    }

    /// [`Objectives::check_assault`] at the end of this tick.
    pub(crate) fn check_assault(&mut self) {
        self.objectives.check_assault(self.clock, Diplomacy::new(&self.players, &self.relations), &self.idle_seats);
    }

    /// Removes every craft and station of `player` and eliminates the seat (a mission
    /// objective that takes a whole fleet out).
    pub(crate) fn eliminate_objective_fleet(&mut self, player: PlayerId) {
        let fleet: Vec<_> = self.units.iter().filter(|u| {
            u.owner == player && matches!(u.kind, EntityKind::Craft | EntityKind::Station)
        }).map(|u| u.id).collect();
        for id in fleet {
            self.despawn_eliminated(id);
        }
        let undecided = self.only_stranded_seats_left(&[player]);
        self.objectives.seats.take_out(player, undecided, &mut self.events);
    }

    /// Armada II Colonize Planets: records the colonisable planets present at map load,
    /// which fixes the majority for the whole match.
    pub(crate) fn init_planet_majority(&mut self, setup: &crate::setup::GameSetup) {
        if setup.content.profile() == sta_content::Profile::Sta2Classic
            && setup.map.objective == sta_content::MapObjective::ColonizePlanets
        {
            let planets = self.units.iter().filter(|unit| {
                setup.content.unit(unit.def).is_some_and(|def| def.planet_colonizable)
            }).map(|unit| unit.id).collect();
            self.objectives.planet_majority = Some(PlanetMajority { planets, winners: None });
        }
    }

    /// [`Objectives::check_planet_majority`] for the planets as they are now.
    pub(crate) fn check_planet_majority(&mut self) {
        self.objectives.check_planet_majority(&self.players, |id| {
            self.units.get(id).filter(|unit| !unit.flags.contains(crate::view::UnitFlags::DYING)).map(|unit| unit.owner)
        });
    }

    /// [`Objectives::check_collect_latinum`] for the stocks as they are now.
    pub(crate) fn check_collect_latinum(&mut self) {
        self.objectives.check_collect_latinum(&self.players, &self.idle_seats, |player| self.economy.latinum_stock(player));
    }
}

#[cfg(test)]
#[path = "victory_tests.rs"]
mod tests;
