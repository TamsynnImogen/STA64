//! Campaign missions in the client (INT-M6): a game started from a campaign mission owns
//! a mission runtime, ticks it with the sim, shows what it asks for and returns to the
//! debrief with the result recorded.
//!
//! ```text
//!   StartMission --(on_start_mission)--> Loading --(map view builds the game)--> InGame
//!        (campaign screens)                          MissionLaunch + MissionHandle
//!                                                                         |
//!   Debrief <--(finish_mission, OnEnter FrontEnd)-- LeaveMatch <--(run_mission: script ended)
//! ```
//!
//! # Ticking, and what is replay-safe
//!
//! The map view builds the sim from the mission's BZN ([`crate::map`], `build_mission_sim`):
//! the seats are the campaign's (`sta_mission::campaign::map_setup`: eight seats, seat 0 the
//! player) and the mission's Lua runtime ([`sta_mission::campaign::launch_runtime`]) is attached
//! to the [`SimLink`] as a controller, like the skirmish AI. So after every tick the script
//! thinks over the new view and the tick's events, in the same place of the same order every
//! run, and its commands go to the router like a player's (D3: controllers run on the host and
//! replays record their commands, never the script). Presentation requests are `SimEvent::Present`
//! events: the sim link already sends them as [`SimMsg`] to UI-30's consumers (titles, fades,
//! camera, movies).
//!
//! Movie, audio, message, cineractive and Enter replies are stamped as player commands.
//! The mission controller receives each reply as a simulation event before running that
//! tick's callbacks. The audio layer reports `SoundDone` at the end of the clip, or
//! immediately when the clip cannot play.
//!
//! # AI seats and the plans scripts load (AI-06)
//!
//! The non-human seats of the mission get a [`sta_ai::MissionAiHub`] controller: passive (no
//! building, no waves) until the script loads a plan with `Player:loadAIP` / `AI_Team_Load_AIP`.
//! [`MissionHandle`]'s controller runs the script, hands the requests it took
//! (`MissionRuntime::take_ai_requests`: the plan loads and, since LUA-20, the AI switches
//! `DisableAllAITeams`, `EnableAllAITeams`, `EnableTeam`, `DisableTeam`, `SetIsAITeam`,
//! `ResetStrategyCycle`) to the hub, then thinks the seats, in seat order, over
//! the same view and events; their commands join the script's in the same `out` vector and reach
//! the router like a player's, numbered from `0x4000_0000` so they never collide with the
//! script's. A load or a switch therefore applies on the tick the script asks for it. The files are the
//! install's `AI/AIPs/*.aip` ([`MissionHost::aip_library`]); a plan load that names none, or
//! names a seat with no AI, changes nothing and is listed by [`MissionHandle::unresolved_aips`]. A
//! switch never is: on a seat with no AI (the human's) it is the original's no-op, and a number
//! that names no seat is dropped by the Armada II binding (the Armada I binding raises).
//!
//! **Not replay-safe: the plan and the flags.** The plan and the per-seat `ai` / `enabled` flags
//! (LUA-20) reach the seat through the hub, outside the command stream, and are not in a snapshot:
//! a save taken after a load or a switch loses them (SIM-61's row). A replay never runs the AI at
//! all (D3), only the commands it recorded. The seats' commands are deterministic for a given game
//! for the same view, events, and request order.
//!
//! # The mission's end
//!
//! The script ends a mission with `Mission:finish(won, delay)` (or `SucceedMission` /
//! `FailMission`); [`scan_outcome`] reads it each frame. The mission goes on for `delay` seconds of
//! sim time and while a bridge scene plays ([`MissionMovieLog::busy`], with a limit), then writes
//! [`LeaveMatch`]. Back at the front end [`finish_mission`] records the result
//! ([`Campaigns::finish`](crate::frontend::campaign::Campaigns::finish): progress, saved) and opens
//! the debrief; a stock look has no such screen and goes back to Single Player, under the Admiral's
//! Log (the Armada II family), or to the campaign's mission list (Armada I). F10 before the end abandons the mission: a loss, progress unchanged. A mission
//! whose script does not load never reaches `InGame` and goes back to the mission list.

use std::sync::{Arc, Mutex, PoisonError};

use bevy::prelude::*;
use sta_content::{ContentDb, MapDef, Races};
use sta_core::{PlayerId, TICK_HZ};
use sta_mission::api::PlayerNumbering;
use sta_mission::map_labels::{LabelGap, LabelKind, read_map_label_gaps};
use sta_mission::campaign::{Campaign, CampaignBook, CampaignMission, MapPaths, MissionHost, ScriptReader, launch_runtime_with_bridge_mode, map_setup, read_map_paths, resolved_script, scan_outcome};
use sta_mission::catch_up::Trace;
use sta_mission::runtime::MissionRuntime;
use sta_sim::command::Command;
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{SimEvent, Sim, TeamId, WorldView};

use crate::shared::local_player::LocalRace;
use super::flow::ActiveMatch;
use crate::shared::run::LeaveMatch;
use crate::shared::mission_run::MissionRun;
use crate::shared::run::{MatchFogLifted, MatchMap, MissionRunning};
use crate::app::{AppState, GameSet};
use crate::frontend::campaign::{Campaigns, MissionState, Preparation, ProgressStore, RunResult, StartMission, mission_name};
use crate::frontend::loading::{LoadInfo, LoadProgress};
use crate::frontend::screens::{Screen, ScreenData};
use crate::map::MapSeat;
use crate::media::campaign::{MissionBegan, MissionEnded, MissionMovieLog, MissionMovies};
use crate::sim_link::{SimLink, SimMsg};
use crate::shared::notices::{Notice, Severity};
use crate::ui::presentation::{ObjectivesView, ScriptReply};

/// Seconds of sim time a finished mission waits for a bridge scene to end before it closes anyway.
const MOVIE_WAIT_SECS: u64 = 60;

/// A campaign mission about to be played: what the map view needs to build its game.
#[derive(Resource, Clone)]
pub struct MissionLaunch {
    pub campaign: String,
    pub mission: usize,
    pub seed: u64,
    /// The map as the book lists it (`m01.bzn`).
    pub bzn: String,
    /// The map's name in the map browser (`m01`, lower case).
    pub map: String,
    pub title: String,
    /// The script's VFS path.
    pub script: String,
    book_digest: u64,
    reader: ScriptReader,
    seat: (PlayerId, PlayerNumbering),
    /// The map's named paths for `A2.paths`.
    paths: MapPaths,
    /// Labels of the map's scenery props, which no sim object carries.
    scenery: Vec<LabelGap>,
    /// The AIPs the script may load (AI-06).
    aips: sta_ai::AipLibrary,
    /// The seats' start values from the map's team table.
    start_stock: sta_mission::start_stock::StartStock,
    /// The difficulty the player starts the mission on (`GameOptions::campaign_difficulty`).
    pub difficulty: sta_content::Difficulty,
}

impl std::fmt::Debug for MissionLaunch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MissionLaunch").field("campaign", &self.campaign).field("mission", &self.mission).field("map", &self.map).field("script", &self.script).finish_non_exhaustive()
    }
}

impl MissionLaunch {
    /// The launch of `mission` of `campaign`: it must be reachable and able to run
    /// ([`Campaigns::state`]), and its script resolves through the book's host.
    pub fn new(campaigns: &Campaigns, campaign: &str, mission: usize) -> Result<MissionLaunch, String> {
        let (_, m) = campaigns.mission(campaign, mission).ok_or_else(|| format!("{campaign} has no mission {mission}"))?;
        match campaigns.state(campaign, mission) {
            MissionState::Ready => {}
            MissionState::Locked => return Err(format!("{} is locked", mission_name(m))),
            MissionState::Blocked(why) => return Err(format!("{} cannot run yet: {why}", mission_name(m))),
        }
        Self::from_book(campaigns, campaign, mission, campaigns.seed(campaign, mission))
    }

    pub(crate) fn from_save(campaigns: &Campaigns, identity: &sta_sim::save::MissionIdentity, seed: u64) -> Result<Self, String> {
        if campaigns.book.digest() != identity.campaign_digest {
            return Err("the installed campaign list changed".into());
        }
        let (campaign, index) = identity.mission.rsplit_once('/').ok_or("the saved mission name is invalid")?;
        let mission = index.parse().map_err(|_| "the saved mission number is invalid")?;
        if campaigns.convertible && campaigns.waits_for_conversion(campaign, mission) {
            return Err("the mission's script, which is made from your game files, is not there any more; start the mission once to have it made again, then load the save".into());
        }
        let launch = Self::from_book(campaigns, campaign, mission, seed)?;
        if launch.script != identity.script_path {
            return Err("the saved mission's script path changed".into());
        }
        Ok(launch)
    }

    fn from_book(campaigns: &Campaigns, campaign: &str, mission: usize, seed: u64) -> Result<Self, String> {
        let (c, m) = campaigns.mission(campaign, mission).ok_or_else(|| format!("{campaign} has no mission {mission}"))?;
        let (script, reader) = campaigns.host.script(c, m)?;
        Ok(MissionLaunch {
            campaign: campaign.to_owned(),
            mission,
            seed,
            bzn: m.bzn.clone(),
            map: m.stem().to_ascii_lowercase(),
            title: mission_name(m),
            script,
            book_digest: campaigns.book.digest(),
            reader,
            seat: campaigns.host.seat(),
            paths: campaigns.host.map_paths(c, m),
            scenery: campaigns.host.map_label_gaps(c, m, &Default::default()),
            aips: campaigns.host.aip_library(),
            start_stock: campaigns.host.start_stock(c, m),
            difficulty: sta_content::Difficulty::default(),
        })
    }

    /// The seat the player takes.
    pub fn player(&self) -> PlayerId {
        self.seat.0
    }

    /// The game over `map`: the campaign's seats ([`map_setup`]), on the player's difficulty.
    pub fn setup(&self, map: MapDef, content: Arc<ContentDb>) -> GameSetup {
        let mut setup = map_setup(map, content, self.seed);
        setup.options.campaign_difficulty = Some(self.difficulty);
        setup
    }

    /// A stand-in setup for the loading phase, before the map view has converted the map: it
    /// names the map the browser must build and holds the player's seat.
    pub fn placeholder(&self, content: Arc<ContentDb>) -> GameSetup {
        let mut map = MapDef::empty();
        map.name.clone_from(&self.map);
        let player = |id: u8, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: String::new(), control };
        GameSetup { seed: self.seed, map: Arc::new(map), content, players: vec![player(self.seat.0.0, Control::Human)], options: GameOptions::default() }
    }

    /// Load the script over the built game and share it between the link and the host.
    pub fn attach(&self, setup: &GameSetup, sim: &Sim) -> Result<MissionHandle, String> {
        self.attach_with_bridge_mode(setup, sim, false)
    }

    fn attach_with_bridge_mode(&self, setup: &GameSetup, sim: &Sim, legacy_bridge_movies: bool) -> Result<MissionHandle, String> {
        let runtime = launch_runtime_with_bridge_mode(
            &self.script, self.reader.clone(), self.seed, self.seat, setup, sim, self.paths.clone(), self.scenery.clone(),
            self.start_stock.clone(), legacy_bridge_movies,
        ).map_err(|e| e.to_string())?;
        let hub = sta_ai::MissionAiHub::new(self.aips.clone());
        runtime.attach_ai_hub(hub.clone());
        let ai = setup.players.iter().filter(|p| !matches!(p.control, Control::Human)).map(|p| hub.controller(setup, p.id)).collect();
        Ok(MissionHandle {
            runtime: Arc::new(Mutex::new(runtime)), seats: Arc::new(Mutex::new(Seats { hub, ai })),
            trace: Arc::new(Mutex::new(Trace::default().with_legacy_bridge_movies(legacy_bridge_movies))),
        })
    }

    pub(crate) fn restore(
        &self,
        setup: &GameSetup,
        initial: Sim,
        loaded: &sta_sim::save::Loaded,
        keep_going: impl FnMut() -> bool,
    ) -> Result<(Sim, MissionHandle), String> {
        let [record] = loaded.controllers.as_slice() else { return Err("the mission's controller trace is missing".into()); };
        let trace = Trace::read(record.version, &record.data)?;
        let handle = self.attach_with_bridge_mode(setup, &initial, trace.legacy_bridge_movies())?;
        let mut controller = handle.shared_controller();
        let sim = sta_mission::catch_up::replay(initial, &loaded.replay, &trace, &loaded.in_flight.commands, |view, events, commands| {
            controller.advance(view, events, commands)
        }, |tick| handle.after_load(tick), keep_going)?;
        handle.after_load(sim.tick);
        Ok((sim, handle))
    }

    pub(crate) fn identity(&self, handle: &MissionHandle) -> sta_sim::save::MissionIdentity {
        let (script_hash, converter_version) = handle.with(MissionRuntime::source_identity);
        sta_sim::save::MissionIdentity {
            campaign_digest: self.book_digest, mission: format!("{}/{}", self.campaign, self.mission),
            script_path: self.script.clone(), script_hash, converter_version,
        }
    }

    pub(crate) fn activate(&self, commands: &mut Commands, browser: Option<&mut crate::map::MapBrowser>) {
        if let Some(browser) = browser
            && !browser.maps.iter().any(|m| m.eq_ignore_ascii_case(&self.map))
        {
            browser.maps.push(self.map.clone());
        }
        commands.insert_resource(MissionRunning);
        commands.insert_resource(MissionRun {
            campaign: self.campaign.clone(), mission: self.mission, began: false, outcome: None,
            close_at: None, leaving: false, errors_seen: 0, blocked: None,
        });
        commands.insert_resource(crate::input::camera_cinematic::ScenePaths(self.paths.points.clone()));
        commands.insert_resource(self.clone());
        commands.insert_resource(crate::sim_link::SimHeld);
    }

    /// The seat's race for the HUD, music and cfg (`None`: the install does not list it).
    pub fn local_race(&self, setup: &GameSetup, races: &Races) -> Option<LocalRace> {
        let race = &setup.players.iter().find(|p| p.id == self.seat.0)?.race;
        let def = races.get_playable(race).or_else(|| races.get(race))?;
        Some(LocalRace {
            name: def.name.clone(),
            interface: def.interface.clone(),
            interface_sprites: def.interface_sprites.clone(),
            music: races.playlist(def, false),
            sprites_override_global: def.interface_sprites_override_global,
            button_sounds: races.button_sounds(&def.name).cloned(),
        })
    }
}

/// The mission's script runtime, shared by the [`SimLink`] (which thinks it after every tick as
/// a controller) and this module (objectives, outcome, answers). Never locked across a frame.
#[derive(Resource, Clone)]
pub struct MissionHandle {
    runtime: Arc<Mutex<MissionRuntime>>,
    seats: Arc<Mutex<Seats>>,
    trace: Arc<Mutex<sta_mission::catch_up::Trace>>,
}

/// The mission's AI seats and the queue of plan loads between the script and them.
struct Seats {
    hub: sta_ai::MissionAiHub,
    ai: Vec<Box<dyn Controller>>,
}

impl MissionHandle {
    /// The controller for [`SimLink::with_controllers`]: the script, then the AI seats.
    pub fn controller(&self) -> Box<dyn Controller> {
        Box::new(self.shared_controller())
    }

    fn shared_controller(&self) -> Shared {
        Shared { rt: self.runtime.clone(), seats: self.seats.clone(), trace: self.trace.clone() }
    }

    /// Run `f` on the runtime.
    pub fn with<R>(&self, f: impl FnOnce(&MissionRuntime) -> R) -> R {
        f(&self.runtime.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The match goes on from a save made after `tick`: the script hears of it and the trace keeps it, so the
    /// next load of this match runs the same way.
    fn after_load(&self, tick: sta_core::Tick) {
        self.with(MissionRuntime::after_load);
        self.trace.lock().unwrap_or_else(PoisonError::into_inner).record_load(tick);
    }

    /// Plan loads that changed nothing: a seat with no AI or a file the install does not have.
    pub fn unresolved_aips(&self) -> Vec<(PlayerId, String)> {
        self.seats.lock().unwrap_or_else(PoisonError::into_inner).hub.unresolved()
    }
}

struct Shared {
    rt: Arc<Mutex<MissionRuntime>>,
    seats: Arc<Mutex<Seats>>,
    trace: Arc<Mutex<sta_mission::catch_up::Trace>>,
}

impl Controller for Shared {
    fn think(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        self.advance(view, events, out);
    }

    fn save_state(&self) -> Option<sta_sim::setup::ControllerState> {
        self.trace.lock().ok()?.save()
    }
}

impl Shared {
    fn advance(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) -> Vec<sta_ai::AiRequest> {
        let first = out.len();
        let mut rt = self.rt.lock().unwrap_or_else(PoisonError::into_inner);
        rt.think(view, events, out);
        // The script ran first, so a plan it loads this tick reaches its seat this tick.
        let loads = rt.take_ai_requests();
        drop(rt);
        let mut seats = self.seats.lock().unwrap_or_else(PoisonError::into_inner);
        seats.hub.submit_requests(loads.iter().cloned());
        for ai in &mut seats.ai {
            ai.think(view, events, out);
        }
        self.trace.lock().unwrap_or_else(PoisonError::into_inner).record(view.tick, &out[first..], &loads);
        loads
    }
}

/// Whether a script error is a fault that ends the script's callback (so a cineractive it would
/// have ended may never end): every error but an edit the sim rejected, which is reported and
/// does not raise.
pub fn is_fault(error: &str) -> bool {
    !error.contains("simulation rejected")
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

/// A campaign screen asked for a mission: check it, tell the loading screen what it is and let
/// the map view build it.
///
/// A mission whose script is made from the install first ([`Campaigns::converts_on_start`]) is left
/// to `convert_frontend`, which sends the start again once the script is there
/// ([`Preparation::Ready`]); the loading screen it put up goes on into this load.
#[allow(clippy::too_many_arguments)]
pub(super) fn on_start_mission(
    mut starts: MessageReader<StartMission>,
    campaigns: Option<Res<Campaigns>>,
    data: Res<ScreenData>,
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    mut notices: MessageWriter<Notice>,
    info: Option<ResMut<LoadInfo>>,
    progress: Option<ResMut<LoadProgress>>,
    browser: Option<ResMut<crate::map::MapBrowser>>,
    settings: Option<Res<crate::shared::settings::Settings>>,
    mut prep: Option<ResMut<Preparation>>,
    look: Option<Res<crate::shared::ui_profile::UiProfile>>,
) {
    let Some(StartMission { campaign, mission }) = starts.read().last().cloned() else { return };
    let Some(campaigns) = campaigns else { return };
    let mut prepared = false;
    if let Some(prep) = prep.as_deref_mut() {
        if matches!(&*prep, Preparation::Ready { campaign: c, mission: m } if *c == campaign && *m == mission) {
            *prep = Preparation::Idle;
            prepared = true;
        } else if prep.is_running() || campaigns.converts_on_start(&campaign, mission) {
            return;
        }
    }
    let launch = match MissionLaunch::new(&campaigns, &campaign, mission) {
        Ok(l) => MissionLaunch { difficulty: settings.as_deref().map(|s| s.campaign_difficulty).unwrap_or_default(), ..l },
        Err(e) => {
            warn!("mission: {e}");
            // The reason of a mission without a script is the log's: it names files and packages.
            let text = match campaigns.mission(&campaign, mission) {
                Some((_, m)) if campaigns.waits_for_conversion(&campaign, mission) => format!("{} cannot be started: it has no script STA64 can run", mission_name(m)),
                _ => format!("Cannot start: {e}"),
            };
            notices.write(Notice::new(Severity::Bad, text));
            if let (true, Some(mut p)) = (prepared, progress) {
                p.dismiss();
            }
            return;
        }
    };
    info!("mission: {} ({}, {}) from {}", launch.title, campaign, launch.map, launch.script);
    if let Some(mut info) = info {
        let m = campaigns.mission(&campaign, mission).map(|(_, m)| m);
        // STA64's own text, for its own look: Armada II's loading screen is a picture and a bar; what Armada I's shows is
        // not established, and its list window shows no briefing either.
        let b = m.and_then(|m| m.briefing.as_ref()).filter(|_| look.is_none_or(|l| !l.is_stock()));
        *info = LoadInfo {
            kicker: format!("{} {}", campaigns.book.campaign(&campaign).map_or_else(String::new, crate::frontend::campaign::campaign_name), mission + 1),
            title: launch.title.clone(),
            briefing: b.map(|b| b.text.trim().split("\n\n").map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()).unwrap_or_default(),
            objectives: b.map(|b| b.goals.clone()).unwrap_or_default(),
            background: String::new(),
        };
    }
    let mut browser = browser;
    launch.activate(&mut commands, browser.as_deref_mut());
    // A load that began with the script's stage goes on from there.
    if let Some(mut p) = progress.filter(|p| !(prepared && p.is_active() && p.has_script_stage())) {
        p.begin();
    }
    commands.insert_resource(MapSeat(Some(launch.player().0)));
    commands.insert_resource(MatchFogLifted::default());
    commands.insert_resource(MatchMap(launch.map.clone()));
    commands.insert_resource(ActiveMatch { setup: launch.placeholder(data.content.clone()), local: Some(launch.player()), speed: crate::clock::MatchSpeed::Normal, fog: Default::default(), mcp_seat: None, requested: false, frames: 0 });
    next.set(AppState::Loading);
}

/// A new or loaded mission's runtime gives the nebulae's spin weights it keeps (map nebulae by region,
/// script-made nebula units by unit): a loaded game's
/// caught-up script set them before the save, and no presentation event carries them again.
pub(crate) fn share_nebula_spins(handle: Option<Res<MissionHandle>>, spins: Option<ResMut<crate::render::stock::nebula_light::ScriptNebulaSpins>>) {
    let (Some(handle), Some(mut spins)) = (handle.filter(|h| h.is_changed()), spins) else { return };
    spins.clear();
    for (id, axes) in handle.with(|rt| rt.nebula_spins()) {
        spins.set(id, Vec3::from(axes.map(|a| a.to_f32())));
    }
}

/// The background and stars a mission's script chose are asked for as the match begins: a load runs the script
/// again before the client listens, and no presentation event carries the choice then.
fn share_starfield(handle: Option<Res<MissionHandle>>, mut messages: MessageWriter<SimMsg>) {
    let Some(handle) = handle else { return };
    for call in handle.with(|rt| rt.starfield()) {
        messages.write(SimMsg(SimEvent::Present(call)));
    }
}

/// The sim of a launched mission starts stepping (or, back at the front end, is not held for ever).
fn release_sim(mut commands: Commands) {
    commands.remove_resource::<crate::sim_link::SimHeld>();
}

/// A mission's first frame shown is its tick 0 after the opening ticks: the load's long frame is not
/// time the sim owes.
fn start_clock(held: Option<Res<crate::sim_link::SimHeld>>, clock: Option<ResMut<crate::clock::AnimClock>>) {
    if let (Some(_), Some(mut clock)) = (held, clock) {
        clock.start_fresh();
    }
}

/// The match is up: the mission begins (its movies are tracked from here, the objectives panel opens).
fn begin_mission(run: Option<ResMut<MissionRun>>, launch: Option<Res<MissionLaunch>>, mut began: MessageWriter<MissionBegan>, view: Option<ResMut<ObjectivesView>>, paths: Option<ResMut<crate::input::camera_cinematic::ScenePaths>>) {
    let (Some(mut run), Some(launch)) = (run, launch) else { return };
    run.began = true;
    // The cineractive camera plays the same map paths the script's shots name (UI-36).
    if let Some(mut p) = paths {
        p.0 = launch.paths.points.clone();
    }
    began.write(MissionBegan { map: launch.bzn.clone() });
    if let Some(mut v) = view {
        // The briefing panel opens when the mission has something to put in it (see
        // `run_mission`), not empty at the start and not over an opening cinematic: in the
        // original the objectives window comes up after the cutscene (Refit notes, static).
        v.visible = false;
    }
}

/// What [`open_objectives_panel`] reads of the script and the campaign.
#[derive(bevy::ecs::system::SystemParam)]
struct ObjectivesCalls<'w> {
    handle: Option<Res<'w, MissionHandle>>,
    campaigns: Option<Res<'w, Campaigns>>,
}

/// When the objectives window opens by itself: with text or objectives to show and no cineractive on. After the
/// presentation consumer, so a cineractive the script's first tick began is seen.
///
/// Armada I: only the script's show call opens it and its hide call closes it; new objectives and loaded text do
/// not (read from the executable, static). A show call made during a cineractive, or before there is anything to show,
/// waits (STA64's own).
/// The Armada II family: once for a mission.
fn open_objectives_panel(
    run: Res<MissionRun>,
    calls: ObjectivesCalls,
    link: Res<SimLink>,
    cine: Res<crate::shared::run::CineractiveState>,
    mut view: ResMut<ObjectivesView>,
    mut opened: Local<(Option<(String, usize)>, u64)>,
    mut seen_calls: Local<u64>,
) {
    let tick = link.curr().tick;
    let key = (run.campaign.clone(), run.mission);
    // The sim's clock running backwards is a restart of the mission: it opens its panel again.
    if tick < opened.1 {
        opened.0 = None;
    }
    opened.1 = tick;
    let has_content = !view.items.is_empty() || !view.briefing.is_empty();
    let armada_i = calls.campaigns.as_ref().is_some_and(|c| c.book.layout == sta_mission::campaign::ShellLayout::Armada1);
    if armada_i {
        // A new run counts its script's calls from the start.
        if opened.0 != Some(key.clone()) {
            opened.0 = Some(key);
            *seen_calls = 0;
        }
        let request = calls.handle.as_ref().map(|h| h.with(MissionRuntime::objectives_request)).unwrap_or_default();
        if request.calls == *seen_calls {
            return;
        }
        if !request.show {
            view.visible = false;
        } else if has_content && !cine.on {
            view.visible = true;
        } else {
            return;
        }
        *seen_calls = request.calls;
    } else if opened.0 != Some(key.clone()) && has_content && !cine.on {
        view.visible = true;
        opened.0 = Some(key);
    }
}

/// Each frame of the mission: the objectives panel, the answers to the script, the script's end.
#[allow(clippy::too_many_arguments)]
fn run_mission(
    handle: Res<MissionHandle>,
    mut link: ResMut<SimLink>,
    mut run: ResMut<MissionRun>,
    mut replies: ParamSet<(MessageReader<ScriptReply>, MessageWriter<ScriptReply>)>,
    mut view: Option<ResMut<ObjectivesView>>,
    log: Option<Res<MissionMovieLog>>,
    mut leave: MessageWriter<LeaveMatch>,
    mut notices: MessageWriter<Notice>,
    mut told_blocked: Local<bool>,
) {
    let tick = link.curr().tick;
    // A new run (its handle was just inserted) tells again.
    if handle.is_added() {
        *told_blocked = false;
    }
    // A loss the script asked for that STA64 holds back (it rests on a gap, `sta_mission::api::taint`) is
    // not taken: the mission goes on. Never silent (#1435): the log has it, the player a notice, once per run.
    // This is the taint-held loss, which never becomes an outcome: it is not the "ended in a loss after
    // unsupported calls" case below, a decided loss, which gets its own notice when the mission is left.
    if run.outcome.is_none()
        && !*told_blocked
        && let sta_mission::runtime::MissionEndState::Blocked(why) = handle.with(|rt| rt.mission_end(tick))
    {
        warn!("mission: {}: the script's loss is held back, the mission goes on ({why})", run.campaign);
        notices.write(Notice::new(Severity::Warn, "The mission's end was held back because it rests on something STA64 does not do yet; the mission goes on. See the log."));
        *told_blocked = true;
    }
    // A script that faults may have lost the callback that ends its cineractive: give the player
    // the camera back (the camera, the presentation state and the script hear the same reply).
    let faults = handle.with(|rt| {
        let e = rt.errors();
        (e.len(), e.iter().skip(run.errors_seen).filter(|x| is_fault(x)).map(|x| x.lines().next().unwrap_or("").to_owned()).collect::<Vec<_>>())
    });
    run.errors_seen = faults.0;
    if !faults.1.is_empty() {
        // Never silent (LUA-42): the player sees a notice, the log has the error.
        for first in &faults.1 {
            warn!("mission: the script raised an error ({first}); any cineractive it holds is released");
        }
        notices.write(Notice::new(Severity::Warn, "The mission script raised an error; the mission may not be able to continue. See the log."));
        replies.p1().write(ScriptReply::CineractiveReleased);
    }
    for r in replies.p0().read() {
        link.submit_mission_reply(r.mission_reply());
    }
    if let Some(v) = view.as_mut() {
        let mut want = (**v).clone();
        handle.with(|rt| want.fill(&rt.objectives(), rt.objective_briefing().as_ref()));
        if want != **v {
            **v = want;
        }
    }
    if run.outcome.is_none()
        && let Some(o) = handle.with(|rt| scan_outcome(rt, tick))
    {
        let gaps = handle.with(sta_mission::blocked::gaps);
        let forced = handle.with(MissionRuntime::mission_end_forced);
        if !forced && sta_mission::blocked::is_blocked(o.won, &gaps) {
            let why = sta_mission::blocked::summary(&gaps);
            warn!("mission: {} ended in a loss after unsupported calls ({why}): blocked, not counted", run.campaign);
            run.blocked = Some(why);
        }
        // A held-back win counts as a win (the player's progress advances); the log keeps why.
        if let sta_mission::runtime::MissionEndState::HeldWin(why) = handle.with(|rt| rt.mission_end(tick)) {
            warn!("mission: {}: won on an end that rests on a gap, counted as a win ({why})", run.campaign);
        }
        // The mission is over: nothing it holds outlives it.
        replies.p1().write(ScriptReply::CineractiveReleased);
        info!("mission: {} {} at tick {tick} (closes after {}s)", run.campaign, if o.won { "won" } else { "lost" }, o.delay);
        run.close_at = Some(tick.saturating_add((o.delay.clamp(0.0, 600.0) * f64::from(TICK_HZ)).ceil() as u64));
        run.outcome = Some(o);
    }
    if let (Some(close), false) = (run.close_at, run.leaving) {
        let waited_long = tick >= close.saturating_add(MOVIE_WAIT_SECS * u64::from(TICK_HZ));
        if tick >= close && (waited_long || !log.is_some_and(|l| l.busy())) {
            run.leaving = true;
            leave.write(LeaveMatch);
        }
    }
}

/// Back at the front end: record what happened and open the debrief (or the list, when the
/// mission never started). Under a stock look there is no debrief: Armada II shows the Admiral's Log
/// (it opens itself over the screen chosen here) and its Done leads back to Single Player (measured after
/// a win; INTERIM after a loss), where the campaign's card picks the mission that follows. INTERIM for
/// Armada I, whose screens after a mission were not measured: the mission list with that mission picked,
/// Single Player after a campaign's last. Takes the mission's resources and what it left on the screen down.
#[allow(clippy::too_many_arguments)]
fn finish_mission(
    run: Option<Res<MissionRun>>,
    mut commands: Commands,
    campaigns: Option<ResMut<Campaigns>>,
    mut next: ResMut<NextState<Screen>>,
    mut ended: MessageWriter<MissionEnded>,
    view: Option<ResMut<ObjectivesView>>,
    titles: Option<ResMut<crate::ui::presentation::Titles>>,
    fade: Option<ResMut<crate::ui::presentation::FadeState>>,
    cineractive: Option<ResMut<crate::shared::run::CineractiveState>>,
    camera: Option<ResMut<crate::shared::camera::CinematicCamera>>,
    (profile, config): (Option<Res<crate::shared::ui_profile::UiProfile>>, Option<Res<crate::frontend::screens::ScreensConfig>>),
    mut notices: MessageWriter<Notice>,
) {
    let Some(run) = run else { return };
    commands.remove_resource::<MissionRun>();
    commands.remove_resource::<MissionRunning>();
    commands.remove_resource::<MissionLaunch>();
    commands.remove_resource::<MissionHandle>();
    ended.write(MissionEnded);
    if let Some(mut v) = view {
        *v = ObjectivesView::default();
    }
    if let Some(mut t) = titles {
        t.clear();
    }
    if let Some(mut f) = fade {
        *f = default();
    }
    if let Some(mut c) = cineractive {
        *c = default();
    }
    if let Some(mut c) = camera {
        *c = default();
    }
    let Some(mut campaigns) = campaigns else { return };
    if !run.began {
        // The load failed (the notice is up): back to the list.
        campaigns.campaign = Some(run.campaign.clone());
        campaigns.mission = run.mission;
        next.set(Screen::Missions);
        return;
    }
    let result = match run.outcome {
        Some(o) if o.won => RunResult::Won,
        // Blocked: STA64 could not do what the script needed, so the player did not lose.
        Some(_) if run.blocked.is_some() => {
            RunResult::Abandoned
        }
        Some(_) => RunResult::Lost,
        None => RunResult::Abandoned,
    };
    let armada_ii = campaigns.book.layout == sta_mission::campaign::ShellLayout::Armada2;
    let stock = config.is_some_and(|c| crate::frontend::campaign::stock_modal(profile.as_deref(), c.layout));
    let Some(debrief) = campaigns.finish_blocked(&run.campaign, run.mission, result, run.blocked.clone()) else {
        next.set(Screen::Missions);
        return;
    };
    if !stock {
        next.set(Screen::Debrief);
        return;
    }
    // What the debrief screen would have said and the player has to know.
    if debrief.blocked.is_some() {
        notices.write(Notice::new(Severity::Warn, "The mission ended on something STA64 cannot do yet; it was not counted as a loss. See the log."));
    }
    if let Some(why) = &debrief.save_error {
        notices.write(Notice::new(Severity::Bad, format!("Progress could not be saved: {why}")));
    }
    next.set(match debrief.transition {
        _ if armada_ii => Screen::SinglePlayer,
        sta_mission::campaign::Transition::CampaignComplete { .. } => Screen::SinglePlayer,
        _ => Screen::Missions,
    });
}

/// The install's side of [`MissionHost`] for the client: scripts are read through a mount of
/// their own (the runtime reads `include()`s while it runs, long after the front end's mount is
/// borrowed by anything else), and the game itself is built by the map view, not here.
pub struct ClientHost {
    vfs: Arc<sta_vfs::Vfs>,
}

impl ClientHost {
    pub fn new(vfs: Arc<sta_vfs::Vfs>) -> ClientHost {
        ClientHost { vfs }
    }
}

impl MissionHost for ClientHost {
    fn game_setup(&self, _: &Campaign, mission: &CampaignMission, _: u64) -> Result<GameSetup, String> {
        Err(format!("{} is built by the map view (game::mission_host), not by the host", mission.bzn))
    }

    fn script(&self, _: &Campaign, mission: &CampaignMission) -> Result<(String, ScriptReader), String> {
        let vfs = self.vfs.clone();
        resolved_script(mission, Arc::new(move |p| vfs.read(p).and_then(Result::ok)))
    }

    fn map_paths(&self, _: &Campaign, mission: &CampaignMission) -> MapPaths {
        read_map_paths(&self.vfs, &mission.bzn)
    }

    /// The scenery handles Armada I scripts use for camera shots and lighting.
    fn map_label_gaps(&self, _: &Campaign, mission: &CampaignMission, carried: &std::collections::BTreeSet<String>) -> Vec<LabelGap> {
        if sta_content::Profile::detect(&self.vfs) != sta_content::Profile::Sta1Classic {
            return Vec::new();
        }
        let (index, _) = sta_content::OdfIndex::build(&self.vfs);
        let mut gaps = read_map_label_gaps(&self.vfs, &index, &mission.bzn, carried);
        gaps.retain(|g| matches!(g.kind, LabelKind::Prop | LabelKind::Light));
        gaps
    }

    fn start_stock(&self, _: &Campaign, mission: &CampaignMission) -> sta_mission::start_stock::StartStock {
        sta_mission::start_stock::read_start_stock(&self.vfs, &mission.bzn)
    }

    fn seat(&self) -> (PlayerId, PlayerNumbering) {
        (PlayerId(0), PlayerNumbering::ArmadaTeams)
    }

    fn aip_library(&self) -> sta_ai::AipLibrary {
        let names = self.vfs.list("AI/AIPs");
        sta_ai::AipLibrary::load(&names, &mut |n| {
            let bytes = self.vfs.read(n)?.ok()?;
            Some(String::from_utf8_lossy(&bytes).into_owned())
        })
    }
}

/// The installed campaigns for the front end, and the movies their scripts name: `None` when the
/// install has no campaign mission (Fleet Ops 4.0 and Dominion War list none) or cannot be mounted
/// again for the scripts. Progress is read from the platform config directory.
pub fn load_campaigns(vfs: &sta_vfs::Vfs, install_root: Option<&std::path::Path>, active_mod: Option<&str>) -> Option<(Campaigns, MissionMovies)> {
    // The converted missions follow the install and the mod they were made for (D6): the base game's folder,
    // or, with a mod active, that mod's own.
    let converted = install_root.and_then(|r| crate::platform::converted_missions_dir(r, active_mod.filter(|m| !m.is_empty())));
    load_campaigns_with(vfs, install_root, active_mod, converted.as_deref(), ProgressStore::platform)
}

/// [`load_campaigns`] without the user's converted missions, and with the progress store
/// given (tests keep the player's files out of it).
pub fn load_campaigns_in(vfs: &sta_vfs::Vfs, install_root: Option<&std::path::Path>, active_mod: Option<&str>, store: impl FnOnce(&CampaignBook) -> ProgressStore) -> Option<(Campaigns, MissionMovies)> {
    load_campaigns_with(vfs, install_root, active_mod, None, store)
}

/// [`load_campaigns_in`] with the converted-missions folder `converted` (when it holds
/// scripts) mounted below the install: maps with no Lua of their own run the converted one
/// (D6: the layer follows the install and mod it was made for; the install's own scripts win).
/// A mission that waits for its conversion is converted when the player starts it
/// (`convert_frontend`).
pub fn load_campaigns_with(
    vfs: &sta_vfs::Vfs,
    install_root: Option<&std::path::Path>,
    active_mod: Option<&str>,
    converted: Option<&std::path::Path>,
    store: impl FnOnce(&CampaignBook) -> ProgressStore,
) -> Option<(Campaigns, MissionMovies)> {
    let t0 = std::time::Instant::now();
    // The profile's own layers too (a Roots mod's settings-folder copy), so the scripts and the
    // book read what the sim content reads; the profile is the one detected before they join.
    let (mut host_vfs, profile) = match sta_content::profile::mount_install(install_root?, active_mod) {
        Ok(v) => v,
        Err(e) => {
            warn!("campaigns: cannot mount the install for the mission scripts: {e}");
            return None;
        }
    };
    let own: std::collections::BTreeSet<String> = host_vfs.list("missions").into_iter().map(|p| p.to_ascii_lowercase()).collect();
    // The mod family's own base game runs the scripts it ships: the stock campaign found at the root of a
    // hand-made install is not converted under it, so nothing converted is mounted there (#1407, D6).
    let family_base = active_mod.is_none_or(str::is_empty) && super::mission_convert::is_family_base(profile);
    let mounted = converted.filter(|_| !family_base).filter(|d| sta_mission::converted::mount(&mut host_vfs, d));
    // The book reads the same layers the scripts will be read from.
    let book = CampaignBook::load_vfs(&host_vfs);
    for w in &book.warnings {
        warn!("campaigns: {w}");
    }
    let missions: usize = book.campaigns.iter().map(|c| c.missions.len()).sum();
    if missions == 0 {
        info!("campaigns: none in this install");
        return None;
    }
    let movies = MissionMovies::from_book(&book, vfs);
    let store = store(&book);
    let mut campaigns = Campaigns::new(book, Arc::new(ClientHost::new(Arc::new(host_vfs))), store);
    if let Some(dir) = mounted {
        campaigns.mark_converted(dir, &own);
        info!("campaigns: {} missions run converted scripts from {}", campaigns.converted.len(), dir.display());
    }
    // The game converts where missions wait for it or a conversion is already mounted
    // (`game::mission_convert`): for a plain stock install its own missions, with a mod active that mod's, and
    // not for the mod family's own base game (#1407: the engine pair at the root does not make an offer).
    campaigns.convertible = install_root.is_some() && !family_base && (campaigns.awaits_conversion() || mounted.is_some());
    if campaigns.convertible && mounted.is_none() {
        info!("campaigns: missions wait for a Lua conversion (each is converted when it is started)");
    }
    if let Some(w) = &campaigns.load_warning {
        warn!("campaigns: saved progress not used: {w}");
    }
    info!("campaigns: {} campaigns, {missions} missions, {} cannot run yet, in {:.1?}", campaigns.book.campaigns.len(), campaigns.book.blocked().len(), t0.elapsed());
    Some((campaigns, movies))
}

pub struct MissionHostPlugin;

impl Plugin for MissionHostPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<StartMission>()
            .add_message::<MissionBegan>()
            .add_message::<MissionEnded>()
            .add_message::<ScriptReply>()
            .add_message::<SimMsg>()
            .add_message::<Notice>()
            .add_systems(OnEnter(AppState::InGame), (start_clock, begin_mission, share_starfield, release_sim).chain())
            .add_systems(OnEnter(AppState::FrontEnd), release_sim)
            // A new script's weights are shared before the presentation takes a restart's or this frame's changes.
            .add_systems(Update, share_nebula_spins.before_weak(GameSet::Ui))
            .add_systems(OnEnter(AppState::FrontEnd), finish_mission.after(crate::frontend::screens::enter_front_end))
            .add_systems(
                Update,
                (
                    // As `flow::on_start`: a click starts the mission in the next frame.
                    on_start_mission.before_weak(crate::frontend::screens::on_buttons).run_if(in_state(AppState::FrontEnd)).run_if(resource_exists::<ScreenData>),
                    // Before the presentation systems, so a release it writes is applied in the same
                    // frame, ahead of anything the sim raises in the next.
                    run_mission
                        .in_set(crate::app::UiStep::Mission)
                        .run_if(in_state(AppState::InGame))
                        .run_if(resource_exists::<MissionHandle>)
                        .run_if(resource_exists::<MissionRun>)
                        .run_if(resource_exists::<SimLink>)
                        .before(crate::ui::presentation::consume),
                    open_objectives_panel
                        // Opened by itself first, so a click or key of the same frame closes it.
                        .before_weak(crate::ui::presentation::ObjectivesInput)
                        .run_if(in_state(AppState::InGame))
                        .run_if(resource_exists::<MissionRun>)
                        .run_if(resource_exists::<SimLink>)
                        .run_if(resource_exists::<ObjectivesView>)
                        .run_if(resource_exists::<crate::shared::run::CineractiveState>)
                        .after(crate::ui::presentation::consume),
                )
                    .in_set(GameSet::Ui),
            );
    }
}

#[cfg(test)]
mod spin_tests {
    use super::*;
    use crate::render::stock::nebula_light::ScriptNebulaSpins;

    /// The last choice of stars and a later background of its own are asked for again, in order.
    #[test]
    fn a_beginning_match_asks_for_the_background_its_script_chose() {
        let source = "A2.Starfield_Load_New_Background_Geometry('one', 'stars_one'); \
                      A2.Starfield_Load_Background_Geometry('two'); \
                      A2.Starfield_Load_New_Background_Geometry('three', 'stars_three'); \
                      A2.Starfield_Load_Background_Geometry('four'); \
                      A2.Starfield_Load_Background_Geometry('five')";
        let rt = MissionRuntime::from_source_with("invented.lua", "", 1, sta_mission::api::MissionConfig::default());
        rt.eval::<()>(source).unwrap();
        let mut app = App::new();
        app.add_message::<SimMsg>().insert_resource(handle(rt)).add_systems(Update, share_starfield);
        app.update();
        let sent: Vec<Vec<sta_sim::present::Arg>> = app
            .world_mut()
            .resource_mut::<Messages<SimMsg>>()
            .drain()
            .filter_map(|SimMsg(event)| match event {
                SimEvent::Present(sta_sim::present::Presentation::Call { args, .. }) => Some(args),
                _ => None,
            })
            .collect();
        let text = |s: &str| sta_sim::present::Arg::Text(s.into());
        assert_eq!(sent, [vec![text("three"), text("stars_three")], vec![text("five")]]);
    }

    fn handle(rt: MissionRuntime) -> MissionHandle {
        MissionHandle {
            runtime: Arc::new(Mutex::new(rt)),
            seats: Arc::new(Mutex::new(Seats { hub: sta_ai::MissionAiHub::new(sta_ai::AipLibrary::default()), ai: Vec::new() })),
            trace: Arc::new(Mutex::new(Trace::default())),
        }
    }

    /// A new or loaded mission replaces the client's spins with the ones its runtime keeps: a map
    /// nebula's (by region) and nothing stale from before.
    #[test]
    fn a_loaded_missions_runtime_gives_the_map_nebulae_their_spins_again() {
        let mut app = App::new();
        app.insert_resource(ScriptNebulaSpins([(9, Vec3::ONE)].into_iter().collect(), [(sta_sim::EntityId(3), Vec3::ONE)].into_iter().collect(), Default::default())).add_systems(Update, share_nebula_spins);
        let region = sta_sim::present::map_region_handle(2).unwrap();
        let cfg = sta_mission::api::MissionConfig {
            regions: vec![sta_content::Region {
                kind: sta_content::RegionKind::Nebula,
                odf: "m_haze".into(),
                shape: sta_content::RegionShape::Sphere { centre: sta_core::Vec3::ZERO, radius: sta_core::Fixed::from_int(100) },
            }; 3],
            ..Default::default()
        };
        let rt = MissionRuntime::from_source_with("missions/T.lua", "", 1, cfg);
        rt.eval::<()>("local n = EntityFinder():find()[3]; n.deltaYaw = 2; n.deltaRoll = 0.5").unwrap();
        assert_eq!(rt.nebula_spins(), [(region, [sta_core::Fixed::from_f64(0.5), sta_core::Fixed::ZERO, sta_core::Fixed::from_int(2)])]);
        app.insert_resource(handle(rt));
        app.update();
        assert_eq!(app.world().resource::<ScriptNebulaSpins>().0.iter().map(|(&r, &a)| (r, a)).collect::<Vec<_>>(), [(2, Vec3::new(0.5, 0.0, 2.0))]);
        assert!(app.world().resource::<ScriptNebulaSpins>().1.is_empty(), "nothing stale");
    }

    /// A spun map nebula through a whole save file: the script turns it during play, the match is saved, loaded and
    /// caught up, and the client has the spin again. The team text is empty from the load on, and a save of the
    /// loaded match loads too.
    #[test]
    fn a_saved_and_loaded_mission_spins_its_map_nebula_again() {
        use sta_sim::WorldSource;
        use sta_sim::replay::Replay;
        use sta_sim::save::{ClientState, GameKind, InFlight, MapId, MapSource, SaveInfo};

        const SCRIPT: &str = "local n = 0
            UI.teamText = 'Alpha'
            MMM.register(function()
                n = n + 1
                if n == 3 then EntityFinder():find({ odf = 'm_haze' })[1].deltaYaw = 2 end
            end)";
        let content = Arc::new(ContentDb::builder().profile(sta_content::Profile::Fo4)
            .unit(sta_content::UnitDef::new("m_haze", "nebula_obj")).build().unwrap());
        let mut map = MapDef::empty();
        map.regions = vec![sta_content::Region {
            kind: sta_content::RegionKind::Nebula,
            odf: "m_haze".into(),
            shape: sta_content::RegionShape::Sphere { centre: sta_core::Vec3::ZERO, radius: sta_core::Fixed::from_int(100) },
        }];
        let launch = MissionLaunch {
            campaign: "test".into(),
            mission: 0,
            seed: 5,
            bzn: "m.bzn".into(),
            map: "m".into(),
            title: String::new(),
            script: "missions/m.lua".into(),
            book_digest: 1,
            reader: Arc::new(|path: &str| (path == "missions/m.lua").then(|| SCRIPT.as_bytes().to_vec())),
            seat: (PlayerId(0), PlayerNumbering::ArmadaTeams),
            paths: Default::default(),
            scenery: Vec::new(),
            aips: sta_ai::AipLibrary::default(),
            start_stock: Default::default(),
            difficulty: Default::default(),
        };
        let setup = launch.setup(map, content.clone());
        // Play `ticks` more ticks as the link does: the script's commands of one tick are stepped in the next.
        let play = |sim: &mut Sim, handle: &MissionHandle, journal: &mut Replay, pending: &mut Vec<Command>, ticks: u64| {
            let mut controller = handle.controller();
            for _ in 0..ticks {
                let before = sim.tick;
                let result = sim.step(pending);
                journal.log_step(before, pending, sim.tick, result.view.digest, 1);
                pending.clear();
                controller.think(&result.view, &result.events, pending);
            }
        };
        let save = |sim: &Sim, handle: &MissionHandle, journal: &Replay, pending: &[Command]| {
            let info = SaveInfo {
                map: Some(MapId { path: "m".into(), hash: 9 }),
                kind: GameKind::Mission,
                mission: launch.identity(handle),
                local_seat: Some(PlayerId(0)),
                ..SaveInfo::default()
            };
            let in_flight = InFlight { next_seq: 0, commands: pending.to_vec() };
            let controller = handle.controller();
            sta_sim::save::save(sim, journal, &info, &[(PlayerId::SCRIPT, controller.as_ref())], &in_flight, &ClientState::default()).unwrap()
        };
        let load = |bytes: &[u8]| {
            let loaded = sta_sim::save::load(bytes, content.clone(), Some(MapSource { hash: 9, map: setup.map.clone() })).unwrap();
            let (sim, handle) = launch.restore(&setup, Sim::from_setup(&setup), &loaded, || true).unwrap();
            assert_eq!(sim.snapshot(), loaded.sim.snapshot());
            (sim, handle, loaded)
        };
        let text = |handle: &MissionHandle| handle.with(|rt| rt.eval::<String>("return UI.teamText").unwrap());

        let mut sim = Sim::from_setup(&setup);
        let handle = launch.attach(&setup, &sim).unwrap();
        let mut journal = Replay::new(&setup);
        journal.digests.push((0, sim.digest()));
        let mut pending = Vec::new();
        play(&mut sim, &handle, &mut journal, &mut pending, 6);
        let spins = handle.with(|rt| rt.nebula_spins());
        assert_eq!(spins.len(), 1, "the script turned the nebula");
        assert_eq!(text(&handle), "Alpha");

        let (mut sim, handle, loaded) = load(&save(&sim, &handle, &journal, &pending));
        assert_eq!(handle.with(|rt| rt.nebula_spins()), spins);
        assert_eq!(text(&handle), "", "the load clears the team text");
        let mut app = App::new();
        app.insert_resource(ScriptNebulaSpins::default()).add_systems(Update, share_nebula_spins).insert_resource(handle.clone());
        app.update();
        assert_eq!(app.world().resource::<ScriptNebulaSpins>().0.get(&0), Some(&Vec3::new(0.0, 0.0, 2.0)));

        let (mut journal, mut pending) = (loaded.replay, loaded.in_flight.commands);
        play(&mut sim, &handle, &mut journal, &mut pending, 4);
        let (_, handle, _) = load(&save(&sim, &handle, &journal, &pending));
        assert_eq!(handle.with(|rt| rt.nebula_spins()), spins, "and again from a save of the loaded match");
    }
}
