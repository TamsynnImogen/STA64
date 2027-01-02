//! Tick-based mission timers. The named constructor and hook shape come from
//! the user-owned Recovery.lua conversion; ids, receivers and hook results
//! follow MMM's loader (`mmm_loader.dll`, static).
//! A timer is one-shot by default. Seconds round half-up to at least one tick.

use mlua::{
    Function, Lua, MetaMethod, MultiValue, UserData, UserDataFields, UserDataMethods, Value,
};
use sta_core::TICK_HZ;

use super::{stub, Shared};

const MAX_ERRORS: u32 = 5;

pub(crate) struct TimerHook {
    serial: u64,
    id: String,
    func: Function,
    /// The receiver object, when the script gave a truthy one.
    receiver: Option<Value>,
    value: Value,
    errors: u32,
    active: bool,
}

pub(crate) struct TimerState {
    id: String,
    interval: u64,
    repeats: bool,
    started: bool,
    due: Option<u64>,
    version: u64,
    hooks: Vec<TimerHook>,
}

#[derive(Default)]
pub(crate) struct TimerStore {
    timers: Vec<TimerState>,
    /// The loader's timer list, as places in `timers`: what `Timer.getAll` and `Timer.find` see and
    /// the order timers fire in.
    list: Vec<usize>,
    next_hook_serial: u64,
}

impl TimerStore {
    /// `start` puts a timer that is not on the list at its end.
    fn enlist(&mut self, timer: usize) {
        if !self.list.contains(&timer) {
            self.list.push(timer);
        }
    }

    /// `stop`, and a one-shot timer that fired. The loader moves the later timers up and never
    /// shortens the list, so its last places keep what they held: the timer stopped last on the list
    /// stays on it, and stopping an earlier one leaves the last timer there twice (read from the
    /// loader source and its executable, static). Kept as it is: scripts count and search this list.
    fn delist(&mut self, timer: usize) {
        let Some(mut to) = self.list.iter().position(|&t| t == timer) else { return };
        for from in to + 1..self.list.len() {
            if self.list[from] != timer {
                self.list[to] = self.list[from];
                to += 1;
            }
        }
    }
}

#[derive(Clone)]
struct Timer(usize, Shared);

fn bad(message: &str) -> mlua::Error {
    mlua::Error::runtime(format!("Timer: {message}"))
}

fn interval(value: &Value) -> mlua::Result<u64> {
    let seconds = match value {
        Value::Number(n) => *n,
        Value::Integer(n) => *n as f64,
        _ => return Err(bad("interval must be a finite nonnegative number")),
    };
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(bad("interval must be a finite nonnegative number"));
    }
    let ticks = (seconds * TICK_HZ as f64 + 0.5).floor().max(1.0);
    if !ticks.is_finite() || ticks >= u64::MAX as f64 {
        return Err(bad("interval exceeds tick range"));
    }
    Ok(ticks as u64)
}

fn due(now: u64, interval: u64) -> mlua::Result<u64> {
    now.checked_add(interval)
        .ok_or_else(|| bad("due tick overflow"))
}

fn name(value: &Value, what: &str) -> mlua::Result<String> {
    match value {
        Value::String(s) => Ok(s.to_str()?.to_owned()),
        _ => Err(bad(what)),
    }
}

fn timer_state(store: &TimerStore, index: usize) -> mlua::Result<&TimerState> {
    store.timers.get(index).ok_or_else(|| bad("invalid handle"))
}

fn timer_state_mut(store: &mut TimerStore, index: usize) -> mlua::Result<&mut TimerState> {
    store
        .timers
        .get_mut(index)
        .ok_or_else(|| bad("invalid handle"))
}

impl UserData for Timer {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("id", |_, t| {
            Ok(timer_state(&t.1.borrow().timers, t.0)?.id.clone())
        });
        fields.add_field_method_get("interval", |_, t| {
            Ok(timer_state(&t.1.borrow().timers, t.0)?.interval as f64 / TICK_HZ as f64)
        });
        fields.add_field_method_set("interval", |_, t, v: Value| {
            let ticks = interval(&v)?;
            let mut c = t.1.borrow_mut();
            let now = c.view.tick;
            let state = timer_state_mut(&mut c.timers, t.0)?;
            let next = if state.started {
                Some(due(now, ticks)?)
            } else {
                None
            };
            state.interval = ticks;
            state.due = next;
            state.version = state.version.wrapping_add(1);
            Ok(())
        });
        fields.add_field_method_get("repeats", |_, t| {
            Ok(timer_state(&t.1.borrow().timers, t.0)?.repeats)
        });
        fields.add_field_method_set("repeats", |_, t, v: Value| {
            let Value::Boolean(repeats) = v else {
                return Err(bad("repeats must be boolean"));
            };
            timer_state_mut(&mut t.1.borrow_mut().timers, t.0)?.repeats = repeats;
            Ok(())
        });
        fields.add_field_method_get("state", |_, t| {
            Ok(if timer_state(&t.1.borrow().timers, t.0)?.started {
                "Started"
            } else {
                "Stopped"
            })
        });
        fields.add_field_method_get("hooks", |_, t| {
            Ok(timer_state(&t.1.borrow().timers, t.0)?.hooks.len())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("start", |_, t, args: MultiValue| {
            if !args.is_empty() {
                return Err(bad("start takes no arguments"));
            }
            let mut c = t.1.borrow_mut();
            let now = c.view.tick;
            let state = timer_state_mut(&mut c.timers, t.0)?;
            let next = due(now, state.interval)?;
            state.started = true;
            state.due = Some(next);
            state.version = state.version.wrapping_add(1);
            c.timers.enlist(t.0);
            Ok(())
        });
        methods.add_method("stop", |_, t, args: MultiValue| {
            if !args.is_empty() {
                return Err(bad("stop takes no arguments"));
            }
            let mut c = t.1.borrow_mut();
            let state = timer_state_mut(&mut c.timers, t.0)?;
            state.started = false;
            state.due = None;
            state.version = state.version.wrapping_add(1);
            c.timers.delist(t.0);
            Ok(())
        });
        methods.add_method("hook", |_, t, args: MultiValue| {
            if args.len() != 4 {
                return Err(bad("hook expects (id, receiver, callback, value)"));
            }
            let id = name(&args[0], "hook id must be string")?;
            // MMM's timer calls each hook as `fn(receiver, timer, hook)` when the receiver is a
            // truthy value, else `fn(timer, hook)`; `hook.argument` is the fourth argument as
            // given, nil included. A hook id the timer already has: `hook` returns false and the
            // first hook stays (`mmm_loader.dll`, static).
            let Value::Function(func) = &args[2] else {
                return Err(bad("hook callback must be function"));
            };
            let receiver = (!matches!(args[1], Value::Nil | Value::Boolean(false))).then(|| args[1].clone());
            let mut c = t.1.borrow_mut();
            if timer_state(&c.timers, t.0)?
                .hooks
                .iter()
                .any(|h| h.id == id)
            {
                return Ok(false);
            }
            let serial = c
                .timers
                .next_hook_serial
                .checked_add(1)
                .ok_or_else(|| bad("hook serial overflow"))?;
            c.timers.next_hook_serial = serial;
            let state = timer_state_mut(&mut c.timers, t.0)?;
            state.hooks.push(TimerHook {
                serial,
                id,
                func: func.clone(),
                receiver,
                value: args[3].clone(),
                errors: 0,
                active: true,
            });
            Ok(true)
        });
        methods.add_method("unhook", |_, t, args: MultiValue| {
            if args.len() > 1 {
                return Err(bad("unhook takes zero or one id"));
            }
            let id = args
                .front()
                .map(|v| name(v, "hook id must be string"))
                .transpose()?;
            let mut c = t.1.borrow_mut();
            let state = timer_state_mut(&mut c.timers, t.0)?;
            let before = state.hooks.len();
            if let Some(id) = id {
                state.hooks.retain(|h| h.id != id);
            } else {
                state.hooks.clear();
            }
            state.version = state.version.wrapping_add(1);
            // MMM's `unhook` answers whether it removed a hook.
            Ok(state.hooks.len() != before)
        });
        // Unknown fields are stored on the handle (see `handle_fields`).
        methods.add_meta_function(MetaMethod::Index, |_lua, (handle, key): (mlua::AnyUserData, Value)| {
            if let Some(value) = super::handle_fields::stored(&handle, &key)? {
                return Ok(value);
            }
            if let Value::String(s) = &key {
                handle.borrow::<Timer>()?.1.borrow_mut()
                    .unsupported(&format!("Timer.{}", s.to_string_lossy()));
            }
            Ok(Value::Nil)
        });
        methods.add_meta_function(MetaMethod::NewIndex, |lua, (handle, key, value): (mlua::AnyUserData, Value, Value)| {
            super::handle_fields::store(lua, &handle, key, value)
        });
    }
}

pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let class = lua.create_table()?;
    let c = ctx.clone();
    let make = lua.create_function(move |lua, args: MultiValue| {
        // Lua passes the class table as the first argument of __call.
        let args: Vec<Value> = args.into_iter().skip(1).collect();
        if !(2..=3).contains(&args.len()) {
            return Err(bad("constructor expects (id, seconds[, state])"));
        }
        let id = name(&args[0], "id must be string")?;
        let ticks = interval(&args[1])?;
        let started = match args.get(2) {
            None | Some(Value::Nil) => false,
            Some(Value::String(s)) if s.to_str()? == "Started" => true,
            Some(Value::String(s)) if s.to_str()? == "Stopped" => false,
            _ => return Err(bad("state must be Timer.State.Started or Stopped")),
        };
        let mut b = c.borrow_mut();
        let next = if started {
            Some(due(b.view.tick, ticks)?)
        } else {
            None
        };
        // Every `Timer(id, ...)` is a new, independent timer, whatever other timers carry the id
        // (MMM appends it to its list with no lookup: `mmm_loader.dll`, static). An older
        // handle keeps driving its own timer.
        let index = b.timers.timers.len();
        b.timers.timers.push(TimerState {
            id,
            interval: ticks,
            repeats: false,
            started,
            due: next,
            version: 0,
            hooks: Vec::new(),
        });
        b.timers.list.push(index);
        drop(b);
        lua.create_userdata(Timer(index, c.clone()))
    })?;
    let state = lua.create_table()?;
    state.set("Started", "Started")?;
    state.set("Stopped", "Stopped")?;
    class.set("State", state)?;
    let c = ctx.clone();
    class.set(
        "find",
        lua.create_function(move |lua, id: Value| {
            let id = name(&id, "find id must be string")?;
            // The first timer with the id on the loader's list.
            let found = {
                let b = c.borrow();
                b.timers.list.iter().copied().find(|&t| b.timers.timers[t].id == id)
            };
            found
                .map(|i| lua.create_userdata(Timer(i, c.clone())))
                .transpose()
        })?,
    )?;
    let c = ctx.clone();
    class.set(
        "getAll",
        lua.create_function(move |lua, args: MultiValue| {
            if !args.is_empty() {
                return Err(bad("getAll takes no arguments"));
            }
            let all = lua.create_table()?;
            let list = c.borrow().timers.list.clone();
            for (i, timer) in list.into_iter().enumerate() {
                all.set(i + 1, lua.create_userdata(Timer(timer, c.clone()))?)?;
            }
            Ok(all)
        })?,
    )?;
    let c = ctx.clone();
    class.set(
        "stopAll",
        lua.create_function(move |_, args: MultiValue| {
            if !args.is_empty() {
                return Err(bad("stopAll takes no arguments"));
            }
            let mut b = c.borrow_mut();
            for t in &mut b.timers.timers {
                t.started = false;
                t.due = None;
                t.version = t.version.wrapping_add(1);
            }
            b.timers.list.clear();
            Ok(())
        })?,
    )?;
    let mt = lua.create_table()?;
    mt.set("__call", make)?;
    let c = ctx.clone();
    mt.set(
        "__index",
        lua.create_function(move |lua, (_table, key): (Value, Value)| {
            if let Value::String(s) = &key {
                c.borrow_mut()
                    .unsupported(&format!("Timer.{}", s.to_string_lossy()));
            }
            stub(lua)
        })?,
    )?;
    class.set_metatable(Some(mt))?;
    lua.globals().raw_set("Timer", class)
}

/// Update due state before callbacks and keep no Ctx borrow across Lua calls.
pub(crate) fn fire_timers(lua: &Lua, ctx: &Shared, errors: &mut Vec<String>) {
    let mut firings = Vec::new();
    let mut finished = Vec::new();
    {
        let mut c = ctx.borrow_mut();
        let tick = c.view.tick;
        // In the list's order; a timer that stands on it twice fires once.
        let list = c.timers.list.clone();
        for (place, &index) in list.iter().enumerate() {
            let timer = &mut c.timers.timers[index];
            if !timer.started || !timer.due.is_some_and(|d| d <= tick) || list[..place].contains(&index) {
                continue;
            }
            if timer.repeats {
                timer.due = timer.due.and_then(|d| d.checked_add(timer.interval));
                if timer.due.is_none() {
                    timer.started = false;
                }
            } else {
                timer.started = false;
                timer.due = None;
                finished.push(index);
            }
            for (hook, h) in timer.hooks.iter().enumerate().filter(|(_, h)| h.active) {
                firings.push((
                    index,
                    hook,
                    h.serial,
                    timer.version,
                    h.func.clone(),
                    h.receiver.clone(),
                    h.value.clone(),
                    h.id.clone(),
                ));
            }
        }
        for index in finished {
            c.timers.delist(index);
        }
    }
    for (index, hook, serial, version, func, receiver, value, hook_id) in firings {
        let valid = {
            let c = ctx.borrow();
            c.timers.timers.get(index).is_some_and(|t| {
                t.version == version
                    && t.hooks
                        .get(hook)
                        .is_some_and(|h| h.serial == serial && h.active)
            })
        };
        if !valid {
            continue;
        }
        crate::sandbox::refill(lua);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let handle = lua.create_userdata(Timer(index, ctx.clone()))?;
            let hook = super::hook_object(lua, &hook_id, value)?;
            match receiver {
                Some(receiver) => func.call::<MultiValue>((receiver, handle, hook)),
                None => func.call::<MultiValue>((handle, hook)),
            }
        }));
        let err = match result {
            Ok(Ok(_)) => continue,
            Ok(Err(e)) => e.to_string(),
            Err(_) => "panic in timer callback".to_owned(),
        };
        let mut c = ctx.borrow_mut();
        let tick = c.view.tick;
        let mut tail = "";
        if let Some(h) = c
            .timers
            .timers
            .get_mut(index)
            .and_then(|t| t.hooks.iter_mut().find(|h| h.serial == serial))
        {
            h.errors += 1;
            if h.errors >= MAX_ERRORS {
                h.active = false;
                tail = " (disabled)";
            }
        }
        errors.push(format!(
            "timer {} hook {} at tick {tick}: {err}{tail}",
            index, hook
        ));
    }
}

#[cfg(test)]
mod tests;
