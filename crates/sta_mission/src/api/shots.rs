//! Shots in Roots mission Lua: no shot handles in v1 (#2124).
//!
//! In the original every shot and explosion is an engine entity that the loader's finders and
//! hooks can hand to a script, with members for its owner, target, positions, timers, colours and
//! damage record (`mmm_loader.dll`, read from its source and the executable, static). STA64's
//! shots are not entities and mission Lua v1 gets no handle to one: `EntityFinder` and the entity
//! hooks never return a shot, and `isType` is false for every shot type. Read-only handles may
//! come after alpha (#2124).
//!
//! The loader's shot classes stay defined so a script that names them loads: reading any member
//! answers nil and writing one changes nothing; both are counted as unsupported. The damage flag
//! constants (`OrdnanceDamage.DamageFlags.*`) are bound with the loader's values, so scripts that
//! read them work.

use mlua::{Lua, Value};

use super::Shared;

/// The loader's shot and explosion classes (`Mine` and its kinds are bound with the mines).
const SHOT_CLASSES: &[&str] =
    &["Ordnance", "Explosion", "Beam", "Phaser", "BeamToggle", "Missile", "PhotonTorpedo", "Bullet", "Artillery", "PulsePhaser"];

/// `OrdnanceDamage.DamageFlags`: the loader's flag values (read from the loader source).
const DAMAGE_FLAGS: &[(&str, i64)] = &[
    ("Standard", 0),
    ("StandardIgnoreShield", 1),
    ("IgnoreShield", 2),
    ("DisableEngines", 4),
    ("DisableLifesupport", 8),
    ("DisableWeapons", 16),
    ("DisableShields", 32),
    ("DisableSensors", 64),
    ("DamageShieldsOnly", 128),
];

/// The unsupported name a member access records.
fn label(class: &str, key: &Value, write: bool) -> String {
    let key = match key {
        Value::String(s) => s.to_string_lossy(),
        other => format!("<{}>", other.type_name()),
    };
    format!("{class}.{key}{} (no shot handles in v1)", if write { " = x" } else { "" })
}

/// A class table whose members read nil and ignore writes, both counted.
fn counted_class(lua: &Lua, ctx: &Shared, class: &'static str, table: mlua::Table) -> mlua::Result<mlua::Table> {
    let mt = lua.create_table()?;
    let c = ctx.clone();
    mt.raw_set("__index", lua.create_function(move |_, (_t, key): (Value, Value)| {
        c.borrow_mut().unsupported(&label(class, &key, false));
        Ok(Value::Nil)
    })?)?;
    let c = ctx.clone();
    mt.raw_set("__newindex", lua.create_function(move |_, (_t, key, _v): (Value, Value, Value)| {
        c.borrow_mut().unsupported(&label(class, &key, true));
        Ok(())
    })?)?;
    table.set_metatable(Some(mt))?;
    Ok(table)
}

pub(super) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let g = lua.globals();
    for class in SHOT_CLASSES {
        g.raw_set(*class, counted_class(lua, ctx, class, lua.create_table()?)?)?;
    }
    let flags = lua.create_table()?;
    for (name, value) in DAMAGE_FLAGS {
        flags.raw_set(*name, *value)?;
    }
    let damage = lua.create_table()?;
    damage.raw_set("DamageFlags", flags)?;
    g.raw_set("OrdnanceDamage", counted_class(lua, ctx, "OrdnanceDamage", damage)?)
}

#[cfg(test)]
mod tests {
    use crate::runtime::MissionRuntime;

    #[test]
    fn damage_flags_are_bound_and_shot_members_read_nil_and_are_counted() {
        let rt = MissionRuntime::from_source("missions/T.lua", "", 1);
        let flags: Vec<i64> = rt.eval(
            "local f = OrdnanceDamage.DamageFlags; return { f.Standard, f.StandardIgnoreShield, f.IgnoreShield, \
             f.DisableEngines, f.DisableLifesupport, f.DisableWeapons, f.DisableShields, f.DisableSensors, f.DamageShieldsOnly }",
        ).unwrap();
        assert_eq!(flags, [0, 1, 2, 4, 8, 16, 32, 64, 128]);
        rt.eval::<()>("assert(Ordnance.owner == nil); assert(Missile.seekTimer == nil); Ordnance.lifetime = 5; assert(Ordnance.lifetime == nil)").unwrap();
        let unsupported = rt.unsupported();
        let count = |name: &str| unsupported.iter().find(|(k, _)| k == name).map_or(0, |(_, n)| *n);
        assert_eq!(count("Ordnance.owner (no shot handles in v1)"), 1);
        assert_eq!(count("Missile.seekTimer (no shot handles in v1)"), 1);
        assert_eq!(count("Ordnance.lifetime = x (no shot handles in v1)"), 1);
        assert_eq!(count("Ordnance.lifetime (no shot handles in v1)"), 1);
        assert!(!unsupported.iter().any(|(k, _)| k.starts_with("stub")), "{unsupported:?}");
    }
}
