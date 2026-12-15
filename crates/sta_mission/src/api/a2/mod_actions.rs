//! Armada II `ScriptInterface` actions that no stock mission calls but a mod's mission may
//! (#2028, batch B7b), and the calls the original accepts and ignores.
//!
//! Rules are read from the Armada II executable, static, unless a line says otherwise. Fleet
//! Operations 3.2.7, Evolution and the Roots mission DLL host run the same bodies for every call
//! here; `ReplaceObject` is the one the Fleet Operations hook replaces (see below).
//!
//! **Accepted and ignored on purpose** (the original does nothing a game can see, so STA64 does
//! nothing either: no command, no presentation request, nothing counted as unsupported):
//! `ClearFog` (wipes the current sight, which the next sensor sweep restores at once),
//! `SetStarbaseUpgrades` (an empty body), and `in` / `out` (the engine's save-file primitives
//! for a mission DLL's own save callbacks; STA64 saves a converted mission's Lua state itself).
//! `in` and `out` answer true, as a successful read or write.
//!
//! **Bound to the sim:**
//! - `StopAllShips(team, odf, flagged, skipStations)` is `CommandAllShips` with STOP.
//! - `GetRepair(craft)` orders the craft to a repair yard of the sim's choosing; `Build(craft, odf)`
//!   queues one `odf` at the builder, an unknown ODF doing nothing. Both are script orders, so a
//!   craft without the special-forces flag ignores them.
//! - `PauseSimulation` / `UnpauseSimulation` stop and restart the world while the mission's own
//!   update and clock run on (the Armada I binding's edit).
//! - `SetPathType(path, type)` marks a named path: type 2 makes every later `Goto` along it loop
//!   back to its first point (any other type is one-way); `Patrol` sets type 2 before it looks
//!   at its unit. A path the map lacks is left alone.
//! - The special flags (`CreateSpecialFlag`, the three `RestrictSpecialFlag` forms,
//!   `ClearRestrictions`, `TransferFlag`) are the Armada I flag model: the same restriction
//!   bits and the same script override, `TransferFlag` ignoring every restriction.
//! - `ReplaceObject(object, odf)` removes the object silently and builds `odf` in its place, at its
//!   heading and for its owner; it returns the new object's pending handle. An unknown ODF
//!   returns 0 and keeps the object, as the Fleet Operations hook does (the stock game removes
//!   the object and then crashes).
//!
//! **Presentation requests** (`Presentation::Call` named `A2.<Name>`, no client consumer yet):
//! `AddBillboardEffect` (only the first per object sticks until `RemoveBillboardEffect`),
//! `TriggerGameEvent`, `AddToAdLog`, `StartCredits`, `EndCredits`, `EnableLight` on a map light.
//!
//! **Gaps** (counted, no effect, see the PR's TODO file): `SetVelocity`, `SetCombatSpeed`,
//! `MonitorInputControls`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, PlayerId};
use sta_sim::a1_hero_flags::{Edit as FlagEdit, Recipient};
use sta_sim::command::{CommandKind, Edit, Order};
use sta_sim::present::{Arg, Presentation};
use sta_sim::world::EntityKind;

use super::dll_objects;
use super::orders::{Env, P, def, nothing};
use crate::api::search::stem;
use crate::api::{Ctx, Shared, edit_feedback, spawn};

/// The one path type the engine reads: the path loops back to its first point.
pub(in crate::api) const LOOP: i64 = 2;
/// The `AiCommand` STOP of Armada II.
const CMD_STOP: i64 = 3;

/// Path types set by script (`SetPathType`, `Patrol`), by exact path name. One table for the
/// mission, shared by the `A1` and `A2` bindings, as the engine keeps the type on the path.
#[derive(Clone, Default)]
pub(in crate::api) struct PathTypes(Rc<RefCell<BTreeMap<String, i64>>>);

impl PathTypes {
    pub(in crate::api) fn of(lua: &Lua) -> PathTypes {
        if let Some(types) = lua.app_data_ref::<PathTypes>() {
            return types.clone();
        }
        let types = PathTypes::default();
        lua.set_app_data(types.clone());
        types
    }

    pub(in crate::api) fn looped(&self, path: &str) -> bool {
        self.0.borrow().get(path) == Some(&LOOP)
    }

    pub(in crate::api) fn set(&self, path: &str, kind: i64) {
        self.0.borrow_mut().insert(path.to_owned(), kind);
    }
}

fn text(p: &P) -> &str {
    match p {
        P::Str(s) => s,
        _ => "",
    }
}

/// A call the original accepts and ignores: arguments of any shape, nothing queued.
fn ignored(lua: &Lua, answer: Value) -> mlua::Result<Function> {
    lua.create_function(move |_, _: MultiValue| Ok(answer.clone()))
}

/// A call with no sim seam yet: arguments checked, then counted and ignored.
fn gap(lua: &Lua, env: &Env, name: &'static str, specs: &'static [&'static str], why: &'static str) -> mlua::Result<Function> {
    def(lua, env, name, specs, move |_, e, _, _| {
        e.ctx.borrow_mut().unsupported(&format!("A2.{name}: {why}"));
        nothing()
    })
}

fn present(ctx: &Shared, name: &str, args: Vec<Arg>) -> mlua::Result<()> {
    let call = Presentation::Call { name: format!("A2.{name}"), args };
    ctx.borrow_mut()
        .try_push(PlayerId::SCRIPT, CommandKind::Edit(Edit::Present(call)))
        .map(|_| ())
        .map_err(|why| mlua::Error::runtime(format!("A2.{name}: {why}")))
}

/// Whether a flag may sit on `id`: a live craft or station the script has not removed this tick.
pub(in crate::api) fn flag_carrier_ok(c: &Ctx, id: EntityId) -> bool {
    c.alive(id).is_some_and(|u| c.def(u).is_none_or(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station)))
        && !crate::api::special_forces::removed_this_tick(c, id)
}

fn flag_exists(c: &Ctx, id: u32) -> bool {
    c.view.a1_hero_flags.flag(id).is_some() || c.edit_feedback.pending_a1_flag(id).is_some()
}

fn flag_carrier(c: &Ctx, id: u32) -> Option<EntityId> {
    c.edit_feedback.pending_a1_flag(id).or_else(|| c.view.a1_hero_flags.flag(id)?.carrier)
}

/// A flag number: a script passes an `int`; anything below 1 names no flag.
fn flag_id(p: &P) -> Option<u32> {
    u32::try_from(p.int()).ok().filter(|id| *id > 0)
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let env = Env { ctx: ctx.clone() };
    PathTypes::of(lua);

    // Accepted and ignored on purpose (module docs).
    table.set("ClearFog", def(lua, &env, "ClearFog", &[""], |_, _, _, _| nothing())?)?;
    table.set("SetStarbaseUpgrades", def(lua, &env, "SetStarbaseUpgrades", &["ii"], |_, _, _, _| nothing())?)?;
    table.set("in", ignored(lua, Value::Boolean(true))?)?;
    table.set("out", ignored(lua, Value::Boolean(true))?)?;

    // `StopAllShips(team, odf, flagged, skipStations)` forwards to `CommandAllShips(STOP, ...)`.
    let command_all: Function = table.get("CommandAllShips")?;
    table.set(
        "StopAllShips",
        lua.create_function(move |_, args: MultiValue| {
            if args.len() != 4 {
                return Err(mlua::Error::runtime("A2.StopAllShips requires exactly 4 argument(s)"));
            }
            let mut forwarded = vec![Value::Integer(CMD_STOP)];
            forwarded.extend(args);
            command_all
                .call::<()>(MultiValue::from_vec(forwarded))
                .map_err(|e| mlua::Error::runtime(e.to_string().replace("A2.CommandAllShips", "A2.StopAllShips")))
        })?,
    )?;

    // GET_REPAIR names no yard: the craft's own repair handling picks one.
    table.set("GetRepair", def(lua, &env, "GetRepair", &["h"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        e.order("GetRepair", unit.id, |units| Order::Repair { units, yard: None })?;
        nothing()
    })?)?;
    // BUILD with the class and the builder's own place: no cost or tech check in the call itself.
    table.set("Build", def(lua, &env, "Build", &["hs"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        let key = e.ctx.borrow().content.as_ref().and_then(|db| db.key(stem(text(&a[1]))));
        let Some(what) = key else { return nothing() };
        e.order("Build", unit.id, |units| Order::Build { builder: units[0], what, at: None })?;
        nothing()
    })?)?;

    for (name, on) in [("PauseSimulation", true), ("UnpauseSimulation", false)] {
        table.set(name, def(lua, &env, name, &[""], move |_, e, _, _| {
            edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.ScriptPause", Edit::ScriptPause(on))?;
            nothing()
        })?)?;
    }

    // `SetPathType(path, type)`: an exact-name lookup; an absent path does nothing.
    table.set("SetPathType", def(lua, &env, "SetPathType", &["si"], |lua, _, _, a| {
        let path = text(&a[0]);
        let a2: Table = lua.globals().raw_get("A2")?;
        let known = match a2.raw_get::<Value>("paths")? {
            Value::Table(paths) => dll_objects::lookup_path(&paths, path)?.is_some(),
            _ => false,
        };
        if known {
            PathTypes::of(lua).set(path, a[1].int());
        }
        nothing()
    })?)?;
    // `Goto` along a looping path is a patrol of it (the path type is read as the unit flies).
    let goto: Function = table.get("Goto")?;
    let patrol: Function = table.get("Patrol")?;
    table.set(
        "Goto",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() == 4
                && let Value::String(path) = &args[1]
                && PathTypes::of(lua).looped(&path.to_str()?)
            {
                return patrol.call::<MultiValue>((args[0].clone(), args[1].clone()));
            }
            goto.call::<MultiValue>(args)
        })?,
    )?;

    flags(lua, &env, table)?;

    // `ReplaceObject(object, odf)`: a live object only, else 0.
    table.set("ReplaceObject", def(lua, &env, "ReplaceObject", &["hs"], |lua, e, _, a| {
        let id = a[0].id();
        if e.alive(id).is_none() {
            return Ok(Value::Integer(0));
        }
        let queued = {
            let mut c = e.ctx.borrow_mut();
            let Some(key) = c.content.as_ref().and_then(|db| db.key(stem(text(&a[1])))) else {
                return Ok(Value::Integer(0));
            };
            let queued = spawn::queue_replacement(&mut c, key, id).map_err(mlua::Error::runtime)?;
            spawn::note_removed(&mut c, id);
            queued
        };
        let crate::api::entity_ref::EntityRef::Spawn(handle) = queued else {
            return Err(mlua::Error::runtime("A2.ReplaceObject: spawn was not queued"));
        };
        dll_objects::register_pending(lua, "ReplaceObject", handle)
    })?)?;

    presentation(lua, &env, table)?;

    // No sim seam yet (TODO file of the PR, #2028).
    table.set("SetVelocity", gap(lua, &env, "SetVelocity", &["hv"], "no script velocity in the sim")?)?;
    table.set("SetCombatSpeed", gap(lua, &env, "SetCombatSpeed", &["hf"], "no combat speed override in the sim")?)?;
    let c = ctx.clone();
    table.set(
        "MonitorInputControls",
        lua.create_function(move |_, args: MultiValue| {
            match args.front() {
                Some(Value::Function(_) | Value::Nil) if args.len() == 1 => {}
                _ => return Err(mlua::Error::runtime("A2.MonitorInputControls requires a function or nil")),
            }
            c.borrow_mut().unsupported("A2.MonitorInputControls: no per-frame input callback on the client");
            Ok(())
        })?,
    )?;
    Ok(())
}

/// `Patrol(unit, path)` makes the path loop before it looks at the unit, so a dead or unflagged
/// unit still leaves the path looping. Wraps the finished table (after the order gate).
pub(super) fn mark_patrol_paths(lua: &Lua, table: &Table) -> mlua::Result<()> {
    let patrol: Function = table.get("Patrol")?;
    table.set(
        "Patrol",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() == 2
                && let Value::String(path) = &args[1]
            {
                let path = path.to_str()?.to_owned();
                let a2: Table = lua.globals().raw_get("A2")?;
                if let Value::Table(paths) = a2.raw_get::<Value>("paths")?
                    && dll_objects::lookup_path(&paths, &path)?.is_some()
                {
                    PathTypes::of(lua).set(&path, LOOP);
                }
            }
            patrol.call::<MultiValue>(args)
        })?,
    )
}

/// The special flags: the Armada I model and the sim's flag edits (`sta_sim::a1_hero_flags`).
fn flags(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    // Flag numbers start at 1 and are never reused; 0 is no flag.
    let next = Rc::new(std::cell::Cell::new(0u32));
    table.set("CreateSpecialFlag", def(lua, env, "CreateSpecialFlag", &["hs"], move |_, e, _, a| {
        let (carrier, name) = (a[0].id(), text(&a[1]));
        let mut c = e.ctx.borrow_mut();
        if !flag_carrier_ok(&c, carrier) || name.len() > sta_sim::a1_hero_flags::MAX_NAME_BYTES {
            return Ok(Value::Integer(0));
        }
        let last = c.view.a1_hero_flags.flags.last().map_or(0, |flag| flag.id);
        let Some(id) = next.get().max(last).checked_add(1) else { return Ok(Value::Integer(0)) };
        edit_feedback::queue(&mut c, "A2.CreateSpecialFlag", Edit::A1HeroFlag(FlagEdit::Create { id, carrier, name: name.to_owned() }))?;
        next.set(id);
        Ok(Value::Integer(i64::from(id)))
    })?)?;
    // The restriction bits are added to the flag's mask; the third argument, when given, adds an
    // allowed class or object.
    table.set("RestrictSpecialFlag", def(lua, env, "RestrictSpecialFlag", &["ii", "iih", "iis"], |_, e, form, a| {
        let mut c = e.ctx.borrow_mut();
        let Some(id) = flag_id(&a[0]).filter(|id| flag_exists(&c, *id)) else { return nothing() };
        let recipient = match form {
            1 => Some(Recipient::Handle(a[2].id())),
            2 => {
                let key = c.content.as_ref().and_then(|db| db.key(stem(text(&a[2]))).filter(|&key| db.unit(key).is_some()));
                // A class the content does not have can never match a target: only the bits count.
                key.map(Recipient::Odf)
            }
            _ => None,
        };
        let mask = a[1].int() as u32;
        edit_feedback::queue(&mut c, "A2.RestrictSpecialFlag", Edit::A1HeroFlag(FlagEdit::Restrict { id, mask, recipient }))?;
        nothing()
    })?)?;
    table.set("ClearRestrictions", def(lua, env, "ClearRestrictions", &["i"], |_, e, _, a| {
        let mut c = e.ctx.borrow_mut();
        if let Some(id) = flag_id(&a[0]).filter(|id| flag_exists(&c, *id)) {
            edit_feedback::queue(&mut c, "A2.ClearRestrictions", Edit::A1HeroFlag(FlagEdit::Clear { id }))?;
        }
        nothing()
    })?)?;
    // A script transfer ignores every restriction; a flag whose carrier is gone stays where it is.
    table.set("TransferFlag", def(lua, env, "TransferFlag", &["ih"], |_, e, _, a| {
        let destination = a[1].id();
        let mut c = e.ctx.borrow_mut();
        if let Some(id) = flag_id(&a[0])
            && flag_carrier_ok(&c, destination)
            && flag_carrier(&c, id).is_some_and(|carrier| flag_carrier_ok(&c, carrier))
        {
            edit_feedback::queue(&mut c, "A2.TransferFlag", Edit::A1HeroFlag(FlagEdit::Transfer { id, destination }))?;
        }
        nothing()
    })?)?;
    Ok(())
}

/// Presentation requests with no client consumer yet: retained as `A2.<Name>` calls.
fn presentation(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    // The object's one billboard slot takes the first effect until `RemoveBillboardEffect`.
    let billboards: Rc<RefCell<BTreeSet<EntityId>>> = Rc::default();
    let filled = billboards.clone();
    table.set("AddBillboardEffect", def(lua, env, "AddBillboardEffect", &["hs"], move |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        if filled.borrow_mut().insert(unit.id) {
            present(&e.ctx, "AddBillboardEffect", vec![Arg::Entity(unit.id), Arg::Text(text(&a[1]).to_owned())])?;
        }
        nothing()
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
    // The event's own rules (who hears it, its interval, sound, marker, text) are the client's.
    // A negative index names no event (the original reads outside its table).
    table.set("TriggerGameEvent", def(lua, env, "TriggerGameEvent", &["ih"], |_, e, _, a| {
        let id = a[1].id();
        let known = e.ctx.borrow().unit(id).is_some();
        if a[0].int() >= 0 && known {
            present(&e.ctx, "TriggerGameEvent", vec![Arg::Int(a[0].int()), Arg::Entity(id)])?;
        }
        nothing()
    })?)?;
    // A live craft only; the Admiral's Log entry is the inverse of `RemoveFromAdLog`.
    table.set("AddToAdLog", def(lua, env, "AddToAdLog", &["h"], |_, e, _, a| {
        let craft = {
            let c = e.ctx.borrow();
            c.alive(a[0].id()).filter(|u| c.def(u).is_none_or(|d| matches!(EntityKind::of_def(d), EntityKind::Craft | EntityKind::Station))).map(|u| u.id)
        };
        if let Some(id) = craft {
            present(&e.ctx, "AddToAdLog", vec![Arg::Entity(id)])?;
        }
        nothing()
    })?)?;
    for name in ["StartCredits", "EndCredits"] {
        table.set(name, def(lua, env, name, &[""], move |_, e, _, _| {
            present(&e.ctx, name, Vec::new())?;
            nothing()
        })?)?;
    }
    // A map light is switched as in Armada I; the light of a unit's own class is not drawn by STA64.
    table.set("EnableLight", def(lua, env, "EnableLight", &["hb"], |_, e, _, a| {
        let light = e.ctx.borrow().label_gaps.scenery_light(a[0].id()).map(str::to_owned);
        if let Some(label) = light {
            edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.EnableLight", Edit::A1MapLight { label, enabled: a[1].boolean() })?;
        }
        nothing()
    })?)?;
    Ok(())
}

#[cfg(test)]
#[path = "mod_actions/tests.rs"]
mod tests;
