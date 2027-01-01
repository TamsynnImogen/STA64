//! Roots Lua loader names on producers, shipyards and research stations (#2028 batch R2). Each
//! follows MMM's loader (`mmm_loader.dll`, read from its source and binary, static) and the engine
//! routine it calls (read from the executable, static). The loader picks an object's class from
//! the engine class, so each name answers only on its class; elsewhere it is a name the class does
//! not have (stored on the handle and read back, as any unknown field, [`super::handle_fields`]):
//!
//! - producers (yards, starbases, mining and trading stations, research stations, construction
//!   rigs, evolvers, planets): `buildQueue` is the [`BuildQueue`] object; `lastBuilt` the unit it
//!   last finished, builds from before the script included (nil before any, or once that unit is
//!   gone); `buildObjectTime` the whole build
//!   time in seconds of the build in progress, 0 with none (the engine reads its total build time
//!   only while a class is being built);
//! - a construction site (a station a rig is welding): `builder` is the rig and `buildClass` the
//!   class object of what is being built. STA64 has no separate construction object: the station
//!   under construction stands in for it, so these answer while the weld runs;
//! - a construction rig: `constructionObject` is the site it welds, nil when it welds none;
//! - a research station: `pods` is a table of its research pods by slot; a pod's `station` is
//!   its station, nil once it has none;
//! - shipyards, starbases and trading stations: `rallyPoint` is where new craft go. A write is
//!   the rally order of the script, so the sim's rally rules apply; with no rally set it reads
//!   the class's default, three radii out along the build direction. A class with
//!   `alwaysRecomputeRallyPoint` goes back to that as the next ship leaves.
//!
//! The `BuildQueue` methods are sim edits with the rules of `sta_sim::production` (`script`).
//! `push` answers true for any ODF that names a unit, as the loader does, whether or not the
//! queue takes it: the sim takes it while the queue is under its cap, and nothing else is asked or
//! charged. `timeRemaining` is the time left of the build in progress; with none, what the last
//! one had left when it was stopped, 0 when it was finished. After `pop` or `clear` while a build
//! runs, `items` still lists that build, where the original drops it from the list at once (an
//! accepted difference, docs/DIFFERENCES.md).

use mlua::{AnyUserData, Lua, UserData, UserDataFields, UserDataMethods, Value};
use sta_core::{EntityId, TICK_HZ};
use sta_sim::command::{BuildQueueEdit, CommandKind, Edit, Order, Target};
use sta_sim::view::ProducerRow;

use super::entity::{handle, Entity};
use super::roots_fields::{name, unknown};
use super::roots_objects::class_value;
use super::{vector, Ctx, Shared};

/// The engine classes the loader gives these names, by STA64 class label.
fn producer(label: &str) -> bool {
    matches!(label, "shipyard" | "buildyard" | "starbase" | "mining" | "trading_station" | "research" | "constructionrig" | "evolver" | "planet" | "producer")
}

fn rally_class(label: &str) -> bool {
    matches!(label, "shipyard" | "buildyard" | "starbase" | "trading_station")
}

/// The rig welding `site`, when `site` is a construction site.
fn welder(c: &Ctx, site: EntityId) -> Option<EntityId> {
    c.view.producer_rows.iter().find(|r| r.welding == Some(site)).map(|r| r.id)
}

/// Whether a name applies to this live unit: `(ctx, id, class label)`.
pub(super) type Applies = fn(&Ctx, EntityId, &str) -> bool;
pub(super) type Read = fn(&Lua, &Entity, &Ctx, EntityId, Option<&ProducerRow>) -> mlua::Result<Value>;

/// A read-only name: `read` on a live unit it applies to, the stored value or the counted stub on
/// one it does not, nil on a dead handle.
pub(super) fn getter<F: UserDataFields<Entity>>(f: &mut F, key: &'static str, applies: Applies, read: Read) {
    f.add_field_function_get(key, move |lua, this| {
        let e = this.borrow::<Entity>()?;
        let found = e.with(|c, u| u.map(|u| (u.id, c.def(u).map(|d| d.class.0.to_ascii_lowercase()).unwrap_or_default())));
        // A map nebula's handle reads as a nebula (`map_nebula`).
        let found = found.or_else(|| e.map_nebula().and(e.key.id()).map(|id| (id, super::map_nebula::NEBULA_CLASS.to_owned())));
        let Some((id, label)) = found else { return Ok(Value::Nil) };
        let ctx = e.ctx.clone();
        let c = ctx.borrow();
        if !applies(&c, id, &label) {
            drop(c);
            return unknown(lua, &this, key);
        }
        read(lua, &e, &c, id, c.view.producer(id))
    });
}

pub(super) fn entity_or_nil(lua: &Lua, e: &Entity, c: &Ctx, id: Option<EntityId>) -> mlua::Result<Value> {
    match id.filter(|&id| c.alive(id).is_some()) {
        Some(id) => Ok(Value::UserData(handle(lua, &e.ctx, id)?)),
        None => Ok(Value::Nil),
    }
}

fn seconds(ticks: u64) -> f64 {
    ticks as f64 / f64::from(TICK_HZ)
}

/// The fields, on the `Entity` userdata.
pub(crate) fn add_entity_fields<F: UserDataFields<Entity>>(f: &mut F) {
    getter(f, "buildQueue", |_, _, l| producer(l), |lua, e, _, id, _| {
        Ok(Value::UserData(lua.create_userdata(BuildQueue { id, ctx: e.ctx.clone() })?))
    });
    getter(f, "lastBuilt", |_, _, l| producer(l), |lua, e, c, _, row| entity_or_nil(lua, e, c, row.and_then(|r| r.last_built)));
    getter(f, "buildObjectTime", |_, _, l| producer(l), |_, _, _, _, row| {
        Ok(Value::Number(row.and_then(|r| r.building).map_or(0.0, |[_, total]| seconds(total))))
    });
    getter(f, "constructionObject", |_, _, l| l == "constructionrig", |lua, e, c, _, row| entity_or_nil(lua, e, c, row.and_then(|r| r.welding)));
    getter(f, "builder", |c, id, _| welder(c, id).is_some(), |lua, e, c, id, _| entity_or_nil(lua, e, c, welder(c, id)));
    getter(f, "buildClass", |c, id, _| welder(c, id).is_some(), |lua, e, c, id, _| match c.alive(id) {
        Some(u) => class_value(lua, &e.ctx, u.def),
        None => Ok(Value::Nil),
    });
    getter(f, "pods", |_, _, l| l == "research", |lua, e, c, _, row| {
        let t = lua.create_table()?;
        for pod in row.map_or(&[][..], |r| &r.pods).iter().filter(|&&p| c.alive(p).is_some()) {
            t.raw_push(handle(lua, &e.ctx, *pod)?)?;
        }
        Ok(Value::Table(t))
    });
    // A pod's station, or the station a freighter's berth is at (`roots_world`).
    getter(f, "station", |_, _, l| l == "pod" || l == "freighter", |lua, e, c, id, _| {
        let station = super::roots_world::freighter_station(c, id)
            .unwrap_or_else(|| c.view.producer_rows.iter().find(|r| r.pods.contains(&id)).map(|r| r.id));
        entity_or_nil(lua, e, c, station)
    });
    getter(f, "rallyPoint", |_, _, l| rally_class(l), |lua, _, _, _, row| {
        let p = row.and_then(|r| r.rally.or(r.default_rally)).map_or((0.0, 0.0, 0.0), super::pos_f64);
        Ok(Value::Table(vector(lua, p)?))
    });
    f.add_field_function_set("rallyPoint", |lua, this: AnyUserData, v: Value| {
        let e = this.borrow::<Entity>()?;
        let id = e.with(|c, u| u.filter(|u| c.def(u).is_some_and(|d| rally_class(&d.class.0.to_ascii_lowercase()))).map(|u| u.id));
        let Some(id) = id else {
            drop(e);
            return super::handle_fields::store(lua, &this, name(lua, "rallyPoint")?, v);
        };
        let Some((x, y, z)) = super::point_of(&e.ctx, &v) else { return Err(mlua::Error::runtime("rallyPoint requires a Vector")) };
        e.ctx.borrow_mut().push(sta_core::PlayerId::SCRIPT, CommandKind::Order(Order::Rally { builders: vec![id], at: Target::Point(super::to_vec3(x, y, z)) }));
        Ok(())
    });
}

/// The loader's `BuildQueue`: the producer's build list.
struct BuildQueue {
    id: EntityId,
    ctx: Shared,
}

impl BuildQueue {
    fn row<R>(&self, f: impl FnOnce(Option<&ProducerRow>) -> R) -> R {
        f(self.ctx.borrow().view.producer(self.id))
    }

    fn edit(&self, edit: BuildQueueEdit) {
        self.ctx.borrow_mut().edit(Edit::BuildQueue(self.id, edit));
    }
}

impl UserData for BuildQueue {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("empty", |_, q| Ok(q.row(|r| r.is_none_or(|r| r.queue.is_empty()))));
        f.add_field_method_get("items", |lua, q| {
            let defs = q.row(|r| r.map(|r| r.queue.clone()).unwrap_or_default());
            let t = lua.create_table()?;
            for def in defs {
                t.raw_push(class_value(lua, &q.ctx, def)?)?;
            }
            Ok(t)
        });
        // The engine's build timer counts down from the build time while a class is being built,
        // and keeps what a stopped build had left.
        f.add_field_method_get("timeRemaining", |_, q| {
            Ok(seconds(q.row(|r| r.map_or(0, |r| r.building.map_or(r.time_left, |[done, total]| total.saturating_sub(done))))))
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("push", |_, q, odf: String| {
            let key = {
                let c = q.ctx.borrow();
                let stem = odf.strip_suffix(".odf").or_else(|| odf.strip_suffix(".ODF")).unwrap_or(&odf);
                c.content.as_ref().and_then(|db| db.key(stem).filter(|&k| db.unit(k).is_some()))
            };
            let Some(key) = key else { return Ok(false) };
            q.edit(BuildQueueEdit::Push(key));
            Ok(true)
        });
        m.add_method("pop", |_, q, ()| {
            q.edit(BuildQueueEdit::Pop);
            Ok(())
        });
        m.add_method("clear", |_, q, ()| {
            q.edit(BuildQueueEdit::Clear);
            Ok(())
        });
        m.add_method("complete", |_, q, ()| {
            q.edit(BuildQueueEdit::Complete);
            Ok(())
        });
        // 1-based; the engine is handed `i - 1`, and an index with no entry changes nothing.
        m.add_method("remove", |_, q, i: i64| {
            if let Ok(slot) = u32::try_from(i - 1) {
                q.edit(BuildQueueEdit::Remove(slot));
            }
            Ok(())
        });
        m.add_meta_method(mlua::MetaMethod::Index, |lua, _, key: Value| super::stub_member(lua, "BuildQueue", key));
    }
}
