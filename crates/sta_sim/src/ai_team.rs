//! The engine's per-seat AI-team flag as a mission script writes it (Armada II family).
//!
//! In the original a seat is computer-controlled when its AI team's flag is set; the setup sets it
//! for every computer start location (a skirmish computer player or a mission's computer side) and
//! a mission script switches it at run time (read from the executables, static; Roots runs the
//! same rule). The computer seats' rules that read the flag: the red-alert pursuit
//! ([`crate::alert::a2`]), a freighter's choice of its node (`economy::node_choice`), Roots' marker
//! freighter (`economy::freight_rules`), Roots' buffer attack pattern
//! (`movement::approach`), the retreat to repair (`repair::retreat`) and, in stock Armada II, the regular
//! weapons' target beside and after an ordered special (`orders::a1_special_attack`). STA64 keeps the setup's
//! kind in `ai_seats` and `idle_seats` and the script's writes here, which override it per seat:
//!
//! * `SetIsAITeam(team, ai)` ([`Edit::AiTeam`] with `lobby` false): the AI step forces the flag
//!   of a computer seat back on at its next tick, so on a seat of a computer start location it has
//!   no lasting effect (as in `sta_ai::mission`); on any other seat (the human's) it stays, so a
//!   human seat set true counts as a computer seat for those rules and one set false again does
//!   not.
//! * `Player.isAI = b` (the Roots loader, [`Edit::AiTeam`] with `lobby` true): only on a computer
//!   seat, both flags to `b` and its lobby kind to a computer (true) or a human seat (false); a
//!   seat made human is no longer forced back, so a later `SetIsAITeam` on it stays.
//!
//! Armada I and Native keep the setup's kind (their rules for the flag are not read here); the
//! edit is refused there. Saved (a development-format record) and in the digest once any exists.
//!
//! The setup's kind itself changes in one case, in every game: a computer player takes over the
//! seat of a player who left a network match ([`Sim::computer_takes_over`]).
//!
//! [`Edit::AiTeam`]: crate::command::Edit::AiTeam

use sta_core::PlayerId;

use crate::Sim;
use crate::world::Fnv;

/// One seat's script-written flag: `(seat, ai, lobby_human)`, ascending by seat.
pub(crate) type AiTeamRows = Vec<(PlayerId, bool, bool)>;

/// What a script wrote for one seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AiTeamFlag {
    /// The AI-team flag.
    pub ai: bool,
    /// A script made the seat's lobby kind human (`Player.isAI = false`): the flag-back no longer
    /// applies to it.
    pub lobby_human: bool,
}

impl Sim {
    /// Whether the setup made `seat` a computer seat: an AI seat or an idle one.
    pub(crate) fn setup_computer_seat(&self, seat: PlayerId) -> bool {
        self.ai_seats.contains(&seat) || self.idle_seats.contains(&seat)
    }

    /// [`CommandKind::ComputerTakesOver`](crate::command::CommandKind::ComputerTakesOver): a
    /// computer player plays on for the player of `seat`, who left for good. The seat joins
    /// `ai_seats`, so from this tick every rule that asks for a computer seat answers as for one
    /// the setup made (the tech test, the passive economy, alerts, the commands only a computer
    /// player may send), on every peer alike; it is in the digest and the snapshot with them.
    /// False for the script's and the bench's seats, a seat the match does not have and a seat
    /// that is a computer's or idle already; an eliminated seat's command never gets here.
    ///
    /// STA64's own rule (decided 2026-12-24). The seat is of the medium level where a
    /// computer's craft cloak by its level, unless its start location fixed one, which stays.
    /// INTERIM: it takes no build-time or build-cost handicap, because those are resolved from
    /// the match options at the start ([`crate::ai_handicap`]) and the sim keeps only the rows;
    /// and the automatic special weapons keep the default timing a seat without a row has.
    pub(crate) fn computer_takes_over(&mut self, seat: PlayerId) -> bool {
        if !seat.is_player() || !self.players.iter().any(|p| p.0 == seat) || self.setup_computer_seat(seat) {
            return false;
        }
        let at = self.ai_seats.partition_point(|p| *p < seat);
        self.ai_seats.insert(at, seat);
        let by_level = self.content.as_deref().is_some_and(|db| crate::specials::cloak_rules::computer_cloak(db.profile()).is_some());
        if by_level && let Err(at) = self.ai_levels.binary_search_by_key(&seat, |row| row.0) {
            self.ai_levels.insert(at, (seat, sta_content::AiDifficulty::Medium));
        }
        true
    }

    /// Whether a computer owns `seat` (the engine's AI-team flag, Armada II family): a computer player's seat, or
    /// in a scripted mission also an idle seat, which stands in for the mission's own computer sides. Outside
    /// missions STA64's idle seats (an Idle or agent-played seat, a computer seat whose AI was switched off, a
    /// bench scene's seats) have no counterpart in the original and count as a human's. A flag a mission script
    /// left on the seat decides instead. Armada I has no such test, but its retreat to repair ([`crate::repair`])
    /// asks this too: STA64 keeps that to computer sides there (interim, not measured).
    pub(crate) fn a2_computer_seat(&self, seat: PlayerId) -> bool {
        self.script_ai_team(seat).unwrap_or_else(|| {
            self.ai_seats.contains(&seat) || (self.scripted_mission && self.idle_seats.contains(&seat))
        })
    }

    /// The AI-team flag a mission script left on `seat`, if it wrote a lasting one.
    pub(crate) fn script_ai_team(&self, seat: PlayerId) -> Option<bool> {
        self.ai_team.binary_search_by_key(&seat, |r| r.0).ok().map(|i| self.ai_team[i].1.ai)
    }

    /// [`Edit::AiTeam`](crate::command::Edit::AiTeam): false outside the Armada II family and for
    /// a seat the match does not have, and for `lobby` on a seat the setup gives no computer.
    pub(crate) fn edit_ai_team(&mut self, seat: PlayerId, ai: bool, lobby: bool) -> bool {
        if !self.content.as_deref().is_some_and(|db| db.profile().is_armada2()) || !self.players.iter().any(|p| p.0 == seat) {
            return false;
        }
        let computer = self.setup_computer_seat(seat);
        let at = self.ai_team.binary_search_by_key(&seat, |r| r.0);
        let lobby_human = at.is_ok_and(|i| self.ai_team[i].1.lobby_human);
        let flag = if lobby {
            if !computer {
                return false;
            }
            AiTeamFlag { ai, lobby_human: !ai }
        } else if computer && !lobby_human {
            // Forced back on at the AI's next tick: nothing lasts.
            return true;
        } else {
            AiTeamFlag { ai, lobby_human }
        };
        // The setup's own state needs no row, so that it is not in the digest either.
        let default = AiTeamFlag { ai: computer, lobby_human: false };
        match at {
            Ok(i) if flag == default => { self.ai_team.remove(i); }
            Ok(i) => self.ai_team[i].1 = flag,
            Err(_) if flag == default => {}
            Err(i) => self.ai_team.insert(i, (seat, flag)),
        }
        true
    }

    /// The record for the snapshot.
    pub(crate) fn ai_team_rows(&self) -> AiTeamRows {
        let row = |&(seat, AiTeamFlag { ai, lobby_human }): &(PlayerId, AiTeamFlag)| (seat, ai, lobby_human);
        self.ai_team.iter().map(row).collect()
    }

    /// Hash the script-written flags, once any exists.
    pub(crate) fn hash_ai_team(&self, h: &mut Fnv) {
        if !self.ai_team.is_empty() {
            h.str("ai-team-flags");
            h.u64(self.ai_team.len() as u64);
            for (p, f) in &self.ai_team {
                h.u64(u64::from(p.0));
                h.u64(u64::from(f.ai));
                h.u64(u64::from(f.lobby_human));
            }
        }
    }
}

/// The flags of a snapshot's record: `None` unless ascending, of seats the match has, a seat made
/// human is a computer seat of the setup, and the game is of the Armada II family when any exists.
pub(crate) fn restore(
    rows: AiTeamRows,
    players: &[(PlayerId, sta_core::TeamId)],
    computer: impl Fn(PlayerId) -> bool,
    armada2: bool,
) -> Option<Vec<(PlayerId, AiTeamFlag)>> {
    let valid = (rows.is_empty() || armada2)
        && rows.windows(2).all(|w| w[0].0 < w[1].0)
        && rows.iter().all(|&(p, _, human)| players.iter().any(|q| q.0 == p) && (!human || computer(p)));
    valid.then(|| rows.into_iter().map(|(p, ai, lobby_human)| (p, AiTeamFlag { ai, lobby_human })).collect())
}

#[cfg(test)]
#[path = "ai_team_tests.rs"]
mod tests;
