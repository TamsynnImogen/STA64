//! `Player`, relations, resources, `Game` and objectives.

use mlua::{Lua, MetaMethod, MultiValue, UserData, UserDataFields, UserDataMethods, UserDataRef, Value};
use sta_core::{Fixed, PlayerId};
use sta_sim::command::{CommandKind, Edit, TeamOp};
use sta_sim::view::Relation;
use sta_sim::TICK_HZ;

use super::{Ctx, Objective, ObjectiveState, PlayerNumbering, Shared};

/// A seat. Reads see the latest view.
pub(crate) struct Player {
    pub id: PlayerId,
    pub ctx: Shared,
}

/// A player from a number or a `Player` handle.
pub(crate) fn player_of(ctx: &Ctx, v: &Value) -> Option<PlayerId> {
    match v {
        Value::Integer(n) => u8::try_from(*n).ok().and_then(|n| ctx.player_numbering.decode(n)),
        Value::Number(n) if *n >= 0.0 && *n < 256.0
            && (ctx.player_numbering == PlayerNumbering::Slots || n.fract() == 0.0) => ctx.player_numbering.decode(*n as u8),
        Value::UserData(u) => u.borrow::<Player>().ok().map(|p| p.id),
        _ => None,
    }
}

fn relation_name(r: Relation) -> &'static str {
    match r {
        Relation::Ally => "Ally",
        Relation::Enemy => "Enemy",
        _ => "Neutral",
    }
}

/// The stock names, then the loader's Fleet Operations aliases of the same slots (`tritanium` is
/// latinum, `collectiveConnections` metal, `supply` biomatter; `mmm_loader.dll`, static).
pub(super) const RESOURCES: [(&str, u8); 7] = [
    ("dilithium", 0), ("latinum", 1), ("metal", 2), ("biomatter", 3), ("tritanium", 1), ("collectiveConnections", 2), ("supply", 3),
];

fn resources(lua: &Lua, p: &Player) -> mlua::Result<mlua::Table> {
    let t = lua.create_table()?;
    let mt = lua.create_table()?;
    let (c, id) = (p.ctx.clone(), p.id);
    mt.set(
        "__index",
        lua.create_function(move |lua, (_t, k): (Value, String)| {
            let c = c.borrow();
            let view = c.view.player(id);
            if k == "crew" {
                // The team's crew stock (SIM-54; this read the officers in use before).
                return Ok(Value::Number(view.and_then(|p| p.crew).map_or(0.0, |v| v.to_f32() as f64)));
            }
            match RESOURCES.iter().find(|(n, _)| *n == k) {
                Some((_, i)) => {
                    Ok(Value::Number(view.and_then(|p| p.resources.get(*i as usize)).map_or(0.0, |v| v.to_f32() as f64)))
                }
                // Only the entity container has officers; the team's has no such name (nil).
                None if k == "officers" => Ok(Value::Nil),
                None => {
                    drop(c);
                    super::stub_member(lua, "resources", Value::String(lua.create_string(&k)?))
                }
            }
        })?,
    )?;
    let (c, id) = (p.ctx.clone(), p.id);
    mt.set(
        "__newindex",
        lua.create_function(move |_, (_t, k, v): (Value, String, f64)| {
            let mut c = c.borrow_mut();
            match RESOURCES.iter().find(|(n, _)| *n == k) {
                Some((_, i)) => c.edit(Edit::Cargo(id, *i, Fixed::from_f64(v))),
                // SIM-54: the crew stock.
                None if k == "crew" && v.is_finite() => {
                    super::edit_feedback::queue(&mut c, "Player.resources.crew", Edit::TeamCrew(id, Fixed::from_f64(v)))?;
                }
                None => c.unsupported(&format!("resources.{k} = x")),
            }
            Ok(())
        })?,
    )?;
    t.set_metatable(Some(mt))?;
    Ok(t)
}

impl UserData for Player {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("number", |_, p| Ok(p.ctx.borrow().player_numbering.encode(p.id)));
        // MMM's `name` is the team's name, a team value every handle sees; `name = s` sets it and the
        // name the debriefing shows (`mmm_loader.dll`, static). STA64's debriefing does not list
        // team names; a seat no script named reads `Player <n>`.
        f.add_field_method_get("name", |_, p| {
            let c = p.ctx.borrow();
            Ok(c.player_names.get(&p.id).cloned()
                .unwrap_or_else(|| format!("Player {}", c.player_numbering.encode(p.id).unwrap_or(p.id.0))))
        });
        f.add_field_method_set("name", |_, p, name: Value| {
            let mut c = p.ctx.borrow_mut();
            match name {
                Value::String(s) => {
                    c.player_names.insert(p.id, s.to_str()?.to_owned());
                }
                _ => return Err(mlua::Error::runtime("Player.name requires a string")),
            }
            Ok(())
        });
        f.add_field_method_get("race", |_, p| Ok(seat_race(&p.ctx.borrow(), p.id)));
        // The seat's team and minimap colour (`script_draw`).
        f.add_field_method_get("color", |lua, p| super::script_draw::colour(lua, &p.ctx, p.id));
        f.add_field_method_set("color", |_, p, value: Value| super::script_draw::set_colour(&p.ctx, p.id, &value));
        // MMM's `useWormholes = b` writes the same team switch as Armada II's
        // `EnableWormholeTravel(team, b)` (`mmm_loader.dll` and the Armada II engine, static), and
        // reads that switch: what the sim keeps, after a write in the tick it was made. A value
        // that is no boolean writes nothing and is kept on this handle.
        f.add_field_method_get("useWormholes", |_, p| {
            let c = p.ctx.borrow();
            Ok(c.roots.travel_written(p.id, c.view.tick).unwrap_or_else(|| c.view.script_reads.wormhole_travel(p.id)))
        });
        f.add_field_function_set("useWormholes", |lua, this: mlua::AnyUserData, value: Value| {
            if let Value::Boolean(on) = value {
                let p = this.borrow::<Player>()?;
                let mut c = p.ctx.borrow_mut();
                super::edit_feedback::queue(&mut c, "Player.useWormholes", Edit::Wormhole(sta_sim::command::WormholeEdit::Travel(p.id, on)))?;
                let tick = c.view.tick;
                c.roots.write_travel(p.id, tick, on);
                return Ok(());
            }
            super::handle_fields::store(lua, &this, Value::String(lua.create_string("useWormholes")?), value)
        });
        // `Player.race = Race.find(...)` (SIM-54): the seat's race, kept and shown by the sim; the sim
        // refuses a name no unit carries. Rules that read a seat's race (build interface, forced
        // setup race of the local seat) are not modelled: not measured beyond the executable, static.
        f.add_field_method_set("race", |_, p, value: Value| {
            let mut c = p.ctx.borrow_mut();
            match super::race::race_name(&value) {
                Some(name) => super::edit_feedback::queue(&mut c, "Player.race", Edit::PlayerRace(p.id, name))?,
                None => c.unsupported("Player.race = non-race"),
            }
            Ok(())
        });
        // MMM's `isAI` is true for an AI team whose AI is switched on, and `isAI = b` sets both
        // flags to `b` and the seat's lobby kind to a computer or a human seat (read from the
        // loader source). The AI hub applies the write with the script's other AI requests, and
        // the simulation takes it as `Edit::AiTeam` (Armada II family).
        f.add_field_method_get("isAI", |_, p| {
            let mut c = p.ctx.borrow_mut();
            Ok(match super::state_queries::ai_state(&c, p.id) {
                Some((_, on)) => on,
                None => {
                    c.unsupported("Player.isAI: the host attached no AI hub");
                    false
                }
            })
        });
        f.add_field_method_set("isAI", |_, p, value: Value| {
            let Value::Boolean(on) = value else {
                return Err(mlua::Error::runtime("Player.isAI requires a boolean"));
            };
            let mut c = p.ctx.borrow_mut();
            if on && c.ai_hub.as_ref().is_some_and(|hub| !hub.runs(p.id)) {
                // The seat has no AI here (a human's): handing it to the AI is not supported.
                c.unsupported("Player.isAI = true on a seat without an AI");
            }
            c.ai_requests.push(sta_ai::AiRequest::SeatAi(p.id, on));
            // The simulation keeps the flag for the computer seats' idle rules (`sta_sim::ai_team`).
            if c.content.as_ref().is_some_and(|db| db.profile().is_armada2()) {
                c.edit(Edit::AiTeam { seat: p.id, ai: on, lobby: true });
            }
            Ok(())
        });
        // The seat's lobby kind from the shared game setup, the same on every peer; MMM answers
        // the engine's number for it, which `SlotType.*` shares (read from the loader source and
        // the executable, static).
        f.add_field_method_get("slotType", |_, p| {
            let c = p.ctx.borrow();
            Ok(c.slot_kinds.iter().find(|(id, _)| *id == p.id).map_or(super::SlotKind::None, |(_, k)| *k).number())
        });
        // SIM-54. Both are raw field writes in the Roots engine (read from the executable,
        // static): `maxOfficers` is the officer limit before the race multiplier (the cap is
        // `floor(maxOfficerMultiplier * limit)` of the seat's current race), `maxCrew` the crew
        // capacity, which later capacity changes (stations, planets) then shift by their delta.
        f.add_field_method_get("maxOfficers", |_, p| {
            let c = p.ctx.borrow();
            let limit = c.view.attrs.seats.iter().find(|s| s.player == p.id).and_then(|s| s.officer_limit);
            Ok(limit.or_else(|| c.view.player(p.id).map(|v| v.officers[1])).map_or(0.0, |v| v.to_f32() as f64))
        });
        f.add_field_method_get("maxCrew", |_, p| {
            let c = p.ctx.borrow();
            Ok(c.view.attrs.seats.iter().find(|s| s.player == p.id).and_then(|s| s.crew_capacity).map_or(0.0, |v| v.to_f32() as f64))
        });
        for name in ["maxOfficers", "maxCrew"] {
            f.add_field_method_set(name, move |_, p, value: f64| {
                let mut c = p.ctx.borrow_mut();
                if !value.is_finite() {
                    return Err(mlua::Error::runtime(format!("Player.{name} requires a finite number")));
                }
                let seat = c.view.attrs.seats.iter().find(|s| s.player == p.id).cloned();
                // `maxOfficers` is a whole number in the loader, stored as written, negative
                // values included (read from its source): the fraction is dropped.
                let value = if name == "maxOfficers" { value.trunc() } else { value };
                let value = Fixed::from_f64(value.clamp(-1.0e9, 1.0e9));
                if name == "maxOfficers" {
                    // Assigning the limit already in force changes nothing and is not sent. A seat
                    // with no officer limit yet takes the value, as the engine's raw write does.
                    if seat.and_then(|s| s.officer_limit) != Some(value) {
                        super::edit_feedback::queue(&mut c, "Player.maxOfficers", Edit::MaxOfficers(p.id, value))?;
                    }
                } else if seat.and_then(|s| s.crew_capacity) != Some(value) {
                    super::edit_feedback::queue(&mut c, "Player.maxCrew", Edit::TeamPool(p.id, TeamOp::CapacityRaw, value))?;
                }
                Ok(())
            });
        }
        f.add_field_method_get("resources", resources);
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("getRelation", |_, p, other: Value| {
            let c = p.ctx.borrow();
            Ok(match player_of(&c, &other) {
                Some(o) => relation_name(c.relation(p.id, o)),
                None => "Neutral",
            })
        });
        m.add_method("setRelation", |_, p, (other, rel): (Value, String)| {
            let mut c = p.ctx.borrow_mut();
            let rel = match rel.as_str() {
                "Ally" => Relation::Ally,
                "Enemy" => Relation::Enemy,
                _ => Relation::Neutral,
            };
            if let Some(o) = player_of(&c, &other) {
                super::set_relation::queue(&mut c, "Player.setRelation", p.id, o, rel)?;
            }
            Ok(())
        });
        // Roots' loader also binds `racePostLoad(race)`: the race write of `race = r` (the team's race,
        // the debriefing's and, for a human seat, the mission race and the game setup's) without
        // rebuilding the interface; nil does nothing (`mmm_loader.dll`, read from the executable,
        // static). STA64 does not rebuild the interface on `race = r` either.
        m.add_method("racePostLoad", |_, p, race: Value| {
            if race.is_nil() {
                return Ok(());
            }
            let mut c = p.ctx.borrow_mut();
            match super::race::race_name(&race) {
                Some(name) => super::edit_feedback::queue(&mut c, "Player.racePostLoad", Edit::PlayerRace(p.id, name))?,
                None => return Err(mlua::Error::runtime("Player:racePostLoad requires a Race")),
            }
            Ok(())
        });
        m.add_method("getAmountTraded", |_, p, args: MultiValue| super::roots_fields::amount_traded(&p.ctx, p.id, &args));
        m.add_method("loadAIP", |_, p, name: Option<String>| {
            let mut c = p.ctx.borrow_mut();
            c.ai_requests.push(sta_ai::AiRequest::Load(p.id, name.unwrap_or_default()));
            Ok(())
        });
        m.add_meta_method(MetaMethod::Eq, |_, p, o: UserDataRef<Player>| Ok(p.id == o.id));
        m.add_meta_method(MetaMethod::ToString, |_, p, ()| Ok(format!("Player#{}", p.id.0)));
        super::handle_fields::add(m, "player");
    }
}

/// One objective, by id.
struct ObjectiveHandle {
    id: u32,
    ctx: Shared,
}

impl ObjectiveHandle {
    fn with<R>(&self, f: impl FnOnce(&mut Objective) -> R) -> Option<R> {
        self.ctx.borrow_mut().objectives.iter_mut().find(|o| o.id == self.id).map(f)
    }
}

impl UserData for ObjectiveHandle {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("id", |_, o| Ok(o.id));
        f.add_field_method_get("title", |_, o| Ok(o.with(|o| o.title.clone())));
        f.add_field_method_set("title", |_, o, t: String| { let _ = o.with(|o| o.title = t); Ok(()) });
        // The loader's `text` is the objective's line, which STA64 keeps as its title
        // (`mmm_loader.dll`, read from its source, static).
        f.add_field_method_get("text", |_, o| Ok(o.with(|o| o.title.clone())));
        f.add_field_method_set("text", |_, o, t: String| { let _ = o.with(|o| o.title = t); Ok(()) });
        f.add_field_method_get("description", |_, o| Ok(o.with(|o| o.description.clone())));
        f.add_field_method_set("description", |_, o, t: String| { let _ = o.with(|o| o.description = t); Ok(()) });
        f.add_field_method_get("state", |_, o| {
            Ok(o.with(|o| match o.state {
                ObjectiveState::Active => "active",
                ObjectiveState::Complete => "complete",
                ObjectiveState::Failed => "failed",
            }))
        });
        f.add_field_method_set("state", |_, o, value: Value| {
            let state = match value {
                Value::Boolean(true) => ObjectiveState::Complete,
                Value::Boolean(false) => ObjectiveState::Active,
                Value::String(s) => match s.to_str()?.as_ref() {
                    "active" => ObjectiveState::Active,
                    "complete" => ObjectiveState::Complete,
                    "failed" => ObjectiveState::Failed,
                    _ => return Err(mlua::Error::runtime("unknown objective state")),
                },
                _ => return Err(mlua::Error::runtime("objective state must be boolean or state name")),
            };
            let _ = o.with(|o| o.state = state);
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("complete", |_, o, _: MultiValue| { let _ = o.with(|o| o.state = ObjectiveState::Complete); Ok(()) });
        m.add_method("fail", |_, o, _: MultiValue| { let _ = o.with(|o| o.state = ObjectiveState::Failed); Ok(()) });
        m.add_meta_method(MetaMethod::Index, |lua, _, key: Value| super::stub_member(lua, "objective", key));
    }
}

/// `Objectives.objectives`: the list.
struct ObjectiveList(Shared);

fn objective_at(lua: &Lua, ctx: &Shared, index: i64) -> mlua::Result<Value> {
    let id = index.checked_sub(1).and_then(|i| usize::try_from(i).ok())
        .and_then(|i| ctx.borrow().objectives.get(i).map(|o| o.id));
    match id {
        Some(id) => Ok(Value::UserData(lua.create_userdata(ObjectiveHandle { id, ctx: ctx.clone() })?)),
        None => Ok(Value::Nil),
    }
}

impl UserData for ObjectiveList {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("count", |_, l| Ok(l.0.borrow().objectives.len()));
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("add", |lua, l, args: MultiValue| {
            // `add(title)` or `add{ title = , description = }`, with or
            // without a leading `self`.
            let arg = args.iter().rev().find(|v| matches!(v, Value::String(_) | Value::Table(_))).cloned();
            let (title, description) = match arg {
                Some(Value::String(s)) => (s.to_string_lossy(), String::new()),
                Some(Value::Table(t)) => (
                    t.get::<Option<String>>("title")?.unwrap_or_default(),
                    t.get::<Option<String>>("description")?.unwrap_or_default(),
                ),
                _ => (String::new(), String::new()),
            };
            let mut c = l.0.borrow_mut();
            let id = c.next_objective_id.checked_add(1).ok_or_else(|| mlua::Error::runtime("objective ids exhausted"))?;
            c.next_objective_id = id;
            c.objectives.push(Objective { id, title, description, state: ObjectiveState::Active });
            c.objectives_attention += 1;
            drop(c);
            lua.create_userdata(ObjectiveHandle { id, ctx: l.0.clone() })
        });
        m.add_method("get", |lua, l, i: i64| objective_at(lua, &l.0, i));
        m.add_meta_method(MetaMethod::Len, |_, l, ()| Ok(l.0.borrow().objectives.len()));
        m.add_meta_method(MetaMethod::Index, |lua, l, key: Value| match key {
            Value::Integer(i) => objective_at(lua, &l.0, i),
            Value::Number(n) if n.is_finite() && n.fract() == 0.0 => objective_at(lua, &l.0, n as i64),
            Value::Number(_) => Ok(Value::Nil),
            key => super::stub_member(lua, "objectives", key),
        });
    }
}

/// `Objectives`.
struct Objectives(Shared);

impl UserData for Objectives {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("objectives", |lua, o| lua.create_userdata(ObjectiveList(o.0.clone())));
        f.add_field_method_get("count", |_, o| Ok(o.0.borrow().objectives.len()));
        f.add_field_method_get("visible", |_, o| Ok(o.0.borrow().objectives_visible));
        f.add_field_method_set("visible", |_, o, v: bool| {
            let mut c = o.0.borrow_mut();
            c.objectives_visible = v;
            c.objectives_attention += u64::from(v);
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_function("load", |lua, mut args: MultiValue| {
            let ctx = args.front().and_then(|v| v.as_userdata())
                .and_then(|u| u.borrow::<Objectives>().ok()).map(|o| o.0.clone());
            let ctx = match ctx {
                Some(c) => { args.pop_front(); c },
                None => lua.globals().raw_get::<mlua::AnyUserData>("Objectives")?.borrow::<Objectives>()?.0.clone(),
            };
            if args.len() != 1 { return Err(mlua::Error::runtime("Objectives.load expects one file name")); }
            match args.front() {
                Some(Value::String(name)) => super::objectives::load(&ctx, name.to_str()?.as_ref()),
                _ => Err(mlua::Error::runtime("Objectives.load expects a file name")),
            }
        });
        // `Objectives.show = b` (not a property of the loader's class) is stored, as any unknown
        // field is, and changes nothing.
        super::handle_fields::add(m, "Objectives");
    }
}

pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let g = lua.globals();

    // `Player(n)` and `Player.get(n)`.
    let class = lua.create_table()?;
    class.set("Relation", g.raw_get::<Value>("Relation")?)?;
    let c = ctx.clone();
    let get = lua.create_function(move |lua, args: MultiValue| {
        let n = { let c = c.borrow(); args.iter().rev().find_map(|v| player_of(&c, v)) };
        match n {
            Some(id) => Ok(Value::UserData(lua.create_userdata(Player { id, ctx: c.clone() })?)),
            None => Ok(Value::Nil),
        }
    })?;
    class.set("get", get.clone())?;
    let mt = lua.create_table()?;
    mt.set("__call", get)?;
    class.set_metatable(Some(mt))?;
    g.raw_set("Player", class)?;

    g.raw_set("Objectives", lua.create_userdata(Objectives(ctx.clone()))?)?;

    // `Game`: read-only fields from the context.
    let game = lua.create_table()?;
    let gmt = lua.create_table()?;
    let c = ctx.clone();
    gmt.set(
        "__index",
        lua.create_function(move |lua, (_t, k): (Value, String)| {
            let b = c.borrow();
            Ok(match k.as_str() {
                "time" => Value::Number(b.view.tick as f64 / TICK_HZ as f64),
                "localSlot" => Value::Integer(b.seat.0 as i64),
                "localPlayer" => {
                    let id = b.seat;
                    drop(b);
                    Value::UserData(lua.create_userdata(Player { id, ctx: c.clone() })?)
                }
                "seed" => Value::Integer(b.seed as i64),
                "isHost" => Value::Boolean(true),
                // The loader's getter answers false whatever the setting (`mmm_loader.dll`, static).
                "allowSave" => Value::Boolean(false),
                "allowWarp" => Value::Boolean(b.game_switches[0]),
                "ferengiCanSteal" => Value::Boolean(b.game_switches[1]),
                "ferengiCanTrade" => Value::Boolean(b.game_switches[2]),
                // MMM answers the session's speed setting (read from the loader source): the
                // setting a script set (the sim's, or one this script queued this tick), else the
                // profile's default setting (`Rules::game_speed`).
                "gameSpeed" => Value::Integer(b.game_speed()),
                "updateTime" => Value::Number(b.roots.update_time),
                _ => {
                    drop(b);
                    super::stub_member(lua, "Game", Value::String(lua.create_string(&k)?))?
                }
            })
        })?,
    )?;
    // The loader's settable `Game` properties: `allowSave` is Armada II's `EnableSave` /
    // `DisableSave`, `allowWarp` writes the global `AllowWarp` sets, and the two Ferengi switches
    // are Armada II's `FerengiCanSteal` / `FerengiCanTrade` (`mmm_loader.dll`, static). Any other
    // name is stored on the table, as the loader stores an unknown field on its instance.
    let c = ctx.clone();
    gmt.set(
        "__newindex",
        lua.create_function(move |_, (t, k, v): (mlua::Table, Value, Value)| {
            use sta_sim::command::MissionSwitch;
            let name = match &k {
                Value::String(s) => s.to_str()?.to_owned(),
                _ => return t.raw_set(k, v),
            };
            if name == "updateTime" {
                let Some(seconds) = (match v { Value::Integer(n) => Some(n as f64), Value::Number(n) if !n.is_nan() => Some(n), _ => None }) else {
                    return Err(mlua::Error::runtime("Game.updateTime requires a number"));
                };
                c.borrow_mut().roots.update_time = seconds;
                return Ok(());
            }
            let switch = match name.as_str() {
                "allowSave" => None,
                "allowWarp" => Some((0, "Game.allowWarp", MissionSwitch::AllowWarp)),
                "ferengiCanSteal" => Some((1, "Game.ferengiCanSteal", MissionSwitch::FerengiSteal)),
                "ferengiCanTrade" => Some((2, "Game.ferengiCanTrade", MissionSwitch::FerengiTrade)),
                // The loader ignores a setting below one (read from its source); any other value
                // becomes the session's speed setting on every peer (`CommandKind::GameSpeed`).
                // The engine keeps the setting unclamped; STA64 saturates it at 65535.
                "gameSpeed" => {
                    let setting = match v {
                        Value::Integer(n) => n,
                        Value::Number(n) if !n.is_nan() => n as i64,
                        _ => return Err(mlua::Error::runtime("Game.gameSpeed requires a number")),
                    };
                    if setting >= 1 {
                        let setting = u16::try_from(setting).unwrap_or(u16::MAX);
                        let mut c = c.borrow_mut();
                        c.try_push(PlayerId::SCRIPT, CommandKind::GameSpeed(setting)).map_err(mlua::Error::runtime)?;
                        c.game_speed_written = Some(setting);
                    }
                    return Ok(());
                }
                "time" | "localSlot" | "localPlayer" | "seed" | "isHost" => {
                    c.borrow_mut().unsupported(&format!("Game.{name} = x (read-only here)"));
                    return Ok(());
                }
                _ => return t.raw_set(k, v),
            };
            let Value::Boolean(on) = v else {
                return Err(mlua::Error::runtime(format!("Game.{name} requires a boolean")));
            };
            let mut c = c.borrow_mut();
            match switch {
                None => c.save_enabled = on,
                Some((i, label, which)) => {
                    super::edit_feedback::queue(&mut c, label, Edit::MissionSwitch(which, on))?;
                    c.game_switches[i] = on;
                }
            }
            Ok(())
        })?,
    )?;
    game.set_metatable(Some(gmt))?;
    g.raw_set("Game", game)?;
    Ok(())
}

/// A seat's race: the one the sim keeps for it, else that of its first unit that has one ("" for none).
pub(crate) fn seat_race(c: &Ctx, id: PlayerId) -> String {
    if let Ok(i) = c.view.attrs.player_races.binary_search_by_key(&id, |r| r.0) {
        return c.view.attrs.player_races[i].1.clone();
    }
    c.view.units.iter().filter(|u| u.owner == id).find_map(|u| c.def(u).map(|d| d.race.clone()).filter(|r| !r.is_empty())).unwrap_or_default()
}
