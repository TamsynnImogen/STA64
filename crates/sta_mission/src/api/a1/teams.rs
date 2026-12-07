//! Armada I teams, relations, AI switches and team resources.
//!
//! Team numbers follow the configured player numbering (converted missions
//! use `ArmadaTeams`: 1..8 are slots 0..7, 0 is neutral).
//!
//! `SetRelation(a, b, relation)` takes `Team::TeamRelation` as the DLLs pass
//! it, an int: 0 enemy, 1 neutral, 2 ally (read from the executable, static).
//! It sends `Edit::SetRelation` (SIM-63), one direction, as the original does
//! (see `api::set_relation`).

use mlua::{Lua, Table, Value};
use sta_sim::command::{Edit, TeamOp};
use sta_sim::team_pool::{crew_pool_after, dilithium_after, officer_count_after};

use super::{Env, args_of, def};
use crate::api::ai_switch;

/// Resource ids in the world view and in `Edit::Cargo`: 0 dilithium.
const DILITHIUM: u8 = 0;

fn dilithium_stock(e: &Env, player: sta_core::PlayerId) -> sta_core::Fixed {
    let c = e.ctx.borrow();
    match e.st.borrow().dilithium.get(&player) {
        Some((t, v)) if *t == c.view.tick => *v,
        _ => c.view.player(player).and_then(|p| p.resources.get(usize::from(DILITHIUM)))
            .copied().unwrap_or(sta_core::Fixed::ZERO),
    }
}

fn dilithium_cap(e: &Env, player: sta_core::PlayerId) -> Option<sta_core::Fixed> {
    let c = e.ctx.borrow();
    c.view.attrs.seats.iter().find(|s| s.player == player).and_then(|s| s.dilithium_cap)
        .or_else(|| c.content.as_deref().filter(|db| db.profile() == sta_content::Profile::Sta1Classic)
            .and_then(|db| db.rules().legacy_start().max_dilithium)
            .map(|cap| sta_core::Fixed::from_int(cap as i32)))
}

fn stock_integer(amount: sta_core::Fixed) -> Value {
    Value::Integer(amount.to_bits() / (1i64 << 32))
}

fn dilithium(e: &Env, name: &str, team: i64, n: i64, add: bool) -> mlua::Result<Value> {
    let player = e.team(name, team)?;
    if !player.is_player() {
        return Err(mlua::Error::runtime(format!("A1.{name} requires a player team")));
    }
    let amount = i32::try_from(n).map_err(|_| mlua::Error::runtime(format!("A1.{name} amount out of range")))?;
    let amount = sta_core::Fixed::from_int(amount);
    let tick = e.ctx.borrow().view.tick;
    let new = dilithium_after(dilithium_stock(e, player), amount, dilithium_cap(e, player), add);
    let stock_a1 = e.ctx.borrow().content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic);
    let edit = if stock_a1 {
        let op = if add { TeamOp::DilithiumAddA1 } else { TeamOp::DilithiumSetA1 };
        Edit::TeamPool(player, op, amount)
    } else {
        Edit::Cargo(player, DILITHIUM, new)
    };
    e.edit(name, edit)?;
    e.st.borrow_mut().dilithium.insert(player, (tick, new));
    Ok(stock_integer(new))
}

pub(super) fn install(lua: &Lua, env: &Env, a2: &Table, table: &Table) -> mlua::Result<()> {
    table.set("GetRealTeam", super::alias(lua, env, a2, "GetRealTeam")?)?;
    table.set("SetRealTeam", def(lua, env, "SetRealTeam", &["hi"], |_, e, _, a| {
        if let Some(unit) = e.ordered("SetRealTeam", a[0].id())? {
            let to = e.team("SetRealTeam", a[1].int())?;
            e.edit("SetRealTeam", Edit::Team(unit.id, to))?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("SetPerceivedTeam", def(lua, env, "SetPerceivedTeam", &["hi"], |_, e, _, a| {
        if let Some(unit) = e.ordered("SetPerceivedTeam", a[0].id())? {
            let to = e.team("SetPerceivedTeam", a[1].int())?;
            e.edit("SetPerceivedTeam", Edit::PerceivedTeam(unit.id, to))?;
        }
        Ok(Value::Nil)
    })?)?;

    table.set("SetRelation", def(lua, env, "SetRelation", &["iii"], |_, e, _, a| {
        let (from, to) = (e.team("SetRelation", a[0].int())?, e.team("SetRelation", a[1].int())?);
        let rel = crate::api::set_relation::from_code(a[2].int())
            .ok_or_else(|| mlua::Error::runtime("A1.SetRelation requires a relation value 0, 1 or 2"))?;
        crate::api::set_relation::queue(&mut e.ctx.borrow_mut(), "A1.SetRelation", from, to, rel)?;
        Ok(Value::Nil)
    })?)?;

    table.set("AI_Team_Load_AIP", def(lua, env, "AI_Team_Load_AIP", &["is"], |_, e, _, a| {
        let player = e.team("AI_Team_Load_AIP", a[0].int())?;
        let mut c = e.ctx.borrow_mut();
        c.ai_requests.push(sta_ai::AiRequest::Load(player, a[1].text().to_owned()));
        Ok(Value::Nil)
    })?)?;

    table.set("SetDilithium", def(lua, env, "SetDilithium", &["ii"], |_, e, _, a| {
        dilithium(e, "SetDilithium", a[0].int(), a[1].int(), false)
    })?)?;
    table.set("AddDilithium", def(lua, env, "AddDilithium", &["ii"], |_, e, _, a| {
        dilithium(e, "AddDilithium", a[0].int(), a[1].int(), true)
    })?)?;
    table.set("GetDilithium", def(lua, env, "GetDilithium", &["i"], |_, e, _, a| {
        Ok(stock_integer(dilithium_stock(e, e.team("GetDilithium", a[0].int())?)))
    })?)?;
    table.set("GetMaxDilithium", def(lua, env, "GetMaxDilithium", &["i"], |_, e, _, a| {
        Ok(stock_integer(dilithium_cap(e, e.team("GetMaxDilithium", a[0].int())?).unwrap_or(sta_core::Fixed::ZERO)))
    })?)?;

    // The AI switches (LUA-20): requests for the host's AI hub, in call order (`api::ai_switch`).
    // Each also retains `Presentation::Call("A1.<name>")` as before (and as A2 does), so a recorded
    // command stream does not change; none is counted as unsupported any more.
    // `ResetStrategyCycle` is not exported by Armada I.
    table.set("DisableAllAITeams", def(lua, env, "DisableAllAITeams", &[""], |_, e, _, a| {
        e.call("DisableAllAITeams", args_of(a))?;
        ai_switch::enable_all(&mut e.ctx.borrow_mut(), false);
        Ok(Value::Nil)
    })?)?;
    table.set("EnableAllAITeams", def(lua, env, "EnableAllAITeams", &[""], |_, e, _, a| {
        e.call("EnableAllAITeams", args_of(a))?;
        ai_switch::enable_all(&mut e.ctx.borrow_mut(), true);
        Ok(Value::Nil)
    })?)?;
    for (name, on) in [("DisableTeam", false), ("EnableTeam", true)] {
        table.set(name, def(lua, env, name, &["i"], move |_, e, _, a| {
            let team = e.team(name, a[0].int())?;
            e.call(name, args_of(a))?;
            ai_switch::enable(&mut e.ctx.borrow_mut(), Some(team), on);
            Ok(Value::Nil)
        })?)?;
    }
    table.set("SetIsAITeam", def(lua, env, "SetIsAITeam", &["ib"], |_, e, _, a| {
        let team = e.team("SetIsAITeam", a[0].int())?;
        e.call("SetIsAITeam", args_of(a))?;
        ai_switch::set_is_ai(&mut e.ctx.borrow_mut(), "A1.SetIsAITeam", Some(team), a[1].boolean());
        Ok(Value::Nil)
    })?)?;
    table.set("SetRace", def(lua, env, "SetRace", &["hs"], |_, e, _, a| {
        let id = a[0].id();
        e.unit("SetRace", id)?;
        e.edit("SetRace", sta_sim::command::Edit::UnitRace(id, a[1].text().to_owned()))?;
        Ok(Value::Nil)
    })?)?;
    // SIM-54: the team calls clamp to the team's maximum (Armada I `Team` calls, read from the
    // executable, static; nothing measured, A1 has no bench). Crew is the stock, clamped to the
    // team's crew capacity. For A1 officer progression, the officer pool is the
    // vacancies under the derived cap; other profiles keep their existing counter.
    // The edit lands on the next tick, so the returned number is the rule applied to the view.
    for (name, op) in [
        ("SetOfficers", TeamOp::OfficersSetA1),
        ("AddOfficers", TeamOp::OfficersAddA1),
        ("SetTeamCrew", TeamOp::CrewSetA1),
        ("AddCrew", TeamOp::CrewAddA1),
    ] {
        table.set(name, def(lua, env, name, &["if"], move |_, e, _, a| {
            let team = e.team(name, a[0].int())?;
            if !a[1].num().is_finite() {
                return Err(mlua::Error::runtime(format!("A1.{name} requires a finite number")));
            }
            let x = sta_core::Fixed::from_f64(a[1].num().clamp(-1.0e9, 1.0e9));
            let (pool, cap, current_officers, officer_cap, has_limit) = {
                let c = e.ctx.borrow();
                let view = c.view.player(team);
                let [used, limit] = view.map_or([sta_core::Fixed::ZERO; 2], |p| p.officers);
                let count = if c.content.as_deref().is_some_and(sta_content::ContentDb::a1_officers) {
                    sta_core::Fixed::from_bits(limit.to_bits().saturating_sub(used.to_bits()))
                } else { used };
                (
                    view.and_then(|p| p.crew).unwrap_or(sta_core::Fixed::ZERO),
                    c.view.attrs.seats.iter().find(|s| s.player == team).and_then(|s| s.crew_capacity),
                    count,
                    limit,
                    c.view.attrs.seats.iter().any(|s| s.player == team && s.officer_limit.is_some()),
                )
            };
            let after = match op {
                // The sim refuses an officer edit for a seat with no limit: the count is unchanged.
                TeamOp::OfficersSetA1 | TeamOp::OfficersAddA1 => {
                    has_limit.then(|| officer_count_after(op, current_officers, x, officer_cap)).flatten()
                }
                _ => cap.and_then(|cap| crew_pool_after(op, pool, x, cap)),
            };
            e.edit(name, Edit::TeamPool(team, op, x))?;
            Ok(Value::Number(f64::from(after.unwrap_or(match op {
                TeamOp::OfficersSetA1 | TeamOp::OfficersAddA1 => current_officers,
                _ => pool,
            }).to_f32())))
        })?)?;
    }
    table.set("SetCrew", def(lua, env, "SetCrew", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        e.unit("SetCrew", id)?;
        if !a[1].num().is_finite() { return Err(mlua::Error::runtime("A1.SetCrew requires a finite number")); }
        e.edit("SetCrew", sta_sim::command::Edit::UnitCrew(id, sta_core::Fixed::from_f64(a[1].num())))?;
        Ok(Value::Nil)
    })?)?;
    table.set("GetDilithiumOnFreighter", def(lua, env, "GetDilithiumOnFreighter", &["h"], |_, e, _, a| {
        let id = a[0].id();
        let ctx = e.ctx.borrow();
        if !ctx.alive(id).and_then(|unit| ctx.def(unit)).is_some_and(|def| def.class.0 == "freighter") {
            return Ok(Value::Number(-1.0));
        }
        let amount = ctx.view.mission_cargo.hold(id).filter(|hold| hold.resource == Some(0))
            .map_or(0.0, |hold| f64::from(hold.amount.to_f32()));
        Ok(Value::Number(amount))
    })?)?;
    Ok(())
}
