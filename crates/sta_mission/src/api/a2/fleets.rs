//! Script fleets: `CreateNewSiegeFleet`, `CreateNewMoveFleet`, `CreateNewAttackFleet`,
//! `CreateNewDefendFleet` and the fleet methods (LUA-05; B1 of #2028).
//!
//! A fleet is an object of the mission host ([`store`]) that the host runs once per tick through
//! its class's stage machine ([`stages`]), with each game's numbers ([`rules`]). The script gets a
//! table whose methods are the script-facing slots of the engine's fleet classes:
//!
//! | method | rule (read from the Armada II executable, static) |
//! |---|---|
//! | `AddShip(h)` | a live craft joins (leaving any other fleet); the fleet takes its team; no order |
//! | `RemoveShip(h)` | the ship leaves; nothing else |
//! | `Disband()` | every ship leaves; the empty fleet is deleted on the next tick |
//! | `SetFleetDestination(v)` | stores the point; the stage machine acts on it on the next tick |
//! | `TryToWarp(b)` | later sends are warp moves (default true) |
//! | `SetStayInFormationWhileMoving(b)` | later sends keep followers in their slots (default true) |
//! | `SetFormation(n)` | move fleet only: the formation of later sends (default 1, the column) |
//! | `ReplaceLeader()` | does nothing for these classes |
//! | `IsFusingFleet()`, `IsBiopulseFleet()` | false |
//!
//! Deviations, STA64's own: the engine's `RemoveShip` slot takes an iterator into the fleet's own
//! list, which a DLL cannot hold (passing anything else corrupts memory); STA64 binds the engine's
//! internal handle form instead. A call on a fleet that has been deleted does nothing (the engine's
//! object is freed; a script holding it would crash). A Lua argument of the wrong type raises; a
//! handle that names no live craft is a silent no-op, as in the engine.

mod rules;
mod stages;
mod store;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{Lua, MultiValue, Table, Value};

use super::orders::Env;
use crate::api::Shared;
use store::{Kind, St, Store, canonical, joining_team};

pub(in crate::api) use store::tick as tick_fleets;

fn fleet_error(kind: Kind, method: &str, why: &str) -> mlua::Error {
    mlua::Error::runtime(format!("{}.{method}: {why}", kind.label()))
}

/// The fleet a method was called on: its id, or `None` once the fleet is gone.
fn fleet_of(kind: Kind, method: &str, args: &MultiValue) -> mlua::Result<u32> {
    match args.front() {
        Some(Value::Table(t)) => t.raw_get::<u32>("__fleet").map_err(|_| fleet_error(kind, method, "called without its fleet")),
        _ => Err(fleet_error(kind, method, "called without its fleet")),
    }
}

fn store(lua: &Lua) -> mlua::Result<St> {
    lua.app_data_ref::<St>().map(|s| s.clone()).ok_or_else(|| mlua::Error::runtime("fleets are not installed"))
}

/// The single argument after the fleet.
fn one<'a>(kind: Kind, method: &str, args: &'a MultiValue) -> mlua::Result<&'a Value> {
    match args.len() {
        2 => Ok(&args[1]),
        _ => Err(fleet_error(kind, method, "requires exactly 1 argument")),
    }
}

/// A handle argument; `None` for a number that cannot name an object (a no-op, as a bad handle).
fn handle(kind: Kind, method: &str, v: &Value) -> mlua::Result<Option<u32>> {
    match v {
        Value::Integer(n) => Ok(u32::try_from(*n).ok()),
        Value::Number(n) if n.fract() == 0.0 => Ok((*n >= 0.0 && *n <= f64::from(u32::MAX)).then_some(*n as u32)),
        Value::Number(_) => Ok(None),
        _ => Err(fleet_error(kind, method, "requires a handle")),
    }
}

type Method = fn(&Lua, &Shared, Kind, u32, &MultiValue) -> mlua::Result<Value>;

fn add_ship(lua: &Lua, ctx: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    let Some(raw) = handle(kind, "AddShip", one(kind, "AddShip", args)?)? else { return Ok(Value::Nil) };
    let st = store(lua)?;
    if !st.borrow().fleets.contains_key(&fid) {
        return Ok(Value::Nil);
    }
    let Some(team) = joining_team(lua, &ctx.borrow(), raw) else { return Ok(Value::Nil) };
    let mut s = st.borrow_mut();
    s.remove_everywhere(lua, raw);
    if let Some(f) = s.fleets.get_mut(&fid) {
        f.members.push(canonical(lua, raw));
        f.team = Some(team);
    }
    Ok(Value::Nil)
}

fn remove_ship(lua: &Lua, _: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    let Some(raw) = handle(kind, "RemoveShip", one(kind, "RemoveShip", args)?)? else { return Ok(Value::Nil) };
    let st = store(lua)?;
    let mut s = st.borrow_mut();
    let id = canonical(lua, raw);
    if let Some(f) = s.fleets.get_mut(&fid) {
        f.members.retain(|m| canonical(lua, *m) != id);
    }
    Ok(Value::Nil)
}

fn disband(lua: &Lua, _: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    if args.len() != 1 {
        return Err(fleet_error(kind, "Disband", "takes no argument"));
    }
    if let Some(f) = store(lua)?.borrow_mut().fleets.get_mut(&fid) {
        f.members.clear();
    }
    Ok(Value::Nil)
}

fn set_destination(lua: &Lua, _: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    let Value::Table(v) = one(kind, "SetFleetDestination", args)? else {
        return Err(fleet_error(kind, "SetFleetDestination", "requires a Vector"));
    };
    let get = |k: &str| v.raw_get::<f64>(k).ok().filter(|x| x.is_finite());
    let (Some(x), Some(y), Some(z)) = (get("x"), get("y"), get("z")) else {
        return Err(fleet_error(kind, "SetFleetDestination", "requires a Vector with finite x, y and z"));
    };
    if let Some(f) = store(lua)?.borrow_mut().fleets.get_mut(&fid) {
        f.dest = (x, y, z);
        f.dest_set = true;
    }
    Ok(Value::Nil)
}

fn flag(kind: Kind, name: &str, args: &MultiValue) -> mlua::Result<bool> {
    match one(kind, name, args)? {
        Value::Boolean(b) => Ok(*b),
        _ => Err(fleet_error(kind, name, "requires exactly 1 boolean")),
    }
}

fn try_to_warp(lua: &Lua, _: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    let on = flag(kind, "TryToWarp", args)?;
    if let Some(f) = store(lua)?.borrow_mut().fleets.get_mut(&fid) {
        f.warp = on;
    }
    Ok(Value::Nil)
}

fn stay_in_formation(lua: &Lua, _: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    let on = flag(kind, "SetStayInFormationWhileMoving", args)?;
    if let Some(f) = store(lua)?.borrow_mut().fleets.get_mut(&fid) {
        f.stay = on;
    }
    Ok(Value::Nil)
}

fn set_formation(lua: &Lua, _: &Shared, kind: Kind, fid: u32, args: &MultiValue) -> mlua::Result<Value> {
    let Value::Integer(n) = one(kind, "SetFormation", args)? else {
        return Err(fleet_error(kind, "SetFormation", "requires exactly 1 integer"));
    };
    if let Some(f) = store(lua)?.borrow_mut().fleets.get_mut(&fid) {
        f.formation = *n;
    }
    Ok(Value::Nil)
}

fn nothing(_: &Lua, _: &Shared, _: Kind, _: u32, _: &MultiValue) -> mlua::Result<Value> {
    Ok(Value::Nil)
}

fn no(_: &Lua, _: &Shared, _: Kind, _: u32, _: &MultiValue) -> mlua::Result<Value> {
    Ok(Value::Boolean(false))
}

fn new_fleet(lua: &Lua, ctx: &Shared, kind: Kind) -> mlua::Result<Table> {
    let fid = store(lua)?.borrow_mut().create(kind);
    let t = lua.create_table()?;
    t.raw_set("__fleet", fid)?;
    let mut methods: Vec<(&'static str, Method)> = vec![
        ("AddShip", add_ship),
        ("RemoveShip", remove_ship),
        ("Disband", disband),
        ("SetFleetDestination", set_destination),
        ("TryToWarp", try_to_warp),
        ("SetStayInFormationWhileMoving", stay_in_formation),
        ("ReplaceLeader", nothing),
        ("IsFusingFleet", no),
        ("IsBiopulseFleet", no),
        // The engine runs each fleet's step once per AI tick itself, as STA64 does; accepted, no
        // effect, uncounted (`Armada2.exe`, read from the executable, static).
        ("ProcessFleetAI", nothing),
        // Engine plumbing (save/load factory, debug text, a damage record no script call can
        // make): accepted, uncounted; a fleet with no ships answers false to `SplitDamage`
        // (`Armada2.exe`, read from the executable, static).
        ("GetFactory", nothing),
        ("GetDebugString", nothing),
        ("SplitDamage", no),
    ];
    // Only the move fleet's class has the formation slot; the others always use their own.
    if kind == Kind::Move {
        methods.push(("SetFormation", set_formation));
    }
    for (name, method) in methods {
        let ctx = ctx.clone();
        t.raw_set(
            name,
            lua.create_function(move |lua, args: MultiValue| {
                let fid = fleet_of(kind, name, &args)?;
                method(lua, &ctx, kind, fid, &args)
            })?,
        )?;
    }
    Ok(t)
}

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    if lua.app_data_ref::<St>().is_none() {
        lua.set_app_data::<St>(Rc::new(RefCell::new(Store::default())));
    }
    for (name, kind) in [
        ("CreateNewSiegeFleet", Kind::Siege),
        ("CreateNewMoveFleet", Kind::Move),
        ("CreateNewAttackFleet", Kind::Attack),
        ("CreateNewDefendFleet", Kind::Defend),
    ] {
        let ctx = env.ctx.clone();
        table.set(
            name,
            lua.create_function(move |lua, args: MultiValue| {
                if !args.is_empty() {
                    return Err(mlua::Error::runtime(format!("A2.{name} takes no argument")));
                }
                new_fleet(lua, &ctx, kind)
            })?,
        )?;
    }
    Ok(())
}
