//! DLL-named order, AI and team calls of the Armada II `ScriptInterface`
//! (LUA-05): `Goto Stop Attack AI_Attack Mine SetImpulseSpeed ...` (`BuildObject` lives in `dll_objects`).
//!
//! Rules, each from the executable's own `ScriptInterfaceImp` bodies (read from
//! the executable, static) unless marked otherwise:
//!
//! - A call whose unit handle is absent or dying does nothing (the engine
//!   looks the handle up and returns). Here too: no command, no error. The
//!   exception is a `BuildObject` handle that is still pending or whose spawn
//!   failed (the engine would have a real object, or 0): that raises and is
//!   counted, so a script that orders a unit in the tick it built it is seen. An
//!   argument of the wrong shape is a Lua error before anything is queued.
//! - `Goto` is the engine's GO command (GO_WARP when the bool is true) with a
//!   path or an object; the trailing `int` is never read. `Stop`, `Attack`,
//!   `AI_Attack(unit, object)` are STOP / ATTACK orders; the extra `int` of
//!   `Stop` and `Attack` is never read. `Mine` is MINE with an object, or
//!   without a target when the object is absent (nearest node, see `spawn.rs`).
//!   They are sent as the unit's owner like a player's input; a unit with no player owner is
//!   ordered as the script seat (LUA-36).
//! - `SetImpulseSpeed` / `ResetImpulseSpeed` set and lift the unit's impulse
//!   speed, `SetRedAlert` / `SetYellowAlert` / `SetGreenAlert` set its alert status
//!   (red 0, yellow 1, green 2) and `IsRedAlert` / `IsYellowAlert` / `IsGreenAlert` read it
//!   (LUA-32; the sim gates fire and idle assist on it, see `sta_sim::alert`):
//!   typed SCRIPT edits (`Edit::MaxSpeed`, `Edit::Alert`) whose rejection by the sim
//!   is reported and counted (`edit_feedback`). `GetAllyShipAttacks` / `GetAllyStationAttacks`
//!   read the sim's ally attack counters; `UnderAttack` the last enemy hit (`conditions`).
//! - `GetNearestEnemy(unit, r)`: nearest live unit whose owner is an enemy of
//!   the unit's owner, inside the square of half side `r` around the unit,
//!   measured in the XZ plane, and whose owner can see the unit; 0 when none.
//!   Not measured: the engine's grid rounding of the square, tie order, and
//!   whether its `isEnemy` is exactly the view's `Relation::Enemy`.
//! - Paths come from `A2.paths[name]`, the table the host fills from the map
//!   (points 1-based, `{x=,y=,z=}`), as for `GetDistance`.
//!
//! Calls with no sim seam or no data raise a Lua error and add
//! `A2.<Name>: <why>` to `unsupported()`; they never return a guessed value.
//! That list is this package's missing-seam report (README.md).
//!
//! Evidence grades are `read from the executable, static` unless a line says
//! `not measured`. Argument constants of the stock scripts: measured with the
//! inventory's call decoder; findings are kept outside the repository.

use std::collections::BTreeMap;

use mlua::{Function, Lua, MultiValue, Table, Value};
use sta_core::{EntityId, Fixed, PlayerId, Vec3};
use sta_sim::command::{AlertState, CommandKind, Edit, Order, TradeAction, TradeResource};
use sta_sim::view::{Relation, UnitView};

use super::dll_objects;
use crate::api::search::stem;
use crate::api::{Shared, edit_feedback, pos_f64, to_vec3, vector};

/// The sim's cap on a script's turn rate, in radians per second.
const MAX_OMEGA: f64 = sta_sim::command::MAX_SCRIPT_OMEGA as f64;
/// `AiCommand` values (read from the executable) the `SetCommand*VO` calls use.
use crate::api::engine_command::cmd::{
    ATTACK as CMD_ATTACK, BUILD as CMD_BUILD, END_TRADE as CMD_TRADE_DESTINATION, GIVE_RESOURCE as CMD_TRADE_LOAD,
    GO_WARP as CMD_GO_WARP, GO_WARP_SINGLE as CMD_GO_WARP_SINGLE, GUARD as CMD_GUARD, LAST as CMD_LAST,
    MINE as CMD_MINE, START_TRADE as CMD_TRADE_SOURCE,
};
use crate::api::engine_command::Untargeted;

#[derive(Clone)]
pub(super) struct Env {
    pub(super) ctx: Shared,
}

/// One validated argument.
pub(super) enum P {
    Handle(EntityId),
    Int(i64),
    Num(f64),
    Bool(bool),
    Str(String),
    Vec((f64, f64, f64)),
}

impl P {
    pub(super) fn id(&self) -> EntityId {
        match self {
            P::Handle(id) => *id,
            _ => EntityId::NONE,
        }
    }
    pub(super) fn int(&self) -> i64 {
        match self {
            P::Int(n) => *n,
            _ => 0,
        }
    }
    fn num(&self) -> f64 {
        match self {
            P::Num(n) => *n,
            P::Int(n) => *n as f64,
            _ => 0.0,
        }
    }
    pub(super) fn boolean(&self) -> bool {
        matches!(self, P::Bool(true))
    }
    fn text(&self) -> &str {
        match self {
            P::Str(s) => s,
            _ => "",
        }
    }
    pub(super) fn vec(&self) -> (f64, f64, f64) {
        match self {
            P::Vec(v) => *v,
            _ => (0.0, 0.0, 0.0),
        }
    }
}

fn whole(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(n) => Some(*n),
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 => Some(*n as i64),
        _ => None,
    }
}

fn finite(v: &Value) -> Option<f64> {
    match v {
        Value::Integer(n) => Some(*n as f64),
        Value::Number(n) if n.is_finite() => Some(*n),
        _ => None,
    }
}

fn bad(name: &str, index: usize, want: &str) -> mlua::Error {
    mlua::Error::runtime(format!("A2.{name} argument {} must be {want}", index + 1))
}

fn parse_one(name: &str, index: usize, kind: char, v: &Value) -> mlua::Result<P> {
    match kind {
        'h' => whole(v)
            .and_then(|n| u32::try_from(n).ok())
            .map(|n| P::Handle(EntityId(n)))
            .ok_or_else(|| bad(name, index, "an unsigned integer handle")),
        'i' => whole(v)
            .filter(|n| i32::try_from(*n).is_ok())
            .map(P::Int)
            .ok_or_else(|| bad(name, index, "a signed 32-bit integer")),
        'f' => finite(v).map(P::Num).ok_or_else(|| bad(name, index, "a finite number")),
        'b' => match v {
            Value::Boolean(b) => Ok(P::Bool(*b)),
            _ => Err(bad(name, index, "a boolean")),
        },
        's' => match v {
            Value::String(s) => {
                let s = s.to_str().map_err(|_| bad(name, index, "a UTF-8 string"))?;
                if s.contains('\0') {
                    return Err(bad(name, index, "a string without NUL"));
                }
                Ok(P::Str(s.to_owned()))
            }
            _ => Err(bad(name, index, "a string")),
        },
        'v' => match v {
            Value::Table(t) => {
                let get = |k: &str| t.raw_get::<Value>(k).ok().and_then(|v| finite(&v));
                match (get("x"), get("y"), get("z")) {
                    (Some(x), Some(y), Some(z)) => Ok(P::Vec((x, y, z))),
                    _ => Err(bad(name, index, "a Vector with finite x, y and z")),
                }
            }
            _ => Err(bad(name, index, "a Vector")),
        },
        other => unreachable!("argument kind {other}"),
    }
}

/// Parse `args` against the first overload (a string of kind letters) that accepts them.
fn parse(name: &str, specs: &[&str], args: &MultiValue) -> mlua::Result<(usize, Vec<P>)> {
    let mut first_error = None;
    for (n, spec) in specs.iter().enumerate() {
        if spec.len() != args.len() {
            continue;
        }
        let parsed: mlua::Result<Vec<P>> =
            spec.chars().zip(args.iter()).enumerate().map(|(i, (k, v))| parse_one(name, i, k, v)).collect();
        match parsed {
            Ok(values) => return Ok((n, values)),
            Err(e) => first_error = first_error.or(Some(e)),
        }
    }
    Err(first_error.unwrap_or_else(|| {
        let shapes: Vec<String> = specs.iter().map(|s| s.len().to_string()).collect();
        mlua::Error::runtime(format!("A2.{name} requires exactly {} argument(s)", shapes.join(" or ")))
    }))
}

impl Env {
    /// A call with no sim seam or data: counted, and an error.
    fn gap(&self, name: &str, why: &str) -> mlua::Error {
        self.ctx.borrow_mut().unsupported(&format!("A2.{name}: {why}"));
        mlua::Error::runtime(format!("A2.{name} is not available: {why}"))
    }

    /// The live unit, or `None` when the handle is absent or dying.
    pub(super) fn alive(&self, id: EntityId) -> Option<UnitView> {
        self.ctx.borrow().alive(id).cloned()
    }

    /// [`Self::alive`] for a craft only (the engine's ship-bit guard).
    fn alive_craft(&self, id: EntityId) -> Option<UnitView> {
        let c = self.ctx.borrow();
        let unit = c.alive(id)?;
        let craft = c.def(unit).is_some_and(|d| sta_sim::world::EntityKind::of_def(d) == sta_sim::world::EntityKind::Craft);
        craft.then(|| unit.clone())
    }

    /// Send an order as the unit's owner. A unit with no player owner (neutral) is ordered as the
    /// script seat: the original's script calls test no owner (LUA-36). A handle that is not alive
    /// takes the same branch; every caller has checked `alive` first, and the sim ignores an
    /// order to a unit that is gone.
    pub(super) fn order(&self, name: &str, id: EntityId, make: impl FnOnce(Vec<EntityId>) -> Order) -> mlua::Result<()> {
        if !self.ctx.borrow().alive(id).is_some_and(|u| u.owner.is_player()) {
            return self.script_order(name, make(vec![id]));
        }
        if self.ctx.borrow_mut().order(id, make) {
            Ok(())
        } else {
            Err(mlua::Error::runtime(format!(
                "A2.{name}: the order for object {} could not be queued",
                id.0
            )))
        }
    }

    /// Queue `order` as the script seat (the sim then applies the mission-only gates).
    pub(super) fn script_order(&self, name: &str, order: Order) -> mlua::Result<()> {
        match self.ctx.borrow_mut().try_push(PlayerId::SCRIPT, CommandKind::Order(order)) {
            Ok(_) => Ok(()),
            Err(why) => Err(mlua::Error::runtime(format!("A2.{name}: {why}"))),
        }
    }

    fn team(&self, name: &str, number: i64) -> mlua::Result<PlayerId> {
        let c = self.ctx.borrow();
        u8::try_from(number)
            .ok()
            .and_then(|n| c.player_numbering.decode(n))
            .filter(|p| p.is_player() || *p == sta_sim::world::NEUTRAL)
            .ok_or_else(|| mlua::Error::runtime(format!("A2.{name} requires a valid team number")))
    }

    /// The uncounted note for a no-op lookup of a path the map lacks.
    fn note_absent(&self, name: &str, path: &str) {
        self.ctx.borrow_mut().note_absent_path(format!("absent path '{path}' (A2.{name})"));
    }

    /// The points of `A2.paths[path]`; `None` when the map has no path of that
    /// name (LUA-18). The engine's lookup returns null and `Goto`, `Patrol` and
    /// `PointAt` do nothing; stock scripts name such paths. A path of no points
    /// is still a gap.
    fn find_path(&self, lua: &Lua, name: &str, path: &str) -> mlua::Result<Option<Vec<Vec3>>> {
        let missing = |why: String| self.gap(name, &why);
        let a2: Table = lua.globals().raw_get("A2")?;
        let Value::Table(paths) = a2.raw_get::<Value>("paths")? else {
            return Err(missing("A2.paths is missing".into()));
        };
        let Some(points) = dll_objects::lookup_path(&paths, path)? else { return Ok(None) };
        let mut out = Vec::new();
        for entry in points.sequence_values::<Table>() {
            let p = entry?;
            let get = |k: &str| p.raw_get::<f64>(k).ok().filter(|v| v.is_finite());
            match (get("x"), get("y"), get("z")) {
                (Some(x), Some(y), Some(z)) => out.push(to_vec3(x, y, z)),
                _ => return Err(missing(format!("path '{path}' has a malformed point"))),
            }
        }
        if out.is_empty() {
            return Err(missing(format!("path '{path}' has no points")));
        }
        Ok(Some(out))
    }
}

/// Bind one DLL-named function.
pub(super) fn def(
    lua: &Lua,
    env: &Env,
    name: &'static str,
    specs: &'static [&'static str],
    f: impl Fn(&Lua, &Env, usize, &[P]) -> mlua::Result<Value> + 'static,
) -> mlua::Result<Function> {
    let env = env.clone();
    lua.create_function(move |lua, args: MultiValue| {
        let (overload, values) = parse(name, specs, &args)?;
        // A `BuildObject` token that is still pending or whose spawn failed
        // names no live object yet, unlike an absent real handle (a silent
        // no-op): the script has to wait a tick, so raise and count.
        for v in &values {
            if let P::Handle(id) = v
                && let Some(why) = dll_objects::token_problem(lua, id.0)
            {
                if name == "GetImpulseSpeed" && dll_objects::pending_spawn(lua, id.0).is_some() {
                    continue;
                }
                env.ctx.borrow_mut().unsupported(&format!("A2.{name}: {why}"));
                return Err(mlua::Error::runtime(format!("A2.{name}: {why} (handle {})", id.0)));
            }
        }
        f(lua, &env, overload, &values)
    })
}

pub(super) fn nothing() -> mlua::Result<Value> {
    Ok(Value::Nil)
}

/// `Goto` and `Order::Move`: along the path's points in order, or to the object.
fn goto(lua: &Lua, env: &Env, overload: usize, a: &[P]) -> mlua::Result<Value> {
    let Some(unit) = env.alive(a[0].id()) else { return nothing() };
    let dest = if overload == 0 {
        None
    } else {
        // The engine ignores an absent or dying destination object too.
        let Some(target) = env.alive(a[1].id()) else { return nothing() };
        Some(target.pos)
    };
    let points = match dest {
        Some(p) => vec![p],
        // An absent path name: the engine's lookup is null and nothing happens.
        None => match env.find_path(lua, "Goto", a[1].text())? {
            Some(points) => points,
            None => {
                env.note_absent("Goto", a[1].text());
                return nothing();
            }
        },
    };
    let warp = a[2].boolean();
    for (n, to) in points.into_iter().enumerate() {
        // GO_WARP asks for warp on its first leg (SIM-56); the rest are plain legs.
        if warp && n == 0 {
            env.order("Goto", unit.id, |units| Order::MoveWarp { units, to, queue: false, mode: None })?;
        } else {
            env.order("Goto", unit.id, |units| Order::Move { units, to, queue: n > 0, mode: None })?;
        }
    }
    nothing()
}

/// `Attack(unit, object)` and `AI_Attack(unit, object)`: ATTACK with a target.
fn attack(env: &Env, name: &str, unit: EntityId, target: EntityId) -> mlua::Result<Value> {
    let (Some(unit), Some(target)) = (env.alive(unit), env.alive(target)) else { return nothing() };
    env.order(name, unit.id, |units| Order::Attack { units, target: target.id })?;
    nothing()
}

fn mine(env: &Env, unit: EntityId, node: EntityId) -> mlua::Result<Value> {
    let Some(unit) = env.alive(unit) else { return nothing() };
    // A handle that is not a live resource node means MINE without a node: the freighter picks its
    // own when its hold is empty (the sim's mining step; read from the executable, static). In the
    // Armada II family a live transfer station passes too: the freighter remembers it as its
    // drop-off (the sim's `economy::remembered`; read from the executable, static). There the
    // engine passes any other live object as well: on a craft the freighter's ships weapon
    // attacks it (the sim's `economy::ships`; read from the executable, static), and without
    // such an attack the freighter keeps its node and remembered station and mines on (read
    // from the executables, static).
    let node = {
        let c = env.ctx.borrow();
        let armada2 = c.content.as_deref().is_some_and(|db| db.profile().is_armada2());
        c.alive(node)
            .filter(|n| armada2 || c.def(n).is_some_and(sta_sim::world::EntityKind::mineable_def))
            .map_or(EntityId::NONE, |n| n.id)
    };
    env.order("Mine", unit.id, |units| Order::Mine { units, node })?;
    nothing()
}

fn alert(lua: &Lua, env: &Env, name: &'static str, state: AlertState) -> mlua::Result<Function> {
    def(lua, env, name, &["h"], move |_, e, _, a| {
        let holds = crate::api::alert::holds_alert(&e.ctx.borrow(), a[0].id());
        if holds {
            edit_feedback::queue(&mut e.ctx.borrow_mut(), name_label(name), Edit::Alert(a[0].id(), state))?;
        }
        nothing()
    })
}

/// The label an edit's rejection is counted under.
fn name_label(name: &str) -> &'static str {
    match name {
        "SetRedAlert" => "A2.SetRedAlert",
        "SetGreenAlert" => "A2.SetGreenAlert",
        "SetYellowAlert" => "A2.SetYellowAlert",
        "SetImpulseSpeed" => "A2.SetImpulseSpeed",
        _ => "A2.ResetImpulseSpeed",
    }
}

/// The point facing the second unit at the first one's class radius (Armada I: its model radius), or one
/// radius along +x when there is no second unit (read from the executables, static).
fn attack_location(env: &Env, lua: &Lua, a: &[P]) -> mlua::Result<Value> {
    let name = "GetAttackLocation";
    let native_a1 = env.ctx.borrow().content.as_deref().is_some_and(|db| db.profile() == sta_content::Profile::Sta1Classic);
    // Both games test only that each object exists (a dying one counts), and answer a zero vector
    // their executables initialize for an absent first object (read from the executables, static;
    // Fleet Operations, Evolution and Roots run the stock routine).
    let object = |id| {
        let c = env.ctx.borrow();
        c.unit(id).filter(|_| !crate::api::special_forces::removed_this_tick(&c, id)).cloned()
    };
    let Some(from) = object(a[0].id()) else {
        return Ok(Value::Table(vector(lua, (0.0, 0.0, 0.0))?));
    };
    let radius = {
        let c = env.ctx.borrow();
        c.def(&from).map(|d| d.class_radius().to_f32() as f64).filter(|r| native_a1 || *r > 0.0)
    };
    let Some(radius) = radius else {
        return Err(env.gap(name, "the unit's bounding radius is not in the content (SIM-21 `radius` is zero)"));
    };
    let position = |unit: &UnitView| {
        pos_f64(if native_a1 { env.ctx.borrow().placed(unit.id, unit.pos) } else { unit.pos })
    };
    let p = position(&from);
    let out = match object(a[1].id()) {
        None => (p.0 + radius, p.1, p.2),
        Some(to) => {
            let q = position(&to);
            let d = (q.0 - p.0, q.1 - p.1, q.2 - p.2);
            let len = (d.0 * d.0 + d.1 * d.1 + d.2 * d.2).sqrt();
            if len == 0.0 {
                return Err(env.gap(name, "the two objects coincide (the engine divides by zero)"));
            }
            (p.0 + d.0 / len * radius, p.1 + d.1 / len * radius, p.2 + d.2 / len * radius)
        }
    };
    Ok(Value::Table(vector(lua, out)?))
}

fn nearest_enemy(env: &Env, a: &[P]) -> mlua::Result<Value> {
    let Some(me) = env.alive(a[0].id()) else { return Ok(Value::Integer(0)) };
    let r = a[1].num();
    let c = env.ctx.borrow();
    let at = pos_f64(me.pos);
    let mut best: Option<(f64, EntityId)> = None;
    // Owners that can see the unit, computed once per owner.
    let mut sees: BTreeMap<PlayerId, bool> = BTreeMap::new();
    for u in &c.view.units {
        if u.id == me.id || c.alive(u.id).is_none() {
            continue;
        }
        // Craft candidates only (the engine's craft type bit; read from the executable, static):
        // ships, stations, `planet`-class planets and mine arrays; a background planet,
        // asteroid field or other fixture is never the nearest enemy.
        if !super::queries::engine_craft(&c, u) {
            continue;
        }
        let p = pos_f64(u.pos);
        if (p.0 - at.0).abs() > r || (p.2 - at.2).abs() > r {
            continue;
        }
        if c.relation(me.owner, u.owner) != Relation::Enemy {
            continue;
        }
        let seen = *sees
            .entry(u.owner)
            .or_insert_with(|| c.sees(u.owner, me.id));
        if !seen {
            continue;
        }
        let d = (p.0 - at.0) * (p.0 - at.0) + (p.2 - at.2) * (p.2 - at.2);
        if best.is_none_or(|(b, id)| d < b || (d == b && u.id < id)) {
            best = Some((d, u.id));
        }
    }
    Ok(Value::Integer(best.map_or(0, |(_, id)| i64::from(id.0))))
}

/// `SetCommandWhat...VO(unit, GUARD, ward[, param], voice)` (LUA-39): both objects must be live
/// craft (the engine's ship-bit guard; anything else does nothing); no owner and no
/// special-forces test, so the order goes in as the script seat. The parameter is not read by the
/// guard behaviour and the voice flag is not applied (read from the executable, static). A ward
/// that is the unit itself does nothing.
fn guard(e: &Env, name: &str, unit: EntityId, ward: EntityId) -> mlua::Result<Value> {
    if unit != ward && e.alive_craft(unit).is_some() && e.alive_craft(ward).is_some() {
        e.script_order(name, Order::Guard { units: vec![unit], ward })?;
    }
    nothing()
}

/// SET_COMMAND `what` from `unit` toward the object `target` (`SetCommandWhatWhoVO`, and
/// `SetCommandWhatWhoParamVO` for every command that does not read its parameter): the commands
/// that ignore their target (`engine_command`), the move commands (a move to the object; GO_WARP
/// and GO_WARP_SINGLE ask for warp, as `Goto(unit, object, true)` does), ATTACK, GUARD, MINE,
/// PATROL (between where the unit is and where the object is), SET_RALLY_POINT (the object's
/// position) and the cargo route ends. BUILD and COLONIZE do nothing with a craft as target. One of
/// the engine's own commands is counted and gives no order (read from the executable, static).
fn command_toward(e: &Env, name: &str, what: i64, unit: &UnitView, target: &UnitView) -> mlua::Result<Value> {
    use crate::api::engine_command::{cmd, moves};
    if let Some(command) = Untargeted::of(what) {
        for order in command.orders(unit.id) {
            e.order(name, unit.id, |_| order)?;
        }
        return nothing();
    }
    match what {
        CMD_GO_WARP | CMD_GO_WARP_SINGLE => e.order(name, unit.id, |units| Order::MoveWarp { units, to: target.pos, queue: false, mode: None })?,
        n if moves(n) => e.order(name, unit.id, |units| Order::Move { units, to: target.pos, queue: false, mode: None })?,
        CMD_ATTACK => return attack(e, name, unit.id, target.id),
        CMD_GUARD => return guard(e, name, unit.id, target.id),
        CMD_MINE => e.order(name, unit.id, |units| Order::Mine { units, node: target.id })?,
        cmd::PATROL => e.order(name, unit.id, |units| Order::Patrol { units, points: vec![unit.pos, target.pos] })?,
        cmd::SET_RALLY_POINT => {
            e.order(name, unit.id, |builders| Order::Rally { builders, at: sta_sim::command::Target::Point(target.pos) })?;
        }
        CMD_BUILD | cmd::COLONIZE => {}
        CMD_TRADE_SOURCE | CMD_TRADE_DESTINATION => {
            let action = if what == CMD_TRADE_SOURCE { TradeAction::Source(target.id) } else { TradeAction::Destination(target.id) };
            return cargo_route(e, name, unit, target, action);
        }
        other => e.ctx.borrow_mut().unsupported(&format!("A2.{name}: command {other} is one of the engine's own and gives no order")),
    }
    nothing()
}

fn command_arg(name: &str, what: &P) -> mlua::Result<i64> {
    let n = what.int();
    if (0..=CMD_LAST).contains(&n) {
        Ok(n)
    } else {
        Err(mlua::Error::runtime(format!("A2.{name} argument 2 must be an AiCommand value 0..={CMD_LAST}")))
    }
}

fn cargo_route(e: &Env, name: &str, ship: &UnitView, station: &UnitView, action: TradeAction) -> mlua::Result<Value> {
    let valid = {
        let c = e.ctx.borrow();
        c.def(ship).is_some_and(|d| d.class.0 == "cargo_ship")
            && c.def(station).is_some_and(|d| d.trade_station.is_some())
    };
    if valid {
        e.order(name, ship.id, |units| Order::Trade { units, action })?;
    }
    nothing()
}

pub(super) fn install(lua: &Lua, ctx: &Shared, table: &Table) -> mlua::Result<()> {
    let env = Env { ctx: ctx.clone() };

    super::fleets::install(lua, &env, table)?;

    // Movement and attack orders.
    table.set("Goto", def(lua, &env, "Goto", &["hsbi", "hhbi"], goto)?)?;
    table.set("Stop", def(lua, &env, "Stop", &["hi"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        e.order("Stop", unit.id, |units| Order::Stop { units })?;
        nothing()
    })?)?;
    table.set("Attack", def(lua, &env, "Attack", &["hhi"], |_, e, _, a| attack(e, "Attack", a[0].id(), a[1].id()))?)?;
    table.set("AI_Attack", def(lua, &env, "AI_Attack", &["hh", "h", "hv"], |_, e, ov, a| match ov {
        0 => attack(e, "AI_Attack", a[0].id(), a[1].id()),
        // ATTACK without a target: engage what the sensors show, stop when
        // nothing is seen (SIM-56 `AttackAny`).
        1 => {
            let Some(unit) = e.alive(a[0].id()) else { return nothing() };
            e.order("AI_Attack", unit.id, |units| Order::AttackAny { units })?;
            nothing()
        }
        // ATTACK at a position: fly to weapon range of the point, firing nothing.
        _ => {
            let Some(unit) = e.alive(a[0].id()) else { return nothing() };
            let (x, y, z) = a[1].vec();
            e.order("AI_Attack", unit.id, |units| Order::AttackPoint { units, at: to_vec3(x, y, z) })?;
            nothing()
        }
    })?)?;
    table.set("Mine", def(lua, &env, "Mine", &["hh"], |_, e, _, a| mine(e, a[0].id(), a[1].id()))?)?;
    // `Patrol(unit, path)` loops the path from its first point (the engine also
    // marks the shared path as a loop; STA64 keeps the loop in the order).
    table.set("Patrol", def(lua, &env, "Patrol", &["hs"], |lua, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        // An absent path name sets neither the path type nor the order.
        let Some(points) = e.find_path(lua, "Patrol", a[1].text())? else {
            e.note_absent("Patrol", a[1].text());
            return nothing();
        };
        e.order("Patrol", unit.id, |units| Order::Patrol { units, points })?;
        nothing()
    })?)?;
    table.set("SearchAndDestroy", def(lua, &env, "SearchAndDestroy", &["h"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        e.order("SearchAndDestroy", unit.id, |units| Order::SearchAndDestroy { units })?;
        nothing()
    })?)?;
    table.set("Scout", def(lua, &env, "Scout", &["h"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        e.order("Scout", unit.id, |units| Order::Scout { units })?;
        nothing()
    })?)?;
    // `Colonize(ship, planet)` (SIM-30): sent as the script, so the sim applies the
    // original's special-forces gate (read from the executable, static); the sim
    // drops an order the original drops (not a pod colony ship, planet not
    // colonizable, owned by another team, already being colonised).
    table.set("Colonize", def(lua, &env, "Colonize", &["hh"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        let Some(planet) = e.alive(a[1].id()) else { return nothing() };
        e.script_order("Colonize", Order::Colonize { units: vec![unit.id], planet: planet.id })?;
        nothing()
    })?)?;
    table.set("Special_Attack", def(lua, &env, "Special_Attack", &["hs", "hhs", "hvs"], |_, e, form, a| {
        use sta_sim::command::Target;
        let id = a[0].id();
        let slot = {
            let c = e.ctx.borrow();
            let Some(db) = c.content.as_deref() else { return nothing() };
            let Some(unit) = c.alive(id).filter(|_| crate::api::special_forces::flagged(&c, id)) else { return nothing() };
            let Some(def) = db.unit(unit.def) else { return nothing() };
            let name = stem(a.last().expect("validated special name").text());
            sta_sim::specials::specials_in_view(db, def, &c.view, id)
                .enumerate()
                .find(|(_, (_, w))| name.eq_ignore_ascii_case(&w.odf))
                .and_then(|(slot, (_, w))| {
                    let process = db.profile() == sta_content::Profile::Sta1Classic
                        && (w.a1_special.is_some() || w.a2_special.is_some());
                    Some((u8::try_from(slot).ok()?, process))
                })
        };
        let Some((slot, process)) = slot else { return nothing() };
        let target = match form {
            1 => {
                let Some(unit) = e.alive(a[1].id()) else { return nothing() };
                Target::Entity(unit.id)
            }
            2 => {
                let (x, y, z) = a[1].vec();
                Target::Point(to_vec3(x, y, z))
            }
            _ => Target::None,
        };
        let order = if process {
            Order::A1SpecialAttack { caster: id, slot, target }
        } else {
            Order::Special { units: vec![id], slot, target }
        };
        e.script_order("Special_Attack", order)?;
        nothing()
    })?)?;
    // Placement and facing (SIM-57). Rules, from the executable and the paired
    // measurements on stock Armada II (grades in `sta_sim::kinematics::placement`):
    // `SetPosition(unit, path[, i])` moves the unit to point `i` (0 when absent) of
    // the path at once, speed zeroed, orders kept; `PointAt(unit, path|object)`
    // faces point 0 / the object's position at once (yaw only here); both do
    // nothing for an absent or dying unit. `SetAngularVelocity(unit, Vector)`
    // sets the pitch, yaw and roll rate of a craft that is not under power
    // (`sta_sim::kinematics::tumble`); the sim ignores it for a craft that steers.
    // A path the map lacks: nothing, as the engine's null lookup does (read from the executable,
    // static).
    table.set("SetPosition", def(lua, &env, "SetPosition", &["hs", "hsi"], |lua, e, ov, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        let index = if ov == 0 { 0 } else { a[2].int() };
        let Some(points) = e.find_path(lua, "SetPosition", a[1].text())? else {
            e.note_absent("SetPosition", a[1].text());
            return nothing();
        };
        let Some(to) = usize::try_from(index).ok().and_then(|i| points.get(i).copied()) else {
            return Err(e.gap("SetPosition", &format!("path '{}' has no point {index}", a[1].text())));
        };
        edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.SetPosition", Edit::Position(unit.id, to))?;
        nothing()
    })?)?;
    table.set("PointAt", def(lua, &env, "PointAt", &["hs", "hh"], |lua, e, ov, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        let to = if ov == 0 {
            let Some(points) = e.find_path(lua, "PointAt", a[1].text())? else {
                e.note_absent("PointAt", a[1].text());
                return nothing();
            };
            points[0]
        } else {
            let Some(target) = e.alive(a[1].id()) else { return nothing() };
            e.ctx.borrow().placed(target.id, target.pos)
        };
        let from = e.ctx.borrow().placed(unit.id, unit.pos);
        let dir = (to.x - from.x, to.z - from.z);
        if dir == (Fixed::ZERO, Fixed::ZERO) {
            if ov == 0 {
                // A unit at the path's point, as after `SetPosition` to the same path: the engine
                // aims from the model's centre, which lies a little off the point, so the unit
                // takes a facing along that offset and plays on (measured). STA64 has no model
                // centre: the unit keeps its facing, and the call counts as carried out.
                return nothing();
            }
            // Pointed at itself: the engine's facing and location are no longer finite there
            // (measured); STA64 keeps the facing and counts the call.
            e.ctx.borrow_mut().unsupported("A2.PointAt: the unit is pointed at itself (the engine's facing is not finite there)");
            return nothing();
        }
        let heading = dir;
        edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.PointAt", Edit::Heading(unit.id, heading))?;
        nothing()
    })?)?;
    table.set("SetAngularVelocity", def(lua, &env, "SetAngularVelocity", &["hv"], |_, e, _, a| {
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        // The engine's x is the pitch (positive nose down), y the yaw (positive from +z toward +x)
        // and z the roll; the sim's pitch and yaw rates run the other way.
        let (x, y, z) = a[1].vec();
        let rate = |v: f64| Fixed::from_f64(v.clamp(-MAX_OMEGA, MAX_OMEGA));
        edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.SetAngularVelocity", Edit::Spin(unit.id, [rate(-x), rate(-y), rate(z)]))?;
        nothing()
    })?)?;

    // Speed and alert status: typed edits. Impulse speed (LUA-27): a craft only (the engine's
    // ship-bit guard; anything else does nothing), the unit's own impulse field in the sim,
    // reset there by a team change and by the end of a cineractive. The engine has no range
    // check (read from the executable, static): a negative speed is passed on, and the sim
    // keeps it at its held floor, as it does 0.
    table.set("SetImpulseSpeed", def(lua, &env, "SetImpulseSpeed", &["hf"], |_, e, _, a| {
        let id = a[0].id();
        if e.alive_craft(id).is_some() {
            let speed = Fixed::from_f64(a[1].num());
            edit_feedback::queue(&mut e.ctx.borrow_mut(), name_label("SetImpulseSpeed"), Edit::MaxSpeed(id, Some(speed)))?;
        }
        nothing()
    })?)?;
    table.set("ResetImpulseSpeed", def(lua, &env, "ResetImpulseSpeed", &["h"], |_, e, _, a| {
        let id = a[0].id();
        if e.alive_craft(id).is_some() {
            edit_feedback::queue(&mut e.ctx.borrow_mut(), name_label("ResetImpulseSpeed"), Edit::MaxSpeed(id, None))?;
        }
        nothing()
    })?)?;
    // The unit's current impulse speed: what a call queued this tick set (or a team change or
    // cineractive end queued after it reset), else the view's override, else the class value;
    // 0 when the unit is not a live craft, as the engine answers.
    table.set("GetImpulseSpeed", def(lua, &env, "GetImpulseSpeed", &["h"], |lua, e, _, a| {
        let id = a[0].id();
        let Some(unit) = e.alive_craft(id) else {
            let pending = super::dll_objects::pending_spawn(lua, id.0);
            let c = e.ctx.borrow();
            let speed = pending.as_ref().and_then(|handle| c.def(&handle.hint))
                .filter(|def| sta_sim::world::EntityKind::of_def(def) == sta_sim::world::EntityKind::Craft)
                .map_or(Fixed::ZERO, |def| def.movement.max_speed);
            return Ok(Value::Number(f64::from(speed.to_f32())));
        };
        let c = e.ctx.borrow();
        let Some(class) = c.def(&unit).map(|d| d.movement.max_speed) else {
            return Err(e.gap("GetImpulseSpeed", "the unit has no content definition"));
        };
        let queued = c.commands.iter().rev().find_map(|cmd| match &cmd.kind {
            CommandKind::Edit(Edit::MaxSpeed(who, to)) if *who == unit.id => Some(to.map_or(class, |v| v.min(sta_sim::speed_override::MAX_OVERRIDE))),
            CommandKind::Edit(Edit::Team(who, to)) if *who == unit.id && *to != unit.owner => Some(class),
            CommandKind::Edit(Edit::Present(sta_sim::present::Presentation::Cineractive { on: false, .. })) => Some(class),
            _ => None,
        });
        let viewed = || c.view.attrs.impulse.binary_search_by_key(&unit.id, |r| r.0).ok().map(|i| c.view.attrs.impulse[i].1);
        let taken = || c.edit_feedback.pending_impulse(unit.id).map(|to| to.map_or(class, |v| v.min(sta_sim::speed_override::MAX_OVERRIDE)));
        let speed = queued.or_else(taken).or_else(viewed).unwrap_or(class);
        // A script's 0 is held at a crawl in the sim; it reads back as 0.
        let speed = if speed <= sta_sim::speed_override::HELD_SPEED { Fixed::ZERO } else { speed };
        Ok(Value::Number(f64::from(speed.to_f32())))
    })?)?;
    table.set("SetRedAlert", alert(lua, &env, "SetRedAlert", AlertState::Red)?)?;
    table.set("SetGreenAlert", alert(lua, &env, "SetGreenAlert", AlertState::Green)?)?;
    table.set("SetYellowAlert", alert(lua, &env, "SetYellowAlert", AlertState::Yellow)?)?;
    // `IsRedAlert` / `IsYellowAlert` / `IsGreenAlert`: the unit's level (what a call of this tick
    // set counts); false for anything that is not a live craft or station (LUA-32, read from the executable, static).
    for (name, level) in [("IsRedAlert", AlertState::Red), ("IsYellowAlert", AlertState::Yellow), ("IsGreenAlert", AlertState::Green)] {
        table.set(name, def(lua, &env, name, &["h"], move |_, e, _, a| {
            let c = e.ctx.borrow();
            Ok(Value::Boolean(crate::api::alert::holds_alert(&c, a[0].id()) && crate::api::alert::state(&c, a[0].id()) == level))
        })?)?;
    }
    // Ally attack counters (LUA-32): attack orders `by` gave against `team`'s units while not enemies.
    table.set("GetAllyShipAttacks", def(lua, &env, "GetAllyShipAttacks", &["ii"], |_, e, _, a| {
        Ok(Value::Integer(crate::api::alert::ally_attacks(&e.ctx.borrow(), a[0].int(), a[1].int(), false)))
    })?)?;

    // Queries.
    table.set("GetNearestEnemy", def(lua, &env, "GetNearestEnemy", &["hf"], |_, e, _, a| nearest_enemy(e, a))?)?;
    table.set("GetAttackLocation", def(lua, &env, "GetAttackLocation", &["hh"], |lua, e, _, a| attack_location(e, lua, a))?)?;
    table.set("GetMainEnemyBaseLocation", def(lua, &env, "GetMainEnemyBaseLocation", &["i"], |lua, e, _, a| {
        let owner = e.team("GetMainEnemyBaseLocation", a[0].int())?;
        let at = {
            let c = e.ctx.borrow();
            crate::api::strategic_base::main_enemy_base(&c, owner, false)
        };
        let Some(at) = at else { return Err(e.gap("GetMainEnemyBaseLocation", "no map bounds")); };
        Ok(Value::Table(vector(lua, pos_f64(at))?))
    })?)?;
    table.set("AttackMainEnemyBase", def(lua, &env, "AttackMainEnemyBase", &["hb"], |_, e, _, a| {
        let Some(unit) = e.alive_craft(a[0].id()) else { return nothing() };
        let at = crate::api::strategic_base::main_enemy_base(&e.ctx.borrow(), unit.owner, false);
        if let Some(at) = at {
            e.order("AttackMainEnemyBase", unit.id, |units| Order::AttackPoint { units, at })?;
        }
        nothing()
    })?)?;
    table.set("GetAllyStationAttacks", def(lua, &env, "GetAllyStationAttacks", &["ii"], |_, e, _, a| {
        Ok(Value::Integer(crate::api::alert::ally_attacks(&e.ctx.borrow(), a[0].int(), a[1].int(), true)))
    })?)?;

    // AI plan: the request is queued for the host, which gives it to the
    // seat's AI (`MissionRuntime::take_ai_requests`, `sta_ai::MissionAiHub`).
    table.set("AI_Team_Load_AIP", def(lua, &env, "AI_Team_Load_AIP", &["is"], |_, e, _, a| {
        let team = e.team("AI_Team_Load_AIP", a[0].int())?;
        e.ctx.borrow_mut().ai_requests.push(sta_ai::AiRequest::Load(team, a[1].text().to_owned()));
        nothing()
    })?)?;

    // Unit state with no edit in the seam.
    // SIM-54: the unit's crew, clamped by the sim to 0..its maximum crew.
    table.set("SetCrew", def(lua, &env, "SetCrew", &["hf"], |_, e, _, a| {
        let to = a[1].num();
        if !to.is_finite() {
            return Err(mlua::Error::runtime("A2.SetCrew requires a finite number"));
        }
        if e.alive(a[0].id()).is_some() {
            edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.SetCrew", Edit::UnitCrew(a[0].id(), Fixed::from_f64(to)))?;
        }
        nothing()
    })?)?;
    // `SetRace(object, race)` changes the object's race only (read from the executable, static);
    // the sim refuses a name no unit carries (the original stores a null race).
    table.set("SetRace", def(lua, &env, "SetRace", &["hs"], |_, e, _, a| {
        if e.alive(a[0].id()).is_some() {
            edit_feedback::queue(&mut e.ctx.borrow_mut(), "A2.SetRace", Edit::UnitRace(a[0].id(), a[1].text().to_owned()))?;
        }
        nothing()
    })?)?;

    // `SetCommandWhat...VO(who, command, ...)`: SET_COMMAND with a target
    // object (both objects must be live, else nothing happens), a
    // parameter, or a position. The trailing bool is the voice acknowledgement:
    // not measured, not applied.
    table.set("SetCommandWhatWhoVO", def(lua, &env, "SetCommandWhatWhoVO", &["hihb"], |_, e, _, a| {
        let what = command_arg("SetCommandWhatWhoVO", &a[1])?;
        let (Some(unit), Some(target)) = (e.alive(a[0].id()), e.alive(a[2].id())) else { return nothing() };
        command_toward(e, "SetCommandWhatWhoVO", what, &unit, &target)
    })?)?;
    // The parameter is read only by GIVE_RESOURCE (the resource) and by some of the engine's own
    // commands (a follow's mode, a queue item, a formation, an attack mode, a trading lot), which
    // `command_toward` counts; every other command is what it is without one (read from the
    // executable, static).
    table.set("SetCommandWhatWhoParamVO", def(lua, &env, "SetCommandWhatWhoParamVO", &["hihib"], |_, e, _, a| {
        let what = command_arg("SetCommandWhatWhoParamVO", &a[1])?;
        let (Some(unit), Some(target)) = (e.alive(a[0].id()), e.alive(a[2].id())) else { return nothing() };
        if what == CMD_TRADE_LOAD {
            let Some(resource) = i32::try_from(a[3].int()).ok().and_then(TradeResource::from_native) else { return nothing() };
            let action = TradeAction::LoadAt { station: target.id, resource };
            return cargo_route(e, "SetCommandWhatWhoParamVO", &unit, &target, action);
        }
        command_toward(e, "SetCommandWhatWhoParamVO", what, &unit, &target)
    })?)?;
    // The engine's routine reads neither the command nor the voice flag: it is always BUILD of the
    // named class at the position (read from the executable, static).
    table.set("SetCommandWhatWhoWhereVO", def(lua, &env, "SetCommandWhatWhoWhereVO", &["hisvb"], |_, e, _, a| {
        command_arg("SetCommandWhatWhoWhereVO", &a[1])?;
        let Some(unit) = e.alive(a[0].id()) else { return nothing() };
        // A class the engine does not find: nothing (read from the executable, static).
        let Some(key) = e.ctx.borrow().content.as_ref().and_then(|db| db.key(stem(a[2].text()))) else {
            return nothing();
        };
        let (x, y, z) = a[3].vec();
        e.order("SetCommandWhatWhoWhereVO", unit.id, |builder| Order::Build {
            builder: builder[0],
            what: key,
            at: Some(to_vec3(x, y, z)),
        })?;
        nothing()
    })?)?;

    Ok(())
}

#[cfg(test)]
#[path = "orders/tests.rs"]
mod tests;
