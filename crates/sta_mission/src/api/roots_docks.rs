//! Roots Lua loader names on mining and trading stations, shipyards and repair ships (#2028 batch
//! R2, part 2). Each follows MMM's loader (`mmm_loader.dll`, read from its source and binary,
//! static) and the engine field or routine it reads (read from the executable, static). As in
//! [`super::roots_production`], each name answers only on the class the loader gives it; elsewhere
//! it is a name the class does not have (stored on the handle and read back):
//!
//! - mining and trading stations (the loader's transfer interface; a starbase has the engine
//!   interface but the loader does not bind it there): `dockedShip` is the freighter or trader
//!   holding the transfer berth, nil with none; `isShipDocked` whether one does; `miningQueue`
//!   the berth's line ([`OrientedQueue`]); `transferRates` the class's unload rates per second by
//!   resource name, as the station's ODF gives them, crew and officers included. The engine keeps
//!   these rates with the class, so a write changes every station of that class: counted, no effect yet (class data, batch R8).
//!   `station:buildFreighter()` makes the class's free freighter at once (no cost, no build time,
//!   no cap, its crew from the station) and answers it, nil when the class has none;
//! - trading stations: `dockingState` the phase of the trader at the berth
//!   (`TradingStation.DockingState`: JustDocked 0, LoadCargo 1, UnloadCargo 2, Exit 3 for
//!   the one update a visit ends in; 0 with none, and from then the berth reads empty while the
//!   trader still drives clear); `dockedFerengi` the Ferengi trader the
//!   station awaits, from its dispatch until it has unloaded, nil otherwise;
//! - shipyards and starbases: `repairingShip` the ship docked at the repair berth, nil with none;
//!   `repairQueue` the repair line ([`OrientedQueue`]), nil on a class without a repair berth
//!   (neither `repairFacility` nor `decommissionFacility`; the original hands out an object whose
//!   members crash the game);
//! - repair ships: `repairTarget` the ship it is ordered to repair, nil with none. A write of a
//!   craft is the engine's one-shot repair pointer: one update's beam work on that craft, without
//!   the order's range, alliance or need checks, and the order and `repairTarget` stay as they
//!   were. A write of another entity does nothing; anything else is counted (the original
//!   crashes on nil).
//!
//! An `OrientedQueue` has `size`, `entries` (the craft in line, the one at the berth first) and
//! the queue's vectors in the station's own frame: `direction` the way craft move along the line
//! into the berth (the dock node's own forward axis, up or down included), `offset` where the
//! line starts (the berth moved back along `direction` in
//! 25-unit steps until it clears the station's radius, as the engine's queue does) and
//! `endOffset` where it ends (`offset` moved back by the diameters of the craft in line). STA64
//! takes the berth from its own dock and repair geometry; the original's values are not measured.

use mlua::{AnyUserData, Lua, UserData, UserDataFields, UserDataMethods, Value};
use sta_content::UnitDef;
use sta_core::{EntityId, Fixed};
use sta_sim::command::Edit;
use sta_sim::world::EntityKind;

use super::entity::{handle, Entity};
use super::roots_fields::name;
use super::roots_production::{entity_or_nil, getter};
use super::{vector, Ctx, Shared};

fn transfer(label: &str) -> bool {
    matches!(label, "mining" | "trading_station")
}

fn yard(label: &str) -> bool {
    matches!(label, "shipyard" | "buildyard" | "starbase")
}

/// The fields, on the `Entity` userdata.
pub(crate) fn add_entity_fields<F: UserDataFields<Entity>>(f: &mut F) {
    getter(f, "dockedShip", |_, _, l| transfer(l), |lua, e, c, _, row| entity_or_nil(lua, e, c, row.and_then(|r| r.docked)));
    getter(f, "isShipDocked", |_, _, l| transfer(l), |_, _, _, _, row| Ok(Value::Boolean(row.is_some_and(|r| r.docked.is_some()))));
    getter(f, "miningQueue", |_, _, l| transfer(l), |lua, e, _, id, _| {
        Ok(Value::UserData(lua.create_userdata(OrientedQueue { station: id, repair: false, ctx: e.ctx.clone() })?))
    });
    getter(f, "transferRates", |_, _, l| transfer(l), |lua, e, c, id, _| transfer_rates(lua, &e.ctx, c, id));
    getter(f, "buildFreighter", |_, _, l| transfer(l), |lua, e, _, id, _| {
        let ctx = e.ctx.clone();
        Ok(Value::Function(lua.create_function(move |lua, _: mlua::MultiValue| build_freighter(lua, &ctx, id))?))
    });
    getter(f, "dockingState", |_, _, l| l == "trading_station", |_, _, _, _, row| {
        Ok(Value::Integer(row.map_or(0, |r| i64::from(r.docking_state))))
    });
    getter(f, "dockedFerengi", |_, _, l| l == "trading_station", |lua, e, c, _, row| entity_or_nil(lua, e, c, row.and_then(|r| r.ferengi)));
    getter(f, "repairingShip", |_, _, l| yard(l), |lua, e, c, _, row| entity_or_nil(lua, e, c, row.and_then(|r| r.repairing)));
    getter(f, "repairQueue", |_, _, l| yard(l), |lua, e, c, id, _| {
        let berth = c.alive(id).and_then(|u| c.def(u)).zip(c.content.as_deref())
            .is_some_and(|(d, db)| d.is_repair_facility(db.profile()) || d.repair.decommission_facility == Some(true));
        if !berth {
            return Ok(Value::Nil);
        }
        Ok(Value::UserData(lua.create_userdata(OrientedQueue { station: id, repair: true, ctx: e.ctx.clone() })?))
    });
    getter(f, "repairTarget", |_, _, l| l == "repairship", |lua, e, c, _, row| entity_or_nil(lua, e, c, row.and_then(|r| r.repair_target)));
    f.add_field_function_set("repairTarget", |lua, this: AnyUserData, v: Value| {
        let e = this.borrow::<Entity>()?;
        let ship = e.with(|c, u| u.filter(|u| c.def(u).is_some_and(|d| d.class.0.eq_ignore_ascii_case("repairship"))).map(|u| u.id));
        let Some(ship) = ship else {
            drop(e);
            return super::handle_fields::store(lua, &this, name(lua, "repairTarget")?, v);
        };
        let target = match &v {
            Value::UserData(u) => u.borrow::<Entity>().ok().map(|t| t.key.id()),
            _ => None,
        };
        let mut c = e.ctx.borrow_mut();
        match target {
            None => c.unsupported("RepairShip.repairTarget = a value that is no entity"),
            Some(Some(target)) if c.alive(target).and_then(|u| c.def(u)).is_some_and(|d| EntityKind::of_def(d) == EntityKind::Craft) => {
                c.edit(Edit::RepairTarget(ship, target));
            }
            Some(_) => {}
        }
        Ok(())
    });
}

/// `transferRates`: read by resource name; a write is counted (class data, batch R8).
fn transfer_rates(lua: &Lua, ctx: &Shared, c: &Ctx, id: EntityId) -> mlua::Result<Value> {
    let def = c.alive(id).and_then(|u| c.def(u));
    let rates = def.and_then(|d| d.freight_transfer).unwrap_or([Fixed::ZERO; sta_content::resources::SLOTS]);
    let [crew, officers] = def.map_or([Fixed::ZERO; 2], |d| d.personnel_transfer);
    let t = lua.create_table()?;
    let mt = lua.create_table()?;
    mt.set("__index", lua.create_function(move |lua, (_, k): (Value, String)| {
        match super::player::RESOURCES.iter().find(|(n, _)| *n == k) {
            Some((_, slot)) => Ok(Value::Number(f64::from(rates[usize::from(*slot)].to_f32()))),
            None if k == "crew" => Ok(Value::Number(f64::from(crew.to_f32()))),
            None if k == "officers" => Ok(Value::Number(f64::from(officers.to_f32()))),
            None => super::stub_member(lua, "Container", Value::String(lua.create_string(&k)?)),
        }
    })?)?;
    let ctx = ctx.clone();
    mt.set("__newindex", lua.create_function(move |_, (_, k, _): (Value, String, Value)| {
        ctx.borrow_mut().unsupported(&format!("MiningStation.transferRates.{k} = x (class data)"));
        Ok(())
    })?)?;
    t.set_metatable(Some(mt))?;
    Ok(Value::Table(t))
}

/// `station:buildFreighter()`: the pending freighter, nil when the class names none.
fn build_freighter(lua: &Lua, ctx: &Shared, station: EntityId) -> mlua::Result<Value> {
    let key = {
        let c = ctx.borrow();
        c.alive(station).and_then(|u| c.def(u)).and_then(|d| d.free_unit.clone())
            .and_then(|name| c.content.as_ref().and_then(|db| db.key(&name).filter(|&k| db.unit(k).is_some())))
    };
    let Some(key) = key else { return Ok(Value::Nil) };
    let pending = super::spawn::queue_freighter(&mut ctx.borrow_mut(), station, key).map_err(mlua::Error::runtime)?;
    Ok(Value::UserData(lua.create_userdata(Entity { key: pending, ctx: ctx.clone() })?))
}

/// The loader's `OrientedQueue` over a station's transfer berth line or its repair line.
struct OrientedQueue {
    station: EntityId,
    repair: bool,
    ctx: Shared,
}

type V3 = [f64; 3];

fn f(x: Fixed) -> f64 {
    f64::from(x.to_f32())
}

impl OrientedQueue {
    fn line(&self) -> Vec<EntityId> {
        let c = self.ctx.borrow();
        let row = c.view.producer(self.station);
        let line = row.map_or(&[][..], |r| if self.repair { &r.repair_line } else { &r.dock_line });
        line.iter().copied().filter(|&id| c.alive(id).is_some()).collect()
    }

    /// The berth and the direction into it, in the station's frame.
    fn berth(&self, d: &UnitDef) -> (V3, V3) {
        if self.repair {
            return match d.repair_attachment {
                Some(node) => {
                    let p = sta_content::repair_geometry::scale_position(node.origin, d.scale);
                    ([f(p.x), f(p.y), f(p.z)], [f(node.axes[2].x), f(node.axes[2].y), f(node.axes[2].z)])
                }
                None => ([0.0, 0.0, 1.5 * f(d.class_radius())], [0.0, 0.0, 1.0]),
            };
        }
        match d.dock.as_ref().filter(|p| p.node.is_some()) {
            Some(p) => {
                // `p.dir` is the level part made a unit vector; the axis has its height as well.
                let rise = f(d.dock_rise).clamp(-1.0, 1.0);
                let level = (1.0 - rise * rise).sqrt();
                ([f(p.offset.0), f(p.height), f(p.offset.1)], [level * f(p.dir.0), rise, level * f(p.dir.1)])
            }
            None => ([0.0; 3], [0.0, 0.0, 1.0]),
        }
    }

    /// `(direction, offset, endOffset)`; zero vectors for a station gone.
    fn frame(&self) -> (V3, V3, V3) {
        let line = self.line();
        let c = self.ctx.borrow();
        let Some(d) = c.alive(self.station).and_then(|u| c.def(u)) else { return ([0.0; 3], [0.0; 3], [0.0; 3]) };
        let (mut at, dir) = self.berth(d);
        let back = |p: V3, by: f64| [p[0] - dir[0] * by, p[1] - dir[1] * by, p[2] - dir[2] * by];
        let radius = f(d.class_radius());
        if dir.iter().any(|&x| x != 0.0) {
            // Bounded: a station radius is far below 25 x 10,000 units.
            for _ in 0..10_000 {
                if at.iter().map(|x| x * x).sum::<f64>() >= radius * radius {
                    break;
                }
                at = back(at, 25.0);
            }
        }
        let length: f64 = line.iter().filter_map(|&id| c.alive(id).and_then(|u| c.def(u))).map(|d| 2.0 * f(d.class_radius())).sum();
        (dir, at, back(at, length))
    }
}

impl UserData for OrientedQueue {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("size", |_, q| Ok(q.line().len()));
        fields.add_field_method_get("entries", |lua, q| {
            let t = lua.create_table()?;
            for id in q.line() {
                t.raw_push(handle(lua, &q.ctx, id)?)?;
            }
            Ok(t)
        });
        let vec = |lua: &Lua, p: V3| vector(lua, (p[0], p[1], p[2]));
        fields.add_field_method_get("direction", move |lua, q| vec(lua, q.frame().0));
        fields.add_field_method_get("offset", move |lua, q| vec(lua, q.frame().1));
        fields.add_field_method_get("endOffset", move |lua, q| vec(lua, q.frame().2));
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(mlua::MetaMethod::Index, |lua, _, key: Value| super::stub_member(lua, "OrientedQueue", key));
    }
}

/// `TradingStation.DockingState`.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let states = lua.create_table()?;
    for (k, v) in [("JustDocked", 0), ("LoadCargo", 1), ("UnloadCargo", 2), ("Exit", 3)] {
        states.raw_set(k, v)?;
    }
    let station = lua.create_table()?;
    station.raw_set("DockingState", states)?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.create_function(|lua, (_, k): (Value, Value)| super::stub_member(lua, "TradingStation", k))?)?;
    station.set_metatable(Some(meta))?;
    lua.globals().raw_set("TradingStation", station)
}
