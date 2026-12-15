//! MMM's entity hooks: `entity:hook(id, EntityHook.Type.OnDestroy, receiver, fn, argument)`,
//! `entity:unhook(id | hook)` and `entity.hooks` (the Roots Lua loader, `mmm_loader.dll`; read
//! from the loader's source, static).
//!
//! - Hooks belong to the unit, not to one handle: every handle of the unit sees them.
//! - `hook` returns false and keeps the first hook when the unit already has one with that id.
//!   `unhook` takes an id or a hook object and returns whether it removed one.
//! - The loader checks its references at the start of each of its update passes
//!   (`Game.updateTime`), before the timers and monitors. A unit that is gone fires its `OnDestroy` hooks once, with nil for the entity (the
//!   loader looks the unit up again after it has gone), and its hooks are dropped. A unit the
//!   engine replaced (an upgrade, a separation) fires `OnReplace` with the successor instead, and
//!   its hooks follow the successor. On the Fleet Operations hook profiles every handle of the
//!   unit follows it too (the loader's references are shared by all handles of a unit).
//! - Each hook is called as `fn(receiver, entity, hook)` when the receiver is a truthy value,
//!   else `fn(entity, hook)`; `hook.id` and `hook.argument` are as given.
//!
//! A hook that raises is logged and stays; the loader would stop the mission script there.

use mlua::{Function, Lua, Value};
use sta_core::EntityId;
use sta_sim::SimEvent;

use super::entity_ref::EntityRef;
use super::Shared;

/// The loader's `EntityHook.Type` numbers.
pub(crate) const ON_DESTROY: i64 = 0;
pub(crate) const ON_REPLACE: i64 = 1;

pub(crate) struct Row {
    serial: u64,
    target: EntityRef,
    id: String,
    kind: i64,
    receiver: Option<Value>,
    func: Function,
    argument: Value,
}

#[derive(Default)]
pub(crate) struct Store {
    rows: Vec<Row>,
    next_serial: u64,
}

/// The hook object of row `serial`: `hookType` reads and writes the row's kind (the kind it had
/// when the object was made, once the row is gone).
fn hook_object(lua: &Lua, ctx: &Shared, serial: u64, id: &str, kind: i64, argument: Value) -> mlua::Result<mlua::Table> {
    let (get_ctx, set_ctx) = (ctx.clone(), ctx.clone());
    super::live_hook_object(
        lua,
        id,
        argument,
        "hookType",
        move |_| Ok(Value::Integer(get_ctx.borrow().entity_hooks.rows.iter().find(|r| r.serial == serial).map_or(kind, |r| r.kind))),
        move |_, v| {
            let kind = super::hook_type_value("EntityHook.hookType", &v)?;
            if let Some(r) = set_ctx.borrow_mut().entity_hooks.rows.iter_mut().find(|r| r.serial == serial) {
                r.kind = kind;
            }
            Ok(())
        },
    )
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let class = lua.create_table()?;
    let kinds = lua.create_table()?;
    kinds.raw_set("OnDestroy", ON_DESTROY)?;
    kinds.raw_set("OnReplace", ON_REPLACE)?;
    class.raw_set("Type", kinds)?;
    lua.globals().raw_set("EntityHook", class)
}

/// `entity:hook(id, type, receiver, fn, argument)`.
pub(crate) fn hook(ctx: &Shared, target: &EntityRef, args: &[Value]) -> mlua::Result<bool> {
    let bad = |what: &str| mlua::Error::runtime(format!("Entity:hook {what}"));
    if args.len() != 5 {
        return Err(bad("expects (id, EntityHook.Type, receiver, function, argument)"));
    }
    let Value::String(id) = &args[0] else { return Err(bad("id must be a string")) };
    let kind = match &args[1] {
        Value::Integer(k @ (ON_DESTROY | ON_REPLACE)) => *k,
        Value::Number(n) if *n == 0.0 || *n == 1.0 => *n as i64,
        _ => return Err(bad("type must be EntityHook.Type.OnDestroy or OnReplace")),
    };
    let Value::Function(func) = &args[3] else { return Err(bad("callback must be a function")) };
    let id = id.to_str()?.to_owned();
    let mut c = ctx.borrow_mut();
    if c.entity_hooks.rows.iter().any(|r| r.target.same_entity(target) && r.id == id) {
        return Ok(false);
    }
    let receiver = (!matches!(args[2], Value::Nil | Value::Boolean(false))).then(|| args[2].clone());
    let serial = c.entity_hooks.next_serial.checked_add(1).ok_or_else(|| bad("ids exhausted"))?;
    c.entity_hooks.next_serial = serial;
    c.entity_hooks.rows.push(Row { serial, target: target.clone(), id, kind, receiver, func: func.clone(), argument: args[4].clone() });
    Ok(true)
}

/// `entity:unhook(id | hook)`.
pub(crate) fn unhook(ctx: &Shared, target: &EntityRef, which: &Value) -> mlua::Result<bool> {
    let id = match which {
        Value::String(s) => s.to_str()?.to_owned(),
        Value::Table(t) => match t.raw_get::<Value>("id")? {
            Value::String(s) => s.to_str()?.to_owned(),
            _ => return Ok(false),
        },
        _ => return Err(mlua::Error::runtime("Entity:unhook expects a hook id or a hook")),
    };
    let mut c = ctx.borrow_mut();
    let rows = &mut c.entity_hooks.rows;
    let before = rows.len();
    rows.retain(|r| !(r.target.same_entity(target) && r.id == id));
    Ok(rows.len() != before)
}

/// `entity.hooks`: the unit's hooks by id.
pub(crate) fn hooks(lua: &Lua, ctx: &Shared, target: &EntityRef) -> mlua::Result<mlua::Table> {
    let rows: Vec<(u64, String, i64, Value)> = ctx.borrow().entity_hooks.rows.iter()
        .filter(|r| r.target.same_entity(target))
        .map(|r| (r.serial, r.id.clone(), r.kind, r.argument.clone()))
        .collect();
    let t = lua.create_table()?;
    for (serial, id, kind, argument) in rows {
        t.raw_set(id.clone(), hook_object(lua, ctx, serial, &id, kind, argument)?)?;
    }
    Ok(t)
}

/// One firing: the hook's unit, the kind and the entity the callback gets.
struct Firing {
    target: EntityId,
    kind: i64,
    entity: Option<EntityId>,
}

/// Check every hooked unit against the view and the events since the last update pass, then call
/// the hooks. On the Fleet Operations hook profiles every handle of a replaced unit names its
/// successor before the hooks run, as the loader's shared reference does when its update finds
/// the replacement (`mmm_loader.dll`, read from its source; the replacement link from the
/// executable, static); elsewhere a handle keeps naming the unit that is gone.
pub(crate) fn fire(lua: &Lua, ctx: &Shared, errors: &mut Vec<String>) {
    let firings: Vec<Firing> = {
        let mut c = ctx.borrow_mut();
        let c = &mut *c;
        let mut targets: Vec<EntityId> = c.entity_hooks.rows.iter().filter_map(|r| r.target.id()).collect();
        targets.sort();
        targets.dedup();
        let mut out = Vec::new();
        for id in targets {
            let successor = c.pass_events.iter().find_map(|e| match e {
                SimEvent::Replaced { old, new, .. } if *old == id => Some(*new),
                _ => None,
            });
            if let Some(new) = successor {
                out.push(Firing { target: id, kind: ON_REPLACE, entity: Some(new) });
            } else if c.unit(id).is_none() && c.seen.contains(&id) {
                out.push(Firing { target: id, kind: ON_DESTROY, entity: None });
            }
        }
        out
    };
    // The hooks as they stand now, a copy per firing: a callback may add or remove hooks.
    type Call = (u64, String, Option<Value>, Function, Value);
    let mut calls: Vec<(&Firing, Vec<Call>)> = Vec::new();
    {
        let mut c = ctx.borrow_mut();
        for firing in &firings {
            let list = c.entity_hooks.rows.iter()
                .filter(|r| r.target.id() == Some(firing.target) && r.kind == firing.kind)
                .map(|r| (r.serial, r.id.clone(), r.receiver.clone(), r.func.clone(), r.argument.clone()))
                .collect();
            calls.push((firing, list));
            // After the replacement the unit's hooks follow its successor; a gone unit's are dropped.
            match firing.entity {
                Some(new) => {
                    for r in c.entity_hooks.rows.iter_mut().filter(|r| r.target.id() == Some(firing.target)) {
                        r.target = EntityRef::Existing(new);
                    }
                }
                None => c.entity_hooks.rows.retain(|r| r.target.id() != Some(firing.target)),
            }
        }
        if c.content.as_deref().is_some_and(|db| db.profile().has_fo_hook()) {
            let replaced: Vec<(EntityId, EntityId)> = c.pass_events.iter().filter_map(|e| match e {
                SimEvent::Replaced { old, new, .. } => Some((*old, *new)),
                _ => None,
            }).collect();
            for (old, new) in replaced {
                c.unit_refs.get_mut().follow(old, new);
            }
        }
    }
    for (firing, list) in calls {
        for (serial, id, receiver, func, argument) in list {
            crate::sandbox::refill(lua);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> mlua::Result<()> {
                let entity = match firing.entity {
                    Some(new) => Value::UserData(super::entity::handle(lua, ctx, new)?),
                    None => Value::Nil,
                };
                let hook = hook_object(lua, ctx, serial, &id, firing.kind, argument)?;
                match receiver {
                    Some(r) => func.call::<()>((r, entity, hook)),
                    None => func.call::<()>((entity, hook)),
                }
            }));
            let err = match result {
                Ok(Ok(())) => continue,
                Ok(Err(e)) => e.to_string(),
                Err(_) => "panic in entity hook".to_owned(),
            };
            let tick = ctx.borrow().view.tick;
            errors.push(format!("entity hook {id} at tick {tick}: {err}"));
        }
    }
}
