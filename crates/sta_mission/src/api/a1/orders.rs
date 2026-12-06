//! Armada I orders and AI calls. Orders are sent as the unit's owner, like a
//! player's input; calls with no order or AI seam in the simulation are
//! retained as `A1.<Name>` calls and counted (see `seams.rs`).
//!
//! The trailing `int` of `Goto` and `Stop` is validated and ignored: its
//! meaning is not measured.

use mlua::{Lua, Table, Value};
use sta_core::{EntityId, PlayerId};
use sta_sim::command::{CommandKind, Order};

use super::{A, Env, def};

fn send(e: &Env, name: &str, id: EntityId, make: impl FnOnce(Vec<EntityId>) -> Order) -> mlua::Result<()> {
    e.unit(name, id)?;
    if e.ctx.borrow_mut().order(id, make) {
        Ok(())
    } else {
        Err(mlua::Error::runtime(format!("A1.{name}: object {} has no player owner or the order could not be queued", id.0)))
    }
}

/// How long after its last shot a unit counts as in attack mode (not measured).
const ATTACK_MODE_SECONDS: u32 = 3;

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    // `Goto(unit, path, int)` moves along the path's points in order;
    // `Goto(unit, target, int)` moves to the target's position. Measured on the original: a unit
    // that is gone or dying takes no order, nor does a unit sent to a target that is gone; sent to a
    // target that is dying (still in the world) the unit's order ends at once and it stops.
    table.set("Goto", def(lua, env, "Goto", &["hsi", "hhi"], |lua, e, ov, a| {
        let id = a[0].id();
        let Some(unit) = e.ordered("Goto", id)? else { return Ok(Value::Nil) };
        // Check everything before queueing the first leg, so a failure leaves nothing queued.
        if !unit.owner.is_player() {
            return Err(mlua::Error::runtime("A1.Goto: object has no player owner"));
        }
        if ov == 0 {
            // An absent path name: the engine's lookup is null and the call does nothing.
            let Some(points) = e.find_path(lua, "Goto", a[1].text())? else {
                e.note_absent("Goto", a[1].text());
                return Ok(Value::Nil);
            };
            for (n, to) in points.into_iter().enumerate() {
                send(e, "Goto", id, |units| Order::Move { units, to, queue: n > 0, mode: None })?;
            }
        } else {
            let target = a[1].id();
            let dying = e.ctx.borrow().unit(target).is_some_and(|t| t.flags.contains(sta_sim::view::UnitFlags::DYING));
            if dying {
                send(e, "Goto", id, |units| Order::Stop { units })?;
            } else if let Some(target) = e.ordered("Goto", target)? {
                send(e, "Goto", id, |units| Order::Move { units, to: target.pos, queue: false, mode: None })?;
            }
        }
        Ok(Value::Nil)
    })?)?;
    table.set("Stop", def(lua, env, "Stop", &["hi"], |_, e, _, a| {
        send(e, "Stop", a[0].id(), |units| Order::Stop { units })?;
        Ok(Value::Nil)
    })?)?;
    table.set("AttackMainEnemyBase", def(lua, env, "AttackMainEnemyBase", &["Hb"], |_, e, _, a| {
        let id = a[0].id();
        let at = {
            let c = e.ctx.borrow();
            let Some(actor) = c.alive(id).filter(|unit| crate::api::special_forces::is_craft(&c, unit)) else { return Ok(Value::Nil) };
            crate::api::strategic_base::main_enemy_base(&c, actor.owner, true)
        };
        if let Some(at) = at {
            // Read from Armada I, static: the flag selects tactical or direct attack.
            send(e, "AttackMainEnemyBase", id, |units| {
                if a[1].boolean() { Order::TacticalAttackPoint { units, at } } else { Order::AttackPoint { units, at } }
            })?;
        }
        Ok(Value::Nil)
    })?)?;
    // `Attack(unit, target, int)`; the position form is `AttackPoint` (LUA-30). A unit or a target
    // that is gone or dying: the call does nothing (measured on the original).
    table.set("Attack", def(lua, env, "Attack", &["hhi", "hv"], |_, e, ov, a| {
        let id = a[0].id();
        if e.ordered("Attack", id)?.is_none() {
            return Ok(Value::Nil);
        }
        if ov == 0 {
            let Some(target) = e.ordered("Attack", a[1].id())? else { return Ok(Value::Nil) };
            send(e, "Attack", id, |units| Order::Attack { units, target: target.id })?;
        } else {
            let to = match &a[1] {
                A::Vec(v) => *v,
                _ => unreachable!("overload 1 is a Vector"),
            };
            send(e, "Attack", id, |units| Order::AttackPoint { units, at: to })?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("AI_Attack", def(lua, env, "AI_Attack", &["hh", "h", "hv"], |_, e, ov, a| {
        let id = a[0].id();
        let Some(owner) = e.ctx.borrow().alive(id).map(|unit| unit.owner) else { return Ok(Value::Nil) };
        let make = |units| match ov {
            0 => Order::Attack { units, target: a[1].id() },
            1 => Order::AttackAny { units },
            _ => {
                let A::Vec(at) = a[1] else { unreachable!("vector overload") };
                Order::TacticalAttackPoint { units, at }
            }
        };
        if ov == 0 && e.ctx.borrow().alive(a[1].id()).is_none() {
            return Ok(Value::Nil);
        }
        if owner.is_player() {
            send(e, "AI_Attack", id, make)?;
        } else {
            e.ctx.borrow_mut().try_push(PlayerId::SCRIPT, CommandKind::Order(make(vec![id])))
                .map_err(|why| mlua::Error::runtime(format!("A1.AI_Attack: {why}")))?;
        }
        Ok(Value::Nil)
    })?)?;
    table.set("Mine", def(lua, env, "Mine", &["hh"], |_, e, _, a| {
        let Some(actor) = e.ordered("Mine", a[0].id())? else { return Ok(Value::Nil) };
        if !e.ctx.borrow().def(&actor).is_some_and(|d| d.class.0 == "freighter" && d.mines()) {
            return Ok(Value::Nil);
        }
        // Armada I issues MINE without a target when the handle does not resolve.
        let node = e.ordered("Mine", a[1].id())?.map_or(EntityId::NONE, |u| u.id);
        send(e, "Mine", actor.id, |units| Order::Mine { units, node })?;
        Ok(Value::Nil)
    })?)?;
    table.set("Build", def(lua, env, "Build", &["hs"], |_, e, _, a| {
        let odf = a[1].text();
        let key = e
            .ctx
            .borrow()
            .content
            .as_ref()
            .and_then(|db| db.key(super::objects::stem(odf)))
            .ok_or_else(|| mlua::Error::runtime(format!("A1.Build: unknown ODF '{odf}'")))?;
        send(e, "Build", a[0].id(), |builder| Order::Build { builder: builder[0], what: key, at: None })?;
        Ok(Value::Nil)
    })?)?;
    // `StopAllShips(team, odf-or-nil, bool, bool)`: stop every live unit of the
    // team (matching the ODF when one is given); team -1 is every team (read from the executable,
    // static; units no player owns take no orders here). The two bools are not measured.
    table.set("StopAllShips", def(lua, env, "StopAllShips", &["iSbb"], |_, e, _, a| {
        let team = e.team_filter("StopAllShips", a[0].int())?;
        let ids: Vec<EntityId> = {
            let c = e.ctx.borrow();
            c.view
                .units
                .iter()
                .filter(|u| u.owner.is_player() && team.is_none_or(|t| u.owner == t) && c.alive(u.id).is_some())
                .filter(|u| match &a[1] {
                    A::Str(s) if !s.is_empty() => {
                        c.odf_name(u).trim_end_matches(".odf").eq_ignore_ascii_case(s.trim_end_matches(".odf"))
                    }
                    _ => true,
                })
                .map(|u| u.id)
                .collect()
        };
        for id in ids {
            e.ctx.borrow_mut().order(id, |units| Order::Stop { units });
        }
        Ok(Value::Nil)
    })?)?;

    // Queries over order state the view does not carry.
    table.set("InStopMode", no_order_state(lua, env, "InStopMode")?)?;
    table.set("OutOfSpecialAttackMode", no_order_state(lua, env, "OutOfSpecialAttackMode")?)?;
    // `InQueue(unit)`: the craft stands in a queue (queue stage above zero; read from the
    // executable, static), which flying under orders never sets (measured). For a wormhole the
    // stage lasts from joining the gate's entry queue to the end of the exit flight (measured):
    // the sim's transit row. The original's yard-launch and dock queues have no state here.
    table.set("InQueue", def(lua, env, "InQueue", &["h"], |_, e, _, a| {
        let id = e.unit("InQueue", a[0].id())?.id;
        Ok(Value::Boolean(e.ctx.borrow().view.transit(id).is_some()))
    })?)?;
    // `InAttackMode(unit)`: the unit fired a weapon within the last
    // `ATTACK_MODE_SECONDS` of game clock (stock missions ask it before ordering an idle patrol to engage).
    table.set("InAttackMode", def(lua, env, "InAttackMode", &["h"], |_, e, _, a| {
        let id = e.unit("InAttackMode", a[0].id())?.id;
        let c = e.ctx.borrow();
        let within = u64::from(ATTACK_MODE_SECONDS * sta_core::TICK_HZ);
        Ok(Value::Boolean(c.last_fired.get(&id).is_some_and(|t| c.view.clock.saturating_sub(*t) <= within)))
    })?)?;
    // Ally attack counters (LUA-32): the sim's `[team][byTeam]` order counts.
    table.set("GetAllyShipAttacks", def(lua, env, "GetAllyShipAttacks", &["ii"], |_, e, _, a| {
        Ok(Value::Integer(crate::api::alert::ally_attacks(&e.ctx.borrow(), a[0].int(), a[1].int(), false)))
    })?)?;
    table.set("GetAllyStationAttacks", def(lua, env, "GetAllyStationAttacks", &["ii"], |_, e, _, a| {
        Ok(Value::Integer(crate::api::alert::ally_attacks(&e.ctx.borrow(), a[0].int(), a[1].int(), true)))
    })?)?;
    Ok(())
}

fn no_order_state(lua: &Lua, env: &Env, name: &'static str) -> mlua::Result<mlua::Function> {
    def(lua, env, name, &["h"], move |_, e, _, a| {
        e.unit(name, a[0].id())?;
        Err(e.no_data(name, "the world view carries no order state"))
    })
}
