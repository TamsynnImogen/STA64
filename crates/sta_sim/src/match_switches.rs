//! The Armada II family's two match options that take something out of a game: "Ferengi" and
//! "automatic special weapons" (`GameOptions::ferengi`, `GameOptions::auto_special_weapons`). Both
//! are on by default, in a campaign too; the other profiles ignore them.
//!
//! - Ferengi off: every craft with the salvage controller is removed as it comes into play, and no
//!   marauder is sent in. Traders stay (read from the executable, static).
//! - Automatic special weapons off: nothing sets a craft's special-weapon autonomy after its class
//!   defaults, neither the player's buttons and scripts nor the step that gives a computer
//!   player's craft the high level (read from the executable, static).
//!
//! With them, what a match without fog and shroud changes in the simulation (`GameOptions::all_nodes_seen`):
//! every resource node counts as seen by every seat (read from the executable, static), so a freighter that
//! picks for itself picks from all.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Profile, def::FerengiRole};

use crate::Sim;
use crate::command::AutonomyKind;
use crate::setup::GameOptions;

/// Which of the options are not at their default, as they count for the match's content. Set at the start and
/// never changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchSwitches {
    pub ferengi_off: bool,
    pub auto_specials_off: bool,
    pub all_nodes_seen: bool,
}

impl MatchSwitches {
    /// The profiles whose game setup has the two options.
    pub fn offered(profile: Profile) -> bool {
        match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
            Profile::Sta1Classic | Profile::Native => false,
        }
    }

    pub(crate) fn of(options: &GameOptions, content: &ContentDb) -> Self {
        if !Self::offered(content.profile()) {
            return Self::default();
        }
        MatchSwitches { ferengi_off: !options.ferengi, auto_specials_off: !options.auto_special_weapons, all_nodes_seen: options.all_nodes_seen }
    }

    /// Whether a saved record can belong to a match on `content`.
    pub(crate) fn valid(self, content: Option<&ContentDb>) -> bool {
        self == Self::default() || content.is_some_and(|db| Self::offered(db.profile()))
    }
}

impl Sim {
    pub fn match_switches(&self) -> MatchSwitches {
        self.match_switches
    }

    /// Whether an order may set autonomy `kind` in this match.
    pub(crate) fn autonomy_may_change(&self, kind: AutonomyKind) -> bool {
        kind != AutonomyKind::SpecialWeapon || !self.match_switches.auto_specials_off
    }

    /// In a match without Ferengi: takes out the salvage craft that came into play.
    pub(crate) fn remove_barred_ferengi(&mut self) {
        if !self.match_switches.ferengi_off {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        let barred: Vec<_> = self.units.iter()
            .filter(|unit| db.unit(unit.def).is_some_and(|def| def.ferengi_role == Some(FerengiRole::Scavenger)))
            .map(|unit| unit.id)
            .collect();
        for id in barred {
            self.retire(id);
        }
    }

    /// A marker only where an option is not at its default, so a match with the defaults keeps its digest.
    pub(crate) fn hash_match_switches(&self, hash: &mut crate::world::Fnv) {
        let MatchSwitches { ferengi_off, auto_specials_off, all_nodes_seen } = self.match_switches;
        if ferengi_off {
            hash.str("match-ferengi-off");
        }
        if auto_specials_off {
            hash.str("match-auto-specials-off");
        }
        if all_nodes_seen {
            hash.str("match-all-nodes-seen");
        }
    }
}

#[cfg(test)]
mod tests;
