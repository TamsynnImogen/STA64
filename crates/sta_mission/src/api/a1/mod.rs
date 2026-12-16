//! DLL-named Armada I mission calls (LUA-06): the `A1` table.
//!
//! Armada I's missions are compiled DLLs that import engine functions
//! by name from `Armada.exe` (docs/MISSIONS.md, docs/MISSION_DLL_API.md). This
//! module binds those names, with their imported argument shapes, so a
//! converted mission can call `A1.Name(...)`. It mirrors [`super::a2`].
//!
//! Where the operation is the same as the A2 one (object queries, teams, the
//! single-handle switches) the `A2` binding is reused through [`alias`]; the
//! rest is bound here. Each call does one of four things:
//!
//! - a **sim-backed** call reads the latest mission view or queues a command
//!   (an order from the unit's owner, a SCRIPT edit) like the A2 table;
//! - a **presentation** call queues `Edit::Present`: typed where the seam has
//!   a variant, otherwise `Presentation::Call` named `A1.<Name>` with the
//!   arguments in call order (bridge scenes, cineractive shots, titles...);
//! - a **seam gap** write has no simulation seam yet: the request is retained
//!   as a `Presentation::Call`, counted in `unsupported()` and does nothing
//!   else; see `seams.rs` for the list;
//! - a **seam gap** query raises a Lua error naming what is missing.
//!
//! `A1.paths` is the path seam: a table `name -> { {x=,y=,z=}, ... }`. It is
//! the same table as `A2.paths`, which the runtime fills from the map's named
//! paths (CON-47); a host may replace it. A path is looked up by exact name,
//! else by the one name that matches ignoring ASCII case, as for `A2`
//! (LUA-14; the paths are read from data, the case rule is A2's, not
//! measured on Armada I).
//! `A1.GetHandle` reads the existing label map. `BuildObject` returns a
//! pending handle (`TOKEN_BASE + request`) that every `A1` call (and each
//! aliased `A2` call) resolves to the real entity once the spawn receipt is in.
//!
//! Arguments are validated strictly: exact arity per overload, integral
//! handles, finite numbers, strict booleans; a malformed call is a Lua error
//! and queues nothing. What each argument means is taken from the DLL import
//! signature and the constants the stock DLLs pass (evidence grades in README.md), and anything not measured
//! is said so there.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};
use sta_sim::command::{CommandKind, Edit};
use sta_sim::present::{Arg, Presentation};

use super::entity_ref::{SpawnHandle, SpawnStatus};
use super::{Shared, to_vec3};

mod hold;
pub(super) use hold::replay_spawn_orders;
#[cfg(test)]
mod lua30_tests;
mod mod_actions;
mod objects;
mod orders;
mod pool;
mod presentation;
mod replace_object;
mod searches;
mod seams;
mod subsystems;
mod proximity;
pub(super) mod regions;
mod teams;
mod unit_state;
mod warp;
mod wormholes;
#[cfg(test)]
mod overload_tests;
#[cfg(test)]
mod pool_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod unit_state_tests;

/// Handles at or above this are pending spawns (`BuildObject`): the request
/// number is `handle - TOKEN_BASE`. Real entity ids stay far below it.
pub(super) const TOKEN_BASE: u32 = 0x4000_0000;

/// Why a pending `BuildObject` handle cannot be used yet (shared with the lenient alias check).
const STILL_BEING_BUILT: &str = "is still being built; use it after the next tick";

#[derive(Default)]
pub(super) struct State {
    pub pending: BTreeMap<u32, Rc<SpawnHandle>>,
    pub next_title: u32,
    pub next_sound: u32,
    /// Sounds started and not yet reported done or stopped.
    pub sounds_active: BTreeSet<u32>,
    pub movie_plays: Option<i32>,
    /// Sounds and movies started, for `A1.HostPending`: (kind, id, name, tick).
    pub started: Vec<(&'static str, i64, String, u64)>,
    /// Dilithium a team was last set to this tick, so several writes in one
    /// tick build on each other instead of on the stale view.
    pub dilithium: BTreeMap<PlayerId, (u64, Fixed)>,
    pub groups: BTreeMap<u32, (String, BTreeSet<i64>)>,
    pub next_group: u32,
    pub next_flag: u32,
}

#[derive(Clone)]
pub(super) struct Env {
    pub ctx: Shared,
    pub st: Rc<RefCell<State>>,
}

/// One validated argument.
pub(super) enum A {
    Handle(EntityId),
    Int(i64),
    Num(f64),
    Bool(bool),
    Str(String),
    Nil,
    Vec(Vec3),
}

impl A {
    pub fn int(&self) -> i64 {
        match self {
            A::Int(n) => *n,
            _ => 0,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            A::Num(n) => *n,
            A::Int(n) => *n as f64,
            _ => 0.0,
        }
    }
    pub fn boolean(&self) -> bool {
        matches!(self, A::Bool(true))
    }
    pub fn id(&self) -> EntityId {
        match self {
            A::Handle(id) => *id,
            _ => EntityId::NONE,
        }
    }
    pub fn text(&self) -> &str {
        match self {
            A::Str(s) => s,
            _ => "",
        }
    }
    /// The argument as a presentation argument; `None` for an omitted string.
    pub fn arg(&self) -> Option<Arg> {
        Some(match self {
            A::Handle(id) => Arg::Entity(*id),
            A::Int(n) => Arg::Int(*n),
            A::Num(n) => Arg::Num(Fixed::from_f64(*n)),
            A::Bool(b) => Arg::Bool(*b),
            A::Str(s) => Arg::Text(s.clone()),
            A::Vec(v) => Arg::Position(*v),
            A::Nil => return None,
        })
    }
}

pub(super) fn args_of(values: &[A]) -> Vec<Arg> {
    values.iter().filter_map(A::arg).collect()
}

fn whole(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(n) => Some(*n),
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 => Some(*n as i64),
        _ => None,
    }
}

/// Whether the Lua type of `v` is the one `kind` takes, whatever its value (a value that
/// is out of range or unusable then keeps its own error in a call with several overloads).
fn lua_type_fits(kind: char, v: &Value) -> bool {
    match kind {
        'h' | 'H' | 'i' | 'f' | 'n' => matches!(v, Value::Integer(_) | Value::Number(_)),
        'b' => matches!(v, Value::Boolean(_)),
        's' => matches!(v, Value::String(_)),
        'S' => matches!(v, Value::String(_) | Value::Nil),
        _ => matches!(v, Value::Table(_)),
    }
}

/// What an argument kind accepts, for the error of a call with several overloads.
fn kind_name(kind: char) -> &'static str {
    match kind {
        'h' | 'H' => "an unsigned integer handle",
        'i' => "a signed 32-bit integer",
        'f' | 'n' => "a finite number",
        'b' => "a boolean",
        's' => "a string",
        'S' => "a string or nil",
        _ => "a Vector",
    }
}

fn bad(name: &str, index: usize, want: &str) -> mlua::Error {
    mlua::Error::runtime(format!("A1.{name} argument {} must be {want}", index + 1))
}

impl Env {
    /// Return the same script handle for a built object wherever it is found.
    fn handle_value(&self, id: Option<EntityId>) -> Value {
        let raw = id.map_or(0, |id| {
            self.st.borrow().pending.iter().find_map(|(&token, handle)| {
                (handle.state.get() == SpawnStatus::Resolved(id)).then_some(token)
            }).unwrap_or(id.0)
        });
        Value::Integer(i64::from(raw))
    }

    /// The entity a pending-spawn token stands for.
    pub fn token(&self, raw: u32) -> Option<Result<EntityId, &'static str>> {
        if raw < TOKEN_BASE {
            return None;
        }
        let st = self.st.borrow();
        let Some(handle) = st.pending.get(&raw).cloned() else {
            return Some(Err("is not a known pending object"));
        };
        Some(match handle.state.get() {
            SpawnStatus::Resolved(id) => Ok(id),
            SpawnStatus::Failed => {
                // Kept (not removed): `IsValid` still sees the token as failed.
                Err("could not be built (the spawn failed)")
            }
            SpawnStatus::Queued | SpawnStatus::Submitted(_) => Err(STILL_BEING_BUILT),
        })
    }

    fn parse_one(&self, name: &str, index: usize, kind: char, v: &Value) -> mlua::Result<A> {
        let finite = |v: &Value| match v {
            Value::Integer(n) => Some(*n as f64),
            Value::Number(n) if n.is_finite() && n.abs() < 2_147_483_648.0 => Some(*n),
            _ => None,
        };
        match kind {
            'h' => {
                let raw = whole(v)
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| bad(name, index, "an unsigned integer handle"))?;
                match self.token(raw) {
                    None => Ok(A::Handle(EntityId(raw))),
                    Some(Ok(id)) => Ok(A::Handle(id)),
                    Some(Err(why)) => Err(mlua::Error::runtime(format!("A1.{name} argument {}: object {why}", index + 1))),
                }
            }
            // A handle that may name nothing: a pending or failed spawn is "no object".
            'H' => {
                let raw = whole(v)
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| bad(name, index, "an unsigned integer handle"))?;
                Ok(A::Handle(match self.token(raw) {
                    None => EntityId(raw),
                    Some(Ok(id)) => id,
                    Some(Err(_)) => EntityId::NONE,
                }))
            }
            'i' => whole(v)
                .filter(|n| i32::try_from(*n).is_ok())
                .map(A::Int)
                .ok_or_else(|| bad(name, index, "a signed 32-bit integer")),
            'f' => finite(v).map(A::Num).ok_or_else(|| bad(name, index, "a finite number")),
            // A number that keeps its Lua subtype (integer or float).
            'n' => match v {
                Value::Integer(n) if i32::try_from(*n).is_ok() => Ok(A::Int(*n)),
                _ => finite(v).map(A::Num).ok_or_else(|| bad(name, index, "a finite number")),
            },
            'b' => match v {
                Value::Boolean(b) => Ok(A::Bool(*b)),
                _ => Err(bad(name, index, "a boolean")),
            },
            's' | 'S' => match v {
                Value::String(s) => {
                    let s = s.to_str().map_err(|_| bad(name, index, "a UTF-8 string"))?;
                    if s.contains('\0') {
                        return Err(bad(name, index, "a string without NUL"));
                    }
                    Ok(A::Str(s.to_owned()))
                }
                Value::Nil if kind == 'S' => Ok(A::Nil),
                _ => Err(bad(name, index, if kind == 'S' { "a string or nil" } else { "a string" })),
            },
            'v' => match v {
                Value::Table(t) => {
                    let get = |k: &str| t.raw_get::<Value>(k).ok().and_then(|v| finite(&v));
                    match (get("x"), get("y"), get("z")) {
                        (Some(x), Some(y), Some(z)) => Ok(A::Vec(to_vec3(x, y, z))),
                        _ => Err(bad(name, index, "a Vector with finite x, y and z")),
                    }
                }
                _ => Err(bad(name, index, "a Vector")),
            },
            other => unreachable!("argument kind {other}"),
        }
    }

    /// Parse `args` against the first overload that accepts them. When none
    /// does, the error is the best-matching overload's: the one whose failing
    /// argument is the furthest along, and on a tie the one whose failing
    /// argument has the right Lua type but an unusable value (out of range, a
    /// handle still being built) over one with the wrong type; then the first declared.
    pub fn parse(&self, name: &str, specs: &[&str], args: &MultiValue) -> mlua::Result<(usize, Vec<A>)> {
        let mut best: Option<((usize, bool), mlua::Error)> = None;
        for (n, spec) in specs.iter().enumerate() {
            if spec.len() != args.len() {
                continue;
            }
            let mut values = Vec::with_capacity(args.len());
            let mut failure = None;
            for (i, (k, v)) in spec.chars().zip(args.iter()).enumerate() {
                match self.parse_one(name, i, k, v) {
                    Ok(a) => values.push(a),
                    Err(e) => {
                        let type_fits = lua_type_fits(k, v);
                        failure = Some(((i, type_fits), e));
                        break;
                    }
                }
            }
            match failure {
                None => return Ok((n, values)),
                Some((rank, e)) => {
                    if best.as_ref().is_none_or(|(r, _)| rank > *r) {
                        best = Some((rank, e));
                    }
                }
            }
        }
        let first_error = best.map(|((index, type_fits), e)| {
            if type_fits {
                return e;
            }
            // Several overloads reject this very argument by type: say what they accept together.
            let mut wants: Vec<&str> = Vec::new();
            for spec in specs.iter().filter(|s| s.len() == args.len()) {
                let first_bad = spec.chars().zip(args.iter()).enumerate().find(|(i, (k, v))| self.parse_one(name, *i, *k, v).is_err());
                if let Some((i, (k, _))) = first_bad
                    && i == index
                    && !wants.contains(&kind_name(k))
                {
                    wants.push(kind_name(k));
                }
            }
            if wants.len() > 1 { bad(name, index, &wants.join(" or ")) } else { e }
        });
        Err(first_error.unwrap_or_else(|| {
            let shapes: Vec<String> = specs.iter().map(|s| s.len().to_string()).collect();
            mlua::Error::runtime(format!("A1.{name} requires exactly {} argument(s)", shapes.join(" or ")))
        }))
    }

    /// A live (present, not dying) unit, cloned from the view.
    pub fn unit(&self, name: &str, id: EntityId) -> mlua::Result<sta_sim::view::UnitView> {
        self.ctx
            .borrow()
            .alive(id)
            .cloned()
            .ok_or_else(|| mlua::Error::runtime(format!("A1.{name}: object {} is not alive", id.0)))
    }

    /// The unit an order names: `None` for a handle that names nothing live, which the engine's
    /// order calls ignore. A `BuildObject` token not spawned yet raises.
    pub fn ordered(&self, name: &'static str, id: EntityId) -> mlua::Result<Option<sta_sim::view::UnitView>> {
        let found = self.ctx.borrow().alive(id).cloned();
        if found.is_none() {
            self.ctx.borrow().dead_handle("A1", name, id)?;
        }
        Ok(found)
    }

    pub fn team(&self, name: &str, number: i64) -> mlua::Result<PlayerId> {
        let c = self.ctx.borrow();
        u8::try_from(number)
            .ok()
            .and_then(|n| c.player_numbering.decode(n))
            .filter(|p| p.is_player() || *p == sta_sim::world::NEUTRAL)
            .ok_or_else(|| mlua::Error::runtime(format!("A1.{name} requires a valid team number")))
    }

    /// A team filter where -1 means any team.
    pub fn team_filter(&self, name: &str, number: i64) -> mlua::Result<Option<PlayerId>> {
        if number == -1 { Ok(None) } else { self.team(name, number).map(Some) }
    }

    /// Queue `Presentation::Call` named `A1.<name>`.
    pub fn call(&self, name: &str, args: Vec<Arg>) -> mlua::Result<()> {
        self.present(name, Presentation::Call { name: format!("A1.{name}"), args })
    }

    pub fn present(&self, name: &str, p: Presentation) -> mlua::Result<()> {
        self.ctx
            .borrow_mut()
            .try_push(PlayerId::SCRIPT, CommandKind::Edit(Edit::Present(p)))
            .map(|_| ())
            .map_err(|reason| mlua::Error::runtime(format!("A1.{name}: {reason}")))
    }

    pub fn edit(&self, name: &str, e: Edit) -> mlua::Result<()> {
        self.ctx
            .borrow_mut()
            .try_push(PlayerId::SCRIPT, CommandKind::Edit(e))
            .map(|_| ())
            .map_err(|reason| mlua::Error::runtime(format!("A1.{name}: {reason}")))
    }

    /// A write with no simulation seam: retained as a call, counted, not applied.
    pub fn gap(&self, name: &str, why: &str, args: Vec<Arg>) -> mlua::Result<()> {
        self.call(name, args)?;
        self.ctx.borrow_mut().unsupported(&format!("A1.{name}: {why}"));
        Ok(())
    }

    /// A query with no data behind it.
    pub fn no_data(&self, name: &str, why: &str) -> mlua::Error {
        self.ctx.borrow_mut().unsupported(&format!("A1.{name}: {why}"));
        mlua::Error::runtime(format!("A1.{name} is not available: {why}"))
    }

    /// The points of `A1.paths[path]`; an absent name is a host gap.
    pub fn path(&self, lua: &Lua, name: &str, path: &str) -> mlua::Result<Vec<Vec3>> {
        match self.find_path(lua, name, path)? {
            Some(points) => Ok(points),
            None => Err(self.no_data(name, &format!("path '{path}' is not in A1.paths (the host fills it from the map)"))),
        }
    }

    /// The points of `A1.paths[path]`; `None` when the map has no path of that
    /// name (LUA-18). The engine's lookup then returns null and the calls that
    /// look a path up do nothing; the stock scripts name such paths (a path of
    /// another map). A path of no points is still a gap.
    /// The uncounted note for a no-op lookup of a path the map lacks. Only the calls that
    /// do nothing write it; the strict `path()` callers raise and count instead.
    pub fn note_absent(&self, name: &str, path: &str) {
        self.ctx.borrow_mut().note_absent_path(format!("absent path '{path}' (A1.{name})"));
    }

    pub fn find_path(&self, lua: &Lua, name: &str, path: &str) -> mlua::Result<Option<Vec<Vec3>>> {
        let missing = || {
            self.no_data(name, &format!("path '{path}' is not in A1.paths (the host fills it from the map)"))
        };
        let a1: Table = lua.globals().raw_get("A1")?;
        let Value::Table(paths) = a1.raw_get::<Value>("paths")? else { return Err(missing()) };
        let points = match paths.raw_get::<Value>(path)? {
            Value::Table(t) => t,
            _ => {
                let mut found = Vec::new();
                for pair in paths.pairs::<Value, Value>() {
                    if let (Value::String(k), Value::Table(t)) = pair?
                        && k.to_str().is_ok_and(|k| k.eq_ignore_ascii_case(path))
                    {
                        found.push(t);
                    }
                }
                match found.len() {
                    1 => found.remove(0),
                    0 => return Ok(None),
                    _ => return Err(self.no_data(name, &format!("path '{path}' is ambiguous in A1.paths"))),
                }
            }
        };
        let mut out = Vec::new();
        for entry in points.sequence_values::<Table>() {
            let p = entry?;
            let get = |k: &str| p.raw_get::<f64>(k).ok().filter(|v| v.is_finite());
            match (get("x"), get("y"), get("z")) {
                (Some(x), Some(y), Some(z)) => out.push(to_vec3(x, y, z)),
                _ => return Err(mlua::Error::runtime(format!("A1.{name}: path '{path}' has a malformed point"))),
            }
        }
        if out.is_empty() {
            return Err(missing());
        }
        Ok(Some(out))
    }

    pub fn path_point(&self, lua: &Lua, name: &str, path: &str, index: i64) -> mlua::Result<Vec3> {
        let points = self.path(lua, name, path)?;
        usize::try_from(index)
            .ok()
            .and_then(|i| points.get(i).copied())
            .ok_or_else(|| mlua::Error::runtime(format!("A1.{name}: path '{path}' has no point {index}")))
    }

    /// Point `index` (0-based) of the path, or `None` when the map has no such
    /// path or the path has no such point (`GetLocation`, LUA-18).
    pub fn find_path_point(&self, lua: &Lua, name: &str, path: &str, index: i64) -> mlua::Result<Option<Vec3>> {
        let Some(points) = self.find_path(lua, name, path)? else {
            self.note_absent(name, path);
            return Ok(None);
        };
        let point = usize::try_from(index).ok().and_then(|i| points.get(i).copied());
        if point.is_none() {
            self.ctx.borrow_mut().note_absent_path(format!("path '{path}' point {index} out of range (A1.{name})"));
        }
        Ok(point)
    }
}

/// Bind one DLL-named function.
pub(super) fn def(
    lua: &Lua,
    env: &Env,
    name: &'static str,
    specs: &'static [&'static str],
    f: impl Fn(&Lua, &Env, usize, &[A]) -> mlua::Result<Value> + 'static,
) -> mlua::Result<Function> {
    let env = env.clone();
    lua.create_function(move |lua, args: MultiValue| {
        let (overload, values) = env.parse(name, specs, &args)?;
        f(lua, &env, overload, &values)
    })
}

/// The `A2` function of the same operation, under the `A1` name: pending
/// handles are resolved first and errors name `A1`.
pub(super) fn alias(lua: &Lua, env: &Env, a2: &Table, name: &'static str) -> mlua::Result<Function> {
    alias_as(lua, env, a2, name, name)
}

/// [`alias`] under another A1 name (errors are reported under it).
fn alias_as(lua: &Lua, env: &Env, a2: &Table, name: &'static str, a2_name: &'static str) -> mlua::Result<Function> {
    // Existence queries treat a pending or failed spawn as "no such object".
    let lenient = matches!(name, "Exists" | "DoesNotExist" | "IsAlive" | "IsCompromised" | "IsDerelict");
    let f: Function = a2.get(a2_name)?;
    let env = env.clone();
    lua.create_function(move |_, args: MultiValue| {
        let mut mapped = Vec::with_capacity(args.len());
        // Every aliased call takes its object handle first; no other argument is one, except
        // the second object of `GetAttackLocation`.
        for (position, v) in args.into_iter().enumerate() {
            let object = position == 0 || (position == 1 && name == "GetAttackLocation");
            let resolved = match &v {
                Value::Integer(n) if object => u32::try_from(*n).ok().and_then(|raw| env.token(raw)),
                _ => None,
            };
            mapped.push(match resolved {
                Some(Ok(id)) => Value::Integer(i64::from(id.0)),
                // A pending spawn has an object in the engine (crewed, so not derelict): no constant.
                Some(Err(why)) if lenient && !(name == "IsDerelict" && why == STILL_BEING_BUILT) => Value::Integer(0),
                Some(Err(why)) => {
                    return Err(mlua::Error::runtime(format!("A1.{name}: object {why}")));
                }
                None => v,
            });
        }
        f.call::<MultiValue>(MultiValue::from_vec(mapped)).map_err(|e| {
            let e = rename_error(e);
            mlua::Error::runtime(e.to_string().replace(&format!("A1.{a2_name}"), &format!("A1.{name}")))
        })
    })
}

/// An `A2` binding's error, reported under the `A1` name.
fn rename_error(e: mlua::Error) -> mlua::Error {
    let mut e = &e;
    while let mlua::Error::CallbackError { cause, .. } = e {
        e = cause;
    }
    let message = match e {
        mlua::Error::RuntimeError(m) => m.clone(),
        other => other.to_string(),
    };
    mlua::Error::runtime(message.replace("A2.", "A1."))
}

pub(super) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let env = Env { ctx: ctx.clone(), st: Rc::new(RefCell::new(State::default())) };
    let a2: Table = lua.globals().raw_get("A2")?;
    let table = lua.create_table()?;
    // The map's named paths, shared with `A2.paths` (filled from the map, CON-47).
    let paths = match a2.raw_get::<Value>("paths")? {
        Value::Table(t) => t,
        _ => lua.create_table()?,
    };
    table.set("paths", paths)?;
    objects::install(lua, &env, &a2, &table)?;
    orders::install(lua, &env, &table)?;
    teams::install(lua, &env, &a2, &table)?;
    presentation::install(lua, &env, &a2, &table)?;
    seams::install(lua, &env, &a2, &table)?;
    // LUA-30: replace the seam-gap bindings of the same names (before `hold` wraps the table).
    subsystems::install(lua, &env, &table)?;
    // GetAttackLocation: shared geometry with Armada I's missing-object and placement rules.
    table.set("GetAttackLocation", alias(lua, &env, &a2, "GetAttackLocation")?)?;
    replace_object::install(lua, &env, &table)?;
    // B7a: the searches and counts no stock mission imports.
    searches::install(lua, &env, &table)?;
    warp::install(lua, &env, &a2, &table)?;
    wormholes::install(lua, &env, &table)?;
    // SIM-68: the shield-percent calls on the Armada I pool (before `hold` wraps the table).
    pool::install(lua, &env, &table)?;
    unit_state::install(lua, &env, &table)?;
    // #2028 B7b: calls for mods and documented no-ops (after `orders` and `presentation`).
    mod_actions::install(lua, &env, &a2, &table)?;
    hold::install(lua, &env, &table)?;
    // Outside the held-call and order-gate wrappers: `Patrol` makes its path loop whatever its unit.
    mod_actions::mark_patrol_paths(lua, &table)?;
    lua.globals().raw_set("A1", table)?;
    Ok(())
}
