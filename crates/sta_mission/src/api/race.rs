//! `Race`: `Race.find(name)`, `Race.getAll()` and race values.
//!
//! The races a mission can name are, for now, the distinct non-empty `race` of
//! the loaded unit definitions (the same string `Entity.race` and `Player.race`
//! return). Nothing is hard-coded; with no content the set is empty and `find`
//! returns nil. The authoritative list is `races.odf` (`sta_content::Races`,
//! which also has display names and slots), but `ContentDb` does not keep it
//! and the mission config does not carry it: a race with no unit definition
//! (a script-only race) is therefore not found until that is exposed (a
//! content-side seam, listed in docs/LUA05_COMPLETION.md). `Race.name` is the
//! string. `boardingStrength`, `repairStrength`, `displayName` (the string-table
//! key, not resolved text) and `instantActionSlot` (Roots only, -1 for a race
//! with no place in the setup list) read the race ODF raw, as the Roots loader
//! reads the engine's race record (`mmm_loader.dll`, read from its source and
//! binary, static; `ContentDb::race_script_values`); an absent `repairStrength`
//! reads 0 (not measured). A race the install's race list does not have answers
//! them with the permissive stubs. `number` is the race's place in the race list, from 0 (the
//! engine numbers each race record as it reads `races.odf`; read from the executable, static).

use std::collections::BTreeSet;

use mlua::{Lua, MultiValue, UserData, UserDataFields, Value};

use super::Shared;

/// A race value. Comparing two of the same name is true.
#[derive(Clone)]
pub(crate) struct Race(String, Shared);

impl Race {
    /// The race-ODF field `key` of this race, or the counted stub when the race list lacks it.
    fn field(&self, lua: &Lua, key: &str, f: impl FnOnce(&sta_content::RaceScriptValues) -> Value) -> mlua::Result<Value> {
        let value = self.1.borrow().content.as_ref().and_then(|db| db.race_script_values(&self.0)).map(f);
        match value {
            Some(v) => Ok(v),
            None => super::stub_member(lua, "race", Value::String(lua.create_string(key)?)),
        }
    }
}

impl UserData for Race {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("name", |_, r| Ok(r.0.clone()));
        f.add_field_method_get("boardingStrength", |lua, r| {
            r.field(lua, "boardingStrength", |v| Value::Number(f64::from(v.boarding_strength.to_f32())))
        });
        f.add_field_method_get("repairStrength", |lua, r| {
            // A race ODF without the key gets the engine's default of one (read from the executable
            // and the loader, static). INTERIM for Roots: whether the Roots hook's race constructor
            // keeps that default is not checked (`docs/todo/mission-roots-loader-extras.md`).
            r.field(lua, "repairStrength", |v| Value::Number(v.repair_strength.map_or(1.0, |s| f64::from(s.to_f32()))))
        });
        f.add_field_method_get("number", |lua, r| r.field(lua, "number", |v| Value::Integer(v.number)));
        f.add_field_method_get("instantActionSlot", |lua, r| {
            r.field(lua, "instantActionSlot", |v| Value::Integer(v.slot.unwrap_or(-1)))
        });
        f.add_field_method_get("displayName", |lua, r| {
            let key = r.1.borrow().content.as_ref().and_then(|db| db.race_script_values(&r.0)).map(|v| v.display_key.clone().unwrap_or_default());
            match key {
                Some(k) => Ok(Value::String(lua.create_string(&k)?)),
                None => super::stub_member(lua, "race", Value::String(lua.create_string("displayName")?)),
            }
        });
    }

    fn add_methods<M: mlua::UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(mlua::MetaMethod::Index, |lua, _, key: Value| super::stub_member(lua, "race", key));
        m.add_meta_method(mlua::MetaMethod::Eq, |_, a, b: mlua::UserDataRef<Race>| Ok(a.0 == b.0));
        m.add_meta_method(mlua::MetaMethod::ToString, |_, r, ()| Ok(r.0.clone()));
    }
}

/// A `Race` value for a race name.
pub(crate) fn race_value(lua: &Lua, ctx: &Shared, name: String) -> mlua::Result<Value> {
    Ok(Value::UserData(lua.create_userdata(Race(name, ctx.clone()))?))
}

/// The race name of a `Race` value or a plain string.
pub(crate) fn race_name(v: &Value) -> Option<String> {
    match v {
        Value::UserData(u) => u.borrow::<Race>().ok().map(|r| r.0.clone()),
        Value::String(s) => s.to_str().ok().map(|s| s.to_string()),
        _ => None,
    }
}

/// The distinct races of the content, sorted for a stable order.
fn races(ctx: &Shared) -> Vec<String> {
    let c = ctx.borrow();
    let Some(db) = c.content.as_ref() else {
        return Vec::new();
    };
    db.units().map(|d| d.race.clone()).filter(|r| !r.is_empty()).collect::<BTreeSet<_>>().into_iter().collect()
}

pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let class = lua.create_table()?;
    let c = ctx.clone();
    class.set(
        "find",
        lua.create_function(move |lua, args: MultiValue| {
            // Called as `Race.find(name)`; also tolerate `Race:find(name)`. `Race.find(number)`
            // takes the race's place in the race list, as `number` gives it (the loader's integer
            // form looks the engine's race record up by that number; read from the executable,
            // static).
            if let Some(number) = args.iter().rev().find_map(|v| match v {
                Value::Integer(n) => Some(*n),
                Value::Number(n) if n.fract() == 0.0 => Some(*n as i64),
                _ => None,
            }) {
                let name = c.borrow().content.as_ref().and_then(|db| db.race_script_values_by_number(number)).map(|v| v.name.clone());
                return match name {
                    Some(r) => Ok(Value::UserData(lua.create_userdata(Race(r, c.clone()))?)),
                    None => Ok(Value::Nil),
                };
            }
            let name = args.iter().rev().find_map(|v| match v {
                Value::String(s) => s.to_str().ok().map(|s| s.to_owned()),
                _ => None,
            });
            let Some(name) = name else {
                return Err(mlua::Error::runtime("Race.find expects a race name or number"));
            };
            match races(&c).into_iter().find(|r| r.eq_ignore_ascii_case(&name)) {
                Some(r) => Ok(Value::UserData(lua.create_userdata(Race(r, c.clone()))?)),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    let c = ctx.clone();
    class.set(
        "getAll",
        lua.create_function(move |lua, _: MultiValue| {
            let all = lua.create_table()?;
            for (i, r) in races(&c).into_iter().enumerate() {
                all.raw_set(i + 1, lua.create_userdata(Race(r, c.clone()))?)?;
            }
            Ok(all)
        })?,
    )?;
    lua.globals().raw_set("Race", class)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::api::MissionConfig;
    use crate::runtime::MissionRuntime;

    fn runtime(src: &str) -> MissionRuntime {
        MissionRuntime::from_source_with(
            "race.lua",
            src,
            1,
            MissionConfig { content: Some(Arc::new(sta_content::fake::db())), ..MissionConfig::default() },
        )
    }

    #[test]
    fn find_and_get_all_come_from_the_content_races() {
        let rt = runtime("");
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        assert!(rt
            .eval::<bool>(
                "local a, b, all = Race.find('FX'), Race.find('nosuchrace'), Race.getAll() \
                 return a ~= nil and a.name == 'fx' and a == Race.find('fx') and b == nil and #all >= 1"
            )
            .unwrap());
        assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    }

    #[test]
    fn no_content_means_no_races() {
        let rt = MissionRuntime::from_source("race.lua", "", 1);
        assert!(rt.eval::<bool>("return Race.find('borg') == nil and #Race.getAll() == 0").unwrap());
    }
}
