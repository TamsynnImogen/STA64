//! Exact A2 camera requests retained in the presentation command stream.

use std::cell::Cell;

use mlua::{Lua, MultiValue, Table, Value};
use sta_core::{EntityId, Fixed, PlayerId};
use sta_sim::command::{CommandKind, Edit};
use sta_sim::present::{Arg, Presentation};

use super::objects::{integer, live, nullable_handle};
use crate::api::camera_intent::note_centred_on_path;
use crate::api::{Shared, pos_f64, spawn};

pub(super) fn arity(name: &str, args: &MultiValue, expected: usize) -> mlua::Result<()> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(mlua::Error::runtime(format!(
            "A2.{name} requires exactly {expected} argument(s)"
        )))
    }
}

pub(super) fn entity(ctx: &Shared, name: &str, value: &Value) -> mlua::Result<Arg> {
    let id = EntityId(integer(name, value)?);
    live(ctx, name, id)?;
    Ok(Arg::Entity(id))
}

/// A `CineractiveShot` handle. The shot takes any object that resolves, a dying one included
/// (the camera may frame an exploding ship); for a handle that no longer resolves it does nothing,
/// silently (read from the executable, static). `None` is that case. The nil of an array slot the
/// script never set is the null handle, which resolves to nothing (read from the executable,
/// static). A `BuildObject` token that never reached an entity id still raises, as in
/// `Ctx::dead_handle`.
fn shot_entity(ctx: &Shared, value: &Value) -> mlua::Result<Option<Arg>> {
    let id = nullable_handle("CineractiveShot", value)?;
    let c = ctx.borrow();
    if c.unit(id).is_none() || spawn::is_killed(&c, id) {
        c.dead_handle("A2", "CineractiveShot", id)?;
        return Ok(None);
    }
    Ok(Some(Arg::Entity(id)))
}

pub(super) fn number(name: &str, value: &Value) -> mlua::Result<Arg> {
    let n = match value {
        Value::Integer(n) => *n as f64,
        Value::Number(n) => *n,
        _ => {
            return Err(mlua::Error::runtime(format!(
                "A2.{name} requires a finite numeric value"
            )))
        }
    };
    if !n.is_finite() || !(-2_147_483_648.0..2_147_483_648.0).contains(&n) {
        return Err(mlua::Error::runtime(format!(
            "A2.{name} requires a number within signed 32.32 range"
        )));
    }
    Ok(Arg::Num(Fixed::from_f64(n)))
}

pub(super) fn boolean(name: &str, value: &Value) -> mlua::Result<Arg> {
    match value {
        Value::Boolean(value) => Ok(Arg::Bool(*value)),
        _ => Err(mlua::Error::runtime(format!("A2.{name} requires a boolean"))),
    }
}

pub(super) fn text(name: &str, value: &Value) -> mlua::Result<Arg> {
    let Value::String(value) = value else {
        return Err(mlua::Error::runtime(format!("A2.{name} requires a string")));
    };
    let value = value.to_str()?;
    if value.contains('\0') {
        return Err(mlua::Error::runtime(format!("A2.{name} string contains NUL")));
    }
    Ok(Arg::Text(value.to_owned()))
}

fn point_index(name: &str, value: &Value) -> mlua::Result<Arg> {
    match value {
        Value::Integer(value) if (0..=i32::MAX as i64).contains(value) => Ok(Arg::Int(*value)),
        _ => Err(mlua::Error::runtime(format!(
            "A2.{name} requires a nonnegative signed-32-bit path point index"
        ))),
    }
}

pub(super) fn submit(ctx: &Shared, name: &str, args: Vec<Arg>) -> mlua::Result<()> {
    let presentation = Presentation::Call {
        name: format!("A2.{name}"),
        args,
    };
    ctx.borrow_mut()
        .try_push(PlayerId::SCRIPT, CommandKind::Edit(Edit::Present(presentation)))
        .map_err(|reason| mlua::Error::runtime(format!("A2.{name}: {reason}")))?;
    Ok(())
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let c = ctx.clone();
    table.set(
        "CenterCamera",
        lua.create_function(move |_, args: MultiValue| {
            // Two overloads (decorated names, static): an object, or a path name and its point.
            let arguments = match args.len() {
                1 => {
                    let id = nullable_handle("CenterCamera", &args[0])?;
                    let mut c = c.borrow_mut();
                    let place = c.alive(id).filter(|_| !spawn::is_killed(&c, id)).map(|u| c.placed(id, u.pos));
                    let Some(place) = place else {
                        return c.dead_handle("A2", "CenterCamera", id);
                    };
                    c.camera.note_centred(pos_f64(place));
                    vec![Arg::Entity(id)]
                }
                2 => {
                    let (path, point) = (text("CenterCamera", &args[0])?, point_index("CenterCamera", &args[1])?);
                    if let (Arg::Text(path), Arg::Int(point)) = (&path, &point) {
                        note_centred_on_path(&mut c.borrow_mut(), path, *point);
                    }
                    vec![path, point]
                }
                _ => return Err(mlua::Error::runtime("A2.CenterCamera requires exactly 1 or 2 argument(s)")),
            };
            submit(&c, "CenterCamera", arguments)
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "SetCameraZoom",
        lua.create_function(move |_, args: MultiValue| {
            arity("SetCameraZoom", &args, 1)?;
            let arguments = vec![number("SetCameraZoom", &args[0])?];
            submit(&c, "SetCameraZoom", arguments)
        })?,
    )?;

    let c = ctx.clone();
    table.set(
        "CineractiveConstantSpeed",
        lua.create_function(move |_, args: MultiValue| {
            arity("CineractiveConstantSpeed", &args, 1)?;
            let arguments = vec![boolean("CineractiveConstantSpeed", &args[0])?];
            submit(&c, "CineractiveConstantSpeed", arguments)
        })?,
    )?;

    // `CineractiveCameraOffset` and `CineractiveTargetOffset`: `(x, y, z, rel)` or `(path, speed,
    // rel)`, the eye's and the target's offset (the shot model, `crate::cineractive`).
    for n in ["CineractiveCameraOffset", "CineractiveTargetOffset"] {
        let c = ctx.clone();
        table.set(
            n,
            lua.create_function(move |_, args: MultiValue| {
                let arguments = match args.len() {
                    4 => vec![number(n, &args[0])?, number(n, &args[1])?, number(n, &args[2])?, boolean(n, &args[3])?],
                    3 => vec![text(n, &args[0])?, number(n, &args[1])?, boolean(n, &args[2])?],
                    _ => return Err(mlua::Error::runtime(format!("A2.{n} requires exactly 3 or 4 argument(s)"))),
                };
                submit(&c, n, arguments)
            })?,
        )?;
    }

    // `CineractiveShotTrackLeft(eyePath, eyePoint, targetPath, targetPoint, object)`: the
    // object must resolve, as for `CineractiveShot`; one that does not leaves the tracks as
    // they are and resets Done.
    let c = ctx.clone();
    table.set(
        "CineractiveShotTrackLeft",
        lua.create_function(move |_, args: MultiValue| {
            let n = "CineractiveShotTrackLeft";
            arity(n, &args, 5)?;
            let arguments = vec![text(n, &args[0])?, point_index(n, &args[1])?, text(n, &args[2])?, point_index(n, &args[3])?];
            match shot_entity(&c, &args[4])? {
                Some(object) => submit(&c, n, arguments.into_iter().chain([object]).collect()),
                None => submit(&c, n, vec![Arg::Entity(EntityId::NONE)]),
            }
        })?,
    )?;

    // `SetPathSegmentSpeedModifier(segment, factor)`: multiplies one constant-speed factor.
    let c = ctx.clone();
    table.set(
        "SetPathSegmentSpeedModifier",
        lua.create_function(move |_, args: MultiValue| {
            let n = "SetPathSegmentSpeedModifier";
            arity(n, &args, 2)?;
            // Any signed index: one outside the factor list does nothing (read from the executable, static).
            let segment = match &args[0] {
                Value::Integer(i) if i32::try_from(*i).is_ok() => *i,
                _ => return Err(mlua::Error::runtime(format!("A2.{n} requires a signed 32-bit segment index"))),
            };
            let arguments = vec![Arg::Int(segment), number(n, &args[1])?];
            submit(&c, n, arguments)
        })?,
    )?;

    // Twelve overloads in the executable (decorated names, static): the first
    // argument is a handle or a path name, then a path point (int) or
    // parameter (float), then a handle, a second path with its point or
    // parameter, a flag, or nothing. Each shape retains its arguments.
    let c = ctx.clone();
    table.set(
        "CineractiveShot",
        lua.create_function(move |_, args: MultiValue| {
            let is_text = |v: &Value| matches!(v, Value::String(_));
            let is_num = |v: &Value| matches!(v, Value::Integer(_) | Value::Number(_));
            let is_bool = |v: &Value| matches!(v, Value::Boolean(_));
            let param = |v: &Value| match v {
                Value::Integer(_) => point_index("CineractiveShot", v),
                _ => number("CineractiveShot", v),
            };
            let n = "CineractiveShot";
            let gone = Cell::new(false);
            let object = |v: &Value| -> mlua::Result<Arg> {
                Ok(shot_entity(&c, v)?.unwrap_or_else(|| {
                    gone.set(true);
                    Arg::Int(0)
                }))
            };
            let a: Vec<&Value> = args.iter().collect();
            let arguments = match a.as_slice() {
                [x, y] if is_bool(y) => vec![object(x)?, boolean(n, y)?],
                [x, y] => vec![object(x)?, object(y)?],
                [p, t, z] if is_text(p) && is_num(t) && is_bool(z) => vec![text(n, p)?, param(t)?, boolean(n, z)?],
                [p, t, z] if is_text(p) && is_num(t) => vec![text(n, p)?, param(t)?, object(z)?],
                [h, p, t] if is_text(p) && is_num(t) => vec![object(h)?, text(n, p)?, param(t)?],
                [p, t, q, u] if is_text(p) && is_num(t) && is_text(q) && is_num(u) => {
                    vec![text(n, p)?, param(t)?, text(n, q)?, param(u)?]
                }
                _ => {
                    return Err(mlua::Error::runtime(
                        "A2.CineractiveShot: no overload takes these arguments (2 to 4 of handle/path/number/flag)",
                    ));
                }
            };
            // Even a missing endpoint resets Done. A single null handle
            // cannot form a shot, so the existing tracks continue.
            submit(&c, n, if gone.get() { vec![Arg::Entity(EntityId::NONE)] } else { arguments })
        })?,
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "native_camera/tests.rs"]
mod tests;
