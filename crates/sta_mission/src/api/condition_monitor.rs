//! Observed named condition monitors. Timing and failure handling below are
//! explicit STA64 bridge policies, not a claim about native MMM defaults.
//!
//! The hook kinds follow MMM's loader (`mmm_loader.dll`, read from its source, static): each poll
//! picks one kind from the old and new state, `OnTrue` (false to true), `OnFalse` (true to
//! false), `WhileTrue` or `WhileFalse` (unchanged), and calls the hooks of that kind; `stop()`
//! calls the `OnStop` hooks first. `Monitor.stopAll()` calls none. A predicate that raises counts
//! as false, as in the loader.
//!
//! Also from the loader's source: monitor ids need not be unique (each constructor makes its own
//! monitor; `Monitor.find` answers the first running one). A non-nil condition table is passed
//! first to the condition, `fn(table, monitor, argument)`, and a truthy hook table first to its
//! hook, `fn(table, monitor, hook)`. A second hook with an id the monitor already has is dropped
//! silently and the first stays. `unhook(id | hook)` answers whether it removed one; `hooks` is a
//! table of the hook objects by id; every `stop()` call runs the `OnStop` hooks, a monitor that
//! has already stopped included. On Roots a poll and `stop()` run the hooks in the order of the
//! loader's hash map ([`super::hook_buckets`]); the other profiles, which have no such loader,
//! run them in the order they were added.

use mlua::{Function, Lua, MetaMethod, MultiValue, UserData, UserDataFields, UserDataMethods, UserDataRef, Value};

use super::hook_buckets::HookMap;
use super::{Shared, stub};

const MAX_ERRORS: u32 = 5;

/// MMM's `MonitorHook.Type` numbers.
const ON_TRUE: i64 = 0;
const ON_FALSE: i64 = 1;
const WHILE_TRUE: i64 = 2;
const WHILE_FALSE: i64 = 3;
const ON_STOP: i64 = 4;

/// The kind of hook a poll calls, from the state before and after it.
fn selected(old: bool, new: bool) -> i64 {
    match (old, new) {
        (true, true) => WHILE_TRUE,
        (false, false) => WHILE_FALSE,
        (false, true) => ON_TRUE,
        (true, false) => ON_FALSE,
    }
}

struct Hook {
    serial: u64,
    kind: i64,
    id: String,
    /// The loader's hash of `id` ([`super::hook_buckets::hash`]), taken once.
    hash: u32,
    receiver: Option<Value>,
    function: Function,
    argument: Value,
    errors: u32,
    active: bool,
}

struct State {
    id: String,
    value: bool,
    active: bool,
    receiver: Option<Value>,
    predicate: Function,
    argument: Value,
    errors: u32,
    /// On Roots, in the loader's map order, and a poll and `stop()` run them in the order of its
    /// copy ([`HookMap`]); elsewhere in the order they were added, which is the order they run in.
    hooks: Vec<Hook>,
    /// The loader's hash map on the Roots profile, the only install with the loader
    /// (`mmm_loader.dll`, read from the executable, static); `None` keeps the order added.
    order: Option<HookMap>,
}

impl State {
    /// The hooks in the order a poll and `stop()` run them.
    fn walk(&self) -> Vec<&Hook> {
        match &self.order {
            Some(map) => map.walk(&self.hooks, |h| h.hash).into_iter().map(|i| &self.hooks[i]).collect(),
            None => self.hooks.iter().collect(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Store {
    monitors: Vec<State>,
    next_hook: u64,
}

struct Monitor(usize, Shared);

/// The hook object of hook `serial` of monitor `index`: `hookType` reads and writes the hook's
/// kind (the kind it had when the object was made, once the hook is gone).
/// The object also names its monitor and hook in its metatable ([`HOOK_MONITOR`], [`HOOK_SERIAL`]),
/// where `pairs` does not see them, so `unhook(hook)` removes that very hook.
fn hook_object(lua: &Lua, ctx: &Shared, index: usize, serial: u64, id: &str, kind: i64, argument: Value) -> mlua::Result<mlua::Table> {
    let (get_ctx, set_ctx) = (ctx.clone(), ctx.clone());
    let hook = super::live_hook_object(
        lua,
        id,
        argument,
        "hookType",
        move |_| Ok(Value::Integer(get_ctx.borrow().conditions.monitors[index].hooks.iter().find(|h| h.serial == serial).map_or(kind, |h| h.kind))),
        move |_, v| {
            let kind = super::hook_type_value("MonitorHook.hookType", &v)?;
            if let Some(h) = set_ctx.borrow_mut().conditions.monitors[index].hooks.iter_mut().find(|h| h.serial == serial) {
                h.kind = kind;
            }
            Ok(())
        },
    )?;
    if let Some(meta) = hook.metatable() {
        meta.raw_set(HOOK_MONITOR, index as i64)?;
        meta.raw_set(HOOK_SERIAL, serial as i64)?;
    }
    Ok(hook)
}

/// Metatable keys of a hook object: the index of its monitor and its hook's serial.
const HOOK_MONITOR: &str = "__monitor";
const HOOK_SERIAL: &str = "__serial";

/// What `unhook` removes.
enum Unhook {
    All,
    Id(String),
    Serial(u64),
    Nothing,
}

fn bad(message: &str) -> mlua::Error {
    mlua::Error::runtime(format!("Monitor: {message}"))
}

fn string(value: &Value) -> mlua::Result<String> {
    match value {
        Value::String(s) => Ok(s.to_str()?.to_owned()),
        _ => Err(bad("id must be a string")),
    }
}

/// The caller strips the class table before dispatching the constructor.
pub(crate) fn make(lua: &Lua, ctx: &Shared, args: &[Value]) -> mlua::Result<mlua::AnyUserData> {
    if args.len() != 5 {
        return Err(bad("constructor expects (id, initialState, nil, predicate, argument)"));
    }
    let id = string(&args[0])?;
    let Value::Boolean(value) = args[1] else {
        return Err(bad("initialState must be boolean"));
    };
    let Value::Function(predicate) = &args[3] else {
        return Err(bad("predicate must be a function"));
    };
    let index = ctx.borrow().conditions.monitors.len();
    let roots = ctx.borrow().content.as_deref().map(sta_content::ContentDb::profile) == Some(sta_content::Profile::Fo4);
    // Allocate the userdata before committing any registration.
    let handle = lua.create_userdata(Monitor(index, ctx.clone()))?;
    let mut c = ctx.borrow_mut();
    c.conditions.monitors.push(State {
        id,
        value,
        active: true,
        receiver: (!args[2].is_nil()).then(|| args[2].clone()),
        predicate: predicate.clone(),
        argument: args[4].clone(),
        errors: 0,
        hooks: Vec::new(),
        order: roots.then(HookMap::default),
    });
    Ok(handle)
}

impl UserData for Monitor {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("id", |_, m| Ok(m.1.borrow().conditions.monitors[m.0].id.clone()));
        f.add_field_method_get("state", |_, m| Ok(m.1.borrow().conditions.monitors[m.0].value));
        f.add_field_method_get("hooks", |lua, m| {
            let rows: Vec<(u64, String, i64, Value)> = m.1.borrow().conditions.monitors[m.0].hooks.iter()
                .map(|h| (h.serial, h.id.clone(), h.kind, h.argument.clone())).collect();
            let t = lua.create_table()?;
            for (serial, id, kind, argument) in rows {
                t.raw_set(id.clone(), hook_object(lua, &m.1, m.0, serial, &id, kind, argument)?)?;
            }
            Ok(t)
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(MetaMethod::Eq, |_, m, other: UserDataRef<Monitor>| {
            Ok(m.0 == other.0 && std::rc::Rc::ptr_eq(&m.1, &other.1))
        });
        m.add_method("stop", |lua, m, args: MultiValue| {
            if !args.is_empty() {
                return Err(bad("stop takes no arguments"));
            }
            // The `OnStop` hooks, on every call, then the monitor leaves the running list. On
            // Roots the walk is the loader's copy, so each hook's kind is read when the walk
            // reaches it (a hook removed meanwhile keeps the kind it had); elsewhere the kinds
            // are taken when `stop()` starts.
            let (roots, hooks): (bool, Vec<Copied>) = {
                let c = m.1.borrow();
                let state = &c.conditions.monitors[m.0];
                let roots = state.order.is_some();
                (roots, state.walk().into_iter().filter(|h| h.active && (roots || h.kind == ON_STOP)).map(Copied::of).collect())
            };
            for Copied { serial, kind, receiver, function, argument, id } in hooks {
                if roots {
                    let c = m.1.borrow();
                    let live = c.conditions.monitors[m.0].hooks.iter().find(|h| h.serial == serial);
                    if !(live.is_none_or(|h| h.active) && live.map_or(kind, |h| h.kind) == ON_STOP) {
                        continue;
                    }
                }
                let hook = hook_object(lua, &m.1, m.0, serial, &id, ON_STOP, argument)?;
                let monitor = lua.create_userdata(Monitor(m.0, m.1.clone()))?;
                match receiver {
                    Some(r) => function.call::<()>((r, monitor, hook))?,
                    None => function.call::<()>((monitor, hook))?,
                }
            }
            m.1.borrow_mut().conditions.monitors[m.0].active = false;
            Ok(())
        });
        m.add_method("hook", |_, m, args: MultiValue| {
            if args.len() != 5 {
                return Err(bad("hook expects (id, MonitorHook.Type, nil, callback, argument)"));
            }
            let id = string(&args[0])?;
            let kind = match &args[1] {
                Value::Integer(k @ ON_TRUE..=ON_STOP) => *k,
                Value::Number(n) if n.fract() == 0.0 && (0.0..=4.0).contains(n) => *n as i64,
                _ => return Err(bad("hook type must be a MonitorHook.Type")),
            };
            let Value::Function(function) = &args[3] else {
                return Err(bad("hook callback must be a function"));
            };
            let mut c = m.1.borrow_mut();
            if c.conditions.monitors[m.0].hooks.iter().any(|h| h.id == id) {
                return Ok(());
            }
            let serial = c
                .conditions
                .next_hook
                .checked_add(1)
                .ok_or_else(|| bad("hook ids exhausted"))?;
            let hook = Hook {
                serial,
                kind,
                hash: super::hook_buckets::hash(&id),
                id,
                receiver: (!matches!(args[2], Value::Nil | Value::Boolean(false))).then(|| args[2].clone()),
                function: function.clone(),
                argument: args[4].clone(),
                errors: 0,
                active: true,
            };
            let State { hooks, order, .. } = &mut c.conditions.monitors[m.0];
            match order {
                Some(map) => map.insert(hooks, hook, |h| h.hash),
                None => hooks.push(hook),
            }
            c.conditions.next_hook = serial;
            Ok(())
        });
        m.add_method("unhook", |_, m, args: MultiValue| {
            if args.len() > 1 {
                return Err(bad("unhook takes zero or one id or hook"));
            }
            // A hook object names its own monitor and hook: another monitor's hook object
            // removes nothing here, and a hook that replaced it under the same id stays. A table
            // the script made names its hook by `id`; no argument removes every hook (STA64's own).
            let what = match args.front() {
                None => Unhook::All,
                Some(Value::Table(t)) => {
                    let marks = t.metatable().map(|meta| (meta.raw_get::<Option<i64>>(HOOK_MONITOR), meta.raw_get::<Option<i64>>(HOOK_SERIAL)));
                    match marks {
                        Some((Ok(Some(monitor)), Ok(Some(serial)))) if monitor == m.0 as i64 => Unhook::Serial(serial as u64),
                        Some((Ok(Some(_)), Ok(Some(_)))) => Unhook::Nothing,
                        _ => match t.raw_get::<Value>("id")? {
                            Value::String(s) => Unhook::Id(s.to_str()?.to_owned()),
                            _ => Unhook::Nothing,
                        },
                    }
                }
                Some(v) => Unhook::Id(string(v)?),
            };
            let mut c = m.1.borrow_mut();
            let hooks = &mut c.conditions.monitors[m.0].hooks;
            let before = hooks.len();
            match what {
                Unhook::All => hooks.clear(),
                Unhook::Id(id) => hooks.retain(|h| h.id != id),
                Unhook::Serial(serial) => hooks.retain(|h| h.serial != serial),
                Unhook::Nothing => {}
            }
            Ok(hooks.len() != before)
        });
        m.add_meta_method(MetaMethod::Index, |lua, m, key: Value| {
            if let Value::String(s) = key {
                m.1.borrow_mut()
                    .unsupported(&format!("Monitor.{}", s.to_string_lossy()));
            }
            stub(lua)
        });
    }
}

/// `Monitor.find(id)`: the running monitor with that id, nil when none (a stopped monitor has left
/// the loader's list; `mmm_loader.dll`, read from its source, static).
pub(crate) fn find(lua: &Lua, ctx: &Shared, id: &Value) -> mlua::Result<Value> {
    let id = string(id)?;
    let index = ctx.borrow().conditions.monitors.iter().position(|m| m.active && m.id == id);
    match index {
        Some(i) => Ok(Value::UserData(lua.create_userdata(Monitor(i, ctx.clone()))?)),
        None => Ok(Value::Nil),
    }
}

/// `Monitor.getAll()`: the running monitors in the order they were made.
pub(crate) fn get_all(lua: &Lua, ctx: &Shared) -> mlua::Result<mlua::Table> {
    let running: Vec<usize> = ctx.borrow().conditions.monitors.iter().enumerate().filter(|(_, m)| m.active).map(|(i, _)| i).collect();
    let out = lua.create_table()?;
    for (n, i) in running.into_iter().enumerate() {
        out.raw_set(n + 1, lua.create_userdata(Monitor(i, ctx.clone()))?)?;
    }
    Ok(out)
}

pub(crate) fn stop_all(store: &mut Store) {
    for m in &mut store.monitors {
        m.active = false;
    }
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let class = lua.create_table()?;
    let kinds = lua.create_table()?;
    for (name, value) in [("OnTrue", ON_TRUE), ("OnFalse", ON_FALSE), ("WhileTrue", WHILE_TRUE), ("WhileFalse", WHILE_FALSE), ("OnStop", ON_STOP)] {
        kinds.set(name, value)?;
    }
    class.set("Type", kinds)?;
    lua.globals().raw_set("MonitorHook", class)
}

fn error(result: Result<mlua::Result<Value>, Box<dyn std::any::Any + Send>>) -> Result<Value, String> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("panic in condition monitor".to_owned()),
    }
}

/// What a walk holds of one hook: the loader's copy keeps the hook itself, so a hook removed
/// during the walk still runs from here.
struct Copied {
    serial: u64,
    kind: i64,
    receiver: Option<Value>,
    function: Function,
    argument: Value,
    id: String,
}

impl Copied {
    fn of(h: &Hook) -> Copied {
        Copied {
            serial: h.serial,
            kind: h.kind,
            receiver: h.receiver.clone(),
            function: h.function.clone(),
            argument: h.argument.clone(),
            id: h.id.clone(),
        }
    }
}

/// The hooks a poll runs. Elsewhere: serials and kinds taken at tick start, before any condition
/// runs. On Roots: the loader's copy of the hook map, taken once the monitor's condition has run
/// (`mmm_loader.dll`, read from its source and the executable, static).
enum Walk {
    Snapshot(Vec<(u64, i64)>),
    Copy(Vec<Copied>),
}

/// Snapshot identities at tick start, but recheck cancellation before each Lua
/// call. Lua predicates and hooks may queue commands or modify registrations.
pub(crate) fn fire(lua: &Lua, ctx: &Shared, errors: &mut Vec<String>) {
    let work: Vec<_> = {
        let c = ctx.borrow();
        c.conditions
            .monitors
            .iter()
            .enumerate()
            .filter(|(_, m)| m.active)
            .map(|(index, m)| {
                let snapshot = m.order.is_none().then(|| m.hooks.iter().filter(|h| h.active).map(|h| (h.serial, h.kind)).collect::<Vec<_>>());
                (index, m.receiver.clone(), m.predicate.clone(), m.argument.clone(), snapshot)
            })
            .collect()
    };
    for (index, receiver, predicate, argument, snapshot) in work {
        if !ctx.borrow().conditions.monitors[index].active {
            continue;
        }
        crate::sandbox::refill(lua);
        let result = error(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let monitor = lua.create_userdata(Monitor(index, ctx.clone()))?;
            match &receiver {
                Some(r) => predicate.call::<Value>((r.clone(), monitor, argument)),
                None => predicate.call::<Value>((monitor, argument)),
            }
        })))
        .and_then(|v| match v {
            Value::Boolean(b) => Ok(b),
            _ => Err("predicate must return a boolean".to_owned()),
        });
        let (kind, walk) = {
            let mut c = ctx.borrow_mut();
            let tick = c.view.tick;
            let state = &mut c.conditions.monitors[index];
            let value = match result {
                Ok(value) => value,
                Err(err) => {
                    state.errors += 1;
                    let was = state.active;
                    state.active = state.active && state.errors < MAX_ERRORS;
                    errors.push(format!(
                        "condition monitor {} at tick {tick}: {err}{}",
                        state.id,
                        if state.active { "" } else { " (disabled)" }
                    ));
                    if !was {
                        continue;
                    }
                    false
                }
            };
            if !state.active {
                continue;
            }
            let kind = selected(state.value, value);
            state.value = value;
            let walk = match snapshot {
                Some(snapshot) => Walk::Snapshot(snapshot),
                None => Walk::Copy(
                    state
                        .walk()
                        .into_iter()
                        .filter(|h| h.active)
                        .map(Copied::of)
                        .collect(),
                ),
            };
            (kind, walk)
        };
        match walk {
            Walk::Snapshot(hooks) => {
                for serial in hooks.into_iter().filter(|h| h.1 == kind).map(|h| h.0) {
                    let callback = {
                        let c = ctx.borrow();
                        let state = &c.conditions.monitors[index];
                        if !state.active {
                            break;
                        }
                        state
                            .hooks
                            .iter()
                            .find(|h| h.serial == serial && h.active)
                            .map(|h| (h.receiver.clone(), h.function.clone(), h.argument.clone(), h.id.clone()))
                    };
                    let Some((receiver, function, argument, hook_id)) = callback else {
                        continue;
                    };
                    call_hook(lua, ctx, errors, index, kind, Copied { serial, kind, receiver, function, argument, id: hook_id });
                }
            }
            Walk::Copy(hooks) => {
                for hook in hooks {
                    let runs = {
                        let c = ctx.borrow();
                        let state = &c.conditions.monitors[index];
                        // STA64 stops the walk when a hook stops the monitor; the loader's walk
                        // there was not traced.
                        if !state.active {
                            break;
                        }
                        // The kind is read when the walk reaches the hook, from the hook itself
                        // while the monitor still has it; a hook removed during the walk runs on
                        // the kind it had. A hook STA64 disabled for errors stays out.
                        match state.hooks.iter().find(|h| h.serial == hook.serial) {
                            Some(live) => live.active && live.kind == kind,
                            None => hook.kind == kind,
                        }
                    };
                    if runs {
                        call_hook(lua, ctx, errors, index, kind, hook);
                    }
                }
            }
        }
    }
}

/// Calls one hook of monitor `index` for a poll that selected `kind`; a hook that raises is
/// charged with the error and disabled after [`MAX_ERRORS`].
fn call_hook(lua: &Lua, ctx: &Shared, errors: &mut Vec<String>, index: usize, kind: i64, hook: Copied) {
    let Copied { serial, receiver, function, argument, id, .. } = hook;
    crate::sandbox::refill(lua);
    let result = error(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let monitor = lua.create_userdata(Monitor(index, ctx.clone()))?;
        let hook = hook_object(lua, ctx, index, serial, &id, kind, argument)?;
        match receiver {
            Some(r) => function.call::<Value>((r, monitor, hook)),
            None => function.call::<Value>((monitor, hook)),
        }
    })));
    if let Err(err) = result {
        let mut c = ctx.borrow_mut();
        let tick = c.view.tick;
        let state = &mut c.conditions.monitors[index];
        let mut disabled = false;
        if let Some(h) = state.hooks.iter_mut().find(|h| h.serial == serial) {
            h.errors += 1;
            h.active = h.errors < MAX_ERRORS;
            disabled = !h.active;
        }
        errors.push(format!(
            "condition monitor {} hook {serial} at tick {tick}: {err}{}",
            state.id,
            if disabled { " (disabled)" } else { "" }
        ));
    }
}
