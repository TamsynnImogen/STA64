//! DLL-named object creation, searches and flags (LUA-05 step 2).
//!
//! `BuildObject`, `SetSpecialForcesFlag`, `RecruitSpecialForces`,
//! `GetNearestObjectNearPosition` / `NearMe`, `GetFirstCraft`, the
//! `GetLocation(path, index)` overload, `DestroyCritical`, `ExplodeNow`,
//! `SetCanBeDecommissioned`, `DisableShieldGenerator`, scripted wormholes and the
//! transwarp gate queries.
//!
//! # Handles
//!
//! `BuildObject` queues a SCRIPT spawn and returns a pending handle
//! (`TOKEN_BASE + request`, the same range as the `A1` table). [`finish`] wraps
//! every function of the `A2` table so that a token which has a spawn receipt
//! is replaced by the real entity id before the call; an unresolved token is
//! passed on unchanged and so names no live object (`Exists` false, others
//! raise) until the next tick delivers the receipt. `finish` must run after
//! every other module has registered its functions.
//!
//! # Same-tick use of a built object
//!
//! Rule (exe, static): `BuildObject` creates the object at once (the class's
//! build function, then the world's add) and returns its handle, so a script
//! may order the new object in the same call sequence. STA64 builds objects
//! through the sim's command queue, which delivers the receipt one tick later
//! (a synchronous spawn would be a sim seam, not made here). A void order or
//! setter named in `DEFERRED_ON_PENDING` that is given a still-pending handle
//! is held and replayed when the host delivers the receipt and the handle
//! resolves (at most one tick later than the original); a failed spawn drops
//! it (the original's handle is 0 then, a no-op). Queries that need the
//! installed object still wait for the receipt. Its queued definition already
//! supplies type, initial hull and impulse speed.
//!
//! # Evidence grades
//!
//! Each rule below is `exe` = read from the executable, static (the
//! `ScriptInterfaceImp` method bodies of the shipped Armada II binary), `args`
//! = read from the 36 stock mission scripts' constant arguments, or `not
//! measured`. Findings are kept outside this repository.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, Fixed, Vec3};
use sta_sim::command::{Edit, Subsystem, TradeResource, WormholeEdit};
use sta_sim::view::UnitFlags;

use super::objects::{handle, integer, live_craft, settable};
use super::queries::craft_family;
use crate::api::PENDING_TOKEN_BASE;
use crate::api::entity_ref::{EntityRef, SpawnHandle, SpawnStatus};
use crate::api::search::{Query, Seen, near, stem, unfinished_named};
use crate::api::{Ctx, Shared, edit_feedback, pos_f64, spawn, special_forces, to_vec3, vector};

/// Handles at or above this are pending spawns (same range as `A1`).
const TOKEN_BASE: u32 = 0x4000_0000;

/// `DestroyCritical` hits with this much damage (exe: the constant it builds).
const CRITICAL_DAMAGE: f64 = 100_000.0;

/// Void orders and setters of an object (all `void` in the executable's
/// `ScriptInterface`, first parameter the object's handle) that wait for a
/// pending `BuildObject` handle. Camera calls that take a handle wait as well.
const DEFERRED_ON_PENDING: &[&str] = &[
    "AI_Attack",
    "AddBillboardEffect",
    "AddToAdLog",
    "AllowAsTarget",
    "Attack",
    "Build",
    "ButItCanBeDerelicted",
    "CenterCamera",
    "CineractiveShot",
    "Cloak",
    "Colonize",
    "CraftCanRecrew",
    "CraftCanRepair",
    "CraftCannotDie",
    "DamageEngines",
    "DamageLifeSupport",
    "DamageSensors",
    "DamageShieldGenerator",
    "DamageWeapons",
    "Decloak",
    "DestroyCritical",
    "DisableEngines",
    "DisableLifeSupport",
    "DisableSensors",
    "DisableShieldGenerator",
    "DisableWeapons",
    "ExplodeNow",
    "EnableLight",
    "GetRepair",
    "Goto",
    "HideObject",
    "ImmediateCloak",
    "LinkWormholes",
    "LoadCargoShip",
    "Mine",
    "Patrol",
    "PointAt",
    "RemoveFromAdLog",
    "RemoveObject",
    "ResetImpulseSpeed",
    "Scout",
    "SearchAndDestroy",
    "SetAngularVelocity",
    "SetCanBeDecommissioned",
    "SetCommandMoveAutonomyLow",
    "SetCommandWhatWhoParamVO",
    "SetCommandWhatWhoVO",
    "SetCommandWhatWhoWhereVO",
    "SetCrew",
    "SetCurrentHealth",
    "SetForceOntoMap",
    "SetGreenAlert",
    "SetImpulseSpeed",
    "SetMaxShields",
    "SetName",
    "SetRace",
    "SetWormholeDeleteOnTransport",
    "SetWormholeExpireOnClose",
    "SetWormholeTeam",
    "SetPerceivedTeam",
    "SetPosition",
    "SetRedAlert",
    "SetShieldPercent",
    "SetSpecialEnergy",
    "SetSpecialForcesFlag",
    "SetYellowAlert",
    "Special_Attack",
    "Stop",
    "StuffIntoWormhole",
    "TransferFlag",
    "TriggerGameEvent",
];

fn camera_sequence(name: &str) -> bool {
    matches!(name, "CenterCamera" | "CineractiveShot" | "CineractiveCameraOffset"
        | "CineractiveConstantSpeed" | "SetCameraZoom" | "CineractiveStart" | "CineractiveEnd")
}

/// A call held until the handles it names are built.
struct Deferred {
    name: String,
    inner: Function,
    args: Vec<Value>,
}

#[derive(Default)]
struct State {
    pending: BTreeMap<u32, Rc<SpawnHandle>>,
    /// Orders given to handles that were still pending, in call order.
    deferred: Vec<Deferred>,
    ctx: Option<Shared>,
}

type St = Rc<RefCell<State>>;

enum Token {
    Id(EntityId),
    Pending,
    Failed,
    Unknown,
}

/// A script value that names a `BuildObject` token (an integer, or an integral float).
fn raw_token(v: &Value) -> Option<u32> {
    let raw = match v {
        Value::Integer(n) => u32::try_from(*n).ok(),
        Value::Number(n) if n.fract() == 0.0 && *n >= 0.0 && *n <= f64::from(u32::MAX) => Some(*n as u32),
        _ => None,
    };
    raw.filter(|r| *r >= TOKEN_BASE)
}

impl State {
    fn token(&self, raw: u32) -> Token {
        match self.pending.get(&raw).map(|h| h.state.get()) {
            None => Token::Unknown,
            Some(SpawnStatus::Resolved(id)) => Token::Id(id),
            Some(SpawnStatus::Failed) => Token::Failed,
            Some(SpawnStatus::Queued | SpawnStatus::Submitted(_)) => Token::Pending,
        }
    }

    /// Whether `v` is a `BuildObject` token whose object is not built yet.
    fn is_pending(&self, v: &Value) -> bool {
        raw_token(v).is_some_and(|r| matches!(self.token(r), Token::Pending))
    }

    /// Whether `v` is a token whose spawn failed.
    fn is_failed(&self, v: &Value) -> bool {
        raw_token(v).is_some_and(|r| matches!(self.token(r), Token::Failed))
    }

    /// A value a script passed in: a resolved token becomes its entity id.
    fn translate(&self, v: Value) -> Value {
        let raw = raw_token(&v);
        match raw.map(|r| self.token(r)) {
            Some(Token::Id(id)) => Value::Integer(i64::from(id.0)),
            _ => v,
        }
    }
}

/// Why a handle that is a `BuildObject` token cannot be used yet: still
/// pending, or its spawn failed. `None` for resolved, unknown and real handles.
pub(super) fn token_problem(lua: &Lua, raw: u32) -> Option<&'static str> {
    if raw < TOKEN_BASE {
        return None;
    }
    let st = lua.app_data_ref::<St>()?;
    match st.borrow().token(raw) {
        Token::Pending => Some("handle is still being built; use it after the next tick"),
        Token::Failed => Some("handle names no object: spawn failed"),
        Token::Id(_) | Token::Unknown => None,
    }
}

/// The requested object data while its spawn receipt is outstanding.
pub(super) fn pending_spawn(lua: &Lua, raw: u32) -> Option<Rc<SpawnHandle>> {
    if raw < TOKEN_BASE {
        return None;
    }
    let st = lua.app_data_ref::<St>()?;
    st.borrow().pending.get(&raw)
        .filter(|handle| matches!(handle.state.get(), SpawnStatus::Queued | SpawnStatus::Submitted(_)))
        .cloned()
}

/// Keep a queued spawn as a pending handle of this table and return it (`BuildObject`,
/// `ReplaceObject`).
pub(super) fn register_pending(lua: &Lua, name: &str, handle: Rc<SpawnHandle>) -> mlua::Result<Value> {
    let st = lua.app_data_ref::<St>().map(|s| s.clone()).ok_or_else(|| mlua::Error::runtime(format!("A2.{name}: no object table")))?;
    let token = u32::try_from(handle.request)
        .ok()
        .and_then(|r| TOKEN_BASE.checked_add(r))
        .ok_or_else(|| mlua::Error::runtime(format!("A2.{name}: spawn handles exhausted")))?;
    st.borrow_mut().pending.insert(token, handle);
    Ok(Value::Integer(i64::from(token)))
}

/// Both hull pools are known as soon as `BuildObject` accepts its definition.
pub(super) fn pending_hull(lua: &Lua, raw: u32) -> Option<(Fixed, Fixed)> {
    let handle = pending_spawn(lua, raw)?;
    Some((handle.hint.hull[0], handle.hint.hull[1]))
}

fn arity(name: &str, args: &MultiValue, n: usize) -> mlua::Result<()> {
    if args.len() == n {
        Ok(())
    } else {
        Err(mlua::Error::runtime(format!("A2.{name} requires exactly {n} argument(s)")))
    }
}

fn bad(name: &str, index: usize, want: &str) -> mlua::Error {
    mlua::Error::runtime(format!("A2.{name} argument {} must be {want}", index + 1))
}

fn signed(name: &str, args: &MultiValue, i: usize) -> mlua::Result<i64> {
    match &args[i] {
        Value::Integer(n) if i32::try_from(*n).is_ok() => Ok(*n),
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 2_147_483_648.0 => Ok(*n as i64),
        _ => Err(bad(name, i, "a signed 32-bit integer")),
    }
}

fn number(name: &str, args: &MultiValue, i: usize) -> mlua::Result<f64> {
    match &args[i] {
        Value::Integer(n) => Ok(*n as f64),
        Value::Number(n) if n.is_finite() => Ok(*n),
        _ => Err(bad(name, i, "a finite number")),
    }
}

fn boolean(name: &str, args: &MultiValue, i: usize) -> mlua::Result<bool> {
    match &args[i] {
        Value::Boolean(b) => Ok(*b),
        _ => Err(bad(name, i, "a boolean")),
    }
}

/// A `char*`: a string, or nil / 0 for the null pointer.
fn text(name: &str, args: &MultiValue, i: usize) -> mlua::Result<Option<String>> {
    match &args[i] {
        Value::Nil | Value::Integer(0) => Ok(None),
        Value::Number(n) if *n == 0.0 => Ok(None),
        Value::String(s) => {
            let s = s.to_str().map_err(|_| bad(name, i, "a UTF-8 string"))?;
            if s.contains('\0') {
                return Err(bad(name, i, "a string without NUL"));
            }
            Ok(Some(s.to_owned()))
        }
        _ => Err(bad(name, i, "a string, nil or 0")),
    }
}

fn vec3_arg(name: &str, args: &MultiValue, i: usize) -> mlua::Result<(f64, f64, f64)> {
    let Value::Table(t) = &args[i] else { return Err(bad(name, i, "a Vector")) };
    let get = |k: &str| t.get::<Value>(k).ok().and_then(|v| match v {
        Value::Integer(n) => Some(n as f64),
        Value::Number(n) if n.is_finite() => Some(n),
        _ => None,
    });
    match (get("x"), get("y"), get("z")) {
        (Some(x), Some(y), Some(z)) => Ok((x, y, z)),
        _ => Err(bad(name, i, "a Vector with finite x, y and z")),
    }
}

/// `name(id, number)` queued as the typed edit `make` builds.
fn float_edit(lua: &Lua, ctx: &Shared, name: &'static str, label: &'static str, make: fn(EntityId, Fixed) -> Edit) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        arity(name, &args, 2)?;
        let value = number(name, &args, 1)?;
        if !value.is_finite() {
            return Err(bad(name, 1, "a finite number"));
        }
        let id = EntityId(integer(name, &args[0])?);
        if !settable(&c, name, id)? {
            return Ok(());
        }
        edit_feedback::queue(&mut c.borrow_mut(), label, make(id, Fixed::from_f64(value)))
    })
}

/// `name(id, points)`: damage to one system. It runs the original's damage routine, so the human player's craft and
/// stations take it on the mission's level, as any hit (read from the executable, static); the routine's other factor,
/// the match's damage modifier, is one in every mission. Negative points mend and are not scaled.
fn system_damage(lua: &Lua, ctx: &Shared, name: &'static str, label: &'static str, system: Subsystem) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        arity(name, &args, 2)?;
        let value = number(name, &args, 1)?;
        if !value.is_finite() {
            return Err(bad(name, 1, "a finite number"));
        }
        let id = EntityId(integer(name, &args[0])?);
        if !settable(&c, name, id)? {
            return Ok(());
        }
        let mut c = c.borrow_mut();
        let points = Fixed::from_f64(value);
        let points = c.view.owner_of(id).map_or(points, |owner| c.view.script_reads.damage_on_level(owner, points));
        edit_feedback::queue(&mut c, label, Edit::SubsystemDamage(id, system, points))
    })
}

/// `name(id, bool)` queued as the typed edit `make` builds; nothing for a handle
/// that is absent or dying.
fn bool_edit(lua: &Lua, ctx: &Shared, name: &'static str, label: &'static str, make: fn(EntityId, bool) -> Edit) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        arity(name, &args, 2)?;
        let on = boolean(name, &args, 1)?;
        let id = EntityId(integer(name, &args[0])?);
        if c.borrow().alive(id).is_some() {
            edit_feedback::queue(&mut c.borrow_mut(), label, make(id, on))?;
        }
        Ok(Value::Nil)
    })
}

fn path_error(c: &Shared, name: &str, why: String) -> mlua::Error {
    let why = format!("A2.{name}: {why}");
    c.borrow_mut().unsupported(&why);
    mlua::Error::runtime(why)
}

/// The table of `A2.paths[path]`. The engine's path lookup is exact and case-sensitive (read
/// from the executable, static), so a name that differs only in case finds nothing.
pub(super) fn lookup_path(paths: &Table, path: &str) -> mlua::Result<Option<Table>> {
    match paths.raw_get::<Value>(path)? {
        Value::Table(t) => Ok(Some(t)),
        _ => Ok(None),
    }
}

/// Point `index` (0-based) of `A2.paths[path]`, a table the host fills from
/// the map. `Ok(None)` when the map has no such path (the engine's lookup is
/// null: `BuildObject` returns 0, `GetLocation` a default vector) or the path
/// has no such point; a path of no points has no point at any index.
fn path_point(lua: &Lua, ctx: &Shared, name: &str, path: &str, index: i64) -> mlua::Result<Option<(f64, f64, f64)>> {
    let a2: Table = lua.globals().raw_get("A2")?;
    let Value::Table(paths) = a2.raw_get::<Value>("paths")? else {
        return Err(path_error(ctx, name, "A2.paths is missing".into()));
    };
    let Some(points) = lookup_path(&paths, path)? else {
        ctx.borrow_mut().note_absent_path(format!("absent path '{path}' (A2.{name})"));
        return Ok(None);
    };
    let slot = usize::try_from(index).ok();
    let entry = slot.map(|s| points.raw_get::<Value>(s + 1)).transpose()?.unwrap_or(Value::Nil);
    let p = match entry {
        Value::Table(p) => p,
        Value::Nil => {
            ctx.borrow_mut().note_absent_path(format!("path '{path}' point {index} out of range (A2.{name})"));
            return Ok(None);
        }
        _ => return Err(path_error(ctx, name, format!("path '{path}' has a malformed point"))),
    };
    let get = |k: &str| p.raw_get::<f64>(k).ok().filter(|v| v.is_finite());
    match (get("x"), get("y"), get("z")) {
        (Some(x), Some(y), Some(z)) => Ok(Some((x, y, z))),
        _ => Err(path_error(ctx, name, format!("path '{path}' has a malformed point"))),
    }
}

/// Real owner of `u` as the script's team number.
fn team_number(c: &Ctx, owner: sta_core::PlayerId) -> Option<i64> {
    c.player_numbering.encode(owner).map(i64::from)
}

struct Search<'a> {
    center: (f64, f64, f64),
    /// Negative: unlimited.
    radius: f64,
    /// Negative: any team.
    team: i64,
    odf: &'a Option<String>,
    /// Also require the perceived team to match.
    perceived: bool,
    exclude: Option<EntityId>,
    /// A non-negative mask: only these objects (see `near_mask`).
    visible: Option<&'a std::collections::BTreeSet<EntityId>>,
}

/// The nearest live unit (exe: GetNearestObjectNearPosition). Squared XZ
/// distance, limit inclusive, and a tie goes to the later unit in the view
/// (the executable replaces on `<=`; its list order is taken as ascending id,
/// not measured). A derelict craft is skipped (read from the executable, static;
/// the view's crew pair stands in for the engine's latch, `derelict::latched`);
/// a non-negative mask argument is `near_mask`.
fn nearest(c: &Ctx, q: &Search) -> Option<EntityId> {
    let mut best = if q.radius >= 0.0 { q.radius * q.radius } else { f64::INFINITY };
    let mut found = None;
    for u in &c.view.units {
        if u.flags.contains(UnitFlags::DYING) || q.exclude == Some(u.id) || super::conditions::derelict::latched(u) {
            continue;
        }
        if q.visible.is_some_and(|v| !v.contains(&u.id)) {
            continue;
        }
        if q.team >= 0 {
            if team_number(c, u.owner) != Some(q.team) {
                continue;
            }
            if q.perceived
                && c.view.perceived_owner(u.id).and_then(|p| team_number(c, p)) != Some(q.team)
            {
                continue;
            }
        }
        if let Some(odf) = q.odf
            && (odf.is_empty() || !stem(&c.odf_name(u)).eq_ignore_ascii_case(stem(odf)) || unfinished_named(u, Some(odf)))
        {
            continue;
        }
        let p = pos_f64(u.pos);
        let d = {
            let (dx, dz) = (q.center.0 - p.0, q.center.2 - p.2);
            dx * dx + dz * dz
        };
        if d <= best {
            best = d;
            found = Some(u.id);
        }
    }
    found
}

fn id_value(id: Option<EntityId>) -> Value {
    Value::Integer(id.map_or(0, |id| i64::from(id.0)))
}

/// A live unit as a script handle argument, or an error naming the call.
pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let st: St = Rc::new(RefCell::new(State::default()));
    st.borrow_mut().ctx = Some(ctx.clone());
    let _ = lua.set_app_data(st.clone());

    // BuildObject(odf, team, path, index) and
    // BuildObject(odf, team, object, dx, dy, dz): queue a SCRIPT spawn and
    // return a pending handle. Rules (exe): the path form places the object at
    // point `index` of the path with identity orientation and returns 0 when
    // the point does not exist. A path missing from `A2.paths` raises here and
    // is counted (host data is missing); what the engine does for a missing
    // path is not measured. The object form places it at the
    // object's frame offset by (dx, dy, dz). A failed creation returns 0.
    // Not measured: the object form's rotation convention, so a non-zero
    // offset raises (the stock call passes zeros). Heading is the spawn
    // default (+Z).
    let (c, s) = (ctx.clone(), st.clone());
    table.set(
        "BuildObject",
        lua.create_function(move |lua, args: MultiValue| {
            let name = "BuildObject";
            if args.len() != 4 && args.len() != 6 {
                return Err(mlua::Error::runtime("A2.BuildObject requires exactly 4 or 6 argument(s)"));
            }
            let odf = text(name, &args, 0)?.filter(|s| !s.is_empty()).ok_or_else(|| bad(name, 0, "an ODF name"))?;
            let team = signed(name, &args, 1)?;
            let owner = {
                let c = c.borrow();
                u8::try_from(team)
                    .ok()
                    .and_then(|t| c.player_numbering.decode(t))
                    .filter(|p| p.is_player() || *p == sta_sim::world::NEUTRAL)
                    .ok_or_else(|| mlua::Error::runtime("A2.BuildObject requires a valid team number"))?
            };
            let (pos, heading) = if args.len() == 4 {
                let path = text(name, &args, 2)?.ok_or_else(|| bad(name, 2, "a path name"))?;
                let index = signed(name, &args, 3)?;
                match path_point(lua, &c, name, &path, index)? {
                    Some((x, y, z)) => (to_vec3(x, y, z), (Fixed::ZERO, Fixed::ONE)),
                    None => return Ok(Value::Integer(0)),
                }
            } else {
                let reference = EntityId(integer(name, &args[2])?);
                let offset = to_vec3(number(name, &args, 3)?, number(name, &args, 4)?, number(name, &args, 5)?);
                let c = c.borrow();
                let pending = pending_spawn(lua, reference.0);
                let Some(unit) = c.alive(reference).or_else(|| pending.as_ref().map(|handle| &handle.hint)) else {
                    return Ok(Value::Integer(0));
                };
                // Native Armada II transforms the offset by the reference
                // entity and points the new unit back at the reference (static).
                let origin = c.placed(unit.id, unit.pos);
                let (hx, hz) = unit.heading;
                let dx = offset.x * hz + offset.z * hx;
                let dz = offset.z * hz - offset.x * hx;
                let pos = Vec3 { x: origin.x + dx, y: origin.y + offset.y, z: origin.z + dz };
                (pos, sta_sim::world::unit_heading((-dx, -dz)))
            };
            let mut cx = c.borrow_mut();
            let Some(key) = cx.content.as_ref().and_then(|db| db.key(stem(&odf))) else {
                cx.unsupported(&format!("A2.BuildObject: unknown ODF '{odf}'"));
                return Ok(Value::Integer(0));
            };
            let queued = spawn::queue_spawn_facing(&mut cx, key, owner, pos, heading).map_err(mlua::Error::runtime)?;
            let EntityRef::Spawn(handle) = queued else {
                return Err(mlua::Error::runtime("A2.BuildObject: spawn was not queued"));
            };
            let token = u32::try_from(handle.request)
                .ok()
                .and_then(|r| TOKEN_BASE.checked_add(r))
                .ok_or_else(|| mlua::Error::runtime("A2.BuildObject: spawn handles exhausted"))?;
            s.borrow_mut().pending.insert(token, handle);
            Ok(Value::Integer(i64::from(token)))
        })?,
    )?;

    // int SetSpecialForcesFlag(int, bool). Rule (exe): for a live Craft, store the flag on it
    // and return its handle; anything else returns 0 and does nothing (the executable does not
    // look at production state). The flag is the sim's `Switches.special_forces`
    // (`Edit::SpecialForces`, LUA-28); the script order gate and the AI read it. A pending
    // `BuildObject` token is held and flagged once the object is built (the call returns the
    // token at once, see `finish`).
    let c = ctx.clone();
    table.set(
        "SetSpecialForcesFlag",
        lua.create_function(move |_, args: MultiValue| {
            let name = "SetSpecialForcesFlag";
            arity(name, &args, 2)?;
            let raw = integer(name, &args[0])?;
            let on = boolean(name, &args, 1)?;
            if raw >= TOKEN_BASE {
                // A built token is translated and a pending one held before this call (see
                // `finish`): what is left is an unknown or failed token, no object.
                return Ok(0i64);
            }
            let id = EntityId(raw);
            let valid = {
                let c = c.borrow();
                !special_forces::removed_this_tick(&c, id)
                    && c.alive(id).is_some_and(|u| special_forces::can_flag(&c, u))
            };
            if !valid {
                return Ok(0i64);
            }
            special_forces::queue_flag(&c, "A2.SetSpecialForcesFlag", id, on)?;
            Ok(i64::from(raw))
        })?,
    )?;

    // bool RecruitSpecialForces(char *odf, int team, int &out). Rule (exe): out = 0; the first
    // craft of that team and ODF that is not in production and not yet special forces is
    // flagged and its handle stored in `out`; false (and out 0) when the ODF is null/unknown or
    // none qualifies. Lua has no out parameter: the call returns `ok, handle`; a third argument
    // is accepted and ignored.
    let c = ctx.clone();
    table.set(
        "RecruitSpecialForces",
        lua.create_function(move |_, args: MultiValue| {
            let name = "RecruitSpecialForces";
            if args.len() != 2 && args.len() != 3 {
                return Err(mlua::Error::runtime("A2.RecruitSpecialForces requires exactly 2 or 3 argument(s)"));
            }
            let odf = text(name, &args, 0)?;
            let team = signed(name, &args, 1)?;
            let found = match odf.filter(|o| !o.is_empty()) {
                Some(odf) => {
                    special_forces::recruit(&c, "A2.RecruitSpecialForces", &odf, |c, u| team_number(c, u.owner) == Some(team))?
                }
                None => None,
            };
            Ok((found.is_some(), found.map_or(0, |id| i64::from(id.0))))
        })?,
    )?;

    // int GetNearestObjectNearPosition(Vector, radius, team, odf, mask,
    // perceived, exclude). Rules (exe): see `nearest`; radius < 0 is
    // unlimited, team < 0 any team, a null odf any ODF, `perceived` also
    // requires the perceived team to match, `exclude` is a handle to skip
    // (0 none). A mask >= 0 is a team number the candidate must be visible to
    // (`near_mask`, LUA-36); -1 does not filter.
    let c = ctx.clone();
    table.set(
        "GetNearestObjectNearPosition",
        lua.create_function(move |_, args: MultiValue| {
            let name = "GetNearestObjectNearPosition";
            arity(name, &args, 7)?;
            let center = vec3_arg(name, &args, 0)?;
            let radius = number(name, &args, 1)?;
            let team = signed(name, &args, 2)?;
            let odf = text(name, &args, 3)?;
            let mask = signed(name, &args, 4)?;
            let perceived = boolean(name, &args, 5)?;
            let exclude = integer(name, &args[6])?;
            let visible = super::near_mask::visible(&c.borrow(), mask);
            let q = Search { center, radius, team, odf: &odf, perceived, exclude: (exclude != 0).then_some(EntityId(exclude)), visible: visible.as_ref() };
            Ok(id_value(nearest(&c.borrow(), &q)))
        })?,
    )?;

    // int GetNearestObjectNearMe(object, radius, team, odf, mask, perceived):
    // GetNearestObjectNearPosition around a live object's position excluding
    // the object itself (exe); 0 when the object is not live.
    let c = ctx.clone();
    table.set(
        "GetNearestObjectNearMe",
        lua.create_function(move |_, args: MultiValue| {
            let name = "GetNearestObjectNearMe";
            arity(name, &args, 6)?;
            let me = EntityId(integer(name, &args[0])?);
            let radius = number(name, &args, 1)?;
            let team = signed(name, &args, 2)?;
            let odf = text(name, &args, 3)?;
            let mask = signed(name, &args, 4)?;
            let perceived = boolean(name, &args, 5)?;
            let c = c.borrow();
            let Some(unit) = c.alive(me) else { return Ok(id_value(None)) };
            let visible = super::near_mask::visible(&c, mask);
            let q = Search { center: pos_f64(unit.pos), radius, team, odf: &odf, perceived, exclude: Some(me), visible: visible.as_ref() };
            Ok(id_value(nearest(&c, &q)))
        })?,
    )?;

    // int GetFirstCraft(void): the first Craft of the world (exe: the first
    // element of the craft list, which every Craft joins in its constructor and
    // leaves in its destructor: ships, stations, `planet`-class planets, mine arrays;
    // its order is taken as creation order, not measured), 0 when there is none. A
    // dying craft is not skipped: the engine's walk has no such test. A building
    // under construction is a separate placeholder object, not a Craft, so it is
    // left out until it is finished (read from the executable, static).
    let c = ctx.clone();
    table.set(
        "GetFirstCraft",
        lua.create_function(move |_, args: MultiValue| {
            arity("GetFirstCraft", &args, 0)?;
            let c = c.borrow();
            let first = c
                .view
                .units
                .iter()
                .filter(|u| u.progress.is_none())
                .find(|u| c.def(u).is_none_or(|d| craft_family(&d.class.0) != Some(false)))
                .map(|u| u.id);
            Ok(id_value(first))
        })?,
    )?;

    // void DestroyCritical(int): exe: the live Craft takes one hit of 100000
    // damage (type 6). Queued as a lethal SCRIPT hull `Damage`; an immortal
    // object keeps one hull (whether the native hit honours that is not
    // measured).
    let c = ctx.clone();
    table.set(
        "DestroyCritical",
        lua.create_function(move |_, args: MultiValue| {
            let Some(id) = live_craft(&c, "DestroyCritical", handle("DestroyCritical", &args, 1)?)? else { return Ok(()) };
            edit_feedback::queue(&mut c.borrow_mut(), "A2.DestroyCritical", Edit::Damage(id, Fixed::from_f64(CRITICAL_DAMAGE)))
        })?,
    )?;

    // void ExplodeNow(int): exe: the Craft's own destroy method runs at once.
    // Queued as a SCRIPT Kill (the sim's only destroy edit; the Destroyed event
    // carries no explosion/removal difference, so this equals RemoveObject).
    // Measured: a craft already dying is gone within a frame (its dying phase
    // ends), and a handle naming nothing does nothing. The engine tests the
    // craft type bit only, with no dying test (read from the executable,
    // static): ships, stations, `planet`-class planets and mine arrays are
    // crafts; any other object (a background planet, an asteroid field, a
    // wormhole) is left alone. A `BuildObject` token that never reached an
    // entity id still raises.
    let c = ctx.clone();
    table.set(
        "ExplodeNow",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("ExplodeNow", &args, 1)?;
            if id.0 >= PENDING_TOKEN_BASE {
                return Err(mlua::Error::runtime(format!("A2.ExplodeNow: object {} is not alive", id.0)));
            }
            let craft = {
                let c = c.borrow();
                c.unit(id).is_some_and(|u| super::queries::engine_craft(&c, u))
            };
            if !craft {
                return Ok(());
            }
            edit_feedback::queue(&mut c.borrow_mut(), "A2.ExplodeNow", Edit::Kill(id))
        })?,
    )?;

    // void SetCanBeDecommissioned(int, bool): exe: stores the bool on the
    // Craft. Queued as the typed `Decommissionable` edit; the sim stores it as a
    // per-craft switch bit (LUA-32; read by decommissioning and tech assimilation).
    let c = ctx.clone();
    table.set(
        "SetCanBeDecommissioned",
        lua.create_function(move |_, args: MultiValue| {
            let name = "SetCanBeDecommissioned";
            arity(name, &args, 2)?;
            let on = boolean(name, &args, 1)?;
            let id = EntityId(integer(name, &args[0])?);
            let Some(id) = live_craft(&c, name, id)? else { return Ok(()) };
            edit_feedback::queue(&mut c.borrow_mut(), "A2.SetCanBeDecommissioned", Edit::Decommissionable(id, on))
        })?,
    )?;

    // void DisableShieldGenerator / DisableLifeSupport / DisableSensors(int, bool): the bool
    // means disabled (the sim edit takes `on`); the sim's subsystem switch (SIM-55) applies
    // them, and a rejection is reported and counted by the edit feedback. Life support and
    // sensors use the same switch as the shield generator (LUA-17, part of LUA-05).
    for (name, label, sub) in [
        ("DisableShieldGenerator", "A2.DisableShieldGenerator", Subsystem::Shields),
        ("DisableLifeSupport", "A2.DisableLifeSupport", Subsystem::LifeSupport),
        ("DisableSensors", "A2.DisableSensors", Subsystem::Sensors),
    ] {
        let c = ctx.clone();
        table.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                arity(name, &args, 2)?;
                let disabled = boolean(name, &args, 1)?;
                let id = EntityId(integer(name, &args[0])?);
                if !settable(&c, name, id)? {
                    return Ok(());
                }
                edit_feedback::queue(&mut c.borrow_mut(), label, Edit::Subsystem(id, sub, !disabled))
            })?,
        )?;
    }

    // GetLocation(path, index): point `index` of the path (exe: the native
    // call reads the path's point array). The one-argument form stays the
    // existing handle query.
    let single: Function = table.get("GetLocation")?;
    let c = ctx.clone();
    table.set(
        "GetLocation",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() != 2 {
                return single.call::<Value>(args);
            }
            let name = "GetLocation";
            let path = text(name, &args, 0)?.ok_or_else(|| bad(name, 0, "a path name"))?;
            let index = signed(name, &args, 1)?;
            // An absent path or point (a path of no points included): the engine returns a fixed
            // default vector (read from the executable, static: the zero vector).
            let p = path_point(lua, &c, name, &path, index)?.unwrap_or(crate::api::ABSENT_PATH_LOCATION);
            Ok(Value::Table(vector(lua, p)?))
        })?,
    )?;

    seams(lua, ctx, table)
}

/// Calls the current sim seam cannot serve, each with the reason.
fn seams(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    // Shield and subsystem damage edits (SIM-55): SetShieldPercent takes a
    // fraction of the maximum (as the Roots missions write `shields = 1.0`),
    // SetMaxShields the new maximum, Damage<System> points of damage.
    table.set("SetShieldPercent", float_edit(lua, ctx, "SetShieldPercent", "A2.SetShieldPercent", Edit::ShieldPercent)?)?;
    table.set("SetMaxShields", float_edit(lua, ctx, "SetMaxShields", "A2.SetMaxShields", Edit::MaxShields)?)?;
    // SIM-58 switches. Each writes one flag in the sim (`Edit::AllowAsTarget` ..
    // `Edit::SpecialForces`); a handle that is absent or dying does nothing, as
    // in the engine. `AllowAsTarget(object, team, allowed)`: the team's craft do
    // not pick the object automatically (explicit attack orders still do).
    let c = ctx.clone();
    table.set(
        "AllowAsTarget",
        lua.create_function(move |_, args: MultiValue| {
            let name = "AllowAsTarget";
            arity(name, &args, 3)?;
            let id = EntityId(integer(name, &args[0])?);
            let team = signed(name, &args, 1)?;
            let allowed = boolean(name, &args, 2)?;
            let player = {
                let c = c.borrow();
                u8::try_from(team).ok().and_then(|n| c.player_numbering.decode(n)).filter(|p| p.is_player()).ok_or_else(|| bad(name, 1, "a player team number"))?
            };
            if c.borrow().alive(id).is_some() {
                edit_feedback::queue(&mut c.borrow_mut(), "A2.AllowAsTarget", Edit::AllowAsTarget { id, player, allowed })?;
            }
            Ok(Value::Nil)
        })?,
    )?;
    let c = ctx.clone();
    table.set("RemoveAllObjects", lua.create_function(move |_, args: MultiValue| {
        arity("RemoveAllObjects", &args, 0)?;
        edit_feedback::queue(&mut c.borrow_mut(), "A2.RemoveAllObjects", Edit::RemoveAllObjects)
    })?)?;
    let c = ctx.clone();
    table.set("RemoveAllCraft", lua.create_function(move |_, args: MultiValue| {
        let name = "RemoveAllCraft";
        arity(name, &args, 2)?;
        let include_starbases = boolean(name, &args, 0)?;
        let team = signed(name, &args, 1)?;
        let mut context = c.borrow_mut();
        let owner = if team == -1 {
            None
        } else {
            let Some(owner) = u8::try_from(team).ok().and_then(|team| context.player_numbering.decode(team)) else { return Ok(()) };
            Some(owner)
        };
        edit_feedback::queue(&mut context, "A2.RemoveAllCraft", Edit::RemoveAllCraft { include_starbases, owner })
    })?)?;
    table.set("CraftCanRepair", bool_edit(lua, ctx, "CraftCanRepair", "A2.CraftCanRepair", Edit::CraftCanRepair)?)?;
    table.set("ButItCanBeDerelicted", bool_edit(lua, ctx, "ButItCanBeDerelicted", "A2.ButItCanBeDerelicted", Edit::DerelictAllowed)?)?;
    table.set("CraftCanRecrew", bool_edit(lua, ctx, "CraftCanRecrew", "A2.CraftCanRecrew", Edit::CanRecrew)?)?;
    table.set("HideObject", bool_edit(lua, ctx, "HideObject", "A2.HideObject", Edit::Hidden)?)?;
    let c = ctx.clone();
    table.set(
        "SetName",
        lua.create_function(move |_, args: MultiValue| {
            let name = "SetName";
            arity(name, &args, 2)?;
            let id = EntityId(integer(name, &args[0])?);
            let mut text = text(name, &args, 1)?.unwrap_or_default();
            // The sim keeps names to MAX_NAME_BYTES: cut at a character boundary.
            while text.len() > sta_sim::switches::MAX_NAME_BYTES {
                text.pop();
            }
            if c.borrow().alive(id).is_some() {
                edit_feedback::queue(&mut c.borrow_mut(), "A2.SetName", Edit::Name(id, text))?;
            }
            Ok(Value::Nil)
        })?,
    )?;
    table.set("DamageEngines", system_damage(lua, ctx, "DamageEngines", "A2.DamageEngines", Subsystem::Engines)?)?;
    table.set("DamageSensors", system_damage(lua, ctx, "DamageSensors", "A2.DamageSensors", Subsystem::Sensors)?)?;
    table.set("DamageLifeSupport", system_damage(lua, ctx, "DamageLifeSupport", "A2.DamageLifeSupport", Subsystem::LifeSupport)?)?;
    table.set("DamageShieldGenerator", system_damage(lua, ctx, "DamageShieldGenerator", "A2.DamageShieldGenerator", Subsystem::Shields)?)?;
    table.set("DamageWeapons", system_damage(lua, ctx, "DamageWeapons", "A2.DamageWeapons", Subsystem::Weapons)?)?;
    // SIM-30: the population as given, no clamp (read from the executable, static); the
    // sim rejects a handle that is not a live producer planet.
    table.set("SetPlanetCivPop", float_edit(lua, ctx, "SetPlanetCivPop", "A2.SetPlanetCivPop", Edit::PlanetPopulation)?)?;
    let c = ctx.clone();
    table.set("StuffIntoWormhole", lua.create_function(move |_, args: MultiValue| {
        let name = "StuffIntoWormhole";
        let gate = handle(name, &args, 2)?;
        let craft = EntityId(integer(name, &args[1])?);
        let mut ctx = c.borrow_mut();
        let is_gate = ctx.alive(gate).and_then(|unit| ctx.def(unit)).is_some_and(|def| def.class.0 == "wormhole_obj");
        let is_craft = ctx.alive(craft).and_then(|unit| ctx.def(unit))
            .is_some_and(|def| sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Craft);
        if is_gate && is_craft {
            edit_feedback::queue(&mut ctx, "A2.StuffIntoWormhole", Edit::Wormhole(WormholeEdit::Stuff(gate, craft)))?;
        }
        Ok(Value::Nil)
    })?)?;
    let c = ctx.clone();
    table.set("LinkWormholes", lua.create_function(move |_, args: MultiValue| {
        let name = "LinkWormholes";
        let first = handle(name, &args, 2)?;
        let second = EntityId(integer(name, &args[1])?);
        let mut ctx = c.borrow_mut();
        let gate = |id| ctx.alive(id).and_then(|unit| ctx.def(unit)).is_some_and(|def| def.class.0 == "wormhole_obj");
        if gate(first) && gate(second) {
            edit_feedback::queue(&mut ctx, "A2.LinkWormholes", Edit::Wormhole(WormholeEdit::Link(first, second)))?;
        }
        Ok(Value::Nil)
    })?)?;
    let c = ctx.clone();
    table.set("SetWormholeTeam", lua.create_function(move |_, args: MultiValue| {
        let name = "SetWormholeTeam";
        let gate = handle(name, &args, 2)?;
        let team = signed(name, &args, 1)?;
        let mut ctx = c.borrow_mut();
        let owner = if team == -1 {
            None
        } else {
            let Some(owner) = u8::try_from(team).ok().and_then(|team| ctx.player_numbering.decode(team)) else { return Ok(Value::Nil) };
            Some(owner)
        };
        if ctx.alive(gate).and_then(|unit| ctx.def(unit)).is_some_and(|def| def.class.0 == "wormhole_obj") {
            edit_feedback::queue(&mut ctx, "A2.SetWormholeTeam", Edit::Wormhole(WormholeEdit::Team(gate, owner)))?;
        }
        Ok(Value::Nil)
    })?)?;
    let c = ctx.clone();
    table.set("SetWormholeDeleteOnTransport", lua.create_function(move |_, args: MultiValue| {
        let name = "SetWormholeDeleteOnTransport";
        let gate = handle(name, &args, 2)?;
        let on = boolean(name, &args, 1)?;
        let mut ctx = c.borrow_mut();
        if ctx.alive(gate).and_then(|unit| ctx.def(unit)).is_some_and(|def| def.class.0 == "wormhole_obj") {
            edit_feedback::queue(&mut ctx, "A2.SetWormholeDeleteOnTransport", Edit::Wormhole(WormholeEdit::DeleteOnTransport(gate, on)))?;
        }
        Ok(Value::Nil)
    })?)?;
    let c = ctx.clone();
    table.set("SetWormholeExpireOnClose", lua.create_function(move |_, args: MultiValue| {
        let name = "SetWormholeExpireOnClose";
        let gate = handle(name, &args, 1)?;
        let mut ctx = c.borrow_mut();
        if ctx.alive(gate).and_then(|unit| ctx.def(unit)).is_some_and(|def| def.class.0 == "wormhole_obj") {
            edit_feedback::queue(&mut ctx, "A2.SetWormholeExpireOnClose", Edit::Wormhole(WormholeEdit::ExpireOnClose(gate)))?;
        }
        Ok(Value::Nil)
    })?)?;
    let c = ctx.clone();
    table.set("LoadCargoShip", lua.create_function(move |_, args: MultiValue| {
        let name = "LoadCargoShip";
        let ship = handle(name, &args, 2)?;
        let resource = i32::try_from(signed(name, &args, 1)?).ok().and_then(TradeResource::from_native);
        let mut ctx = c.borrow_mut();
        if let Some(resource) = resource
            && ctx.alive(ship).and_then(|unit| ctx.def(unit)).is_some_and(|def| {
                def.class.0 == "cargo_ship" && def.trade_cargo_capacity.is_some_and(|amount| amount > Fixed::ZERO)
            })
        {
            edit_feedback::queue(&mut ctx, "A2.LoadCargoShip", Edit::LoadTradeCargo(ship, resource))?;
        }
        Ok(Value::Nil)
    })?)?;
    // Transwarp gates (`isTranswarpGate`, read from the executable, static): the same queries as Armada I.
    // A handle that names no live object answers 0.
    for (name, query) in [
        ("GetTranswarpExitWormhole", crate::api::transwarp::exit_wormhole as fn(&Ctx, EntityId) -> Option<EntityId>),
        ("GetNearestTranswarpGate", crate::api::transwarp::nearest_gate),
    ] {
        let c = ctx.clone();
        table.set(name, lua.create_function(move |_, args: MultiValue| {
            let id = handle(name, &args, 1)?;
            let ctx = c.borrow();
            ctx.note_query(id, name);
            Ok(query(&ctx, id).map_or(0, |found| found.0))
        })?)?;
    }
    let c = ctx.clone();
    table.set("GetNearestShipyard", lua.create_function(move |_, args: MultiValue| {
        let name = "GetNearestShipyard";
        let origin = handle(name, &args, 3)?;
        let team = signed(name, &args, 1)?;
        let include_derelict = boolean(name, &args, 2)?;
        let ctx = c.borrow();
        ctx.note_query(origin, name);
        let Some(origin) = ctx.alive(origin) else { return Ok(0) };
        let Some(owner) = u8::try_from(team).ok().and_then(|team| ctx.player_numbering.decode(team)).filter(|id| id.is_player()) else { return Ok(0) };
        let query = Query {
            center: pos_f64(origin.pos), radius: 1e15, owner: Some(owner), odf: None,
            exclude: EntityId::NONE, seen_by: Some(Seen::OwnScan(owner)), unfinished_named: false,
        };
        let yard = near(&ctx, &query).into_iter().find(|unit| {
            ctx.def(unit).is_some_and(|def| matches!(def.class.0.as_str(), "shipyard" | "buildyard"))
                && (include_derelict || !super::conditions::derelict::latched(unit))
        });
        Ok(yard.map_or(0, |yard| yard.id.0))
    })?)?;
    Ok(())
}

/// What a handle names now: an entity (a built `BuildObject` token is its entity), a spawn still
/// being built, or nothing (a token whose spawn failed or that this table never gave out).
pub(super) enum Named {
    Id(EntityId),
    Pending(Rc<SpawnHandle>),
    Nothing,
}

pub(super) fn named(lua: &Lua, raw: u32) -> Named {
    if raw < TOKEN_BASE {
        return Named::Id(EntityId(raw));
    }
    let Some(st) = lua.app_data_ref::<St>() else { return Named::Nothing };
    let st = st.borrow();
    match st.pending.get(&raw) {
        Some(handle) => match handle.state.get() {
            SpawnStatus::Resolved(id) => Named::Id(id),
            SpawnStatus::Queued | SpawnStatus::Submitted(_) => Named::Pending(handle.clone()),
            SpawnStatus::Failed => Named::Nothing,
        },
        None => Named::Nothing,
    }
}

/// Run the held calls whose handles are built (in the order they were made); a
/// call on a failed spawn is dropped, one on a handle still pending stays.
fn replay(st: &St) {
    if st.borrow().deferred.is_empty() {
        return;
    }
    let held = std::mem::take(&mut st.borrow_mut().deferred);
    let mut waiting: Vec<Deferred> = Vec::new();
    for d in held {
        let camera = camera_sequence(&d.name);
        let (pending, failed) = {
            let s = st.borrow();
            (d.args.iter().any(|v| s.is_pending(v)), d.args.iter().any(|v| s.is_failed(v)))
        };
        if pending || camera && waiting.iter().any(|call| camera_sequence(&call.name)) {
            waiting.push(d);
        } else if !failed || camera {
            let args: MultiValue = d.args.into_iter().map(|v| {
                let s = st.borrow();
                if camera && s.is_failed(&v) { Value::Integer(0) } else { s.translate(v) }
            }).collect();
            if let Err(e) = d.inner.call::<MultiValue>(args) {
                let ctx = st.borrow().ctx.clone();
                if let Some(ctx) = ctx {
                    ctx.borrow_mut().unsupported(&format!("A2.{}: held until its object was built, then failed: {e}", d.name));
                }
            }
        }
    }
    // calls made during the replay that were held again: keep them after the older ones
    let mut s = st.borrow_mut();
    waiting.append(&mut s.deferred);
    s.deferred = waiting;
}

pub(in crate::api) fn replay_spawn_orders(lua: &Lua) {
    let state = lua.app_data_ref::<St>().map(|state| state.clone());
    if let Some(state) = state {
        replay(&state);
    }
}

/// Wrap every function of the `A2` table so a resolved `BuildObject` token
/// reaches it as the real entity id. Call once, after all modules installed.
pub(super) fn finish(lua: &Lua, table: &Table) -> mlua::Result<()> {
    let Some(st) = lua.app_data_ref::<St>().map(|s| s.clone()) else { return Ok(()) };
    let entries: Vec<(String, Function)> = table
        .pairs::<String, Value>()
        .filter_map(Result::ok)
        .filter_map(|(k, v)| match v {
            Value::Function(f) => Some((k, f)),
            _ => None,
        })
        .collect();
    let ctx = st.borrow().ctx.clone();
    for (name, inner) in entries {
        let st = st.clone();
        let defers = DEFERRED_ON_PENDING.contains(&name.as_str());
        let camera = camera_sequence(&name);
        let label = name.clone();
        // Script orders do nothing on a craft without the special-forces flag (LUA-28). The gate
        // sits inside the held-call wrapper, so a held order meets it when it is replayed.
        let inner = match (&ctx, special_forces::GATED.iter().find(|g| **g == name)) {
            (Some(ctx), Some(gated)) => special_forces::gate(lua, ctx, gated, |_| None, inner)?,
            _ => inner,
        };
        table.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                let wait = {
                    let s = st.borrow();
                    (defers && args.iter().any(|v| s.is_pending(v)))
                        || (camera && s.deferred.iter().any(|call| camera_sequence(&call.name)))
                };
                if wait {
                    let args: Vec<Value> = args.into_iter().collect();
                    // `SetSpecialForcesFlag` returns the handle it was given.
                    let echo = if label == "SetSpecialForcesFlag" { args.first().cloned() } else { None };
                    st.borrow_mut().deferred.push(Deferred { name: label.clone(), inner: inner.clone(), args });
                    return Ok(echo.into_iter().collect());
                }
                let args: MultiValue = args.into_iter().map(|v| st.borrow().translate(v)).collect();
                inner.call::<MultiValue>(args)
            })?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "dll_objects/tests.rs"]
mod tests;
