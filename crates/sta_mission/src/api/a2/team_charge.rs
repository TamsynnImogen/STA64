//! `TeamKamikaze(team)` of the Armada II `ScriptInterface`: a team's last charge.
//!
//! Rule, from the engine routine the call hands its argument to (read from the executable,
//! static; the Fleet Operations hooks and Roots' executable leave it as it is). For every member
//! of the craft list whose real team is `team` (an exact compare) and that is no planet and not
//! dying:
//!
//! - it becomes special forces and leaves its computer player's planner;
//! - a derelict, a class with `is_starbase`, an evolver, a construction ship, a freighter, a cargo
//!   ship and any craft whose engines or life support are out blow up where they are;
//! - every other craft gets an attack order on the main enemy base of the team's strategic map
//!   (the point `GetMainEnemyBaseLocation(team)` answers). Its weapons are not asked for.
//!
//! A station without `is_starbase` is a craft here like any other: it blows up when its class has
//! no engines.

use mlua::{Lua, MultiValue, Table, Value};
use sta_core::EntityId;
use sta_sim::command::{Edit, Order};
use sta_sim::view::{UnitFlags, UnitView};

use crate::api::{Ctx, Shared, edit_feedback, special_forces, strategic_base};

const NAME: &str = "TeamKamikaze";
const LABEL: &str = "A2.TeamKamikaze";

/// Classes the engine keeps out of an attack by their kind.
fn kept_out(class: &str) -> bool {
    matches!(class, "evolver" | "constructionrig" | "freighter" | "cargo_ship")
}

/// Whether the call blows `craft` up instead of sending it.
fn blows_up(c: &Ctx, craft: &UnitView) -> bool {
    c.def(craft).is_some_and(|def| def.is_starbase || kept_out(&def.class.0)) || sta_ai::skirmish::posture::cannot_go(&c.view, craft)
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let c = ctx.clone();
    table.set(
        NAME,
        lua.create_function(move |_, args: MultiValue| {
            let team = match args.iter().collect::<Vec<_>>().as_slice() {
                [Value::Integer(n)] => *n,
                [Value::Number(n)] if n.fract() == 0.0 => *n as i64,
                _ => return Err(mlua::Error::runtime(format!("A2.{NAME} requires one whole team number"))),
            };
            let (members, at) = {
                let b = c.borrow();
                // A number no seat has is the team of no craft.
                let Some(owner) = u8::try_from(team).ok().and_then(|n| b.player_numbering.decode(n)).filter(|p| p.is_player()) else {
                    return Ok(());
                };
                let members: Vec<(EntityId, bool, bool)> = b
                    .view
                    .units
                    .iter()
                    .filter(|u| u.owner == owner && !u.flags.contains(UnitFlags::DYING) && !special_forces::removed_this_tick(&b, u.id))
                    .filter(|u| super::queries::engine_craft(&b, u) && b.def(u).is_none_or(|d| d.class.0 != "planet"))
                    .map(|u| (u.id, special_forces::can_flag(&b, u) && !special_forces::flagged(&b, u.id), blows_up(&b, u)))
                    .collect();
                (members, strategic_base::main_enemy_base(&b, owner, false))
            };
            for (id, flag, doomed) in members {
                if flag {
                    special_forces::queue_flag(&c, LABEL, id, true)?;
                }
                if doomed {
                    edit_feedback::queue(&mut c.borrow_mut(), LABEL, Edit::Kill(id))?;
                } else if let Some(at) = at {
                    c.borrow_mut().order(id, |units| Order::AttackPoint { units, at });
                }
            }
            Ok(())
        })?,
    )
}

#[cfg(test)]
#[path = "team_charge_tests.rs"]
mod tests;
