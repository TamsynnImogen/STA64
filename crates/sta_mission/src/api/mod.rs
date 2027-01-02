//! The MMM Lua API (LUA-03), most used names first.
//!
//! Everything a script can reach lives in a [`Ctx`] shared by the Lua
//! bindings and the runtime: the latest [`WorldView`] and events, the
//! content database, the commands the script has queued, objectives, relation
//! overrides and monitors. Bindings read the view, never the `Sim`; whatever
//! changes the world becomes a [`Command`]:
//!
//! - orders (`unit:giveOrder`, `unit:cloak`) are sent as the unit's owner,
//!   like a player's input (the sim rejects them for other owners);
//! - world changes (`unit:remove`, `unit.hull = x`, `player.resources.metal =
//!   x`, `unit.player = p`, `unit.invincible = b`) are `CommandKind::Edit`
//!   from [`PlayerId::SCRIPT`] (D3/D4).
//!
//! # Bound names
//!
//! - `Vector(x, y, z)` (`+ - * /`, `length`, `lengthSquared`, `dot cross normalize lerp`);
//! - `Entity.Type.*`, `Order.*` (also `GameObject.Order.*`), `Relation.*`,
//!   `SlotType.*` enum values;
//! - queued `Entity.add(odf, player, Vector)` handles, see `spawn`;
//! - entity handles (from `EntityFinder`, `Player` and monitor callbacks):
//!   `id valid pending destroyed position forward velocity hull maxHull shields
//!   maxShields crew maxCrew player owner race odf class label cloaked
//!   invincible`, `isType giveOrder cloak decloak remove canPlayerSee`;
//! - `EntityFinder():find(filter)` / `:findOne(filter)`, a filter being a
//!   label or ODF name or a table `{label, odf, class, type, player, center,
//!   radius}`; results ascend by id;
//! - `Player(n)` / `Player.get(n)`, `Game.localPlayer`: `number name race
//!   color isAI slotType maxOfficers maxCrew resources`, `getRelation`,
//!   `setRelation`, `loadAIP` (queued for the host's AI seats, AI-06);
//! - `Objectives.objectives:add(title | {title, description})` returning an
//!   objective (`state title description id`, `:complete()`, `:fail()`),
//!   `Objectives.visible`, `Objectives.count`;
//! - `Monitor()` with `:hook(kind, ...)`, see [`monitor`];
//! - named tick-based `Timer`, see [`timer`];
//! - mission-seat `TextInput:hook(id, receiver, callback, argument, pattern)`;
//! - `Game.time localSlot localPlayer seed isHost gameSpeed allowSave`,
//!   `Mission.finish`, `print`.
//!
//! Signatures are inferred from the name inventory (`docs/MMM_API.md` lists
//! names, not arguments); each is a place to revisit when a script shows
//! otherwise. Unbound names fall back to the runtime's permissive stubs, also
//! as the fallback for unknown fields of bound objects.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use mlua::{Lua, Value};
use sta_content::{ContentDb, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::view::{Relation, UnitFlags, UnitView, WorldView};
use sta_sim::SimEvent;

mod a1;
mod a2;
pub(crate) use a2::awaiting_player as awaits_presentation;
pub(crate) use a2::awaiting_enter;
mod alert;
mod area_search;
mod strategic_base;
pub(crate) use a2::team_strength;
mod craft;
mod entity;
mod entity_hook;
mod handle_fields;
mod edit_feedback;
pub(crate) mod set_relation;
pub(crate) mod ai_switch;
pub(crate) mod special_forces;
mod engine_command;
mod entity_action;
mod entity_ref;
mod camera_intent;
mod monitor;
mod race;
mod roots_docks;
mod roots_economy;
mod roots_fields;
mod roots_objects;
mod roots_production;
mod roots_world;
mod script_draw;
mod save_data;
mod script_sight;
mod script_text;
mod search;
mod shots;
mod state_queries;
mod condition_monitor;
mod hook_buckets;
mod player;
mod ignored;
mod taint;
mod label_gap;
mod map_nebula;
mod timer;
mod transwarp;
mod objectives;
pub(crate) mod objectives_file;
mod spawn;
mod text_input;
#[cfg(test)]
mod tests;

pub use monitor::MonitorKind;
pub(crate) use monitor::MonitorState;
pub(crate) use spawn::note_class_labels;
pub(crate) use a2::note_replacements;
pub(crate) use script_sight::note_view;

/// `due`: the loader's update pass runs this tick (`Game.updateTime`, [`roots_fields`]). The
/// loader runs everything in one pass (`mmm_loader.dll`, read from its source): text input,
/// entity hooks, event monitors, condition monitors and timers all wait for it, and the events of
/// the ticks in between reach them at the pass ([`Ctx::pass_events`]).
pub(crate) fn fire_monitors(lua: &Lua, ctx: &Shared, errors: &mut Vec<String>, due: bool) {
    if !due {
        return;
    }
    text_input::fire(lua, ctx, errors);
    // MMM checks its entity references before its timers and monitors (`mmm_loader.dll`, static).
    entity_hook::fire(lua, ctx, errors);
    monitor::fire_monitors(lua, ctx, errors);
    condition_monitor::fire(lua, ctx, errors);
    timer::fire_timers(lua, ctx, errors);
    let mut c = ctx.borrow_mut();
    c.pass_events.clear();
    c.unit_refs.get_mut().prune();
}

/// The most typed lines held for one update pass; later lines of the same pass are dropped. An
/// STA64 bound (the loader's own queue is not traced): a pass far apart (a large
/// `Game.updateTime`) must not grow the held list without limit.
pub(crate) const MAX_HELD_LINES: usize = 256;

/// Keep this tick's events that the update pass reads (replacements, destructions and typed
/// lines) until it runs. Each destroyed unit and each replacement is held once, in the order it
/// first came, and at most [`MAX_HELD_LINES`] lines.
pub(crate) fn hold_pass_events(c: &mut Ctx) {
    let mut lines = c.pass_events.iter().filter(|e| matches!(e, SimEvent::MissionText { .. })).count();
    for e in &c.events {
        let keep = match e {
            SimEvent::Destroyed { id, .. } => {
                !c.pass_events.iter().any(|h| matches!(h, SimEvent::Destroyed { id: held, .. } if held == id))
            }
            SimEvent::Replaced { old, new, .. } => !c
                .pass_events
                .iter()
                .any(|h| matches!(h, SimEvent::Replaced { old: o, new: n, .. } if o == old && n == new)),
            SimEvent::MissionText { .. } => {
                lines += 1;
                lines <= MAX_HELD_LINES
            }
            _ => false,
        };
        if keep {
            c.pass_events.push(e.clone());
        }
    }
}

/// `Debug.commandLine`. The loader answers `mods/<name>/` from the `/mod "<name>"` switch Roots
/// runs under, else "" (read from the loader source). The folder name is the player's own and
/// not in the content digest (packs are informational, ADR 0004 D10), so peers whose folders
/// differ would read different answers: STA64 answers by the digested profile only, `mods/`
/// with no folder on Roots and "" elsewhere, the same on every peer.
pub(crate) fn command_line(c: &Ctx) -> &'static str {
    match c.content.as_deref().map(sta_content::ContentDb::profile) {
        Some(sta_content::Profile::Fo4) => "mods/",
        _ => "",
    }
}

/// The folder of the mod the game runs: the top mounted layer, unless that is the base game's
/// own data (`None` then, and without content). Local: for resolving paths only, never answered
/// to a script.
fn mod_folder(c: &Ctx) -> Option<String> {
    let top = c.content.as_deref()?.packs().first()?;
    (!top.eq_ignore_ascii_case("Data") && !top.eq_ignore_ascii_case("root") && !top.is_empty()).then(|| top.clone())
}

/// `path` without a `mods/<folder>/` prefix for the mod the game runs, or else without the
/// `mods/` that [`command_line`] answers: STA64 mounts the mod's files at the root of the one
/// game tree, so a path a script builds from `Debug.commandLine` still resolves.
pub(crate) fn mod_relative(c: &Ctx, path: &str) -> String {
    let path = path.replace('\\', "/");
    let strip = |prefix: &str| {
        (path.len() >= prefix.len() && path.is_char_boundary(prefix.len()) && path[..prefix.len()].eq_ignore_ascii_case(prefix))
            .then(|| path[prefix.len()..].to_owned())
    };
    if let Some(rest) = mod_folder(c).and_then(|folder| strip(&format!("mods/{folder}/"))) {
        return rest;
    }
    let line = command_line(c);
    if !line.is_empty() && let Some(rest) = strip(line) {
        return rest;
    }
    path
}

/// Whether the loader's update pass runs at game time `time` (`Game.updateTime`).
pub(crate) fn update_due(ctx: &Shared, time: f64) -> bool {
    ctx.borrow().roots.update_due(time)
}

/// The loader's update pass ran at `time`.
pub(crate) fn updated(ctx: &Shared, time: f64) {
    ctx.borrow_mut().roots.updated(time);
}

pub(crate) fn process_spawns(ctx: &mut Ctx) {
    spawn::process(ctx);
    camera_intent::process(ctx);
}

pub(crate) fn replay_spawn_orders(lua: &Lua) {
    a1::replay_spawn_orders(lua);
    a2::replay_spawn_orders(lua);
}

/// Run the script fleets once (`A2.CreateNew...Fleet`), before the script's step.
pub(crate) fn tick_fleets(lua: &Lua, ctx: &Shared) {
    a2::tick_fleets(lua, ctx);
}

pub(crate) fn drain_commands(ctx: &Shared) -> Vec<Command> {
    let mut c = ctx.borrow_mut();
    script_text::flush(&mut c);
    let commands = spawn::drain(&mut c);
    let tick = c.view.tick;
    c.edit_feedback.submit(&commands, tick);
    commands
}

pub(crate) fn process_edit_feedback(ctx: &mut Ctx) -> Vec<String> {
    edit_feedback::process(ctx)
}

pub(crate) fn cineractive_active(lua: &Lua) -> mlua::Result<bool> {
    a2::cineractive_active(lua)
}

/// Whether the script left the running cineractive skippable.
pub(crate) fn cineractive_skippable(lua: &Lua) -> mlua::Result<bool> {
    use mlua::ObjectLike;
    lua.globals().raw_get::<mlua::AnyUserData>("Cineractive")?.get("skippable")
}

/// The player's skip of a skippable cineractive: ended as `Cineractive.active = false` is, with
/// `cineractiveFinish(true)` (`mmm_loader.dll`, static).
pub(crate) fn skip_cineractive(lua: &Lua) -> mlua::Result<()> {
    a2::end_cineractive(lua, true)
}

/// Set `Cineractive.active` as a script would (raising the presentation request).
pub(crate) fn set_cineractive_active(lua: &Lua, on: bool) -> mlua::Result<()> {
    use mlua::ObjectLike;
    lua.globals().raw_get::<mlua::AnyUserData>("Cineractive")?.set("active", on)
}

/// Explicit conversion between Lua player numbers and core player slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerNumbering {
    /// Existing STA64 scripts use core slot numbers directly.
    #[default]
    Slots,
    /// Converted Armada missions use BZN team numbers: 1..8 are slots 0..7,
    /// and 0 is neutral. This is an explicit adapter, not a change to map data.
    ArmadaTeams,
}

impl PlayerNumbering {
    pub(crate) fn decode(self, number: u8) -> Option<PlayerId> {
        match self {
            Self::Slots => Some(PlayerId(number)),
            Self::ArmadaTeams => match number {
                0 => Some(sta_sim::world::NEUTRAL),
                1..=8 => Some(PlayerId(number - 1)),
                _ => None,
            },
        }
    }

    pub(crate) fn encode(self, id: PlayerId) -> Option<u8> {
        match self {
            Self::Slots => Some(id.0),
            Self::ArmadaTeams if id.is_player() => Some(id.0 + 1),
            Self::ArmadaTeams if id == sta_sim::world::NEUTRAL => Some(0),
            Self::ArmadaTeams => None,
        }
    }
}

/// What a mission needs to know about its game that `Controller::think`
/// does not pass it (see the seam gaps in `crate::runtime`).
#[derive(Clone, Default)]
pub struct MissionConfig {
    /// The seat the mission runs as (`Game.localSlot`); `PlayerId(0)` if unset.
    pub seat: Option<PlayerId>,
    /// Lua player-number conversion; core seats and Game.localSlot stay zero-based.
    pub player_numbering: PlayerNumbering,
    /// ODF names, classes and races for `odf`, `class`, `isType`.
    pub content: Option<Arc<ContentDb>>,
    /// Map labels by entity (`sim.labels`), for `EntityFinder` and `label`.
    pub labels: BTreeMap<EntityId, String>,
    /// The map's labelled nebulae and asteroid fields, for `A1.GetHandle`.
    pub region_labels: Vec<sta_content::RegionLabel>,
    /// Authored shapes and kinds for labelled region queries.
    pub regions: Vec<sta_content::Region>,
    /// The map's named paths in file order, `(label, points)`, for `A2.paths` (CON-47).
    pub paths: Vec<(String, Vec<[f32; 3]>)>,
    /// The labels of the paths the map marks as loops: `Goto` along one is a patrol of it.
    pub looped_paths: Vec<String>,
    /// The map's bounds, `(min, max)`, for `IsShipAliveAndOffMap`; `None` when the
    /// host does not pass them (the call then raises).
    pub map_bounds: Option<(sta_core::Vec3, sta_core::Vec3)>,
    /// The world before the first tick, so a script's load-time finds work.
    pub view: Option<WorldView>,
    /// Retain one-pass bridge playback when restoring a version-one mission trace.
    pub legacy_bridge_movies: bool,
    /// Each seat's lobby kind, for `Player.slotType` ([`slot_kinds`]); a seat not listed reads
    /// [`SlotKind::None`]. Taken from the game setup every peer shares, never from which seat
    /// is local.
    pub slot_kinds: Vec<(PlayerId, SlotKind)>,
}

/// A seat's lobby kind as MMM's `Player.slotType` answers it: the engine's own number for the
/// team's slot kind, which MMM's `SlotType.*` constants share (none 0, human 1, observer 2,
/// computer easy 3, normal 4, hard 5, neural 6; read from the loader source and the executable,
/// static). STA64 has no observer seats and no neural level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlotKind {
    #[default]
    None,
    Human,
    AiEasy,
    AiNormal,
    AiHard,
}

impl SlotKind {
    /// The kind of a seat run by `control`. A human seat on this or another peer is human; a
    /// computer seat takes its level from the AI it names. A seat nobody plays in the lobby
    /// ([`Control::Idle`]) is the one a mission's own AI runs: it reads as a normal computer seat,
    /// the value the engine writes for a computer seat both in its default game setup and in the AI
    /// takeover (read from the executable, static), where its start location fixes no level.
    /// The loader's internal slot enum, which its `isAI` setter writes, is one lower than these
    /// numbers for the computer levels; its public `SlotType` constants match them.
    ///
    /// [`Control::Idle`]: sta_sim::setup::Control::Idle
    pub fn of(control: &sta_sim::setup::Control) -> SlotKind {
        use sta_sim::setup::Control;
        match control {
            Control::Human | Control::Remote => SlotKind::Human,
            Control::Ai(name) | Control::RemoteAi(name) if name == sta_ai::SKIRMISH_EASY => SlotKind::AiEasy,
            Control::Ai(name) | Control::RemoteAi(name) if name == sta_ai::SKIRMISH_HARD => SlotKind::AiHard,
            _ => SlotKind::AiNormal,
        }
    }

    /// The number a script reads.
    pub(crate) fn number(self) -> i64 {
        match self {
            SlotKind::None => 0,
            SlotKind::Human => 1,
            SlotKind::AiEasy => 3,
            SlotKind::AiNormal => 4,
            SlotKind::AiHard => 5,
        }
    }
}

/// Every seat's kind in `setup`: the level its start location on the map fixes, which the engine
/// writes over the lobby's (read from the executable, static), else the lobby's. A person's seat
/// stays one. For [`MissionConfig::slot_kinds`].
pub fn slot_kinds(setup: &sta_sim::setup::GameSetup) -> Vec<(PlayerId, SlotKind)> {
    use sta_content::AiDifficulty;
    setup.players.iter().map(|p| {
        let fixed = setup.map.start_levels.iter().find(|(slot, _)| *slot == p.id.0).map(|(_, level)| match level {
            AiDifficulty::Easy => SlotKind::AiEasy,
            AiDifficulty::Medium => SlotKind::AiNormal,
            AiDifficulty::Hard => SlotKind::AiHard,
        });
        let lobby = SlotKind::of(&p.control);
        (p.id, if lobby == SlotKind::Human { lobby } else { fixed.unwrap_or(lobby) })
    }).collect()
}

/// An objective's progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectiveState {
    Active,
    Complete,
    Failed,
}

/// One objective a script added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Objective {
    pub id: u32,
    pub title: String,
    pub description: String,
    pub state: ObjectiveState,
}

/// File-backed briefing metadata, kept separate from the individual goals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectiveBriefing {
    pub file: String,
    pub title: String,
    pub text: String,
    pub notes: String,
}

/// What the mission started that the client has not yet reported finished
/// (`A2.IsAudioMessageDone`, `A2.IsMoviePlaying`).
#[derive(Default)]
pub(crate) struct Playback {
    pub sounds: std::collections::BTreeSet<u32>,
    pub movie: bool,
}

/// What a script has asked of the objectives display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObjectivesRequest {
    /// How many show or hide calls the script has made.
    pub calls: u64,
    /// Whether the last of them asked to show the display.
    pub show: bool,
}

pub(crate) type MissionReader = Arc<Mutex<dyn Fn(&str) -> Option<Vec<u8>> + Send>>;

/// Script-visible state; see the module docs.
pub(crate) struct Ctx {
    pub seat: PlayerId,
    pub player_numbering: PlayerNumbering,
    pub legacy_bridge_movies: bool,
    pub seed: u64,
    pub save_enabled: bool,
    pub chat_disabled: bool,
    pub content: Option<Arc<ContentDb>>,
    pub labels: BTreeMap<EntityId, String>,
    pub region_labels: Vec<sta_content::RegionLabel>,
    pub regions: Vec<sta_content::Region>,
    pub paths: Vec<(String, Vec<[f32; 3]>)>,
    pub looped_paths: Vec<String>,
    pub map_bounds: Option<(sta_core::Vec3, sta_core::Vec3)>,
    pub view: WorldView,
    pub events: Vec<SimEvent>,
    pub commands: Vec<Command>,
    seq: BTreeMap<PlayerId, u32>,
    pub spawns: spawn::SpawnStore,
    edit_feedback: edit_feedback::Store,
    pub camera: camera_intent::Store,
    pub text_input: text_input::Store,
    /// Overlay ids, `print` lines and the team text the script wrote (`script_text`).
    pub script_text: script_text::Store,
    pub objectives: Vec<Objective>,
    pub next_objective_id: u32,
    pub objective_briefing: Option<ObjectiveBriefing>,
    pub reader: Option<MissionReader>,
    pub objectives_visible: bool,
    /// The script's show and hide calls (`MissionRuntime::objectives_request`); never reset.
    pub objectives_request: ObjectivesRequest,
    pub relations: BTreeMap<(PlayerId, PlayerId), Relation>,
    pub monitors: Vec<MonitorState>,
    pub conditions: condition_monitor::Store,
    pub next_monitor: u64,
    pub timers: timer::TimerStore,
    pub finished: bool,
    pub log: Vec<String>,
    /// Orders and names the API accepted but could not carry out, by name.
    pub unsupported: BTreeMap<String, u32>,
    /// Path names a call looked up that the map does not have, or points out of range
    /// (LUA-18): the engine does nothing, so these are not `unsupported`; kept so a typo
    /// or a partial map fill stays visible in readiness and playthrough output.
    pub absent_paths: BTreeMap<String, u32>,
    /// What the script asked of the AI (plan loads and the enable switches), in call order; the
    /// host takes them ([`crate::MissionRuntime::take_ai_requests`]).
    pub ai_requests: Vec<sta_ai::AiRequest>,
    /// The host's AI hub, read by `IsAITeam` / `IsEnabled` ([`crate::MissionRuntime::attach_ai_hub`]).
    pub ai_hub: Option<sta_ai::MissionAiHub>,
    /// The script's pending mission end (`SucceedMission` / `FailMission`).
    pub mission_end: Option<MissionEnd>,
    /// Latched once the end has happened.
    pub ended: Option<bool>,
    /// Why the latched end is a held-back win ([`crate::runtime::MissionEndState::HeldWin`]).
    pub held_win: Option<String>,
    /// Set only when the host accepts an explicit forced mission end.
    pub(crate) mission_end_forced: bool,
    /// Every object id the view has shown, so a handle that never existed can
    /// be told from one that died.
    pub seen: BTreeSet<EntityId>,
    /// Ids that first appeared in the latest view (a spawn of the previous tick). A script
    /// read does not count one as seen through another team's sensors yet ([`Ctx::sees`]).
    /// Empty until the first `think` only when `MissionConfig::view` is set (the launch path
    /// sets it), so the starting world is seen as it stands; without it every unit is new on
    /// the first `think`.
    pub fresh: BTreeSet<EntityId>,
    /// Which answers may rest on a gap ([`taint`]).
    pub taint: taint::Taint,
    /// Map labels the load did not create (LUA-25).
    pub label_gaps: label_gap::LabelGaps,
    pub ai_requests_taken: usize,
    pub playback: Playback,
    /// Presentation requests a script made with a start delay (a fade's `delay`), by the view
    /// tick they are due: queued as `Edit::Present` at the first update on or after it (LUA-17).
    pub delayed: Vec<(u64, sta_sim::present::Presentation)>,
    /// The cineractive shots the script placed (UI-36), fed from every presentation request.
    pub cine: crate::cineractive::Cineractive,
    /// The start-value edits queued at load, still to be shown in the view of the first think.
    pub start_view: Vec<Edit>,
    /// The mission objects `MMM.register` holds, by registration id: `Cineractive.active = true`
    /// calls their `cineractiveBegin`.
    pub mission_objects: Vec<(u64, mlua::Table)>,
    /// MMM entity hooks (`entity:hook`), see [`entity_hook`].
    pub(crate) entity_hooks: entity_hook::Store,
    /// Names a Roots script gave seats (`Player.name = s`); a seat not listed reads its default.
    pub player_names: BTreeMap<PlayerId, String>,
    /// Each seat's lobby kind ([`MissionConfig::slot_kinds`]).
    pub slot_kinds: Vec<(PlayerId, SlotKind)>,
    /// What MMM's `Game` switches were last set to: `[allowWarp, ferengiCanSteal, ferengiCanTrade]`
    /// (all on until a script turns one off).
    pub game_switches: [bool; 3],
    /// The last game-speed setting this script wrote (`Game.gameSpeed = n`): the loader reads
    /// back the stored setting at once, before the sim has applied the command (delay turns).
    /// Rebuilt with the rest of the context when a save replays the mission trace.
    pub game_speed_written: Option<u16>,
    /// Roots loader fields the view does not show, and `Game.updateTime` ([`roots_fields`]).
    pub(crate) roots: roots_fields::Store,
    /// What Roots scripts wrote to `accel` and `alpha` ([`roots_objects`]).
    pub(crate) motion: roots_objects::Store,
    /// Which unit replaced which, for `GetReplacementChild` (Fleet Operations hook profiles).
    pub(crate) replacements: a2::Replacements,
    /// The shared references of the script's unit handles ([`entity_ref::UnitRefs`]).
    /// In a cell: a handle is made while the context is read.
    pub(crate) unit_refs: RefCell<entity_ref::UnitRefs>,
    /// The events of the ticks since the loader's last update pass: entity hooks, event monitors
    /// and text input read them at the next pass (`Game.updateTime`).
    pub(crate) pass_events: Vec<SimEvent>,
    /// The ground each seat sees and has seen, for `Map:getVisibility` ([`script_sight`]).
    pub(crate) sight: script_sight::Store,
    /// What scripts wrote on handles of the map's nebulae ([`map_nebula`]).
    pub(crate) map_nebulae: map_nebula::Store,
    /// The background calls that still count: the last that named a starfield ODF, then a later one that
    /// named the model alone ([`Ctx::note_starfield`]).
    pub(crate) starfield: Vec<sta_sim::present::Presentation>,
}

/// A requested mission end: `SucceedMission(seconds, text)` /
/// `FailMission(seconds, text)`.
#[derive(Debug, Clone, PartialEq)]
pub struct MissionEnd {
    /// Mission time (seconds) the end waits for; it happens once time is past it.
    pub time: f64,
    pub failed: bool,
    /// Why the end cannot be taken as the mission's own decision.
    pub blocked: Option<String>,
    /// The tick of the view the call was made on.
    pub call_tick: u64,
    /// The end that stood before the calls of `call_tick` (a call overwrites the one before it). A
    /// rule that fires every tick calls again and again with the time of that tick, so a time
    /// "not yet past" would never pass: the check is made against the end that stood when the
    /// tick began, as the original's tick does (it checks before the rules run; read from the
    /// executable, static; #1435).
    pub standing: Option<Box<MissionEnd>>,
    /// `time` is on the game clock, which stands still while a script has the world paused (Armada
    /// I: its end calls compare with `GetTime`, read from the executable, static), not on the tick.
    pub on_clock: bool,
}

impl MissionEnd {
    /// The end a call at `call_tick` leaves, over the `old` one.
    pub fn called(old: Option<MissionEnd>, time: f64, failed: bool, blocked: Option<String>, call_tick: u64) -> MissionEnd {
        let standing = match old {
            None => None,
            Some(o) if o.call_tick < call_tick => Some(Box::new(MissionEnd { standing: None, ..o })),
            Some(o) => o.standing,
        };
        MissionEnd { time, failed, blocked, call_tick, standing, on_clock: false }
    }

    /// The end that counts at `tick`: the call itself, or, when it was made at `tick` or later and replaced an end
    /// from an earlier tick, that earlier one.
    pub fn at(&self, tick: u64) -> &MissionEnd {
        match &self.standing {
            Some(s) if self.call_tick >= tick => s.at(tick),
            _ => self,
        }
    }
}

pub(crate) type Shared = Rc<RefCell<Ctx>>;

impl Ctx {
    pub fn new(cfg: MissionConfig, seed: u64) -> Ctx {
        let view = cfg.view.unwrap_or_default();
        let seen = view.units.iter().map(|u| u.id).collect();
        Ctx {
            seat: cfg.seat.unwrap_or(PlayerId(0)),
            player_numbering: cfg.player_numbering,
            legacy_bridge_movies: cfg.legacy_bridge_movies,
            seed,
            content: cfg.content,
            labels: cfg.labels,
            region_labels: cfg.region_labels,
            regions: cfg.regions,
            paths: cfg.paths,
            looped_paths: cfg.looped_paths,
            map_bounds: cfg.map_bounds,
            label_gaps: label_gap::LabelGaps::default(),
            view,
            events: Vec::new(),
            commands: Vec::new(),
            seq: BTreeMap::new(),
            save_enabled: true,
            chat_disabled: false,
            spawns: spawn::SpawnStore::default(),
            edit_feedback: edit_feedback::Store::default(),
            camera: camera_intent::Store::default(),
            text_input: text_input::Store::default(),
            script_text: script_text::Store::default(),
            objectives: Vec::new(),
            next_objective_id: 0,
            objective_briefing: None,
            reader: None,
            objectives_visible: true,
            objectives_request: ObjectivesRequest::default(),
            relations: BTreeMap::new(),
            monitors: Vec::new(),
            conditions: condition_monitor::Store::default(),
            next_monitor: 0,
            timers: timer::TimerStore::default(),
            finished: false,
            log: Vec::new(),
            unsupported: BTreeMap::new(),
            absent_paths: BTreeMap::new(),
            ai_requests: Vec::new(),
            ai_hub: None,
            mission_end: None,
            ended: None,
            held_win: None,
            mission_end_forced: false,
            seen,
            fresh: BTreeSet::new(),
            taint: taint::Taint::default(),
            ai_requests_taken: 0,
            playback: Playback::default(),
            delayed: Vec::new(),
            cine: crate::cineractive::Cineractive::default(),
            start_view: Vec::new(),
            mission_objects: Vec::new(),
            entity_hooks: entity_hook::Store::default(),
            player_names: BTreeMap::new(),
            slot_kinds: cfg.slot_kinds,
            game_switches: [true; 3],
            game_speed_written: None,
            roots: roots_fields::Store::default(),
            motion: roots_objects::Store::default(),
            replacements: a2::Replacements::default(),
            unit_refs: RefCell::default(),
            pass_events: Vec::new(),
            sight: script_sight::Store::default(),
            map_nebulae: map_nebula::Store::default(),
            starfield: Vec::new(),
        }
    }

    pub fn unit(&self, id: EntityId) -> Option<&UnitView> {
        self.view.unit(id)
    }

    /// Whether the game runs the Fleet Operations hook, whose loader has calls and rules of its own.
    pub(crate) fn has_loader_hook(&self) -> bool {
        self.content.as_ref().is_some_and(|db| db.profile().has_fo_hook())
    }

    /// Whether the map's nebula `index` is still there for a script: not removed in the view and no
    /// removal of it queued this tick (#1485).
    pub fn region_present(&self, index: u32) -> bool {
        let removed = self.view.region_rows.binary_search_by_key(&index, |r| r.0).is_ok_and(|i| self.view.region_rows[i].1.removed);
        let queued = self.commands.iter().any(|c| matches!(c.kind, CommandKind::Edit(Edit::Region(sta_sim::command::RegionEdit::Remove(i))) if i == index));
        !removed && !queued
    }

    /// Alive: in the view and not dying.
    pub fn alive(&self, id: EntityId) -> Option<&UnitView> {
        self.unit(id).filter(|u| !u.flags.contains(UnitFlags::DYING))
    }

    pub fn def(&self, u: &UnitView) -> Option<&UnitDef> {
        self.content.as_ref()?.unit(u.def)
    }

    pub fn odf_name(&self, u: &UnitView) -> String {
        self.content.as_ref().and_then(|c| c.name(u.def)).unwrap_or_default().to_owned()
    }

    /// Where a script sees `id`: the point of its latest queued `SetPosition`
    /// this tick, else the view's position (the engine moves the object at the
    /// call, so a `PointAt` right after a `SetPosition` aims from the new place).
    pub fn placed(&self, id: EntityId, view_pos: Vec3) -> Vec3 {
        self.commands
            .iter()
            .rev()
            .find_map(|c| match &c.kind {
                CommandKind::Edit(Edit::Position(who, to)) if *who == id => Some(*to),
                _ => None,
            })
            .unwrap_or(view_pos)
    }

    /// The session's game-speed setting as a script reads it: the last one this script wrote,
    /// else the sim's, else the profile's default setting.
    pub fn game_speed(&self) -> i64 {
        if let Some(setting) = self.game_speed_written.or(self.view.attrs.game_speed) {
            return i64::from(setting);
        }
        let profile = self.content.as_ref().map_or(sta_content::Profile::default(), |db| db.profile());
        let rules = self.content.as_ref().map(|db| db.rules().game_speed(profile));
        rules.unwrap_or_else(sta_content::GameSpeed::compiled).default_setting
    }

    pub fn try_push(&mut self, player: PlayerId, kind: CommandKind) -> Result<u32, &'static str> {
        let seq = self.seq.get(&player).copied().unwrap_or(0)
            .checked_add(1).ok_or("command sequence exhausted")?;
        self.seq.insert(player, seq);
        // An order in a player seat's name goes in marked as the script's, so the sim's order
        // report (`SimEvent::Ordered::by_script`) tells it from the seat's player's own: a script
        // fleet's member stays in its fleet on the script's move (B1b).
        let kind = match kind {
            CommandKind::Order(o) if player.is_player() => CommandKind::ScriptOrder(o),
            kind => kind,
        };
        if let CommandKind::Edit(Edit::Present(p)) = &kind {
            self.cine.observe(p, self.view.tick, &self.paths);
            self.note_starfield(p);
        }
        self.commands.push(Command { player, seq, kind });
        Ok(seq)
    }

    /// Queue `p` to be presented `seconds` after the current view tick ([`Ctx::delayed`]).
    pub fn present_later(&mut self, seconds: f64, p: sta_sim::present::Presentation) {
        let due = self.view.tick + (seconds.max(0.0) * f64::from(sta_core::TICK_HZ)).round() as u64;
        self.delayed.push((due, p));
    }

    /// Keep a script's choice of background and stars, which the original saves (read from the executable,
    /// static): the client asks for it when a loaded match begins, as no presentation repeats it.
    fn note_starfield(&mut self, p: &sta_sim::present::Presentation) {
        let sta_sim::present::Presentation::Call { name, args } = p else { return };
        match name.as_str() {
            "A2.Starfield_Load_New_Background_Geometry" => self.starfield.clear(),
            "A2.Starfield_Load_Background_Geometry" => self.starfield.retain(|kept| {
                matches!(kept, sta_sim::present::Presentation::Call { args: a, .. } if a.len() > args.len())
            }),
            _ => return,
        }
        self.starfield.push(p.clone());
    }

    /// Queue the delayed presentations that are due at the current view tick, in request order.
    pub fn flush_delayed(&mut self) {
        if self.finished {
            self.delayed.clear();
            return;
        }
        let now = self.view.tick;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.delayed).into_iter().partition(|(t, _)| *t <= now);
        self.delayed = later;
        for (_, p) in due {
            self.push(PlayerId::SCRIPT, CommandKind::Edit(Edit::Present(p)));
        }
    }

    /// The script shows or hides the objectives display.
    pub fn show_objectives(&mut self, show: bool) {
        self.objectives_visible = show;
        self.objectives_request = ObjectivesRequest { calls: self.objectives_request.calls + 1, show };
    }

    pub fn push(&mut self, player: PlayerId, kind: CommandKind) {
        if let Err(reason) = self.try_push(player, kind) {
            self.unsupported(reason);
        }
    }

    pub fn edit(&mut self, e: Edit) {
        self.push(PlayerId::SCRIPT, CommandKind::Edit(e));
    }

    /// An order from the unit's owner; false (and counted) if it has none.
    pub fn order(&mut self, id: EntityId, make: impl FnOnce(Vec<EntityId>) -> Order) -> bool {
        let Some(owner) = self.unit(id).map(|u| u.owner).filter(|o| o.is_player()) else {
            self.unsupported("order: no owner");
            return false;
        };
        // A script is the authority over its own seats: the sim rejects every command of an
        // eliminated seat (the skirmish rule: no craft or station left), but a mission builds
        // more ships for such a seat and orders them. Those orders go in as the script's own,
        // which may order any unit. Nothing changes for a seat that is still in the game.
        let eliminated = self.view.players.iter().any(|p| p.id == owner && p.eliminated);
        let from = if eliminated { PlayerId::SCRIPT } else { owner };
        match self.try_push(from, CommandKind::Order(make(vec![id]))) {
            Ok(_) => true,
            Err(reason) => { self.unsupported(reason); false }
        }
    }

    /// An uncounted note: a path lookup found nothing (`absent path 'x' (A2.Goto)`).
    pub fn note_absent_path(&mut self, what: String) {
        let n = self.absent_paths.entry(what).or_default();
        *n = n.saturating_add(1);
    }

    pub fn unsupported(&mut self, what: &str) {
        *self.unsupported.entry(what.to_owned()).or_default() += 1;
    }

    /// Whether seat `owner`'s units are in `viewer`'s sight without a sensor pass: its own and
    /// its mutual confirmed allies' (the sim's sensor sharing, `sta_sim::sensors`).
    fn shares_sight(&self, viewer: PlayerId, owner: PlayerId) -> bool {
        viewer == owner
            || (self.relation(viewer, owner) == Relation::Ally && self.relation(owner, viewer) == Relation::Ally)
    }

    /// Whether `viewer` sees `id` as a script reads it: `WorldView::visible_to`, except that a
    /// unit of a seat that does not share sight with `viewer` is left out in the tick after it
    /// first appeared (sensors have not scanned it yet). STA64's own one-tick rule, not measured
    /// in the original. This is the allied view; the script sight queries of both games read
    /// [`Ctx::scanned_ids`].
    pub fn sees(&self, viewer: PlayerId, id: EntityId) -> bool {
        self.view
            .visible_to(viewer)
            .iter()
            .any(|u| u.id == id && (!self.fresh.contains(&id) || self.shares_sight(viewer, u.owner)))
    }

    /// The units `viewer`'s own scan holds as a script sight query reads them (both games),
    /// ascending id: `WorldView::scanned_by`, so a confirmed ally's sight does not count (read
    /// from the executable, static). Another seat's unit is left out in the tick after it first
    /// appeared, as in [`Ctx::sees`].
    pub fn scanned_ids(&self, viewer: PlayerId) -> BTreeSet<EntityId> {
        self.view
            .scanned_by(viewer)
            .into_iter()
            .filter(|u| !self.fresh.contains(&u.id) || viewer == u.owner)
            .map(|u| u.id)
            .collect()
    }

    /// Whether `viewer`'s own scan holds `id` (see [`Ctx::scanned_ids`]).
    pub fn scans(&self, viewer: PlayerId, id: EntityId) -> bool {
        self.view
            .scanned_by(viewer)
            .iter()
            .any(|u| u.id == id && (!self.fresh.contains(&id) || viewer == u.owner))
    }

    /// How `from` stands toward `to`: script override, else the view.
    pub fn relation(&self, from: PlayerId, to: PlayerId) -> Relation {
        if from == to {
            return Relation::Ally;
        }
        if let Some(r) = self.relations.get(&(from, to)) {
            return *r;
        }
        self.view
            .player(from)
            .and_then(|p| p.relations.iter().find(|(o, _)| *o == to).map(|(_, r)| *r))
            .unwrap_or(Relation::Neutral)
    }
}

impl Ctx {
    /// A dead-handle answer is about to be given for `id` (LUA-21). A `BuildObject` token
    /// that has no object yet (pending or failed; the original's handle is usable at once)
    /// keeps raising as before, so the gap is tainted; any other handle is noted as a
    /// condition query: tainted when an earlier failed call named it or it never existed
    /// because of a gap, clean when it was alive and is destroyed.
    pub fn dead_handle(&self, api: &str, call: &'static str, id: EntityId) -> mlua::Result<()> {
        if id.0 >= PENDING_TOKEN_BASE {
            return Err(mlua::Error::runtime(format!("{api}.{call}: object {} is not alive", id.0)));
        }
        self.note_query(id, call);
        Ok(())
    }
}

/// First value of a `BuildObject` token (both tables); real entity ids stay far below it.
pub(crate) const PENDING_TOKEN_BASE: u32 = 0x4000_0000;

/// `GetLocation(path, index)` on a path the map does not have, or a point it
/// does not have: the engine returns a fixed default vector (LUA-18), the same
/// global the dead-handle `GetLocation(object)` returns, which only the start-up
/// initialiser writes: the zero vector (read from the executable, static).
pub(crate) const ABSENT_PATH_LOCATION: (f64, f64, f64) = (0.0, 0.0, 0.0);

/// Dead-handle answers (LUA-21). The engine's object guard (handle to object,
/// null when absent, then a type bit and the dying byte) makes these calls return
/// a constant for a handle that names nothing live: 0, a stale or removed
/// object and a dying object. (A `BuildObject` token whose object STA64 has not
/// spawned yet is absent in the engine's sense too, but the original's handle is
/// usable at once, so the constant would be wrong: such a token keeps raising,
/// see [`Ctx::dead_handle`].) The constants are the float literals the executable returns, Armada I and II alike
/// (read from the executable, static; not measured; which object kinds pass the
/// guard is not established, so a live station, planet or mine answers as before).
/// `GetDistance` (both objects, or the object of the path form in Armada I).
pub(crate) const ABSENT_DISTANCE: f64 = 1.000_000_015_047_466_2e30;
/// `GetRealShieldPercent`.
pub(crate) const ABSENT_SHIELD_PERCENT: f64 = -33.0;
/// `GetCrew`, and `GetCurrentHealth` / `GetMaxHealth` (Armada II).
pub(crate) const ABSENT_AMOUNT: f64 = -1.0;

pub(crate) fn pos_f64(v: Vec3) -> (f64, f64, f64) {
    (v.x.to_f32() as f64, v.y.to_f32() as f64, v.z.to_f32() as f64)
}

pub(crate) fn to_vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x: Fixed::from_f64(x), y: Fixed::from_f64(y), z: Fixed::from_f64(z) }
}

pub(crate) fn dist(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)).sqrt()
}

/// The distance in the ground plane (x and z; height ignored), as the executables'
/// `GetDistance` measures it in Armada I and II (read from the executable, static).
pub(crate) fn ground_dist(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.2 - b.2).powi(2)).sqrt()
}

/// A point from a `Vector`-like table or an entity handle.
pub(crate) fn point_of(ctx: &Shared, v: &Value) -> Option<(f64, f64, f64)> {
    match v {
        // Callers must not hold a context borrow while table lookups can
        // invoke Lua __index. Entity lookup below borrows only for Rust reads.
        Value::Table(t) => Some((t.get("x").ok()?, t.get("y").unwrap_or(0.0), t.get("z").ok()?)),
        Value::UserData(u) => {
            let e = u.borrow::<entity::Entity>().ok()?;
            let ctx = ctx.borrow();
            e.key.id().and_then(|id| ctx.unit(id)).or_else(|| e.key.hint()).map(|u| pos_f64(u.pos))
        }
        _ => None,
    }
}


pub(crate) const ORDERS: &[&str] = &[
    "AnchoredAttack", "Attack", "Build", "BuyResource", "CancelBuild", "CancelBuildQueueItem", "Colonize", "Decommision",
    "Default", "Defend", "EndTrade", "Follow", "FormFormation", "Formation", "GetSuperRepair", "GiveResource", "Go", "GoRally",
    "GoSingle", "GoWarp", "GoWarpSingle", "GreenAlert", "Guard", "Mine", "MoveHigh", "MoveLow", "MoveMedium", "None", "Patrol",
    "Queue", "Recrew", "RecycleDilithium", "RecycleMetal", "RedAlert", "Repair", "RepairOther", "Scout", "SearchAndDestroy",
    "Select", "SellResource", "SetAttackMode", "SetFormation", "SetFormationOrientation", "SetRallyPoint", "SpecialAttack",
    "SpecialWeaponHigh", "SpecialWeaponMedium", "SpecialWeaponNone", "StartTrade", "Stop", "Trading", "Transport",
    "TransportAttack", "TransportSpecial", "WeaponQueue", "Wormhole", "YellowAlert",
];

/// MMM's `SlotType.*` constants, the numbers `Player.slotType` answers ([`SlotKind`]).
const SLOT_TYPES: [(&str, i64); 7] =
    [("None", 0), ("Human", 1), ("Observer", 2), ("AI_Easy", 3), ("AI_Normal", 4), ("AI_Hard", 5), ("AI_Neural", 6)];

/// MMM's `Vector` (the loader's 3-vector class, `mmm_loader.dll`, read from its source and binary,
/// static): `Vector()` is the zero vector; `+` and `-` take two vectors, `*` and `/` a vector and a
/// number (in that order), and `Vector * Matrix` transforms by the transposed matrix; any other
/// operand raises, as the loader's operator dispatch does (`Vector * Vector` too). `length` and
/// `lengthSquared` are properties; `dot`, `cross`, `normalize` and `lerp` are methods. `cross`
/// keeps the loader's x component, `y*o.y - z*o.y` (the Roots binary has the same code);
/// `normalize` of the zero vector gives NaN components; `lerp(o, t)` answers a copy of the vector
/// for `t <= 0` and of `o` for `t >= 1`. `==`, unary `-` and `tostring` are STA64's own (the
/// loader has none of them). The loader works in single precision; these are Lua numbers.
const VECTOR: &str = r#"
local V = {}
local methods = {}
local function new(x, y, z) return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, V) end
local function isvec(v) return getmetatable(v) == V end
local function lsq(v) return v.x * v.x + v.y * v.y + v.z * v.z end
local properties = { length = function(v) return math.sqrt(lsq(v)) end, lengthSquared = lsq }
V.__index = function(v, k)
  local p = properties[k]
  if p then return p(v) end
  return methods[k]
end
local function operands(op, a, b) error("Vector: no operator " .. op .. " for " .. type(a) .. " and " .. type(b), 3) end
V.__add = function(a, b)
  if not (isvec(a) and isvec(b)) then operands("+", a, b) end
  return new(a.x + b.x, a.y + b.y, a.z + b.z)
end
V.__sub = function(a, b)
  if not (isvec(a) and isvec(b)) then operands("-", a, b) end
  return new(a.x - b.x, a.y - b.y, a.z - b.z)
end
V.__mul = function(a, b)
  if isvec(a) and type(b) == "number" then return new(a.x * b, a.y * b, a.z * b) end
  if isvec(a) and type(b) == "table" and type(b.m) == "table" and type(b.transpose) == "function" then
    return b:transpose() * a
  end
  operands("*", a, b)
end
V.__div = function(a, b)
  if not (isvec(a) and type(b) == "number") then operands("/", a, b) end
  return new(a.x / b, a.y / b, a.z / b)
end
V.__unm = function(a) return new(-a.x, -a.y, -a.z) end
V.__eq = function(a, b) return a.x == b.x and a.y == b.y and a.z == b.z end
V.__tostring = function(a) return "(" .. a.x .. ", " .. a.y .. ", " .. a.z .. ")" end
function methods.dot(a, o) return a.x * o.x + a.y * o.y + a.z * o.z end
function methods.cross(a, o) return new(a.y * o.y - a.z * o.y, a.z * o.x - a.x * o.z, a.x * o.y - a.y * o.x) end
function methods.normalize(a) return a * (1 / a.length) end
function methods.lerp(a, o, t)
  if t <= 0 then return new(a.x, a.y, a.z) end
  if t >= 1 then return new(o.x, o.y, o.z) end
  return new(a.x + (o.x - a.x) * t, a.y + (o.y - a.y) * t, a.z + (o.z - a.z) * t)
end
Vector = setmetatable({}, { __call = function(_, x, y, z) return new(x, y, z) end, __index = methods })
return new
"#;

/// MMM's `Color` (the loader's colour class, `mmm_loader.dll`, static): three numbers `r`, `g`,
/// `b`, no alpha and no clamping. `Color()` is black, `Color(r, g, b)` keeps the values as
/// given, `Color(u)` unpacks `0xRRGGBB` (each byte / 255, higher bits ignored). `+` and `-` work
/// per channel, `*` and `/` by a number; `Color.lerp(a, b, t)`; `tostring` is `r,g,b`. The calls
/// that take a colour read `r`, `g` and `b` (`Player.color`, `UI:addMessage`, `UI:addMinimapMark`).
const COLOR: &str = r#"
local C = {}
C.__index = C
local function new(r, g, b) return setmetatable({ r = r, g = g, b = b }, C) end
local function num(x) return type(x) == "number" end
C.__eq = function(a, b) return a.r == b.r and a.g == b.g and a.b == b.b end
C.__tostring = function(c) return string.format("%g,%g,%g", c.r, c.g, c.b) end
C.__add = function(a, b) return new(a.r + b.r, a.g + b.g, a.b + b.b) end
C.__sub = function(a, b) return new(a.r - b.r, a.g - b.g, a.b - b.b) end
C.__mul = function(a, b)
  if num(a) then a, b = b, a end
  if not num(b) then error("Color can be multiplied by a number only", 2) end
  return new(a.r * b, a.g * b, a.b * b)
end
C.__div = function(a, b)
  if not num(b) then error("Color can be divided by a number only", 2) end
  return new(a.r / b, a.g / b, a.b / b)
end
function C.lerp(a, b, t) return new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t) end
Color = setmetatable({ lerp = C.lerp }, { __index = C, __call = function(_, r, g, b, extra)
  if r == nil and g == nil and b == nil then return new(0, 0, 0) end
  if g == nil and b == nil and extra == nil and math.tointeger(r) then
    local u = math.tointeger(r) & 0xFFFFFF
    return new(((u >> 16) & 0xFF) / 255, ((u >> 8) & 0xFF) / 255, (u & 0xFF) / 255)
  end
  if not num(r) or not num(g) or not num(b) or extra ~= nil then
    error("Color takes (), (r, g, b) or one packed 0xRRGGBB number", 2)
  end
  return new(r, g, b)
end })
"#;

/// MMM's `Matrix` (the loader's 4x4 matrix class, `mmm_loader.dll`, static): `Matrix()` is the
/// identity; `rotationX/Y/Z(angle)`, `rotation(x, y, z | Vector)` (X then Y then Z),
/// `translation(...)` and `scaling(...)` build one; `m * n` multiplies, `m * Vector` transforms a
/// point (row vector, `w = 1`, divided by the result's `w`); `get(row, column)` and `set(row,
/// column, value)` count from 1 and ignore an index outside 1..4; `transpose()`. The loader works
/// in single precision; these are Lua numbers.
const MATRIX: &str = r#"
local M = {}
M.__index = M
local function identity()
  return setmetatable({ m = { {1,0,0,0}, {0,1,0,0}, {0,0,1,0}, {0,0,0,1} } }, M)
end
local function vec(v) return v.x or 0, v.y or 0, v.z or 0 end
M.__mul = function(a, b)
  if getmetatable(b) == M then
    local r = identity()
    for i = 1, 4 do for j = 1, 4 do
      local s = 0
      for k = 1, 4 do s = s + a.m[i][k] * b.m[k][j] end
      r.m[i][j] = s
    end end
    return r
  end
  if type(b) ~= "table" then error("Matrix can be multiplied by a Matrix or a Vector only", 2) end
  local v = { vec(b) }
  v[4] = 1
  local n = { 0, 0, 0, 0 }
  for i = 1, 4 do for j = 1, 4 do n[i] = n[i] + a.m[j][i] * v[j] end end
  return Vector(n[1] / n[4], n[2] / n[4], n[3] / n[4])
end
function M:transpose()
  local r = identity()
  for i = 1, 4 do for j = 1, 4 do r.m[i][j] = self.m[j][i] end end
  return r
end
local function index(i) return math.type(i) == "integer" and i >= 1 and i <= 4 or (type(i) == "number" and i % 1 == 0 and i >= 1 and i <= 4) end
function M:get(row, column)
  if index(row) and index(column) then return self.m[math.tointeger(row)][math.tointeger(column)] end
  return 0
end
function M:set(row, column, value)
  if index(row) and index(column) then self.m[math.tointeger(row)][math.tointeger(column)] = value end
end
local function rotation(a, b, c, d)
  return function(angle)
    local r, co, si = identity(), math.cos(angle), math.sin(angle)
    r.m[a][a], r.m[a][b], r.m[b][a], r.m[b][b] = co, c * si, d * si, co
    return r
  end
end
local rotationX, rotationY, rotationZ = rotation(2, 3, 1, -1), rotation(1, 3, -1, 1), rotation(1, 2, 1, -1)
local function three(x, y, z)
  if type(x) == "table" then return vec(x) end
  return x, y, z
end
Matrix = setmetatable({
  rotationX = rotationX, rotationY = rotationY, rotationZ = rotationZ,
  rotation = function(x, y, z)
    x, y, z = three(x, y, z)
    return rotationX(x) * rotationY(y) * rotationZ(z)
  end,
  translation = function(x, y, z)
    x, y, z = three(x, y, z)
    local r = identity()
    r.m[4][1], r.m[4][2], r.m[4][3] = x, y, z
    return r
  end,
  scaling = function(x, y, z)
    if type(x) == "number" and y == nil then y, z = x, x end
    x, y, z = three(x, y, z)
    local r = identity()
    r.m[1][1], r.m[2][2], r.m[3][3] = x, y, z
    return r
  end,
}, { __call = function() return identity() end })
"#;

fn enum_table(lua: &Lua, names: &[&str]) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    for n in names {
        t.set(*n, *n)?;
    }
    Ok(t)
}

/// A fresh `Vector` table (from the Lua prelude's constructor).
pub(crate) fn vector(lua: &Lua, p: (f64, f64, f64)) -> mlua::Result<mlua::Table> {
    let new: mlua::Function = lua.globals().raw_get("__vector")?;
    new.call(p)
}

/// What an unknown field of a bound object returns: a permissive stub.
/// The hook argument of a callback. Installed MMM scripts read the value given
/// to `:hook` as `hook.argument` (and `hook.id`): `Timer Tutorial.lua`
/// (timers), `Premonitions_Buildup.lua` (condition monitors) and
/// `TextInput Tutorial.lua` (text input). When
/// the value is a table its fields stay reachable on the hook object too, so
/// callers written against the plain-value shape keep working.
pub(crate) fn hook_object(lua: &Lua, id: &str, value: Value) -> mlua::Result<mlua::Table> {
    let hook = lua.create_table()?;
    hook.raw_set("id", id)?;
    if let Value::Table(t) = &value {
        let meta = lua.create_table()?;
        meta.raw_set("__index", t.clone())?;
        hook.set_metatable(Some(meta))?;
    }
    hook.raw_set("argument", value)?;
    Ok(hook)
}

/// A hook object like [`hook_object`] whose `field` reads and writes the live hook (`hookType`,
/// `pattern`): the loader's hook objects are the hooks themselves, so a write changes the hook.
pub(crate) fn live_hook_object(
    lua: &Lua,
    id: &str,
    argument: Value,
    field: &'static str,
    get: impl Fn(&Lua) -> mlua::Result<Value> + 'static,
    set: impl Fn(&Lua, Value) -> mlua::Result<()> + 'static,
) -> mlua::Result<mlua::Table> {
    let hook = lua.create_table()?;
    hook.raw_set("id", id)?;
    hook.raw_set("argument", argument.clone())?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.create_function(move |lua, (_, key): (Value, Value)| {
        if matches!(&key, Value::String(k) if k.as_bytes() == field.as_bytes()) {
            return get(lua);
        }
        match &argument {
            Value::Table(t) => t.get(key),
            _ => Ok(Value::Nil),
        }
    })?)?;
    meta.raw_set("__newindex", lua.create_function(move |lua, (this, key, value): (mlua::Table, Value, Value)| {
        if matches!(&key, Value::String(k) if k.as_bytes() == field.as_bytes()) {
            return set(lua, value);
        }
        this.raw_set(key, value)
    })?)?;
    hook.set_metatable(Some(meta))?;
    Ok(hook)
}

/// A hook type written to `hook.hookType`: any number, truncated as the loader's enum conversion
/// does (a type no hook kind has never fires).
pub(crate) fn hook_type_value(label: &str, value: &Value) -> mlua::Result<i64> {
    match value {
        Value::Integer(n) => Ok(*n),
        Value::Number(n) if n.is_finite() => Ok(n.trunc().clamp(i64::MIN as f64, i64::MAX as f64) as i64),
        _ => Err(mlua::Error::runtime(format!("{label} requires a hook type number"))),
    }
}

pub(crate) fn stub(lua: &Lua) -> mlua::Result<Value> {
    match lua.globals().raw_get::<Value>("__stub")? {
        Value::Function(f) => f.call(()),
        _ => Ok(Value::Nil),
    }
}

/// What an unbound member `key` of a bound object `owner` returns: the permissive stub, with
/// the lookup recorded as `stub field <owner>.<key>` (counted in
/// [`crate::runtime::MissionRuntime::unsupported`] and listed as unbound by the readiness and
/// timeline tools), so an unbound method shows up instead of doing nothing silently.
pub(crate) fn stub_member(lua: &Lua, owner: &str, key: Value) -> mlua::Result<Value> {
    match lua.globals().raw_get::<Value>("__stub")? {
        Value::Function(f) => match f.call::<Value>(owner)? {
            Value::Table(t) => t.get(key),
            other => Ok(other),
        },
        _ => Ok(Value::Nil),
    }
}

/// Bind the API into `lua`. Called after the base environment and before
/// the permissive stubs are installed.
pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let g = lua.globals();
    let new_vec: mlua::Function = lua.load(VECTOR).set_name("=vector").eval()?;
    g.raw_set("__vector", new_vec)?;
    lua.load(COLOR).set_name("=color").exec()?;
    lua.load(MATRIX).set_name("=matrix").exec()?;

    let entity_t = lua.create_table()?;
    let types = lua.create_table()?;
    for (name, number) in entity::ENTITY_TYPES {
        types.raw_set(*name, *number)?;
    }
    entity_t.set("Type", types)?;
    g.raw_set("Entity", entity_t)?;
    let orders = enum_table(lua, ORDERS)?;
    // Converted A2 ports use Move for the existing Go-to-point behavior.
    orders.set("Move", "Go")?;
    g.raw_set("Order", orders.clone())?;
    // Converted A2 missions use this namespace for the same order values.
    let game_object = lua.create_table()?;
    game_object.raw_set("Order", orders)?;
    g.raw_set("GameObject", game_object)?;
    let slot_types = lua.create_table()?;
    for (name, number) in SLOT_TYPES {
        slot_types.set(name, number)?;
    }
    g.raw_set("SlotType", slot_types)?;
    g.raw_set("Relation", enum_table(lua, &["Ally", "Enemy", "Neutral"])?)?;

    entity::install(lua, ctx)?;
    entity_hook::install(lua)?;
    craft::install(lua)?;
    player::install(lua, ctx)?;
    ignored::install(lua, ctx)?;
    race::install(lua, ctx)?;
    roots_fields::install(lua)?;
    roots_world::install(lua)?;
    roots_docks::install(lua)?;
    roots_economy::install(lua)?;
    roots_objects::install(lua, ctx)?;
    if ctx.borrow().has_loader_hook() {
        save_data::install(lua)?;
    }
    shots::install(lua, ctx)?;
    monitor::install(lua, ctx)?;
    text_input::install(lua, ctx)?;
    script_text::install(lua, ctx)?;
    timer::install(lua, ctx)?;
    a2::install(lua, ctx)?;
    a1::install(lua, ctx)?;

    let mission = lua.create_table()?;
    let c = ctx.clone();
    mission.set(
        "finish",
        lua.create_function(move |_, _: mlua::MultiValue| {
            c.borrow_mut().finished = true;
            Ok(())
        })?,
    )?;
    g.raw_set("Mission", mission)?;
    let c = ctx.clone();
    g.raw_set(
        "print",
        lua.create_function(move |_, args: mlua::Variadic<Value>| {
            let line = args.iter().map(|v| v.to_string().unwrap_or_default()).collect::<Vec<_>>().join("\t");
            {
                let mut c = c.borrow_mut();
                if c.log.len() < 1000 {
                    c.log.push(line.clone());
                }
            }
            // On Roots the loader shows it on screen too (`script_text`).
            script_text::print(&c, line)
        })?,
    )?;
    Ok(())
}
