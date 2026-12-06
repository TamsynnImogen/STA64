//! Armada I's ReplaceObject.
//!
//! Static executable evidence: replacing an object uses the old object's
//! transform and owner, removes it silently, and returns a new handle.
//! STA64 issues a single edit and resolves the handle from its spawn receipt.

use mlua::{Lua, Table, Value};

use super::{Env, TOKEN_BASE, def};
use crate::api::entity_ref::EntityRef;

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    table.set(
        "ReplaceObject",
        def(lua, env, "ReplaceObject", &["hs"], |_, e, _, a| {
            let id = a[0].id();
            if e.ctx.borrow().alive(id).is_none() {
                return Ok(Value::Integer(0));
            }
            let odf = a[1].text();
            let handle = {
                let mut c = e.ctx.borrow_mut();
                let key = c
                    .content
                    .as_ref()
                    .and_then(|db| db.key(super::objects::stem(odf)))
                    .ok_or_else(|| mlua::Error::runtime(format!("A1.ReplaceObject: unknown ODF '{odf}'")))?;
                let handle = crate::api::spawn::queue_replacement(&mut c, key, id).map_err(mlua::Error::runtime)?;
                crate::api::spawn::note_removed(&mut c, id);
                handle
            };
            let EntityRef::Spawn(spawn) = handle else {
                return Err(mlua::Error::runtime("A1.ReplaceObject: spawn was not queued"));
            };
            let token = u32::try_from(spawn.request)
                .ok()
                .and_then(|r| TOKEN_BASE.checked_add(r))
                .ok_or_else(|| mlua::Error::runtime("A1.ReplaceObject: spawn handles exhausted"))?;
            e.st.borrow_mut().pending.insert(token, spawn);
            Ok(Value::Integer(i64::from(token)))
        })?,
    )?;
    Ok(())
}
