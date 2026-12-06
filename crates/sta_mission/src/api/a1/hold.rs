//! Same-tick use of a built object (LUA-17).
//!
//! **Held calls.** Armada I's `BuildObject` returns the new object's handle at
//! once, and stock missions order it in the same breath (`BuildObject` then
//! `SetSpecialForcesFlag`, `PointAt`, `Goto`, `Attack`, `CineractiveShot` on the
//! new handle; read from data, the converted Armada I missions). STA64 builds
//! through the sim's command queue, so the handle is a pending token until the
//! spawn receipt one tick later. As for `A2` (see `a2/dll_objects.rs`), a void
//! order, setter or camera call named in [`HELD`] that is given a still-pending
//! token is held and replayed, in call order, when the host delivers the
//! receipt; a failed spawn drops it. While anything is held, later calls of that list
//! (and cineractive start/end/offset) are held behind it, so the order of the script's
//! calls is kept. Queries still raise until the receipt is in.
//! Argument errors of a held call show in `unsupported()` when it
//! is replayed, not at the call site.

use std::cell::RefCell;
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, Table, Value};

use super::Env;
use crate::api::special_forces;
use crate::api::entity_ref::SpawnStatus;

/// Void calls taking object arguments, held while an object is a pending spawn.
const HELD: &[&str] = &[
    "AI_Attack",
    "AddTransporterEffect",
    "AllowMultipleSpecialWeaponFire",
    "Attack",
    "CineractiveShot",
    "Cloak",
    "CraftCannotDie",
    "Decloak",
    "DestroyCritical",
    "DestroyEngines",
    "DestroyLifeSupport",
    "DestroySensors",
    "DestroyShieldGenerator",
    "DestroyWeapons",
    "DisableEngines",
    "DisableLifeSupport",
    "DisableSensors",
    "DisableShieldGenerator",
    "DisableWeapons",
    "EnableLight",
    "EnableWormholeTravel",
    "Goto",
    "LinkWormHoles",
    "Mine",
    "Patrol",
    "PointAt",
    "RemoveObject",
    "ResetWarpSpeed",
    "SearchAndDestroy",
    "SetCrew",
    "SetImpulseSpeed",
    "SetMaxShields",
    "SetGreenAlert",
    "SetPosition",
    "SetRace",
    "SetRedAlert",
    "SetShieldPercent",
    "SetSpecialForcesFlag",
    "SetWarpSpeed",
    "SetWormholeTeam",
    "SetYellowAlert",
    "Special_Attack",
    "Stop",
    "TransferFlag",
];

/// Gated calls that `A1` takes from the `A2` binding, which gates them itself.
const ALIASED: &[&str] = &["AI_Attack", "Cloak", "Decloak", "ImmediateCloak"];

/// Gated calls whose A1 version is not a per-craft order: `AttackMainEnemyBase(team, bool)` takes a
/// team number first (A2's `AttackMainEnemyBase(craft, bool)` stays gated in the A2 binding).
const A1_UNGATED: &[&str] = &["AttackMainEnemyBase"];

/// Calls that keep their place behind held calls: while anything is held, these are held
/// too, so a later order or the end of a cineractive does not overtake an earlier held call.
const KEEP_ORDER: &[&str] = &["CineractiveStart", "CineractiveEnd", "CineractiveCameraOffset"];

/// What a raw argument is: a pending token, a failed one, or anything else.
#[derive(PartialEq)]
pub(super) enum Tok {
    Pending,
    Failed,
    Other,
}

pub(super) fn token_state(env: &Env, v: &Value) -> Tok {
    tok(env, v)
}

fn tok(env: &Env, v: &Value) -> Tok {
    let Value::Integer(n) = v else { return Tok::Other };
    let Ok(raw) = u32::try_from(*n) else { return Tok::Other };
    if raw < super::TOKEN_BASE {
        return Tok::Other;
    }
    match env.st.borrow().pending.get(&raw).map(|h| h.state.get()) {
        Some(SpawnStatus::Queued | SpawnStatus::Submitted(_)) => Tok::Pending,
        Some(SpawnStatus::Failed) => Tok::Failed,
        _ => Tok::Other,
    }
}

struct Held {
    name: String,
    inner: Function,
    args: Vec<Value>,
}

struct HoldQueue {
    env: Env,
    calls: RefCell<Vec<Held>>,
}

pub(in crate::api) fn replay_spawn_orders(lua: &Lua) {
    let queue = lua.app_data_ref::<Rc<HoldQueue>>().map(|queue| queue.clone());
    if let Some(queue) = queue {
        replay(&queue.env, &queue.calls);
    }
}

fn replay(env: &Env, held: &RefCell<Vec<Held>>) {
    if held.borrow().is_empty() {
        return;
    }
    let all = std::mem::take(&mut *held.borrow_mut());
    let mut waiting = Vec::new();
    for h in all {
        // In call order: once one call still waits, every later one waits behind it.
        if !waiting.is_empty() || h.args.iter().any(|v| tok(env, v) == Tok::Pending) {
            waiting.push(h);
        } else if !h.args.iter().any(|v| tok(env, v) == Tok::Failed)
            && let Err(e) = h.inner.call::<MultiValue>(MultiValue::from_vec(h.args.clone()))
            // A held call on a handle that names nothing does nothing, as the same call made
            // at once does in a converted mission: not a gap.
            && !e.to_string().contains(" is not alive")
        {
            env.ctx.borrow_mut().unsupported(&format!("A1.{}: held until its object was built, then failed: {e}", h.name));
        }
    }
    let mut now = held.borrow_mut();
    waiting.append(&mut now);
    *now = waiting;
}

/// Wrap every function of the `A1` table (after all modules installed it).
pub(super) fn install(lua: &Lua, env: &Env, table: &Table) -> mlua::Result<()> {
    let held = Rc::new(HoldQueue { env: env.clone(), calls: RefCell::default() });
    lua.set_app_data(held.clone());
    let entries: Vec<(String, Function)> = table
        .pairs::<String, Value>()
        .filter_map(Result::ok)
        .filter_map(|(k, v)| match v {
            Value::Function(f) => Some((k, f)),
            _ => None,
        })
        .collect();
    for (name, inner) in entries {
        // Script orders do nothing on a craft without the special-forces flag (LUA-28). Only the
        // calls bound here: the aliased ones (`AI_Attack`, `Cloak`, `Decloak`, `ImmediateCloak`) meet the gate in
        // the `A2` binding they call. The gate sits inside the held-call wrapper, so a held
        // order meets it when it is replayed.
        let inner = match special_forces::GATED.iter().find(|g| **g == name && !ALIASED.contains(g) && !A1_UNGATED.contains(g)) {
            Some(gated) => {
                let resolver = env.clone();
                special_forces::gate(lua, &env.ctx, gated, move |raw| resolver.token(raw).and_then(Result::ok), inner)?
            }
            None => inner,
        };
        let held = held.clone();
        let holds = HELD.contains(&name.as_str());
        let label = name.clone();
        table.set(
            name,
            lua.create_function(move |_, args: MultiValue| {
                let queued = !held.calls.borrow().is_empty();
                let ordered = holds || KEEP_ORDER.contains(&label.as_str());
                if ordered && (queued || (holds && args.iter().any(|v| tok(&held.env, v) == Tok::Pending))) {
                    held.calls.borrow_mut().push(Held { name: label.clone(), inner: inner.clone(), args: args.into_iter().collect() });
                    return Ok(MultiValue::new());
                }
                inner.call::<MultiValue>(args)
            })?,
        )?;
    }
    Ok(())
}
