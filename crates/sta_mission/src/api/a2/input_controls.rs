//! Armada II input calls (#2028, C8). Mission Lua runs in lockstep on every peer and in
//! replays, so no value of one client's input reaches it (a deliberate deviation):
//!
//! - `A2.inputControls` (read by `GetInputControlPointer`, `searches.rs`) is never filled, so
//!   every control reads 0. The original reads the local machine's controls of the install's
//!   input map by name.
//! - `MonitorInputControls(fn)` registers `fn` and `MonitorInputControls(nil)` unregisters it, but
//!   the callback is never called. The original calls it once per frame on the local machine,
//!   once per registration (read from the executable, static; Fleet Operations, Evolution and
//!   Roots run the stock routine).
//!
//! Player input could later reach scripts as recorded commands, the same on every peer and in
//! every replay (the PR's TODO file).

use mlua::{Lua, Table, Value, MultiValue};

/// The registered callback, in the Lua registry (kept so a script's registration holds what the
/// original holds; nothing calls it).
const MONITOR: &str = "sta_mission.a2_input_monitor";

pub(super) fn install(lua: &Lua, table: &Table) -> mlua::Result<()> {
    table.set(
        "MonitorInputControls",
        lua.create_function(|lua, args: MultiValue| {
            match args.front() {
                Some(v @ (Value::Function(_) | Value::Nil)) if args.len() == 1 => lua.set_named_registry_value(MONITOR, v.clone()),
                _ => Err(mlua::Error::runtime("A2.MonitorInputControls requires a function or nil")),
            }
        })?,
    )
}

#[cfg(test)]
#[path = "input_controls/tests.rs"]
mod tests;
