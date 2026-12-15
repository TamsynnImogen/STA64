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
    mt.set("__index", lua.create_function(|lua, (_t, key): (Value, Value)| super::stub_member(lua, "Debug", key))?)?;
    debug.set_metatable(Some(mt))?;
    lua.globals().raw_set("Debug", debug)
}
