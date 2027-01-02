//! Roots Lua loader names on freighters, resource nodes, planets, orbital stations, storms,
//! utritium balls, nebulae and wormholes (#2028 batch R3, part 2). Each follows MMM's loader
//! (`mmm_loader.dll`, read from its source and binary, static) and the engine field or routine it
//! reads (read from the executable, static). As in [`super::roots_production`], a name answers
//! only on the class the loader gives it; elsewhere it is a name the class does not have (stored
//! on the handle and read back):
//!
//! - freighters: `amount` and `resource` (a `Container.Type` number) are the hold, read and
//!   written raw (a write is a sim edit; `resource` takes the four stock resources, a write of
//!   another is counted); `spaceRemaining` is the hold for the resource held less the amount,
//!   `maxAmount` that hold, `getMaxAmount(r)` the hold for `r` (0 for crew, officers and anything
//!   past biomatter: the loader lets `r` run one past the array, which STA64 answers 0);
//!   `source` the node of its job, `station` the station whose berth it is bound for, and
//!   `droppingOff` true while it heads for that station, until it joins the line;
//! - resource nodes: `infinite` (read and written; a write is a sim edit), `miner` (the freighter
//!   working it) and `orbitalStation` (the finished orbital station on its orbit). In the loader
//!   every game object has them and anything but a node dereferences a null interface (the
//!   original crashes): STA64 answers nil and counts the call, as for `resources`;
//! - planets: `oldRace`, the race the planet last lived under: its holder's, or the holder's before while
//!   that one's people leave, nil when nobody ever held it, and `hasShields` (both read only);
//! - orbital stations: `orbitalOmega` (the bearing round the planet in radians, -pi to pi; a
//!   write moves the station there on its orbit) and `numberOfHoldingBeams` (the holding beams on
//!   it; a write sets the count raw, and later beams add to and leave it; the station stands still while
//!   the count is one or more);
//! - ion storms: `state` (`IonStorm.State`: Closed 0, Closing 1, Open 2, Opening 3) and
//!   `timeLeft` (the seconds left of its hold; a write sets them while it grows or holds); utritium
//!   balls: `timeLeft` (its life left; a write at or below zero ends it at the next update);
//! - utritium balls: `owner` (read only) is the ship whose weapon made the ball, traced back
//!   through balls, nil for a ball no weapon made or when that ship is gone; a ship, not a shot
//!   (shots have no handles in v1, #2124);
//! - nebulae: `allowConstruction`, the class's `canWeBuildInHere` until a script writes it (the write is
//!   read back only: the engine asks the switch as it makes the nebula, never later);
//! - wormholes: `name`, the gate's display name, "" until a script writes it (the engine keeps
//!   127 characters).
//!
//! `Mine.State` (Deploy 0, Detect 1, Chase 2) is bound; a mine is a shot in STA64, so no handle
//! names one and `Mine.state` has no object to answer on.
//!
//! Every write is a sim edit, saved with the match; it reads back at once (as the sim will keep
//! it), before the sim's view shows it.

use mlua::{AnyUserData, Lua, UserDataFields, Value};
use sta_core::{EntityId, Fixed};
use sta_sim::command::{Edit, FreighterHold, ScriptObjectWrite};
use sta_sim::mission_objects::FreighterRow;
use sta_sim::world::EntityKind;

use super::entity::Entity;
use super::entity_ref::EntityRef;
use super::roots_fields::{fixed, name};
use super::roots_production::{entity_or_nil, getter};
use super::{spawn, Ctx};

fn num(x: Fixed) -> f64 {
    f64::from(x.to_f32())
}

/// A number a field write needs, as the loader's binding converts it.
fn number(what: &str, v: &Value) -> mlua::Result<f64> {
    match v {
        Value::Integer(n) => Ok(*n as f64),
        Value::Number(n) if n.is_finite() => Ok(*n),
        _ => Err(mlua::Error::runtime(format!("{what} requires a finite number"))),
    }
}

fn hold(c: &mut Ctx, id: EntityId, label: &'static str, v: f64) {
    spawn::overlay_set(c, &EntityRef::Existing(id), label, spawn::Overlay::Num(v));
}

fn held(c: &Ctx, id: EntityId, label: &'static str) -> Option<f64> {
    spawn::overlay_num(c, &EntityRef::Existing(id), label)
}

/// `owner` of a utritium ball: the craft handle, or nil. `None` for anything that is no ball.
pub(super) fn ball_owner(lua: &Lua, e: &Entity) -> Option<mlua::Result<Value>> {
    let c = e.ctx.borrow();
    let id = e.key.id().filter(|&id| label_of(&c, id).as_deref() == Some("u_ball_obj"))?;
    let owner = c.view.mission_objects.field(id).and_then(|r| r.owner);
    Some(entity_or_nil(lua, e, &c, owner))
}

/// The class label of a live unit.
fn label_of(c: &Ctx, id: EntityId) -> Option<String> {
    if super::map_nebula::index(c, id).is_some() {
        return Some(super::map_nebula::NEBULA_CLASS.to_owned());
    }
    c.alive(id).and_then(|u| c.def(u)).map(|d| d.class.0.to_ascii_lowercase())
}

fn is_orbital(c: &Ctx, id: EntityId) -> bool {
    c.alive(id).and_then(|u| c.def(u)).is_some_and(sta_sim::production::orbit::is_orbital)
}

fn freighter(c: &Ctx, id: EntityId) -> Option<&FreighterRow> {
    c.view.mission_objects.freighter(id)
}

/// The loader's resource number (`Container.Type`) of a stock slot.
fn native(slot: u8) -> i64 {
    i64::from(slot) + 2
}

/// The hold of a freighter for the loader's resource number `r`.
fn max_of(row: Option<&FreighterRow>, r: i64) -> f64 {
    match (row, usize::try_from(r - 2)) {
        (Some(row), Ok(slot)) if slot < row.holds.len() => num(row.holds[slot]),
        _ => 0.0,
    }
}

fn resource(c: &Ctx, id: EntityId) -> i64 {
    held(c, id, "Freighter.resource").map_or_else(|| freighter(c, id).map_or(2, |r| native(r.resource)), |v| v as i64)
}

fn amount(c: &Ctx, id: EntityId) -> f64 {
    held(c, id, "Freighter.amount").unwrap_or_else(|| freighter(c, id).map_or(0.0, |r| num(r.amount)))
}

/// A field written on the class with this test: `write` on a live unit it applies to, the value
/// stored on the handle otherwise.
fn setter<F: UserDataFields<Entity>>(
    f: &mut F,
    key: &'static str,
    applies: fn(&Ctx, EntityId) -> bool,
    write: fn(&mut Ctx, EntityId, &Value) -> mlua::Result<()>,
) {
    f.add_field_function_set(key, move |lua, this: AnyUserData, v: Value| {
        let e = this.borrow::<Entity>()?;
        let id = e.with(|c, u| u.map(|u| u.id).or_else(|| e.key.id().filter(|&id| super::map_nebula::index(c, id).is_some())).filter(|&id| applies(c, id)));
        let Some(id) = id else {
            drop(e);
            return super::handle_fields::store(lua, &this, name(lua, key)?, v);
        };
        let ctx = e.ctx.clone();
        drop(e);
        write(&mut ctx.borrow_mut(), id, &v)
    });
}

/// A `ResourceInterface` name: `read` on a live node; nil and counted on anything else (the
/// original crashes); nil on a dead handle.
fn node_getter<F: UserDataFields<Entity>>(f: &mut F, key: &'static str, read: fn(&Lua, &Entity, &Ctx, EntityId) -> mlua::Result<Value>) {
    f.add_field_function_get(key, move |lua, this| {
        let e = this.borrow::<Entity>()?;
        let found = e.with(|c, u| u.map(|u| (u.id, c.def(u).is_some_and(EntityKind::mineable_def))));
        match found {
            None => Ok(Value::Nil),
            Some((id, true)) => read(lua, &e, &e.ctx.borrow(), id),
            Some((_, false)) => {
                e.ctx.borrow_mut().unsupported(&format!("ResourceInterface.{key} on an entity that is no resource node"));
                Ok(Value::Nil)
            }
        }
    });
}

/// The fields, on the `Entity` userdata.
pub(crate) fn add_entity_fields<F: UserDataFields<Entity>>(f: &mut F) {
    let freighters = |_: &Ctx, _: EntityId, l: &str| l == "freighter";
    getter(f, "amount", freighters, |_, _, c, id, _| Ok(Value::Number(amount(c, id))));
    setter(f, "amount", |c, id| label_of(c, id).as_deref() == Some("freighter"), |c, id, v| {
        let n = number("Freighter.amount", v)?;
        hold(c, id, "Freighter.amount", n.clamp(0.0, 1e9));
        c.edit(Edit::FreighterHold(id, FreighterHold::Amount(fixed(n))));
        Ok(())
    });
    getter(f, "resource", freighters, |_, _, c, id, _| Ok(Value::Integer(resource(c, id))));
    setter(f, "resource", |c, id| label_of(c, id).as_deref() == Some("freighter"), |c, id, v| {
        let n = number("Freighter.resource", v)?.trunc() as i64;
        match u8::try_from(n - 2) {
            Ok(slot) if slot < 4 => {
                hold(c, id, "Freighter.resource", n as f64);
                c.edit(Edit::FreighterHold(id, FreighterHold::Resource(slot)));
            }
            _ => c.unsupported("Freighter.resource = a resource no freighter hold carries (crew, officers or none)"),
        }
        Ok(())
    });
    getter(f, "spaceRemaining", freighters, |_, _, c, id, _| {
        Ok(Value::Number(max_of(freighter(c, id), resource(c, id)) - amount(c, id)))
    });
    getter(f, "maxAmount", freighters, |_, _, c, id, _| Ok(Value::Number(max_of(freighter(c, id), resource(c, id)))));
    getter(f, "getMaxAmount", freighters, |lua, e, _, id, _| {
        let ctx = e.ctx.clone();
        Ok(Value::Function(lua.create_function(move |_, (_, r): (Value, Value)| {
            let r = number("Freighter:getMaxAmount", &r)?.trunc() as i64;
            Ok(max_of(ctx.borrow().view.mission_objects.freighter(id), r))
        })?))
    });
    getter(f, "droppingOff", freighters, |_, _, c, id, _| Ok(Value::Boolean(freighter(c, id).is_some_and(|r| r.dropping_off))));
    getter(f, "source", freighters, |lua, e, c, id, _| entity_or_nil(lua, e, c, freighter(c, id).and_then(|r| r.source)));

    node_getter(f, "infinite", |_, _, c, id| {
        let view = c.view.mission_objects.node(id).is_some_and(|r| r.infinite);
        Ok(Value::Boolean(held(c, id, "ResourceInterface.infinite").map_or(view, |v| v != 0.0)))
    });
    f.add_field_function_set("infinite", |_, this: AnyUserData, v: Value| {
        let e = this.borrow::<Entity>()?;
        let found = e.with(|c, u| u.map(|u| (u.id, c.def(u).is_some_and(EntityKind::mineable_def))));
        let mut c = e.ctx.borrow_mut();
        match found {
            Some((id, true)) => {
                let on = !matches!(v, Value::Nil | Value::Boolean(false));
                hold(&mut c, id, "ResourceInterface.infinite", f64::from(u8::from(on)));
                c.edit(Edit::NodeInfinite(id, on));
            }
            Some((_, false)) => c.unsupported("ResourceInterface.infinite = x on an entity that is no resource node"),
            None => {}
        }
        Ok(())
    });
    node_getter(f, "miner", |lua, e, c, id| entity_or_nil(lua, e, c, c.view.mission_objects.node(id).and_then(|r| r.miner)));
    node_getter(f, "orbitalStation", |lua, e, c, id| entity_or_nil(lua, e, c, c.view.mission_objects.node(id).and_then(|r| r.orbital)));

    let planets = |_: &Ctx, _: EntityId, l: &str| l == "planet";
    getter(f, "oldRace", planets, |lua, e, c, id, _| {
        match c.view.mission_objects.last_race(id) {
            Some(race) => super::race::race_value(lua, &e.ctx, race.to_owned()),
            None => Ok(Value::Nil),
        }
    });
    // The raw flag: a planet-shield build item would set it (STA64 models none), a script may.
    getter(f, "hasShields", planets, |_, _, c, id, _| {
        let view = f64::from(u8::from(c.view.mission_objects.script.shields(id)));
        Ok(Value::Boolean(held(c, id, "Planet.hasShields").unwrap_or(view) != 0.0))
    });
    setter(f, "hasShields", |c, id| label_of(c, id).as_deref() == Some("planet"), |c, id, v| {
        let on = !matches!(v, Value::Nil | Value::Boolean(false));
        hold(c, id, "Planet.hasShields", f64::from(u8::from(on)));
        c.edit(Edit::ScriptObject(id, ScriptObjectWrite::PlanetShields(on)));
        Ok(())
    });

    getter(f, "orbitalOmega", |c, id, _| is_orbital(c, id), |_, _, c, id, _| {
        let view = c.view.mission_objects.orbital(id).map_or(0.0, |r| num(r.bearing));
        Ok(Value::Number(held(c, id, "PlanetMiningBase.orbitalOmega").unwrap_or(view)))
    });
    setter(f, "orbitalOmega", is_orbital, |c, id, v| {
        let a = number("PlanetMiningBase.orbitalOmega", v)?;
        if c.view.mission_objects.orbital(id).is_none() {
            c.unsupported("PlanetMiningBase.orbitalOmega = x on a station that is not on a planet's orbit");
            return Ok(());
        }
        // Read back as the sim keeps it: the same bearing, -pi to pi.
        let tau = std::f64::consts::TAU;
        let turned = a.rem_euclid(tau);
        hold(c, id, "PlanetMiningBase.orbitalOmega", if turned > std::f64::consts::PI { turned - tau } else { turned });
        c.edit(Edit::OrbitBearing(id, fixed(a)));
        Ok(())
    });
    getter(f, "numberOfHoldingBeams", |c, id, _| is_orbital(c, id), |_, _, c, id, _| {
        let view = c.view.mission_objects.holding_beams(id);
        Ok(Value::Integer(held(c, id, "PlanetMiningBase.numberOfHoldingBeams").map_or(view, |v| v as i64)))
    });
    setter(f, "numberOfHoldingBeams", is_orbital, |c, id, v| {
        let n = number("PlanetMiningBase.numberOfHoldingBeams", v)?.trunc().clamp(-1e9, 1e9) as i64;
        hold(c, id, "PlanetMiningBase.numberOfHoldingBeams", n as f64);
        c.edit(Edit::ScriptObject(id, ScriptObjectWrite::HoldingBeams(n)));
        Ok(())
    });

    let storms = |_: &Ctx, _: EntityId, l: &str| l == "ionstorm_obj";
    getter(f, "state", storms, |_, _, c, id, _| {
        // The phase of a storm no special weapon made is not handed to scripts: it reads open.
        Ok(Value::Integer(c.view.mission_objects.field(id).map_or(2, |r| i64::from(r.state))))
    });
    let fields = |_: &Ctx, _: EntityId, l: &str| l == "ionstorm_obj" || l == "u_ball_obj";
    getter(f, "timeLeft", fields, |_, _, c, id, _| {
        let view = match c.view.mission_objects.field(id) {
            Some(r) => num(r.time_left),
            // One no special weapon made: its data's life, as it would start.
            None => c.alive(id).and_then(|u| c.def(u)).and_then(|d| d.special_hazard).map_or(0.0, |h| h.lifetime as f64 / f64::from(sta_core::TICK_HZ)),
        };
        Ok(Value::Number(held(c, id, "IonStorm.timeLeft").unwrap_or(view)))
    });
    setter(f, "timeLeft", |c, id| matches!(label_of(c, id).as_deref(), Some("ionstorm_obj" | "u_ball_obj")), |c, id, v| {
        let t = number("IonStorm.timeLeft", v)?;
        match c.view.mission_objects.field(id) {
            None => c.unsupported("IonStorm.timeLeft = x on a storm no special weapon made (STA64 does not change its life)"),
            Some(r) if r.state == 1 => c.unsupported("IonStorm.timeLeft = x on a shrinking storm (the engine no longer reads it)"),
            Some(_) => {
                // Read back as the sim keeps it: none left below zero.
                hold(c, id, "IonStorm.timeLeft", t.clamp(0.0, 1e9));
                c.edit(Edit::FieldTimeLeft(id, fixed(t)));
            }
        }
        Ok(())
    });

    let nebulae = |_: &Ctx, _: EntityId, l: &str| l == "nebula_obj";
    getter(f, "allowConstruction", nebulae, |_, _, c, id, _| {
        let def = match super::map_nebula::index(c, id) {
            Some(i) => super::map_nebula::def(c, i),
            None => c.alive(id).and_then(|u| c.def(u)),
        };
        let data = def.and_then(|d| d.nebula_pathing).is_some_and(|p| p.build_inside);
        let written = match super::map_nebula::index(c, id) {
            Some(i) => c.map_nebulae.built_inside(i),
            None => held(c, id, "Nebula.allowConstruction").map(|v| v != 0.0).or_else(|| c.view.mission_objects.nebula_build(id)),
        };
        Ok(Value::Boolean(written.unwrap_or(data)))
    });
    setter(f, "allowConstruction", |c, id| label_of(c, id).as_deref() == Some("nebula_obj"), |c, id, v| {
        let on = !matches!(v, Value::Nil | Value::Boolean(false));
        // The engine asks the switch as it makes the nebula, never later, so the write is only read back.
        if let Some(i) = super::map_nebula::index(c, id) {
            c.map_nebulae.write_build(i, on);
            return Ok(());
        }
        hold(c, id, "Nebula.allowConstruction", f64::from(u8::from(on)));
        c.edit(Edit::ScriptObject(id, ScriptObjectWrite::AllowConstruction(on)));
        Ok(())
    });
}

/// A freighter's `station`, for the shared `station` name: `Some` on a freighter.
pub(crate) fn freighter_station(c: &Ctx, id: EntityId) -> Option<Option<EntityId>> {
    freighter(c, id).map(|r| r.station)
}

/// A wormhole's `name`: its display name, the one buffer the map file fills and a script write
/// replaces, raw text never looked up in a string table ("" when neither gave one; read from the
/// loader source and the executable, static). `None` for anything else.
pub(crate) fn gate_name(c: &Ctx, e: &Entity) -> Option<Vec<u8>> {
    let id = e.key.id().filter(|&id| label_of(c, id).as_deref() == Some("wormhole_obj"))?;
    if let Some(spawn::Overlay::Bytes(b)) = spawn::overlay_get(c, &EntityRef::Existing(id), "Wormhole.name") {
        return Some(b);
    }
    Some(c.view.mission_objects.gate_name(id).unwrap_or_default().to_vec())
}

/// `name = s` on a wormhole: its display name (the engine's buffer keeps 127 bytes). False for
/// anything else.
pub(crate) fn set_gate_name(c: &mut Ctx, e: &Entity, v: &Value) -> bool {
    let Some(id) = e.key.id().filter(|&id| label_of(c, id).as_deref() == Some("wormhole_obj")) else { return false };
    match v {
        Value::String(s) => {
            let text = sta_sim::mission_objects::cut_bytes(&s.as_bytes());
            spawn::overlay_set(c, &EntityRef::Existing(id), "Wormhole.name", spawn::Overlay::Bytes(text.clone()));
            c.edit(Edit::ScriptObject(id, ScriptObjectWrite::GateName(text)));
        }
        _ => c.unsupported("Wormhole.name = non-string"),
    }
    true
}

/// `IonStorm.State` and `Mine.State`.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    for (global, values) in [
        ("IonStorm", &[("Closed", 0), ("Closing", 1), ("Open", 2), ("Opening", 3)][..]),
        ("Mine", &[("Deploy", 0), ("Detect", 1), ("Chase", 2)][..]),
    ] {
        let states = lua.create_table()?;
        for (k, v) in values {
            states.raw_set(*k, *v)?;
        }
        let t = lua.create_table()?;
        t.raw_set("State", states)?;
        let meta = lua.create_table()?;
        meta.raw_set("__index", lua.create_function(move |lua, (_, k): (Value, Value)| super::stub_member(lua, global, k))?)?;
        t.set_metatable(Some(meta))?;
        g.raw_set(global, t)?;
    }
    Ok(())
}
