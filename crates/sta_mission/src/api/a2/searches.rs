//! Armada II searches and counts no stock mission calls (#2028, B7a): mods may call them.
//! The shared rules are in `api::area_search`; per call (read from the executable, static;
//! Fleet Operations 3.2.7, Evolution and Roots run the stock bodies):
//!
//! - `CountUnitsNearPoint(path, r, team, odf, n)` and
//!   `CountVisibleUnitsNearPoint(viewer, path, r, team, perceived, odf, n)`: round point `n` of
//!   the path (no such path or point: 0), in the ground plane. `viewer` 0 or more: only objects
//!   in that team's own scan (as `GetNearestObjectNearPosition`'s mask).
//! - `CountUnitsInRectangle(path, team, odf, a, b)`: inside the rectangle points `a` and `b` of
//!   the path span (x and z, edges included; either point missing: 0).
//!   `CountUnitsInRectangle2` is the same but counts the objects that are **not** of the ODF; a
//!   nil ODF matches nothing, so it counts every object.
//! - `GetNearestObjectNearPath(path, r, team, odf, mask, perceived)`:
//!   `GetNearestObjectNearPosition` round the path's **first** point (no index argument); an
//!   unknown path finds nothing.
//! - `GetNearestObject(h)`, `GetNearestVehicle(h)`: the nearest other object (a Craft for the
//!   vehicle form: a ship, a station, a `planet`-class planet or a mine array) in the ground
//!   plane. The original crashes on a handle naming no live craft or station; STA64 answers 0
//!   (a deliberate deviation).
//! - `GetNearestVehicle(path, n)`: the nearest Craft to point `n`, `n` clamped into the path; an
//!   unknown or empty path finds nothing.
//! - `GetNearestStarbase(h, team)`, `GetNearestRepairFacility(h, team)`: 3D. A handle naming no
//!   live craft or station answers 0. The repair-facility team is also the viewing team, so a
//!   negative team finds nothing; its list holds the starbases too (those whose ODF repairs).
//! - `FindGameEvent(name)`: the number of the first block of that name in the install's events
//!   file, every block counted (a repeated name too); 0 for no such event, which is also the
//!   first event's id.
//! - `GetInputControlPointer(name)`: a function that reads the named control from
//!   `A2.inputControls` by lower-case name, 0 for a control it does not hold. Nothing fills the
//!   table: per-client input stays out of lockstep mission Lua (`input_controls.rs`), so every
//!   control reads 0. The original returns a pointer that is never null, even for an unknown
//!   name, into the local machine's control values.

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::EntityId;

use super::conditions::{arity, handle, int, query, team, text};
use super::dll_objects::lookup_path;
use super::queries::engine_craft;
use crate::api::area_search::{self, Area, Count, OdfTest, crewed};
use crate::api::{Ctx, Shared, pos_f64, vector};

fn num(name: &str, args: &MultiValue, i: usize) -> mlua::Result<f64> {
    match &args[i] {
        Value::Integer(n) => Ok(*n as f64),
        Value::Number(n) if n.is_finite() => Ok(*n),
        _ => Err(mlua::Error::runtime(format!("A2.{name} argument {} must be a finite number", i + 1))),
    }
}

fn boolean(name: &str, args: &MultiValue, i: usize) -> mlua::Result<bool> {
    match &args[i] {
        Value::Boolean(b) => Ok(*b),
        _ => Err(mlua::Error::runtime(format!("A2.{name} argument {} must be a boolean", i + 1))),
    }
}

/// A team argument where any negative number is any team.
fn team_filter(c: &Ctx, name: &str, n: i64) -> mlua::Result<Option<sta_core::PlayerId>> {
    if n < 0 { Ok(None) } else { team(c, name, n).map(Some) }
}

/// The points of `A2.paths[path]`; `None` (noted) when the map has no such path.
fn path_points(lua: &Lua, ctx: &Shared, name: &str, path: Option<&str>) -> mlua::Result<Option<Vec<(f64, f64, f64)>>> {
    let a2: Table = lua.globals().raw_get("A2")?;
    let Value::Table(paths) = a2.raw_get::<Value>("paths")? else {
        return Err(mlua::Error::runtime(format!("A2.{name}: A2.paths is missing")));
    };
    let shown = path.unwrap_or_default();
    let Some(points) = path.map(|p| lookup_path(&paths, p)).transpose()?.flatten() else {
        ctx.borrow_mut().note_absent_path(format!("absent path '{shown}' (A2.{name})"));
        return Ok(None);
    };
    let mut out = Vec::new();
    for p in points.sequence_values::<Table>() {
        let p = p?;
        let get = |k: &str| p.raw_get::<f64>(k).ok().filter(|v| v.is_finite());
        match (get("x"), get("y"), get("z")) {
            (Some(x), Some(y), Some(z)) => out.push((x, y, z)),
            _ => return Err(mlua::Error::runtime(format!("A2.{name}: path '{shown}' has a malformed point"))),
        }
    }
    Ok(Some(out))
}

/// Point `n` of `points`, if both exist.
fn nth(points: &Option<Vec<(f64, f64, f64)>>, n: i64) -> Option<(f64, f64, f64)> {
    points.as_ref().and_then(|p| usize::try_from(n).ok().and_then(|i| p.get(i).copied()))
}

/// The live craft or station a handle names; `None` (noted) otherwise.
fn centre(c: &Ctx, name: &'static str, id: EntityId) -> mlua::Result<Option<(f64, f64, f64)>> {
    c.note_query(id, name);
    match c.alive(id).filter(|u| crewed(c, u)) {
        Some(u) => Ok(Some(pos_f64(u.pos))),
        None => c.dead_handle("A2", name, id).map(|()| None),
    }
}

fn found(id: Option<EntityId>) -> i64 {
    id.map_or(0, |id| i64::from(id.0))
}

/// A call that reads `A2.paths`: `f` gets the Lua state and the shared context.
fn path_query(lua: &Lua, ctx: &Shared, name: &'static str, n: usize, f: impl Fn(&Lua, &Shared, &MultiValue) -> mlua::Result<i64> + 'static) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |lua, args: MultiValue| {
        arity(name, &args, n)?;
        f(lua, &c, &args)
    })
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    table.set("CountUnitsNearPoint", path_query(lua, ctx, "CountUnitsNearPoint", 5, |lua, ctx, a| {
        let name = "CountUnitsNearPoint";
        let (radius, odf, n) = (num(name, a, 1)?, text(name, a, 3)?, int(name, a, 4)?);
        let owner = team_filter(&ctx.borrow(), name, int(name, a, 2)?)?;
        let points = path_points(lua, ctx, name, text(name, a, 0)?.as_deref())?;
        let c = ctx.borrow();
        c.note_team_query(owner, name);
        let Some(centre) = nth(&points, n) else { return Ok(0) };
        let q = Count { area: Area::Circle { centre, radius }, team: owner, odf: OdfTest::Is(odf.as_deref()), seen: None, perceived: false };
        Ok(area_search::count(&c, &q) as i64)
    })?)?;

    table.set("CountVisibleUnitsNearPoint", path_query(lua, ctx, "CountVisibleUnitsNearPoint", 7, |lua, ctx, a| {
        let name = "CountVisibleUnitsNearPoint";
        let (viewer, radius, perceived, odf, n) = (int(name, a, 0)?, num(name, a, 2)?, boolean(name, a, 4)?, text(name, a, 5)?, int(name, a, 6)?);
        let owner = team_filter(&ctx.borrow(), name, int(name, a, 3)?)?;
        let points = path_points(lua, ctx, name, text(name, a, 1)?.as_deref())?;
        let c = ctx.borrow();
        c.note_team_query(owner, name);
        let Some(centre) = nth(&points, n) else { return Ok(0) };
        let seen = super::near_mask::visible(&c, viewer);
        let q = Count { area: Area::Circle { centre, radius }, team: owner, odf: OdfTest::Is(odf.as_deref()), seen: seen.as_ref(), perceived };
        Ok(area_search::count(&c, &q) as i64)
    })?)?;

    for (name, inverted) in [("CountUnitsInRectangle", false), ("CountUnitsInRectangle2", true)] {
        table.set(name, path_query(lua, ctx, name, 5, move |lua, ctx, a| {
            let (odf, first, second) = (text(name, a, 2)?, int(name, a, 3)?, int(name, a, 4)?);
            let owner = team_filter(&ctx.borrow(), name, int(name, a, 1)?)?;
            let points = path_points(lua, ctx, name, text(name, a, 0)?.as_deref())?;
            let c = ctx.borrow();
            c.note_team_query(owner, name);
            let (Some(pa), Some(pb)) = (nth(&points, first), nth(&points, second)) else { return Ok(0) };
            let odf = if inverted { OdfTest::IsNot(odf.as_deref()) } else { OdfTest::Is(odf.as_deref()) };
            let q = Count { area: Area::Rect { a: pa, b: pb }, team: owner, odf, seen: None, perceived: false };
            Ok(area_search::count(&c, &q) as i64)
        })?)?;
    }

    // Through the bound `GetNearestObjectNearPosition`, as the engine calls its own slot.
    let near_position: Function = table.get("GetNearestObjectNearPosition")?;
    let c = ctx.clone();
    table.set("GetNearestObjectNearPath", lua.create_function(move |lua, args: MultiValue| {
        let name = "GetNearestObjectNearPath";
        arity(name, &args, 6)?;
        let points = path_points(lua, &c, name, text(name, &args, 0)?.as_deref())?;
        let Some(first) = nth(&points, 0) else { return Ok(Value::Integer(0)) };
        let mut rest: Vec<Value> = args.into_iter().skip(1).collect();
        rest.insert(0, Value::Table(vector(lua, first)?));
        rest.push(Value::Integer(0));
        near_position.call::<Value>(MultiValue::from_iter(rest))
    })?)?;

    for (name, ships_only) in [("GetNearestObject", false), ("GetNearestVehicle", true)] {
        let c = ctx.clone();
        table.set(name, lua.create_function(move |lua, args: MultiValue| {
            // `GetNearestVehicle(path, n)`: the nearest Craft to point `n`, clamped into the path.
            if ships_only && args.len() == 2 {
                let n = int(name, &args, 1)?;
                let points = path_points(lua, &c, name, text(name, &args, 0)?.as_deref())?.unwrap_or_default();
                let Some(last) = points.len().checked_sub(1) else { return Ok(0) };
                let at = points[usize::try_from(n).unwrap_or(0).min(last)];
                let c = c.borrow();
                return Ok(found(area_search::nearest_object(&c, at, EntityId::NONE, |u| engine_craft(&c, u))));
            }
            arity(name, &args, 1)?;
            let id = handle(name, &args, 0)?;
            let c = c.borrow();
            let Some(at) = centre(&c, name, id)? else { return Ok(0) };
            Ok(found(area_search::nearest_object(&c, at, id, |u| !ships_only || engine_craft(&c, u))))
        })?)?;
    }

    table.set("GetNearestStarbase", query(lua, ctx, "GetNearestStarbase", 2, |c, a| {
        let name = "GetNearestStarbase";
        let owner = team_filter(c, name, int(name, a, 1)?)?;
        let Some(at) = centre(c, name, handle(name, a, 0)?)? else { return Ok(0) };
        Ok(found(area_search::nearest_starbase(c, at, owner)))
    })?)?;

    table.set("GetNearestRepairFacility", query(lua, ctx, "GetNearestRepairFacility", 2, |c, a| {
        let name = "GetNearestRepairFacility";
        let owner = team_filter(c, name, int(name, a, 1)?)?;
        let Some(at) = centre(c, name, handle(name, a, 0)?)? else { return Ok(0) };
        Ok(found(area_search::nearest_yard(c, at, owner, true, false)))
    })?)?;

    table.set("FindGameEvent", query(lua, ctx, "FindGameEvent", 1, |c, a| {
        Ok(area_search::game_event(c, text("FindGameEvent", a, 0)?.as_deref()))
    })?)?;

    // Never filled (`input_controls.rs`): every control reads 0.
    let controls = lua.create_table()?;
    table.set("inputControls", controls)?;
    let a2 = table.clone();
    table.set("GetInputControlPointer", lua.create_function(move |lua, args: MultiValue| {
        let name = "GetInputControlPointer";
        arity(name, &args, 1)?;
        let control = text(name, &args, 0)?.unwrap_or_default().to_ascii_lowercase();
        let a2 = a2.clone();
        lua.create_function(move |_, ()| {
            let Value::Table(controls) = a2.raw_get::<Value>("inputControls")? else { return Ok(0) };
            Ok(controls.raw_get::<Option<i64>>(control.as_str())?.unwrap_or(0))
        })
    })?)?;
    Ok(())
}

#[cfg(test)]
#[path = "searches/tests.rs"]
mod tests;
