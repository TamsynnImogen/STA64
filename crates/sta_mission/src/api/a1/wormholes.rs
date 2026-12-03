//! #1480: Armada I wormhole links: `LinkWormHoles(a, b)`, `SetWormholeTeam(gate, team)` and
//! `EnableWormholeTravel(team, on)`, each an `Edit::Wormhole` the sim applies (rules in
//! `sta_sim::wormholes::links`).
//!
//! Arguments as the exports take them (read from the executable, static): two gate handles;
//! a gate handle and a team, where -1 is any team; a team and a bool (the first argument is a
//! team number, not a handle). A dead handle raises, as everywhere in A1. A live object that is
//! not a gate is accepted here and the sim rejects the edit, doing nothing, as the original does
//! nothing for it.

use mlua::{Lua, Table, Value};
use sta_sim::command::{Edit, WormholeEdit};

use super::{Env, def};

pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    table.set("LinkWormHoles", def(lua, env, "LinkWormHoles", &["hh"], |_, e, _, a| {
        let (gate, partner) = (a[0].id(), a[1].id());
        e.unit("LinkWormHoles", gate)?;
        e.unit("LinkWormHoles", partner)?;
        e.edit("LinkWormHoles", Edit::Wormhole(WormholeEdit::Link(gate, partner)))?;
        Ok(Value::Nil)
    })?)?;
    table.set("SetWormholeTeam", def(lua, env, "SetWormholeTeam", &["hi"], |_, e, _, a| {
        let gate = a[0].id();
        e.unit("SetWormholeTeam", gate)?;
        let team = e.team_filter("SetWormholeTeam", a[1].int())?;
        e.edit("SetWormholeTeam", Edit::Wormhole(WormholeEdit::Team(gate, team)))?;
        Ok(Value::Nil)
    })?)?;
    table.set("EnableWormholeTravel", def(lua, env, "EnableWormholeTravel", &["ib"], |_, e, _, a| {
        let team = e.team("EnableWormholeTravel", a[0].int())?;
        e.edit("EnableWormholeTravel", Edit::Wormhole(WormholeEdit::Travel(team, a[1].boolean())))?;
        Ok(Value::Nil)
    })?)?;
    Ok(())
}
