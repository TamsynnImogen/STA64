//! Whether a match is decided, and for whom.

use bevy::prelude::*;
use sta_sim::{PlayerId, TeamId};

use super::run::{AuthoringRun, EditorOpen, MissionRunning};
use crate::sim_link::SimLink;

/// The match's result, once it is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Victory,
    Defeat,
}

/// Who has won, from a view: the game is over when one team or none has a seat
/// left and at least one seat has been eliminated (SIM-13's rule). `me`'s team
/// wins when it is the one left.
pub fn verdict(view: &sta_sim::WorldView, me: PlayerId) -> Option<Verdict> {
    let mine = view.players.iter().find(|p| p.id == me)?;
    let objective_winners = view.collect_latinum.as_ref().and_then(|mode| mode.winners.as_ref())
        .or_else(|| view.planet_majority.as_ref().and_then(|mode| mode.winners.as_ref()))
        .or_else(|| view.assault.as_ref().and_then(|mode| mode.winners.as_ref()));
    if let Some(winners) = objective_winners {
        return Some(if winners.contains(&me) { Verdict::Victory } else { Verdict::Defeat });
    }
    if let Some(mode) = view.armada_one_victory {
        return mode.won(me).map(|won| if won { Verdict::Victory } else { Verdict::Defeat });
    }
    if !view.players.iter().any(|p| p.eliminated) {
        return None;
    }
    let mut alive: Vec<TeamId> = view.players.iter().filter(|p| !p.eliminated).map(|p| p.team).collect();
    alive.sort();
    alive.dedup();
    if alive.len() > 1 {
        return None;
    }
    Some(if mine.eliminated { Verdict::Defeat } else { Verdict::Victory })
}

/// Whether the running match is decided for the local player. The one check behind the result banner, the
/// keys that leave a decided match and the in-game menu's key: were they to disagree, a decided match could
/// have neither a menu nor a way out by Esc.
#[derive(bevy::ecs::system::SystemParam)]
pub struct MatchOutcome<'w> {
    pub link: Option<Res<'w, SimLink>>,
    mission: Option<Res<'w, MissionRunning>>,
    editing: Option<Res<'w, EditorOpen>>,
    authoring: Option<Res<'w, AuthoringRun>>,
}

impl MatchOutcome<'_> {
    /// None as well where elimination ends nothing: a mission ends by its script, and a session started from
    /// the map editor, its test play included, goes on.
    pub fn verdict(&self) -> Option<Verdict> {
        if self.mission.is_some() || self.editing.is_some() || self.authoring.is_some() {
            return None;
        }
        self.link.as_ref().and_then(|link| verdict(link.curr(), link.player()))
    }
}
