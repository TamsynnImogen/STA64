//! The live mission runtime: a mission script as a [`Controller`].
//!
//! Where [`crate::script::dry_run`] stubs every global to see what a script
//! touches, [`MissionRuntime`] runs the script for real. Per decision D3 it
//! runs on the host like a player: each controller tick it calls the
//! callbacks the script registered and returns commands through `think`
//! (replays record those commands and never rerun the script).
//!
//! # Lua environment
//!
//! - deterministic `math.*` and `math.random` seeded with the game seed
//!   ([`crate::math::install`]);
//! - luabind's `class` and `include(name)` (resolved through the caller's
//!   reader, `missions/<name>` first);
//! - `MMM.register(callback) -> id`: the callback is called once per tick as
//!   `callback(time)` with `time` the game time in seconds (`tick / TICK_HZ`,
//!   a float). `MMM.unregister(id)` removes it. `docs/MMM_API.md` lists
//!   names only, so this signature is an assumption to revisit when a
//!   script shows otherwise;
//! - the MMM API of [`crate::api`];
//! - every other global or `MMM.*` name is a permissive stub (any index or
//!   call returns another stub), so real scripts load before their API
//!   exists. LUA-03 replaces stubs name by name.
//!
//! `MMM.register(object)` also accepts the class instances used by the
//! clean-room A2 ports. Its successful `setup(self)` runs once at the first
//! controller tick, followed by `update(self, time)` each tick. Function
//! registrations keep their original ordering and signature. As in MMM's tick,
//! a mission object's `cineractiveUpdate(self)` runs instead of `update` while
//! `Cineractive.active` is set (a converted A1/A2 object, with engine
//! variables, keeps its `update`). `cineractiveBegin(self)` and
//! `cineractiveFinish(self, forced)` are called at once, from inside each
//! `Cineractive.active = true` / `false` (as MMM does), not by this poll.
//!
//! # Error isolation
//!
//! Nothing a script does panics the sim. A load error is kept in
//! [`MissionRuntime::errors`] and leaves a runtime with whatever callbacks
//! registered before the error. A callback error is recorded (callback id
//! and tick), the other callbacks still run that tick, and the callback is
//! called again next tick. After [`MAX_CALLBACK_ERRORS`] errors in total it
//! is disabled for good so a broken script cannot flood the log.
//!
//! # Commands (LUA-03)
//!
//! The API bindings (`crate::api`) queue commands; `think` drains them into
//! `out`, and [`MissionRuntime::take_commands`] drains them directly.
//!
//! # Seam gaps
//!
//! `Controller::think` receives no `PlayerId`, so a mission cannot know
//! which seat it owns, and it sees only a [`WorldView`]: the ODF and content
//! tables scripts query are unreachable from it. [`MissionConfig`] passes
//! the seat, `Arc<ContentDb>` and map labels in at construction instead.

use mlua::{Function, Lua, MultiValue, Table, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use sta_sim::command::Command;
use sta_sim::setup::Controller;
use sta_sim::view::WorldView;
use sta_sim::{SimEvent, TICK_HZ};
use sta_vfs::Vfs;

use crate::api::{self, Ctx, MissionConfig, Objective, Shared as ApiShared};

/// A callback that has failed this many times is disabled.
pub const MAX_CALLBACK_ERRORS: u32 = 5;
/// Errors kept for inspection; later ones are dropped.
const MAX_LOGGED: usize = 100;

/// A permissive stand-in for API that does not exist yet.
const STUBS: &str = r#"
local record = ...
local kindOf, stringify = type, tostring
local function label(key)
  local kind = kindOf(key)
  if kind == "string" then return key end
  if kind == "number" then return stringify(key) end
  return "<" .. kind .. ">"
end
local function field(path, key)
  local name = path .. "." .. label(key)
  record("stub field " .. name)
  return name
end
local function mk(path)
  local t = {}
  setmetatable(t, {
    __index = function(_, key) return mk(path and field(path, key)) end,
    __call = function() return mk(path and (path .. "()")) end,
    __add = function() return 0 end, __sub = function() return 0 end,
    __mul = function() return 0 end, __div = function() return 0 end,
    __mod = function() return 0 end, __unm = function() return 0 end,
    __idiv = function() return 0 end, __pow = function() return 0 end,
    __concat = function() return "" end, __len = function() return 0 end,
    __lt = function() return false end, __le = function() return false end,
    __tostring = function() return "<stub>" end,
  })
  return t
end
rawset(_G, "__stub", mk)
setmetatable(_G, { __index = function(_, key)
  local name = label(key)
  record("stub global " .. name)
  return mk(name)
end })
setmetatable(MMM, { __index = function(_, key) return mk(field("MMM", key)) end })
"#;

struct Callback {
    id: u64,
    func: Function,
    errors: u32,
    disabled: bool,
}

#[derive(Default)]
struct Shared {
    next_id: u64,
    /// Registered since the last tick; moved into the runtime's list.
    added: Vec<(u64, Function)>,
    removed: Vec<u64>,
}

struct Inner {
    // Callbacks hold `Function`s of `lua`: declared first, dropped first.
    callbacks: Vec<Callback>,
    shared: Rc<RefCell<Shared>>,
    ctx: ApiShared,
    lua: Lua,
}

/// The time, in seconds, an end record's time is compared with at `tick`: the tick, or the game
/// clock (the tick less the ticks the world has been paused so far, as of the last view).
fn end_now(view: &WorldView, tick: u64, on_clock: bool) -> f64 {
    let paused = if on_clock { view.tick.saturating_sub(view.clock) } else { 0 };
    tick.saturating_sub(paused) as f64 / sta_core::TICK_HZ as f64
}

/// Where a script's `SucceedMission` / `FailMission` stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionEndState {
    /// Not asked for.
    None,
    /// Asked for; mission time has not passed its end time.
    Pending,
    /// The mission has ended by its own rules.
    Ended { won: bool },
    /// A loss asked for after a tainted read ([`crate::api`], `taint.rs`): it is
    /// not taken, and the mission goes on. The reason names what is missing.
    Blocked(String),
    /// The mission has ended as won, by a win call made after a tainted read:
    /// a win for the player and the campaign; the reason is kept so logs and
    /// checks can tell it from a clean end.
    HeldWin(String),
}

/// A mission script running as a [`Controller`].
///
/// The host owns one runtime for its SCRIPT command stream and supplies the
/// complete events from a submitted batch with the next view. Independent
/// runtimes must not share SCRIPT sequences or spawn request tokens.
pub struct MissionRuntime {
    inner: Inner,
    errors: Vec<String>,
    sources: Arc<Mutex<ScriptSources>>,
}

#[derive(Default)]
struct ScriptSources {
    reads: BTreeSet<(String, u64)>,
    converter: u32,
}

fn hash_bytes(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

const HASH_START: u64 = 0xcbf2_9ce4_8422_2325;

// SAFETY: `Lua` is not `Send` because its handles share non-atomic
// reference counts. Everything that touches them (the state, the callback
// `Function`s, the closures installed into it) lives inside `Inner`, which
// is moved as a whole and never cloned out, so one thread at a time uses
// them. Public inspection accepts only sealed standard owned conversions;
// neither Lua handles nor custom converters can escape via eval/eval_with.
// The reader closure is required to be Send, and error-send plus a static
// assertion keep errors from exporting thread-affine values either.
unsafe impl Send for MissionRuntime {}

type Reader = api::MissionReader;

mod inspection;
pub use inspection::{EvalArgs, EvalResult};

/// Adapt the class instances used by the converted missions without exposing
/// another callback kind outside the Lua state. Successful setup runs once,
/// against the first controller view; update (or `cineractiveUpdate` while a
/// cineractive runs) then runs once per tick. Setup failures use the existing
/// callback retry/error budget, as function callbacks do. Phase errors abort the
/// remaining phases of that poll and use the existing per-object budget.
fn object_callback(lua: &Lua, object: Table, ctx: ApiShared) -> mlua::Result<Function> {
    let mut any = false;
    for name in ["setup", "update"] {
        match object.get::<Value>(name)? {
            Value::Nil => {},
            Value::Function(_) => any = true,
            _ => return Err(mlua::Error::runtime(format!("mission object {name} must be a function or nil"))),
        }
    }
    for name in ["cineractiveBegin", "cineractiveUpdate", "cineractiveFinish"] {
        match object.get::<Value>(name)? {
            Value::Nil | Value::Function(_) => {},
            _ => return Err(mlua::Error::runtime(format!("mission object {name} must be a function or nil"))),
        }
    }
    if !any {
        return Err(mlua::Error::runtime("mission object must define setup or update"));
    }
    let mut initialized = false;
    // The tick of the last team strength recompute (LUA-38).
    let mut strength_tick: Option<u64> = None;
    lua.create_function_mut(move |lua, time: f64| {
        if !initialized {
            if let Some(setup) = object.get::<Option<Function>>("setup")? {
                setup.call::<MultiValue>(object.clone())?;
            }
            initialized = true;
        }
        // A converted A1/A2 mission (its engine variables) keeps updating through a cineractive:
        // its rules wait on `isCineractiveDone`. An MMM mission object follows MMM's tick.
        let converted = matches!(object.raw_get::<Value>("engineVars")?, Value::Table(_));
        // The cineractive update of the engine (UI-36): the variables the converted rules wait on.
        cineractive_engine_update(lua, &object, &ctx)?;
        // The engine's team strength variables, before this step's rule pass (LUA-38).
        api::team_strength::engine_update(&object, &ctx, &mut strength_tick)?;
        if converted {
            // A converted A1/A2 mission answers a skip through `isCineractiveCancel` alone.
            ctx.borrow_mut().cine.skip_pending = false;
        } else {
            // MMM's skip: Space while active and skippable ends the cineractive, which calls
            // `cineractiveFinish(true)` (`mmm_loader.dll`, static).
            let skip = std::mem::take(&mut ctx.borrow_mut().cine.skip_pending);
            if skip && api::cineractive_active(lua)? && api::cineractive_skippable(lua)? {
                api::skip_cineractive(lua)?;
            }
        }
        // MMM's tick calls `cineractiveUpdate(self)` while its cineractive flag is set and
        // `update(self)` otherwise, never both (`mmm_loader.dll`, static). `cineractiveFinish`
        // runs from inside `Cineractive.active = false`, not from this poll.
        if !converted && api::cineractive_active(lua)? {
            if let Some(update) = object.get::<Option<Function>>("cineractiveUpdate")? {
                update.call::<MultiValue>(object.clone())?;
            }
        } else if let Some(update) = object.get::<Option<Function>>("update")? {
            update.call::<MultiValue>((object.clone(), time))?;
        }
        // A shot placed by this update reads Done = 0 before the next rule pass, as the engine's
        // shot call writes it.
        cineractive_engine_update(lua, &object, &ctx)?;
        Ok(())
    })
}

/// While a cineractive runs, write `isCineractiveDone` / `isCineractiveCancel` into the
/// converted mission's engine variables (`Mission.engineVars`, `Mission.setEngineValue`, the
/// prelude of `tools/dsl_to_lua.py` / `a1_to_lua.py`), which wakes the rules that depend on
/// them, and release an A2 step held by `CineractiveStart(script, false)` once either reads
/// nonzero (`Cineractive::Update`, static). Objects without those fields are left alone.
fn cineractive_engine_update(lua: &Lua, object: &Table, ctx: &ApiShared) -> mlua::Result<()> {
    let values = {
        let mut c = ctx.borrow_mut();
        let tick = c.view.tick;
        c.cine.take_engine_values(tick)
    };
    let Some((done, cancel)) = values else { return Ok(()) };
    if (done != 0 || cancel != 0)
        && let Value::Table(a2) = lua.globals().raw_get::<Value>("A2")?
        && let Value::Function(release) = a2.raw_get::<Value>("CineractiveStartDone")?
    {
        release.call::<()>(())?;
    }
    let (Value::Table(vars), Value::Function(set)) = (object.raw_get::<Value>("engineVars")?, object.raw_get::<Value>("setEngineValue")?) else {
        return Ok(());
    };
    for (name, value) in [("isCineractiveDone", done), ("isCineractiveCancel", cancel)] {
        if let Value::Table(var) = vars.raw_get::<Value>(name)? {
            set.call::<()>((var, value))?;
        }
    }
    Ok(())
}

/// The name an AI request nobody took is counted under in [`MissionRuntime::unsupported`].
fn untaken_name(r: &sta_ai::AiRequest) -> &'static str {
    use sta_ai::AiRequest as R;
    match r {
        R::Load(..) => "Player.loadAIP",
        R::Enable(_) => "AI.EnableTeam",
        R::Disable(_) => "AI.DisableTeam",
        R::EnableAll => "AI.EnableAllAITeams",
        R::DisableAll => "AI.DisableAllAITeams",
        R::SetAi(..) => "AI.SetIsAITeam",
        R::Replan => "AI.ResetStrategyCycle",
        R::DistressRange(..) => "AI.SetTeamDistressCallRange",
        R::SeatAi(..) => "Player.isAI = b",
    }
}

impl MissionRuntime {
    /// The player skipped the running cineractive (the skip key, Space): `isCineractiveCancel`
    /// reads 1 from the next tick, and an MMM mission that made it skippable has it ended with
    /// `cineractiveFinish(true)`.
    pub fn skip_cineractive(&self) {
        let mut c = self.inner.ctx.borrow_mut();
        c.cine.skip();
        // A fade the skipped cineractive scheduled for later is dropped with it (LUA-17;
        // assumed, not measured).
        c.delayed.clear();
    }

    /// End the running cineractive for the script (a host's cap, a fault, the mission's end):
    /// the cancel it may wait on is written (an A2 step held by `CineractiveStart` is let go) and
    /// `Cineractive.active` is set off.
    pub fn release_cineractive(&self) {
        self.skip_cineractive();
        self.inner.ctx.borrow_mut().cine.skip_pending = false;
        // Only a running one: an end calls the mission's `cineractiveFinish`.
        if !api::cineractive_active(&self.inner.lua).unwrap_or(false) {
            return;
        }
        if let Err(e) = api::set_cineractive_active(&self.inner.lua, false) {
            self.inner.ctx.borrow_mut().log.push(format!("cineractive release: {e}"));
        }
    }

    fn report_presentation(&self, reply: sta_sim::present::MissionReply) -> mlua::Result<()> {
        use sta_sim::present::MissionReply;
        const MOVIE: &str = "for _, n in ipairs({'A1', 'A2'}) do local t = rawget(_G, n) if type(t) == 'table' then local f = rawget(t, 'MovieDone') if f then pcall(f) end end end";
        const AUDIO: &str = "local id = ... for _, n in ipairs({'A1', 'A2'}) do local t = rawget(_G, n) if type(t) == 'table' then local f = rawget(t, 'AudioMessageDone') if f then pcall(f, id) end end end";
        match reply {
            MissionReply::MovieDone => self.eval::<()>(MOVIE),
            MissionReply::MessageDismissed(id) | MissionReply::SoundDone(id) => self.eval_with::<(), _>(AUDIO, id),
            MissionReply::EnterKeyDone(id) => self.eval_with::<(), _>("A2.EnterKeyDone(...)", id),
            MissionReply::CineractiveSkipped => { self.skip_cineractive(); Ok(()) }
            MissionReply::CineractiveReleased => { self.release_cineractive(); Ok(()) }
        }
    }

    /// An MMM mission with no mission object (function callbacks only): MMM still ends a
    /// skippable cineractive on the skip key.
    fn skip_without_hooks(&self) {
        if !std::mem::take(&mut self.inner.ctx.borrow_mut().cine.skip_pending) {
            return;
        }
        let lua = &self.inner.lua;
        if api::cineractive_active(lua).unwrap_or(false) && api::cineractive_skippable(lua).unwrap_or(false) {
            let _ = api::skip_cineractive(lua);
        }
    }

    /// The cineractive state the script's requests built (for hosts and tests).
    pub fn cineractive(&self) -> crate::cineractive::Cineractive {
        self.inner.ctx.borrow().cine.clone()
    }

    /// Load `path` (a VFS path such as `missions/Eviction.lua`) from `vfs`.
    pub fn from_vfs(vfs: Arc<Vfs>, path: &str, seed: u64) -> MissionRuntime {
        MissionRuntime::from_vfs_with(vfs, path, seed, MissionConfig::default())
    }

    /// [`MissionRuntime::from_vfs`] with the game's seat, content and labels.
    pub fn from_vfs_with(vfs: Arc<Vfs>, path: &str, seed: u64, cfg: MissionConfig) -> MissionRuntime {
        MissionRuntime::load_with(path, seed, cfg, move |name| vfs.read(name).and_then(Result::ok))
    }

    /// Load the script `path`, reading it and its `include()`s with `read`
    /// (called with VFS-style paths, `missions/<name>` first).
    pub fn load(path: &str, seed: u64, read: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static) -> MissionRuntime {
        MissionRuntime::load_with(path, seed, MissionConfig::default(), read)
    }

    /// [`MissionRuntime::load`] with the game's seat, content and labels.
    pub fn load_with(
        path: &str,
        seed: u64,
        cfg: MissionConfig,
        read: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static,
    ) -> MissionRuntime {
        MissionRuntime::load_with_gaps(path, seed, cfg, Vec::new(), read)
    }

    /// [`MissionRuntime::load_with`] with the map's unresolved labels (LUA-25, [`crate::map_labels`]),
    /// known before the script chunk runs: a `GetHandle` that finds nothing and names one is a handle gap.
    pub fn load_with_gaps(
        path: &str,
        seed: u64,
        cfg: MissionConfig,
        gaps: Vec<crate::map_labels::LabelGap>,
        read: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static,
    ) -> MissionRuntime {
        MissionRuntime::load_with_start(path, seed, cfg, gaps, Default::default(), read)
    }

    /// [`MissionRuntime::load_with_gaps`] with the seats' start values (the map's team table,
    /// [`crate::start_stock`]), queued as the script's first commands, ahead of anything it queues while
    /// it loads: a `Set*` at load time wins and an `Add*` adds to the start value.
    pub fn load_with_start(
        path: &str,
        seed: u64,
        cfg: MissionConfig,
        gaps: Vec<crate::map_labels::LabelGap>,
        start: crate::start_stock::StartStock,
        read: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static,
    ) -> MissionRuntime {
        let shared = Rc::new(RefCell::new(Shared::default()));
        let mut c = Ctx::new(cfg, seed);
        c.label_gaps.set(gaps);
        crate::start_stock::queue(&mut c, start);
        let ctx: ApiShared = Rc::new(RefCell::new(c));
        let lua = crate::sandbox::new_lua();
        let mut errors = Vec::new();
        let sources = Arc::new(Mutex::new(ScriptSources::default()));
        let source_log = sources.clone();
        let root = path.to_owned();
        let tracked_read = move |name: &str| {
            let data = read(name)?;
            let mut files = source_log.lock().unwrap_or_else(|p| p.into_inner());
            files.reads.insert((name.to_owned(), hash_bytes(HASH_START, &data)));
            if name == root {
                files.converter = data.split(|&c| c == b'\n').next()
                    .and_then(|b| std::str::from_utf8(b).ok())
                    .and_then(|line| line.split_once("sta_mission_convert (converter ")?.1.split_once(')')?.0.parse().ok())
                    .unwrap_or_default();
            }
            Some(data)
        };
        if let Err(e) = Self::setup(&lua, &shared, &ctx, seed, Arc::new(Mutex::new(tracked_read)), path) {
            errors.push(format!("{path}: {e}"));
        }
        MissionRuntime { inner: Inner { callbacks: Vec::new(), shared, ctx, lua }, errors, sources }
    }

    /// A fingerprint of the mission's dependencies through the latest tick and
    /// the converter version recorded in its root script.
    pub fn source_identity(&self) -> (u64, u32) {
        let sources = self.sources.lock().unwrap_or_else(|p| p.into_inner());
        let mut hash = HASH_START;
        for (path, content) in &sources.reads {
            hash = hash_bytes(hash, &(path.len() as u64).to_le_bytes());
            hash = hash_bytes(hash, path.as_bytes());
            hash = hash_bytes(hash, &content.to_le_bytes());
        }
        (hash, sources.converter)
    }

    pub fn save_enabled(&self) -> bool {
        self.inner.ctx.borrow().save_enabled
    }

    /// Whether opening an input line is allowed while this mission runs.
    pub fn chat_input_allowed(&self) -> bool {
        !self.inner.ctx.borrow().chat_disabled && !api::awaiting_enter(&self.inner.lua)
    }

    /// A pending response whose playback or input UI would need to resume with the mission.
    pub fn waiting_for_presentation(&self) -> bool {
        let ctx = self.inner.ctx.borrow();
        ctx.playback.movie || !ctx.playback.sounds.is_empty() || api::awaits_presentation(&self.inner.lua)
    }

    /// Load a script given as text (tests, tools).
    pub fn from_source(name: &str, source: &str, seed: u64) -> MissionRuntime {
        MissionRuntime::from_source_with(name, source, seed, MissionConfig::default())
    }

    /// [`MissionRuntime::from_source`] with the game's seat, content and labels.
    pub fn from_source_with(name: &str, source: &str, seed: u64, cfg: MissionConfig) -> MissionRuntime {
        let (n, s) = (name.to_owned(), source.as_bytes().to_vec());
        MissionRuntime::load_with(name, seed, cfg, move |p| (p == n).then(|| s.clone()))
    }

    /// [`MissionRuntime::from_source_with`] with the map's unresolved labels (LUA-25).
    pub fn from_source_with_gaps(name: &str, source: &str, seed: u64, cfg: MissionConfig, gaps: Vec<crate::map_labels::LabelGap>) -> MissionRuntime {
        let (n, s) = (name.to_owned(), source.as_bytes().to_vec());
        MissionRuntime::load_with_gaps(name, seed, cfg, gaps, move |p| (p == n).then(|| s.clone()))
    }

    fn setup(lua: &Lua, shared: &Rc<RefCell<Shared>>, ctx: &ApiShared, seed: u64, read: Reader, path: &str) -> mlua::Result<()> {
        ctx.borrow_mut().reader = Some(read.clone());
        crate::math::install(lua, seed)?;
        lua.load(crate::script::LUABIND_CLASS).set_name("=luabind class").exec()?;
        let globals = lua.globals();

        let mmm = lua.create_table()?;
        let sh = shared.clone();
        let c = ctx.clone();
        mmm.set(
            "register",
            lua.create_function(move |lua, value: Value| {
                let (f, object) = match value {
                    Value::Function(f) => (f, None),
                    Value::Table(t) => (object_callback(lua, t.clone(), c.clone())?, Some(t)),
                    _ => return Err(mlua::Error::runtime("MMM.register expects a function or mission object")),
                };
                let mut s = sh.borrow_mut();
                s.next_id = s.next_id.checked_add(1).ok_or_else(|| mlua::Error::runtime("mission callback ids exhausted"))?;
                let id = s.next_id;
                s.added.push((id, f));
                if let Some(object) = object {
                    c.borrow_mut().mission_objects.push((id, object));
                }
                Ok(id)
            })?,
        )?;
        let sh = shared.clone();
        let c = ctx.clone();
        mmm.set(
            "unregister",
            lua.create_function(move |_, id: u64| {
                sh.borrow_mut().removed.push(id);
                c.borrow_mut().mission_objects.retain(|(held, _)| *held != id);
                Ok(())
            })?,
        )?;
        globals.raw_set("MMM", mmm)?;

        let r2 = read.clone();
        let include_ctx = ctx.clone();
        globals.raw_set(
            "include",
            lua.create_function(move |lua, name: String| {
                // A path built from `Debug.commandLine` names the mod's own folder.
                let name = api::mod_relative(&include_ctx.borrow(), &name);
                let found = {
                    let r = r2.lock().unwrap_or_else(|p| p.into_inner());
                    [format!("missions/{name}"), name.clone()].into_iter().find_map(|p| r(&p).map(|b| (p, b)))
                };
                let Some((p, src)) = found else {
                    return Err(mlua::Error::runtime(format!("include {name}: not found")));
                };
                lua.load(&src[..]).set_mode(mlua::chunk::ChunkMode::Text).set_name(format!("@{p}")).exec()
            })?,
        )?;

        api::install(lua, ctx)?;
        let diagnostics = ctx.clone();
        let record = lua.create_function(move |_, name: String| {
            diagnostics.borrow_mut().unsupported(&name);
            Ok(())
        })?;
        lua.load(STUBS).set_name("=stubs").call::<()>(record)?;
        let src = {
            let r = read.lock().unwrap_or_else(|p| p.into_inner());
            r(path).ok_or_else(|| mlua::Error::runtime("not found"))?
        };
        lua.load(&src[..]).set_mode(mlua::chunk::ChunkMode::Text).set_name(format!("@{path}")).exec()
    }

    /// Evaluate a chunk, returning only sealed owned data. Lua handles and
    /// custom conversions cannot escape this runtime's manual Send boundary.
    ///
    /// ```compile_fail
    /// use sta_mission::runtime::MissionRuntime;
    /// let rt = MissionRuntime::from_source("test.lua", "", 1);
    /// let _: mlua::Table = rt.eval("return {}").unwrap();
    /// ```
    ///
    /// A Send result alone would not prevent a custom converter retaining
    /// a Lua clone as a side effect; custom conversions are also sealed out.
    ///
    /// ```compile_fail
    /// use sta_mission::runtime::MissionRuntime;
    /// struct Custom;
    /// impl mlua::FromLuaMulti for Custom {
    ///     fn from_lua_multi(_: mlua::MultiValue, _: &mlua::Lua) -> mlua::Result<Self> { Ok(Custom) }
    /// }
    /// let rt = MissionRuntime::from_source("test.lua", "", 1);
    /// let _: Custom = rt.eval("return 1").unwrap();
    /// ```
    pub fn eval<T: EvalResult>(&self, chunk: &str) -> mlua::Result<T> {
        crate::sandbox::refill(&self.inner.lua);
        self.inner.lua.load(chunk).eval()
    }

    /// Call a chunk with sealed arguments, avoiding both string interpolation
    /// and exported Lua Function handles. Lua receives arguments through `...`.
    ///
    /// ```compile_fail
    /// use sta_mission::runtime::MissionRuntime;
    /// struct Custom;
    /// impl mlua::IntoLuaMulti for Custom {
    ///     fn into_lua_multi(self, _: &mlua::Lua) -> mlua::Result<mlua::MultiValue> {
    ///         Ok(mlua::MultiValue::new())
    ///     }
    /// }
    /// let rt = MissionRuntime::from_source("test.lua", "", 1);
    /// rt.eval_with::<(), _>("", Custom).unwrap();
    /// ```
    pub fn eval_with<T: EvalResult, A: EvalArgs>(&self, chunk: &str, args: A) -> mlua::Result<T> {
        crate::sandbox::refill(&self.inner.lua);
        self.inner.lua.load(chunk).call(args)
    }

    /// The most VM instructions any one host entry (load, callback, monitor
    /// pass) has used, against `sandbox::INSTRUCTION_BUDGET`.
    pub fn instruction_peak(&self) -> u64 {
        crate::sandbox::refill(&self.inner.lua);
        crate::sandbox::peak_used(&self.inner.lua)
    }

    /// Errors so far: load errors and callback errors, oldest first.
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// Callbacks registered and not disabled.
    pub fn active_callbacks(&self) -> usize {
        self.inner.callbacks.iter().filter(|c| !c.disabled).count()
    }

    /// Commands the script has queued since the last call.
    pub fn take_commands(&mut self) -> Vec<Command> {
        api::drain_commands(&self.inner.ctx)
    }

    /// The labels `GetHandle` resolves, by entity: the map's, and those the script's spawns gave.
    pub fn labels(&self) -> Vec<(sta_core::EntityId, String)> {
        self.inner.ctx.borrow().labels.iter().map(|(id, l)| (*id, l.clone())).collect()
    }

    /// The objectives the script added, in order.
    pub fn objectives(&self) -> Vec<Objective> {
        self.inner.ctx.borrow().objectives.clone()
    }

    /// The script's requests to show or hide the objectives display: how many there have been, for the
    /// host to compare between frames, and what the last one asked for. Adding objectives, loading
    /// their text or completing one is no request (Armada I: read from the executable, static).
    pub fn objectives_request(&self) -> api::ObjectivesRequest {
        self.inner.ctx.borrow().objectives_request
    }

    /// File-backed heading, briefing and notes for inspection. Like the goal
    /// list, this is host mission state, not yet a replicated UI presentation.
    pub fn objective_briefing(&self) -> Option<api::ObjectiveBriefing> {
        self.inner.ctx.borrow().objective_briefing.clone()
    }

    /// Whether the script called `Mission.finish`.
    pub fn finished(&self) -> bool {
        self.inner.ctx.borrow().finished
    }

    /// Whether a host cheat successfully forced this mission to end.
    pub fn mission_end_forced(&self) -> bool {
        self.inner.ctx.borrow().mission_end_forced
    }

    /// What the script `print`ed.
    pub fn log(&self) -> Vec<String> {
        self.inner.ctx.borrow().log.clone()
    }

    /// The state of the mission end the script asked for with `SucceedMission`
    /// / `FailMission` (A2 and A1), as of `tick` (LUA-13).
    pub fn mission_end(&self, tick: u64) -> MissionEndState {
        let mut c = self.inner.ctx.borrow_mut();
        // Once ended, the mission stays ended with the same outcome.
        if let Some(why) = &c.held_win {
            return MissionEndState::HeldWin(why.clone());
        }
        if let Some(won) = c.ended {
            return MissionEndState::Ended { won };
        }
        let state = match &c.mission_end {
            None => MissionEndState::None,
            Some(e) if e.failed && e.blocked.is_some() => MissionEndState::Blocked(e.blocked.clone().unwrap_or_default()),
            // Due once mission time is past the end that stood when this tick began (`MissionEnd::at`): a
            // rule that fires every tick re-calls with the time of that tick and must not push it out for good.
            Some(e) => {
                let due = e.at(tick);
                // The record that decides is the one that stood when the tick began: a held-back loss is not taken even
                // when a later call replaced it, a held-back win ends the mission like any win.
                match &due.blocked {
                    Some(why) if due.failed => MissionEndState::Blocked(why.clone()),
                    _ if end_now(&c.view, tick, due.on_clock) <= due.time => MissionEndState::Pending,
                    Some(why) => MissionEndState::HeldWin(why.clone()),
                    None => MissionEndState::Ended { won: !due.failed },
                }
            }
        };
        match &state {
            MissionEndState::Ended { won } => c.ended = Some(*won),
            MissionEndState::HeldWin(why) => {
                c.ended = Some(true);
                c.held_win = Some(why.clone());
            }
            _ => {}
        }
        state
    }

    /// Host-side forced end (LUA-29, `crate::cheat`): write the same end record a script's
    /// `SucceedMission` / `FailMission` writes (end time `tick`) and latch the result, so nothing
    /// the script calls afterwards (A2 and A1 end calls) can replace it, and everything
    /// downstream (the outcome scan, the campaign transition) is the scripted path's. It replaces
    /// a pending scripted end (also a blocked one) and skips whatever the script would have run
    /// before calling its own end. No sim state, no command. Returns false, and changes nothing (except that a due scripted end is latched by the check),
    /// once the mission has ended or the outcome scan would already return one
    /// (`Mission.finish`), or a scripted end is already due (its end time has passed). `tick`
    /// only stamps the record; the result takes effect at the next outcome scan. Crate-internal:
    /// the chat hook and the harness reach it through `cheat` and `ending`.
    pub(crate) fn force_mission_end(&self, tick: u64, won: bool) -> bool {
        if self.inner.ctx.borrow().ended.is_some() || self.finished() {
            return false;
        }
        if matches!(self.mission_end(tick), MissionEndState::Ended { .. } | MissionEndState::HeldWin(_)) {
            return false;
        }
        if self.eval::<bool>("return rawget(_G, '__sta64_outcome') ~= nil").unwrap_or(false) {
            return false;
        }
        let mut c = self.inner.ctx.borrow_mut();
        c.mission_end = Some(api::MissionEnd { time: tick as f64 / sta_core::TICK_HZ as f64, failed: !won, blocked: None, call_tick: tick, standing: None, on_clock: false });
        c.ended = Some(won);
        c.mission_end_forced = true;
        true
    }

    /// What the script asked of the AI since the last call, in call order (AI-06, LUA-20): plan
    /// loads (`AI_Team_Load_AIP`, `Player:loadAIP`) and the switches (`DisableAllAITeams`,
    /// `EnableAllAITeams`, `EnableTeam`, `DisableTeam`, `SetIsAITeam`, `ResetStrategyCycle`).
    /// A host hands them to `sta_ai::MissionAiHub::submit_requests` after the script has
    /// thought and before the seats do.
    pub fn take_ai_requests(&self) -> Vec<sta_ai::AiRequest> {
        let mut c = self.inner.ctx.borrow_mut();
        let out = c.ai_requests[c.ai_requests_taken..].to_vec();
        c.ai_requests_taken = c.ai_requests.len();
        out
    }

    /// The match goes on from a save: the team text (`UI.teamText`, `SetTeamText`) reads empty until the
    /// script writes it again, as the original clears it when it sets the teams up for the load (read
    /// from the executable and the loader source, static).
    pub fn after_load(&self) {
        self.inner.ctx.borrow_mut().script_text.team_text.clear();
    }

    /// Let the script read the host's AI hub: `IsAITeam` and `IsEnabled` (both games) answer
    /// from it, with this tick's switches not yet taken applied on top. Without a hub both
    /// answer false and are counted as unsupported.
    pub fn attach_ai_hub(&self, hub: sta_ai::MissionAiHub) {
        self.inner.ctx.borrow_mut().ai_hub = Some(hub);
    }

    /// Path lookups that found no such path or point (LUA-18), with counts ascending by
    /// name. The engine does nothing there, so they are not [`MissionRuntime::unsupported`].
    pub fn absent_paths(&self) -> Vec<(String, u32)> {
        self.inner.ctx.borrow().absent_paths.iter().map(|(k, v)| (k.clone(), *v)).collect()
    }

    /// The background and star calls of the script that still count, in call order: a client that begins a
    /// loaded match presents them again.
    pub fn starfield(&self) -> Vec<sta_sim::present::Presentation> {
        self.inner.ctx.borrow().starfield.clone()
    }

    /// The spin weights the script set on nebulae, by the nebula's handle id (a script-made unit or a map
    /// nebula, `sta_sim::present::map_region_of`), as the mission keeps them; a loaded game's caught-up
    /// runtime answers them too, so the client can draw them again.
    pub fn nebula_spins(&self) -> Vec<(sta_core::EntityId, [sta_core::Fixed; 3])> {
        self.inner.ctx.borrow().script_text.spins()
    }

    /// Unsupported API encounters, with counts ascending by name. Includes
    /// accepted operations with no effect and permissive fallback lookups
    /// (`stub global <name>` / `stub field <path>`). Lookup counts are not
    /// function-call counts. Lookup keys may be dynamically computed strings;
    /// function arguments are not inspected.
    ///
    /// AI requests no host has taken ([`MissionRuntime::take_ai_requests`]) are listed too,
    /// nothing having applied them: a plan load as `Player.loadAIP`, a switch under its own
    /// name (`AI.DisableAllAITeams`, `AI.EnableTeam`, ...; the A1 and A2 calls share a name).
    pub fn unsupported(&self) -> Vec<(String, u32)> {
        let c = self.inner.ctx.borrow();
        let mut out: std::collections::BTreeMap<String, u32> = c.unsupported.iter().map(|(k, v)| (k.clone(), *v)).collect();
        for r in &c.ai_requests[c.ai_requests_taken..] {
            *out.entry(untaken_name(r).to_owned()).or_default() += 1;
        }
        for (k, n) in c.label_gaps.hits() {
            *out.entry(k.clone()).or_default() += n;
        }
        out.into_iter().collect()
    }

    /// How `from` stands toward `to`, with the script's overrides applied
    /// (`player:setRelation`).
    pub fn relation(&self, from: sta_core::PlayerId, to: sta_core::PlayerId) -> sta_sim::view::Relation {
        self.inner.ctx.borrow().relation(from, to)
    }

    /// Run every live callback once for `tick`.
    pub fn step(&mut self, tick: u64) {
        // `step` is public as well as called by `think`: clock-based API must
        // see the tick supplied here even without a new world snapshot.
        {
            // Without a new snapshot nothing is paused: the game clock moves with the tick.
            let mut c = self.inner.ctx.borrow_mut();
            let view = &mut c.view;
            view.clock += tick.saturating_sub(view.tick);
            view.tick = tick;
        }
        {
            let mut s = self.inner.shared.borrow_mut();
            let added = std::mem::take(&mut s.added);
            let removed = std::mem::take(&mut s.removed);
            drop(s);
            for (id, func) in added {
                self.inner.callbacks.push(Callback { id, func, errors: 0, disabled: false });
            }
            self.inner.callbacks.retain(|c| !removed.contains(&c.id));
        }
        let time = tick as f64 / TICK_HZ as f64;
        let mut failures = Vec::new();
        crate::sandbox::refill(&self.inner.lua);
        // MMM's update pass (text input, entity hooks, monitors, timers and the registered
        // callbacks) waits for `Game.updateTime` seconds since the last one (`mmm_loader.dll`,
        // read from its source).
        let due = api::update_due(&self.inner.ctx, time);
        api::fire_monitors(&self.inner.lua, &self.inner.ctx, &mut failures, due);
        if due {
            api::updated(&self.inner.ctx, time);
        }
        for cb in self.inner.callbacks.iter_mut().filter(|c| !c.disabled && due) {
            // A Lua error is a Result; catch_unwind also guards a panic in
            // a Rust function installed into the state.
            crate::sandbox::refill(&self.inner.lua);
            let call = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cb.func.call::<MultiValue>(time)));
            let err = match call {
                Ok(Ok(_)) => continue,
                Ok(Err(e)) => e.to_string(),
                Err(_) => "panic in callback".to_owned(),
            };
            cb.errors += 1;
            let tail = if cb.errors >= MAX_CALLBACK_ERRORS {
                cb.disabled = true;
                " (disabled)"
            } else {
                ""
            };
            failures.push(format!("callback {} at tick {tick}: {err}{tail}", cb.id));
        }
        let room = MAX_LOGGED.saturating_sub(self.errors.len());
        self.errors.extend(failures.into_iter().take(room));
    }
}

#[cfg(test)]
mod object_tests;

impl Controller for MissionRuntime {
    fn think(&mut self, view: &WorldView, events: &[SimEvent], out: &mut Vec<Command>) {
        let mut failures = Vec::new();
        let local_seat;
        {
            let mut c = self.inner.ctx.borrow_mut();
            c.view = view.clone();
            c.events = events.to_vec();
            api::hold_pass_events(&mut c);
            // The start values (and any write the script made while loading) are queued, not in the sim
            // yet: show them to the script's first step, in queue order.
            if !std::mem::take(&mut c.start_view).is_empty() {
                let queued: Vec<_> = c.commands.iter().filter_map(|x| match &x.kind { sta_sim::command::CommandKind::Edit(e) => Some(e.clone()), _ => None }).collect();
                crate::start_stock::show(&mut c.view, &queued);
            }
            let ids: Vec<_> = view.units.iter().map(|u| u.id).collect();
            c.fresh = ids.iter().copied().filter(|id| !c.seen.contains(id)).collect();
            c.seen.extend(ids);
            api::note_replacements(&mut c);
            api::note_view(&mut c);
            api::note_class_labels(&mut c);
            local_seat = c.seat;
        }
        for event in events {
            if let SimEvent::MissionReply { player, reply, .. } = *event && player == local_seat
                && let Err(error) = self.report_presentation(reply)
            {
                failures.push(format!("mission reply {reply:?}: {error}"));
            }
        }
        {
            let mut c = self.inner.ctx.borrow_mut();
            c.flush_delayed();
            failures.extend(api::process_edit_feedback(&mut c));
            api::process_spawns(&mut c);
        }
        crate::sandbox::refill(&self.inner.lua);
        api::replay_spawn_orders(&self.inner.lua);
        api::tick_fleets(&self.inner.lua, &self.inner.ctx);
        let room = MAX_LOGGED.saturating_sub(self.errors.len());
        self.errors.extend(failures.into_iter().take(room));
        self.step(view.tick);
        self.skip_without_hooks();
        out.extend(api::drain_commands(&self.inner.ctx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlua::Table;
    use std::path::Path;

    fn view(tick: u64) -> WorldView {
        WorldView { tick, ..WorldView::default() }
    }

    fn run(rt: &mut MissionRuntime, ticks: u64) {
        let mut out = Vec::new();
        for t in 0..ticks {
            rt.think(&view(t), &[], &mut out);
        }
    }

    fn global<T: mlua::FromLua>(rt: &MissionRuntime, name: &str) -> T {
        rt.inner.lua.globals().get(name).unwrap()
    }

    #[test]
    fn callback_runs_once_per_tick() {
        let mut rt = MissionRuntime::from_source("missions/T.lua", "N = 0\nMMM.register(function(t) N = N + 1; LAST = t end)", 1);
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        run(&mut rt, 60);
        assert_eq!(global::<i64>(&rt, "N"), 60);
        assert_eq!(global::<f64>(&rt, "LAST"), 59.0 / TICK_HZ as f64);
    }

    #[test]
    fn erroring_callback_is_isolated() {
        let mut rt = MissionRuntime::from_source(
            "missions/T.lua",
            "GOOD = 0\nMMM.register(function(t) if math.floor(t * 30 + 0.5) == 5 then error('boom') end end)\n\
             MMM.register(function(t) GOOD = GOOD + 1 end)",
            1,
        );
        run(&mut rt, 20);
        assert_eq!(global::<i64>(&rt, "GOOD"), 20);
        assert_eq!(rt.errors().len(), 1, "{:?}", rt.errors());
        assert!(rt.errors()[0].contains("tick 5") && rt.errors()[0].contains("boom"));
        assert_eq!(rt.active_callbacks(), 2);
    }

    #[test]
    fn repeat_offender_is_disabled() {
        let mut rt = MissionRuntime::from_source("missions/T.lua", "MMM.register(function() error('x') end)", 1);
        run(&mut rt, 50);
        assert_eq!(rt.errors().len(), MAX_CALLBACK_ERRORS as usize);
        assert_eq!(rt.active_callbacks(), 0);
    }

    #[test]
    fn load_errors_are_kept() {
        let mut rt = MissionRuntime::from_source("missions/T.lua", "if then end", 1);
        assert_eq!(rt.errors().len(), 1);
        run(&mut rt, 3);
        let mut missing = MissionRuntime::load("missions/Nope.lua", 1, |_| None);
        assert_eq!(missing.errors().len(), 1);
        run(&mut missing, 3);
    }

    fn randoms(seed: u64) -> Vec<f64> {
        let mut rt = MissionRuntime::from_source(
            "missions/T.lua",
            "R = {}\nMMM.register(function() R[#R+1] = math.random() + math.random(1, 1000) end)",
            seed,
        );
        run(&mut rt, 10);
        let r: Table = global(&rt, "R");
        r.sequence_values::<f64>().map(Result::unwrap).collect()
    }

    #[test]
    fn same_seed_same_random_sequence() {
        assert_eq!(randoms(42), randoms(42));
        assert_ne!(randoms(42), randoms(43));
    }

    #[test]
    fn unknown_api_is_stubbed() {
        let mut rt = MissionRuntime::from_source(
            "missions/T.lua",
            "local e = EntityFinder():find('x')\nlocal m = Monitor(); m:hook(State.Started)\nMMM.other.thing()\n\
             MMM.register(function() local _ = Game.time + 1 end)",
            1,
        );
        run(&mut rt, 3);
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    }

    /// With STA64_TEST_INSTALL / STA64_TEST_MOD: every installed mission
    /// loads and survives 300 ticks.
    #[test]
    fn real_missions_if_available() {
        let (Ok(root), Ok(m)) = (std::env::var("STA64_TEST_INSTALL"), std::env::var("STA64_TEST_MOD")) else { return };
        let vfs = Arc::new(Vfs::mount_install(Path::new(&root), Some(&m)).unwrap());
        let scripts: Vec<String> = vfs.list("missions").into_iter().filter(|p| p.ends_with(".lua")).collect();
        let (mut load_errors, mut cb_errors, mut callbacks) = (0, 0, 0);
        for p in &scripts {
            let mut rt = MissionRuntime::from_vfs(vfs.clone(), p, 1);
            let before = rt.errors().len();
            run(&mut rt, 300);
            load_errors += before;
            cb_errors += rt.errors().len() - before;
            callbacks += rt.inner.callbacks.len();
            if let Some(e) = rt.errors().first() {
                eprintln!("  {p}: {e}");
            }
        }
        eprintln!("{} scripts, {load_errors} load errors, {callbacks} callbacks, {cb_errors} callback errors", scripts.len());
        assert!(!scripts.is_empty());
    }
}
