//! Armada I state queries no stock mission imports (#2028, B7a): subsystem states, relations,
//! perceived team, AI switches, team crew and officers, ODF and race tests, special energy.
//! Mods may call them.
//!
//! Rules (read from `Armada.exe`, static; nothing measured in game). The shared ones
//! (subsystems, relations, AI) are in `api::state_queries`; they have Armada II's shape. Per call:
//!
//! - The subsystem calls take a live craft or station and answer false for anything else.
//! - `GetPerceivedTeam(h)`: the perceived team of a live object, else 0.
//! - `IsAITeam(t)`, `IsEnabled(t)`: as in Armada II. A team number that is not a team raises, as
//!   everywhere in this table.
//! - `GetTeamCrew(t)`: the team's crew stock. `GetMaxCrew(t)`: the team's crew maximum, truncated
//!   (Armada II's call of the same name takes a handle and ignores it).
//! - `GetOfficers(t)`: the free officer pool (the cap less the officers in use, the pool
//!   `SetOfficers` writes); `GetMaxOfficers(t)`: the cap.
//! - `IsOdf(h, odf)`: a live object's ODF name compared case ignored with the name as given; the
//!   engine keeps the name without its `.odf`, so `IsOdf(h, "name.odf")` is false.
//! - `IsRace(h, race)`: the race name now in force, case ignored.
//! - `GetSpecialEnergy(h)`: special energy now over its maximum, 0..1 (0 with no maximum), -1 for
//!   anything but a live craft or station. `SetSpecialEnergy` takes absolute energy: the pair is
//!   asymmetric in the original as well.

use mlua::{Lua, Table, Value};
use sta_core::Fixed;

use super::{Env, def};
use crate::api::state_queries::{self, live_craft};

fn floats(f: Fixed) -> f64 {
    f64::from(f.to_f32())
}

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    for (name, n, verb) in state_queries::SYSTEM_CALLS {
        table.set(name, def(lua, env, name, &["h"], move |_, e, _, a| {
            let c = e.ctx.borrow();
            let id = a[0].id();
            let Some(u) = live_craft(&c, id) else {
                c.dead_handle("A1", name, id)?;
                return Ok(Value::Boolean(false));
            };
            Ok(Value::Boolean(state_queries::system_state(&c, u, n, verb)))
        })?)?;
    }
    for (name, confirmed, want) in state_queries::RELATION_CALLS {
        table.set(name, def(lua, env, name, &["ii"], move |_, e, _, a| {
            let (from, to) = (e.team(name, a[0].int())?, e.team(name, a[1].int())?);
            Ok(Value::Boolean(state_queries::relation_is(&e.ctx.borrow(), from, to, confirmed, want)))
        })?)?;
    }

    table.set("GetPerceivedTeam", def(lua, env, "GetPerceivedTeam", &["h"], |_, e, _, a| {
        let c = e.ctx.borrow();
        let id = a[0].id();
        if c.alive(id).is_none() {
            c.dead_handle("A1", "GetPerceivedTeam", id)?;
            return Ok(Value::Integer(0));
        }
        let team = c.view.perceived_owner(id).and_then(|p| c.player_numbering.encode(p));
        Ok(Value::Integer(team.map_or(0, i64::from)))
    })?)?;

    for (name, enabled) in [("IsAITeam", false), ("IsEnabled", true)] {
        table.set(name, def(lua, env, name, &["i"], move |_, e, _, a| {
            let seat = e.team(name, a[0].int())?;
            let mut c = e.ctx.borrow_mut();
            match state_queries::ai_state(&c, seat) {
                Some((ai, on)) => Ok(Value::Boolean(if enabled { on } else { ai })),
                None => {
                    c.unsupported(&format!("A1.{name}: the host attached no AI hub"));
                    Ok(Value::Boolean(false))
                }
            }
        })?)?;
    }

    table.set("GetTeamCrew", def(lua, env, "GetTeamCrew", &["i"], |_, e, _, a| {
        let team = e.team("GetTeamCrew", a[0].int())?;
        let c = e.ctx.borrow();
        Ok(Value::Number(c.view.player(team).and_then(|p| p.crew).map_or(0.0, floats)))
    })?)?;
    table.set("GetMaxCrew", def(lua, env, "GetMaxCrew", &["i"], |_, e, _, a| {
        let team = e.team("GetMaxCrew", a[0].int())?;
        let c = e.ctx.borrow();
        let max = c.view.attrs.seats.iter().find(|s| s.player == team).and_then(|s| s.crew_capacity).unwrap_or(Fixed::ZERO);
        Ok(Value::Number((max.to_bits() / (1i64 << 32)) as f64))
    })?)?;
    for (name, pool) in [("GetOfficers", true), ("GetMaxOfficers", false)] {
        table.set(name, def(lua, env, name, &["i"], move |_, e, _, a| {
            let team = e.team(name, a[0].int())?;
            let c = e.ctx.borrow();
            let [used, cap] = c.view.player(team).map_or([Fixed::ZERO; 2], |p| p.officers);
            // The pool `SetOfficers` writes (`teams.rs`): the vacancies under Armada I's officer
            // rules, the counter itself elsewhere.
            let free = if c.content.as_deref().is_some_and(sta_content::ContentDb::a1_officers) {
                Fixed::from_bits(cap.to_bits().saturating_sub(used.to_bits()))
            } else {
                used
            };
            Ok(Value::Number(floats(if pool { free } else { cap })))
        })?)?;
    }

    table.set("IsOdf", def(lua, env, "IsOdf", &["hs"], |_, e, _, a| {
        let c = e.ctx.borrow();
        let id = a[0].id();
        let Some(u) = c.alive(id) else {
            c.dead_handle("A1", "IsOdf", id)?;
            return Ok(Value::Boolean(false));
        };
        Ok(Value::Boolean(super::objects::stem(&c.odf_name(u)).eq_ignore_ascii_case(a[1].text())))
    })?)?;
    table.set("IsRace", def(lua, env, "IsRace", &["hs"], |_, e, _, a| {
        let c = e.ctx.borrow();
        let id = a[0].id();
        let Some(u) = c.alive(id) else {
            c.dead_handle("A1", "IsRace", id)?;
            return Ok(Value::Boolean(false));
        };
        Ok(Value::Boolean(state_queries::race(&c, u).is_some_and(|r| r.eq_ignore_ascii_case(a[1].text()))))
    })?)?;
    table.set("GetSpecialEnergy", def(lua, env, "GetSpecialEnergy", &["h"], |_, e, _, a| {
        let c = e.ctx.borrow();
        let id = a[0].id();
        let Some(u) = live_craft(&c, id) else {
            c.dead_handle("A1", "GetSpecialEnergy", id)?;
            return Ok(Value::Number(crate::api::ABSENT_AMOUNT));
        };
        let ratio = u.energy.map_or(0.0, |[now, max]| if max > Fixed::ZERO { floats(now) / floats(max) } else { 0.0 });
        Ok(Value::Number(ratio))
    })?)?;
    Ok(())
}
