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
//! - **Mission list.** Every mission of the campaign, each marked won, locked (not reached
//!   yet, or its campaign is locked) or blocked ([`CampaignBook::blocked`]: the mission cannot
//!   run to a win in STA64 yet; the picked mission's reason is shown and it cannot be started).
//!   Under the rows, the in-game conversion (LUA-15k, `game::convert_frontend`): its progress or
//!   result line, Cancel while it runs, else Prepare missions or Convert again; a blocked mission shows
//!   the conversion's failure for it, and a converted script the player edited is marked.
//! - **Briefing.** The text of the book (the objectives file the mission's script names: title,
//!   summary, goals). Start waits while a bridge scene is playing
//!   ([`MissionMovieLog::busy`](crate::media::campaign::MissionMovieLog::busy)).
//! - **Debrief.** After the mission ends (`game::mission_host`): won (next mission, or the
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

use layout::{CSlot, Confirm, confirm, region, slot_region};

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
    /// The last mission's result, for the debrief.
    pub debrief: Option<Debrief>,
    /// Why saved progress was not used (shown once in the log).
    pub load_warning: Option<String>,
    /// Missions whose script is a converted Armada II DLL mission (lower-case `.bzn`
    /// names): experimental, marked as such on the screens.
    pub experimental: std::collections::BTreeSet<String>,
    /// Missions among those that carry a converted script whose file the player edited since the
    /// conversion wrote it (lower-case `.bzn` names): a run keeps them, "Convert again" replaces them.
    pub edited: std::collections::BTreeSet<String>,
    /// Whether the in-game conversion can be offered here: the base game of an install (D6: a mod's
    /// chain is not converted) with missions waiting for a conversion or one already mounted.
    pub convertible: bool,
}

impl Campaigns {
    /// A player's campaigns: progress read from `store` when it has a file for this book.
    pub fn new(book: CampaignBook, host: Arc<dyn MissionHost + Send + Sync>, store: ProgressStore) -> Campaigns {
        let (progress, load_warning) = store.load(&book);
        let blocked = book.blocked();
        Campaigns { book, progress, store, host, blocked, campaign: None, mission: 0, debrief: None, load_warning, experimental: Default::default(), edited: Default::default(), convertible: false }
    }

    /// Mark the missions whose script file exists under `converted` (a mounted conversion,
    /// [`sta_mission::converted`]) as experimental, except those whose path is in `own` (lower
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
                    self.experimental.insert(m.bzn.to_ascii_lowercase());
                    if edited.contains(&path.to_ascii_lowercase()) {
                        self.edited.insert(m.bzn.to_ascii_lowercase());
                    }
                }
            }
        }
    }

    /// Whether the mission runs a converted (experimental) script.
    pub fn is_experimental(&self, m: &CampaignMission) -> bool {
        self.experimental.contains(&m.bzn.to_ascii_lowercase())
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

    /// The campaign shown on card `i` of Single Player: the book's `i`-th (the shell's slot order).
    pub fn card(&self, i: usize) -> Option<&Campaign> {
        self.book.campaigns.get(i)
    }

    /// Whether the campaign is open (it has missions and what it requires is complete).
    pub fn is_open(&self, campaign: &str) -> bool {
        self.progress.is_open(&self.book, campaign)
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
        self.mission = match &transition {
            Transition::Next { mission, .. } => *mission,
            _ => mission,
        };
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

/// What a request to the conversion asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvertMode {
    /// Prepare missions: a normal run (the cache and the stamp may answer for it).
    Prepare,
    /// Convert again: ignore the cache and the stamp. The scripts the player edited are kept.
    Again,
    /// Replace edited scripts: as `Again`, and each script the player edited is moved aside (as
    /// `<name>.old`) and the tool's own is written in its place. Only this asks for that.
    ReplaceEdited,
}

/// Prepare the missions: written by the mission list's conversion buttons and the automatic start,
/// read by `game::convert_frontend`, which knows the install.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestConversion {
    pub mode: ConvertMode,
}

/// Start this mission: written by the briefing's Start, read by `game::mission_host`.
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
    /// One of the mission list's conversion buttons.
    Convert(ConvertMode),
    /// The mission list's Cancel, while the conversion runs.
    CancelConvert,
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

/// Clicks on campaign controls and on the mission list.
#[allow(clippy::too_many_arguments)]
pub(crate) fn on_buttons(
    mut clicks: MessageReader<ButtonClicked>,
    mut picks: MessageReader<ListSelected>,
    acts: Query<&CampaignAct>,
    lists: Query<(), With<MissionList>>,
    campaigns: Option<ResMut<Campaigns>>,
    log: Option<Res<MissionMovieLog>>,
    mut next: ResMut<NextState<Screen>>,
    mut start: MessageWriter<StartMission>,
    mut convert: MessageWriter<RequestConversion>,
    mut cancel: MessageWriter<crate::game::mission_convert::CancelConversion>,
) {
    let Some(mut campaigns) = campaigns else {
        clicks.clear();
        picks.clear();
        return;
    };
    for p in picks.read() {
        if lists.contains(p.list) && campaigns.mission != p.index {
            campaigns.mission = p.index;
        }
    }
    for ButtonClicked(e) in clicks.read() {
        let Ok(&act) = acts.get(*e) else { continue };
        match act {
            CampaignAct::Card(i) => {
                let Some(c) = campaigns.card(i) else { continue };
                if !campaigns.is_open(&c.id) {
                    continue;
                }
                let (id, furthest) = (c.id.clone(), campaigns.progress.state(&c.id).reached.min(c.missions.len().saturating_sub(1)));
                campaigns.campaign = Some(id);
                campaigns.mission = furthest;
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
            CampaignAct::Pick(m) => {
                campaigns.mission = m;
                next.set(Screen::Briefing);
            }
            CampaignAct::Convert(mode) => {
                convert.write(RequestConversion { mode });
            }
            CampaignAct::CancelConvert => {
                cancel.write(crate::game::mission_convert::CancelConversion);
            }
            CampaignAct::Start => {
                let Some(id) = campaigns.campaign.clone() else { continue };
                if campaigns.state(&id, campaigns.mission) == MissionState::Ready && !log.as_ref().is_some_and(|l| l.busy()) {
                    start.write(StartMission { campaign: id, mission: campaigns.mission });
                }
            }
        }
    }
}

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
    (config, data): (Option<Res<crate::frontend::screens::ScreensConfig>>, Option<Res<crate::frontend::screens::ScreenData>>),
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
    spawn(&mut commands, screen, &Ctx { theme: &theme, campaigns: &campaigns, convert: convert.as_deref(), wait, b: stock_box.0, admirals_log: admirals_log.as_deref().is_some_and(crate::ui::admirals_log::AdmiralsLog::has_campaign), modal, armada1, card_game }, camera.map(|c| c.0));
}

// ---------------------------------------------------------------------------
// The screens
// ---------------------------------------------------------------------------

/// What a campaign screen is drawn from.
pub struct Ctx<'a> {
    pub theme: &'a Theme,
    pub campaigns: &'a Campaigns,
    /// The in-game conversion's state (`game::mission_convert`), when the game has it.
    pub convert: Option<&'a crate::game::mission_convert::ConversionState>,
    /// A bridge scene is playing: Start and Next wait.
    pub wait: bool,
    /// The box the regions are fractions of, logical px.
    pub b: Vec2,
    pub admirals_log: bool,
    /// Stock look: the mission list is the narrow modal and OK starts the mission directly.
    pub modal: bool,
    /// Stock Armada I uses the 192x405 `sppanel` modal and `spok` buttons.
    pub armada1: bool,
    /// The stock game whose campaign cards stay behind the list window; stock Armada II also
    /// places the window itself.
    pub card_game: Option<crate::frontend::screens::stock::campaign_art::CardGame>,
}

impl Ctx<'_> {
    /// Stock Armada II's own list window: the game's content under its own look.
    fn armada2_window(&self) -> bool {
        self.modal && !self.armada1 && self.card_game == Some(crate::frontend::screens::stock::campaign_art::CardGame::Armada2)
    }

    /// The stock list window's rectangle in the box.
    fn panel(&self) -> Rect {
        let panel = if self.armada1 {
            layout::A1_MISSION_PANEL
        } else if self.armada2_window() {
            layout::A2_MISSION_PANEL
        } else {
            layout::FO_MISSION_PANEL
        };
        panel.px(self.b)
    }
}

/// Whether the mission list is the stock modal: a stock-drawn profile under the stock layout.
pub fn stock_modal(profile: Option<&crate::shared::ui_profile::UiProfile>, layout: crate::frontend::screens::stock::ScreenLayout) -> bool {
    layout == crate::frontend::screens::stock::ScreenLayout::Stock && crate::frontend::shell_art::drawn_under(profile)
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

fn mission_region(ctx: &Ctx, slot: CSlot) -> Rect {
    let r = if ctx.modal && ctx.armada1 {
        layout::a1_modal_region(slot).unwrap_or_else(|| slot_region(ctx.modal, slot))
    } else if ctx.armada2_window() {
        layout::a2_modal_region(slot).unwrap_or_else(|| slot_region(ctx.modal, slot))
    } else if ctx.modal {
        layout::fo_modal_region(slot).unwrap_or_else(|| slot_region(ctx.modal, slot))
    } else {
        slot_region(ctx.modal, slot)
    };
    r.px(ctx.b)
}

fn act_button(p: &mut Box_, ctx: &Ctx, slot: CSlot, text: &str, act: CampaignAct, on: bool) {
    let r = mission_region(ctx, slot);
    let skin = match slot {
        CSlot::ListPlay => ShellButton::SmallLeft,
        CSlot::ListBack => ShellButton::SmallRight,
        CSlot::BriefBack | CSlot::DebList => ShellButton::Left,
        CSlot::BriefStart | CSlot::DebNext => ShellButton::Right,
        _ => ShellButton::Center,
    };
    let mut t = ctx.theme.clone();
    if ctx.modal && matches!(slot, CSlot::ListPlay | CSlot::ListBack | CSlot::ListConvert | CSlot::ListReplace) {
        t.button_h = r.height();
        t.text_size = (r.height() * 0.56).clamp(11.0, t.text_size);
    }
    let a1_sprite = if ctx.modal && ctx.armada1 {
        match slot {
            CSlot::ListPlay | CSlot::ListBack => Some(crate::frontend::shell_art::A1_BTN_SP_OK),
            CSlot::ListConvert | CSlot::ListReplace => Some(crate::frontend::shell_art::A1_BTN_SP_GAME),
            _ => None,
        }
    } else {
        None
    };
    if let Some(stems) = a1_sprite {
        t.caps_buttons = false;
        t.kit_text_on = Color::srgb(0.92, 0.96, 1.0);
        if on {
            put(p, slot, r, (kit_button(&t, text, r.width()), crate::frontend::shell_art::A1SpriteButton(stems), act));
        } else {
            put(p, slot, r, (disabled_button(&t, text, r.width()), crate::frontend::shell_art::A1SpriteButton(stems)));
        }
    } else if on {
        put(p, slot, r, (kit_button(&t, text, r.width()), skin, act));
    } else {
        put(p, slot, r, (disabled_button(&t, text, r.width()), skin));
    }
}

fn title(p: &mut Box_, ctx: &Ctx, slot: CSlot, text: &str) {
    let t = ctx.theme;
    let r = mission_region(ctx, slot);
    if ctx.modal && t.scalable_text && slot == CSlot::ListTitle {
        // MissionSelectBG.bmp bakes "Select Mission" at the top of the modal; hide the
        // fallback title when mounted art is active so the two do not collide.
        put(p, slot, r, (kit_text(t, t.caps(text, t.caps_titles), t.title_size, t.title), crate::frontend::shell_art::ShellFallbackFrame));
    } else {
        put(p, slot, r, kit_text(t, t.caps(text, t.caps_titles), t.title_size, t.title));
    }
}

fn current<'a>(ctx: &'a Ctx) -> Option<(&'a Campaign, &'a CampaignMission)> {
    let id = ctx.campaigns.campaign.as_deref()?;
    ctx.campaigns.mission(id, ctx.campaigns.mission)
}

fn missions(p: &mut Box_, ctx: &Ctx) {
    let t = ctx.theme;
    if let Some(game) = ctx.card_game {
        // The originals open the list as a window over the Single Player screen, which stays as
        // it was: every card's picture, the chosen campaign's in its hover state (executable, static).
        let cs = ctx.campaigns;
        let chosen = cs.campaign.as_deref().and_then(|id| cs.book.campaigns.iter().position(|c| c.id == id));
        let opens = |i: usize| cs.card(i).is_some_and(|c| cs.is_open(&c.id));
        crate::frontend::screens::stock::campaign_art::spawn(p, game, Rect::from_corners(Vec2::ZERO, ctx.b), opens, chosen, false);
    }
    if ctx.modal {
        // Opaque modal frame behind the mission list, matching the mounted modal bitmap's native
        // aspect ratio on the 4:3 box so the panel never stretches.
        let frame_rect = ctx.panel();
        let fill = Color::srgb(0.01, 0.02, 0.04);
        p.spawn((
            crate::frontend::shell_art::MissionSelectBackdrop(fill),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(frame_rect.min.x),
                top: Val::Px(frame_rect.min.y),
                width: Val::Px(frame_rect.width()),
                height: Val::Px(frame_rect.height()),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(fill),
            BorderColor::all(t.accent2),
            Pickable::IGNORE,
        ));
    }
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
                MissionState::Blocked(_) => tr(" (cannot run yet)"),
                MissionState::Ready if cs.is_won(&c.id, m.index) && cs.is_edited(m) => tr(" (won, edited)"),
                MissionState::Ready if cs.is_edited(m) => tr(" (edited)"),
                MissionState::Ready if cs.is_won(&c.id, m.index) && cs.is_experimental(m) => tr(" (won, experimental)"),
                MissionState::Ready if cs.is_won(&c.id, m.index) => tr(" (won)"),
                MissionState::Ready if cs.is_experimental(m) => tr(" (experimental)"),
                MissionState::Ready => String::new(),
            };
            format!("{}. {}{mark}", m.index + 1, mission_name(m))
        })
        .collect();
    let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
    let pick = cs.mission.min(c.missions.len().saturating_sub(1));
    let r = mission_region(ctx, CSlot::ListRows);
    p.spawn((
        CPlaced(CSlot::ListRows),
        Node { position_type: PositionType::Absolute, left: Val::Px(r.min.x), top: Val::Px(r.min.y), width: Val::Px(r.width()), height: Val::Px(r.height()), flex_direction: FlexDirection::Column, overflow: Overflow { x: OverflowAxis::Clip, y: OverflowAxis::Scroll }, ..default() },
        children![(list(t, &refs, (!refs.is_empty()).then_some(pick)), MissionList)],
    ));
    let state = cs.state(&c.id, pick);
    let picked = c.missions.get(pick);
    block(p, CSlot::ListDetails, mission_region(ctx, CSlot::ListDetails), |d| {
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
            MissionState::Blocked(reason) => {
                d.spawn(para(t, tr("This mission cannot be started yet."), t.text_size, t.bad));
                d.spawn(para(t, reason.clone(), t.small_size, t.text_dim));
                let failures = ctx.convert.map_or(&[][..], |c| c.failures.as_slice());
                if let Some(why) = cs.conversion_failure(m, failures) {
                    d.spawn(para(t, trf("The conversion of this mission failed: {0}", &[&why]), t.small_size, t.bad));
                } else if matches!(m.script, MissionScript::LegacyDll { .. }) {
                    // the sentence names the button the player has
                    match conversion_offer(cs, ctx.convert) {
                        Offer::Prepare => {
                            d.spawn(para(t, tr("Prepare missions converts it from your own game files."), t.small_size, t.warn));
                        }
                        Offer::Again => {
                            d.spawn(para(t, tr("Convert again tries it once more from your own game files."), t.small_size, t.warn));
                        }
                        Offer::None => {}
                    }
                }
            }
            MissionState::Ready => {
                if cs.is_edited(m) {
                    d.spawn(para(t, tr("You edited this converted script: it is kept as you left it. Replace edited scripts moves it aside as a .old file and writes a fresh conversion."), t.small_size, t.warn));
                } else if cs.is_experimental(m) {
                    d.spawn(para(t, tr("Experimental: converted from the original mission file. It may stop early or misbehave."), t.small_size, t.warn));
                }
                if let Some(b) = &m.briefing {
                    d.spawn(para(t, first_paragraph(&b.text), t.text_size, t.text));
                }
            }
        }
    });
    act_button(p, ctx, CSlot::ListBack, &tr(if ctx.modal { "Cancel" } else { "Previous menu" }), CampaignAct::ToSinglePlayer, true);
    match confirm(ctx.modal, state == MissionState::Ready, state != MissionState::Locked) {
        Confirm::Start => act_button(p, ctx, CSlot::ListPlay, &tr("OK"), CampaignAct::Start, !ctx.wait),
        Confirm::Briefing => act_button(p, ctx, CSlot::ListPlay, &tr("Briefing"), CampaignAct::ToBriefing, true),
        Confirm::Off => act_button(p, ctx, CSlot::ListPlay, &tr(if ctx.modal { "OK" } else { "Briefing" }), CampaignAct::ToBriefing, false),
    }
    conversion_controls(p, ctx);
}

/// The status line under the list and the conversion's button: Cancel while it runs, else Prepare
/// missions (nothing converted yet) or Convert again.
fn conversion_controls(p: &mut Box_, ctx: &Ctx) {
    let (t, cs) = (ctx.theme, ctx.campaigns);
    let state = ctx.convert;
    if let Some((text, colour)) = state.and_then(|s| conversion_status(cs, s, t)) {
        block(p, CSlot::ListStatus, mission_region(ctx, CSlot::ListStatus), |d| {
            d.spawn(para(t, text, t.small_size, colour));
        });
    }
    if state.is_some_and(|s| s.running) {
        act_button(p, ctx, CSlot::ListConvert, &tr("Cancel"), CampaignAct::CancelConvert, true);
        return;
    }
    match conversion_offer(cs, state) {
        Offer::None => return,
        Offer::Prepare => act_button(p, ctx, CSlot::ListConvert, &tr("Prepare missions"), CampaignAct::Convert(ConvertMode::Prepare), true),
        Offer::Again => act_button(p, ctx, CSlot::ListConvert, &tr("Convert again"), CampaignAct::Convert(ConvertMode::Again), true),
    }
    // Replacing what the player edited is its own button, named for what it does
    let n = cs.edited.len();
    if n > 0 {
        let label = if n == 1 { tr("Replace 1 edited script") } else { trf("Replace {0} edited scripts", &[&n.to_string()]) };
        act_button(p, ctx, CSlot::ListReplace, &label, CampaignAct::Convert(ConvertMode::ReplaceEdited), true);
    }
}

/// Which conversion button the list offers, when none runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Offer {
    /// None: not the base game, or a refusal the player cannot act on (the data folder inside the
    /// install, say).
    None,
    /// Prepare missions: nothing is converted and the last run did not end in a result.
    Prepare,
    /// Convert again: something is converted, or a normal run ended without doing more.
    Again,
}

/// The one rule for the button and the sentence a waiting mission shows.
fn conversion_offer(cs: &Campaigns, state: Option<&crate::game::mission_convert::ConversionState>) -> Offer {
    use crate::game::mission_convert::Outcome;
    let refused = state.is_some_and(|s| matches!(&s.outcome, Some(Outcome::Refused(r)) if r.is_fault()));
    if !cs.convertible || refused || state.is_some_and(|s| s.running) {
        return Offer::None;
    }
    let ended_without_more = state.is_some_and(|s| matches!(s.outcome, Some(Outcome::Skipped | Outcome::Completed { .. })));
    if !cs.experimental.is_empty() || ended_without_more { Offer::Again } else { Offer::Prepare }
}

/// "4 missions ready (experimental)", for the status line and the notice.
pub fn missions_ready(n: usize) -> String {
    if n == 1 { tr("1 mission ready (experimental)") } else { trf("{0} missions ready (experimental)", &[&n.to_string()]) }
}

/// What the conversion tells the player under the list: the progress while it runs, else how the
/// last run ended (nothing when there was none, or it did nothing).
fn conversion_status(cs: &Campaigns, s: &crate::game::mission_convert::ConversionState, t: &Theme) -> Option<(String, Color)> {
    use crate::game::mission_convert::Outcome;
    if s.running {
        let text = if s.total == 0 { tr("Preparing missions") } else { trf("Preparing missions {0} of {1}", &[&(s.done + 1).min(s.total).to_string(), &s.total.to_string()]) };
        return Some((text, t.text));
    }
    let kept = if cs.edited.is_empty() { String::new() } else { trf(" {0} edited script(s) kept.", &[&cs.edited.len().to_string()]) };
    Some(match s.outcome.as_ref()? {
        Outcome::Completed { converted, failed, .. } if *failed > 0 => (trf("{0}; {1} could not be converted.{2}", &[&missions_ready(*converted), &failed.to_string(), &kept]), t.warn),
        Outcome::Completed { converted, .. } if *converted > 0 => (trf("{0}.{1}", &[&missions_ready(*converted), &kept]), t.good),
        Outcome::Completed { .. } | Outcome::Skipped | Outcome::AlreadyRunning => return None,
        Outcome::Cancelled { .. } => (tr("Preparing the missions was cancelled."), t.warn),
        Outcome::Aborted(why) => (trf("Preparing the missions stopped: {0}", &[why]), t.bad),
        Outcome::Busy => (tr("Another STA64 is preparing these missions."), t.warn),
        Outcome::Refused(r) if r.is_fault() => (trf("The missions cannot be prepared: {0}", &[&r.to_string()]), t.bad),
        Outcome::Refused(_) => return None,
    })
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
    let state = ctx.campaigns.state(&c.id, m.index);
    act_button(p, ctx, CSlot::BriefBack, &tr("Mission list"), CampaignAct::ToMissions, true);
    let (label, on) = match &state {
        MissionState::Ready if ctx.wait => (tr("Please wait"), false),
        MissionState::Ready => (tr("Start mission"), true),
        _ => (tr("Cannot start"), false),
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
