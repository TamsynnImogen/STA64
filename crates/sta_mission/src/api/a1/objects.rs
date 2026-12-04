//! Armada I object calls: handles, queries over the mission view, counts,
//! shields, switches, flags and creation (the proximity searches are in
//! `proximity.rs`).
//!
//! Argument meanings that are not evidence-backed (the `bool` of
//! `CountVisibleUnits` and of `RemoveAllCraft`) are taken as documented in each
//! function's comment and listed in README.md as not measured.

use mlua::{Lua, Table, Value};
use sta_core::{EntityId, Fixed};
use sta_sim::command::{AlertState, Edit, RegionEdit, Subsystem};
use sta_sim::present::Presentation;
use sta_sim::view::UnitView;

use super::{A, Env, Flag, TOKEN_BASE, alias, def, regions};
use crate::api::{ABSENT_AMOUNT, Ctx, ABSENT_DISTANCE, ABSENT_PATH_LOCATION, ABSENT_SHIELD_PERCENT, dist, pos_f64, vector};

pub(super) use crate::api::search::stem;
use crate::api::search::{Query, Seen, near, odf_ok};

/// The ODF filter of an argument: nil or empty matches every unit.
fn filter(a: &A) -> Option<&str> {
    match a {
        A::Str(s) => Some(s),
        _ => None,
    }
}

/// The A2 station classification; its errors (unclassified class) propagate.
fn station(is_station: &mlua::Function, id: EntityId) -> mlua::Result<bool> {
    is_station.call::<bool>(i64::from(id.0)).map_err(super::rename_error)
}

fn handle_value(id: Option<EntityId>) -> Value {
    Value::Integer(id.map_or(0, |id| i64::from(id.0)))
}

fn shield_fraction(unit: &UnitView) -> f64 {
    let (now, max) = unit
        .shields
        .iter()
        .fold((0.0, 0.0), |(n, m), s| (n + f64::from(s[0].to_f32()), m + f64::from(s[1].to_f32())));
    if max > 0.0 { now / max } else { 0.0 }
}

pub(super) fn install(lua: &Lua, env: &Env, a2: &Table, table: &Table) -> mlua::Result<()> {
    // The original removes silently (see `replace_object`): the call is listed as a scripted removal.
    // A handle naming nothing live is a no-op (read from the executable, static; measured on the
    // original for 0); a nebula's handle removes the nebula (#1485).
    table.set("RemoveObject", def(lua, env, "RemoveObject", &["h"], |_, e, _, a| {
        let id = a[0].id();
        if let Some(region) = regions::index(id) {
            if regions::present(&e.ctx.borrow(), id) == Some(true) {
                e.edit("RemoveObject", Edit::Region(RegionEdit::Remove(region)))?;
            }
            return Ok(Value::Nil);
        }
        if e.ctx.borrow().alive(id).is_none() {
            e.ctx.borrow().dead_handle("A1", "RemoveObject", id)?;
            return Ok(Value::Nil);
        }
        e.edit("RemoveObject", Edit::Remove(id))?;
        crate::api::spawn::note_removed(&mut e.ctx.borrow_mut(), id);
        Ok(Value::Nil)
    })?)?;
    table.set("CraftCannotDie", alias(lua, env, a2, "CraftCannotDie")?)?;
    table.set("IsCompromised", alias(lua, env, a2, "IsCompromised")?)?;
    table.set("IsDerelict", alias(lua, env, a2, "IsDerelict")?)?;
    // A nebula's handle exists until the nebula is removed (#1485).
    for (name, there) in [("IsAlive", true), ("Exists", true), ("DoesNotExist", false)] {
        let unit = alias(lua, env, a2, name)?;
        let env_exists = env.clone();
        table.set(name, lua.create_function(move |_, args: mlua::MultiValue| {
            let region = match args.front() {
                Some(Value::Integer(n)) if args.len() == 1 => u32::try_from(*n).ok().and_then(|raw| regions::present(&env_exists.ctx.borrow(), EntityId(raw))),
                _ => None,
            };
            match region {
                Some(present) => Ok(mlua::MultiValue::from_vec(vec![Value::Boolean(present == there)])),
                None => unit.call::<mlua::MultiValue>(args),
            }
        })?)?;
    }
    table.set("Cloak", alias(lua, env, a2, "Cloak")?)?;
    table.set("Decloak", alias(lua, env, a2, "Decloak")?)?;
    // No separate immediate-cloak seam: the same cloak order.
    table.set("ImmediateCloak", super::alias_as(lua, env, a2, "ImmediateCloak", "Cloak")?)?;
    table.set("DisableWeapons", alias(lua, env, a2, "DisableWeapons")?)?;
    table.set("DisableEngines", alias(lua, env, a2, "DisableEngines")?)?;
    table.set("SetSpecialEnergy", alias(lua, env, a2, "SetSpecialEnergy")?)?;
    // The allied view: Armada I's own rule is not established (its executable is not read).
    let shared = lua.create_table()?;
    shared.set("IsVisibleToTeam", crate::api::a2::queries::is_visible_to_team(lua, &env.ctx, Ctx::sees)?)?;
    table.set("IsVisibleToTeam", alias(lua, env, &shared, "IsVisibleToTeam")?)?;
    table.set("UnderAttack", alias(lua, env, a2, "UnderAttack")?)?;
    for name in ["IsRedAlert", "IsYellowAlert", "IsGreenAlert"] {
        table.set(name, alias(lua, env, a2, name)?)?;
    }

    table.set("GetHandle", def(lua, env, "GetHandle", &["s"], |_, e, _, a| {
        let mut c = e.ctx.borrow_mut();
        let wanted = a[0].text();
        // The original compares labels exactly, case included, and takes the first match of its one
        // object list (read from the executable, static); here the units come first, then the map's
        // nebulae in map order (#1485).
        let id = c.labels.iter().find(|(_, l)| l.as_str() == wanted).map(|(id, _)| *id).or_else(|| regions::find(&c, wanted));
        // LUA-25: a label the map has and the load did not create is a handle gap.
        let id = id.or_else(|| c.note_unresolved_label("A1", wanted));
        Ok(handle_value(id))
    })?)?;

    // `IsValid(handle)` is a non-zero test of the handle value, not a lookup: a handle of an
    // object that has died stays valid (read from the executable, static; Armada.exe). Stock
    // end rules rely on it. A pending spawn token is a non-zero handle as well. A token of a
    // FAILED spawn answers false: that is a STA64 rule (the original's answer for a failed
    // build is not read), so a script that guards a query with `IsValid` does not raise on it.
    // Any finite number is accepted (-1, a handle that was never set, is non-zero: true).
    let env_valid = env.clone();
    table.set("IsValid", lua.create_function(move |_, v: Value| {
        let n = match v {
            Value::Integer(n) => n as f64,
            Value::Number(n) if n.is_finite() => n,
            _ => return Err(mlua::Error::runtime("A1.IsValid argument 1 must be a finite number (a handle; 0 is not valid)")),
        };
        if n == 0.0 {
            return Ok(false);
        }
        Ok(!matches!(super::hold::token_state(&env_valid, &v), super::hold::Tok::Failed))
    })?)?;

    table.set("IsExploding", def(lua, env, "IsExploding", &["h"], |_, e, _, a| {
        // An object that is gone from the view is not exploding.
        let c = e.ctx.borrow();
        Ok(Value::Boolean(c.unit(a[0].id()).is_some_and(|u| u.flags.contains(sta_sim::view::UnitFlags::DYING))))
    })?)?;

    // `GetLocation(handle)` and `GetLocation(path, point)`.
    table.set("GetLocation", def(lua, env, "GetLocation", &["h", "si"], |lua, e, ov, a| {
        let p = if ov == 0 {
            // A handle naming nothing live: the engine's constant zero vector (LUA-21).
            let c = e.ctx.borrow();
            match c.alive(a[0].id()) {
                Some(u) => u.pos,
                None => {
                    c.dead_handle("A1", "GetLocation", a[0].id())?;
                    return Ok(Value::Table(vector(lua, ABSENT_PATH_LOCATION)?));
                }
            }
        } else {
            // An absent path or point: the engine returns a fixed default vector.
            match e.find_path_point(lua, "GetLocation", a[0].text(), a[1].int())? {
                Some(p) => p,
                None => return Ok(Value::Table(vector(lua, crate::api::ABSENT_PATH_LOCATION)?)),
            }
        };
        Ok(Value::Table(vector(lua, pos_f64(p))?))
    })?)?;

    // `GetDistance(a, b)` and `GetDistance(object, path, point)`.
    table.set("GetDistance", def(lua, env, "GetDistance", &["hh", "hsi"], |lua, e, ov, a| {
        // An object naming nothing live, on either side: the engine answers 1e30 (LUA-21).
        // Both handles are judged, first then second, before answering: a pending token or a
        // tainted handle in either slot is raised on or noted.
        let from = e.ctx.borrow().alive(a[0].id()).map(|u| pos_f64(u.pos));
        let to = if ov == 0 {
            let to = e.ctx.borrow().alive(a[1].id()).map(|u| pos_f64(u.pos));
            let c = e.ctx.borrow();
            if from.is_none() {
                c.dead_handle("A1", "GetDistance", a[0].id())?;
            }
            if to.is_none() {
                c.dead_handle("A1", "GetDistance", a[1].id())?;
            }
            to
        } else {
            if from.is_none() {
                e.ctx.borrow().dead_handle("A1", "GetDistance", a[0].id())?;
                return Ok(Value::Number(ABSENT_DISTANCE));
            }
            Some(pos_f64(e.path_point(lua, "GetDistance", a[1].text(), a[2].int())?))
        };
        let (Some(from), Some(to)) = (from, to) else { return Ok(Value::Number(ABSENT_DISTANCE)) };
        Ok(Value::Number(dist(from, to)))
    })?)?;

    // Shield strength now over maximum across the facings, 0..1 (the
    // SetShieldPercent takes the same fraction).
    // The "real" variant has no separate source: perception does not alter shields.
    table.set("GetShieldPercent", def(lua, env, "GetShieldPercent", &["h"], |_, e, _, a| {
        Ok(Value::Number(shield_fraction(&e.unit("GetShieldPercent", a[0].id())?)))
    })?)?;
    table.set("GetRealShieldPercent", def(lua, env, "GetRealShieldPercent", &["h"], |_, e, _, a| {
        // A handle naming nothing live answers -33 (LUA-21; read from the executable, static).
        let unit = e.ctx.borrow().alive(a[0].id()).cloned();
        let Some(unit) = unit else {
            e.ctx.borrow().dead_handle("A1", "GetRealShieldPercent", a[0].id())?;
            return Ok(Value::Number(ABSENT_SHIELD_PERCENT));
        };
        Ok(Value::Number(shield_fraction(&unit)))
    })?)?;

    table.set("GetCrew", def(lua, env, "GetCrew", &["h"], |_, e, _, a| {
        // A handle naming nothing live answers -1 (LUA-21; read from the executable, static).
        let unit = e.ctx.borrow().alive(a[0].id()).cloned();
        let Some(unit) = unit else {
            e.ctx.borrow().dead_handle("A1", "GetCrew", a[0].id())?;
            return Ok(Value::Number(ABSENT_AMOUNT));
        };
        let crew = unit.crew.ok_or_else(|| e.no_data("GetCrew", "the unit has no initialised crew"))?;
        Ok(Value::Number(f64::from(crew[0].to_f32())))
    })?)?;

    // `CountUnits(team, odf)`: live units of `team` (-1: any) of that ODF (nil: any).
    table.set("CountUnits", def(lua, env, "CountUnits", &["iS"], |_, e, _, a| {
        let owner = e.team_filter("CountUnits", a[0].int())?;
        let c = e.ctx.borrow();
        let n = c
            .view
            .units
            .iter()
            .filter(|u| c.alive(u.id).is_some() && owner.is_none_or(|o| u.owner == o) && odf_ok(&c, u, filter(&a[1])))
            .count();
        Ok(Value::Integer(n as i64))
    })?)?;

    // `CountVisibleUnits(observer, team, bool, odf)`: units of `team` that
    // `observer` can see; the bool is not measured and ignored.
    table.set("CountVisibleUnits", def(lua, env, "CountVisibleUnits", &["iibS"], |_, e, _, a| {
        let observer = e.team("CountVisibleUnits", a[0].int())?;
        let owner = e.team_filter("CountVisibleUnits", a[1].int())?;
        let c = e.ctx.borrow();
        let q = Query { center: (0.0, 0.0, 0.0), radius: f64::INFINITY, owner, odf: filter(&a[3]), exclude: EntityId::NONE, seen_by: Some(Seen::Shared(observer)), unfinished_named: false };
        Ok(Value::Integer(near(&c, &q).len() as i64))
    })?)?;

    super::proximity::install(lua, env, a2, table)?;

    table.set("RemoveAllObjects", def(lua, env, "RemoveAllObjects", &[""], |_, e, _, _| {
        let ids: Vec<EntityId> = {
            let c = e.ctx.borrow();
            c.view.units.iter().filter(|u| c.alive(u.id).is_some()).map(|u| u.id).collect()
        };
        for id in ids {
            e.edit("RemoveAllObjects", Edit::Remove(id))?;
        }
        Ok(Value::Nil)
    })?)?;

    let is_station_all: mlua::Function = a2.get("IsStation")?;
    // `RemoveAllCraft(bool, team)`: every live non-station unit of `team`
    // (-1: any). The bool is not measured and ignored.
    table.set("RemoveAllCraft", def(lua, env, "RemoveAllCraft", &["bi"], move |_, e, _, a| {
        let owner = e.team_filter("RemoveAllCraft", a[1].int())?;
        let candidates: Vec<EntityId> = {
            let c = e.ctx.borrow();
            c.view
                .units
                .iter()
                .filter(|u| c.alive(u.id).is_some() && owner.is_none_or(|o| u.owner == o))
                .map(|u| u.id)
                .collect()
        };
        // Craft are what is not a station, by the same classification as GetNearestStarbase.
        let mut ids = Vec::new();
        for id in candidates {
            if !station(&is_station_all, id)? {
                ids.push(id);
            }
        }
        for id in ids {
            e.edit("RemoveAllCraft", Edit::Remove(id))?;
        }
        Ok(Value::Nil)
    })?)?;

    table.set("SetImpulseSpeed", def(lua, env, "SetImpulseSpeed", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        if a[1].num() < 0.0 {
            return Err(mlua::Error::runtime("A1.SetImpulseSpeed requires a non-negative speed"));
        }
        // LUA-27: a live craft only (the engine's ship-bit guard, not dying); anything else,
        // an absent or dying handle included, does nothing.
        let craft = {
            let c = e.ctx.borrow();
            c.alive(id).and_then(|u| c.def(u)).is_some_and(|d| sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Craft)
        };
        if !craft {
            return Ok(Value::Nil);
        }
        e.edit("SetImpulseSpeed", Edit::MaxSpeed(id, Some(Fixed::from_f64(a[1].num()))))?;
        Ok(Value::Nil)
    })?)?;

    table.set("SetRedAlert", alert(lua, env, "SetRedAlert", AlertState::Red)?)?;
    table.set("SetYellowAlert", alert(lua, env, "SetYellowAlert", AlertState::Yellow)?)?;
    table.set("SetGreenAlert", alert(lua, env, "SetGreenAlert", AlertState::Green)?)?;

    // The boolean means disabled; the edit takes `on`.
    table.set("DisableShieldGenerator", def(lua, env, "DisableShieldGenerator", &["hb"], |_, e, _, a| {
        let id = a[0].id();
        e.unit("DisableShieldGenerator", id)?;
        e.edit("DisableShieldGenerator", Edit::Subsystem(id, Subsystem::Shields, !a[1].boolean()))?;
        Ok(Value::Nil)
    })?)?;

    // `BuildObject(odf, team, path, int)` and `BuildObject(odf, team, int, x, y, z)`:
    // queue a spawn and return a pending handle (see the module docs). The
    // first point of the path is the position; the int is not measured. Any
    // definition is built for any team, the neutral one included: the original
    // checks neither class nor team (read from the executable, static).
    table.set("BuildObject", def(lua, env, "BuildObject", &["sisi", "siifff"], |lua, e, ov, a| {
        let (odf, team) = (a[0].text(), a[1].int());
        let owner = e.team("BuildObject", team)?;
        let pos = if ov == 0 {
            e.path_point(lua, "BuildObject", a[2].text(), 0)?
        } else {
            sta_core::Vec3 { x: Fixed::from_f64(a[3].num()), y: Fixed::from_f64(a[4].num()), z: Fixed::from_f64(a[5].num()) }
        };
        let handle = {
            let mut c = e.ctx.borrow_mut();
            let key = c
                .content
                .as_ref()
                .and_then(|db| db.key(stem(odf)))
                .ok_or_else(|| mlua::Error::runtime(format!("A1.BuildObject: unknown ODF '{odf}'")))?;
            crate::api::spawn::queue_object(&mut c, key, owner, pos).map_err(mlua::Error::runtime)?
        };
        let crate::api::entity_ref::EntityRef::Spawn(spawn) = handle else {
            return Err(mlua::Error::runtime("A1.BuildObject: spawn was not queued"));
        };
        let token = u32::try_from(spawn.request)
            .ok()
            .and_then(|r| TOKEN_BASE.checked_add(r))
            .ok_or_else(|| mlua::Error::runtime("A1.BuildObject: spawn handles exhausted"))?;
        e.st.borrow_mut().pending.insert(token, spawn);
        Ok(Value::Integer(i64::from(token)))
    })?)?;

    // Special flags: a named hero tied to one unit. `CreateSpecialFlag(object, name)`
    // returns the flag id. Restrictions are recorded (the DLLs pass bit masks
    // 0x20 and 0x400; their meaning is not measured) and have no effect.
    table.set("CreateSpecialFlag", def(lua, env, "CreateSpecialFlag", &["hs"], |_, e, _, a| {
        let id = a[0].id();
        e.unit("CreateSpecialFlag", id)?;
        let mut st = e.st.borrow_mut();
        st.next_flag += 1;
        let flag = st.next_flag;
        st.flags.insert(flag, Flag { unit: id, restrictions: 0 });
        Ok(Value::Integer(i64::from(flag)))
    })?)?;
    table.set("RestrictSpecialFlag", def(lua, env, "RestrictSpecialFlag", &["ii", "iii"], |_, e, _, a| {
        let mut st = e.st.borrow_mut();
        let flag = st.flags.get_mut(&(a[0].int() as u32)).ok_or_else(|| mlua::Error::runtime("A1.RestrictSpecialFlag: unknown flag"))?;
        flag.restrictions |= a[1].int();
        Ok(Value::Nil)
    })?)?;
    table.set("ClearRestrictions", def(lua, env, "ClearRestrictions", &["i"], |_, e, _, a| {
        let mut st = e.st.borrow_mut();
        let flag = st.flags.get_mut(&(a[0].int() as u32)).ok_or_else(|| mlua::Error::runtime("A1.ClearRestrictions: unknown flag"))?;
        flag.restrictions = 0;
        Ok(Value::Nil)
    })?)?;
    // The unit carrying the flag, and the owners of that unit.
    table.set("GetLocationOfFlag", def(lua, env, "GetLocationOfFlag", &["i"], |_, e, _, a| {
        let unit = e.st.borrow().flags.get(&(a[0].int() as u32)).map(|f| f.unit)
            .ok_or_else(|| mlua::Error::runtime("A1.GetLocationOfFlag: unknown flag"))?;
        e.unit("GetLocationOfFlag", unit)?;
        Ok(handle_value(Some(unit)))
    })?)?;
    table.set("GetRealTeamOfFlag", def(lua, env, "GetRealTeamOfFlag", &["i"], |_, e, _, a| flag_team(e, "GetRealTeamOfFlag", a[0].int(), false))?)?;
    table.set("GetPercievedTeamOfFlag", def(lua, env, "GetPercievedTeamOfFlag", &["i"], |_, e, _, a| flag_team(e, "GetPercievedTeamOfFlag", a[0].int(), true))?)?;
    Ok(())
}

fn flag_team(e: &Env, name: &str, flag: i64, perceived: bool) -> mlua::Result<Value> {
    let unit = e
        .st
        .borrow()
        .flags
        .get(&(flag as u32))
        .map(|f| f.unit)
        .ok_or_else(|| mlua::Error::runtime(format!("A1.{name}: unknown flag")))?;
    let c = e.ctx.borrow();
    c.alive(unit)
        .and_then(|u| if perceived { c.view.perceived_owner(unit) } else { Some(u.owner) })
        .and_then(|owner| c.player_numbering.encode(owner))
        .map(|n| Value::Integer(i64::from(n)))
        .ok_or_else(|| mlua::Error::runtime(format!("A1.{name}: the flag's unit is not alive")))
}

fn alert(lua: &Lua, env: &Env, name: &'static str, state: AlertState) -> mlua::Result<mlua::Function> {
    def(lua, env, name, &["h"], move |_, e, _, a| {
        let id = a[0].id();
        e.unit(name, id)?;
        // Only a craft or station holds an alert (the sim rejects the rest).
        if crate::api::alert::holds_alert(&e.ctx.borrow(), id) {
            e.edit(name, Edit::Alert(id, state))?;
        }
        Ok(Value::Nil)
    })
}

/// `AddTransporterEffect(object)`.
pub(super) fn transporter(e: &Env, id: EntityId) -> mlua::Result<()> {
    e.unit("AddTransporterEffect", id)?;
    e.present("AddTransporterEffect", Presentation::Effect { kind: "transporter".into(), on: id })
}
