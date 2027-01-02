//! The front end around the match (INT-M4): launch with no mode flag, set up a
//! game, load, play, and come back.
//!
//! ```text
//!   Boot --(startup)--> FrontEnd --(StartGame)--> Loading --(match built)--> InGame
//!                          ^                         |                         |
//!                          +---(failed build)--------+-----(LeaveMatch)---------+
//! ```
//!
//! - **FrontEnd.** The screens ([`crate::frontend::screens`]) show over the menu
//!   scene; menu music plays (`audio::music` follows [`AppState`]).
//! - **StartGame.** The whole Instant Action setup is retained while the
//!   loading screen comes up. The map view builds its sim from those players
//!   and options a few frames later.
//! - **Loading.** Waits for the build to put a [`SimLink`] up and for the loading
//!   screen to finish, then `InGame`. A build that fails returns to the front end
//!   with a notice.
//! - **InGame.** F10 (or Enter or the game menu's key, Esc unless rebound, once the match is decided) writes
//!   [`LeaveMatch`]; the state returns to `FrontEnd`, [`clear_match`] takes the
//!   match's resources down (the map's own entities go in `map::clear_match`)
//!   and the scene and the menu music come back with the state.
//!
//! This module holds the flow; the screens, the scene, the loading screen and the
//! map view are plugins it talks to through resources and messages, so the flow
//! runs in a bare `App` (`flow_tests`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use bevy::prelude::*;
use sta_content::MapDef;
use sta_sim::PlayerId;
use sta_sim::setup::{Control, GameSetup};

use super::SkirmishCfg;
use crate::shared::{local_player::LocalRace, outcome::MatchOutcome};
use crate::app::{AppState, GameSet, UiStep};
use crate::shared::run::{MatchFogLifted, MatchMap};
use crate::frontend::loading::{LoadInfo, LoadProgress, LoadReport, LoadStage};
use crate::frontend::loading_stock::StockLoadScreen;
use crate::frontend::scene::{MenuMap, MenuSceneConfig};
use crate::frontend::screens::{ActiveMod, Browse, MapEntry, ModChosen, ModLaunchOptions, Screen, ScreenData, SelectedMod, SetupDraft, StartGame};
use crate::map::{Catalogue, MapBrowser, MapSeat};
use crate::sim_link::{CommandQueue, Selection, SimLink};
use crate::shared::notices::{Notice, Severity};
use crate::shared::{mounted::Mounted, team_colours::TeamColours};

use crate::shared::run::{Flow, LeaveMatch};

/// The match being started or played, from the setup screen.
#[derive(Resource, Debug, Clone)]
pub struct ActiveMatch {
    pub setup: GameSetup,
    /// No local seat in an Observer match.
    pub local: Option<PlayerId>,
    pub speed: crate::clock::MatchSpeed,
    pub fog: crate::frontend::screens::SetupFog,
    /// The Instant Action row designated for MCP, resolved to its assigned start.
    pub mcp_seat: Option<PlayerId>,
    /// The build was asked for (the builder's cue); false while the loading screen comes up.
    pub requested: bool,
    /// Frames in the current phase.
    pub frames: u32,
}

/// The team colours chosen for the match, which a save keeps, and the mount's to go back to after it.
#[derive(Resource)]
pub(crate) struct MatchPalette {
    pub(crate) chosen: TeamColours,
    mounted: Option<TeamColours>,
}

/// The scene the front end opens each time it is entered.
#[derive(Resource, Clone)]
pub struct MenuSceneSource(pub MenuSceneConfig);

/// The mount's front-end music. Loading can temporarily replace the shell playlist.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuMusic {
    /// Always first.
    pub shell: Option<String>,
    /// Follows the shell track in a random order, drawn each time the menus open.
    pub pool: Vec<String>,
    pub loading: Option<String>,
}

impl MenuMusic {
    /// The menu playlist for one visit to the menus: the shell track, then the pool shuffled by `seed`.
    pub(crate) fn playlist(&self, mut seed: u64) -> Vec<String> {
        let mut pool = self.pool.clone();
        for last in (1..pool.len()).rev() {
            seed = crate::clock::splitmix64(seed);
            pool.swap(last, (seed % (last as u64 + 1)) as usize);
        }
        self.shell.iter().cloned().chain(pool).collect()
    }
}

/// The menu sound the Armada I and II executables name themselves, and the Fleet Operations hooks'
/// default for an absent `cfgSOUND_SHELL_MUSIC` (read from the executable, static).
const DEFAULT_SHELL_MUSIC: &str = "shellsd0.wav";
/// The Fleet Operations hooks' default for an absent `cfgSOUND_LOADING_MUSIC` (read from the executable, static).
const DEFAULT_LOADING_MUSIC: &str = "loading.wav";

/// Where the mount came from, for remounting with another mod.
#[derive(Resource, Debug, Clone)]
pub struct FlowConfig {
    pub install_root: Option<PathBuf>,
}

/// Frames the loading screen is up before the build starts. The build blocks a
/// frame, and the menu scene (closed by the second) must be gone from the link.
pub const LEAD_FRAMES: u32 = 3;
/// Frames a build may take with no builder to answer before it is given up.
const GIVE_UP_FRAMES: u32 = 3600;

/// Validate the offline roster and return the local participant, if playing.
fn local_seat(setup: &GameSetup) -> Result<Option<PlayerId>, &'static str> {
    if setup.players.len() < 2 {
        return Err("Instant Action needs at least two map seats");
    }
    let mut ids = std::collections::BTreeSet::new();
    if setup.players.iter().any(|p| !p.id.is_player() || !ids.insert(p.id) || setup.map.start_for(p.id.0).is_none()) {
        return Err("each participant needs a different playable map start");
    }
    if setup.players.iter().any(|p| !matches!(p.control, Control::Human | Control::Ai(_) | Control::Idle)) {
        return Err("Instant Action only supports local participants");
    }
    let mut humans = setup.players.iter().filter(|p| p.control == Control::Human);
    let local = humans.next().map(|p| p.id);
    if humans.next().is_some() {
        return Err("Instant Action only supports one local player");
    }
    Ok(local)
}

/// Whether the match is on a map made from a seed, which no mount lists.
fn is_generated(setup: &GameSetup) -> bool {
    super::random_map::seed(&setup.map.name).is_some() && setup.content.profile() == sta_content::Profile::Sta2Classic
}

/// Why an offline match on `setup` would not start, as [`on_start`] and [`drive_load`] will judge it: for a load, which
/// asks before it leaves the running match.
pub(crate) fn start_refusal(setup: &GameSetup, browser: Option<&MapBrowser>) -> Option<String> {
    if let Err(why) = local_seat(setup) {
        return Some(why.to_owned());
    }
    let listed = browser.is_none_or(|b| b.maps.contains(&setup.map.name)) || is_generated(setup);
    (!listed).then(|| format!("{} is not in the mount", setup.map.name))
}

pub struct FlowPlugin;

impl Plugin for FlowPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<State<AppState>>() {
            app.init_state::<AppState>();
        }
        app.add_plugins((super::mission_host::MissionHostPlugin, super::net_match::NetMatchPlugin, super::net_overlay::NetOverlayPlugin)).insert_resource(Flow)
            .init_resource::<ActiveMod>()
            .add_message::<Notice>()
            .add_message::<StartGame>()
            .add_message::<ModChosen>()
            .add_message::<LeaveMatch>()
            .add_systems(Startup, |mut next: ResMut<NextState<AppState>>| next.set(AppState::FrontEnd))
            .add_systems(OnEnter(AppState::FrontEnd), (clear_match, reset_input, open_scene).chain())
            .add_systems(OnEnter(AppState::Loading), close_scene)
            // A remount keeps no lookup of the previous mount: before anything reads the new one.
            .add_systems(Update, invalidate_mount_caches.in_set(GameSet::Ui).after(remount).run_if(resource_exists_and_changed::<Mounted>).run_if(not(resource_added::<Mounted>)))
            .add_systems(
                Update,
                (
                    on_start
                        // The start asked for by a click is carried out in the next frame.
                        .before_weak(crate::frontend::screens::on_buttons)
                        .before(crate::frontend::loading::LoadingScreen)
                        .run_if(in_state(AppState::FrontEnd)),
                    // A load sees the files that are mounted now, and is refused if they changed while it was checked.
                    remount.after(crate::frontend::screens::on_buttons).before_weak(UiStep::SavePath).run_if(in_state(AppState::FrontEnd)).run_if(resource_exists::<FlowConfig>),
                    // A save or a load sees the match as this frame's step of the load leaves it.
                    drive_load.before_weak(UiStep::SavePath).run_if(in_state(AppState::Loading)),
                    (leave_keys, on_leave).chain().in_set(UiStep::MatchLeave).run_if(in_state(AppState::InGame)),
                    show_match_ui.after(crate::ui::presentation::consume),
                    apply_menu_music.after(remount),
                )
                    .in_set(GameSet::Ui),
            );
    }
}

/// Everything cached by name from the mounted files (decoded textures with their misses, parts,
/// unit models, moon variants, silhouettes, surface recipes) and the sprite tables are rebuilt
/// from the new mount; systems that already follow `Mounted`'s change (fonts, fog art, i18n,
/// HUD sprites, cull and weapon tables, radar colours) need nothing here.
#[allow(clippy::too_many_arguments)]
pub(crate) fn invalidate_mount_caches(
    mut commands: Commands,
    vfs: Res<Mounted>,
    textures: Option<ResMut<crate::render::textures::TextureCache>>,
    parts: Option<ResMut<crate::render::model_scene::PartCache>>,
    models: Option<ResMut<crate::render::units::UnitModels>>,
    moons: Option<ResMut<crate::render::moons::MoonVariants>>,
    silhouettes: Option<ResMut<crate::render::strategic::Silhouettes>>,
    surfaces: Option<ResMut<crate::render::surfaces::Surfaces>>,
    tables: Option<ResMut<crate::render::sprites::SpriteTables>>,
    bridge_art: Option<ResMut<crate::ui::bridge_scene::BridgeArt>>,
    objectives_art: Option<ResMut<crate::ui::objectives_panel::ObjectivesArt>>,
) {
    fn reset<T: Resource<Mutability = bevy::ecs::component::Mutable> + Default>(r: Option<ResMut<T>>) {
        if let Some(mut r) = r {
            *r = T::default();
        }
    }
    // A table from the old mount's map names entries of another palette.
    commands.remove_resource::<crate::shared::team_colours::MapTeamColours>();
    reset(textures);
    reset(parts);
    reset(models);
    reset(moons);
    reset(silhouettes);
    if let Some(mut s) = surfaces {
        s.forget();
    }
    reset(bridge_art);
    reset(objectives_art);
    if let Some(mut t) = tables {
        t.0 = Arc::new(sta_assets::load_sprite_table(&vfs.0));
    }
}

fn open_scene(mut commands: Commands, source: Option<Res<MenuSceneSource>>) {
    if let Some(s) = source {
        commands.insert_resource(s.0.clone());
    }
}

fn close_scene(mut commands: Commands) {
    commands.remove_resource::<MenuSceneConfig>();
}

type StartServices<'w> = (
    Option<ResMut<'w, LoadInfo>>,
    Option<ResMut<'w, LoadProgress>>,
    Option<Res<'w, crate::mcp::Bridge>>,
    Option<Res<'w, crate::mcp::MenuEndpoint>>,
    Option<Res<'w, TeamColours>>,
);

/// StartGame: remember the setup, tell the match what it is, show the loading screen.
fn on_start(
    mut starts: MessageReader<StartGame>,
    mut commands: Commands,
    mut next: ResMut<NextState<AppState>>,
    mut notices: MessageWriter<Notice>,
    net: Option<Res<super::net_match::NetStart>>,
    mission: Option<Res<super::mission_host::MissionLaunch>>,
    (info, progress, bridge, endpoint, mounted_palette): StartServices,
) {
    let Some(StartGame(setup, speed, palette, fog, mcp_seat)) = starts.read().last().cloned() else { return };
    let network = net.as_ref().and_then(|start| start.0.as_ref());
    let local = match network {
        Some(match_) => Ok(Some(match_.me)),
        None if mission.as_deref().is_some_and(|m| m.map == setup.map.name) => {
            Ok(mission.as_deref().map(super::mission_host::MissionLaunch::player))
        }
        None => local_seat(&setup),
    };
    let local = match local {
        Ok(player) => player,
        Err(e) => {
            warn!("start: {e}");
            notices.write(Notice::new(Severity::Bad, format!("Cannot start: {e}")));
            return;
        }
    };
    let mcp_seat = mcp_seat.filter(|_| network.is_none());
    if let Some(seat) = mcp_seat && bridge.is_none() {
        match crate::mcp::open_menu_bridge(endpoint.as_deref(), seat) {
            Ok(bridge) => commands.insert_resource(bridge),
            Err(e) => {
                warn!("start: {e}");
                notices.write(Notice::new(Severity::Bad, format!("Cannot start: {e}")));
                return;
            }
        };
    }
    info!("start: {} map seats on {}, local seat {:?}", setup.players.len(), setup.map.name, local.map(|p| p.0));
    if let Some(mut info) = info {
        *info = LoadInfo::from_map(&setup.map);
    }
    if let Some(mut p) = progress {
        p.begin();
    }
    if let Some(palette) = palette {
        commands.insert_resource(MatchPalette { chosen: palette.clone(), mounted: mounted_palette.as_deref().cloned() });
        commands.insert_resource(palette);
    }
    commands.insert_resource(MapSeat(local.map(|p| p.0)));
    let (fog_lifted, shroud_lifted) = fog.lifted();
    commands.insert_resource(MatchFogLifted { fog: fog_lifted, shroud: shroud_lifted });
    commands.insert_resource(MatchMap(setup.map.name.clone()));
    commands.insert_resource(ActiveMatch { setup, local, speed, fog, mcp_seat, requested: false, frames: 0 });
    next.set(AppState::Loading);
}

/// Loading: the loading screen first, then the build, then in.
#[allow(clippy::too_many_arguments)]
pub(crate) fn drive_load(
    active: Option<ResMut<ActiveMatch>>,
    link: Option<Res<SimLink>>,
    browser: Option<ResMut<MapBrowser>>,
    mut progress: Option<ResMut<LoadProgress>>,
    mut next: ResMut<NextState<AppState>>,
    mut notices: MessageWriter<Notice>,
    editor_load: Option<Res<crate::editor::EditorLoad>>,
    mut deployment: Option<ResMut<crate::frontend::deployment::Deployment>>,
    stock: Option<Res<StockLoadScreen>>,
    time: Option<Res<Time<Real>>>,
) {
    if editor_load.is_some() {
        return;
    }
    let Some(mut m) = active else {
        next.set(AppState::FrontEnd);
        return;
    };
    m.frames = m.frames.saturating_add(1);
    if !m.requested {
        let lead = if let Some(deployment) = &mut deployment {
            m.frames >= 2 && deployment.map_prepared()
        } else {
            m.frames >= LEAD_FRAMES
        };
        if lead {
            m.requested = true;
            m.frames = 0;
            if let (Some(deployment), Some(progress)) = (&deployment, &mut progress)
                && deployment.prepared_in_background()
            {
                progress.report(&LoadReport::finished(LoadStage::MapConvert));
                progress.report(&LoadReport::finished(LoadStage::SimSetup));
                progress.report(&LoadReport::counts(LoadStage::Assets, 0, 1));
            }
            if let Some(mut b) = browser {
                // The map view builds the map `index` names when `dirty`.
                if let Some(i) = b.maps.iter().position(|n| *n == m.setup.map.name) {
                    b.index = i;
                    b.dirty = true;
                } else if is_generated(&m.setup) {
                    b.maps.push(m.setup.map.name.clone());
                    b.index = b.maps.len() - 1;
                    b.dirty = true;
                } else {
                    let name = m.setup.map.name.clone();
                    warn!("start: {name} is not in the mount");
                    notices.write(Notice::new(Severity::Bad, format!("Cannot load {name}: not in the mount")));
                    next.set(AppState::FrontEnd);
                }
            }
        }
        return;
    }
    if let Some(link) = link {
        if let Some(mut p) = progress {
            if !p.is_complete() {
                for stage in LoadStage::ALL {
                    p.report(&LoadReport::finished(stage));
                }
            }
            // The loading screen stays up to the end of its hold where nothing follows it: no
            // deployment, one that enters directly, or the stock screen ahead of the briefing.
            if p.is_active() && (deployment.as_ref().is_none_or(|d| d.enters_directly()) || stock.as_ref().is_some_and(|s| s.plan.is_some())) {
                return;
            }
        }
        if let Some(mut deployment) = deployment
            && !deployment.advance(&link, time.as_deref().map_or(0.0, Time::elapsed_secs_f64))
        {
            return;
        }
        info!("start: {} loaded", m.setup.map.name);
        next.set(AppState::InGame);
        return;
    }
    let failed = match &browser {
        Some(b) => m.frames >= 2 && !b.dirty,
        None => m.frames > GIVE_UP_FRAMES,
    };
    if failed {
        let why = browser.map(|b| b.info.replace('\n', ": ")).unwrap_or_default();
        warn!("start: {} did not load: {why}", m.setup.map.name);
        notices.write(Notice::new(Severity::Bad, format!("Cannot load {}: {why}", m.setup.map.name)));
        next.set(AppState::FrontEnd);
    }
}

/// F10 leaves the match at any time, unless a selected producer builds with that key; Enter or the game menu's key (Esc unless rebound) once it is decided.
pub(crate) fn leave_keys(keys: Option<Res<ButtonInput<KeyCode>>>, function_keys: crate::shared::keys::FunctionKeys, outcome: MatchOutcome,
    mut leave: MessageWriter<LeaveMatch>,
    log: Option<Res<crate::ui::admirals_log::AdmiralsLog>>,
    bindings: Option<Res<crate::shared::keys::KeyBindings>>,
) {
    if log.as_deref().is_some_and(crate::ui::admirals_log::AdmiralsLog::is_open) { return; }
    let Some(keys) = keys.filter(|_| outcome.link.is_some()) else { return };
    let decided = outcome.verdict().is_some();
    if function_keys.just_pressed(KeyCode::F10) || (decided && (keys.just_pressed(KeyCode::Enter) || crate::ui::ingame_menu::menu_key_pressed(&keys, bindings.as_deref()))) {
        leave.write(LeaveMatch);
    }
}

fn on_leave(mut leave: MessageReader<LeaveMatch>, mut next: ResMut<NextState<AppState>>) {
    if leave.read().count() > 0 {
        next.set(AppState::FrontEnd);
    }
}

/// Back at the front end: the match's resources go. (The map's entities go in
/// `map::clear_match`; music, the scene and the screens follow the state.)
fn clear_match(
    mut commands: Commands,
    selection: Option<ResMut<Selection>>,
    queue: Option<ResMut<CommandQueue>>,
    (seat, progress): (Option<ResMut<MapSeat>>, Option<ResMut<LoadProgress>>),
    mut leave: ResMut<Messages<LeaveMatch>>,
    entities: Option<ResMut<crate::sim_link::SimEntities>>,
    palette: Option<Res<MatchPalette>>,
) {
    // The match's ships are the link's: they go with it, so the menu scene (whose sim reuses the
    // ids 1.. ) does not inherit their models, symbols and hidden visibility.
    if let Some(mut e) = entities {
        for (_, ent) in std::mem::take(&mut e.0) {
            commands.entity(ent).try_despawn();
        }
    }
    commands.remove_resource::<ActiveMatch>();
    commands.remove_resource::<MatchFogLifted>();
    commands.remove_resource::<MatchMap>();
    if let Some(palette) = palette {
        if let Some(original) = &palette.mounted {
            commands.insert_resource(original.clone());
        } else {
            commands.remove_resource::<TeamColours>();
        }
        commands.remove_resource::<MatchPalette>();
    }
    // The map's own team colours end with its match: the menu scene's ships take the palette's.
    commands.remove_resource::<crate::shared::team_colours::MapTeamColours>();
    commands.remove_resource::<SimLink>();
    commands.remove_resource::<SkirmishCfg>();
    commands.remove_resource::<LocalRace>();
    if let Some(mut s) = selection {
        s.0.clear();
    }
    if let Some(mut q) = queue {
        q.0.clear();
    }
    if let Some(mut s) = seat {
        s.0 = None;
    }
    if let Some(mut p) = progress {
        p.dismiss();
    }
    leave.clear();
}

/// Back at the front end (UI-34): what the player's input and the HUD held for the match goes:
/// control groups, move targets, the drag, the cursor aim, a placement or target waiting for a
/// click, and the animation clock's pause.
fn reset_input(
    groups: Option<ResMut<crate::shared::selection::ControlGroups>>,
    targets: Option<ResMut<crate::shared::selection::OrderTargets>>,
    drag: Option<ResMut<crate::input::select::Drag>>,
    aim: Option<ResMut<crate::input::orders::Aim>>,
    hud: Option<ResMut<crate::ui::hud::HudState>>,
    clock: Option<ResMut<crate::clock::AnimClock>>,
    hidden: Option<ResMut<crate::input::view_keys::HudHidden>>,
) {
    if let Some(mut hidden) = hidden {
        *hidden = default();
    }
    if let Some(mut g) = groups {
        *g = default();
    }
    if let Some(mut t) = targets {
        t.0.clear();
    }
    if let Some(mut d) = drag {
        *d = default();
    }
    if let Some(mut a) = aim {
        *a = default();
    }
    if let Some(mut h) = hud {
        h.placing = None;
        h.targeting = None;
    }
    if let Some(mut c) = clock {
        c.set_paused(false);
    }
}

type MatchUi = Or<(With<crate::ui::hud::HudRoot>, With<crate::ui::radar::RadarRoot>)>;

/// The HUD and the radar belong to the match: hidden in the front end and the load.
fn show_match_ui(
    state: Option<Res<State<AppState>>>,
    cine: Option<Res<crate::shared::run::CineractiveState>>,
    editor: Option<Res<crate::shared::run::EditorOpen>>,
    mut ui: Query<(&mut Visibility, Has<crate::ui::radar::RadarRoot>), MatchUi>,
) {
    // Not over a script's cineractive either: the cinematic view has no HUD panel (Refit, static).
    let in_match = state.is_some_and(|s| *s.get() == AppState::InGame) && !cine.is_some_and(|c| c.on);
    for (mut v, radar) in &mut ui {
        let want = if in_match && (radar || editor.is_none()) { Visibility::Inherited } else { Visibility::Hidden };
        v.set_if_neq(want);
    }
}

fn apply_menu_music(
    state: Res<State<AppState>>,
    menu: Option<Res<MenuMusic>>,
    music: Option<ResMut<crate::audio::MusicConfig>>,
) {
    let (Some(menu), Some(mut music)) = (menu, music) else { return };
    if !(menu.is_changed() || music.is_added() || state.is_changed()) { return; }
    match (state.get(), &menu.loading) {
        // A new order for each visit; client-side only, the sim's random numbers are not touched.
        (AppState::FrontEnd, _) => music.menu = menu.playlist(crate::frontend::screens::menu_random()),
        // Loading shares the menu bus. Without a cue of its own the shell list plays on.
        (AppState::Loading, Some(track)) => music.menu = vec![track.clone()],
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// The install's lists, for the screens and the scene
// ---------------------------------------------------------------------------

/// What the front end shows from a mount.
pub(crate) struct FrontEndData {
    pub screens: ScreenData,
    pub scene: MenuSceneConfig,
    pub menu_music: MenuMusic,
}

/// The front end's music, per game (FO 4 and Roots measured, the others read from the executables,
/// static). Armada I and II loop one file they name themselves. The Fleet Operations hooks read `RTS_CFG.h`'s `cfgSOUND_SHELL_MUSIC`:
/// FO 3.x loops that file, FO 4 and Roots play it first and then the music of every race
/// ([`sta_content::Races::menu_pool`]) in a random order. Native keeps STA64's own rule, the first
/// playable race's single-player track. A file `exists` does not find is left out with a warning, and
/// so is a race track that `named` does not find: a race that names a `.wav` where the mount has only
/// an `.ogg` of that name adds nothing (measured).
pub(crate) fn menu_music(
    profile: sta_content::Profile, cfg: Option<&sta_assets::cfg_h::CfgH>, races: &sta_content::Races,
    exists: &dyn Fn(&str) -> bool, named: &dyn Fn(&str) -> bool,
) -> MenuMusic {
    use sta_content::Profile;
    let mut missing = std::collections::BTreeSet::new();
    let mut found = |name: &str, has: &dyn Fn(&str) -> bool| {
        let ok = has(name);
        if !ok && missing.insert(name.to_owned()) {
            warn!("menu music: no sound file {name:?} in this mount, skipped");
        }
        ok
    };
    // An empty value names no file. A silent clip is a valid one.
    let configured = |key, default: &str| {
        Some(cfg.and_then(|c| c.raw(key)).map_or(default, str::trim).to_owned()).filter(|s| !s.is_empty())
    };
    let shell = match profile {
        Profile::Sta1Classic | Profile::Sta2Classic => Some(DEFAULT_SHELL_MUSIC.to_owned()),
        Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => configured("cfgSOUND_SHELL_MUSIC", DEFAULT_SHELL_MUSIC),
        Profile::Native => races.playable().into_iter().find_map(|r| r.single_player_music.clone()),
    };
    let pool = if profile.is_fleet_ops4_family() { races.menu_pool() } else { Vec::new() };
    // Guide p. 113 distinguishes pre-launch music from the loading screen.
    let loading = if profile.has_fo_hook() { configured("cfgSOUND_LOADING_MUSIC", DEFAULT_LOADING_MUSIC) } else { None };
    MenuMusic {
        shell: shell.filter(|name| found(name, exists)),
        pool: pool.into_iter().filter(|name| found(name, named)).collect(),
        loading: loading.filter(|name| found(name, exists)),
    }
}

/// Whether a BZN belongs in the Instant Action map catalogue.
fn instant_action_map(map: &sta_bzn::Map) -> bool {
    let kind = map.mission_type.trim();
    // A2 labels playable maps with an `mp` type. A1 uses EmptyMission for
    // both skirmish and campaign maps, so its authored script references
    // distinguish the latter. Keep scripted A2 multiplayer maps available.
    kind.to_ascii_lowercase().starts_with("mp")
        || ((kind.eq_ignore_ascii_case("EmptyMission") || kind.eq_ignore_ascii_case("Inst4XMission"))
            && map.scripts.is_empty())
}

/// The content, the multiplayer maps (two start slots or more, each as a
/// converted `MapDef` named by its file), the mods and the menu scene of a mount.
pub(crate) fn front_end_data(vfs: &sta_vfs::Vfs, catalogue: &mut Catalogue, install_root: Option<&Path>) -> Result<FrontEndData, String> {
    let t0 = std::time::Instant::now();
    let content = catalogue.content(vfs)?;
    let (db, index, races) = (content.db.clone(), content.index.clone(), content.races.clone());
    let strings = sta_content::StringTable::load(vfs);
    // Star Trek: Legacy `.sol` maps (CON-20) sit beside the `.bzn` files and parse to the same `Map`.
    let mut names: Vec<String> = crate::map::match_map_paths(vfs).map(|p| p.trim_start_matches("bzn/").trim_end_matches(".bzn").trim_end_matches(".sol").to_owned()).collect();
    names.sort();
    names.dedup();
    let mut maps = Vec::new();
    for name in &names {
        let Some(Ok(bytes)) = vfs.read(&format!("bzn/{name}.bzn")).or_else(|| vfs.read(&format!("bzn/{name}.sol"))) else { continue };
        let Ok(map) = sta_bzn::parse(&bytes) else { continue };
        if !instant_action_map(&map) { continue; }
        let converted = MapDef::convert_bzn_named_in(&map, name, &db, vfs, &index);
        for warning in converted.warnings.iter().filter(|w| w.file.ends_with(".mdf")) {
            debug!("{warning}");
        }
        let map = MapEntry::localized(converted.map, &strings);
        if map.slots() >= 2 {
            maps.push(map);
        }
    }
    if db.profile() == sta_content::Profile::Sta2Classic {
        let seed = crate::frontend::screens::menu_random() as u32;
        let map = super::random_map::preview(vfs, &index, &db, seed);
        if !map.objects.is_empty() || !map.regions.is_empty() {
            maps.push(MapEntry::new(map));
        }
    }
    let (mods, notes) = install_root.map(ScreenData::mods_in).unwrap_or_default();
    for n in notes {
        debug!("mods: {n}");
    }
    info!("front end: {} multiplayer maps of {}, {} mods, in {:.1?}", maps.len(), names.len(), mods.len(), t0.elapsed());
    let cfg = sta_content::layered::cfg_h(vfs, "RTS_CFG.h");
    let lookup = db.profile().sound_lookup();
    let exists = |name: &str| crate::audio::builtin(name).is_some() || lookup.find(vfs, name).is_some();
    let named = |name: &str| crate::audio::builtin(name).is_some() || sta_assets::audio::has_named_sound(vfs, name);
    let menu_music = menu_music(db.profile(), cfg.as_ref(), &races, &exists, &named);
    let scene = MenuSceneConfig::new(db.clone(), MenuMap::from_vfs(vfs, &db), MapDef::empty());
    let colours = TeamColours::load_for(vfs, db.profile());
    let base_version = ScreenData::version_in(vfs);
    let show_officer_limit = ScreenData::officer_control(db.profile(), cfg.as_ref());
    let show_warp = ScreenData::warp_control(db.profile(), cfg.as_ref());
    let show_map_depth = ScreenData::map_depth_control(db.profile(), cfg.as_ref());
    let cinematic_window = crate::ui::hud::stock::has_cinematic_switch(vfs, db.profile(), &races);
    let single_player = ScreenData::single_player_control(db.profile(), cfg.as_ref());
    Ok(FrontEndData { screens: ScreenData { content: db, races, colours, show_officer_limit, show_warp, show_map_depth, cinematic_window, single_player, maps, mods, base_name: install_root.and_then(|r| r.file_name()).map(|n| n.to_string_lossy().into_owned()), base_version }, scene, menu_music })
}

/// What a remount reads and writes beside the lists: the intro's switch and queue, and the diagnostics file.
type RemountExtras<'w> = (
    Option<Res<'w, crate::shared::settings::Settings>>,
    Option<ResMut<'w, crate::media::MovieIds>>,
    Option<ResMut<'w, Messages<crate::media::PlayMovie>>>,
    Option<Res<'w, crate::diagnostics::Report>>,
);

/// Use mod: remount the install and refresh the front-end lists and live scene.
#[allow(clippy::too_many_arguments)]
fn remount(
    mut chosen: MessageReader<ModChosen>,
    config: Res<FlowConfig>,
    mut commands: Commands,
    mut mounted: ResMut<Mounted>,
    mut catalogue: ResMut<Catalogue>,
    mut browser: ResMut<MapBrowser>,
    mut notices: MessageWriter<Notice>,
    browse: Option<Res<Browse>>,
    mut next: Option<ResMut<NextState<Screen>>>,
    (settings, ids, movies, report): RemountExtras,
) {
    let Some(ModChosen(folder)) = chosen.read().last().cloned() else { return };
    let Some(root) = &config.install_root else {
        notices.write(Notice::new(Severity::Bad, "No game install is available"));
        return;
    };
    let (vfs, profile) = match sta_content::profile::mount_install(root, folder.as_deref()) {
        Ok(mounted) => mounted,
        Err(e) => {
            catalogue.report("Cannot load mod", &format!("{}: {e}", folder.as_deref().unwrap_or("Base game")));
            notices.write(Notice::new(Severity::Bad, format!("Cannot mount {}: {e}", folder.as_deref().unwrap_or("the base game"))));
            return;
        }
    };
    let mut next_catalogue = catalogue.next_mount();
    match front_end_data(&vfs, &mut next_catalogue, Some(root)) {
        Ok(d) => {
            browser.mount_summary = crate::mount_summary(root, &vfs);
            info!("{}", browser.mount_summary.replace('\n', "; "));
            if let Some(note) = crate::mount_note(&vfs) {
                info!("{note}");
            }
            if let Some(report) = &report {
                crate::note_mount(report, &browser.mount_summary, &vfs);
            }
            browser.maps = d.screens.maps.iter().map(|m| m.def.name.clone()).collect();
            commands.insert_resource(SetupDraft::new(&d.screens));
            commands.insert_resource(d.screens.colours.clone());
            commands.insert_resource(d.screens);
            commands.insert_resource(d.scene.clone());
            commands.insert_resource(MenuSceneSource(d.scene));
            commands.insert_resource(d.menu_music);
            // The campaigns follow the mount (UI-25 / INT-M6).
            apply_campaigns(&mut commands, super::mission_host::load_campaigns(&vfs, Some(root), folder.as_deref()));
        }
        Err(e) => {
            notices.write(Notice::new(Severity::Bad, format!("Cannot load content: {e}")));
            return;
        }
    }
    *catalogue = next_catalogue;
    if let Some(browse) = browse {
        let options = ModLaunchOptions { no_intro: browse.mod_no_intro, no_ai: browse.mod_no_ai };
        commands.insert_resource(options);
        if !options.no_intro && settings.is_some_and(|s| s.intro) && let (Some(mut ids), Some(mut movies)) = (ids, movies) {
            crate::media::intro::queue_sequence(&vfs, &mut ids, |movie| { movies.write(movie); });
        }
    }
    mounted.0 = vfs;
    // The look follows the new mount as at a start with this mod (#2213): a Native
    // mod picked after a stock install (or the reverse) kept the first mount's look.
    commands.insert_resource(crate::render::profile::RenderProfile::for_content(profile));
    commands.insert_resource(SelectedMod(folder.clone()));
    commands.insert_resource(ActiveMod(folder));
    if let Some(next) = &mut next {
        next.set(Screen::Main);
    }
}

/// Make the campaign resources match the mount: the book when the install has campaigns, none
/// when it has not. The movie catalogue always exists (empty without campaigns): the media
/// tracker reads it every frame, so removing it on a remount to a campaign-less mod panicked.
pub(crate) fn apply_campaigns(commands: &mut Commands, loaded: Option<(crate::frontend::campaign::Campaigns, crate::media::campaign::MissionMovies)>) {
    match loaded {
        Some((campaigns, movies)) => {
            commands.insert_resource(campaigns);
            commands.insert_resource(movies);
        }
        None => {
            commands.remove_resource::<crate::frontend::campaign::Campaigns>();
            commands.insert_resource(crate::media::campaign::MissionMovies::default());
        }
    }
}

/// The maps of `data` as the map view's browser lists them.
pub(crate) fn browser_for(data: &ScreenData, summary: String) -> MapBrowser {
    MapBrowser { maps: data.maps.iter().map(|m| m.def.name.clone()).collect(), index: 0, dirty: false, mount_summary: summary, info: String::new() }
}

#[test]
fn authoring_keeps_only_the_radar_and_play_restores_the_hud() {
    let mut app = App::new();
    app.insert_resource(State::new(AppState::InGame)).init_resource::<crate::shared::run::EditorOpen>()
        .add_systems(Update, show_match_ui);
    let radar = app.world_mut().spawn((crate::ui::radar::RadarRoot, Visibility::Hidden)).id();
    let hud = app.world_mut().spawn((crate::ui::hud::HudRoot, Visibility::Inherited)).id();
    app.update();
    assert_eq!(app.world().get::<Visibility>(radar), Some(&Visibility::Inherited));
    assert_eq!(app.world().get::<Visibility>(hud), Some(&Visibility::Hidden));
    app.world_mut().remove_resource::<crate::shared::run::EditorOpen>();
    app.update();
    assert_eq!(app.world().get::<Visibility>(hud), Some(&Visibility::Inherited));
    app.insert_resource(State::new(AppState::FrontEnd));
    app.update();
    assert_eq!(app.world().get::<Visibility>(radar), Some(&Visibility::Hidden));
}
