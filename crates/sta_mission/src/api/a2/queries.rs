//! Read-only DLL-shaped object queries over the latest mission view.

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, PlayerId};

use super::objects::{handle, integer};
use crate::api::{ABSENT_AMOUNT, ABSENT_DISTANCE, Ctx, Shared, ground_dist, pos_f64};

mod station;

pub(super) use station::craft_family;
pub(in crate::api) use station::engine_craft;

fn odf_stem(name: &str) -> &str {
    match name.get(name.len().saturating_sub(4)..) {
        Some(suffix) if suffix.eq_ignore_ascii_case(".odf") => &name[..name.len() - 4],
        _ => name,
    }
}

fn health(lua: &Lua, ctx: &Shared, name: &'static str, max: bool) -> mlua::Result<mlua::Function> {
    let c = ctx.clone();
    lua.create_function(move |lua, args: MultiValue| {
        let id = handle(name, &args, 1)?;
        // A `BuildObject` handle whose object STA64 has not spawned yet: the original's object
        // exists from the call on, with the hull its definition gives (#1445).
        if let Some(hull) = super::dll_objects::pending_hull(lua, id.0) {
            return Ok((if max { hull.1 } else { hull.0 }).to_f32() as f64);
        }
        // A handle naming nothing live answers -1 (LUA-21; read from the executable, static).
        let c = c.borrow();
        let Some(u) = c.alive(id) else {
            c.dead_handle("A2", name, id)?;
            return Ok(ABSENT_AMOUNT);
        };
        Ok(u.hull[if max { 1 } else { 0 }].to_f32() as f64)
    })
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    table.set("IsStation", station::function(lua, ctx)?)?;
    table.set("GetCurrentHealth", health(lua, ctx, "GetCurrentHealth", false)?)?;
    table.set("GetMaxHealth", health(lua, ctx, "GetMaxHealth", true)?)?;
    let c = ctx.clone();
    table.set(
        "GetOriginalRace",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("GetOriginalRace", &args, 1)?;
            let c = c.borrow();
            // A handle naming nothing live (gone, destroyed or dying), or an object without a
            // class: a null name, nil here (read from the executable, static).
            let Some(unit) = c.alive(id) else {
                c.dead_handle("A2", "GetOriginalRace", id)?;
                return Ok(None);
            };
            Ok(c.def(unit).map(|def| def.race.clone()))
        })?,
    )?;
    let c = ctx.clone();
    table.set(
        "GetDistance",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() == 3 {
                return super::conditions::path_distance(&mut c.borrow_mut(), lua, &args);
            }
            let first = handle("GetDistance", &args, 2)?;
            let second = sta_core::EntityId(integer("GetDistance", &args[1])?);
            let c = c.borrow();
            // Either object naming nothing live: the engine answers 1e30 (LUA-21).
            let (Some(a), Some(b)) = (c.alive(first), c.alive(second)) else {
                for id in [first, second] {
                    if c.alive(id).is_none() {
                        c.dead_handle("A2", "GetDistance", id)?;
                    }
                }
                return Ok(ABSENT_DISTANCE);
            };
            // In the ground plane: x and z only (read from the executable, static).
            Ok(ground_dist(pos_f64(a.pos), pos_f64(b.pos)))
        })?,
    )?;
    let c = ctx.clone();
    table.set(
        "IsOdf",
        lua.create_function(move |lua, args: MultiValue| {
            let id = handle("IsOdf", &args, 2)?;
            let Value::String(odf) = &args[1] else {
                return Err(mlua::Error::runtime("A2.IsOdf requires an ODF string"));
            };
            let odf = odf.to_str()?;
            let c = c.borrow();
            let pending = super::dll_objects::pending_spawn(lua, id.0);
            let Some(unit) = c.alive(id).or_else(|| pending.as_ref().map(|handle| &handle.hint)) else { return Ok(false) };
            if c.def(unit).is_none() {
                return Err(mlua::Error::runtime(format!(
                    "A2.IsOdf: object {} has no unit definition",
                    id.0
                )));
            }
            Ok(odf_stem(&c.odf_name(unit)).eq_ignore_ascii_case(odf_stem(&odf)))
        })?,
    )?;
    let c = ctx.clone();
    table.set(
        "IsRace",
        lua.create_function(move |_, args: MultiValue| {
            let id = handle("IsRace", &args, 2)?;
            let Value::String(race) = &args[1] else {
                return Err(mlua::Error::runtime("A2.IsRace requires a race string"));
            };
            let race = race.to_str()?;
            let c = c.borrow();
            let Some(unit) = c.alive(id) else { return Ok(false) };
            let Some(def) = c.def(unit) else {
                return Err(mlua::Error::runtime(format!(
                    "A2.IsRace: object {} has no unit definition",
                    id.0
                )));
            };
            // `SetRace` (SIM-54) changes this unit's race; the definition's is the default.
            let set = c.view.attrs.races.binary_search_by_key(&id, |r| r.0).ok().map(|i| &c.view.attrs.races[i].1);
            Ok(set.unwrap_or(&def.race).eq_ignore_ascii_case(race.as_ref()))
        })?,
    )?;
    // A team's own scan (its units, its sensors, borrowed intel sight), not a confirmed ally's:
    // read from the executable, static (Armada II).
    table.set("IsVisibleToTeam", is_visible_to_team(lua, ctx, Ctx::scans, true)?)?;
    Ok(())
}

/// `IsVisibleToTeam(object, team)` over the sight `sees` answers from. With `engine_mask` (Armada
/// II) the team number is any integer: the engine tests bit `team` modulo 32 of the object's
/// visible-to mask, so it never raises, and a number no seat has answers false (read from the
/// executable, static). Without it (Armada I, not read) a number that is not a seat raises.
pub(in crate::api) fn is_visible_to_team(
    lua: &Lua,
    ctx: &Shared,
    sees: fn(&Ctx, PlayerId, EntityId) -> bool,
    engine_mask: bool,
) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        let id = handle("IsVisibleToTeam", &args, 2)?;
        let c = c.borrow();
        let player = if engine_mask {
            let team = super::conditions::signed_int("IsVisibleToTeam", &args, 1)?;
            let bit = u8::try_from(team.rem_euclid(32)).unwrap_or_default();
            match c.player_numbering.decode(bit).filter(|player| player.is_player()) {
                Some(player) => player,
                None => return Ok(false),
            }
        } else {
            let team = integer("IsVisibleToTeam", &args[1])?;
            u8::try_from(team)
                .ok()
                .and_then(|team| c.player_numbering.decode(team))
                .filter(|player| player.is_player())
                .ok_or_else(|| mlua::Error::runtime("A2.IsVisibleToTeam requires a valid player number"))?
        };
        Ok(c.alive(id).is_some() && sees(&c, player, id))
    })
}

#[cfg(test)]
#[path = "queries/tests.rs"]
mod tests;
