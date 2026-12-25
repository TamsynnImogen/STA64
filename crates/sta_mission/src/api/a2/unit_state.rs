//! Armada II state queries no stock mission calls (#2028, B7a): subsystem states, relations,
//! special flags, command modes, AI switches, shields, energy, cargo, race, combat speed and the
//! team resource maxima. Mods may call them.
//!
//! Rules (read from the executable, static; the Fleet Operations 3.2.7, Evolution and Roots
//! bodies are the stock ones; nothing measured in game). The shared ones (subsystems,
//! relations, AI, flags) are in `api::state_queries`. Per call:
//!
//! - A *craft* call takes a live craft or station (dying or gone fails); an *object* call any
//!   live object. On failure: `GetShieldPercent` / `GetRealShieldPercent` -33,
//!   `GetSpecialEnergy` / `GetDilithiumOnFreighter` -1, `GetCombatSpeed` 0, `GetCurrentCommand`
//!   0, `GetRace` nil, every boolean false. `OutOfSpecialAttackMode` is false for a dead unit too.
//! - `GetShieldPercent` is a fraction, 0..1 (0 for a craft with no shields), whatever the name.
//! - `GetRealShieldPercent` is the same fraction. The original answers the raw shield points it
//!   recorded while a shield-disabling effect holds the shields at zero; STA64 has no such record
//!   (a deviation, docs/todo).
//! - `GetSpecialEnergy` is the raw special energy, not a fraction (0 without a special-energy row).
//! - `GetDilithiumOnFreighter`: -1 for anything but a freighter, else the dilithium it carries.
//! - `IsThereARomulanSpyOnShip` is true for any line-of-sight effect on the unit: a spy, and a
//!   clairvoyance target as well.
//! - `InQueue`: in a wormhole gate's queue or transit. `InAttackMode`, `InStopMode`,
//!   `OutOfSpecialAttackMode` and `GetCurrentCommand` read the unit's process state.
//!   `GetCurrentCommand` answers the engine's command numbers: 3 stop (also an idle unit),
//!   4 go, 6 attack, 7 special attack, 31 wormhole; the other commands are not told apart here
//!   (they answer 4; docs/todo). A unit without a behaviour controller, or with the mine
//!   controller (Armada II family), never takes up a command, so it is in no mode (the sim lists
//!   none) and `GetCurrentCommand` answers 0, the none it was created with (#2400).
//! - `IsValid(h)` is `h ~= 0`: no lookup, so a destroyed object's handle is valid.
//! - `GetRace` is the race name now in force (`SetRace` changes it).
//! - `GetCombatSpeed` is the class's combat speed (the team's engine upgrade is not applied
//!   here; docs/todo).
//! - `GetMaxDilithium`, `GetMaxMetal`, `GetMaxLatinum` ignore their team and answer the
//!   `RTS_CFG.h` maximum, truncated; content without the key raises.
//! - `GetBiomatter(team)` is the team's biomatter, truncated; the neutral team answers 0.
//! - `AllCapitalShipsDestroyed(team)` is `CountCapitalShips(team) == 0`.
//! - `IsAITeam` / `IsEnabled` take any integer: a number no seat has is not an AI team.

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, Fixed, PlayerId};
use sta_sim::orders::A1OrderMode;
use sta_sim::view::UnitView;

use super::conditions::{arity, handle, int, query, team};
use crate::api::state_queries::{self, live_craft};
use crate::api::{ABSENT_AMOUNT, ABSENT_SHIELD_PERCENT, Ctx, Shared};

/// Shield points now over maximum across the facings, 0..1; 0 for a craft without shields.
pub(in crate::api) fn shield_fraction(unit: &UnitView) -> f64 {
    let (now, max) = unit
        .shields
        .iter()
        .fold((0.0, 0.0), |(n, m), s| (n + f64::from(s[0].to_f32()), m + f64::from(s[1].to_f32())));
    if max >= 0.01 { now / max } else { 0.0 }
}

/// The dilithium a live freighter carries; `None` for anything else.
pub(in crate::api) fn freighter_dilithium(c: &Ctx, id: EntityId) -> Option<f64> {
    c.alive(id).and_then(|unit| c.def(unit)).filter(|def| def.class.0 == "freighter")?;
    Some(c.view.mission_cargo.hold(id).filter(|hold| hold.resource == Some(0)).map_or(0.0, |hold| f64::from(hold.amount.to_f32())))
}

/// The unit's process mode, read by the mode queries of both games.
pub(in crate::api) fn order_mode(c: &Ctx, id: EntityId) -> Option<A1OrderMode> {
    let modes = &c.view.attrs.a1_order_modes;
    modes.binary_search_by_key(&id, |row| row.0).ok().map(|i| modes[i].1)
}

/// Rule: the engine's "no command" number, the current command of an object that never takes up
/// one (read from the executable, static).
const NO_COMMAND: i64 = 0;

/// Whether the unit takes up the commands it is given (`sta_sim::controller::takes_up_commands`).
fn takes_up_commands(c: &Ctx, u: &UnitView) -> bool {
    c.content.as_deref().zip(c.def(u)).is_none_or(|(db, def)| sta_sim::controller::takes_up_commands(db, def))
}

/// A craft query: `f` on the live craft or station, else `absent` (noted as a dead-handle answer).
fn craft<R: mlua::IntoLua + Clone + 'static>(
    lua: &Lua,
    ctx: &Shared,
    name: &'static str,
    absent: R,
    f: impl Fn(&Ctx, &UnitView) -> R + 'static,
) -> mlua::Result<Function> {
    query(lua, ctx, name, 1, move |c, a| {
        let id = handle(name, a, 0)?;
        match live_craft(c, id) {
            Some(u) => Ok(f(c, u)),
            None => {
                c.dead_handle("A2", name, id)?;
                Ok(absent.clone())
            }
        }
    })
}

fn relation_team(c: &Ctx, name: &str, args: &MultiValue, i: usize) -> mlua::Result<PlayerId> {
    team(c, name, int(name, args, i)?)
}

fn ai_query(lua: &Lua, ctx: &Shared, name: &'static str, enabled: bool) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        arity(name, &args, 1)?;
        let number = int(name, &args, 0)?;
        let mut c = c.borrow_mut();
        let Some(seat) = crate::api::ai_switch::seat(&c, number) else { return Ok(false) };
        match state_queries::ai_state(&c, seat) {
            Some((ai, on)) => Ok(if enabled { on } else { ai }),
            None => {
                c.unsupported(&format!("A2.{name}: the host attached no AI hub"));
                Ok(false)
            }
        }
    })
}

/// `GetMax<resource>(team)`: the header's maximum, the team ignored.
fn resource_max(lua: &Lua, ctx: &Shared, name: &'static str, pick: fn(sta_content::TeamCaps) -> Option<i64>) -> mlua::Result<Function> {
    let c = ctx.clone();
    lua.create_function(move |_, args: MultiValue| {
        arity(name, &args, 1)?;
        int(name, &args, 0)?;
        let mut c = c.borrow_mut();
        match c.content.as_deref().and_then(|db| pick(db.rules().team_caps())) {
            Some(max) => Ok(max),
            None => {
                c.unsupported(&format!("A2.{name}: the content's RTS_CFG.h has no maximum"));
                Err(mlua::Error::runtime(format!("A2.{name} is not available: the content's RTS_CFG.h has no maximum")))
            }
        }
    })
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    for (name, n, verb) in state_queries::SYSTEM_CALLS {
        table.set(name, craft(lua, ctx, name, false, move |c, u| state_queries::system_state(c, u, n, verb))?)?;
    }
    for (name, confirmed, want) in state_queries::RELATION_CALLS {
        table.set(name, query(lua, ctx, name, 2, move |c, a| {
            let (from, to) = (relation_team(c, name, a, 0)?, relation_team(c, name, a, 1)?);
            Ok(state_queries::relation_is(c, from, to, confirmed, want))
        })?)?;
    }

    table.set("IsAITeam", ai_query(lua, ctx, "IsAITeam", false)?)?;
    table.set("IsEnabled", ai_query(lua, ctx, "IsEnabled", true)?)?;
    let count_capital: Function = table.get("CountCapitalShips")?;
    table.set("AllCapitalShipsDestroyed", lua.create_function(move |_, args: MultiValue| {
        arity("AllCapitalShipsDestroyed", &args, 1)?;
        let n: i64 = count_capital.call(args).map_err(|e| mlua::Error::runtime(e.to_string().replace("CountCapitalShips", "AllCapitalShipsDestroyed")))?;
        Ok(n == 0)
    })?)?;

    // Script flags: the carrier, its teams and its race; -1 / 0 / false without one.
    table.set("GetLocationOfFlag", query(lua, ctx, "GetLocationOfFlag", 1, |c, a| {
        Ok(i64::from(state_queries::flag_carrier(c, int("GetLocationOfFlag", a, 0)?).map_or(0, |id| id.0)))
    })?)?;
    for (name, perceived) in [("GetRealTeamOfFlag", false), ("GetPercievedTeamOfFlag", true)] {
        table.set(name, query(lua, ctx, name, 1, move |c, a| {
            let team = state_queries::flag_carrier(c, int(name, a, 0)?)
                .and_then(|id| if perceived { c.view.perceived_owner(id) } else { c.unit(id).map(|u| u.owner) })
                .and_then(|owner| c.player_numbering.encode(owner));
            Ok(team.map_or(-1, i64::from))
        })?)?;
    }
    table.set("IsRaceOfFlag", query(lua, ctx, "IsRaceOfFlag", 2, |c, a| {
        let flag = int("IsRaceOfFlag", a, 0)?;
        let Value::String(wanted) = &a[1] else {
            return Err(mlua::Error::runtime("A2.IsRaceOfFlag argument 2 must be a string"));
        };
        let wanted = wanted.to_str()?;
        Ok(state_queries::flag_carrier(c, flag).and_then(|id| c.unit(id)).and_then(|u| state_queries::race(c, u)) == Some(&*wanted))
    })?)?;
    table.set("ObjectHasFlag", query(lua, ctx, "ObjectHasFlag", 1, |c, a| {
        let id = handle("ObjectHasFlag", a, 0)?;
        if c.alive(id).is_none() {
            c.dead_handle("A2", "ObjectHasFlag", id)?;
            return Ok(false);
        }
        Ok(state_queries::has_flag(c, id))
    })?)?;

    table.set("GetShieldPercent", craft(lua, ctx, "GetShieldPercent", ABSENT_SHIELD_PERCENT, |_, u| shield_fraction(u))?)?;
    table.set("GetRealShieldPercent", craft(lua, ctx, "GetRealShieldPercent", ABSENT_SHIELD_PERCENT, |_, u| shield_fraction(u))?)?;
    table.set("GetSpecialEnergy", craft(lua, ctx, "GetSpecialEnergy", ABSENT_AMOUNT, |_, u| u.energy.map_or(0.0, |[now, _]| f64::from(now.to_f32())))?)?;
    table.set("GetDilithiumOnFreighter", craft(lua, ctx, "GetDilithiumOnFreighter", ABSENT_AMOUNT, |c, u| freighter_dilithium(c, u.id).unwrap_or(ABSENT_AMOUNT))?)?;
    table.set("IsThereARomulanSpyOnShip", craft(lua, ctx, "IsThereARomulanSpyOnShip", false, |c, u| c.view.a1_specials.line_of_sight.binary_search(&u.id).is_ok())?)?;
    table.set("GetCombatSpeed", craft(lua, ctx, "GetCombatSpeed", 0.0, |c, u| c.def(u).map_or(0.0, |d| f64::from(d.movement.combat_speed.to_f32())))?)?;

    table.set("InQueue", craft(lua, ctx, "InQueue", false, |c, u| c.view.transit(u.id).is_some() || c.view.in_dock_queue(u.id))?)?;
    table.set("InAttackMode", craft(lua, ctx, "InAttackMode", false, |c, u| {
        matches!(order_mode(c, u.id), Some(A1OrderMode::Attack | A1OrderMode::TacticalAttack))
    })?)?;
    table.set("InStopMode", craft(lua, ctx, "InStopMode", false, |c, u| order_mode(c, u.id) == Some(A1OrderMode::Stop))?)?;
    table.set("OutOfSpecialAttackMode", craft(lua, ctx, "OutOfSpecialAttackMode", false, |c, u| {
        order_mode(c, u.id).is_some_and(|m| m != A1OrderMode::SpecialAttack)
    })?)?;
    table.set("GetCurrentCommand", craft(lua, ctx, "GetCurrentCommand", 0i64, |c, u| match order_mode(c, u.id) {
        None if !takes_up_commands(c, u) => NO_COMMAND,
        Some(A1OrderMode::Stop) => 3,
        Some(A1OrderMode::Attack | A1OrderMode::TacticalAttack) => 6,
        Some(A1OrderMode::SpecialAttack) => 7,
        _ if c.view.transit(u.id).is_some() => 31,
        _ => 4,
    })?)?;

    table.set("IsValid", lua.create_function(|_, args: MultiValue| {
        arity("IsValid", &args, 1)?;
        Ok(int("IsValid", &args, 0)? != 0)
    })?)?;
    table.set("GetRace", query(lua, ctx, "GetRace", 1, |c, a| {
        let id = handle("GetRace", a, 0)?;
        let Some(u) = c.alive(id) else {
            c.dead_handle("A2", "GetRace", id)?;
            return Ok(None);
        };
        Ok(state_queries::race(c, u).map(str::to_owned))
    })?)?;

    table.set("GetMaxDilithium", resource_max(lua, ctx, "GetMaxDilithium", |caps| caps.dilithium)?)?;
    table.set("GetMaxMetal", resource_max(lua, ctx, "GetMaxMetal", |caps| caps.metal)?)?;
    table.set("GetMaxLatinum", resource_max(lua, ctx, "GetMaxLatinum", |caps| caps.latinum)?)?;
    table.set("GetBiomatter", query(lua, ctx, "GetBiomatter", 1, |c, a| {
        let p = team(c, "GetBiomatter", int("GetBiomatter", a, 0)?)?;
        if !p.is_player() {
            return Ok(0);
        }
        let view = c.view.player(p).ok_or_else(|| mlua::Error::runtime("A2.GetBiomatter: the view has no such team"))?;
        let stock = view.resources.get(3).copied().unwrap_or(Fixed::ZERO);
        // Truncated toward zero, as the engine's float-to-int conversion.
        Ok(stock.to_bits() / (1i64 << 32))
    })?)?;
    Ok(())
}

#[cfg(test)]
#[path = "unit_state/tests.rs"]
mod tests;
