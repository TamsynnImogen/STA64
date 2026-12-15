//! Roots loader names that are engine plumbing in the original: accepted and ignored on purpose,
//! uncounted (`mmm_loader.dll`, read from the loader source).
//!
//! The `Debug` calls are the loader developers' debug-draw, console and remote-debugger tools
//! (mission Lua has no network access, ADR 0004 D13); `Debug.getKeyState` polls the operating
//! system keyboard outside the synchronised input, so it answers false.

use mlua::{Lua, MultiValue, Value};

pub(super) fn install(lua: &Lua, ctx: &super::Shared) -> mlua::Result<()> {
    let debug = lua.create_table()?;
    for name in ["debugDraw", "createConsole", "circle", "connect", "disconnect"] {
        debug.set(name, lua.create_function(|_, _: MultiValue| Ok(Value::Nil))?)?;
    }
    debug.set("getKeyState", lua.create_function(|_, _: MultiValue| Ok(false))?)?;
    // Any other key is a call to bind later: counted as unsupported rather than reading nil.
    let mt = lua.create_table()?;
    // `Debug.commandLine`: the loader answers `mods/<name>/` from a `/mod "<name>"` switch on the
    // game's command line, else "" (read from the loader source). STA64 answers it for the mod it
    // runs, which every peer of a game runs alike; a path the script builds from it still resolves
    // ([`super::mod_relative`]), as STA64 mounts the mod's files into the one game tree.
    let c = ctx.clone();
    mt.set(
        "__index",
        lua.create_function(move |lua, (_t, key): (Value, Value)| {
            if matches!(&key, Value::String(s) if s.to_string_lossy() == "commandLine") {
                let line = super::mod_folder(&c.borrow()).map(|m| format!("mods/{m}/")).unwrap_or_default();
                return Ok(Value::String(lua.create_string(&line)?));
            }
            super::stub_member(lua, "Debug", key)
        })?,
    )?;
    debug.set_metatable(Some(mt))?;
    lua.globals().raw_set("Debug", debug)
}
