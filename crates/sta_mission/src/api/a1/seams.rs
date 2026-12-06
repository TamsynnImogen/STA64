//! Calls whose simulation seam does not exist yet, and mission flow.
//!
//! A **write** here validates its arguments (every handle must be a live
//! object), queues `Presentation::Call` named `A1.<Name>` with the arguments
//! in call order, adds `A1.<Name>: <why>` to `unsupported()` and changes
//! nothing else. A **query** raises a Lua error naming the missing data. The
//! reason strings are the PR's "missing seams" list.

use mlua::{Function, Lua, Table, Value};
use sta_sim::TICK_HZ;

use super::{Env, args_of, def};
use crate::api::special_forces;

fn gap_write(
    lua: &Lua,
    env: &Env,
    name: &'static str,
    specs: &'static [&'static str],
    why: &'static str,
) -> mlua::Result<Function> {
    def(lua, env, name, specs, move |_, e, _, a| {
        for value in a {
            if let super::A::Handle(id) = value {
                e.unit(name, *id)?;
            }
        }
        e.gap(name, why, args_of(a))?;
        Ok(Value::Nil)
    })
}

fn no_data(lua: &Lua, env: &Env, name: &'static str, spec: &'static [&'static str], why: &'static str) -> mlua::Result<Function> {
    def(lua, env, name, spec, move |_, e, _, a| {
        for value in a {
            if let super::A::Handle(id) = value {
                e.unit(name, *id)?;
            }
        }
        Err(e.no_data(name, why))
    })
}

pub(super) fn install(lua: &Lua, env: &Env, a2: &Table, table: &Table) -> mlua::Result<()> {
    // Movement and position.
    // SetPosition and PointAt (SIM-57): the Armada II rules (instant, speed
    // zeroed, orders kept; yaw only), read from the Armada II executable and
    // measured there; the Armada I executable is not measured. A handle naming nothing live is a
    // no-op (read from the executable, static). A nebula's handle moves the nebula's drawing to the
    // path's first point; its effect stays (#1485; `sta_sim` `regions::state`).
    table.set("SetPosition", def(lua, env, "SetPosition", &["hs"], |lua, e, _, a| {
        let id = a[0].id();
        if let Some(region) = super::regions::index(id) {
            if super::regions::present(&e.ctx.borrow(), id) == Some(true) {
                let to = e.path_point(lua, "SetPosition", a[1].text(), 0)?;
                e.edit("SetPosition", sta_sim::command::Edit::Region(sta_sim::command::RegionEdit::Move(region, to)))?;
            }
            return Ok(Value::Nil);
        }
        if e.ctx.borrow().alive(id).is_none() {
            e.ctx.borrow().dead_handle("A1", "SetPosition", id)?;
            return Ok(Value::Nil);
        }
        let to = e.path_point(lua, "SetPosition", a[1].text(), 0)?;
        e.edit("SetPosition", sta_sim::command::Edit::Position(id, to))?;
        Ok(Value::Nil)
    })?)?;
    // Patrol and SearchAndDestroy (SIM-56): the Armada II rules; the Armada I
    // executable's script `Patrol` also sets the path's loop type and issues
    // GO (read, static); its command handlers are not read.
    table.set("Patrol", def(lua, env, "Patrol", &["hs"], |lua, e, _, a| {
        let id = a[0].id();
        if !e.unit("Patrol", id)?.owner.is_player() {
            return Err(mlua::Error::runtime("A1.Patrol: object has no player owner"));
        }
        // An absent path name: the lookup is null, so neither the path type nor the order is set.
        let Some(points) = e.find_path(lua, "Patrol", a[1].text())? else {
            e.note_absent("Patrol", a[1].text());
            return Ok(Value::Nil);
        };
        if !e.ctx.borrow_mut().order(id, |units| sta_sim::command::Order::Patrol { units, points }) {
            return Err(mlua::Error::runtime("A1.Patrol: the order could not be queued"));
        }
        Ok(Value::Nil)
    })?)?;
    table.set("SearchAndDestroy", def(lua, env, "SearchAndDestroy", &["h"], |_, e, _, a| {
        let id = a[0].id();
        if !e.unit("SearchAndDestroy", id)?.owner.is_player() {
            return Err(mlua::Error::runtime("A1.SearchAndDestroy: object has no player owner"));
        }
        if !e.ctx.borrow_mut().order(id, |units| sta_sim::command::Order::SearchAndDestroy { units }) {
            return Err(mlua::Error::runtime("A1.SearchAndDestroy: the order could not be queued"));
        }
        Ok(Value::Nil)
    })?)?;
    table.set("PointAt", def(lua, env, "PointAt", &["hh", "hs"], |lua, e, ov, a| {
        let unit = e.unit("PointAt", a[0].id())?;
        let to = if ov == 0 {
            let t = e.unit("PointAt", a[1].id())?;
            e.ctx.borrow().placed(t.id, t.pos)
        } else {
            // An absent path name does nothing.
            let Some(p) = e.find_path_point(lua, "PointAt", a[1].text(), 0)? else { return Ok(Value::Nil) };
            p
        };
        let from = e.ctx.borrow().placed(unit.id, unit.pos);
        let dir = (to.x - from.x, to.z - from.z);
        if dir == (sta_core::Fixed::ZERO, sta_core::Fixed::ZERO) {
            e.ctx.borrow_mut().unsupported("A1.PointAt: the unit is at the target (no direction to face)");
            return Ok(Value::Nil);
        }
        let heading = dir;
        e.edit("PointAt", sta_sim::command::Edit::Heading(unit.id, heading))?;
        Ok(Value::Nil)
    })?)?;
    table.set("Special_Attack", super::alias(lua, env, a2, "Special_Attack")?)?;
    table.set("SetSpecialWeaponAttackInterval", gap_write(lua, env, "SetSpecialWeaponAttackInterval", &["if"], "no special-weapon interval seam in the sim")?)?;
    // AI team orders.
    // `AI_Attack(unit, target | point)` / `AI_Attack(unit)`: the A2 order of the same name (SIM-56).
    // The first argument is a unit handle, not a team: the stock missions pass one (Federation 1:
    // `AI_Attack(Dom2, GetNearestEnemy(Dom2, 450))`; read from data, LUA-17).
    table.set("AI_Attack", super::alias(lua, env, a2, "AI_Attack")?)?;
    table.set("AttackMainEnemyBase", gap_write(lua, env, "AttackMainEnemyBase", &["ib"], "no AI team attack seam in the sim")?)?;
    // Damage and shields.
    // SIM-55: a fraction of the maximum, and the new maximum.
    table.set("SetShieldPercent", def(lua, env, "SetShieldPercent", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        e.unit("SetShieldPercent", id)?;
        if !a[1].num().is_finite() { return Err(mlua::Error::runtime("A1.SetShieldPercent requires a finite number")); }
        e.edit("SetShieldPercent", sta_sim::command::Edit::ShieldPercent(id, sta_core::Fixed::from_f64(a[1].num())))?;
        Ok(Value::Nil)
    })?)?;
    table.set("SetMaxShields", def(lua, env, "SetMaxShields", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        e.unit("SetMaxShields", id)?;
        if !a[1].num().is_finite() { return Err(mlua::Error::runtime("A1.SetMaxShields requires a finite number")); }
        e.edit("SetMaxShields", sta_sim::command::Edit::MaxShields(id, sta_core::Fixed::from_f64(a[1].num())))?;
        Ok(Value::Nil)
    })?)?;
    table.set("DestroyCritical", gap_write(lua, env, "DestroyCritical", &["h"], "no critical-system damage in the sim seam")?)?;
    table.set("DestroyShieldGenerator", gap_write(lua, env, "DestroyShieldGenerator", &["h"], "no subsystem destruction in the sim seam")?)?;
    table.set("DestroyLifeSupport", gap_write(lua, env, "DestroyLifeSupport", &["h"], "no subsystem destruction in the sim seam")?)?;
    table.set("DestroyWeapons", gap_write(lua, env, "DestroyWeapons", &["h"], "no subsystem destruction in the sim seam")?)?;
    table.set("DestroyEngines", gap_write(lua, env, "DestroyEngines", &["h"], "no subsystem destruction in the sim seam")?)?;
    table.set("DestroySensors", gap_write(lua, env, "DestroySensors", &["h"], "no subsystem destruction in the sim seam")?)?;
    table.set("AllowMultipleSpecialWeaponFire", gap_write(lua, env, "AllowMultipleSpecialWeaponFire", &["hb"], "no special-weapon rule seam in the sim")?)?;
    // Objects and flags (the wormhole calls are in `wormholes`).
    // `SetSpecialForcesFlag(craft, on)` (LUA-28): the flag is the sim's `Switches.special_forces`.
    // Read from the Armada I executable, static: a live craft takes the flag, anything else is left
    // alone.
    table.set("SetSpecialForcesFlag", def(lua, env, "SetSpecialForcesFlag", &["hb"], |_, e, _, a| {
        // A craft that is dying, dead or removed this tick does nothing (as for no object).
        let Some(unit) = e.ctx.borrow().alive(a[0].id()).cloned() else { return Ok(Value::Nil) };
        let id = unit.id;
        let craft = { let c = e.ctx.borrow(); c.def(&unit).is_none_or(|d| sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Craft) };
        let gone = special_forces::removed_this_tick(&e.ctx.borrow(), id);
        if craft && !gone {
            special_forces::queue_flag(&e.ctx, "A1.SetSpecialForcesFlag", id, a[1].boolean())?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("TransferFlag", gap_write(lua, env, "TransferFlag", &["ii"], "flag transfer between ships has no sim seam")?)?;
    // The engine's own spelling. Its one reader, the craft's extra avoidance steering, also needs
    // the `RTS_CFG.h` key `OBSTACLE_AVOIDANCE`, which stock Armada I leaves at 0 (read from the
    // executable, static, and from data), so the call changes nothing there (measured on the
    // original). STA64 does not model that steering: an accepted call, not a gap.
    table.set("ObstacleAvoidence", def(lua, env, "ObstacleAvoidence", &["b"], |_, e, _, a| {
        e.call("ObstacleAvoidence", args_of(a))?;
        Ok(Value::Nil)
    })?)?;
    // `PauseSimulation` / `UnpauseSimulation`: the world and its game clock stand still while the
    // mission goes on (`sta_sim` `script_pause`; measured on the original).
    for (name, on) in [("PauseSimulation", true), ("UnpauseSimulation", false)] {
        table.set(name, def(lua, env, name, &[""], move |_, e, _, _| {
            e.edit(name, sta_sim::command::Edit::ScriptPause(on))?;
            Ok(Value::Nil)
        })?)?;
    }
    table.set("EnableLight", gap_write(lua, env, "EnableLight", &["hb"], "no light switch in the sim seam")?)?;

    // `ReplaceObject(object, odf)` and `RecruitSpecialForces(name, team, out)`
    // return a handle / success: with no seam they return 0 / false.
    table.set("ReplaceObject", def(lua, env, "ReplaceObject", &["hs"], |_, e, _, a| {
        e.unit("ReplaceObject", a[0].id())?;
        e.gap("ReplaceObject", "no object replacement in the sim seam", args_of(a))?;
        Ok(Value::Integer(0))
    })?)?;
    // `RecruitSpecialForces(name, team, out)` (LUA-28), read from the Armada I executable, static:
    // `out` becomes 0, then the first craft of that team and class that is not in production and
    // not yet flagged takes the flag and its handle goes to `out`; false when none qualifies.
    // Lua has no out parameter: the call returns `ok, handle`.
    let recruit_env = env.clone();
    table.set("RecruitSpecialForces", lua.create_function(move |_, args: mlua::MultiValue| {
        let (_, a) = recruit_env.parse("RecruitSpecialForces", &["sii"], &args)?;
        let team = recruit_env.team("RecruitSpecialForces", a[1].int())?;
        let found = special_forces::recruit(&recruit_env.ctx, "A1.RecruitSpecialForces", a[0].text(), |_, u| u.owner == team)?;
        Ok((found.is_some(), found.map_or(0, |id| i64::from(id.0))))
    })?)?;
    // Loading rule and action-script DLLs by name: a converted mission is one
    // Lua file, so nothing is loaded; 0 is the failure status.
    table.set("Load_Rules", def(lua, env, "Load_Rules", &["s"], |_, e, _, a| {
        e.gap("Load_Rules", "converted missions are one Lua file; no rule DLL is loaded", args_of(a))?;
        Ok(Value::Integer(0))
    })?)?;
    table.set("Load_Action_Scripts", def(lua, env, "Load_Action_Scripts", &["s"], |_, e, _, a| {
        e.gap("Load_Action_Scripts", "converted missions are one Lua file; no action script is loaded", args_of(a))?;
        Ok(Value::Integer(0))
    })?)?;
    // Script groups of teams: plain bookkeeping.
    table.set("GroupNew", def(lua, env, "GroupNew", &["s"], |_, e, _, a| {
        let mut st = e.st.borrow_mut();
        st.next_group += 1;
        let id = st.next_group;
        st.groups.insert(id, (a[0].text().to_owned(), Default::default()));
        Ok(Value::Integer(i64::from(id)))
    })?)?;
    table.set("GroupDelete", def(lua, env, "GroupDelete", &["i"], |_, e, _, a| {
        let id = u32::try_from(a[0].int()).unwrap_or(0);
        e.st.borrow_mut().groups.remove(&id).map(|_| Value::Nil).ok_or_else(|| mlua::Error::runtime("A1.GroupDelete: unknown group"))
    })?)?;
    table.set("Add_Team_To_Group", def(lua, env, "Add_Team_To_Group", &["ii"], |_, e, _, a| {
        e.team("Add_Team_To_Group", a[0].int())?;
        let id = u32::try_from(a[1].int()).unwrap_or(0);
        let mut st = e.st.borrow_mut();
        let (_, members) = st.groups.get_mut(&id).ok_or_else(|| mlua::Error::runtime("A1.Add_Team_To_Group: unknown group"))?;
        members.insert(a[0].int());
        Ok(Value::Nil)
    })?)?;
    // Team strength variables: no strength metric in the world view.
    table.set("strength_team_1", no_data(lua, env, "strength_team_1", &[""], "no team strength metric in the world view")?)?;
    table.set("strength_team_2", no_data(lua, env, "strength_team_2", &[""], "no team strength metric in the world view")?)?;
    table.set("hot_float_value", no_data(lua, env, "hot_float_value", &[""], "no team strength metric in the world view")?)?;

    table.set("IsThereARomulanSpyOnShip", def(lua, env, "IsThereARomulanSpyOnShip", &["h"], |_, e, _, a| {
        let unit = e.unit("IsThereARomulanSpyOnShip", a[0].id())?;
        Ok(Value::Boolean(e.ctx.borrow().view.a1_specials.romulan_spies.binary_search(&unit.id).is_ok()))
    })?)?;

    // The sensor's active transwarp exit, or 0 without one (read from the executable, static).
    table.set("GetTranswarpExitWormhole", def(lua, env, "GetTranswarpExitWormhole", &["h"], |_, e, _, a| {
        let id = a[0].id();
        let Some(unit) = e.ordered("GetTranswarpExitWormhole", id)? else { return Ok(Value::Integer(0)); };
        let ctx = e.ctx.borrow();
        if !ctx.def(&unit).is_some_and(|def| def.class.0 == "sensor") { return Ok(Value::Integer(0)); }
        let exits = &ctx.view.a1_specials.transwarp_exits;
        let exit = exits.binary_search_by_key(&id, |row| row.0).ok()
            .and_then(|i| ctx.alive(exits[i].1)).map_or(0, |exit| i64::from(exit.id.0));
        Ok(Value::Integer(exit))
    })?)?;
    table.set("GetNearestTranswarpGate", def(lua, env, "GetNearestTranswarpGate", &["h"], |_, e, _, a| {
        let Some(origin) = e.ordered("GetNearestTranswarpGate", a[0].id())? else { return Ok(Value::Integer(0)) };
        let ctx = e.ctx.borrow();
        let mut nearest = (1e30, 0);
        for gate in &ctx.view.units {
            if gate.id == origin.id || ctx.alive(gate.id).is_none()
                || !ctx.def(gate).is_some_and(|def| def.is_transwarp_gate)
            {
                continue;
            }
            let dx = origin.pos.x.to_f32() - gate.pos.x.to_f32();
            let dz = origin.pos.z.to_f32() - gate.pos.z.to_f32();
            let distance = dx * dx + dz * dz;
            if distance < nearest.0 {
                nearest = (distance, i64::from(gate.id.0));
            }
        }
        Ok(Value::Integer(nearest.1))
    })?)?;

    // Mission flow. `FailMission(seconds, text)` and `SucceedMission(seconds,
    // text)` retain the delay and text for the host's outcome screen and mark
    // the mission finished at once; the delay is not applied here. The stock missions
    // pass the current mission time and a null text (`FailMission(GetTime(), NULL)`,
    // read from data, LUA-17), so the text may be nil.
    table.set("FailMission", def(lua, env, "FailMission", &["fS"], |_, e, _, a| {
        e.call("FailMission", args_of(a))?;
        e.ctx.borrow_mut().finished = true;
        Ok(Value::Nil)
    })?)?;
    table.set("SucceedMission", def(lua, env, "SucceedMission", &["fS"], |_, e, _, a| {
        e.call("SucceedMission", args_of(a))?;
        e.ctx.borrow_mut().finished = true;
        Ok(Value::Nil)
    })?)?;
    // The game clock: it stands still while a script has the world paused (measured).
    table.set("GetTime", def(lua, env, "GetTime", &[""], |_, e, _, _| {
        Ok(Value::Number(e.ctx.borrow().view.clock as f64 / TICK_HZ as f64))
    })?)?;
    Ok(())
}
