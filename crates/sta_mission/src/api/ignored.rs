//! Roots loader names that are engine plumbing in the original: accepted and ignored on purpose,
//! uncounted (`mmm_loader.dll`, read from the loader source).
//!
//! The `Debug` calls are the loader developers' debug-draw, console and remote-debugger tools
//! (mission Lua has no network access, ADR 0004 D13); `Debug.getKeyState` polls the operating
//! system keyboard outside the synchronised input, so it answers false.

use mlua::{Lua, MultiValue, Value};

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let debug = lua.create_table()?;
    for name in ["debugDraw", "createConsole", "circle", "connect", "disconnect"] {
        debug.set(name, lua.create_function(|_, _: MultiValue| Ok(Value::Nil))?)?;
    }
    debug.set("getKeyState", lua.create_function(|_, _: MultiValue| Ok(false))?)?;
    // Any other key is a call to bind later: counted as unsupported rather than reading nil.
    let mt = lua.create_table()?;
    // `Debug.commandLine`: the loader answers `mods/<name>/` from a `/mod "<name>"` switch on the
    // game's command line, else "". STA64 mounts a mod's files into the one game tree, so a path
    // the script builds from it needs no prefix: "" always.
    mt.set(
        "__index",
        lua.create_function(|lua, (_t, key): (Value, Value)| {
            if matches!(&key, Value::String(s) if s.to_string_lossy() == "commandLine") {
                return Ok(Value::String(lua.create_string("")?));
            }
            super::stub_member(lua, "Debug", key)
        })?,
    )?;
    debug.set_metatable(Some(mt))?;
    lua.globals().raw_set("Debug", debug)
}
