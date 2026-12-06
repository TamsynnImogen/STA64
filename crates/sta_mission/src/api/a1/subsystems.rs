//! Armada I's critical and subsystem destruction calls.
//!
//! Static executable evidence: the mission calls send one shield-bypassing
//! hit to a live craft or station. The critical hit enters the dying phase.
//! A system hit affects that system and its crew, using ordinary casualties.

use mlua::{Lua, Table, Value};
use sta_sim::command::{Edit, Subsystem};
use sta_sim::world::EntityKind;

use super::{Env, def};
use crate::api::edit_feedback;

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    let calls: [(&'static str, &'static str, Option<Subsystem>); 6] = [
        ("DestroyCritical", "A1.DestroyCritical", None),
        ("DestroyEngines", "A1.DestroyEngines", Some(Subsystem::Engines)),
        ("DestroyLifeSupport", "A1.DestroyLifeSupport", Some(Subsystem::LifeSupport)),
        ("DestroyWeapons", "A1.DestroyWeapons", Some(Subsystem::Weapons)),
        ("DestroyShieldGenerator", "A1.DestroyShieldGenerator", Some(Subsystem::Shields)),
        ("DestroySensors", "A1.DestroySensors", Some(Subsystem::Sensors)),
    ];
    for (name, label, system) in calls {
        // "H": a failed spawn is "no object", so the call does nothing. A pending token never
        // reaches here: the hold wrapper (hold.rs) holds the call and replays it after the receipt.
        table.set(
            name,
            def(lua, env, name, &["H"], move |_, e, _, a| {
                let id = a[0].id();
                let mut c = e.ctx.borrow_mut();
                let Some(unit) = c.alive(id) else { return Ok(Value::Nil) };
                let Some(def) = c.def(unit) else { return Ok(Value::Nil) };
                if !matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station) {
                    return Ok(Value::Nil);
                }
                edit_feedback::queue(&mut c, label, Edit::A1Destroy { id, system })?;
                Ok(Value::Nil)
            })?,
        )?;
    }
    Ok(())
}
