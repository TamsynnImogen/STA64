//! What a game starts from, and who plays it (S7).
//!
//! - The UI (Instant Action, lobby) produces a [`GameSetup`]; the sim, net
//!   and bench consume it. A replay is a `GameSetup`, the command log and
//!   digests.
//! - [`Controller`]s (AI, missions) run on one host and send their commands
//!   through the `CommandRouter` like a player, so they need not be
//!   bit-deterministic and replays never rerun them.

use std::sync::Arc;
use serde::{Serialize, Deserialize};

use sta_content::{ContentDb, MapDef};
use sta_core::{PlayerId, TeamId};

use crate::command::Command;
use crate::event::SimEvent;
use crate::view::WorldView;
use crate::Sim;

/// Everything needed to start the same game on every peer.
#[derive(Debug, Clone)]
pub struct GameSetup {
    pub seed: u64,
    pub map: Arc<MapDef>,
    pub content: Arc<ContentDb>,
    /// Ascending id.
    pub players: Vec<PlayerSetup>,
    pub options: GameOptions,
}

impl GameSetup {
    /// Whether a seat is played on another machine, so that the game is not single-player.
    pub(crate) fn networked(&self) -> bool {
        self.players.iter().any(|p| matches!(p.control, Control::Remote | Control::RemoteAi(_)))
    }
}

/// One seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSetup {
    pub id: PlayerId,
    pub team: TeamId,
    pub race: String,
    pub control: Control,
}

/// Who sends a player's commands.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Control {
    /// Input on this machine.
    Human,
    /// Input on another peer.
    Remote,
    /// A computer player, by registry name (`sta_ai`), run on this machine.
    Ai(String),
    /// A computer player run by the host: its commands arrive like remote
    /// input, and the name is the one the host runs. Every peer of a session
    /// holds the same set of AI seats (the tech gate and passive economy read
    /// it inside `step`), so a non-host peer builds its sim with this, not
    /// with [`Control::Remote`], which would leave the seat out of
    /// `Sim::ai_seats` and desync the peers.
    RemoteAi(String),
    /// Nobody: the seat exists but never sends a command.
    Idle,
}

/// Native starting choices, shared by all peers and persisted in replays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GameOptions {
    pub starting_resources: sta_content::StartingResources,
    /// Authored MP_OFFICER_LIMIT row; zero selects its first/default entry.
    pub officer_limit: u32,
    /// Armada I's dogfighting mode, agreed at match start.
    #[serde(default)]
    pub directors_cut: bool,
    /// The Armada II family match option "warp allowed" (#1102, #2421).
    /// The original skirmish defaults to on. With it off, no craft warps
    /// even if a script permits it. The mission switch and the content's
    /// warp rule still apply independently (`Sim::warp_allowed`).
    /// Armada I and Native ignore this field.
    #[serde(default = "on")]
    pub allow_warp: bool,
    /// The diplomacy rules selected in an Armada I multiplayer lobby. Local
    /// games and older recordings have no multiplayer diplomacy mode.
    #[serde(default)]
    pub armada_one_diplomacy: Option<ArmadaOneDiplomacy>,
    /// The tech level an instant-action or network game is set up with: its tech tree is the
    /// one the tech-level ODF names for the level (`sta_content::tech_level`), in place of the
    /// map's; a campaign mission keeps the map's. Every profile (read from the executables,
    /// static). The sim reads the tree from its content, so this only records the choice.
    #[serde(default)]
    pub tech_level: u32,
    /// The game setup's build-time modifier, in percent (`sta_content::build_time`): the build
    /// time of every ship and evolve item, and recycle times, scale by it. The Armada II family
    /// and Native offer it, each profile within its own slider's range
    /// (`sta_content::build_time::range`); Armada I has none and ignores it. 100 by default, the
    /// original's (read from the executables and hooks, static).
    #[serde(default = "build_time_default")]
    pub build_time_percent: u16,
    /// The difficulty the player chose for a single-player campaign mission; `None` for every
    /// other game (skirmish, network). It scales the human player's mining (Armada II family,
    /// `economy::mining_difficulty`), the damage their units take (`combat::difficulty`) and the
    /// wait between the special weapons units choose by themselves (`specials::automatic`; all
    /// read from the executables, static).
    #[serde(default)]
    pub campaign_difficulty: Option<sta_content::Difficulty>,
    /// Resolved Armada I skirmish choices. Absent for missions, older
    /// journals and headless setups that request header defaults.
    #[serde(default)]
    pub armada_one_start: Option<sta_content::a1_start::Start>,
    /// The game setup's map depth: which of the three combat height bands the match takes
    /// (`sta_content::OverviewCfg::combat_height_band`). The Armada II family only; Armada I and
    /// Native ignore it. Normal by default, the original's. A scripted mission always takes the
    /// plain band, so a mission's setup leaves it at the default (read from the Armada II
    /// executable, static; FO3, FO4 and Roots derived).
    #[serde(default)]
    pub map_depth: sta_content::MapDepth,
    /// The game setup's AI build-time slider, in percent (`sta_content::setup_sliders`): a
    /// computer seat's build time scales by it and its level's speed handicap
    /// (`crate::ai_handicap`). The Armada II family only, each profile within its own control's
    /// range; Armada I and Native ignore it. 100 by default, the original's.
    #[serde(default = "slider_default")]
    pub ai_build_time_percent: u16,
    /// The game setup's AI resource-cost slider, in percent: outside a scripted mission, a
    /// computer seat's build costs scale by it and its level's cost handicap. As
    /// [`GameOptions::ai_build_time_percent`] for profiles and default.
    #[serde(default = "slider_default")]
    pub ai_resource_cost_percent: u16,
    /// The game setup's unit cost modifier, in percent: every seat's build costs (and the Fleet
    /// Operations destroyed-unit charges) scale by it. As [`GameOptions::ai_build_time_percent`]
    /// for profiles and default.
    #[serde(default = "slider_default")]
    pub unit_cost_percent: u16,
    /// The match option "Ferengi": whether salvage craft may be in the game. On by default; the
    /// Armada II family only (`crate::match_switches`).
    #[serde(default = "on")]
    pub ferengi: bool,
    /// The match option "automatic special weapons": whether anything may set a craft's
    /// special-weapon autonomy. As [`GameOptions::ferengi`] for profiles and default.
    #[serde(default = "on")]
    pub auto_special_weapons: bool,
    /// The match has neither fog nor shroud: every seat counts as having seen every resource node,
    /// so its freighters pick from all of them. Off by default; the Armada II family only
    /// (`crate::match_switches`). What is drawn is the client's own.
    #[serde(default)]
    pub all_nodes_seen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArmadaOneDiplomacy {
    Alliances,
    Teams,
}

fn on() -> bool {
    true
}

fn build_time_default() -> u16 {
    sta_content::build_time::DEFAULT_PERCENT
}

fn slider_default() -> u16 {
    sta_content::setup_sliders::DEFAULT_PERCENT
}

impl Default for GameOptions {
    fn default() -> Self {
        GameOptions { starting_resources: Default::default(), officer_limit: 0, directors_cut: false, allow_warp: true, armada_one_diplomacy: None,
            tech_level: sta_content::tech_level::DEFAULT_TECH_LEVEL, build_time_percent: sta_content::build_time::DEFAULT_PERCENT, campaign_difficulty: None, armada_one_start: None,
            map_depth: sta_content::MapDepth::Normal, ai_build_time_percent: slider_default(), ai_resource_cost_percent: slider_default(),
            unit_cost_percent: slider_default(), ferengi: true, auto_special_weapons: true, all_nodes_seen: false }
    }
}

impl GameOptions {
    /// The host sends amounts, never indices into the guest's translation.
    pub fn valid_start_stock(&self) -> bool {
        self.armada_one_start.is_none_or(|start| start.stock.valid())
    }

    /// The map depth as it counts for the content: only the Armada II family reads it, and a
    /// scripted campaign mission (`campaign_difficulty` set) always takes the plain pair whatever
    /// the field holds (a loaded map's height bounds are replaced by the plain pair for a scripted
    /// mission; read from the executable, static).
    pub fn map_depth_counted(&self, content: &sta_content::ContentDb) -> sta_content::MapDepth {
        if content.profile().is_armada2() && self.campaign_difficulty.is_none() { self.map_depth } else { sta_content::MapDepth::Normal }
    }

    /// A match can offer "warp allowed" only where this option counts and
    /// the content itself permits warp. A hook's menu can also hide it.
    /// That visibility setting must never reinterpret an agreed match.
    pub fn warp_offered(content: &sta_content::ContentDb) -> bool {
        Self::warp_option_counts(content) && content.rules().warp_enabled()
    }

    /// Used for new matches, replay, and the consistency checks on load.
    pub(crate) fn warp_option_counts(content: &sta_content::ContentDb) -> bool {
        content.profile().is_armada2()
    }

    /// The percent `slider` holds ([`GameOptions::ai_build_time_percent`] and its siblings).
    pub fn slider_percent(&self, slider: sta_content::setup_sliders::Slider) -> u16 {
        use sta_content::setup_sliders::Slider;
        match slider {
            Slider::AiBuildTime => self.ai_build_time_percent,
            Slider::AiResourceCost => self.ai_resource_cost_percent,
            Slider::UnitCost => self.unit_cost_percent,
        }
    }

    /// Sets `slider` to `percent` as the content's control can hold it.
    pub fn set_slider(&mut self, content: &sta_content::ContentDb, slider: sta_content::setup_sliders::Slider, percent: u16) {
        use sta_content::setup_sliders::Slider;
        let percent = sta_content::setup_sliders::normalize(content.profile(), slider, percent);
        match slider {
            Slider::AiBuildTime => self.ai_build_time_percent = percent,
            Slider::AiResourceCost => self.ai_resource_cost_percent = percent,
            Slider::UnitCost => self.unit_cost_percent = percent,
        }
    }

    /// `slider` as it counts for a match on `content`: the percent the profile's control can
    /// hold, and the default where the profile has none.
    pub fn slider_counted(&self, content: &sta_content::ContentDb, slider: sta_content::setup_sliders::Slider) -> u16 {
        sta_content::setup_sliders::normalize(content.profile(), slider, self.slider_percent(slider))
    }

    /// The factor `slider` sets for a match on `content` (one where the profile has none).
    pub fn slider_factor(&self, content: &sta_content::ContentDb, slider: sta_content::setup_sliders::Slider) -> f32 {
        sta_content::setup_sliders::factor(content.profile(), slider, self.slider_percent(slider))
    }

    /// Whether a match on `content` has `slider` to choose: the Armada II family.
    pub fn slider_offered(content: &sta_content::ContentDb, slider: sta_content::setup_sliders::Slider) -> bool {
        sta_content::setup_sliders::range(content.profile(), slider).is_some()
    }

    /// Whether a match on `content` has the build-time modifier to choose
    /// ([`GameOptions::build_time_percent`]): every profile but Armada I. The set-up screens show
    /// the slider, within `sta_content::build_time::range`, when this is true.
    pub fn build_time_offered(content: &sta_content::ContentDb) -> bool {
        sta_content::build_time::range(content.profile()).is_some()
    }

    /// The build-time modifier as it counts for a match on `content`: the percent the profile's
    /// slider can hold, and the default where the profile has no modifier.
    pub fn build_time_counted(&self, content: &sta_content::ContentDb) -> u16 {
        sta_content::build_time::normalize(content.profile(), self.build_time_percent)
    }
}

/// A computer player or a mission: reads views and events, writes commands.
pub trait Controller: Send {
    fn think(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>);

    /// Hands out the controller's changing state as one versioned, opaque
    /// record for a save file (ADR 0010 V5), or `None`: this controller
    /// cannot be saved, and a save of a match it plays is refused with its
    /// seat named instead of losing its state. The default is `None`.
    ///
    /// A controller that opts in must be deterministic given this record:
    /// restored from it and fed the same views and events, it sends the same
    /// commands as the uninterrupted controller would have (V5: a loaded
    /// match continues as an uninterrupted one would). The record holds
    /// state only, never configuration that is rebuilt from the setup and
    /// content. Restoring is the owning crate's job: it builds the
    /// controller and calls [`Controller::restore_state`].
    fn save_state(&self) -> Option<ControllerState> {
        None
    }

    /// Takes back a record made by [`Controller::save_state`]. Refuses (with
    /// a message naming the reason) a record version it does not read. The
    /// default refuses everything: a controller that does not save does not
    /// restore.
    fn restore_state(&mut self, _state: &ControllerState) -> Result<(), String> {
        Err("this controller does not restore saved state".to_string())
    }
}

/// A controller's state as a save file keeps it: a version of the
/// controller's own record layout and opaque bytes only that controller
/// reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ControllerState {
    pub version: u32,
    pub data: Vec<u8>,
}

impl Sim {
    /// A sim at tick 0 for `s`: seeded, with the players and the map's
    /// objects (`crate::spawn`). Objects it cannot resolve are skipped;
    /// [`Sim::from_setup_with_warnings`] lists them.
    pub fn from_setup(s: &GameSetup) -> Sim {
        Sim::from_setup_with_warnings(s).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldSource;
    use crate::view::Relation;

    #[test]
    fn from_setup_records_players() {
        let setup = GameSetup {
            seed: 7,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::new(sta_content::fake::db()),
            players: vec![
                PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Idle },
                PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human },
            ],
            options: GameOptions::default(),
        };
        let sim = Sim::from_setup(&setup);
        let view = sim.view();
        assert_eq!(view.tick, 0);
        let ids: Vec<_> = view.players.iter().map(|p| p.id).collect();
        assert_eq!(ids, [PlayerId(0), PlayerId(1)]);
        assert_eq!(view.players[0].relations, [(PlayerId(1), Relation::Enemy)]);
        assert_eq!(Sim::from_setup(&setup).digest(), sim.digest());
    }
    fn setup_with(control: Control) -> GameSetup {
        GameSetup {
            seed: 7,
            map: Arc::new(sta_content::fake::two_bases()),
            content: Arc::new(sta_content::fake::db()),
            players: vec![
                PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human },
                PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control },
            ],
            options: GameOptions::default(),
        }
    }

    /// Which machine runs the AI is not state: the host's `Ai` seat and a
    /// joiner's `RemoteAi` seat give identical sims, digests and snapshots,
    /// and a replay keeps the difference away.
    #[test]
    fn ai_seats_are_session_state_whoever_runs_the_ai() {
        let host = Sim::from_setup(&setup_with(Control::Ai("skirmish".into())));
        let joiner = Sim::from_setup(&setup_with(Control::RemoteAi("skirmish".into())));
        assert_eq!(host.digest(), joiner.digest());
        assert_eq!(host.section_digests(), joiner.section_digests());
        assert!(host.snapshot() == joiner.snapshot());
        let roundtrip = crate::replay::Replay::new(&setup_with(Control::RemoteAi("skirmish".into())))
            .setup(Arc::new(sta_content::fake::db()))
            .unwrap();
        assert_eq!(Sim::from_setup(&roundtrip).digest(), host.digest());
        // A seat that is not an AI seat is a different session.
        let remote = Sim::from_setup(&setup_with(Control::Remote));
        assert_ne!(remote.digest(), host.digest());
        assert_eq!(remote.section_digests().differing(&host.section_digests()), ["roster"]);
        assert!(remote.snapshot() != host.snapshot());
    }
}
