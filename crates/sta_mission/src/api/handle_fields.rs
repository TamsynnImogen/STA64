//! Fields a script stores on a handle. MMM's objects are luabind instances: assigning a name
//! the class has no property for stores the value in a table of that instance (created on the
//! first write), and a later read of the same handle returns it; another handle of the same
//! unit does not see it, and nothing raises (`mmm_loader.dll` and its luabind, static). The
//! entity, player, objectives and timer handles follow that rule here.

use mlua::{AnyUserData, Lua, MetaMethod, Table, UserData, UserDataMethods, Value};

const SLOT: &str = "fields";

fn table(handle: &AnyUserData) -> mlua::Result<Option<Table>> {
    handle.named_user_value::<Option<Table>>(SLOT)
}

/// What the script stored under `key` on this handle, if anything.
pub(crate) fn stored(handle: &AnyUserData, key: &Value) -> mlua::Result<Option<Value>> {
    let Some(t) = table(handle)? else { return Ok(None) };
    Ok(match t.raw_get::<Value>(key.clone())? {
        Value::Nil => None,
        value => Some(value),
    })
}

/// Store `value` under `key` on this handle (nil removes it).
pub(crate) fn store(lua: &Lua, handle: &AnyUserData, key: Value, value: Value) -> mlua::Result<()> {
    if matches!(key, Value::Nil) || matches!(key, Value::Number(n) if n.is_nan()) {
        return Ok(());
    }
    let t = match table(handle)? {
        Some(t) => t,
        None => {
            let t = lua.create_table()?;
            handle.set_named_user_value(SLOT, t.clone())?;
            t
        }
    };
    t.raw_set(key, value)
}

/// Unknown fields of `T`: a write is stored on the handle; a read returns what was stored, else
/// the permissive stub of an unbound member of `owner` (counted, see [`super::stub_member`]).
pub(crate) fn add<T: UserData, M: UserDataMethods<T>>(m: &mut M, owner: &'static str) {
    m.add_meta_function(MetaMethod::Index, move |lua, (handle, key): (AnyUserData, Value)| {
        match stored(&handle, &key)? {
            Some(value) => Ok(value),
            // Roots fields the loader reads as nil on purpose: the engine's internal type id and
            // sound flag, and `dropping` (the freighter field is `droppingOff`); uncounted
            // (`mmm_loader.dll`, read from the loader source).
            None if owner == "entity" && matches!(&key, Value::String(s) if matches!(&*s.as_bytes(), b"type" | b"dropping" | b"soundPlayed")) => {
                Ok(Value::Nil)
            }
            None => super::stub_member(lua, owner, key),
        }
    });
    m.add_meta_function(MetaMethod::NewIndex, |lua, (handle, key, value): (AnyUserData, Value, Value)| {
        store(lua, &handle, key, value)
    });
}
