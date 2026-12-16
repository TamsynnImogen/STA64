//! Bounded `TextInput:hook` bridge for mission text events.
//!
//! This accepts the six-argument tutorial call shape (including the colon
//! receiver): id, receiver table, callback, caller argument, Lua pattern.
//! Matching uses the Lua `string.find` captured at install, and dispatch is
//! limited to the mission seat's accepted sim events. `unhook(id)` is an
//! explicit bridge extension; native MMM timing is not inferred here.

use std::collections::BTreeSet;

use mlua::{Function, Lua, MultiValue, Table, UserData, UserDataMethods, Value};
use sta_core::PlayerId;
use sta_sim::SimEvent;

use super::Shared;

const MAX_PATTERN_BYTES: usize = 4096;
const MAX_ERRORS: u32 = 5;

struct Hook {
    serial: u64,
    id: String,
    receiver: Table,
    callback: Function,
    argument: Value,
    pattern: String,
    errors: u32,
    active: bool,
}

#[derive(Default)]
pub(crate) struct Store {
    hooks: Vec<Hook>,
    next_serial: u64,
    find: Option<Function>,
    seen_tick: Option<u64>,
    seen: BTreeSet<(PlayerId, u32)>,
}

struct TextInput(Shared);

/// A pattern a script gives: a string of at most [`MAX_PATTERN_BYTES`] that `string.find` accepts
/// on an empty subject (later errors surface only on a matching event).
fn checked_pattern(ctx: &Shared, value: &Value) -> mlua::Result<String> {
    let pattern = string(value, "pattern")?;
    if pattern.len() > MAX_PATTERN_BYTES {
        return Err(bad("pattern exceeds 4096 bytes"));
    }
    let find = ctx.borrow().text_input.find.clone().expect("string.find captured at install");
    find.call::<Value>(("", pattern.as_str()))?;
    Ok(pattern)
}

/// The hook object of hook `serial`: `pattern` reads and writes the hook's pattern (the pattern it
/// had when the object was made, once the hook is gone).
fn hook_object(lua: &Lua, ctx: &Shared, serial: u64, id: &str, pattern: String, argument: Value) -> mlua::Result<Table> {
    let (get_ctx, set_ctx) = (ctx.clone(), ctx.clone());
    super::live_hook_object(
        lua,
        id,
        argument,
        "pattern",
        move |lua| {
            let now = get_ctx.borrow().text_input.hooks.iter().find(|h| h.serial == serial).map(|h| h.pattern.clone());
            Ok(Value::String(lua.create_string(now.as_deref().unwrap_or(&pattern))?))
        },
        move |_, v| {
            let pattern = checked_pattern(&set_ctx, &v)?;
            if let Some(h) = set_ctx.borrow_mut().text_input.hooks.iter_mut().find(|h| h.serial == serial) {
                h.pattern = pattern;
            }
            Ok(())
        },
    )
}

fn bad(message: &str) -> mlua::Error {
    mlua::Error::runtime(format!("TextInput: {message}"))
}

fn string(value: &Value, name: &str) -> mlua::Result<String> {
    match value {
        Value::String(s) => Ok(s.to_str()?.to_owned()),
        _ => Err(bad(&format!("{name} must be a UTF-8 string"))),
    }
}

impl UserData for TextInput {
    /// `TextInput.hooks`: a new table each read of the active hooks by id, each with `id`,
    /// `argument` and `pattern` (`mmm_loader.dll`, static).
    fn add_fields<F: mlua::UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("hooks", |lua, input| {
            let rows: Vec<(u64, String, Value, String)> = input.0.borrow().text_input.hooks.iter()
                .filter(|h| h.active)
                .map(|h| (h.serial, h.id.clone(), h.argument.clone(), h.pattern.clone()))
                .collect();
            let t = lua.create_table()?;
            for (serial, id, argument, pattern) in rows {
                t.raw_set(id.clone(), hook_object(lua, &input.0, serial, &id, pattern, argument)?)?;
            }
            Ok(t)
        });
        // The line being typed and whether the chat box is open are each client's own input
        // state (read from the executable, static), which lockstep mission Lua cannot read: they
        // answer "" and false on every peer. Finished lines reach scripts through `hook`.
        f.add_field_method_get("text", |_, _| Ok(""));
        f.add_field_method_get("active", |_, _| Ok(false));
        // `prompt` reads "" in the loader whatever was written; a write changes the chat box's prompt
        // on a client whose box is open then, and on no other (read from the executable, static):
        // a presentation request each client applies to its own box.
        f.add_field_method_get("prompt", |_, _| Ok(""));
        f.add_field_method_set("prompt", |_, input, prompt: Value| {
            let Value::String(prompt) = prompt else {
                return Err(bad("prompt requires a string"));
            };
            let text = prompt.to_str()?.to_owned();
            input.0.borrow_mut().edit(sta_sim::command::Edit::Present(sta_sim::present::Presentation::ChatPrompt { text }));
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("hook", |_, input, args: MultiValue| {
            // The loader also takes the four-argument form, with no pattern ("", which matches any
            // text; `mmm_loader.dll`, static).
            if !matches!(args.len(), 4 | 5) {
                return Err(bad("hook expects (id, receiverTable, callback, argument[, pattern])"));
            }
            let id = string(&args[0], "id")?;
            let Value::Table(receiver) = &args[1] else {
                return Err(bad("receiver must be a table"));
            };
            let Value::Function(callback) = &args[2] else {
                return Err(bad("callback must be a function"));
            };
            if input.0.borrow().text_input.hooks.iter().any(|hook| hook.id == id && hook.active) {
                return Err(bad("duplicate hook id"));
            }
            let pattern = match args.get(4) {
                Some(p) => checked_pattern(&input.0, p)?,
                None => String::new(),
            };
            let mut c = input.0.borrow_mut();
            let store = &mut c.text_input;
            let serial = store
                .next_serial
                .checked_add(1)
                .ok_or_else(|| bad("hook serials exhausted"))?;
            store.hooks.push(Hook {
                serial,
                id,
                receiver: receiver.clone(),
                callback: callback.clone(),
                argument: args[3].clone(),
                pattern,
                errors: 0,
                active: true,
            });
            store.next_serial = serial;
            Ok(())
        });
        methods.add_method("unhook", |_, input, args: MultiValue| {
            if args.len() != 1 {
                return Err(bad("unhook expects one id"));
            }
            let id = string(&args[0], "id")?;
            input.0.borrow_mut().text_input.hooks.retain(|hook| hook.id != id);
            Ok(())
        });
    }
}

pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let find: Function = lua.globals().get::<Table>("string")?.get("find")?;
    let input = lua.create_userdata(TextInput(ctx.clone()))?;
    ctx.borrow_mut().text_input.find = Some(find);
    lua.globals().raw_set("TextInput", input)
}

fn error(result: Result<mlua::Result<Value>, Box<dyn std::any::Any + Send>>) -> Result<Value, String> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("panic in TextInput hook".to_owned()),
    }
}

/// Snapshot hook serials for the entire event batch, then check cancellation
/// before each match/callback. A consumed `(player,seq)` cannot fire again on
/// another `think` at this view tick, including after a Lua error.
pub(crate) fn fire(lua: &Lua, ctx: &Shared, errors: &mut Vec<String>) {
    let (events, serials, find, tick) = {
        let mut c = ctx.borrow_mut();
        let tick = c.view.tick;
        let seat = c.seat;
        let events = c.pass_events.clone();
        let store = &mut c.text_input;
        if store.seen_tick != Some(tick) {
            store.seen_tick = Some(tick);
            store.seen.clear();
        }
        let serials = store
            .hooks
            .iter()
            .filter(|h| h.active)
            .map(|h| h.serial)
            .collect::<Vec<_>>();
        let eligible = events
            .into_iter()
            .filter_map(|event| match event {
                SimEvent::MissionText { player, seq, text }
                    if player.is_player()
                        && player == seat
                        && text.len() <= sta_sim::command::MAX_MISSION_TEXT_BYTES
                        && store.seen.insert((player, seq)) =>
                {
                    Some(text)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        (eligible, serials, store.find.clone(), tick)
    };
    let Some(find) = find else { return };
    for text in events {
        for &serial in &serials {
            let hook = {
                let c = ctx.borrow();
                c.text_input
                    .hooks
                    .iter()
                    .find(|h| h.serial == serial && h.active)
                    .map(|h| {
                        (
                            h.id.clone(),
                            h.receiver.clone(),
                            h.callback.clone(),
                            h.argument.clone(),
                            h.pattern.clone(),
                        )
                    })
            };
            let Some((id, receiver, callback, argument, pattern)) = hook else {
                continue;
            };
            crate::sandbox::refill(lua);
            let matched = error(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                find.call::<Value>((text.as_str(), pattern.as_str()))
            })));
            let result = match matched {
                Ok(Value::Nil) => continue,
                Ok(_) => error(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    callback.call::<Value>((receiver, text.as_str(), hook_object(lua, ctx, serial, &id, pattern.clone(), argument)?))
                }))),
                Err(err) => Err(err),
            };
            if let Err(err) = result {
                let disabled = {
                    let mut c = ctx.borrow_mut();
                    if let Some(h) = c.text_input.hooks.iter_mut().find(|h| h.serial == serial) {
                        h.errors += 1;
                        h.active = h.errors < MAX_ERRORS;
                        !h.active
                    } else {
                        false
                    }
                };
                errors.push(format!(
                    "TextInput hook {id} serial {serial} at tick {tick}: {err}{}",
                    if disabled { " (disabled)" } else { "" }
                ));
            }
        }
    }
    let _ = lua; // The captured function and callbacks own their Lua VM handles.
}
