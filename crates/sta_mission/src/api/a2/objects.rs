//! DLL-named object calls. Handles refer to the latest mission view; writes
//! become commands and are visible only after the simulation advances.

use mlua::{Lua, MultiValue, Table, Value};
use sta_core::{EntityId, Fixed};
use sta_sim::command::{Edit, Order};

use crate::api::{PENDING_TOKEN_BASE, Shared, entity_action::EntityAction, entity_ref::EntityRef, pos_f64, spawn, vector};

pub(super) fn integer(name: &str, value: &Value) -> mlua::Result<u32> {
    let n = match value {
        Value::Integer(n) => u32::try_from(*n).ok(),
        Value::Number(n)
            if n.is_finite() && *n >= 0.0 && *n <= u32::MAX as f64 && n.fract() == 0.0 =>
        {
            Some(*n as u32)
        }
        _ => None,
    };
    n.ok_or_else(|| mlua::Error::runtime(format!("A2.{name} requires an unsigned integer")))
}

pub(super) fn handle(name: &str, args: &MultiValue, arity: usize) -> mlua::Result<EntityId> {
    if args.len() != arity {
        return Err(mlua::Error::runtime(format!(
            "A2.{name} requires exactly {arity} argument(s)"
        )));
    }
    Ok(EntityId(integer(name, &args[0])?))
}

/// Converted script arrays may use nil or a negative signed handle for no object.
pub(super) fn nullable_handle(name: &str, value: &Value) -> mlua::Result<EntityId> {
    match value {
        Value::Nil => Ok(EntityId::NONE),
        Value::Integer(n) if (i64::from(i32::MIN)..0).contains(n) => Ok(EntityId::NONE),
        Value::Number(n) if (-2_147_483_648.0..0.0).contains(n) && n.fract() == 0.0 => Ok(EntityId::NONE),
        _ => integer(name, value).map(EntityId),
    }
}

/// Whether a setter acts on `id`: true for a live object. A handle that names nothing live
/// (absent, removed, dying) makes the setter do nothing, silently: the engine's object guard
/// returns before the write (read from the executable, static). A `BuildObject` token that never
/// reached an entity id still raises, as in `Ctx::dead_handle`, so the gap is tainted.
pub(super) fn settable(ctx: &Shared, name: &'static str, id: EntityId) -> mlua::Result<bool> {
    let c = ctx.borrow();
    if c.alive(id).is_some() {
        return Ok(true);
    }
    c.dead_handle("A2", name, id)?;
    Ok(false)
}

pub(super) fn live(ctx: &Shared, name: &str, id: EntityId) -> mlua::Result<()> {
    if ctx.borrow().alive(id).is_some() {
        Ok(())
    } else {
        Err(mlua::Error::runtime(format!(
            "A2.{name}: object {} is not alive",
            id.0
        )))
    }
}

/// The live craft or station `id` names, for the calls that do nothing on any other handle:
/// `CraftCannotDie`, `SetCurrentHealth`, `DestroyCritical` and `SetCanBeDecommissioned` resolve
/// the handle, require a Craft (`queries::engine_craft`: ships, stations, `planet`-class planets
/// and mine arrays) that is not destroyed, and
/// otherwise return silently (read from the executable, static). A `BuildObject` token that
/// never reached an entity id still raises, as in `Ctx::dead_handle`.
pub(super) fn live_craft(ctx: &Shared, name: &str, id: EntityId) -> mlua::Result<Option<EntityId>> {
    if id.0 >= PENDING_TOKEN_BASE {
        return Err(mlua::Error::runtime(format!("A2.{name}: object {} is not alive", id.0)));
    }
    let c = ctx.borrow();
    let craft = c.alive(id).is_some_and(|u| super::queries::engine_craft(&c, u));
    Ok(craft.then_some(id))
}

fn finite_amount(name: &str, label: &str, value: &Value) -> mlua::Result<Fixed> {
    let amount = match value {
        Value::Integer(n) => *n as f64,
        Value::Number(n) if n.is_finite() => *n,
        _ => {
            return Err(mlua::Error::runtime(format!(
                "A2.{name} requires a finite numeric {label} value"
            )));
        }
    };
    Ok(Fixed::from_f64(amount))
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let c = ctx.clone();
    table.set(
        "Exists",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("Exists", &args, 1)?;
            let c = c.borrow();
            c.note_query(id, "Exists");
            Ok(c.unit(id).is_some() && !spawn::is_killed(&c, id))
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "DoesNotExist",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("DoesNotExist", &args, 1)?;
            let c = c.borrow();
            c.note_query(id, "DoesNotExist");
            Ok(c.unit(id).is_none() || spawn::is_killed(&c, id))
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "IsAlive",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("IsAlive", &args, 1)?;
            let c = c.borrow();
            c.note_query(id, "IsAlive");
            Ok(c.alive(id).is_some() && !spawn::is_killed(&c, id))
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "GetLocation",
        lua.create_function(move |lua, args: MultiValue| {
            let id = handle("GetLocation", &args, 1)?;
            // A handle naming nothing live: the engine's constant zero vector (LUA-21).
            let pos = {
                let c = c.borrow();
                match c.alive(id) {
                    Some(u) => pos_f64(u.pos),
                    None => {
                        c.dead_handle("A2", "GetLocation", id)?;
                        crate::api::ABSENT_PATH_LOCATION
                    }
                }
            };
            vector(lua, pos)
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "GetRealTeam",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("GetRealTeam", &args, 1)?;
            let c = c.borrow();
            // A handle naming nothing live (gone, destroyed or dying): team 0 (read from the
            // executable, static; Fleet Operations, Evolution and Roots run the stock routine).
            let Some(u) = c.alive(id) else {
                c.dead_handle("A2", "GetRealTeam", id)?;
                return Ok(Some(0));
            };
            // The true team: a temporary takeover keeps the owner it took the unit from (read
            // from the executable, static).
            Ok(c.view.real_owner(u.id).and_then(|o| c.player_numbering.encode(o)))
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "RemoveObject",
        lua.create_function(move |_, args: MultiValue| {
            super::native_camera::arity("RemoveObject", &args, 1)?;
            let id = nullable_handle("RemoveObject", &args[0])?;
            let mut c = c.borrow_mut();
            if c.unit(id).is_none() {
                return c.dead_handle("A2", "RemoveObject", id);
            }
            if !spawn::is_killed(&c, id) && !spawn::queue_action(&mut c, EntityRef::Existing(id), EntityAction::Remove) {
                return Err(mlua::Error::runtime("A2.RemoveObject: the removal could not be queued"));
            }
            Ok(())
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "SetCurrentHealth",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("SetCurrentHealth", &args, 2)?;
            let hull = finite_amount("SetCurrentHealth", "hull", &args[1])?;
            if let Some(id) = live_craft(&c, "SetCurrentHealth", id)? {
                c.borrow_mut().edit(Edit::Hull(id, hull));
            }
            Ok(())
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "SetSpecialEnergy",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("SetSpecialEnergy", &args, 2)?;
            let energy = finite_amount("SetSpecialEnergy", "energy", &args[1])?;
            {
                let mut c = c.borrow_mut();
                // A handle naming no live craft (gone, destroyed or dying) changes nothing (read
                // from the executable, static).
                let Some(unit) = c.alive(id) else {
                    return c.dead_handle("A2", "SetSpecialEnergy", id);
                };
                if c.def(unit).and_then(sta_sim::specials::energy_def).is_none() {
                    c.unsupported("A2.SetSpecialEnergy: the unit has no special energy pool");
                    return Ok(());
                }
            }
            c.borrow_mut().edit(Edit::SetEnergy(id, energy));
            Ok(())
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "CraftCannotDie",
        lua.create_function(move |_, args: MultiValue| {
            // The nil of an array slot the script never set is the null handle 0, which
            // names no object (read from the executable, static, A1 and A2). The flag
            // stays a strict boolean.
            let id = if args.len() == 2 && matches!(args[0], Value::Nil) { EntityId(0) } else { handle("CraftCannotDie", &args, 2)? };
            let Value::Boolean(on) = &args[1] else {
                return Err(mlua::Error::runtime("A2.CraftCannotDie requires a boolean"));
            };
            if let Some(id) = live_craft(&c, "CraftCannotDie", id)? {
                c.borrow_mut().edit(Edit::Immortal(id, *on));
            }
            Ok(())
        })?,
    )?;

    table.set("Cloak", cloak_function(lua, ctx, "Cloak", true)?)?;
    table.set("Decloak", cloak_function(lua, ctx, "Decloak", false)?)?;

    // void ImmediateCloak(int): exe: a live craft with a cloaking device goes straight to fully
    // cloaked (no cost, no timer, no research check); any other handle does nothing (read from
    // the executable, static). The special-forces gate wraps it like the other orders.
    let c = ctx.clone();
    table.set(
        "ImmediateCloak",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("ImmediateCloak", &args, 1)?;
            let Some(id) = live_craft(&c, "ImmediateCloak", id)? else { return Ok(()) };
            if has_cloak(&c, id) {
                c.borrow_mut().edit(Edit::ImmediateCloak(id));
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

/// Whether the unit `id` names carries a cloaking device.
pub(crate) fn has_cloak(ctx: &Shared, id: EntityId) -> bool {
    let c = ctx.borrow();
    let Some(db) = c.content.as_deref() else { return false };
    c.alive(id).and_then(|u| db.unit(u.def)).is_some_and(|d| sta_sim::specials::cloak_def(db, d).is_some())
}

fn cloak_function(
    lua: &Lua,
    ctx: &Shared,
    name: &'static str,
    on: bool,
) -> mlua::Result<mlua::Function> {
    // void Cloak(int) / Decloak(int): exe: the same handle look-up as `ImmediateCloak`; a handle
    // that names no live craft or station does nothing (read from the executable, static). A
    // unit without a player seat is reported as unsupported by the order bridge.
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        let id = handle(name, &args, 1)?;
        let Some(id) = live_craft(&c, name, id)? else { return Ok(()) };
        c.borrow_mut().order(id, |units| Order::Cloak { units, on });
        Ok(())
    })
}

#[cfg(test)]
#[path = "objects/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "objects/null_handle_tests.rs"]
mod null_handle_tests;
