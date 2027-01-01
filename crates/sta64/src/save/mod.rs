//! The client's save and load path (UI-55, ADR 0010 V3, the client side of V5, V7).
//!
//! - **Entry.** [`SaveMatch`] and [`LoadMatch`] are the whole interface: the menus (UI-56), tests and
//!   a console write them; [`SaveOutcome`] and [`LoadOutcome`] answer. [`SaveAvailability`] says,
//!   every frame, whether Save is allowed and, if not, why (V7); it reads cheap state only (see
//!   [`MatchFacts`]: the map file is hashed and the controllers asked once per match, not per frame).
//! - **Save.** The match's snapshot, journal, computer players' records, the commands in flight with
//!   the link's next command number, and the client's record go through [`container`] (the sim crate's
//!   save container, SIM-81) into `saves/` in the user data directory, atomically. A match whose map
//!   has no file is refused.
//! - **Load.** The whole file is checked and decoded **before** a running match is left: the
//!   container fully (damage, formats, content with the map's tech tree, map by the header's path and
//!   hash), the computer players restored, the client record read. Only a save that will load takes
//!   the match down. Then the existing `StartGame` -> loading screen -> match build runs (seats,
//!   options and seed from the header; the shroud and fog choice and the speed from the client
//!   record, as are the team colours), and once the build has put its link up, the prepared game replaces the link's
//!   ([`SimLink::restore`](crate::sim_link::SimLink)). The pending load is tied to that one start: it
//!   is dropped, with a refusal, if the start fails or another match starts.
//! - **Client record** ([`record`], version 1): camera pose, the tactical camera's shot, the local seat's
//!   explored memory and the stations it saw last, control groups, the player's pause, a mission's view
//!   distances, the Admiral's Log so far, and the setup's choices: game speed, shroud and fog, team colours. Commands in flight are
//!   in the container. An unreadable record never refuses a load.

pub mod container;
pub mod record;

#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use sta_core::PlayerId;
use sta_sim::replay::{ControlRec, Replay, SeatRec};
use sta_sim::setup::{Control, Controller, GameSetup, PlayerSetup};

use crate::app::{AppState, GameSet, UiStep};
use crate::frontend::screens::{ScreenData, StartGame};
use crate::game::flow::{ActiveMatch, MatchPalette};
use crate::shared::run::LeaveMatch;
use crate::game::mission_host::{MissionHandle, MissionLaunch};
use crate::shared::mission_run::MissionRun;
use crate::shared::camera::{MainCamera, TacticalFraming, TacticalShot, TacticalView};
use crate::shared::selection::ControlGroups;
use crate::shared::team_colours::TeamColours;
use crate::render::cull::ScriptView;
use crate::render::fog::FogMemory;
use crate::render::station_copies::{SavedCopies, StationCopies};
use crate::ui::ingame_menu::PlayerPause;
use crate::shared::saves::{
    LoadMatch, LoadOutcome, SaveAvailability, SaveBlock, SaveMatch, SaveOutcome, ListSaves, ListedSave, LoadPending,
    SavesListed, SavesRead,
};
use crate::sim_link::{CommandQueue, Restored, Selection, SimLink};
use crate::shared::i18n::tr;
use crate::shared::notices::{Notice, Severity};
use crate::shared::{mounted::Mounted, camera::Orbit};
use container::{ClientState, GameKind, InFlight, MapId, MapSource, SaveError, SaveInfo};
use record::{CameraRec, ClientRecord, TacticalRec};

/// Where saves go; `None` is `saves/` in the user data directory.
#[derive(Resource, Debug, Clone, Default)]
pub struct SaveDir(pub Option<PathBuf>);

/// A lookup of a map file by its path, for tests; in the game the mount is read. Returns the bytes.
#[derive(Resource, Clone)]
pub struct MapFiles(pub Arc<MapLookup>);

/// A map file's path (as the mount names it, `bzn/<name>.bzn`) to its bytes.
pub type MapLookup = dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync;

/// Controllers a load can build besides `sta_ai`'s registry (tests register theirs): a registry name and
/// a seat to a new controller, which then takes the saved record back through `restore_state`. Nothing
/// in the game inserts it; when present it is consulted before the registry, so it can shadow a name.
#[derive(Resource, Clone)]
pub struct ExtraControllers(pub Arc<MakeController>);

/// A registry name and a seat to a new controller, or `None` for a name this does not know.
pub type MakeController = dyn Fn(&str, PlayerId) -> Option<Box<dyn Controller>> + Send + Sync;

/// 64-bit FNV-1a of the map file's bytes: the hash the save header names the map by.
pub fn file_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// What a match needs to know about itself for Save, found once when its link is up and kept until
/// the match ends: the map file's path and hash (the file is read once) and whether every computer
/// player can be saved. The per-frame availability check reads this, not the disk or the controllers.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct MatchFacts {
    map: Option<(String, u64)>,
    controller: Option<PlayerId>,
}

/// Pairs the computer seats of a game with the controllers its link holds, which `game::controllers`
/// builds in seat order and without a seat whose name the registry does not know. With as many
/// controllers as computer seats it is by order; with fewer, a seat whose name is not registered has
/// none. `None` for a seat means: no controller found.
fn pair_controllers(seats: &[SeatRec], controllers: usize) -> Vec<(PlayerId, Option<usize>)> {
    let ai: Vec<(PlayerId, &str)> = seats
        .iter()
        .filter_map(|s| match &s.control {
            ControlRec::Ai(name) => Some((s.id, name.as_str())),
            _ => None,
        })
        .collect();
    if ai.len() == controllers {
        return ai.iter().enumerate().map(|(i, (id, _))| (*id, Some(i))).collect();
    }
    let known = sta_ai::Registry::builtin().names();
    let mut next = 0;
    ai.iter()
        .map(|(id, name)| {
            if known.contains(name) && next < controllers {
                next += 1;
                (*id, Some(next - 1))
            } else {
                (*id, None)
            }
        })
        .collect()
}

/// What the gate and the save need to know about the world.
#[derive(SystemParam)]
pub(crate) struct Env<'w> {
    active: Option<Res<'w, ActiveMatch>>,
    net: Option<Res<'w, crate::game::net_match::NetGame>>,
    mission: Option<Res<'w, MissionRun>>,
    mission_launch: Option<Res<'w, MissionLaunch>>,
    mission_handle: Option<Res<'w, MissionHandle>>,
    campaigns: Option<Res<'w, crate::frontend::campaign::Campaigns>>,
    editing: Option<Res<'w, crate::shared::run::EditorOpen>>,
    authoring: Option<Res<'w, crate::shared::run::AuthoringRun>>,
    cine: Option<Res<'w, crate::shared::run::CineractiveState>>,
    movies: Option<Res<'w, crate::media::Movies>>,
    mounted: Option<Res<'w, Mounted>>,
    map_files: Option<Res<'w, MapFiles>>,
    meta: Option<Res<'w, crate::capture::MatchMeta>>,
    dir: Option<Res<'w, SaveDir>>,
    facts: Option<Res<'w, MatchFacts>>,
}

impl Env<'_> {
    /// Why this install cannot load a save with this header, judged as a load judges it
    /// ([`header_check`]) without reading the rest of the file (UI-56's list greys these out). `cache`
    /// keeps what was read of each map file, so a list reads and hashes a map once, not once per save.
    fn header_refusal(&self, file_name: &str, screen: &ScreenData, header: &container::Header, cache: &mut MapCache) -> Option<String> {
        if let Some(e) = header.refusal(None) {
            return Some(refusal_text(&format!("{file_name} (map {}, made by {})", header.map.path, header.build_id), &e));
        }
        if header.kind == GameKind::Mission
            && !self.campaigns.as_deref().is_some_and(|c| c.book.digest() == header.mission.campaign_digest)
        {
            return Some("the installed campaign list changed".into());
        }
        let facts = cache.entry((header.kind, header.map.path.clone(), header.options.tech_level)).or_insert_with(|| map_facts(self, screen, header).map(Arc::new));
        match facts {
            Ok(f) => header_check(f, header).err(),
            Err(why) => Some(why.clone()),
        }
    }

    fn dir(&self) -> Option<PathBuf> {
        match self.dir.as_deref().and_then(|d| d.0.clone()) {
            Some(d) => Some(d),
            None => crate::shared::user_dirs::data_dir().map(|d| d.join("saves")),
        }
    }

    /// A map file by the exact path the mount names it by.
    fn read_map(&self, path: &str) -> Option<Vec<u8>> {
        match &self.map_files {
            Some(m) => (m.0)(path),
            None => self.mounted.as_deref().and_then(|m| m.0.read(path)).and_then(Result::ok).map(|b| b.to_vec()),
        }
    }

    /// The path and hash of the map file a match on `name` was built from.
    fn find_map(&self, name: &str, db: &sta_content::ContentDb) -> Option<(String, u64)> {
        if db.profile() == sta_content::Profile::Sta2Classic
            && let Some(seed) = crate::game::random_map::seed(name)
        {
            let mount = self.mounted.as_deref()?;
            let (index, _) = sta_content::OdfIndex::build(&mount.0);
            let map = crate::game::random_map::generate(&mount.0, &index, db, seed).ok()?;
            let bytes = sta_bzn::write::write(&map).ok()?;
            return Some((format!("random-map/{name}"), file_hash(&bytes)));
        }
        let read = |path: String| self.read_map(&path).map(|bytes| (path, file_hash(&bytes)));
        match self.mounted.as_deref().filter(|_| self.map_files.is_none()) {
            Some(mount) => read(crate::map::match_map_path(&mount.0, name)),
            None => ["bzn", "sol"].into_iter().find_map(|ext| read(format!("bzn/{name}.{ext}"))),
        }
    }

    /// V7: why this match cannot be saved, if it cannot. Reads flags and the cached [`MatchFacts`] only.
    fn block(&self, link: Option<&SimLink>) -> Option<SaveBlock> {
        let (Some(link), Some(active)) = (link, self.active.as_deref()) else { return Some(SaveBlock::NotInMatch) };
        if self.net.is_some() {
            return Some(SaveBlock::Networked);
        }
        if link.is_observer() || active.local.is_none() {
            return Some(SaveBlock::Observer);
        }
        if link.mcp.is_some() {
            return Some(SaveBlock::McpSeat);
        }
        if link.replay().is_none() {
            return Some(SaveBlock::NoJournal);
        }
        if self.cine.as_deref().is_some_and(|c| c.on) {
            return Some(SaveBlock::Cutscene);
        }
        if self.movies.as_deref().is_some_and(|m| m.fullscreen_busy()) {
            return Some(SaveBlock::Movie);
        }
        if let Some(mission) = self.mission.as_deref() {
            let Some(handle) = self.mission_handle.as_deref().filter(|_| self.mission_launch.is_some()) else {
                return Some(SaveBlock::Mission);
            };
            if mission.outcome.is_some() { return Some(SaveBlock::Mission); }
            if let Some(reason) = handle.with(|rt| {
                if !rt.save_enabled() { Some(SaveBlock::MissionDisabled) }
                else if rt.waiting_for_presentation() { Some(SaveBlock::MissionWait) }
                else { None }
            }) {
                return Some(reason);
            }
        }
        let Some(facts) = self.facts.as_deref() else { return Some(SaveBlock::NotInMatch) };
        if let Some(seat) = facts.controller {
            return Some(SaveBlock::Controller(seat));
        }
        if self.editing.is_some() || self.authoring.is_some() || facts.map.is_none() {
            return Some(SaveBlock::NoMapFile);
        }
        if self.dir().is_none() {
            return Some(SaveBlock::NoSaveFolder);
        }
        None
    }
}

/// Finds the match's facts once, when its link is up (reads the map file once, asks each computer
/// player once whether it can be saved). Removed when the front end is entered.
fn cache_facts(mut commands: Commands, env: Env<'_>, link: Option<ResMut<SimLink>>) {
    if env.facts.is_some() {
        return;
    }
    let (Some(mut link), Some(active)) = (link, env.active.as_deref()) else { return };
    let link = link.bypass_change_detection();
    if link.replay().is_none() {
        return;
    }
    let seats = link.replay().map(|r| r.players.clone()).unwrap_or_default();
    let refs = link.controller_refs();
    let controller = if env.mission_launch.is_some() {
        (refs.len() != 1).then_some(PlayerId::SCRIPT)
    } else {
        pair_controllers(&seats, refs.len())
            .into_iter()
            .find(|(_, i)| !i.and_then(|i| refs.get(i)).is_some_and(|c| c.save_state().is_some()))
            .map(|(seat, _)| seat)
    };
    commands.insert_resource(MatchFacts { map: env.find_map(&active.setup.map.name, &active.setup.content), controller });
}

fn clear_match_state(mut commands: Commands, fog: Option<ResMut<FogMemory>>, log: Option<ResMut<crate::ui::admirals_log::AdmiralsLog>>) {
    commands.remove_resource::<MatchFacts>();
    // A saved memory or log no update took in belongs to the match that is over.
    if let Some(mut f) = fog {
        f.import = None;
    }
    if let Some(mut log) = log {
        log.load(None);
    }
}

fn refresh_availability(link: Option<Res<SimLink>>, env: Env<'_>, mut out: ResMut<SaveAvailability>) {
    let block = env.block(link.as_deref());
    out.set_if_neq(SaveAvailability(block));
}

/// Why the save `name` is refused, as the player reads it. A save of another version says only that: the
/// numbers that differ (format, revision, fingerprint) mean something in a bug report, so they go to the log.
fn refusal_text(name: &str, e: &SaveError) -> String {
    use sta_sim::snapshot::SnapshotError;
    match e {
        SaveError::ContainerVersion { .. }
        | SaveError::SnapshotFormat { .. }
        | SaveError::ReplayFormat { .. }
        | SaveError::SeamRev { .. }
        | SaveError::OtherBuild { .. }
        | SaveError::Snapshot(SnapshotError::OtherBuild { .. } | SnapshotError::FormatVersion { .. } | SnapshotError::SeamRev { .. }) => {
            info!("save {name}: {e}");
            tr("it was made by another version of STA64; open it with that version")
        }
        _ => e.to_string(),
    }
}

/// Reads the saves folder: every file listed, newest first, the ones this build cannot load with their
/// reasons; and what went wrong with the folder itself, if anything. Without content no save loads.
fn read_saves(env: &Env<'_>, screen: Option<&ScreenData>) -> SavesListed {
    let Some(dir) = env.dir() else { return SavesListed { saves: Vec::new(), error: None } };
    let (listed, error) = match container::store::list(&dir, None) {
        Ok(l) => (l, None),
        Err(e) => (Vec::new(), Some(format!("{}: {e}", tr("The saves folder cannot be read")))),
    };
    let mut maps = MapCache::new();
    let mut saves: Vec<ListedSave> = listed
        .into_iter()
        .map(|l| match l.outcome {
            Ok(h) => {
                let refusal = match screen {
                    Some(screen) => env.header_refusal(&l.file_name, screen, &h, &mut maps),
                    None => Some(tr("no game content is loaded")),
                };
                ListedSave { file_name: l.file_name, path: l.path, header: Some(h), refusal }
            }
            Err(e) => {
                let refusal = Some(refusal_text(&l.file_name, &e));
                ListedSave { file_name: l.file_name, path: l.path, header: None, refusal }
            }
        })
        .collect();
    saves.sort_by(|x, y| {
        let (a, b) = (x.header.as_ref().map(|h| h.made_at), y.header.as_ref().map(|h| h.made_at));
        b.cmp(&a).then_with(|| x.file_name.cmp(&y.file_name))
    });
    SavesListed { saves, error }
}

/// The Save and Load screens' list, in the frame they ask for it.
fn list_saves(mut requests: MessageReader<ListSaves>, env: Env<'_>, screen: Option<Res<ScreenData>>, mut listed: MessageWriter<SavesListed>) {
    if requests.read().count() > 0 {
        listed.write(read_saves(&env, screen.as_deref()));
    }
}

fn install_id(env: &Env<'_>) -> (String, String) {
    let mount = env.meta.as_deref().map(|m| &m.mount);
    let root = mount.and_then(|m| m.install_root.as_deref()).and_then(|r| std::path::Path::new(r).file_name()).map(|n| n.to_string_lossy().into_owned());
    (root.unwrap_or_default(), mount.and_then(|m| m.active_mod.clone()).unwrap_or_default())
}

/// What the client keeps of the match for itself, as [`ClientRecord`] saves it.
#[derive(SystemParam)]
struct Kept<'w, 's> {
    camera: Query<'w, 's, &'static Orbit, MainCamera>,
    fog: Option<Res<'w, FogMemory>>,
    groups: Option<Res<'w, ControlGroups>>,
    tactical: Option<Res<'w, TacticalView>>,
    pause: Option<Res<'w, PlayerPause>>,
    script_view: Option<Res<'w, ScriptView>>,
    palette: Option<Res<'w, MatchPalette>>,
    copies: SavedCopies<'w, 's>,
    log: Option<Res<'w, crate::ui::admirals_log::AdmiralsLog>>,
}

impl Kept<'_, '_> {
    fn record(&self, active: &ActiveMatch) -> ClientRecord {
        ClientRecord {
            camera: self.camera.iter().next().map(|o| CameraRec { focus: o.focus.to_array(), yaw: o.yaw, pitch: o.pitch, dist: o.dist }),
            explored: self.fog.as_deref().and_then(FogMemory::explored),
            speed: active.speed,
            fog: active.fog,
            groups: self.groups.as_deref().map(|g| g.groups.clone()).unwrap_or_default(),
            colours: self.palette.as_deref().map(|p| {
                p.chosen.0.iter().map(|(name, colour)| (name.clone(), colour.to_srgba())).map(|(name, c)| (name, [c.red, c.green, c.blue])).collect()
            }),
            tactical: self.tactical.as_deref().and_then(|t| t.shot.as_ref()).map(|s| TacticalRec {
                focus: s.focus.to_array(),
                subject: s.subject,
                yaw: s.framing.yaw,
                pitch: s.framing.pitch,
                zoom: s.framing.zoom,
            }),
            paused: self.pause.as_deref().is_some_and(|p| p.0),
            script_view: self.script_view.as_deref().copied().unwrap_or_default(),
            copies: self.copies.records(),
            log: self.log.as_deref().and_then(crate::ui::admirals_log::AdmiralsLog::saved),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn save_match(
    mut requests: MessageReader<SaveMatch>,
    link: Option<ResMut<SimLink>>,
    queue: Option<ResMut<CommandQueue>>,
    env: Env<'_>,
    content: Option<Res<crate::sim_link::ContentRes>>,
    kept: Kept<'_, '_>,
    mut out: MessageWriter<SaveOutcome>,
) {
    let Some(req) = requests.read().last().cloned() else { return };
    let mut link = link;
    if let Some(why) = env.block(link.as_deref()) {
        out.write(SaveOutcome::NotAllowed(why));
        return;
    }
    let (Some(link), Some(active), Some(dir), Some(facts)) = (link.as_deref_mut(), env.active.as_deref(), env.dir(), env.facts.as_deref()) else { return };
    let Some((path, hash)) = facts.map.clone() else { return };
    // What input queued this frame goes to the router first, so it is in flight, not lost.
    if let Some(mut q) = queue {
        for kind in q.0.drain(..) {
            link.submit(kind);
        }
    }
    let Some(snapshot) = link.snapshot() else {
        out.write(SaveOutcome::Refused(SaveError::Invalid("this world cannot make a snapshot".into())));
        return;
    };
    let content = content.as_deref().map_or_else(|| active.setup.content.clone(), |content| content.0.clone());
    let sim = match sta_sim::Sim::from_snapshot(&snapshot, Some(content)) {
        Ok(s) => s,
        Err(e) => {
            out.write(SaveOutcome::Refused(SaveError::Invalid(e.to_string())));
            return;
        }
    };
    let Some(replay) = link.replay().cloned() else { return };
    let (install_key, mod_key) = install_id(&env);
    let tick = sim.tick;
    let mission = env.mission_launch.as_deref().zip(env.mission_handle.as_deref());
    let info = SaveInfo {
        build_id: crate::platform::diagnostic_build(),
        install_key,
        mod_key,
        map: Some(MapId { path, hash }),
        kind: if mission.is_some() { GameKind::Mission } else { GameKind::Skirmish },
        mission: mission.map_or_else(Default::default, |(launch, handle)| launch.identity(handle)),
        local_seat: active.local,
        play_time_secs: tick / sta_sim::TICK_HZ as u64,
        made_at: sta_bench::capture::now_unix(),
        description: req.description.clone(),
    };
    let client = ClientState { version: record::VERSION, data: kept.record(active).encode() };
    // Between ticks, after the controllers thought about the last step: what they and the player
    // submitted for the next one is part of the game and goes into the container, with the counter.
    let in_flight = InFlight { next_seq: link.next_seq(), commands: link.in_flight().to_vec() };
    let refs = link.controller_refs();
    let seated: Vec<(PlayerId, &dyn Controller)> = if info.kind == GameKind::Mission {
        refs.first().map(|c| (PlayerId::SCRIPT, c.as_ref())).into_iter().collect()
    } else {
        pair_controllers(&replay.players, refs.len()).into_iter().filter_map(|(seat, i)| Some((seat, refs.get(i?)?.as_ref()))).collect()
    };
    let bytes = match container::save(&sim, &replay, &info, &seated, &in_flight, &client) {
        Ok(b) => b,
        Err(e) => {
            out.write(SaveOutcome::Refused(e));
            return;
        }
    };
    let written = match &req.overwrite {
        Some(name) => container::store::write_atomic(&dir, name, &bytes),
        None => container::store::write_new(&dir, &bytes),
    };
    out.write(match written {
        Ok(path) => SaveOutcome::Saved { path, tick },
        Err(e) => SaveOutcome::Refused(e),
    });
}

/// A save fully read, checked and restored, waiting for the match to be built.
struct Prepared {
    sim: sta_sim::Sim,
    replay: Replay,
    controllers: Vec<Box<dyn Controller>>,
    in_flight: InFlight,
    record: ClientRecord,
    left_out: Vec<String>,
    tick: u64,
    mission: Option<MissionHandle>,
}

/// A load waiting for its match to be built; tied to the one start it wrote.
#[derive(Resource)]
pub(crate) struct PendingLoad {
    path: PathBuf,
    /// The start this load wrote: the match that may receive the prepared game is this one only.
    start: StartGame,
    stage: Stage,
    /// Frames in the front end with the start written and no match built from it.
    waiting: u32,
    /// The match of this start has been seen.
    seen: bool,
    prepared: Mutex<Option<Prepared>>,
    mission: Option<MissionLaunch>,
}

#[derive(PartialEq, Eq)]
enum Stage {
    /// A running match is being left; the start follows in the front end.
    Leaving,
    /// `StartGame` is written; waiting for the build.
    Started,
}

/// Frames the front end waits for a written start to become a match before the load is given up.
const START_PATIENCE: u32 = 30;

fn setup_of(header: &container::Header, map: &Arc<sta_content::MapDef>, content: Arc<sta_content::ContentDb>) -> GameSetup {
    let seat = |s: &SeatRec| PlayerSetup {
        id: s.id,
        team: s.team,
        race: s.race.clone(),
        control: match &s.control {
            ControlRec::Human => Control::Human,
            ControlRec::Remote => Control::Remote,
            ControlRec::Ai(n) => Control::Ai(n.clone()),
            ControlRec::RemoteAi(n) => Control::RemoteAi(n.clone()),
            ControlRec::Idle => Control::Idle,
        },
    };
    GameSetup { seed: header.seed, map: map.clone(), content, players: header.seats.iter().map(seat).collect(), options: header.options.clone() }
}

/// What a header's map file says: read once, then compared with each header that names it.
struct MapFacts {
    map: Arc<sta_content::MapDef>,
    hash: u64,
    content: Arc<sta_content::ContentDb>,
}

/// Per list: the map files already read, by the path a header names and the tech level whose
/// tree the content carries (an error is the reason the map cannot be used).
type MapCache = std::collections::HashMap<(GameKind, String, u32), Result<Arc<MapFacts>, String>>;

/// The map a header names: present in the registry and readable by the exact path, with its hash and
/// the content it runs on. The one place both a load and the list read a map.
fn map_facts(env: &Env<'_>, screen: &ScreenData, header: &container::Header) -> Result<MapFacts, String> {
    let missing = || SaveError::MapMissing { path: header.map.path.clone() }.to_string();
    if let Some(name) = header.map.path.strip_prefix("random-map/") {
        if screen.content.profile() != sta_content::Profile::Sta2Classic {
            return Err(missing());
        }
        let seed = crate::game::random_map::seed(name).ok_or_else(missing)?;
        let mount = env.mounted.as_deref().ok_or_else(missing)?;
        let (index, _) = sta_content::OdfIndex::build(&mount.0);
        let bzn = crate::game::random_map::generate(&mount.0, &index, &screen.content, seed)?;
        let bytes = sta_bzn::write::write(&bzn).map_err(|error| error.to_string())?;
        let content = match_content(env, screen, header, &bytes, name);
        let map = sta_content::MapDef::convert_bzn_named_in(&bzn, name, &content, &mount.0, &index).map;
        return Ok(MapFacts { map: Arc::new(map), hash: file_hash(&bytes), content });
    }
    let name = header.map.path.rsplit(['/', '\\']).next().unwrap_or(&header.map.path).rsplit_once('.').map_or("", |(stem, _)| stem);
    let bytes = env.read_map(&header.map.path).ok_or_else(missing)?;
    if env.map_files.is_none() && let Some(mount) = env.mounted.as_deref() {
        built_from(&mount.0, name, &header.map.path, &bytes)?;
    }
    let content = match_content(env, screen, header, &bytes, name);
    let map = if header.kind == GameKind::Mission {
        let mount = env.mounted.as_deref().ok_or_else(missing)?;
        let bzn = sta_bzn::parse(&bytes).map_err(|err| format!("the mission map could not be read: {err}"))?;
        let (index, _) = sta_content::OdfIndex::build(&mount.0);
        let map = sta_content::MapDef::convert_bzn_named_in(&bzn, name, &content, &mount.0, &index).map;
        Arc::new(map)
    } else {
        screen.maps.iter().find(|m| m.def.name == name).ok_or_else(missing)?.def.clone()
    };
    Ok(MapFacts { map, hash: file_hash(&bytes), content })
}

/// A match on the map `name` must be built from the file at `path` again: two files of one name can stand beside each
/// other, and the hash is of the one the save names. A file that cannot be read as a map, which would fail the build
/// once the running match is gone, is found here too.
fn built_from(vfs: &sta_vfs::Vfs, name: &str, path: &str, bytes: &[u8]) -> Result<(), String> {
    let now = crate::map::match_map_path(vfs, name);
    if now != path {
        return Err(format!("the map {path} is hidden by {now}"));
    }
    sta_bzn::parse(bytes).map(|_| ()).map_err(|why| format!("the map {path} could not be read: {why}"))
}

/// The checks a header allows once its map is known: the map is the one saved from, and the content
/// is the one saved on. Used by a load and by the list.
fn header_check(facts: &MapFacts, header: &container::Header) -> Result<(), String> {
    if facts.hash != header.map.hash {
        return Err(SaveError::MapChanged { path: header.map.path.clone(), saved: header.map.hash, given: facts.hash }.to_string());
    }
    match header.refusal(Some(&facts.content)) {
        Some(e) => Err(e.to_string()),
        None => Ok(()),
    }
}

/// The content the match will run on: the mount's, with the tech tree the build gave it (a
/// mission's: the tree its map names; any other game's: the tree of its tech level). Without a
/// mount (tests) the front end's content stands.
fn match_content(env: &Env<'_>, screen: &ScreenData, header: &container::Header, map_bytes: &[u8], name: &str) -> Arc<sta_content::ContentDb> {
    match (env.map_files.is_none(), env.mounted.as_deref(), sta_bzn::parse(map_bytes)) {
        (true, Some(mount), Ok(map)) => {
            let (index, _) = sta_content::OdfIndex::build(&mount.0);
            let tree = if header.kind == GameKind::Mission {
                crate::map::MatchTree::Map(&map.tech_tree_file)
            } else {
                crate::map::MatchTree::TechLevel(header.options.tech_level)
            };
            crate::map::with_match_tech_tree(screen.content.clone(), &mount.0, &index, tree, name)
        }
        _ => screen.content.clone(),
    }
}

/// Reads and checks a save completely, without touching the running match. Every refusal that can be
/// known from the file, the content, the map and the registry is found here.
type Ready = (Prepared, GameSetup, Option<MissionLaunch>);

struct Preparation {
    loaded: sta_sim::save::Loaded,
    setup: GameSetup,
    record: ClientRecord,
    left_out: Vec<String>,
    launch: Option<MissionLaunch>,
}

fn read_for_load(env: &Env<'_>, screen: Option<&ScreenData>, path: &std::path::Path) -> Result<Preparation, String> {
    let refused = |e: SaveError| refusal_text(&path.display().to_string(), &e);
    let bytes = container::store::read_file(path).map_err(refused)?;
    let header = container::read_header(&bytes).map_err(refused)?;
    if let Some(e) = header.refusal(None) {
        return Err(refused(e));
    }
    let screen = screen.ok_or("no game content is loaded")?;
    let facts = map_facts(env, screen, &header)?;
    header_check(&facts, &header)?;
    let setup = setup_of(&header, &facts.map, facts.content.clone());
    let loaded = container::load(&bytes, facts.content, Some(MapSource { hash: facts.hash, map: facts.map })).map_err(refused)?;
    let (record, left_out) = match ClientRecord::decode(loaded.client.version, &loaded.client.data) {
        Ok(ok) => ok,
        Err(why) => (ClientRecord::default(), vec![format!("the whole client record ({why})")]),
    };
    let launch = if header.kind == GameKind::Mission {
        let campaigns = env.campaigns.as_deref().ok_or("the game's campaigns are not loaded")?;
        let mut launch = MissionLaunch::from_save(campaigns, &header.mission, header.seed)?;
        // A retry of the loaded mission starts on the level it was saved on.
        launch.difficulty = header.options.campaign_difficulty.unwrap_or_default();
        if launch.map != setup.map.name || Some(launch.player()) != header.local_seat {
            return Err("the mission's map or player changed".into());
        }
        Some(launch)
    } else {
        None
    };
    Ok(Preparation { loaded, setup, record, left_out, launch })
}

fn prepare(input: Preparation, extra: Option<&ExtraControllers>, keep_going: impl FnMut() -> bool) -> Result<Ready, String> {
    let Preparation { loaded, setup, record, left_out, launch } = input;
    let (sim, controllers, mission) = if let Some(launch) = &launch {
        let initial = sta_sim::Sim::from_setup(&setup);
        let (sim, handle) = launch.restore(&setup, initial, &loaded, keep_going)?;
        if launch.identity(&handle) != loaded.header.mission {
            return Err("the mission's script or one of its dependencies changed".into());
        }
        if sim.snapshot() != loaded.sim.snapshot() {
            return Err("the rebuilt mission does not match the saved simulation".into());
        }
        (sim, vec![handle.controller()], Some(handle))
    } else {
        // A skirmish controller is built by name as at a match start, then takes its record back.
        let registry = sta_ai::Registry::builtin();
        let boxes = loaded.restore_controllers(|seat, name, state| {
            let mut ctl = match extra.and_then(|e| (e.0)(name, seat)) {
                Some(c) => c,
                None => registry.create_for_seat(name, &setup, seat).map_err(|e| e.to_string())?,
            };
            ctl.restore_state(state)?;
            Ok(ctl)
        }).map_err(|e| e.to_string())?;
        (loaded.sim, boxes.into_iter().map(|(_, c)| c).collect(), None)
    };
    let prepared = Prepared {
        tick: sim.tick,
        sim,
        replay: loaded.replay,
        controllers,
        in_flight: loaded.in_flight,
        record,
        left_out,
        mission,
    };
    Ok((prepared, setup, launch))
}

/// Verification can replay a long mission while the current screen stays interactive.
#[derive(Resource)]
struct Verification {
    path: PathBuf,
    from: AppState,
    mount_change: Option<u32>,
    campaign_digest: Option<u64>,
    cancelled: Arc<AtomicBool>,
    job: Task<Result<Ready, String>>,
}

impl Drop for Verification {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn request_load(
    mut requests: MessageReader<LoadMatch>,
    mut commands: Commands,
    state: Option<Res<State<AppState>>>,
    screen: Option<Res<ScreenData>>,
    env: Env<'_>,
    extra: Option<Res<ExtraControllers>>,
    verification: Option<ResMut<Verification>>,
    mut browser: Option<ResMut<crate::map::MapBrowser>>,
    mut start: MessageWriter<StartGame>,
    mut leave: MessageWriter<LeaveMatch>,
    mut out: MessageWriter<LoadOutcome>,
    mut notices: MessageWriter<Notice>,
) {
    let request = requests.read().last().cloned();
    if request.is_none() && verification.is_none() { return; }
    let mut refuse = |path: PathBuf, why: String| {
        notices.write(Notice::new(Severity::Bad, format!("Cannot load: {why}")));
        out.write(LoadOutcome::Refused { path, reason: why });
    };
    let from = state.as_deref().map(|s| *s.get());
    let mount_change = env.mounted.as_ref().map(|m| m.last_changed().get());
    let campaign_digest = env.campaigns.as_ref().map(|c| c.book.digest());
    let (path, result) = if let Some(LoadMatch { path }) = request {
        if !matches!(from, Some(AppState::FrontEnd | AppState::InGame)) {
            return refuse(path, "a game can be loaded from the front end or from a running game".into());
        }
        if verification.is_some() {
            commands.remove_resource::<Verification>();
        }
        let input = match read_for_load(&env, screen.as_deref(), &path) {
            Ok(input) => input,
            Err(why) => return refuse(path, why),
        };
        if let Some(from) = from.filter(|_| input.launch.is_some())
            && let Some(workers) = AsyncComputeTaskPool::try_get()
        {
            let cancelled = Arc::new(AtomicBool::new(false));
            let stop = cancelled.clone();
            let job = workers.spawn(async move { prepare(input, None, || !stop.load(Ordering::Relaxed)) });
            notices.write(Notice::new(Severity::Info, "Checking the saved mission"));
            commands.insert_resource(Verification { path, from, mount_change, campaign_digest, cancelled, job });
            return;
        }
        (path, prepare(input, extra.as_deref(), || true))
    } else if let Some(mut checking) = verification {
        if from != Some(checking.from) || mount_change != checking.mount_change || campaign_digest != checking.campaign_digest {
            commands.remove_resource::<Verification>();
            return refuse(checking.path.clone(), "the game or installed campaign changed during verification".into());
        }
        let Some(result) = future::block_on(future::poll_once(&mut checking.job)) else { return };
        commands.remove_resource::<Verification>();
        (checking.path.clone(), result)
    } else {
        return;
    };
    let (prepared, setup, mission) = match result {
        Ok(p) => p,
        Err(why) => return refuse(path, why),
    };
    // What the start itself would refuse; a mission's own start puts its map into the browser.
    if mission.is_none() && let Some(why) = crate::game::flow::start_refusal(&setup, browser.as_deref()) {
        return refuse(path, why);
    }
    // Only now, with a save that will load, is a running match left.
    let in_match = from == Some(AppState::InGame);
    let record = &prepared.record;
    let palette = record.colours.as_ref().map(|colours| {
        TeamColours(colours.iter().map(|(name, [r, g, b])| (name.clone(), Color::srgb(*r, *g, *b))).collect())
    });
    let start_game = StartGame(setup, record.speed, palette, record.fog, None);
    if in_match {
        leave.write(LeaveMatch);
    } else {
        if let Some(launch) = &mission {
            launch.activate(&mut commands, browser.as_deref_mut());
        }
        start.write(start_game.clone());
    }
    commands.insert_resource(LoadPending);
    commands.insert_resource(PendingLoad {
        path,
        start: start_game,
        stage: if in_match { Stage::Leaving } else { Stage::Started },
        waiting: 0,
        seen: false,
        prepared: Mutex::new(Some(prepared)),
        mission,
    });
}

/// Back at the front end after leaving a running match: the start is written now.
fn begin_pending_load(
    pending: Option<ResMut<PendingLoad>>, mut start: MessageWriter<StartGame>,
    mut commands: Commands, mut browser: Option<ResMut<crate::map::MapBrowser>>,
) {
    if let Some(mut p) = pending
        && p.stage == Stage::Leaving
    {
        if let Some(launch) = &p.mission {
            launch.activate(&mut commands, browser.as_deref_mut());
        }
        start.write(p.start.clone());
        p.stage = Stage::Started;
    }
}

/// Whether `active` is the match the pending load's start asks for.
fn is_this_start(start: &StartGame, active: &ActiveMatch) -> bool {
    let (a, b) = (&start.0, &active.setup);
    a.seed == b.seed && a.map.name == b.map.name && a.players == b.players
}

/// A load is tied to its one start: given up (with a refusal) when that start fails or another match
/// starts, so it can never be delivered to a later, ordinary match.
fn expire_pending(
    mut commands: Commands,
    pending: Option<ResMut<PendingLoad>>,
    state: Option<Res<State<AppState>>>,
    active: Option<Res<ActiveMatch>>,
    mut out: MessageWriter<LoadOutcome>,
    mut notices: MessageWriter<Notice>,
) {
    let (Some(mut p), Some(state)) = (pending, state) else { return };
    if p.stage != Stage::Started {
        return;
    }
    let why = match active.as_deref() {
        Some(a) if is_this_start(&p.start, a) => {
            p.seen = true;
            return;
        }
        Some(_) => "another game was started first",
        None if *state.get() == AppState::FrontEnd && (p.seen || p.waiting >= START_PATIENCE) => "the game could not be started",
        None => {
            if *state.get() == AppState::FrontEnd {
                p.waiting += 1;
            }
            return;
        }
    };
    notices.write(Notice::new(Severity::Bad, format!("Cannot load: {why}")));
    out.write(LoadOutcome::Refused { path: p.path.clone(), reason: why.to_owned() });
    commands.remove_resource::<PendingLoad>();
    commands.remove_resource::<LoadPending>();
}

#[derive(SystemParam)]
struct Resume<'w, 's> {
    selection: Option<ResMut<'w, Selection>>,
    queue: Option<ResMut<'w, CommandQueue>>,
    camera: Query<'w, 's, &'static mut Orbit, MainCamera>,
    fog: Option<ResMut<'w, FogMemory>>,
    groups: Option<ResMut<'w, ControlGroups>>,
    tactical: Option<ResMut<'w, TacticalView>>,
    pause: Option<ResMut<'w, PlayerPause>>,
    script_view: Option<ResMut<'w, ScriptView>>,
    copies: Option<ResMut<'w, StationCopies>>,
    log: Option<ResMut<'w, crate::ui::admirals_log::AdmiralsLog>>,
    active: Option<Res<'w, ActiveMatch>>,
    scene: Option<Res<'w, crate::frontend::scene::MenuScene>>,
    mining: MessageWriter<'w, crate::render::mining::MiningRestore>,
}

/// The build has put the match's link up: the prepared game replaces what it was built with.
#[allow(clippy::too_many_arguments)]
fn finish_pending_load(
    mut commands: Commands,
    pending: Option<Res<PendingLoad>>,
    link: Option<ResMut<SimLink>>,
    state: Option<Res<State<AppState>>>,
    mut r: Resume<'_, '_>,
    mut out: MessageWriter<LoadOutcome>,
    mut notices: MessageWriter<Notice>,
) {
    let (Some(pending), Some(mut link), Some(state)) = (pending, link, state) else { return };
    let ready = pending.stage == Stage::Started
        && matches!(state.get(), AppState::Loading | AppState::InGame)
        && r.scene.is_none()
        && r.active.as_deref().is_some_and(|a| a.requested && is_this_start(&pending.start, a))
        && link.replay().is_some();
    if !ready {
        return;
    }
    commands.remove_resource::<PendingLoad>();
    commands.remove_resource::<LoadPending>();
    let Some(p) = pending.prepared.lock().ok().and_then(|mut g| g.take()) else { return };
    r.mining.write(crate::render::mining::MiningRestore(p.sim.active_mining_effects()));
    link.restore(Restored { sim: p.sim, replay: p.replay, controllers: p.controllers, in_flight: p.in_flight.commands, next_seq: p.in_flight.next_seq });
    if let Some(handle) = p.mission {
        commands.insert_resource(handle.removals());
        commands.insert_resource(handle);
    }
    // What the client derives from the sim starts as on a fresh start.
    if let Some(mut s) = r.selection {
        s.0.clear();
    }
    if let Some(mut q) = r.queue {
        q.0.clear();
    }
    if let Some(c) = p.record.camera {
        for mut o in &mut r.camera {
            (o.focus, o.yaw, o.pitch, o.dist) = (Vec3::from(c.focus), c.yaw, c.pitch, c.dist);
        }
    }
    if let Some(mut f) = r.fog {
        f.import = p.record.explored;
    }
    if let Some(mut groups) = r.groups {
        *groups = ControlGroups { groups: p.record.groups, last_tap: None };
    }
    if let Some(mut tactical) = r.tactical {
        *tactical = TacticalView::default();
        tactical.shot = p.record.tactical.map(|t| TacticalShot {
            focus: Vec3::from(t.focus),
            subject: t.subject,
            framing: TacticalFraming { yaw: t.yaw, pitch: t.pitch, zoom: t.zoom },
        });
    }
    if let Some(mut pause) = r.pause {
        pause.0 = p.record.paused;
    }
    if let Some(mut view) = r.script_view {
        *view = p.record.script_view;
    }
    if let Some(mut copies) = r.copies {
        copies.import = Some(p.record.copies);
    }
    if let Some(mut log) = r.log {
        log.load(p.record.log);
    }
    if !p.left_out.is_empty() {
        notices.write(Notice::new(Severity::Warn, format!("Loaded with defaults for: {}", p.left_out.join(", "))));
    }
    out.write(LoadOutcome::Loaded { path: pending.path.clone(), tick: p.tick, left_out: p.left_out });
}

pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SaveMatch>()
            .add_message::<LoadMatch>()
            .add_message::<SaveOutcome>()
            .add_message::<LoadOutcome>()
            .add_message::<ListSaves>()
            .add_message::<SavesListed>()
            .add_message::<crate::render::mining::MiningRestore>()
            .add_message::<Notice>()
            .add_message::<LeaveMatch>()
            .add_message::<StartGame>()
            .init_resource::<SaveAvailability>()
            .add_systems(OnEnter(AppState::FrontEnd), clear_match_state)
            .add_systems(Update, list_saves.in_set(SavesRead))
            .add_systems(
                Update,
                (
                    cache_facts,
                    // After the fog's update (Render): its memory is of the tick being saved.
                    refresh_availability.in_set(UiStep::SavePath),
                    save_match.in_set(UiStep::SavePath),
                    request_load.in_set(UiStep::SavePath),
                    begin_pending_load.in_set(UiStep::SavePath).run_if(in_state(AppState::FrontEnd)),
                    expire_pending.in_set(UiStep::SavePath),
                    finish_pending_load.in_set(UiStep::SavePath),
                )
                    .chain()
                    .in_set(GameSet::Ui),
            );
    }
}
