//! Armada I searches and counts no stock mission imports (#2028, B7a): mods may call them. The
//! shared rules are in `api::area_search`; per call (read from the Armada I executable, static):
//!
//! - `GetNearestObject(h)`, `GetNearestVehicle(h)`: the nearest other live object (a ship for
//!   the vehicle form) in the ground plane, any team, derelicts included. The original crashes
//!   on a handle naming no live craft or station; STA64 answers 0 (a deliberate deviation).
//! - `GetNearestVehicle(path, n)`: the nearest ship to point `n`, `n` clamped into the path
//!   (the other path calls reject an index out of range); an unknown path finds nothing.
//! - `GetNearestShipyard(h, team, derelict_ok)`, `GetNearestRepairFacility(h, team)`: in 3D,
//!   yards of `team` in its own scan (team -1: nothing), derelicts only with `derelict_ok` (never
//!   for the repair form), the repair form keeping yards whose class repairs ships.
//! - `CountUnitsInRectangle(path, team, odf, a, b)`: as Armada II's (x and z, edges included).
//! - `CountVisibleUnitsNearPoint(viewer, path, r, team, perceived, odf, n)`: the counter of
//!   `CountVisibleUnitsNearObject` round point `n`; viewer -1 any sight.
//! - An ODF filter given as an empty string matches nothing, as in the original.
//! - `FindGameEvent(name)`: the event's id in the install's events file; 0 for no such event,
//!   also the first event's id.

use mlua::{Lua, Table, Value};
use sta_core::EntityId;

use super::{A, Env, def};
use crate::api::area_search::{self, Area, Count, OdfTest, crewed};
use crate::api::pos_f64;

/// A `char*` ODF argument: nil is the null name.
fn odf(a: &A) -> Option<&str> {
    match a {
        A::Str(s) => Some(s),
        _ => None,
    }
}

/// The live craft or station a handle names; `None` (noted) otherwise.
fn centre(e: &Env, call: &'static str, id: EntityId) -> mlua::Result<Option<(f64, f64, f64)>> {
    let c = e.ctx.borrow();
    match c.alive(id).filter(|u| crewed(&c, u)) {
        Some(u) => Ok(Some(pos_f64(u.pos))),
        None => c.dead_handle("A1", call, id).map(|()| None),
    }
}

/// Point `n` of a path, `None` (noted) when the path or the point is missing.
fn point(lua: &Lua, e: &Env, call: &str, path: &str, n: i64) -> mlua::Result<Option<(f64, f64, f64)>> {
    Ok(e.find_path_point(lua, call, path, n)?.map(pos_f64))
}

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    for (name, ships_only) in [("GetNearestObject", false), ("GetNearestVehicle", true)] {
        let specs: &'static [&'static str] = if ships_only { &["h", "si"] } else { &["h"] };
        table.set(name, def(lua, env, name, specs, move |lua, e, overload, a| {
            let (at, exclude) = if overload == 1 {
                let points = e.find_path(lua, name, a[0].text())?;
                let Some(points) = points.filter(|p| !p.is_empty()) else {
                    e.note_absent(name, a[0].text());
                    return Ok(e.handle_value(None));
                };
                let i = usize::try_from(a[1].int()).unwrap_or(0).min(points.len() - 1);
                (pos_f64(points[i]), EntityId::NONE)
            } else {
                let Some(at) = centre(e, name, a[0].id())? else { return Ok(e.handle_value(None)) };
                (at, a[0].id())
            };
            let c = e.ctx.borrow();
            let found = area_search::nearest_object(&c, at, exclude, |u| !ships_only || area_search::ship(&c, u));
            drop(c);
            Ok(e.handle_value(found))
        })?)?;
    }

    for (name, repair_only) in [("GetNearestShipyard", false), ("GetNearestRepairFacility", true)] {
        let specs: &'static [&'static str] = if repair_only { &["hi"] } else { &["hib"] };
        table.set(name, def(lua, env, name, specs, move |_, e, _, a| {
            let team = e.team_filter(name, a[1].int())?;
            let Some(at) = centre(e, name, a[0].id())? else { return Ok(e.handle_value(None)) };
            let found = area_search::nearest_yard(&e.ctx.borrow(), at, team, repair_only, !repair_only && a[2].boolean());
            Ok(e.handle_value(found))
        })?)?;
    }

    table.set("CountUnitsInRectangle", def(lua, env, "CountUnitsInRectangle", &["siSii"], |lua, e, _, a| {
        let name = "CountUnitsInRectangle";
        let team = e.team_filter(name, a[1].int())?;
        let (pa, pb) = (point(lua, e, name, a[0].text(), a[3].int())?, point(lua, e, name, a[0].text(), a[4].int())?);
        let (Some(pa), Some(pb)) = (pa, pb) else { return Ok(Value::Integer(0)) };
        let c = e.ctx.borrow();
        let q = Count { area: Area::Rect { a: pa, b: pb }, team, odf: OdfTest::Is(odf(&a[2])), seen: None, perceived: false };
        Ok(Value::Integer(area_search::count(&c, &q) as i64))
    })?)?;

    table.set("CountVisibleUnitsNearPoint", def(lua, env, "CountVisibleUnitsNearPoint", &["isfibSi"], |lua, e, _, a| {
        let name = "CountVisibleUnitsNearPoint";
        let viewer = e.team_filter(name, a[0].int())?;
        let team = e.team_filter(name, a[3].int())?;
        let Some(centre) = point(lua, e, name, a[1].text(), a[6].int())? else { return Ok(Value::Integer(0)) };
        let c = e.ctx.borrow();
        let seen = viewer.map(|v| c.scanned_ids(v));
        let q = Count { area: Area::Circle { centre, radius: a[2].num() }, team, odf: OdfTest::Is(odf(&a[5])), seen: seen.as_ref(), perceived: a[4].boolean() };
        Ok(Value::Integer(area_search::count(&c, &q) as i64))
    })?)?;

    table.set("FindGameEvent", def(lua, env, "FindGameEvent", &["S"], |_, e, _, a| {
        Ok(Value::Integer(area_search::game_event(&e.ctx.borrow(), odf(&a[0]))))
    })?)?;
    Ok(())
}
