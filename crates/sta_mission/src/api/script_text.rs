//! Text a Roots script puts on screen: `UI:addMessage`, the `print` lines and `clearPrint`, and the
//! HUD's team text (`UI.teamText`, Armada II `SetTeamText`).
//!
//! Rules (the Roots loader's source and the executable, static):
//!
//! - `UI:addMessage(text, x, y, justify, colour, fade, seconds)` hands the text to the engine's
//!   overlay text at (`x`, `y`) of the game view (whole numbers, not normalised), with the
//!   justification and colour given, in the default font, not looked up in the string table, and
//!   answers the overlay's id. The loader takes it down when `seconds` of game time have passed,
//!   fading it out when `fade` is set.
//! - `print(...)` also shows its text in one of [`PRINT_LINES`] white lines down the left of the
//!   screen, at (50, 50 + 30 i), top-left justified, until cleared: each print takes the next line,
//!   and a print past the last line clears them all first and starts again at the top.
//!   `clearPrint()` clears them and starts again at the top. Only the Roots profile's loader does this
//!   (Roots runs the mission loader whose `print` it is); on the other profiles `print` writes the
//!   mission log only.
//! - The team text is one buffer: a write replaces it (an empty one hides the line), a read answers
//!   the last text written, as given.
//!
//! The nebula tumble weights (`deltaRoll`, `deltaPitch`, `deltaYaw`) are kept here too: drawing reads them
//! and nothing else.
//!
//! None of it is simulation state: each call is an [`Edit::Present`] every peer and every replay
//! sees, and the client draws it (`ui::script_text` in `sta64`). The `print` lines go out once per
//! tick, as the difference between what the clients were sent and what the lines hold
//! ([`flush`]), so a script printing in a loop sends at most [`PRINT_LINES`] lines (and as many
//! removals) a tick. The numbering of the overlay ids
//! is STA64's (from 1; the engine counter's first value is not read), and the same on every peer.

use mlua::{Lua, Table, Value};
use sta_core::{EntityId, Fixed};
use sta_sim::command::Edit;
use sta_sim::present::Presentation;

use super::Shared;

/// The loader's number of `print` lines.
pub(crate) const PRINT_LINES: usize = 20;
/// Where the first `print` line goes, and how far below the last each next one is.
const PRINT_AT: (i32, i32) = (50, 50);
const PRINT_STEP: i32 = 30;
/// The loader's `UI.Justify.TopLeft`.
const TOP_LEFT: u8 = 0;

/// What the script's text calls remember between calls.
#[derive(Debug, Default)]
pub struct Store {
    /// The last overlay id handed out.
    last_id: u32,
    /// The overlay id and text on each `print` line, if any.
    lines: [Option<(u32, String)>; PRINT_LINES],
    /// The overlay id the clients were last sent for each line.
    sent: [Option<u32>; PRINT_LINES],
    /// The line the next `print` takes.
    next_line: usize,
    /// The team text as last written.
    pub(crate) team_text: String,
    /// The tumble weights (roll, pitch, yaw) scripts wrote, by nebula.
    spins: std::collections::BTreeMap<EntityId, [Fixed; 3]>,
}

impl Store {
    /// A nebula's tumble weights: what a script wrote, else the zeros the loader writes at mission start.
    pub(crate) fn spin(&self, nebula: EntityId) -> [Fixed; 3] {
        self.spins.get(&nebula).copied().unwrap_or([Fixed::ZERO; 3])
    }

    /// Every nebula's weights a script set.
    pub(crate) fn spins(&self) -> Vec<(EntityId, [Fixed; 3])> {
        self.spins.iter().map(|(&n, &a)| (n, a)).collect()
    }
}

fn bad(call: &str, what: &str) -> mlua::Error {
    mlua::Error::runtime(format!("{call} {what}"))
}

/// A finite number that fits the overlay's 32-bit integer, cut toward zero as the C conversion does.
fn int(call: &str, v: &Value, what: &str) -> mlua::Result<i32> {
    let n = match v {
        Value::Integer(i) => *i as f64,
        Value::Number(n) if n.is_finite() => n.trunc(),
        _ => return Err(bad(call, &format!("{what} must be a finite number"))),
    };
    if n.abs() >= 2_147_483_648.0 {
        return Err(bad(call, &format!("{what} must fit a 32-bit integer")));
    }
    Ok(n as i32)
}

/// The `r`, `g`, `b` of a `Color`, each finite and within what [`Fixed`] holds (no clamp to 0..1:
/// the loader's colour is unclamped).
pub(crate) fn colour(call: &str, v: &Value) -> mlua::Result<[Fixed; 3]> {
    let Value::Table(t) = v else {
        return Err(bad(call, "expects a Color"));
    };
    let channel = |t: &Table, key: &str| -> mlua::Result<Fixed> {
        match t.get::<Value>(key)? {
            Value::Integer(i) if i.unsigned_abs() < 1 << 31 => Ok(Fixed::from_int(i as i32)),
            Value::Number(n) if n.is_finite() && n.abs() < 2_147_483_648.0 => Ok(Fixed::from_f64(n)),
            _ => Err(bad(call, "expects a Color of finite numbers")),
        }
    };
    Ok([channel(t, "r")?, channel(t, "g")?, channel(t, "b")?])
}

fn next_id(ctx: &Shared) -> mlua::Result<u32> {
    let mut c = ctx.borrow_mut();
    let id = c.script_text.last_id.checked_add(1).ok_or_else(|| mlua::Error::runtime("overlay text ids exhausted"))?;
    c.script_text.last_id = id;
    Ok(id)
}

/// `UI:addMessage(text, x, y, justify, colour, fade, seconds)`: the overlay id.
pub(crate) fn add_message(ctx: &Shared, args: mlua::MultiValue) -> mlua::Result<u32> {
    const CALL: &str = "UI:addMessage";
    let args = args.into_vec();
    let [Value::String(text), x, y, justify, colour_value, Value::Boolean(fade), seconds] = args.as_slice() else {
        return Err(bad(CALL, "expects (text, x, y, justify, Color, fade, seconds)"));
    };
    let text = text.to_str()?.to_owned();
    let (x, y) = (int(CALL, x, "x")?, int(CALL, y, "y")?);
    let justify = u8::try_from(int(CALL, justify, "justify")?).map_err(|_| bad(CALL, "justify must be a UI.Justify value"))?;
    let rgb = colour(CALL, colour_value)?;
    let seconds = match seconds {
        Value::Integer(i) => *i as f64,
        Value::Number(n) if !n.is_nan() => *n,
        _ => return Err(bad(CALL, "seconds must be a number")),
    };
    // A time too long to count keeps the text until it is removed.
    let seconds = (seconds < 2_147_483_648.0).then(|| Fixed::from_f64(seconds.max(0.0)));
    let id = next_id(ctx)?;
    ctx.borrow_mut().edit(Edit::Present(Presentation::Message { id, text, x, y, justify, rgb, fade: *fade, seconds }));
    Ok(id)
}

/// Whether this game's loader shows `print` on screen: the Roots profile's.
fn prints_on_screen(c: &super::Ctx) -> bool {
    c.content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Fo4)
}

/// The `print` line: shown in the next free line, after clearing all of them when none is left.
/// Nothing on screen outside the Roots profile.
pub(crate) fn print(ctx: &Shared, line: String) -> mlua::Result<()> {
    if !prints_on_screen(&ctx.borrow()) {
        return Ok(());
    }
    if ctx.borrow().script_text.next_line == PRINT_LINES {
        clear_print(ctx);
    }
    let id = next_id(ctx)?;
    let mut c = ctx.borrow_mut();
    let slot = c.script_text.next_line;
    c.script_text.next_line += 1;
    c.script_text.lines[slot] = Some((id, line));
    Ok(())
}

/// `clearPrint()`: every `print` line taken down, the next print at the top.
pub(crate) fn clear_print(ctx: &Shared) {
    let mut c = ctx.borrow_mut();
    c.script_text.next_line = 0;
    c.script_text.lines = Default::default();
}

/// Send the clients what changed on the `print` lines since the last flush: the line that is gone
/// is taken down, the new one put up. Called as the tick's commands are drained.
pub(crate) fn flush(c: &mut super::Ctx) {
    let mut out = Vec::new();
    let store = &mut c.script_text;
    for slot in 0..PRINT_LINES {
        let now = store.lines[slot].as_ref().map(|l| l.0);
        if now == store.sent[slot] {
            continue;
        }
        if let Some(old) = store.sent[slot] {
            out.push(Presentation::RemoveMessage { id: old });
        }
        if let Some((id, text)) = &store.lines[slot] {
            out.push(Presentation::Message {
                id: *id,
                text: text.clone(),
                x: PRINT_AT.0,
                y: PRINT_AT.1 + PRINT_STEP * slot as i32,
                justify: TOP_LEFT,
                rgb: [Fixed::ONE; 3],
                fade: false,
                seconds: None,
            });
        }
        store.sent[slot] = now;
    }
    for p in out {
        c.edit(Edit::Present(p));
    }
}

/// `UI.teamText = s` and Armada II `SetTeamText(s)`.
pub(crate) fn set_team_text(ctx: &Shared, text: String) {
    let mut c = ctx.borrow_mut();
    c.script_text.team_text.clone_from(&text);
    c.edit(Edit::Present(Presentation::TeamText { text }));
}

/// A nebula's tumble weight `axis` (0 roll, 1 pitch, 2 yaw) set to `weight`: kept, and all three sent to
/// the clients.
pub(crate) fn spin_nebula(ctx: &Shared, nebula: EntityId, axis: usize, weight: Fixed) {
    let mut c = ctx.borrow_mut();
    let mut axes = c.script_text.spin(nebula);
    axes[axis] = weight;
    c.script_text.spins.insert(nebula, axes);
    c.edit(Edit::Present(Presentation::NebulaSpin { nebula, axes }));
}

/// The global `clearPrint`.
pub(super) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let c = ctx.clone();
    lua.globals().raw_set("clearPrint", lua.create_function(move |_, _: mlua::MultiValue| {
        clear_print(&c);
        Ok(())
    })?)
}

#[cfg(test)]
#[path = "script_text_tests.rs"]
mod tests;
