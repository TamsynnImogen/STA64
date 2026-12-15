//! Armada I object calls: handles, queries over the mission view, counts,
//! shields, switches, flags and creation (the proximity searches are in
//! `proximity.rs`).
//!

use mlua::{Lua, Table, Value};
use sta_core::{EntityId, Fixed, Vec3};
use sta_sim::a1_hero_flags::{Edit as FlagEdit, Recipient};
use sta_sim::command::{AlertState, Edit, RegionEdit, Subsystem};
use sta_sim::present::Presentation;
use sta_sim::view::UnitView;

use super::{A, Env, TOKEN_BASE, alias, def, regions};
use crate::api::{ABSENT_AMOUNT, Ctx, ABSENT_DISTANCE, ABSENT_PATH_LOCATION, ABSENT_SHIELD_PERCENT, pos_f64, vector};

pub(super) use crate::api::search::stem;
use crate::api::search::odf_ok;

/// The ODF filter of an argument: nil or empty matches every unit.
fn filter(a: &A) -> Option<&str> {
    match a {
        A::Str(s) => Some(s),
        _ => None,
    }
}

fn shield_fraction(unit: &UnitView) -> f64 {
    let (now, max) = unit
        .shields
        .iter()
        .fold((0.0, 0.0), |(n, m), s| (n + f64::from(s[0].to_f32()), m + f64::from(s[1].to_f32())));
    if max > 0.0 { now / max } else { 0.0 }
}

fn object_location(c: &crate::api::Ctx, id: EntityId) -> Option<Vec3> {
    c.alive(id).map(|unit| unit.pos).or_else(|| regions::location(c, id))
}

pub(super) fn install(lua: &Lua, env: &Env, a2: &Table, table: &Table) -> mlua::Result<()> {
    // The original removes silently (see `replace_object`): the call is listed as a scripted removal.
    // A handle naming nothing live is a no-op (read from the executable, static; measured on the
    // original for 0); a nebula's handle removes the nebula (#1485).
    table.set("RemoveObject", def(lua, env, "RemoveObject", &["h"], |_, e, _, a| {
        let id = a[0].id();
        if let Some(region) = regions::index(id) {
            if regions::editable(&e.ctx.borrow(), id, region) {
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
    // The device's own jump to fully cloaked, as in Armada II (read from the executable, static).
    table.set("ImmediateCloak", alias(lua, env, a2, "ImmediateCloak")?)?;
    table.set("DisableWeapons", alias(lua, env, a2, "DisableWeapons")?)?;
    table.set("DisableEngines", alias(lua, env, a2, "DisableEngines")?)?;
    table.set("SetSpecialEnergy", alias(lua, env, a2, "SetSpecialEnergy")?)?;
    // The team's own scan (its units, its sensors, borrowed line-of-sight), not a confirmed ally's,
    // as in Armada II (read from the executable, static).
    let own = lua.create_table()?;
    own.set("IsVisibleToTeam", crate::api::a2::queries::is_visible_to_team(lua, &env.ctx, Ctx::scans, false)?)?;
    table.set("IsVisibleToTeam", alias(lua, env, &own, "IsVisibleToTeam")?)?;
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
        Ok(e.handle_value(id))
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
            match object_location(&c, a[0].id()) {
                Some(p) => p,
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
        let from = object_location(&e.ctx.borrow(), a[0].id()).map(pos_f64);
        let to = if ov == 0 {
            let c = e.ctx.borrow();
            let to = object_location(&c, a[1].id()).map(pos_f64);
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
            let path = a[1].text();
            let Some(points) = e.find_path(lua, "GetDistance", path)? else {
                e.note_absent("GetDistance", path);
                return Ok(Value::Number(ABSENT_DISTANCE));
            };
            let index = usize::try_from(a[2].int().max(0)).unwrap_or(usize::MAX).min(points.len() - 1);
            Some(pos_f64(points[index]))
        };
        // Both Armada I overloads measure map-plane distance (read from Armada.exe).
        let (Some((x0, _, z0)), Some((x1, _, z1))) = (from, to) else { return Ok(Value::Number(ABSENT_DISTANCE)) };
        Ok(Value::Number(((x1 - x0).powi(2) + (z1 - z0).powi(2)).sqrt()))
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

    // `CountVisibleUnits(observer, team, perceived, odf)`: the shared counter of
    // `CountVisibleUnitsNearObject` at any distance (read from the executable, static): live,
    // not derelict units of `team` (-1 any) that `observer`'s own scan holds; with `perceived`
    // and a team given, the unit's perceived team must be `team` as well.
    table.set("CountVisibleUnits", def(lua, env, "CountVisibleUnits", &["iibS"], |_, e, _, a| {
        let observer = e.team("CountVisibleUnits", a[0].int())?;
        let owner = e.team_filter("CountVisibleUnits", a[1].int())?;
        let c = e.ctx.borrow();
        Ok(Value::Integer(super::proximity::count_seen(&c, observer, owner, a[2].boolean(), filter(&a[3])) as i64))
    })?)?;

    super::proximity::install(lua, env, a2, table)?;

    table.set("RemoveAllObjects", def(lua, env, "RemoveAllObjects", &[""], |_, e, _, _| {
        e.edit("RemoveAllObjects", Edit::RemoveAllObjects)?;
        Ok(Value::Nil)
    })?)?;

    // The first argument includes classes marked is_starbase (read from the executable, static).
    table.set("RemoveAllCraft", def(lua, env, "RemoveAllCraft", &["bi"], |_, e, _, a| {
        let owner = e.team_filter("RemoveAllCraft", a[1].int())?;
        e.edit("RemoveAllCraft", Edit::RemoveAllCraft { include_starbases: a[0].boolean(), owner })?;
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
    // first point of the path is the position; the int is not measured.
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
            crate::api::spawn::queue_spawn_any_class(&mut c, key, owner, pos).map_err(mlua::Error::runtime)?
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

    // An Armada I flag stays with its carrier until a script or player moves it.
    table.set("CreateSpecialFlag", def(lua, env, "CreateSpecialFlag", &["hs"], |_, e, _, a| {
        let (carrier, name) = (a[0].id(), a[1].text());
        let mut c = e.ctx.borrow_mut();
        if !flag_destination(&c, carrier) || name.len() > sta_sim::a1_hero_flags::MAX_NAME_BYTES {
            return Ok(Value::Integer(0));
        }
        let mut st = e.st.borrow_mut();
        let last = c.view.a1_hero_flags.flags.last().map_or(0, |flag| flag.id);
        let Some(id) = st.next_flag.max(last).checked_add(1) else { return Ok(Value::Integer(0)); };
        crate::api::edit_feedback::queue(&mut c, "A1.CreateSpecialFlag",
            Edit::A1HeroFlag(FlagEdit::Create { id, carrier, name: name.to_owned() }))?;
        st.next_flag = id;
        Ok(Value::Integer(i64::from(id)))
    })?)?;
    table.set("RestrictSpecialFlag", def(lua, env, "RestrictSpecialFlag", &["ii", "iih", "iis"], |_, e, ov, a| {
        let mut c = e.ctx.borrow_mut();
        if let Ok(id) = u32::try_from(a[0].int()) && flag_exists(&c, id) {
            let recipient = match ov {
                1 => Some(Recipient::Handle(a[2].id())),
                2 => c.content.as_ref().and_then(|db| db.key(stem(a[2].text()))
                    .filter(|&key| db.unit(key).is_some())).map(Recipient::Odf),
                _ => None,
            };
            let mask = a[1].int() as u32;
            crate::api::edit_feedback::queue(&mut c, "A1.RestrictSpecialFlag", Edit::A1HeroFlag(FlagEdit::Restrict { id, mask, recipient }))?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("ClearRestrictions", def(lua, env, "ClearRestrictions", &["i"], |_, e, _, a| {
        let mut c = e.ctx.borrow_mut();
        if let Ok(id) = u32::try_from(a[0].int()) && flag_exists(&c, id) {
            crate::api::edit_feedback::queue(&mut c, "A1.ClearRestrictions", Edit::A1HeroFlag(FlagEdit::Clear { id }))?;
        }
        Ok(Value::Nil)
    })?)?;
    // The original uses null handles and team -1 for an unassigned flag.
    table.set("GetLocationOfFlag", def(lua, env, "GetLocationOfFlag", &["i"], |_, e, _, a| {
        let c = e.ctx.borrow();
        let unit = flag_carrier(&c, a[0].int()).filter(|&id| c.unit(id).is_some());
        Ok(e.handle_value(unit))
    })?)?;
    table.set("GetRealTeamOfFlag", def(lua, env, "GetRealTeamOfFlag", &["i"], |_, e, _, a| Ok(flag_team(e, a[0].int(), false)))?)?;
    table.set("GetPercievedTeamOfFlag", def(lua, env, "GetPercievedTeamOfFlag", &["i"], |_, e, _, a| Ok(flag_team(e, a[0].int(), true)))?)?;
    table.set("IsRaceOfFlag", def(lua, env, "IsRaceOfFlag", &["is"], |_, e, _, a| {
        let c = e.ctx.borrow();
        let matches = flag_carrier(&c, a[0].int()).and_then(|id| c.unit(id)).is_some_and(|u| {
            c.view.attrs.races.binary_search_by_key(&u.id, |(id, _)| *id).ok()
                .map(|i| c.view.attrs.races[i].1.as_str())
                .or_else(|| c.def(u).map(|def| def.race.as_str())) == Some(a[1].text())
        });
        Ok(Value::Boolean(matches))
    })?)?;
    table.set("TransferFlag", def(lua, env, "TransferFlag", &["ih"], |_, e, _, a| {
        let destination = a[1].id();
        let mut c = e.ctx.borrow_mut();
        if flag_destination(&c, destination)
            && flag_carrier(&c, a[0].int()).is_some_and(|carrier| flag_destination(&c, carrier))
            && let Ok(id) = u32::try_from(a[0].int())
        {
            crate::api::edit_feedback::queue(&mut c, "A1.TransferFlag", Edit::A1HeroFlag(FlagEdit::Transfer { id, destination }))?;
        }
        Ok(Value::Nil)
    })?)?;
    Ok(())
}

fn flag_exists(c: &Ctx, id: u32) -> bool {
    c.view.a1_hero_flags.flag(id).is_some() || c.edit_feedback.pending_a1_flag(id).is_some()
}

fn flag_carrier(c: &Ctx, id: i64) -> Option<EntityId> {
    let id = u32::try_from(id).ok()?;
    c.edit_feedback.pending_a1_flag(id).or_else(|| c.view.a1_hero_flags.flag(id)?.carrier)
}

fn flag_destination(c: &Ctx, id: EntityId) -> bool {
    use sta_sim::world::EntityKind;
    c.alive(id).is_some_and(|u| {
        c.def(u).is_none_or(|def| matches!(EntityKind::of_def(def), EntityKind::Craft | EntityKind::Station))
    }) && !crate::api::special_forces::removed_this_tick(c, id)
}

fn flag_team(e: &Env, flag: i64, perceived: bool) -> Value {
    let c = e.ctx.borrow();
    let team = flag_carrier(&c, flag).and_then(|id| c.unit(id))
        .and_then(|u| if perceived { c.view.perceived_owner(u.id) } else { Some(u.owner) })
        .and_then(|owner| c.player_numbering.encode(owner));
    Value::Integer(team.map_or(-1, i64::from))
}

fn alert(lua: &Lua, env: &Env, name: &'static str, state: AlertState) -> mlua::Result<mlua::Function> {
    def(lua, env, name, &["h"], move |_, e, _, a| {
        let id = a[0].id();
        if e.ordered(name, id)?.is_none() {
            return Ok(Value::Nil);
        }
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
