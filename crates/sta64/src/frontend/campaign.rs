//! The campaign screens (UI-25): campaign select (Single Player's cards), the mission
//! list, the briefing and the debrief, over [`sta_mission::campaign`]'s book (LUA-08).
//!
//! ```text
//!   Single player --card--> Missions --Briefing--> Briefing --Start--> StartMission
//!        ^                      ^  ^                   |                     |
//!        +----------------------+  +--Mission list-----+       (game::mission_host)
//!                                  |                                       |
//!                              Debrief <-------- the mission's end ---------+
//! ```
//!
//! - **Select.** The card of a locked campaign is off and shows the install's locked text
//!   (`*_incomplete`); the others open that campaign's mission list.
//! - **Mission list.** Under a stock look it is the original's window and nothing more: a heading, a
//!   row button with the name of each mission that can be reached, the confirmation and Cancel
//!   (Armada I and II: read from the executables, static, and seen on the running originals; Roots:
//!   the same window, its executable, static). The confirmation starts the picked mission. STA64's
//!   own layout lists every mission of the campaign, each marked won, locked (not reached yet, or
//!   its campaign is locked) or blocked ([`CampaignBook::blocked`]: the mission cannot run to a win
//!   in STA64 yet), with the picked mission's details beside the list.
//! - **Missions made from the install.** A mission whose script is converted from the install's own
//!   mission file is startable like any other: the conversion is a step of its loading screen
//!   (`game::convert_frontend`, [`Preparation`]). No screen here says which missions those are.
//! - **Briefing.** The text of the book (the objectives file the mission's script names: title,
//!   summary, goals). Start waits while a bridge scene is playing
//!   ([`MissionMovieLog::busy`](crate::media::campaign::MissionMovieLog::busy)).
//! - **Debrief.** STA64's own look only: under a stock look a mission's end leads back to Single Player with the
//!   Admiral's Log over it (the Armada II family) or to the list (Armada I). After the mission ends (`game::mission_host`): won (next mission, or the
//!   campaign is complete and what it opened), lost or abandoned (retry, mission list). The
//!   result is recorded before the screen shows ([`Campaigns::finish`]) and saved.
//! - **Progress** is [`CampaignProgress::save`]'s text in the platform config directory
//!   ([`crate::shared::user_dirs::config_dir`]), one file per campaign book (`campaign-<book digest>.txt`),
//!   written atomically after every recorded result and read when the front end starts.
//!
//! Regions: [`layout`] (each marked measured or arranged). Nothing here changes
//! [`AppState`]: [`StartMission`] is the flow's (`game::mission_host`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::math::{Rect, Vec2};
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use sta_mission::campaign::{Blocked, Campaign, CampaignBook, CampaignMission, CampaignProgress, CampaignRunner, MissionHost, MissionScript, Transition};
use crate::shared::i18n::Strings;
use crate::shared::widgets::{UiButton, WidgetState};

use crate::app::AppState;
use crate::frontend::screens::stock::StockBoxNode;
use crate::ui::shell_layout::StockBox;
use crate::frontend::screens::{Screen, ScreenRoot};
use crate::ui::shell_art::ShellButton;
use crate::media::campaign::MissionMovieLog;
use crate::shared::i18n::{tr, trf};
use crate::render::sprite_font::{SpriteTextStyle, sprite_text_styled};
use crate::ui::theme::{ButtonClicked, ListSelected, Theme, disabled_button, font_role, kit_button, kit_text, list};

pub mod layout;
#[cfg(test)]
pub(crate) mod tests;

use layout::{CSlot, StockList, region};

// ---------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------

/// How a mission ended, as the debrief and the progress see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunResult {
    Won,
    Lost,
    /// The player left the mission before its script ended it: a loss, progress unchanged.
    Abandoned,
}

/// Whether a mission of a campaign can be started now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionState {
    /// Its campaign is locked or the mission is not reached yet.
    Locked,
    /// Reached, but it cannot run to a win yet (the reason).
    Blocked(String),
    Ready,
}

/// What the debrief shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Debrief {
    pub campaign: String,
    pub mission: usize,
    pub result: RunResult,
    /// What follows: the next mission, the campaign's end or a retry.
    pub transition: Transition,
    /// Why the progress file could not be written, if it could not.
    pub save_error: Option<String>,
    /// Why the mission could not be finished (the script reached calls STA64 does not support), if so.
    pub blocked: Option<String>,
}

/// Where a campaign book's progress is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProgressStore {
    path: Option<PathBuf>,
}

impl ProgressStore {
    /// Progress is neither read nor written.
    pub fn none() -> ProgressStore {
        ProgressStore::default()
    }

    /// `<dir>/campaign-<book digest>.txt`.
    pub fn in_dir(dir: &Path, book: &CampaignBook) -> ProgressStore {
        ProgressStore { path: Some(dir.join(format!("campaign-{:016x}.txt", book.digest()))) }
    }

    /// In the platform's config directory (`shared::user_dirs::config_dir`); none without one.
    pub fn platform(book: &CampaignBook) -> ProgressStore {
        crate::shared::user_dirs::config_dir().map_or_else(ProgressStore::none, |d| ProgressStore::in_dir(&d, book))
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The saved progress, or a new player's; the second value says why a file was not used.
    pub fn load(&self, book: &CampaignBook) -> (CampaignProgress, Option<String>) {
        let Some(path) = &self.path else { return (CampaignProgress::new(book), None) };
        match std::fs::read(path) {
            Ok(bytes) => match CampaignProgress::restore_for(book, &String::from_utf8_lossy(&bytes)) {
                Ok(mut p) => {
                    p.fit(book);
                    p.apply_give_all(book);
                    (p, None)
                }
                Err(e) => (CampaignProgress::new(book), Some(format!("{}: {e}", path.display()))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (CampaignProgress::new(book), None),
            Err(e) => (CampaignProgress::new(book), Some(format!("{}: {e}", path.display()))),
        }
    }

    /// Write `progress`; a store with no path writes nothing.
    pub fn save(&self, progress: &CampaignProgress) -> Result<(), String> {
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        crate::ui::settings::write_atomic(path, &progress.save()).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The installed campaigns, how far the player is, and what the screens show.
#[derive(Resource)]
pub struct Campaigns {
    pub book: CampaignBook,
    pub progress: CampaignProgress,
    pub store: ProgressStore,
    /// Resolves each mission's script (`MissionHost::script`) when one starts.
    pub host: Arc<dyn MissionHost + Send + Sync>,
    blocked: Vec<Blocked>,
    /// The campaign whose missions are listed.
    pub campaign: Option<String>,
    /// The picked mission of that list.
    pub mission: usize,
    /// The mission that follows the last one played, per campaign: what the campaign's card picks.
    follows: std::collections::BTreeMap<String, usize>,
    /// The last mission's result, for the debrief.
    pub debrief: Option<Debrief>,
    /// Why saved progress was not used (shown once in the log).
    pub load_warning: Option<String>,
    /// Missions whose script was converted from the install's own mission file (lower-case `.bzn`
    /// names).
    pub converted: std::collections::BTreeSet<String>,
    /// Missions among those whose converted script the player edited since the conversion wrote
    /// it (lower-case `.bzn` names): a conversion keeps them as they are.
    pub edited: std::collections::BTreeSet<String>,
    /// Whether the game converts missions here: a plain stock install's own, or an active mod's
    /// (D6), with missions waiting for a conversion or one already mounted.
    pub convertible: bool,
}

impl Campaigns {
    /// A player's campaigns: progress read from `store` when it has a file for this book.
    pub fn new(book: CampaignBook, host: Arc<dyn MissionHost + Send + Sync>, store: ProgressStore) -> Campaigns {
        let (progress, load_warning) = store.load(&book);
        let blocked = book.blocked();
        Campaigns { book, progress, store, host, blocked, campaign: None, mission: 0, follows: Default::default(), debrief: None, load_warning, converted: Default::default(), edited: Default::default(), convertible: false }
    }

    /// Mark the missions whose script file exists under `converted` (a mounted conversion,
    /// [`sta_mission::converted`]) as converted, except those whose path is in `own` (lower
    /// case; the install's own scripts, which shadow the conversion).
    pub fn mark_converted(&mut self, converted: &Path, own: &std::collections::BTreeSet<String>) {
        // File names compared in lower case: the mount is case-insensitive, the disk may not be.
        let held: std::collections::BTreeSet<String> = std::fs::read_dir(converted.join("missions"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| format!("missions/{}", e.file_name().to_string_lossy().to_ascii_lowercase()))
            .collect();
        // Scripts the converter wrote that the player has changed since (read from its manifest).
        let edited: std::collections::BTreeSet<String> =
            sta_mission_convert::output::edited_scripts(converted).into_iter().map(|n| format!("missions/{}", n.to_ascii_lowercase())).collect();
        for c in &self.book.campaigns {
            for m in &c.missions {
                if let MissionScript::Lua { path } = &m.script
                    && held.contains(&path.to_ascii_lowercase())
                    && !own.contains(&path.to_ascii_lowercase())
                {
                    self.converted.insert(m.bzn.to_ascii_lowercase());
                    if edited.contains(&path.to_ascii_lowercase()) {
                        self.edited.insert(m.bzn.to_ascii_lowercase());
                    }
                }
            }
        }
    }

    /// Whether the mission runs a script converted from the install's mission file.
    pub fn is_converted(&self, m: &CampaignMission) -> bool {
        self.converted.contains(&m.bzn.to_ascii_lowercase())
    }

    /// Whether the mission's converted script is one the player edited.
    pub fn is_edited(&self, m: &CampaignMission) -> bool {
        self.edited.contains(&m.bzn.to_ascii_lowercase())
    }

    /// The text of the conversion's failure for `m`, if the run reported one. A failure is keyed by the
    /// mission the converter names; it is `m`'s when that name is the map's stem or the name of one of
    /// the legacy DLL files the book records for `m` ([`MissionScript::LegacyDll`]: the file's name
    /// without its extension and its trailing `S` or `R`, as the converter derives a mission name).
    pub fn conversion_failure<'a>(&self, m: &CampaignMission, failures: &'a [(String, String)]) -> Option<&'a str> {
        let stem = m.stem().to_ascii_lowercase();
        let listed: Vec<String> = match &m.script {
            MissionScript::LegacyDll { files } => files.iter().map(|f| mission_of_file(f)).collect(),
            _ => Vec::new(),
        };
        failures.iter().find(|(name, _)| {
            let name = name.to_ascii_lowercase();
            name == stem || listed.contains(&name)
        }).map(|(_, text)| text.as_str())
    }

    /// Tests: every blocked mission waits for a conversion (its reason names its rule DLL).
    #[cfg(test)]
    pub(crate) fn pretend_legacy(&mut self) {
        for b in &mut self.blocked {
            b.reason = format!("legacy DLL only ({}R.drl): needs a Lua conversion on LUA-05", b.bzn.trim_end_matches(".bzn"));
        }
    }

    /// Whether some mission is blocked only for want of a Lua conversion.
    pub fn awaits_conversion(&self) -> bool {
        self.blocked.iter().any(|b| b.reason.starts_with("legacy DLL only"))
    }

    /// Whether `mission` is blocked only for want of its conversion.
    pub fn waits_for_conversion(&self, campaign: &str, mission: usize) -> bool {
        self.blocked.iter().any(|b| b.campaign == campaign && b.index == mission && b.reason.starts_with("legacy DLL only"))
    }

    /// Whether starting `mission` first converts its script (`game::convert_frontend`): the game
    /// converts here, and the mission waits for its script or runs a converted one, which is then
    /// checked against the install's file and the converter and made again when either changed.
    pub fn converts_on_start(&self, campaign: &str, mission: usize) -> bool {
        self.convertible
            && self.progress.may_start(&self.book, campaign, mission)
            && (self.waits_for_conversion(campaign, mission) || self.mission(campaign, mission).is_some_and(|(_, m)| self.is_converted(m)))
    }

    /// Whether the player can start `mission`: it is ready, or its conversion is all it waits for.
    pub fn can_start(&self, campaign: &str, mission: usize) -> bool {
        match self.state(campaign, mission) {
            MissionState::Ready => true,
            MissionState::Blocked(_) => self.convertible && self.waits_for_conversion(campaign, mission),
            MissionState::Locked => false,
        }
    }

    /// The campaign shown on card `i` of Single Player: the book's `i`-th (the shell's slot order).
    pub fn card(&self, i: usize) -> Option<&Campaign> {
        self.book.campaigns.get(i)
    }

    /// Whether the campaign is open (it has missions and what it requires is complete).
    pub fn is_open(&self, campaign: &str) -> bool {
        self.progress.is_open(&self.book, campaign)
    }

    /// The last mission of `campaign` the player may start (the first one when there is none).
    fn furthest_open(&self, campaign: &str) -> usize {
        let count = self.book.campaign(campaign).map_or(0, |c| c.missions.len());
        (0..count).rev().find(|m| self.progress.may_start(&self.book, campaign, *m)).unwrap_or(0)
    }

    /// The mission `campaign`'s card picks in its list: the one that follows the last one played in this
    /// session (the next after a win, the same after a loss), else the furthest reached.
    fn picked_by_card(&self, campaign: &str) -> usize {
        self.follows.get(campaign).copied().unwrap_or_else(|| {
            let last = self.book.campaign(campaign).map_or(0, |c| c.missions.len().saturating_sub(1));
            self.progress.state(campaign).reached.min(last)
        })
    }

    /// Carry what was played over from `old`, the same book loaded before.
    pub(crate) fn keep_played(&mut self, old: &Campaigns) {
        self.progress = old.progress.clone();
        self.debrief = old.debrief.clone();
        self.follows = old.follows.clone();
    }

    /// The text of a campaign's card: its name, or what the shell says while it is locked.
    pub fn card_text(&self, c: &Campaign) -> String {
        if self.is_open(&c.id) || c.missions.is_empty() {
            campaign_name(c)
        } else {
            c.locked_text.clone().unwrap_or_else(|| campaign_name(c))
        }
    }

    /// Whether `mission` of `campaign` can be started.
    pub fn state(&self, campaign: &str, mission: usize) -> MissionState {
        if !self.progress.may_start(&self.book, campaign, mission) {
            return MissionState::Locked;
        }
        match self.blocked.iter().find(|b| b.campaign == campaign && b.index == mission) {
            Some(b) => MissionState::Blocked(b.reason.clone()),
            None => MissionState::Ready,
        }
    }

    /// Whether `mission` has been won (it lies behind the furthest reached, or its campaign is complete).
    pub fn is_won(&self, campaign: &str, mission: usize) -> bool {
        let st = self.progress.state(campaign);
        st.complete || mission < st.reached
    }

    pub fn mission(&self, campaign: &str, mission: usize) -> Option<(&Campaign, &CampaignMission)> {
        let c = self.book.campaign(campaign)?;
        Some((c, c.missions.get(mission)?))
    }

    /// The game seed of a mission: fixed, so a mission starts the same way every time.
    pub fn seed(&self, campaign: &str, mission: usize) -> u64 {
        let slot = self.book.campaign(campaign).map_or(0, |c| c.slot as u64);
        slot * 1000 + mission as u64 + 1
    }

    /// Record a finished mission: the result goes into the progress, the progress is saved
    /// and the debrief is set. `None` when the book has no such mission.
    pub fn finish(&mut self, campaign: &str, mission: usize, result: RunResult) -> Option<&Debrief> {
        self.finish_blocked(campaign, mission, result, None)
    }

    /// `finish`, with the reason the script could not be finished (kept on the debrief for the player to read).
    pub fn finish_blocked(&mut self, campaign: &str, mission: usize, result: RunResult, blocked: Option<String>) -> Option<&Debrief> {
        // The runner is only used for its rule (`record`: the stock shell's), never to run.
        let mut runner = CampaignRunner::with_progress(self.book.clone(), self.progress.clone());
        let transition = runner.record(campaign, mission, result == RunResult::Won).ok()?;
        self.progress = runner.progress;
        if self.load_warning.take().is_some()
            && let Some(p) = self.store.path()
        {
            // A file that could not be used is kept aside, not overwritten.
            let _ = std::fs::rename(p, p.with_extension("bad"));
        }
        let save_error = self.store.save(&self.progress).err();
        if let Some(e) = &save_error {
            warn!("campaign: progress not saved: {e}");
        }
        self.campaign = Some(campaign.to_owned());
        let follows = match &transition {
            Transition::Next { mission, .. } => *mission,
            _ => mission,
        };
        // A mission played from a save may lie beyond the stored progress: nothing locked is picked.
        self.mission = if self.state(campaign, follows) == MissionState::Locked { self.furthest_open(campaign) } else { follows };
        self.follows.insert(campaign.to_owned(), self.mission);
        self.debrief = Some(Debrief { campaign: campaign.to_owned(), mission, result, transition, save_error, blocked });
        self.debrief.as_ref()
    }
}

/// A campaign's display name: the install's label, else its id.
pub fn campaign_name(c: &Campaign) -> String {
    c.name.clone().unwrap_or_else(|| {
        let mut s = c.id.clone();
        if let Some(f) = s.get_mut(0..1) {
            f.make_ascii_uppercase();
        }
        s
    })
}

/// A mission's display name: the install's title, else its map.
pub fn mission_name(m: &CampaignMission) -> String {
    m.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| m.stem().to_owned())
}

/// The mission name the converter derives from a DLL file name: lower case, without the extension
/// and without the trailing `s` or `r` of its kind.
fn mission_of_file(file: &str) -> String {
    let lower = file.to_ascii_lowercase();
    let base = lower.rsplit_once('.').map_or(lower.as_str(), |(b, _)| b);
    base.strip_suffix(['s', 'r']).unwrap_or(base).to_owned()
}

/// The mission whose script is being made ready behind the loading screen, between the player's
/// start and the load itself (`game::convert_frontend` drives it).
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub enum Preparation {
    #[default]
    Idle,
    /// The conversion runs; the campaign screens take no clicks.
    Running { campaign: String, mission: usize },
    /// The script is there: the start that follows goes straight to the load.
    Ready { campaign: String, mission: usize },
}

impl Preparation {
    pub fn is_running(&self) -> bool {
        matches!(self, Preparation::Running { .. })
    }
}

/// Start this mission: written by the stock list's confirmation and the briefing's Start, read by
/// `game::mission_host` (and first by `game::convert_frontend` when its script is to be converted).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct StartMission {
    pub campaign: String,
    pub mission: usize,
}

/// What a campaign control does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CampaignAct {
    /// Single Player's card `i`: open that campaign's mission list.
    Card(usize),
    /// The mission list's Briefing.
    ToBriefing,
    /// Back to the mission list.
    ToMissions,
    /// Back to Single Player.
    ToSinglePlayer,
    /// The briefing's Start.
    Start,
    /// The debrief's Next mission (or Retry): pick that mission and open its briefing.
    Pick(usize),
    /// A row of the stock mission list: pick that mission.
    Row(usize),
}

/// The mission list's rows.
#[derive(Component, Debug, Clone, Copy)]
pub struct MissionList;

/// A control of a campaign screen, by its region.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CPlaced(pub CSlot);

/// Whether a campaign screen draws `screen`.
pub fn covers(screen: Screen) -> bool {
    matches!(screen, Screen::Missions | Screen::Briefing | Screen::Debrief)
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

/// What the click handler reads to know the look and whether a start is being prepared.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Surroundings<'w> {
    prep: Option<Res<'w, Preparation>>,
    profile: Option<Res<'w, crate::shared::ui_profile::UiProfile>>,
    config: Option<Res<'w, crate::frontend::screens::ScreensConfig>>,
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    screen: Option<Res<'w, State<Screen>>>,
    log: Option<Res<'w, MissionMovieLog>>,
}

impl Surroundings<'_> {
    fn modal(&self) -> bool {
        self.config.as_ref().is_some_and(|c| stock_modal(self.profile.as_deref(), c.layout))
    }
}

/// Clicks on campaign controls and on the mission list; under a stock look also the list window's
/// keys (Enter confirms, Escape cancels, as in the originals: Armada II's executable, static).
pub(crate) fn on_buttons(
    mut clicks: MessageReader<ButtonClicked>,
    mut picks: MessageReader<ListSelected>,
    acts: Query<&CampaignAct>,
    lists: Query<(), With<MissionList>>,
    campaigns: Option<ResMut<Campaigns>>,
    (mut next, mut start): (ResMut<NextState<Screen>>, MessageWriter<StartMission>),
    around: Surroundings,
) {
    let Some(mut campaigns) = campaigns else {
        clicks.clear();
        picks.clear();
        return;
    };
    // While a mission's script is made ready the loading screen is up: nothing under it is clicked.
    if around.prep.as_ref().is_some_and(|p| p.is_running()) {
        clicks.clear();
        picks.clear();
        return;
    }
    for p in picks.read() {
        if lists.contains(p.list) && campaigns.mission != p.index {
            campaigns.mission = p.index;
        }
    }
    let modal = around.modal();
    let wait = around.log.as_ref().is_some_and(|l| l.busy());
    let mut todo: Vec<CampaignAct> = clicks.read().filter_map(|ButtonClicked(e)| acts.get(*e).ok().copied()).collect();
    if modal
        && around.screen.as_ref().is_some_and(|s| *s.get() == Screen::Missions)
        && let Some(keys) = &around.keys
    {
        if keys.just_pressed(KeyCode::Escape) {
            todo.push(CampaignAct::ToSinglePlayer);
        } else if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
            todo.push(CampaignAct::Start);
        }
    }
    for act in todo {
        match act {
            CampaignAct::Card(i) => {
                let Some(c) = campaigns.card(i) else { continue };
                if !campaigns.is_open(&c.id) {
                    continue;
                }
                let id = c.id.clone();
                campaigns.mission = campaigns.picked_by_card(&id);
                campaigns.campaign = Some(id);
                next.set(Screen::Missions);
            }
            CampaignAct::ToBriefing => {
                if let Some(id) = campaigns.campaign.clone()
                    && campaigns.state(&id, campaigns.mission) != MissionState::Locked
                {
                    next.set(Screen::Briefing);
                }
            }
            CampaignAct::ToMissions => {
                next.set(Screen::Missions);
            }
            CampaignAct::ToSinglePlayer => {
                next.set(Screen::SinglePlayer);
            }
            CampaignAct::Row(m) => {
                if campaigns.mission != m {
                    campaigns.mission = m;
                }
            }
            CampaignAct::Pick(m) => {
                campaigns.mission = m;
                next.set(Screen::Briefing);
            }
            CampaignAct::Start => {
                let Some(id) = campaigns.campaign.clone() else { continue };
                // The stock window has no place for a reason: a mission that cannot run yet is
                // asked for all the same, and the start says why not (`game::mission_host`).
                let may = if modal { campaigns.state(&id, campaigns.mission) != MissionState::Locked } else { campaigns.can_start(&id, campaigns.mission) };
                if may && !wait {
                    start.write(StartMission { campaign: id, mission: campaigns.mission });
                }
            }
        }
    }
}

/// What a campaign screen is drawn from besides the campaigns: the layout, the game's content and its texts.
type DrawnFrom<'w> = (Option<Res<'w, crate::frontend::screens::ScreensConfig>>, Option<Res<'w, crate::frontend::screens::ScreenData>>, Option<Res<'w, Strings>>);

/// Draw the campaign screen when it is shown, or what it shows changed. The screens'
/// own `rebuild` has taken the old roots down when the screen changed (and draws nothing
/// for these screens); a root already there is replaced when this screen's data changed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn rebuild(
    mut commands: Commands,
    roots: Query<Entity, With<ScreenRoot>>,
    screen: Res<State<Screen>>,
    theme: Res<Theme>,
    campaigns: Option<Res<Campaigns>>,
    log: Option<Res<MissionMovieLog>>,
    stock_box: Res<StockBox>,
    camera: Option<Res<crate::ui::shell_layout::ScreensCamera>>,
    convert: Option<Res<crate::game::mission_convert::ConversionState>>,
    mut busy: Local<bool>,
    admirals_log: Option<Res<crate::ui::admirals_log::AdmiralsLog>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    (config, data, strings): DrawnFrom,
) {
    let (screen, Some(campaigns)) = (*screen.get(), campaigns) else { return };
    if !covers(screen) {
        return;
    }
    let wait = log.as_ref().is_some_and(|l| l.busy());
    let modal = config.as_ref().is_some_and(|c| stock_modal(profile.as_deref(), c.layout));
    let changed = campaigns.is_changed()
        || profile.as_ref().is_some_and(|p| p.is_changed())
        || config.as_ref().is_some_and(|c| c.is_changed())
        || theme.is_changed()
        || stock_box.is_changed()
        || convert.as_ref().is_some_and(|c| c.is_changed())
        || std::mem::replace(&mut *busy, wait) != wait;
    if !roots.is_empty() && !changed {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    let armada1 = profile.as_deref() == Some(&crate::shared::ui_profile::UiProfile::Armada1);
    // The same choice as the Single Player screen makes: by the game the content is of.
    let card_game = data.as_deref().and_then(|d| crate::frontend::screens::stock::campaign_art::CardGame::of(d.content.profile(), modal)).filter(|_| modal);
    spawn(&mut commands, screen, &Ctx { theme: &theme, campaigns: &campaigns, convert: convert.as_deref(), wait, b: stock_box.0, admirals_log: admirals_log.as_deref().is_some_and(crate::ui::admirals_log::AdmiralsLog::has_campaign), modal, armada1, card_game, strings: strings.as_deref() }, camera.map(|c| c.0));
}

// ---------------------------------------------------------------------------
// The screens
// ---------------------------------------------------------------------------

/// What a campaign screen is drawn from.
pub struct Ctx<'a> {
    pub theme: &'a Theme,
    pub campaigns: &'a Campaigns,
    /// The last conversion's state (`game::mission_convert`), when the game has it: a mission it
    /// failed for says so in STA64's own list.
    pub convert: Option<&'a crate::game::mission_convert::ConversionState>,
    /// A bridge scene is playing: Start and Next wait.
    pub wait: bool,
    /// The box the regions are fractions of, logical px.
    pub b: Vec2,
    pub admirals_log: bool,
    /// Stock look: the mission list is the original's window and its confirmation starts the mission.
    pub modal: bool,
    /// Stock Armada I uses the 192x405 `sppanel` modal and `spok` buttons.
    pub armada1: bool,
    /// The stock game whose campaign cards stay behind the list window; stock Armada II also
    /// places the window itself.
    pub card_game: Option<crate::frontend::screens::stock::campaign_art::CardGame>,
    /// The install's own words for the list window's heading and buttons.
    pub strings: Option<&'a Strings>,
}

impl Ctx<'_> {
    /// Stock Armada II's own list window: the game's content under its own look.
    fn armada2_window(&self) -> bool {
        self.modal && !self.armada1 && self.card_game == Some(crate::frontend::screens::stock::campaign_art::CardGame::Armada2)
    }

    /// Which original's list window is drawn; none under STA64's own layout.
    fn stock_list(&self) -> Option<StockList> {
        if !self.modal {
            None
        } else if self.armada1 {
            Some(StockList::Armada1)
        } else if self.armada2_window() {
            Some(StockList::Armada2)
        } else {
            Some(StockList::FleetOps)
        }
    }

    /// The install's text for a part of the list window (the section and keys the Armada II
    /// executable asks its text table for; static), else STA64's.
    fn list_word(&self, key: &str, fallback: &str) -> String {
        const SECTION: &str = "mission_select";
        list_word(self.strings.and_then(|s| if s.section_label_is_blank(SECTION, key) { Some("") } else { s.section_label(SECTION, key) }), fallback)
    }
}

/// Whether the mission list is the stock modal: a stock-drawn profile under the stock layout.
pub fn stock_modal(profile: Option<&crate::shared::ui_profile::UiProfile>, layout: crate::frontend::screens::stock::ScreenLayout) -> bool {
    layout == crate::frontend::screens::stock::ScreenLayout::Stock && crate::frontend::shell_art::drawn_under(profile)
}

/// A word of the list window. An entry the install leaves blank stays blank: Roots' window picture
/// carries the heading itself, and its text table empties the entry (read from data).
fn list_word(entry: Option<&str>, fallback: &str) -> String {
    entry.map_or_else(|| tr(fallback), |w| w.trim().to_owned())
}

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

fn spawn(commands: &mut Commands, screen: Screen, ctx: &Ctx, camera: Option<Entity>) {
    let mut root = commands.spawn((
        ScreenRoot(screen),
        DespawnOnExit(AppState::FrontEnd),
        Node { width: Val::Percent(100.0), height: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
    ));
    if let Some(c) = camera {
        root.insert(UiTargetCamera(c));
    }
    let art_modal = screen == Screen::Missions && ctx.modal;
    let b = if art_modal { crate::frontend::screens::stock::layout::art_box(ctx.b) } else { ctx.b };
    let fitted = Ctx { b, ..*ctx };
    root.with_children(|p| {
        p.spawn((StockBoxNode, Node { width: Val::Px(b.x), height: Val::Px(b.y), ..default() })).with_children(|p| match screen {
            Screen::Missions => missions(p, &fitted),
            Screen::Briefing => briefing(p, &fitted),
            Screen::Debrief => debrief(p, &fitted),
            _ => {}
        });
    });
}

fn put(p: &mut Box_, slot: CSlot, r: Rect, content: impl Bundle) {
    p.spawn((
        CPlaced(slot),
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), align_items: AlignItems::Center, ..default() },
        children![content],
    ));
}

/// A block region: a column for paragraphs.
fn block(p: &mut Box_, slot: CSlot, r: Rect, fill: impl FnOnce(&mut Box_)) {
    p.spawn((
        CPlaced(slot),
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), flex_direction: FlexDirection::Column, overflow: Overflow::clip(), ..default() },
    ))
    .with_children(fill);
}

fn para(t: &Theme, text: impl Into<String>, size: f32, colour: Color) -> impl Bundle {
    (Node { margin: UiRect::bottom(Val::Px(t.gap)), ..default() }, children![sprite_text_styled(text, size, colour, SpriteTextStyle::role(font_role(t, size)).wrap_to_parent().with_scalable(t.scalable_text))])
}

fn act_button(p: &mut Box_, ctx: &Ctx, slot: CSlot, text: &str, act: CampaignAct, on: bool) {
    let r = region(slot).px(ctx.b);
    let skin = match slot {
        CSlot::ListPlay | CSlot::BriefBack | CSlot::DebList => ShellButton::Left,
        CSlot::ListBack | CSlot::BriefStart | CSlot::DebNext => ShellButton::Right,
        _ => ShellButton::Center,
    };
    if on {
        put(p, slot, r, (kit_button(ctx.theme, text, r.width()), skin, act));
    } else {
        put(p, slot, r, (disabled_button(ctx.theme, text, r.width()), skin));
    }
}

fn title(p: &mut Box_, ctx: &Ctx, slot: CSlot, text: &str) {
    let t = ctx.theme;
    put(p, slot, region(slot).px(ctx.b), kit_text(t, t.caps(text, t.caps_titles), t.title_size, t.title));
}

fn current<'a>(ctx: &'a Ctx) -> Option<(&'a Campaign, &'a CampaignMission)> {
    let id = ctx.campaigns.campaign.as_deref()?;
    ctx.campaigns.mission(id, ctx.campaigns.mission)
}

/// The ink of the stock list window's heading and rows, and of Armada I's buttons: dark, as the
/// originals draw them (seen on the running originals).
const LIST_INK: Color = Color::srgb(0.03, 0.03, 0.05);

fn missions(p: &mut Box_, ctx: &Ctx) {
    if let Some(game) = ctx.card_game {
        // The originals open the list as a window over the Single Player screen, which stays as
        // it was: every card's picture, the chosen campaign's in its hover state (executable, static).
        let cs = ctx.campaigns;
        let chosen = cs.campaign.as_deref().and_then(|id| cs.book.campaigns.iter().position(|c| c.id == id));
        let opens = |i: usize| cs.card(i).is_some_and(|c| cs.is_open(&c.id));
        crate::frontend::screens::stock::campaign_art::spawn(p, game, Rect::from_corners(Vec2::ZERO, ctx.b), opens, chosen, false);
    }
    match ctx.stock_list() {
        Some(list) => stock_missions(p, ctx, list),
        None => kit_missions(p, ctx),
    }
}

/// A button of the stock list window: the install's picture under a word. The word is centred by the room left beside
/// it; a word wider than the button leaves none, so it starts at the left edge and is cut at the right one.
fn stock_button(theme: &Theme, node: Node, word: &str, size: f32, ink: Color, on: bool) -> impl Bundle {
    let room = || (Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, Pickable::IGNORE);
    (
        UiButton,
        if on { WidgetState::Normal } else { WidgetState::Disabled },
        Node { align_items: AlignItems::Center, overflow: Overflow::clip(), ..node },
        BackgroundColor(Color::NONE),
        children![room(), kit_text(theme, word.to_owned(), size, ink), room()],
    )
}

fn placed(r: Rect) -> Node {
    Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), ..default() }
}

/// The original's list window: the heading, a row for each mission that can be reached, the
/// confirmation and Cancel. Nothing else is drawn in it (both executables' paint routines, static;
/// seen on the running originals): a mission that cannot be reached yet has no row.
fn stock_missions(p: &mut Box_, ctx: &Ctx, list: StockList) {
    use crate::frontend::shell_art::{A1_BTN_SP_GAME, A1_BTN_SP_OK, A1_SP_SELECT, A2_MISSION_ROW, ShellSpriteButton, SpriteFallbackFill, SpriteHeld};
    let (t, cs) = (ctx.theme, ctx.campaigns);
    let plan = layout::stock_list(list);
    let frame = plan.panel.px(ctx.b);
    let fill = Color::srgb(0.01, 0.02, 0.04);
    p.spawn((
        crate::frontend::shell_art::MissionSelectBackdrop(fill),
        Node { border: UiRect::all(Val::Px(2.0)), ..placed(frame) },
        BackgroundColor(fill),
        BorderColor::all(t.accent2),
        Pickable::IGNORE,
    ));
    let row = plan.row.px(ctx.b);
    let size = (row.height() * 0.7).max(8.0);
    let plain = SpriteFallbackFill(Color::srgb(0.62, 0.66, 0.72));
    let heading = plan.title.px(ctx.b);
    match list {
        // Armada I's heading is a picture of the install; without it the words stand in.
        StockList::Armada1 => {
            p.spawn((CPlaced(CSlot::ListTitle), placed(heading), BackgroundColor(Color::NONE), ShellSpriteButton([A1_SP_SELECT; 3]), Pickable::IGNORE));
        }
        StockList::Armada2 | StockList::FleetOps => {
            p.spawn((
                CPlaced(CSlot::ListTitle),
                Node { align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..placed(heading) },
                Pickable::IGNORE,
                children![kit_text(t, ctx.list_word("title", "Select Mission"), (heading.height() * 0.8).max(8.0), LIST_INK)],
            ));
        }
    }
    let (row_art, button_art) = match list {
        StockList::Armada1 => (A1_BTN_SP_GAME, Some(A1_BTN_SP_OK)),
        StockList::Armada2 | StockList::FleetOps => (A2_MISSION_ROW, None),
    };
    let chosen = cs.campaign.as_deref().and_then(|id| cs.book.campaign(id));
    let area = plan.rows_area().px(ctx.b);
    let gap = (plan.pitch - plan.row.h) * ctx.b.y / crate::ui::shell_layout::DESIGN.y;
    p.spawn((
        CPlaced(CSlot::ListRows),
        MissionList,
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), overflow: Overflow { x: OverflowAxis::Clip, y: OverflowAxis::Scroll }, ..placed(area) },
    ))
    .with_children(|rows| {
        let Some(c) = chosen else { return };
        for m in c.missions.iter().filter(|m| cs.state(&c.id, m.index) != MissionState::Locked) {
            let node = Node { width: Val::Px(row.width()), height: Val::Px(row.height()), flex_shrink: 0.0, ..default() };
            let mut e = rows.spawn((stock_button(t, node, &mission_name(m), size, LIST_INK, true), ShellSpriteButton(row_art), plain, CampaignAct::Row(m.index)));
            if m.index == cs.mission {
                e.insert(SpriteHeld);
            }
        }
    });
    let picked = chosen.is_some_and(|c| cs.state(&c.id, cs.mission) != MissionState::Locked);
    for (slot, r, word, act, on) in [
        (CSlot::ListPlay, plan.ok.px(ctx.b), ctx.list_word("ok_button", "OK"), CampaignAct::Start, picked && !ctx.wait),
        (CSlot::ListBack, plan.cancel.px(ctx.b), ctx.list_word("cancel_button", "Cancel"), CampaignAct::ToSinglePlayer, true),
    ] {
        let size = (r.height() * 0.62).max(8.0);
        // Dark on Armada I's light pictures, light on the others' dark ones (seen on the running originals).
        let ink = if button_art.is_some() { LIST_INK } else if on { t.kit_text_on } else { t.text_off };
        let mut e = p.spawn((CPlaced(slot), stock_button(t, placed(r), &word, size, ink, on)));
        match button_art {
            Some(stems) => e.insert((ShellSpriteButton(stems), plain)),
            None => e.insert(if slot == CSlot::ListPlay { ShellButton::SmallLeft } else { ShellButton::SmallRight }),
        };
        if on {
            e.insert(act);
        }
    }
}

/// STA64's own mission list: every mission with its mark, and the picked mission's details.
fn kit_missions(p: &mut Box_, ctx: &Ctx) {
    let t = ctx.theme;
    let cs = ctx.campaigns;
    let Some(c) = cs.campaign.as_deref().and_then(|id| cs.book.campaign(id)) else {
        title(p, ctx, CSlot::ListTitle, &tr("Missions"));
        act_button(p, ctx, CSlot::ListBack, &tr("Previous menu"), CampaignAct::ToSinglePlayer, true);
        return;
    };
    title(p, ctx, CSlot::ListTitle, &campaign_name(c));
    let rows: Vec<String> = c
        .missions
        .iter()
        .map(|m| {
            let mark = match cs.state(&c.id, m.index) {
                MissionState::Locked => tr(" (locked)"),
                MissionState::Blocked(_) if !cs.can_start(&c.id, m.index) => tr(" (cannot run yet)"),
                _ if cs.is_won(&c.id, m.index) => tr(" (won)"),
                _ => String::new(),
            };
            format!("{}. {}{mark}", m.index + 1, mission_name(m))
        })
        .collect();
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let pick = cs.mission.min(c.missions.len().saturating_sub(1));
    let r = region(CSlot::ListRows).px(ctx.b);
    p.spawn((
        CPlaced(CSlot::ListRows),
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), flex_direction: FlexDirection::Column, overflow: Overflow { x: OverflowAxis::Clip, y: OverflowAxis::Scroll }, ..default() },
        children![(list(t, &refs, (!refs.is_empty()).then_some(pick)), MissionList)],
    ));
    let state = cs.state(&c.id, pick);
    let startable = cs.can_start(&c.id, pick);
    let picked = c.missions.get(pick);
    block(p, CSlot::ListDetails, region(CSlot::ListDetails).px(ctx.b), |d| {
        if let Some(overview) = &c.overview {
            d.spawn(para(t, overview.clone(), t.small_size, t.text_dim));
        }
        let Some(m) = picked else { return };
        d.spawn(para(t, mission_name(m), t.heading_size, t.title));
        match &state {
            MissionState::Locked => {
                let why = if cs.is_open(&c.id) { tr("Win the missions before it to open it.") } else { c.locked_text.clone().unwrap_or_else(|| tr("This campaign is locked.")) };
                d.spawn(para(t, why, t.text_size, t.warn));
            }
            MissionState::Blocked(reason) if !startable => {
                d.spawn(para(t, tr("This mission cannot be started yet."), t.text_size, t.bad));
                d.spawn(para(t, reason.clone(), t.small_size, t.text_dim));
            }
            MissionState::Blocked(_) | MissionState::Ready => {
                // What the last try to make this mission's script said, when it failed.
                let failures = ctx.convert.map_or(&[][..], |c| c.failures.as_slice());
                if let Some(why) = cs.conversion_failure(m, failures).filter(|_| state != MissionState::Ready) {
                    d.spawn(para(t, trf("This mission could not be made ready from your game files: {0}", &[&why]), t.small_size, t.bad));
                }
                if cs.is_edited(m) {
                    d.spawn(para(t, tr("You edited this mission's script: it is kept as you left it. Delete the file to have it made again."), t.small_size, t.warn));
                }
                if let Some(b) = &m.briefing {
                    d.spawn(para(t, first_paragraph(&b.text), t.text_size, t.text));
                }
            }
        }
    });
    act_button(p, ctx, CSlot::ListBack, &tr("Previous menu"), CampaignAct::ToSinglePlayer, true);
    act_button(p, ctx, CSlot::ListPlay, &tr("Briefing"), CampaignAct::ToBriefing, state != MissionState::Locked);
}

fn first_paragraph(text: &str) -> String {
    let t = text.trim();
    t.split("\n\n").next().unwrap_or(t).trim().to_owned()
}

fn briefing(p: &mut Box_, ctx: &Ctx) {
    let t = ctx.theme;
    let Some((c, m)) = current(ctx) else {
        title(p, ctx, CSlot::BriefTitle, &tr("Briefing"));
        act_button(p, ctx, CSlot::BriefBack, &tr("Mission list"), CampaignAct::ToMissions, true);
        return;
    };
    let name = m.briefing.as_ref().map(|b| b.title.clone()).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| mission_name(m));
    title(p, ctx, CSlot::BriefTitle, &name);
    block(p, CSlot::BriefText, region(CSlot::BriefText).px(ctx.b), |d| match &m.briefing {
        Some(b) if !b.text.trim().is_empty() => {
            for chunk in b.text.trim().split("\n\n") {
                d.spawn(para(t, chunk.trim().to_owned(), t.text_size, t.text));
            }
        }
        _ => {
            d.spawn(para(t, trf("{0}: no briefing text in the install.", &[&mission_name(m)]), t.text_size, t.text_dim));
        }
    });
    block(p, CSlot::BriefGoals, region(CSlot::BriefGoals).px(ctx.b), |d| {
        if let Some(b) = m.briefing.as_ref().filter(|b| !b.goals.is_empty()) {
            d.spawn(para(t, tr("Objectives"), t.heading_size, t.title));
            for g in &b.goals {
                d.spawn(para(t, format!("* {g}"), t.text_size, t.text));
            }
        }
    });
    let startable = ctx.campaigns.can_start(&c.id, m.index);
    act_button(p, ctx, CSlot::BriefBack, &tr("Mission list"), CampaignAct::ToMissions, true);
    let (label, on) = match startable {
        true if ctx.wait => (tr("Please wait"), false),
        true => (tr("Start mission"), true),
        false => (tr("Cannot start"), false),
    };
    act_button(p, ctx, CSlot::BriefStart, &label, CampaignAct::Start, on);
}

fn debrief(p: &mut Box_, ctx: &Ctx) {
    let t = ctx.theme;
    let Some(d) = &ctx.campaigns.debrief else {
        title(p, ctx, CSlot::DebTitle, &tr("Debrief"));
        act_button(p, ctx, CSlot::DebList, &tr("Previous menu"), CampaignAct::ToSinglePlayer, true);
        return;
    };
    let cs = ctx.campaigns;
    let mission = cs.mission(&d.campaign, d.mission);
    let name = mission.map_or_else(String::new, |(_, m)| mission_name(m));
    title(p, ctx, CSlot::DebTitle, &name);
    let (headline, colour) = match d.result {
        RunResult::Won => (tr("Mission accomplished"), t.good),
        RunResult::Lost => (tr("Mission failed"), t.bad),
        RunResult::Abandoned => (tr("Mission abandoned"), t.warn),
    };
    put(p, CSlot::DebResult, region(CSlot::DebResult).px(ctx.b), kit_text(t, t.caps(&headline, t.caps_titles), t.title_size, colour));
    block(p, CSlot::DebText, region(CSlot::DebText).px(ctx.b), |b| {
        match &d.transition {
            Transition::Next { campaign, mission } => {
                let next = cs.mission(campaign, *mission).map_or_else(String::new, |(_, m)| mission_name(m));
                b.spawn(para(t, trf("Next mission: {0}", &[&next]), t.text_size, t.text));
            }
            Transition::CampaignComplete { campaign, unlocked } => {
                let name = cs.book.campaign(campaign).map_or_else(String::new, campaign_name);
                b.spawn(para(t, trf("{0} is complete.", &[&name]), t.text_size, t.good));
                for u in unlocked {
                    let name = cs.book.campaign(u).map_or_else(|| u.clone(), campaign_name);
                    b.spawn(para(t, trf("{0} is now open.", &[&name]), t.text_size, t.text));
                }
            }
            Transition::Lost { .. } => {
                b.spawn(para(t, tr("Your progress is unchanged."), t.text_size, t.text));
            }
        }
        if let Some(why) = &d.blocked {
            b.spawn(para(t, trf("This mission cannot be finished yet: its script reached calls STA64 does not support ({0}). It was not counted as a loss.", &[why]), t.text_size, t.warn));
        }
        if let Some(e) = &d.save_error {
            b.spawn(para(t, trf("Progress could not be saved: {0}", &[e]), t.small_size, t.bad));
        }
    });
    if ctx.admirals_log {
        let area = region(CSlot::DebLog).px(ctx.b);
        put(p, CSlot::DebLog, area, (
            kit_button(t, &tr("View Admiral’s Log"), area.width()),
            crate::ui::admirals_log::OpenLog::Last,
        ));
    }
    act_button(p, ctx, CSlot::DebList, &tr("Mission list"), CampaignAct::ToMissions, true);
    match &d.transition {
        Transition::Next { mission, .. } => {
            act_button(p, ctx, CSlot::DebRetry, &tr("Play again"), CampaignAct::Pick(d.mission), !ctx.wait);
            act_button(p, ctx, CSlot::DebNext, &tr("Next mission"), CampaignAct::Pick(*mission), !ctx.wait);
        }
        Transition::CampaignComplete { .. } => {
            act_button(p, ctx, CSlot::DebNext, &tr("Single player"), CampaignAct::ToSinglePlayer, !ctx.wait);
        }
        Transition::Lost { mission, .. } => {
            act_button(p, ctx, CSlot::DebNext, &tr("Retry"), CampaignAct::Pick(*mission), !ctx.wait);
        }
    }
}

/// Single Player's card for campaign `i`: the text and whether it opens. `None`: no such campaign
/// (the card stays off with the stock caption).
pub fn card(campaigns: Option<&Campaigns>, i: usize) -> Option<(String, bool)> {
    let cs = campaigns?;
    let c = cs.card(i)?;
    Some((cs.card_text(c), cs.is_open(&c.id)))
}
