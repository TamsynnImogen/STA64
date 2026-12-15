//! Armada II input calls fed by the local client (#2028, C8), outside the deterministic sim:
//! the host calls [`crate::MissionRuntime::input_frame`] once per rendered frame.
//!
//! - `A2.inputControls` (read by `GetInputControlPointer`, `searches.rs`): each frame the host
//!   replaces it with the current value of every control it knows, by lower-case name (1 while a
//!   key control is held, 0 otherwise). The original reads the controls of the install's input
//!   map by name, case-insensitively.
//! - `MonitorInputControls(fn)`: the original registers `fn` and calls it once per frame on the
//!   local machine; `MonitorInputControls(nil)` unregisters it. Registering again adds another
//!   list entry, so the (latest) function runs once per registration each frame. A function that
//!   returns false is unregistered; the original only clears its pointer and calls the null
//!   pointer next frame (a crash) unless the function unregistered itself first. STA64 also
//!   treats a nil return and an error as false (read from the executable, static; Fleet
//!   Operations, Evolution and Roots run the stock routine).
//!
//! What the callback queues goes out with the script's next tick. A script that reads input this
//! way behaves differently on another machine or in a replay, as in the original.

use mlua::{Function, Lua, MultiValue, Table, Value};

/// The registered callback and its registration count, in the Lua registry.
const MONITOR: &str = "sta_mission.a2_input_monitor";
const REGISTERED: &str = "sta_mission.a2_input_registered";

fn registered(lua: &Lua) -> i64 {
    lua.named_registry_value::<Option<i64>>(REGISTERED).ok().flatten().unwrap_or(0)
}

fn unregister(lua: &Lua) -> mlua::Result<()> {
    lua.set_named_registry_value(MONITOR, Value::Nil)?;
    lua.set_named_registry_value(REGISTERED, 0)
}

pub(super) fn install(lua: &Lua, table: &Table) -> mlua::Result<()> {
    table.set(
        "MonitorInputControls",
        lua.create_function(|lua, args: MultiValue| {
            match args.front() {
                Some(Value::Function(f)) if args.len() == 1 => {
                    lua.set_named_registry_value(MONITOR, f.clone())?;
                    lua.set_named_registry_value(REGISTERED, registered(lua).saturating_add(1))?;
                }
                Some(Value::Nil) if args.len() == 1 => unregister(lua)?,
                _ => return Err(mlua::Error::runtime("A2.MonitorInputControls requires a function or nil")),
            }
            Ok(())
        })?,
    )
}

/// One client frame: publish `controls` as `A2.inputControls` and run the monitor callback once
/// per registration. Errors are returned for the runtime's log.
pub(in crate::api) fn frame(lua: &Lua, controls: &[(String, i64)], errors: &mut Vec<String>) {
    if let Err(e) = publish(lua, controls) {
        errors.push(format!("A2.inputControls: {e}"));
    }
    for _ in 0..registered(lua) {
        let Ok(Some(f)) = lua.named_registry_value::<Option<Function>>(MONITOR) else { return };
        crate::sandbox::refill(lua);
        let call = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.call::<Value>(())));
        let keep = match call {
            Ok(Ok(v)) => !matches!(v, Value::Nil | Value::Boolean(false)),
            Ok(Err(e)) => {
                errors.push(format!("A2.MonitorInputControls callback: {e}"));
                false
            }
            Err(_) => {
                errors.push("A2.MonitorInputControls callback: panic".to_owned());
                false
            }
        };
        if !keep {
            if let Err(e) = unregister(lua) {
                errors.push(format!("A2.MonitorInputControls: {e}"));
            }
            return;
        }
    }
}

fn publish(lua: &Lua, controls: &[(String, i64)]) -> mlua::Result<()> {
    let Ok(Value::Table(a2)) = lua.globals().raw_get::<Value>("A2") else { return Ok(()) };
    let table = lua.create_table_with_capacity(0, controls.len())?;
    for (name, value) in controls {
        table.raw_set(name.to_ascii_lowercase(), *value)?;
    }
    a2.raw_set("inputControls", table)
}

#[cfg(test)]
#[path = "input_controls/tests.rs"]
mod tests;
