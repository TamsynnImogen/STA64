//! Roots Lua loader names on resource nodes, cargo ships, planets and colony ships (#2028 batch
//! R3, part 1). Each follows MMM's loader (`mmm_loader.dll`, read from its source and binary,
//! static) and the engine field or routine it reads. As in [`super::roots_production`], a name
//! answers only on the class the loader gives it; elsewhere it is a name the class does not have
//! (stored on the handle and read back):
//!
//! - any entity: `resources` is the node's resource container. Only a resource node has one: on
//!   anything else the loader dereferences a null interface (the original crashes), so STA64
//!   answers nil and counts the call. The container reads and writes what is left of each
//!   resource by its name (`dilithium`, `latinum`, `metal`, `biomatter`, with the loader's
//!   aliases `tritanium` for latinum, `collectiveConnections` for metal and `supply` for
//!   biomatter); a write is a sim edit. `crew` and `officers` start at 0 and hold what a script
//!   writes (nothing mines them);
//! - cargo ships: `cargoAmount` and `cargoName` (the goods' description key, "" for a resource or
//!   with an empty hold), `currentCargo` (the resource held, as a `Container.Type` number; 6, one
//!   past the last of them, with goods, and `Crew`, 0, with an empty hold), `full`, `maxCargo`,
//!   `nextCargo` (the resource its route loads or ships, 6 with goods or no route), `startStation` and `destinationStation` (the stations of its
//!   route, nil with none) and `trading` (on a goods route);
//! - planets: `colonyShip` (the ship colonizing it), `maxPopulation` (its level's cap),
//!   `population` (a write is `SetPlanetCivPop`'s edit), `populationLevel` (its class level, a
//!   `Planet.PopulationLevel` number);
//! - colony ships: `planet` (the planet of its order), `colonists` and `initialColonists`
//!   (whole numbers), `initialPopulation`. These are the counters of a colonize order; a ship
//!   with none reads nil for the planet and keeps what is written until an order takes over.
//!
//! A write reads back at once (as the sim will keep it), before the sim's view shows it.

use mlua::{AnyUserData, Lua, UserDataFields, Value};
use sta_core::{EntityId, Fixed};
use sta_sim::command::{ColonyCounter, Edit, ScriptObjectWrite, TradeResource};
use sta_sim::view::CargoShipRow;
use sta_sim::world::EntityKind;

use super::entity::Entity;
use super::entity_ref::EntityRef;
use super::spawn;
use super::roots_fields::{fixed, name};
use super::roots_production::{entity_or_nil, getter};
use super::{Ctx, Shared};

fn num(x: Fixed) -> f64 {
    f64::from(x.to_f32())
}

/// What the engine's cargo ships carry or load in place of a resource number when it is goods: the
/// number of resources (read from the executable, static).
const GOODS: i64 = 6;

/// The loader's resource number (`Container.Type`) of a traded resource.
fn native(r: TradeResource) -> i64 {
    match r {
        TradeResource::Crew => 0,
        TradeResource::Dilithium => 2,
        TradeResource::Latinum => 3,
        TradeResource::Metal => 4,
    }
}

fn cargo(c: &Ctx, id: EntityId) -> Option<&CargoShipRow> {
    c.view.mission_cargo.cargo_ship(id)
}

/// A number a field write needs, as the loader's binding converts it.
fn number(what: &str, v: &Value) -> mlua::Result<f64> {
    match v {
        Value::Integer(n) => Ok(*n as f64),
        Value::Number(n) if n.is_finite() => Ok(*n),
        _ => Err(mlua::Error::runtime(format!("{what} requires a finite number"))),
    }
}

/// A written field on the class with this label: `write` on a live unit of it, the value stored
/// on the handle otherwise.
fn setter<F: UserDataFields<Entity>>(f: &mut F, key: &'static str, label: &'static str, write: fn(&mut Ctx, EntityId, f64)) {
    f.add_field_function_set(key, move |lua, this: AnyUserData, v: Value| {
        let e = this.borrow::<Entity>()?;
        let id = e.with(|c, u| u.filter(|u| c.def(u).is_some_and(|d| d.class.0.eq_ignore_ascii_case(label))).map(|u| u.id));
        let Some(id) = id else {
            drop(e);
            return super::handle_fields::store(lua, &this, name(lua, key)?, v);
        };
        let n = number(key, &v)?;
        write(&mut e.ctx.borrow_mut(), id, n);
        Ok(())
    });
}

/// The largest value the sim keeps for these writes (its bounds).
const LIMIT: f64 = 1e9;

/// What a write reads back on the tick it was made, until the view shows it.
fn hold(c: &mut Ctx, id: EntityId, label: &'static str, v: f64) {
    spawn::overlay_set(c, &EntityRef::Existing(id), label, spawn::Overlay::Num(v));
}

/// The value written this tick, else the view's.
fn held(c: &Ctx, id: EntityId, label: &'static str, view: f64) -> f64 {
    spawn::overlay_num(c, &EntityRef::Existing(id), label).unwrap_or(view)
}

/// The read-back label of a node's resource slot.
const SLOT_LABELS: [&str; 4] = [
    "ResourceInterface.resources.dilithium",
    "ResourceInterface.resources.latinum",
    "ResourceInterface.resources.metal",
    "ResourceInterface.resources.biomatter",
];

fn counter_label(counter: ColonyCounter) -> &'static str {
    match counter {
        ColonyCounter::Colonists => "Colony.colonists",
        ColonyCounter::InitialColonists => "Colony.initialColonists",
        ColonyCounter::InitialPopulation => "Colony.initialPopulation",
    }
}

/// A colony counter: the order's, or the ship's own field while it has none.
fn counter(c: &Ctx, id: EntityId, slot: usize, of: fn(&sta_sim::view::ColonyShipRow) -> Fixed) -> f64 {
    let own = || c.view.mission_objects.script.colony(id).map(|v| v[slot]);
    c.view.mission_cargo.colony_ship(id).map(of).or_else(own).map_or(0.0, num)
}

/// A colony counter write.
fn colony(c: &mut Ctx, id: EntityId, counter: ColonyCounter, v: f64) {
    let kept = match counter {
        ColonyCounter::InitialPopulation => v.clamp(-LIMIT, LIMIT),
        _ => v.clamp(0.0, LIMIT),
    };
    hold(c, id, counter_label(counter), kept);
    c.edit(Edit::ColonyShip(id, counter, fixed(v)));
}

/// The fields, on the `Entity` userdata.
pub(crate) fn add_entity_fields<F: UserDataFields<Entity>>(f: &mut F) {
    f.add_field_function_get("resources", |lua, this| {
        let e = this.borrow::<Entity>()?;
        let found = e.with(|c, u| u.map(|u| (u.id, c.def(u).is_some_and(EntityKind::mineable_def))));
        match found {
            None => Ok(Value::Nil),
            Some((id, true)) => resources(lua, &e.ctx, id),
            Some((_, false)) => {
                e.ctx.borrow_mut().unsupported("Entity.resources on an entity that is no resource node");
                Ok(Value::Nil)
            }
        }
    });

    let ship = |_: &Ctx, _: EntityId, l: &str| l == "cargo_ship";
    getter(f, "cargoAmount", ship, |_, _, c, id, _| Ok(Value::Number(cargo(c, id).and_then(|r| r.hold).map_or(0.0, |h| num(h.amount)))));
    getter(f, "cargoName", ship, |lua, _, c, id, _| {
        // The goods the hold was filled with, which outlive the station that sold them.
        let key = c.view.mission_objects.script.goods(id).unwrap_or_default();
        Ok(Value::String(lua.create_string(key)?))
    });
    getter(f, "currentCargo", ship, |_, _, c, id, _| {
        Ok(Value::Integer(cargo(c, id).and_then(|r| r.hold).map_or(0, |h| h.resource.map_or(GOODS, native))))
    });
    getter(f, "full", ship, |_, _, c, id, _| {
        let max = c.alive(id).and_then(|u| c.def(u)).and_then(|d| d.trade_cargo_capacity).unwrap_or(Fixed::ZERO);
        Ok(Value::Boolean(max > Fixed::ZERO && cargo(c, id).and_then(|r| r.hold).is_some_and(|h| h.amount >= max)))
    });
    getter(f, "maxCargo", ship, |_, _, c, id, _| {
        Ok(Value::Number(c.alive(id).and_then(|u| c.def(u)).and_then(|d| d.trade_cargo_capacity).map_or(0.0, num)))
    });
    getter(f, "nextCargo", ship, |_, _, c, id, _| Ok(Value::Integer(cargo(c, id).and_then(|r| r.next).map_or(GOODS, native))));
    getter(f, "startStation", ship, |lua, e, c, id, _| entity_or_nil(lua, e, c, cargo(c, id).and_then(|r| r.start)));
    getter(f, "destinationStation", ship, |lua, e, c, id, _| entity_or_nil(lua, e, c, cargo(c, id).and_then(|r| r.goal)));
    getter(f, "trading", ship, |_, _, c, id, _| Ok(Value::Boolean(cargo(c, id).is_some_and(|r| r.trading))));

    let planet = |_: &Ctx, _: EntityId, l: &str| l == "planet";
    getter(f, "colonyShip", planet, |lua, e, c, id, _| {
        entity_or_nil(lua, e, c, c.view.colonies.iter().find(|r| r.id == id).and_then(|r| r.colonizer))
    });
    getter(f, "maxPopulation", planet, |_, _, c, id, _| {
        let level = c.alive(id).and_then(|u| c.def(u)).map_or(0, |d| d.planet_max_population);
        let rules = c.content.as_ref().and_then(|db| db.rules().population().map(|p| p.cap(level)));
        Ok(Value::Number(rules.map_or(0.0, num)))
    });
    getter(f, "population", planet, |_, _, c, id, _| {
        let view = c.view.colonies.iter().find(|r| r.id == id).map_or(0.0, |r| num(r.population));
        Ok(Value::Number(held(c, id, "Planet.population", view)))
    });
    setter(f, "population", "planet", |c, id, v| {
        hold(c, id, "Planet.population", v.clamp(-LIMIT, LIMIT));
        c.edit(Edit::PlanetPopulation(id, fixed(v)));
    });
    getter(f, "populationLevel", planet, |_, _, c, id, _| {
        Ok(Value::Integer(c.alive(id).and_then(|u| c.def(u)).map_or(0, |d| i64::from(d.planet_max_population))))
    });

    let colony_ship = |_: &Ctx, _: EntityId, l: &str| l == "colony";
    getter(f, "planet", colony_ship, |lua, e, c, id, _| entity_or_nil(lua, e, c, c.view.mission_cargo.colony_ship(id).map(|r| r.planet)));
    getter(f, "colonists", colony_ship, |_, _, c, id, _| {
        let view = counter(c, id, 0, |r| r.colonists);
        Ok(Value::Integer(held(c, id, "Colony.colonists", view).trunc() as i64))
    });
    getter(f, "initialColonists", colony_ship, |_, _, c, id, _| {
        let view = counter(c, id, 1, |r| r.initial_colonists);
        Ok(Value::Integer(held(c, id, "Colony.initialColonists", view).trunc() as i64))
    });
    getter(f, "initialPopulation", colony_ship, |_, _, c, id, _| {
        let view = counter(c, id, 2, |r| r.initial_population);
        Ok(Value::Number(held(c, id, "Colony.initialPopulation", view)))
    });
    // The loader's binding takes an int for the two colonist counts.
    setter(f, "colonists", "colony", |c, id, v| colony(c, id, ColonyCounter::Colonists, v.trunc()));
    setter(f, "initialColonists", "colony", |c, id, v| colony(c, id, ColonyCounter::InitialColonists, v.trunc()));
    setter(f, "initialPopulation", "colony", |c, id, v| colony(c, id, ColonyCounter::InitialPopulation, v));
}

/// The slot and read-back label of a node's `crew` or `officers`.
fn staff_slot(name: &str) -> (usize, &'static str) {
    if name == "officers" { (1, "ResourceInterface.resources.officers") } else { (0, "ResourceInterface.resources.crew") }
}

/// A node's resource container: read and written by resource name.
fn resources(lua: &Lua, ctx: &Shared, id: EntityId) -> mlua::Result<Value> {
    let t = lua.create_table()?;
    let mt = lua.create_table()?;
    let read = ctx.clone();
    mt.set("__index", lua.create_function(move |lua, (_, k): (Value, String)| {
        match super::player::RESOURCES.iter().find(|(n, _)| *n == k) {
            Some((_, slot)) => {
                let c = read.borrow();
                let view = c.view.mission_cargo.node(id).map_or(0.0, |a| num(a[usize::from(*slot)]));
                Ok(Value::Number(held(&c, id, SLOT_LABELS[usize::from(*slot)], view)))
            }
            None if k == "crew" || k == "officers" => {
                let (slot, label) = staff_slot(&k);
                let c = read.borrow();
                let view = c.view.mission_objects.script.staff(id).map_or(0.0, |v| num(v[slot]));
                Ok(Value::Number(held(&c, id, label, view)))
            }
            None => super::stub_member(lua, "Container", Value::String(lua.create_string(&k)?)),
        }
    })?)?;
    let write = ctx.clone();
    mt.set("__newindex", lua.create_function(move |_, (_, k, v): (Value, String, Value)| {
        let amount = number(&format!("resources.{k}"), &v)?;
        let mut c = write.borrow_mut();
        match super::player::RESOURCES.iter().find(|(n, _)| *n == k) {
            Some((_, slot)) => {
                hold(&mut c, id, SLOT_LABELS[usize::from(*slot)], amount.clamp(0.0, LIMIT));
                c.edit(Edit::NodeAmount(id, *slot, fixed(amount)));
            }
            None if k == "crew" || k == "officers" => {
                let (slot, label) = staff_slot(&k);
                hold(&mut c, id, label, amount.clamp(0.0, LIMIT));
                c.edit(Edit::ScriptObject(id, ScriptObjectWrite::NodeStaff { officers: slot == 1, amount: fixed(amount) }));
            }
            None => c.unsupported(&format!("ResourceInterface.resources.{k} = x (no such resource)")),
        }
        Ok(())
    })?)?;
    t.set_metatable(Some(mt))?;
    Ok(Value::Table(t))
}

/// `Planet.PopulationLevel`.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let levels = lua.create_table()?;
    for (k, v) in [("Unpopulated", 0), ("Sparse", 1), ("Light", 2), ("Medium", 3), ("Heavy", 4)] {
        levels.raw_set(k, v)?;
    }
    let planet = lua.create_table()?;
    planet.raw_set("PopulationLevel", levels)?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.create_function(|lua, (_, k): (Value, Value)| super::stub_member(lua, "Planet", k))?)?;
    planet.set_metatable(Some(meta))?;
    lua.globals().raw_set("Planet", planet)
}
