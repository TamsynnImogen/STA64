//! Armada I exports that no stock mission imports but a mod's mission may (#2028, batch B7b),
//! and the exports the original uses only as its own plumbing.
//!
//! Rules are read from the Armada I executable, static, unless a line says otherwise.
//!
//! **Accepted and ignored on purpose** (nothing a game can see happens in the original, or the
//! call is the engine's own plumbing that a converted mission does not need; STA64 does nothing:
//! no command, no presentation request, nothing counted as unsupported):
//! `Log_Message` (the engine's debug log), `Trash_Rules` / `Trash_Action_Scripts` (unload a rule or
//! action DLL; a converted mission loads none), `LoadScriptUtils` / `SaveScriptUtils` /
//! `PostLoadScriptUtils` (the script module's own save-game section), `in` / `out` (the save-file
//! primitives of a mission DLL's save callbacks) and `add_unit_to_group` /
//! `remove_unit_from_group` (members of the rule engine's own groups, not unit handles). The
//! save calls and `in` / `out` answer true, as a successful read or write.
//!
//! **Same operation as A2** (the `A2` binding is called): `DisableLifeSupport`,
//! `DisableSensors`, `GetRepair`, `Scout`, `HideObject`, `SetPathType`.
//! `CommandAllShips(command, team, odf, flagged, skipStations)` takes Armada I's command
//! numbers: STOP is 2, ATTACK 5 and AI_ATTACK 7 (an attack on whatever the craft sees, as
//! `AI_Attack(unit)`); the other commands name no order without a target and are counted.
//!
//! **Presentation requests** (`A1.<Name>` calls, no client consumer yet): `AddBillboardEffect`
//! (only the first per object sticks until `RemoveBillboardEffect`) and `TriggerGameEvent`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::EntityId;
use sta_sim::present::Arg;

use super::{Env, alias, def, rename_error};
use crate::api::a2::PathTypes;

/// Armada I `AiCommand` values with an order of their own, as their Armada II numbers.
fn a2_command(command: i64) -> Option<i64> {
    match command {
        // STOP.
        2 => Some(3),
        // ATTACK and AI_ATTACK without a target: engage what the craft sees.
        5 | 7 => Some(6),
        _ => None,
    }
}

/// A call the original accepts and ignores: arguments of any shape, nothing queued.
fn ignored(lua: &Lua, answer: Value) -> mlua::Result<Function> {
    lua.create_function(move |_, _: MultiValue| Ok(answer.clone()))
}

pub(super) fn install(lua: &Lua, env: &Env, a2: &Table, table: &Table) -> mlua::Result<()> {
    table.set("Log_Message", def(lua, env, "Log_Message", &["s"], |_, _, _, _| Ok(Value::Nil))?)?;
    for name in ["Trash_Rules", "Trash_Action_Scripts"] {
        table.set(name, def(lua, env, name, &["i"], |_, _, _, _| Ok(Value::Nil))?)?;
    }
    for name in ["LoadScriptUtils", "SaveScriptUtils", "PostLoadScriptUtils", "in", "out"] {
        table.set(name, ignored(lua, Value::Boolean(true))?)?;
    }
    for name in ["add_unit_to_group", "remove_unit_from_group"] {
        table.set(name, ignored(lua, Value::Nil)?)?;
    }

    for name in ["DisableLifeSupport", "DisableSensors", "GetRepair", "Scout", "HideObject", "SetPathType"] {
        table.set(name, alias(lua, env, a2, name)?)?;
    }

    let command_all: Function = a2.get("CommandAllShips")?;
    table.set("CommandAllShips", def(lua, env, "CommandAllShips", &["iiSbb"], move |lua, e, _, a| {
        let Some(command) = a2_command(a[0].int()) else {
            let why = format!("command {} has no order without a target", a[0].int());
            e.ctx.borrow_mut().unsupported(&format!("A1.CommandAllShips: {why}"));
            return Err(mlua::Error::runtime(format!("A1.CommandAllShips is not available: {why}")));
        };
        let odf = match &a[2] {
            super::A::Str(s) => Value::String(lua.create_string(s)?),
            _ => Value::Nil,
        };
        let args = (command, a[1].int(), odf, a[3].boolean(), a[4].boolean());
        command_all.call::<()>(args).map_err(rename_error)?;
        Ok(Value::Nil)
    })?)?;

    // `Goto` along a looping path is a patrol of it (A2's rule; the path type is on the path).
    let goto: Function = table.get("Goto")?;
    let patrol: Function = table.get("Patrol")?;
    table.set(
        "Goto",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() == 3
                && let Value::String(path) = &args[1]
                && PathTypes::of(lua).looped(&path.to_str()?)
            {
                return patrol.call::<MultiValue>((args[0].clone(), args[1].clone()));
            }
            goto.call::<MultiValue>(args)
        })?,
    )?;

    // The object's one billboard slot takes the first effect until `RemoveBillboardEffect`.
    let billboards: Rc<RefCell<BTreeSet<EntityId>>> = Rc::default();
    let filled = billboards.clone();
    table.set("AddBillboardEffect", def(lua, env, "AddBillboardEffect", &["hs"], move |_, e, _, a| {
        let Some(unit) = e.ordered("AddBillboardEffect", a[0].id())? else { return Ok(Value::Nil) };
        if filled.borrow_mut().insert(unit.id) {
            e.call("AddBillboardEffect", vec![Arg::Entity(unit.id), Arg::Text(a[1].text().to_owned())])?;
        }
        Ok(Value::Nil)
    })?)?;
    let remove: Function = table.get("RemoveBillboardEffect")?;
    table.set(
        "RemoveBillboardEffect",
        lua.create_function(move |_, args: MultiValue| {
            if let Some(Value::Integer(n)) = args.front()
                && let Ok(id) = u32::try_from(*n)
            {
                billboards.borrow_mut().remove(&EntityId(id));
            }
            remove.call::<MultiValue>(args)
        })?,
    )?;
    // The event's own rules are the client's; a negative index names no event (the original
    // reads outside its table). The object may be dying.
    table.set("TriggerGameEvent", def(lua, env, "TriggerGameEvent", &["ih"], |_, e, _, a| {
        let id = a[1].id();
        let known = e.ctx.borrow().unit(id).is_some();
        if a[0].int() >= 0 && known {
            e.call("TriggerGameEvent", vec![Arg::Int(a[0].int()), Arg::Entity(id)])?;
        } else if !known {
            e.ctx.borrow().dead_handle("A1", "TriggerGameEvent", id)?;
        }
        Ok(Value::Nil)
    })?)?;
    Ok(())
}

/// `Patrol(unit, path)` makes the path loop before it looks at the unit. Wraps the finished
/// table (after the held-call and order-gate wrappers).
pub(super) fn mark_patrol_paths(lua: &Lua, table: &Table) -> mlua::Result<()> {
    let patrol: Function = table.get("Patrol")?;
    table.set(
        "Patrol",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() == 2
                && let Value::String(path) = &args[1]
            {
                let path = path.to_str()?.to_owned();
                let a1: Table = lua.globals().raw_get("A1")?;
                if let Value::Table(paths) = a1.raw_get::<Value>("paths")?
                    && matches!(paths.raw_get::<Value>(path.as_str())?, Value::Table(_))
                {
                    PathTypes::of(lua).set(&path, crate::api::a2::LOOP);
                }
            }
            patrol.call::<MultiValue>(args)
        })?,
    )
}

#[cfg(test)]
#[path = "mod_actions_tests.rs"]
mod tests;
