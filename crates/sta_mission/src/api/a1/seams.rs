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
use crate::api::MissionEnd;
use crate::api::special_forces;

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
    // SetPosition and PointAt (SIM-57): instant, orders kept. PointAt applies yaw in the sim.
    // An absent handle is ignored by both originals. A nebula's handle moves its drawing to the
    // path's first point; its effect stays (#1485; `sta_sim` `regions::state`).
    table.set("SetPosition", def(lua, env, "SetPosition", &["hs"], |lua, e, _, a| {
        let id = a[0].id();
        if let Some(region) = super::regions::index(id) {
            if super::regions::editable(&e.ctx.borrow(), id, region) {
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
        let Some(unit) = e.ordered("PointAt", a[0].id())? else { return Ok(Value::Nil) };
        let to = if ov == 0 {
            let c = e.ctx.borrow();
            let id = a[1].id();
            let Some(t) = c.unit(id) else {
                c.dead_handle("A1", "PointAt", id)?;
                return Ok(Value::Nil);
            };
            c.placed(t.id, t.pos)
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
    table.set("SetSpecialWeaponAttackInterval", def(lua, env, "SetSpecialWeaponAttackInterval", &["if"], |_, e, _, a| {
        use sta_sim::command::{Edit, SpecialWeaponPolicy};
        let name = "SetSpecialWeaponAttackInterval";
        let team = e.team(name, a[0].int())?;
        e.edit(name, Edit::SpecialWeaponPolicy(team, SpecialWeaponPolicy::Interval(sta_core::Fixed::from_f64(a[1].num()))))?;
        Ok(Value::Nil)
    })?)?;
    // Damage and shields.
    // SIM-55: a fraction of the maximum, and the new maximum.
    table.set("SetShieldPercent", def(lua, env, "SetShieldPercent", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        if !a[1].num().is_finite() { return Err(mlua::Error::runtime("A1.SetShieldPercent requires a finite number")); }
        if e.ordered("SetShieldPercent", id)?.is_some() {
            e.edit("SetShieldPercent", sta_sim::command::Edit::ShieldPercent(id, sta_core::Fixed::from_f64(a[1].num())))?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("SetMaxShields", def(lua, env, "SetMaxShields", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        if !a[1].num().is_finite() { return Err(mlua::Error::runtime("A1.SetMaxShields requires a finite number")); }
        if e.ordered("SetMaxShields", id)?.is_some() {
            e.edit("SetMaxShields", sta_sim::command::Edit::MaxShields(id, sta_core::Fixed::from_f64(a[1].num())))?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("AllowMultipleSpecialWeaponFire", def(lua, env, "AllowMultipleSpecialWeaponFire", &["ib"], |_, e, _, a| {
        use sta_sim::command::{Edit, SpecialWeaponPolicy};
        let name = "AllowMultipleSpecialWeaponFire";
        let team = e.team(name, a[0].int())?;
        e.edit(name, Edit::SpecialWeaponPolicy(team, SpecialWeaponPolicy::AllowMultiple(a[1].boolean())))?;
        Ok(Value::Nil)
    })?)?;
    // Objects and flags (the wormhole calls are in `wormholes`).
    // `SetSpecialForcesFlag(craft, on)` (LUA-28): the flag is the sim's `Switches.special_forces`.
    // Read from the Armada I executable, static: a live craft takes the flag, anything else is left
    // alone.
    table.set("SetSpecialForcesFlag", def(lua, env, "SetSpecialForcesFlag", &["hb"], |_, e, _, a| {
        // A craft that is dying, dead or removed this tick does nothing (as for no object).
        let Some(unit) = e.ctx.borrow().alive(a[0].id()).cloned() else { return Ok(Value::Nil) };
        let id = unit.id;
        let craft = special_forces::can_flag(&e.ctx.borrow(), &unit);
        let gone = special_forces::removed_this_tick(&e.ctx.borrow(), id);
        if craft && !gone {
            special_forces::queue_flag(&e.ctx, "A1.SetSpecialForcesFlag", id, a[1].boolean())?;
        }
        Ok(Value::Nil)
    })?)?;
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
    table.set("EnableLight", def(lua, env, "EnableLight", &["Hb"], |_, e, _, a| {
        let light = e.ctx.borrow().label_gaps.scenery_light(a[0].id()).map(str::to_owned);
        if let Some(label) = light {
            e.edit("EnableLight", sta_sim::command::Edit::A1MapLight { label, enabled: a[1].boolean() })?;
        }
        Ok(Value::Nil)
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
        Ok((found.is_some(), recruit_env.handle_value(found)))
    })?)?;
    // Loading rule and action-script DLLs by name: a converted mission is one
    // Lua file, so nothing is loaded; -1 is the original's failure status (read from the
    // executable, static).
    table.set("Load_Rules", def(lua, env, "Load_Rules", &["s"], |_, e, _, a| {
        e.gap("Load_Rules", "converted missions are one Lua file; no rule DLL is loaded", args_of(a))?;
        Ok(Value::Integer(-1))
    })?)?;
    table.set("Load_Action_Scripts", def(lua, env, "Load_Action_Scripts", &["s"], |_, e, _, a| {
        e.gap("Load_Action_Scripts", "converted missions are one Lua file; no action script is loaded", args_of(a))?;
        Ok(Value::Integer(-1))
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
    // Team strength variables, called as functions: the sum now (`a2::team_strength`; the
    // converted missions read the engine variables, recomputed every 20 s).
    for (name, team) in [("strength_team_1", 0), ("strength_team_2", 1)] {
        table.set(name, def(lua, env, name, &[""], move |_, e, _, _| {
            Ok(Value::Number(crate::api::a2::team_strength::sums(&e.ctx.borrow(), true)[team].unwrap_or(0.0)))
        })?)?;
    }
    table.set("hot_float_value", no_data(lua, env, "hot_float_value", &[""], "no team strength metric in the world view")?)?;

    table.set("IsThereARomulanSpyOnShip", def(lua, env, "IsThereARomulanSpyOnShip", &["h"], |_, e, _, a| {
        let unit = e.unit("IsThereARomulanSpyOnShip", a[0].id())?;
        Ok(Value::Boolean(e.ctx.borrow().view.a1_specials.romulan_spies.binary_search(&unit.id).is_ok()))
    })?)?;

    // The sensor's active transwarp exit, or 0 without one (read from the executable, static).
    table.set("GetTranswarpExitWormhole", def(lua, env, "GetTranswarpExitWormhole", &["h"], |_, e, _, a| {
        let id = a[0].id();
        if e.ordered("GetTranswarpExitWormhole", id)?.is_none() { return Ok(Value::Integer(0)); }
        let exit = crate::api::transwarp::exit_wormhole(&e.ctx.borrow(), id);
        Ok(e.handle_value(exit))
    })?)?;
    table.set("GetNearestTranswarpGate", def(lua, env, "GetNearestTranswarpGate", &["h"], |_, e, _, a| {
        let id = a[0].id();
        if e.ordered("GetNearestTranswarpGate", id)?.is_none() { return Ok(Value::Integer(0)) };
        let nearest = crate::api::transwarp::nearest_gate(&e.ctx.borrow(), id);
        Ok(e.handle_value(nearest))
    })?)?;

    // Mission flow: `SucceedMission(time, text)` / `FailMission(time, text)`. The time is the
    // mission time (`GetTime`, the game clock) the end is due at, not a delay: a call records the
    // end, its time and the outcome, over any earlier call, and the mission keeps running; it ends on
    // the first frame its clock is past that time (read from the executable, static). The stock
    // missions pass the current time, so they end on the next frame. The text is retained for the
    // host's outcome screen and may be nil.
    for (name, failed) in [("SucceedMission", false), ("FailMission", true)] {
        table.set(name, def(lua, env, name, &["fS"], move |_, e, _, a| {
            let time = a[0].num();
            e.call(name, args_of(a))?;
            let mut c = e.ctx.borrow_mut();
            let tick = c.view.tick;
            let mut end = MissionEnd::called(c.mission_end.take(), time, failed, None, tick);
            end.on_clock = true;
            c.mission_end = Some(end);
            Ok(Value::Nil)
        })?)?;
    }
    // The game clock: it stands still while a script has the world paused (measured).
    table.set("GetTime", def(lua, env, "GetTime", &[""], |_, e, _, _| {
        Ok(Value::Number(e.ctx.borrow().view.clock as f64 / TICK_HZ as f64))
    })?)?;
    Ok(())
}
