//! `entity.scale` and `player.color` of the Roots loader (#2028 batch H1): what a unit is drawn at and
//! what colour a seat is drawn in, simulation state every peer draws alike (`sta_sim::script_draw`).
//!
//! Rules (the loader's source and the executable, static):
//!
//! - `entity.scale = v` switches the unit's scaling on and sets the vector; a dead handle does nothing.
//!   `entity.scale` reads the vector, the undefined vector (the loader's zero vector) on a dead handle.
//!   The value before any write is not read: STA64 answers (1, 1, 1) (interim).
//! - `player.color = c` writes the team and the minimap colour; `player.color` reads the team colour.
//!   Before a script writes one it is the colour the seat's team record in the map names, an entry of the
//!   content's colour table: the original applies lobby colours only outside its scripted-mission game
//!   type. The mission's start writes it as simulation state ([`crate::start_stock`]), so it reads back from
//!   there. A seat whose map names no usable entry answers white (not read).
//!
//! A write reads back at once: the pending edit counts until the simulation shows it.

use mlua::{AnyUserData, Lua, Value};
use sta_core::{Fixed, PlayerId};
use sta_sim::command::{CommandKind, Edit};

use super::entity::Entity;
use super::{Ctx, Shared};

/// The scale before any write (interim), and the colour of a seat without a map colour (see the module).
const UNSCALED: [Fixed; 3] = [Fixed::ONE; 3];
const WHITE: [Fixed; 3] = [Fixed::ONE; 3];

fn f64s(v: [Fixed; 3]) -> (f64, f64, f64) {
    let [x, y, z] = v.map(|c| f64::from(c.to_f32()));
    (x, y, z)
}

/// The last pending edit this tick that `pick` answers for.
fn pending<T>(c: &Ctx, pick: impl Fn(&Edit) -> Option<T>) -> Option<T> {
    c.commands.iter().rev().find_map(|cmd| match &cmd.kind {
        CommandKind::Edit(e) => pick(e),
        _ => None,
    })
}

/// A finite number within what [`Fixed`] holds.
fn fixed(call: &str, v: Value) -> mlua::Result<Fixed> {
    match v {
        Value::Integer(i) if i.unsigned_abs() < 1 << 31 => Ok(Fixed::from_int(i as i32)),
        Value::Number(n) if n.is_finite() && n.abs() < 2_147_483_648.0 => Ok(Fixed::from_f64(n)),
        _ => Err(mlua::Error::runtime(format!("{call} requires finite numbers"))),
    }
}

/// `entity.scale`.
pub(super) fn scale(lua: &Lua, e: &Entity) -> mlua::Result<mlua::Table> {
    let Some(id) = e.with(|_, u| u.map(|u| u.id)) else {
        return super::vector(lua, (0.0, 0.0, 0.0));
    };
    let c = e.ctx.borrow();
    let s = pending(&c, |e| match e {
        Edit::EntityScale(at, s) if *at == id => Some(*s),
        _ => None,
    })
    .or_else(|| c.view.appearance.script_scale(id))
    .unwrap_or(UNSCALED);
    drop(c);
    super::vector(lua, f64s(s))
}

/// `entity.scale = v`.
pub(super) fn set_scale(this: &AnyUserData, value: Value) -> mlua::Result<()> {
    const CALL: &str = "Entity.scale";
    let Value::Table(t) = value else {
        return Err(mlua::Error::runtime(format!("{CALL} requires a Vector")));
    };
    // Read before borrowing the context: a table read can run Lua.
    let s = [fixed(CALL, t.get("x")?)?, fixed(CALL, t.get("y")?)?, fixed(CALL, t.get("z")?)?];
    let e = this.borrow::<Entity>()?;
    let Some(id) = e.with(|_, u| u.map(|u| u.id)) else { return Ok(()) };
    super::edit_feedback::queue(&mut e.ctx.borrow_mut(), CALL, Edit::EntityScale(id, s))
}

/// `player.color`.
pub(super) fn colour(lua: &Lua, ctx: &Shared, seat: PlayerId) -> mlua::Result<Value> {
    let rgb = {
        let c = ctx.borrow();
        pending(&c, |e| match e {
            Edit::SeatColour(at, rgb) if *at == seat => Some(*rgb),
            _ => None,
        })
        .or_else(|| c.view.appearance.seat_colour(seat))
        .unwrap_or(WHITE)
    };
    // `Color` is the prelude's callable table.
    lua.load("return Color(...)").set_name("=Player.color").call(f64s(rgb))
}

/// `player.color = c`.
pub(super) fn set_colour(ctx: &Shared, seat: PlayerId, value: &Value) -> mlua::Result<()> {
    let rgb = super::script_text::colour("Player.color", value)?;
    super::edit_feedback::queue(&mut ctx.borrow_mut(), "Player.color", Edit::SeatColour(seat, rgb))
}
