//! MMM's `UI:addMinimapMark(position, radius, step, colour)`: the minimap ring of `MinimapMessage`
//! (`radar_ping` in the client) at a `Vector`, in the colour given.
//!
//! Rule (the loader's source, `UI_Internal.cpp`, and the engine's mark routine, read from the
//! executable, static): the loader fills a mark with the position, the radius (as the current and
//! the starting radius), the step and the colour, and no lifetime, and hands it to the minimap the
//! way `MinimapMessage` does; such a mark shrinks once and is removed. Nothing else happens: no
//! text and no sound. The radius is a C `int` (a fractional number is cut toward zero).

use mlua::{MultiValue, Table, Value};
use sta_core::Fixed;
use sta_sim::command::Edit;
use sta_sim::present::{Arg, Presentation};

use crate::api::Shared;

fn bad(what: &str) -> mlua::Error {
    mlua::Error::runtime(format!("UI:addMinimapMark {what}"))
}

fn number(v: &Value, what: &str) -> mlua::Result<f64> {
    match v {
        Value::Integer(i) => Ok(*i as f64),
        Value::Number(n) if n.is_finite() => Ok(*n),
        _ => Err(bad(&format!("{what} must be a finite number"))),
    }
}

fn field(t: &Table, key: &str, what: &str) -> mlua::Result<f64> {
    number(&t.get::<Value>(key)?, what)
}

/// Queues the mark as `Presentation::Call` `UI.addMinimapMark` with the position (x, y, z), the
/// radius, the step and the colour (r, g, b), in that order. The colour's channels are kept between
/// none and full (STA64's clamp: the minimap cannot draw more than full or less than none).
pub(super) fn add(ctx: &Shared, args: MultiValue) -> mlua::Result<()> {
    let args = args.into_vec();
    let [Value::Table(pos), radius, step, Value::Table(colour)] = args.as_slice() else {
        return Err(bad("expects (Vector, radius, step, Color)"));
    };
    // Read everything before borrowing the context: a table read can run Lua.
    let at = [field(pos, "x", "position")?, field(pos, "y", "position")?, field(pos, "z", "position")?];
    let radius = number(radius, "radius")?.trunc();
    if radius.abs() >= 2_147_483_648.0 {
        return Err(bad("radius must fit a 32-bit integer"));
    }
    let step = number(step, "step")?;
    let rgb = [field(colour, "r", "colour")?, field(colour, "g", "colour")?, field(colour, "b", "colour")?];
    let mut out: Vec<Arg> = at.iter().map(|v| Arg::Num(Fixed::from_f64(*v))).collect();
    out.push(Arg::Int(radius as i64));
    out.push(Arg::Num(Fixed::from_f64(step)));
    out.extend(rgb.iter().map(|v| Arg::Num(Fixed::from_f64(v.clamp(0.0, 1.0)))));
    ctx.borrow_mut().edit(Edit::Present(Presentation::Call { name: "UI.addMinimapMark".into(), args: out }));
    Ok(())
}

#[cfg(test)]
#[path = "minimap_mark_tests.rs"]
mod tests;
