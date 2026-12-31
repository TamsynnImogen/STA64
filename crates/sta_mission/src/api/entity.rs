//! `Entity` handles, `EntityFinder` and `giveOrder`.

use std::rc::Rc;

use mlua::{AnyUserData, Lua, MetaMethod, MultiValue, UserData, UserDataFields, UserDataMethods, UserDataRef, Value};
use sta_core::EntityId;
use sta_sim::command::Edit;
use sta_sim::view::{UnitFlags, UnitView};

use super::player::{player_of, Player};
use super::entity_action::{parse_order, AttrEdit, EntityAction};
use super::entity_ref::EntityRef;
use super::map_nebula;
use super::spawn;
use super::{dist, point_of, pos_f64, to_vec3, vector, Ctx, Shared};

/// A handle to a unit. Reads see the latest view; a dead unit's handle
/// stays valid as a value but reads `valid == false`.
pub(crate) struct Entity {
    pub key: EntityRef,
    pub ctx: Shared,
}

impl Entity {
    fn remove(&self) {
        // A nebula of the map: the simulation takes the region away (drawing and effect).
        if let Some(nebula) = self.map_nebula() {
            self.ctx.borrow_mut().edit(Edit::Region(sta_sim::command::RegionEdit::Remove(nebula)));
            return;
        }
        spawn::queue_action(&mut self.ctx.borrow_mut(), self.key.clone(), EntityAction::Remove);
    }

    /// A numeric attribute: what the script just assigned, else `view` of the unit (0 for none).
    fn num(&self, attr: &'static str, view: impl FnOnce(&UnitView) -> f64) -> f64 {
        self.num_or(attr, 0.0, view)
    }

    /// [`Self::num`] answering `dead` when the handle names nothing live.
    fn num_or(&self, attr: &'static str, dead: f64, view: impl FnOnce(&UnitView) -> f64) -> f64 {
        let c = self.ctx.borrow();
        if let Some(v) = spawn::overlay_num(&c, &self.key, attr) {
            return v;
        }
        let u = self.key.id().and_then(|id| c.alive(id)).or_else(|| self.key.hint());
        u.map_or(dead, view)
    }

    /// `hullValue` and `maxHull`: the unit's, a map nebula's class hull (nothing damages one here), and the
    /// dead handle's value for anything else.
    fn hull(&self, attr: &'static str, which: usize) -> f64 {
        let nebula = self.map_nebula().and_then(|i| {
            let c = self.ctx.borrow();
            map_nebula::def(&c, i).map(|d| f64::from(d.hull.to_f32())).filter(|&hull| hull > 0.0)
        });
        self.num_or(attr, nebula.unwrap_or(DEAD_HULL), |u| u.hull[which].to_f32() as f64)
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&Ctx, Option<&UnitView>) -> R) -> R {
        let c = self.ctx.borrow();
        let u = self.key.id().and_then(|id| c.alive(id)).or_else(|| self.key.hint());
        f(&c, u)
    }

    /// The map nebula this handle names, while the map still has it ([`map_nebula`]).
    pub(crate) fn map_nebula(&self) -> Option<u32> {
        let c = self.ctx.borrow();
        self.key.id().and_then(|id| map_nebula::index(&c, id))
    }

    /// The nebula whose spin weights this handle reads and writes: a live script-made nebula unit or one
    /// of the map's nebulae.
    fn spin_target(&self) -> Option<EntityId> {
        self.with(|c, u| u.filter(|u| is_nebula(c, u)).map(|u| u.id)).or_else(|| self.map_nebula().and(self.key.id()))
    }
}

/// `hullValue` and `maxHull` of a handle that names nothing live.
const DEAD_HULL: f64 = -1.0;

/// The loader's `Entity.Type` constants: each name's number is its place in the loader's type
/// enumeration, which `isType` takes (`mmm_loader.dll`, read from its source, and the numbers
/// checked in its binary, static). `ResourceInterface` is the loader's resource container type.
pub(crate) const ENTITY_TYPES: &[(&str, i64)] = &[
    ("Entity", 0), ("GameObject", 1), ("Craft", CRAFT), ("CargoShip", 3), ("RepairShip", 4), ("Freighter", 5),
    ("Colony", 6), ("ResearchPod", 7), ("ResearchStation", 8), ("Scavenger", 9), ("PlanetMiningBase", 10),
    ("SensorArray", 11), ("MineArray", 12), ("Producer", 13), ("Planet", 14), ("Evolver", 15), ("MiningStation", 16),
    ("TradingStation", 17), ("Shipyard", 18), ("Starbase", 19), ("ConstructionRig", 20), ("TerrainObject", 21),
    ("AsteroidField", 22), ("Scrap", 23), ("LatinumNebula", 24), ("BackgroundObject", 25), ("BackgroundPlanet", 26),
    ("UtritiumBall", 27), ("AreaEffectObject", 28), ("IonStorm", 29), ("Wormhole", 30), ("Nebula", 31),
    ("BlackHole", 32), ("ConstructionObject", 33), ("Ordnance", 34), ("Beam", 35), ("Phaser", 36), ("BeamToggle", 37),
    ("Missile", 38), ("PhotonTorpedo", 39), ("Bullet", 40), ("Artillery", 41), ("PulsePhaser", 42), ("Mine", 43),
    ("GravityMine", 44), ("AntimatterMine", 45), ("Explosion", 46), ("ResourceTransferInterface", 47),
    ("ResourceInterface", 48),
];

/// `Entity.Type.Craft`.
pub(crate) const CRAFT: i64 = 2;

/// The engine's class labels of the classes built on its craft class: the craft constructor
/// sets the craft type bit, so planets, research pods, planet mining bases, mining stations and
/// cargo ships are craft too (read from the executable, static; the trading station, repair
/// ship and mine array follow the loader's class tree, their constructors not traced). The
/// Fleet Operations hook's yard class is a shipyard to the engine, as in
/// `sta_content`'s repair-facility and station-motion rules (read from the hook, static).
const CRAFT_LABELS: &[&str] = &[
    "craft", "cargo_ship", "repairship", "freighter", "colony", "pod", "research", "scavenger", "p_mining", "sensor",
    "minearray", "producer", "planet", "evolver", "mining", "trading_station", "shipyard", "starbase", "constructionrig",
    FO_YARD,
];

/// The labels of the classes built on the engine's producer class (read from the executable, static).
const PRODUCER_LABELS: &[&str] =
    &["producer", "planet", "evolver", "mining", "trading_station", "shipyard", "starbase", "constructionrig", "research", FO_YARD];

/// The Fleet Operations hook's yard class label, a shipyard to the engine (read from the hook, static).
const FO_YARD: &str = "buildyard";

/// The engine's background planet, a kind of background object, and the placeholder of a station
/// being built, by class label, lower case (read from the executable, static).
const BACKGROUND_PLANET: &str = "planet_obj";
const CONSTRUCTION_OBJECT: &str = "constplaceholder";

/// The labels of the engine's area effect classes (the loader tests their type bits).
const AREA_EFFECT_LABELS: &[&str] = &["wormhole_obj", "nebula_obj", "blackhole_obj", "ionstorm_obj", "areaeffect_obj"];

/// A live nebula (`classLabel = nebula_obj`).
fn is_nebula(c: &Ctx, u: &UnitView) -> bool {
    c.alive(u.id).and_then(|u| c.def(u)).is_some_and(|d| d.class.0.eq_ignore_ascii_case("nebula_obj"))
}

/// The `Entity.Type` number of `v`: the number itself, or a type name (STA64 also takes the names).
pub(crate) fn type_number(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(n) => Some(*n),
        Value::Number(n) if n.fract() == 0.0 => Some(*n as i64),
        Value::String(s) => {
            let s = s.to_string_lossy();
            ENTITY_TYPES.iter().find(|(name, _)| name.eq_ignore_ascii_case(&s)).map(|(_, n)| *n)
        }
        _ => None,
    }
}

/// Whether a unit of class label `class` is of loader type `t`, by the engine's class tree
/// (`isType` tests the engine's type bits and class names; read from the loader's source and the
/// executable, static). Every unit is an `Entity` and a `GameObject`; STA64 has no shots or
/// explosions as units, so those types are never true.
pub(crate) fn is_type(class: &str, t: i64) -> bool {
    let class = class.to_ascii_lowercase();
    let c = class.as_str();
    let one = |labels: &[&str]| labels.contains(&c);
    match t {
        0 | 1 => true,
        CRAFT => one(CRAFT_LABELS),
        3 => c == "cargo_ship",
        4 => c == "repairship",
        5 => c == "freighter",
        6 => c == "colony",
        7 => c == "pod",
        8 => c == "research",
        9 => c == "scavenger",
        10 => c == "p_mining",
        11 => c == "sensor",
        12 => c == "minearray",
        13 => one(PRODUCER_LABELS),
        14 => c == "planet",
        15 => c == "evolver",
        16 => one(&["mining", "trading_station"]),
        17 => c == "trading_station",
        18 => one(&["shipyard", "starbase", FO_YARD]),
        19 => c == "starbase",
        20 => c == "constructionrig",
        21 => one(&["asteroidfield", "background_obj", BACKGROUND_PLANET, "scrap", "u_ball_obj", "latinum"]) || one(AREA_EFFECT_LABELS),
        22 => c == "asteroidfield",
        23 => c == "scrap",
        24 => c == "latinum",
        25 => one(&["background_obj", BACKGROUND_PLANET]),
        26 => c == BACKGROUND_PLANET,
        27 => c == "u_ball_obj",
        28 => one(AREA_EFFECT_LABELS),
        29 => c == "ionstorm_obj",
        30 => c == "wormhole_obj",
        31 => c == "nebula_obj",
        32 => c == "blackhole_obj",
        33 => c == CONSTRUCTION_OBJECT,
        _ => false,
    }
}

/// `isType(t)` and the finder's `type`: a type number or name by [`is_type`]; any other string
/// compares with the class label, as STA64 did before the numbers.
fn is_type_value(class: &str, t: &Value) -> bool {
    match type_number(t) {
        Some(n) => is_type(class, n),
        None => matches!(t, Value::String(s) if s.to_string_lossy().eq_ignore_ascii_case(class)),
    }
}

/// The handle value of `key`: a unit's handle shares the unit's reference ([`EntityRef::Unit`]).
/// The context must not be borrowed mutably.
fn entity_ref_value(lua: &Lua, ctx: &Shared, key: EntityRef) -> mlua::Result<Value> {
    let key = match key {
        EntityRef::Existing(id) => ctx.borrow().unit_refs.borrow_mut().get(id),
        key => key,
    };
    Ok(Value::UserData(lua.create_userdata(Entity { key, ctx: ctx.clone() })?))
}

impl UserData for Entity {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("id", |_, e| Ok(e.key.id().map(|id| id.0)));
        f.add_field_method_get("pending", |_, e| Ok(e.key.pending()));
        f.add_field_method_get("valid", |_, e| Ok(e.with(|_, u| u.is_some()) || e.map_nebula().is_some()));
        f.add_field_method_get("destroyed", |_, e| Ok(e.with(|_, u| u.is_none()) && e.map_nebula().is_none()));
        f.add_field_method_get("position", |lua, e| {
            if let Some(i) = e.map_nebula() {
                return vector(lua, pos_f64(map_nebula::position(&e.ctx.borrow(), i)));
            }
            vector(lua, e.with(|_, u| u.map(|u| pos_f64(u.pos)).unwrap_or_default()))
        });
        f.add_field_method_get("forward", |lua, e| {
            let h = e.with(|_, u| u.map(|u| (u.heading.0.to_f32() as f64, u.heading.1.to_f32() as f64)));
            let (x, z) = h.unwrap_or((0.0, 1.0));
            vector(lua, (x, 0.0, z))
        });
        f.add_field_method_get("velocity", |lua, e| {
            let v = e.with(|_, u| {
                u.map(|u| {
                    let s = u.speed.to_f32() as f64;
                    (u.heading.0.to_f32() as f64 * s, 0.0, u.heading.1.to_f32() as f64 * s)
                })
            });
            vector(lua, v.unwrap_or_default())
        });
        // `hull` is `hullValue / maxHull` in float, with no guard: a dead handle reads 1.0 (-1 / -1)
        // and a zero maximum divides by zero (Roots, read from the loader's source and the
        // executable, static).
        f.add_field_method_get("hull", |_, e| {
            let cur = e.hull("Entity.hullValue", 0);
            let max = e.hull("Entity.maxHull", 1);
            Ok(f64::from(cur as f32 / max as f32))
        });
        // The attributes below read back what the script just assigned (`overlay_*`), else the view.
        // A handle that names nothing live (gone, destroyed or dying) reads -1.0 for both (Roots,
        // read from the executable, static).
        f.add_field_method_get("hullValue", |_, e| Ok(e.hull("Entity.hullValue", 0)));
        f.add_field_method_get("maxHull", |_, e| Ok(e.hull("Entity.maxHull", 1)));
        // A fraction of the maximum, 0 for a maximum under 0.01 (read from the executable, static).
        f.add_field_method_get("shields", |_, e| {
            Ok(e.num("Entity.shields", |u| {
                let max = u.shields.iter().map(|s| s[1].to_f32() as f64).sum::<f64>() / 4.0;
                if max < 0.01 { 0.0 } else { u.shields.iter().map(|s| s[0].to_f32() as f64).sum::<f64>() / 4.0 / max }
            }))
        });
        f.add_field_method_get("maxShields", |_, e| {
            Ok(e.num("Entity.maxShields", |u| u.shields.iter().map(|s| s[1].to_f32() as f64).sum::<f64>() / 4.0))
        });
        f.add_field_method_get("crew", |_, e| Ok(e.num("Entity.crew", |u| u.crew.map_or(0.0, |c| c[0].to_f32() as f64))));
        f.add_field_method_get("maxCrew", |_, e| Ok(e.num("Entity.maxCrew", |u| u.crew.map_or(0.0, |c| c[1].to_f32() as f64))));
        // MMM binds `name` on craft and wormholes only. A craft answers the name a script gave it,
        // else the name the simulation drew from its class's `possibleCraftNames` with the repeat
        // suffix, else ""; a wormhole answers its one name buffer: what a script wrote, else the
        // name its map file gives it, else "" (read from the loader source; the drawn name and
        // the wormhole's buffer from the executable, static). On other classes `name` is
        // an unknown field: it reads what this handle stored, else nil, counted.
        f.add_field_function_get("name", |lua, this| {
            let (kind, value) = {
                let e = this.borrow::<Entity>()?;
                let c = e.ctx.borrow();
                // A wormhole's `name` is its display name from sim state (`roots_world`).
                if let Some(name) = super::roots_world::gate_name(&c, &e) {
                    return Ok(Value::String(lua.create_string(&name)?));
                }
                let u = e.key.id().and_then(|id| c.alive(id)).or_else(|| e.key.hint());
                let class = u.and_then(|u| c.def(u)).map(|d| d.class.0.to_ascii_lowercase());
                let named = match class.as_deref() {
                    None => u.is_some(),
                    Some(class) => is_type(class, CRAFT) || class == "wormhole_obj",
                };
                if !named {
                    (false, String::new())
                } else if let Some(spawn::Overlay::Text(t)) = spawn::overlay_get(&c, &e.key, "Entity.name") {
                    (true, t)
                } else if let Some(set) = e.key.id().and_then(|id| c.view.attrs.names.binary_search_by_key(&id, |r| r.0).ok().map(|i| c.view.attrs.names[i].1.clone())) {
                    (true, set)
                } else {
                    let drawn = u.zip(u.and_then(|u| c.def(u))).and_then(|(u, d)| {
                        let assigned = c.view.craft_name(u.id)?;
                        let base = d.stats.possible_craft_names.get(usize::from(assigned.row))?.trim();
                        (!base.is_empty()).then(|| assigned.display(base))
                    });
                    (true, drawn.unwrap_or_default())
                }
            };
            if !kind {
                return super::roots_fields::unknown(lua, &this, "name");
            }
            Ok(Value::String(lua.create_string(&value)?))
        });
        for name in ["player", "owner"] {
            f.add_field_method_get(name, move |lua, e| {
                // A utritium ball's `owner` is the craft whose weapon made it (`roots_world`).
                if name == "owner" && let Some(ball) = super::roots_world::ball_owner(lua, e) {
                    return ball;
                }
                // A wormhole's `owner` is its gate team (`roots_fields`).
                let gate = if name == "owner" { super::roots_fields::gate_owner(e) } else { None };
                let owner = match gate {
                    Some(team) => team,
                    // A map nebula answers a team, as the loader's `player` always does: the neutral
                    // team of the map's objects that belong to no seat (read from the loader source, static).
                    None => e.with(|_, u| u.map(|u| u.owner)).or_else(|| e.map_nebula().map(|_| sta_sim::world::NEUTRAL)),
                };
                match owner {
                    Some(o) => Ok(Value::UserData(lua.create_userdata(Player { id: o, ctx: e.ctx.clone() })?)),
                    None => Ok(Value::Nil),
                }
            });
        }
        f.add_field_method_get("perceivedTeam", |lua, e| {
            let owner = {
                let c = e.ctx.borrow();
                e.key.id().filter(|&id| c.alive(id).is_some()).and_then(|id| c.view.perceived_owner(id))
            };
            match owner {
                Some(id) => Ok(Value::UserData(lua.create_userdata(Player { id, ctx: e.ctx.clone() })?)),
                None => Ok(Value::Nil),
            }
        });
        f.add_field_method_get("race", |_, e| {
            let c = e.ctx.borrow();
            if let Some(spawn::Overlay::Text(t)) = spawn::overlay_get(&c, &e.key, "Entity.race") {
                return Ok(t);
            }
            let set = e.key.id().and_then(|id| c.view.attrs.races.binary_search_by_key(&id, |r| r.0).ok().map(|i| c.view.attrs.races[i].1.clone()));
            Ok(set.unwrap_or_else(|| {
                let u = e.key.id().and_then(|id| c.alive(id)).or_else(|| e.key.hint());
                u.and_then(|u| c.def(u)).map(|d| d.race.clone()).unwrap_or_default()
            }))
        });
        // `Entity.race = Race.find(...)`: this unit's race only; the sim refuses a name no unit carries.
        f.add_field_method_set("race", |_, e, value: Value| {
            let mut c = e.ctx.borrow_mut();
            match super::race::race_name(&value) {
                Some(name) => {
                    spawn::assign(&mut c, &e.key, AttrEdit::Race(name));
                }
                None => c.unsupported("Entity.race = non-race"),
            }
            Ok(())
        });
        // Assignments of numbers (SIM-54/55): held for a pending spawn, else one sim edit each.
        // A non-number or non-finite value is counted, never raised.
        for (name, make) in [
            ("crew", AttrEdit::Crew as fn(f64) -> AttrEdit),
            ("maxCrew", AttrEdit::MaxCrew),
            ("maxShields", AttrEdit::MaxShields),
            ("maxHull", AttrEdit::MaxHull),
            ("hullValue", AttrEdit::HullValue),
        ] {
            f.add_field_method_set(name, move |_, e, value: Value| {
                let mut c = e.ctx.borrow_mut();
                let to = match value {
                    Value::Number(n) => n,
                    Value::Integer(n) => n as f64,
                    _ => {
                        c.unsupported(&format!("Entity.{name} = non-number"));
                        return Ok(());
                    }
                };
                if !to.is_finite() {
                    c.unsupported(&format!("Entity.{name} = non-finite number"));
                    return Ok(());
                }
                spawn::assign(&mut c, &e.key, make(to));
                Ok(())
            });
        }
        // `Entity.shields = 1.0`: a fraction of the maximum (SIM-55).
        f.add_field_method_set("shields", |_, e, to: f64| {
            if !to.is_finite() { return Err(mlua::Error::runtime("Entity.shields requires a finite number")); }
            spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::Shields(to));
            Ok(())
        });
        f.add_field_function_set("name", |lua, this: AnyUserData, value: Value| {
            let named = {
                let e = this.borrow::<Entity>()?;
                e.with(|c, u| match u.and_then(|u| c.def(u)) {
                    Some(d) => is_type(&d.class.0, CRAFT) || d.class.0.eq_ignore_ascii_case("wormhole_obj"),
                    None => u.is_some(),
                })
            };
            if !named {
                return super::handle_fields::store(lua, &this, Value::String(lua.create_string("name")?), value);
            }
            let e = this.borrow::<Entity>()?;
            let mut c = e.ctx.borrow_mut();
            if super::roots_world::set_gate_name(&mut c, &e, &value) {
                return Ok(());
            }
            match value {
                Value::String(s) => {
                    spawn::assign(&mut c, &e.key, AttrEdit::Name(s.to_string_lossy().to_string()));
                }
                _ => c.unsupported("Entity.name = non-string"),
            }
            Ok(())
        });
        // SIM-57: `forward = Vector(x, y, z)` faces the unit along (x, z) at once;
        // `omega = Vector(x, y, z)` sets its turn rate, y being the yaw (positive
        // turns +z toward +x, as in Armada II, whose rule the Roots engine is
        // taken to share: not measured on Roots). Bad input is recorded, not raised.
        for (name, label) in [("forward", "Entity.forward"), ("omega", "Entity.omega")] {
            f.add_field_method_set(name, move |_, e, value: Value| {
                let mut c = e.ctx.borrow_mut();
                let num = |t: &mlua::Table, k: &str| match t.raw_get::<Value>(k) {
                    Ok(Value::Number(n)) if n.is_finite() => Some(n),
                    Ok(Value::Integer(n)) => Some(n as f64),
                    _ => None,
                };
                let Value::Table(t) = value else {
                    c.unsupported(&format!("{label} = non-Vector"));
                    return Ok(());
                };
                let (Some(x), Some(y), Some(z)) = (num(&t, "x"), num(&t, "y"), num(&t, "z")) else {
                    c.unsupported(&format!("{label} = a Vector without finite x, y and z"));
                    return Ok(());
                };
                let edit = if name == "forward" {
                    // Scaled to unit size here only to keep the Fixed conversion in range.
                    let m = x.abs().max(z.abs());
                    if m < 1e-9 {
                        c.unsupported("Entity.forward = a Vector with no horizontal direction");
                        return Ok(());
                    }
                    AttrEdit::Heading(x / m, z / m)
                } else {
                    AttrEdit::Omega(-y.clamp(-(sta_sim::command::MAX_SCRIPT_OMEGA as f64), sta_sim::command::MAX_SCRIPT_OMEGA as f64))
                };
                let _ = label;
                spawn::assign(&mut c, &e.key, edit);
                Ok(())
            });
        }
        // `entity.omega` reads the unit's turn rate as the setter writes it, `(0, yaw, 0)`: STA64's
        // units have no pitch or roll rate, and the original damps a written one back to nothing
        // (read from the executable, static). A write reads back until the sim's view shows it; a
        // dead handle reads the zero vector.
        f.add_field_method_get("omega", |lua, e| {
            let c = e.ctx.borrow();
            let rate = spawn::overlay_num(&c, &e.key, "Entity.omega").unwrap_or_else(|| {
                e.key.id().filter(|&id| c.alive(id).is_some()).map_or(0.0, |id| f64::from(c.view.script_reads.turn_rate(id).to_f32()))
            });
            vector(lua, (0.0, if rate == 0.0 { 0.0 } else { -rate }, 0.0))
        });
        // MMM's craft autonomy properties and `systems` table (`craft`).
        for (name, kind) in [
            ("movementAutonomy", sta_sim::command::AutonomyKind::Movement),
            ("specialWeaponAutonomy", sta_sim::command::AutonomyKind::SpecialWeapon),
        ] {
            f.add_field_method_get(name, move |_, e| Ok(super::craft::autonomy(e, kind)));
            f.add_field_method_set(name, move |_, e, value: Value| {
                super::craft::set_autonomy(e, kind, &value);
                Ok(())
            });
        }
        f.add_field_method_get("systems", super::craft::systems);
        super::roots_fields::add_entity_fields(f);
        super::roots_objects::add_entity_fields(f);
        super::roots_production::add_entity_fields(f);
        super::roots_world::add_entity_fields(f);
        super::roots_docks::add_entity_fields(f);
        super::roots_economy::add_entity_fields(f);
        f.add_field_function_set("owner", |lua, this: AnyUserData, value: Value| {
            if super::roots_fields::set_gate_owner(&*this.borrow::<Entity>()?, &value)? {
                return Ok(());
            }
            super::handle_fields::store(lua, &this, Value::String(lua.create_string("owner")?), value)
        });
        f.add_field_method_get("hooks", |lua, e| super::entity_hook::hooks(lua, &e.ctx, &e.key));
        // The draw scale (`script_draw`).
        f.add_field_method_get("scale", super::script_draw::scale);
        f.add_field_function_set("scale", |_, this: AnyUserData, value: Value| super::script_draw::set_scale(&this, value));
        // MMM's nebula spin weights (`deltaRoll`, `deltaPitch`, `deltaYaw`): the three tumble weights of a
        // nebula, zeroed by MMM on every nebula at mission start (the Roots nebulae have none anyway) and read
        // by nothing but the drawing (the loader source and the executable, static). On a nebula a write keeps
        // the weight for that nebula, which every handle of it reads, and sends all three to the clients;
        // on anything else the names are unknown fields, stored on the handle.
        for (axis, name) in ["deltaRoll", "deltaPitch", "deltaYaw"].into_iter().enumerate() {
            f.add_field_function_get(name, move |lua, this: AnyUserData| {
                let nebula = this.borrow::<Entity>()?.spin_target();
                match nebula {
                    Some(id) => Ok(Value::Number(this.borrow::<Entity>()?.ctx.borrow().script_text.spin(id)[axis].to_f32().into())),
                    None => Ok(super::handle_fields::stored(&this, &Value::String(lua.create_string(name)?))?.unwrap_or(Value::Nil)),
                }
            });
            f.add_field_function_set(name, move |lua, this: AnyUserData, value: Value| {
                let nebula = this.borrow::<Entity>()?.spin_target();
                let Some(id) = nebula else {
                    return super::handle_fields::store(lua, &this, Value::String(lua.create_string(name)?), value);
                };
                let weight = match value {
                    Value::Integer(i) if i.unsigned_abs() < 1 << 31 => sta_core::Fixed::from_int(i as i32),
                    Value::Number(n) if n.is_finite() && n.abs() < 2_147_483_648.0 => sta_core::Fixed::from_f64(n),
                    _ => return Err(mlua::Error::runtime(format!("Nebula.{name} requires a finite number"))),
                };
                let e = this.borrow::<Entity>()?;
                super::script_text::spin_nebula(&e.ctx, id, axis, weight);
                Ok(())
            });
        }
        // `odf` is the ODF name as a string (`class` is the class object, with
        // `odf`/`name`/`label`: `roots_objects`).
        // Converted MMM scripts compare this property with file names such
        // as "fente.odf", while content keys remain canonical stems.
        f.add_field_method_get("odf", |_, e| Ok(e.with(|c, u| {
            let nebula = e.key.id().and_then(|id| map_nebula::index(c, id));
            let name = nebula.map(|i| map_nebula::odf(c, i).to_owned()).or_else(|| u.map(|u| c.odf_name(u))).unwrap_or_default();
            if name.is_empty() || odf_stem(&name) != name { name } else { format!("{name}.odf") }
        })));
        f.add_field_method_get("label", |_, e| {
            Ok(match &e.key {
                EntityRef::Spawn(h) if e.key.pending() => h.inherit_label.as_ref().map(|(_, l)| l.clone()),
                key => key.id().and_then(|id| {
                    let c = e.ctx.borrow();
                    let nebula = map_nebula::index(&c, id).map(|i| map_nebula::label(&c, i).map(str::to_owned));
                    nebula.unwrap_or_else(|| c.labels.get(&id).cloned())
                }),
            })
        });
        // MMM `cloaked` (read-only): the engine's "is cloaked" test, true in every cloak state:
        // engaging, fully cloaked and decloaking (read from the Roots MMM loader, static). The
        // sim's view carries a cloak row for exactly those states.
        f.add_field_method_get("cloaked", |_, e| {
            Ok(e.with(|c, u| u.is_some_and(|u| u.flags.contains(UnitFlags::CLOAKED) || c.view.cloak_of(u.id).is_some())))
        });
        // MMM `canCloak` (read-only): the engine's own ability check, called directly: the unit
        // carries a cloaking device, the device is researched and the special energy covers its
        // cost. The current cloak state and disabled weapons are not looked at (read from the
        // executable, static).
        f.add_field_method_get("canCloak", |_, e| {
            Ok(e.with(|c, u| {
                let (Some(u), Some(db)) = (u, c.content.as_deref()) else { return false };
                let Some(def) = db.unit(u.def) else { return false };
                let Some((_, w)) = sta_sim::specials::specials_of(db, def).find(|s| s.0 == sta_sim::specials::SpecialKind::Cloak) else {
                    return false;
                };
                // A pool starts full; a unit without one never has the energy for a cost.
                let energy = u.energy.map(|[now, _]| now).or((def.special_energy_max > sta_core::Fixed::ZERO).then_some(def.special_energy_max));
                energy.map_or(w.energy_cost <= sta_core::Fixed::ZERO, |e| e >= w.energy_cost)
                    && sta_sim::specials::a1_weapon_researched(&c.view, db, u.id, w)
            }))
        });
        // The engine's per-object invincible flag, apart from `CraftCannotDie`.
        f.add_field_method_get("invincible", |_, e| {
            Ok(e.with(|c, u| u.is_some_and(|u| c.view.script_reads.is_invincible(u.id))))
        });
        f.add_field_method_set("invincible", |_, e, on: bool| {
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::Invincible(on));
            Ok(())
        });
        // `hull = v` is `hullValue = v * maxHull` (the same engine setter, so no destroy at 0); the
        // maximum as a read shows it now. A handle naming nothing live changes nothing.
        f.add_field_method_set("hull", |_, e, to: f64| {
            if !to.is_finite() { return Err(mlua::Error::runtime("entity.hull requires a finite value")); }
            let max = e.num_or("Entity.maxHull", DEAD_HULL, |u| u.hull[1].to_f32() as f64);
            let mut c = e.ctx.borrow_mut();
            if max < 0.0 {
                c.unsupported("entity.hull: entity not alive");
                return Ok(());
            }
            let value = f64::from(to as f32 * max as f32);
            if !value.is_finite() {
                c.unsupported("Entity.hull = non-finite number");
                return Ok(());
            }
            spawn::assign(&mut c, &e.key, AttrEdit::HullValue(value.clamp(-1.0e9, 1.0e9)));
            Ok(())
        });
        f.add_field_method_set("player", |_, e, p: Value| {
            let mut c = e.ctx.borrow_mut();
            match (e.key.id(), player_of(&c, &p)) {
                (Some(id), Some(p)) => super::edit_feedback::queue(&mut c, "Entity.player", Edit::Team(id, p))?,
                (None, _) => c.unsupported("entity.player: pending or failed spawn"),
                (_, None) => c.unsupported("entity.player = non-player"),
            }
            Ok(())
        });
        f.add_field_method_set("forceOntoMap", |_, e, value: Value| {
            let Value::Boolean(enabled) = value else {
                return Err(mlua::Error::runtime("Entity.forceOntoMap requires a boolean"));
            };
            if e.key.id().is_some_and(|id| e.ctx.borrow().alive(id).is_none()) {
                return Err(mlua::Error::runtime("Entity.forceOntoMap requires a live object"));
            }
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::ForceOntoMap(enabled));
            Ok(())
        });
        f.add_field_method_set("perceivedTeam", |_, e, value: Value| {
            if matches!(&value, Value::Number(n) if !n.is_finite() || n.fract() != 0.0) {
                return Err(mlua::Error::runtime("Entity.perceivedTeam requires a Player or integral player number"));
            }
            let destination = player_of(&e.ctx.borrow(), &value)
                .filter(|p| p.is_player() || *p == sta_sim::world::NEUTRAL)
                .ok_or_else(|| mlua::Error::runtime("Entity.perceivedTeam requires a real Player or neutral"))?;
            if e.key.id().is_some_and(|id| e.ctx.borrow().alive(id).is_none()) {
                return Err(mlua::Error::runtime("Entity.perceivedTeam requires a live object"));
            }
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::PerceivedTeam(destination));
            Ok(())
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method("isType", |_, e, t: Value| {
            if e.map_nebula().is_some() {
                return Ok(is_type_value(map_nebula::NEBULA_CLASS, &t));
            }
            Ok(e.with(|c, u| match u.and_then(|u| c.def(u)) {
                Some(d) => is_type_value(&d.class.0, &t),
                None => u.is_some() && is_type_value("", &t),
            }))
        });
        m.add_method("canPlayerSee", |_, e, p: Value| {
            let c = e.ctx.borrow();
            let Some(p) = player_of(&c, &p) else { return Ok(false) };
            let Some(id) = e.key.id() else { return Ok(false) };
            // The player's own scan, not an ally's (read from the executable, static).
            Ok(c.scans(p, id))
        });
        m.add_method("remove", |_, e, _: MultiValue| {
            e.remove();
            Ok(())
        });
        m.add_method("cloak", |_, e, _: MultiValue| {
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::Cloak(true));
            Ok(())
        });
        m.add_method("decloak", |_, e, _: MultiValue| {
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::Cloak(false));
            Ok(())
        });
        m.add_method("immediateCloak", |_, e, _: MultiValue| {
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::ImmediateCloak);
            Ok(())
        });
        // `addWeapon(name)`: an extra weapon of the class `name` for as long as the craft lives (read from
        // the loader source and the executable, static). A name that is no weapon is counted.
        m.add_method("addWeapon", |_, e, name: Value| {
            let Value::String(name) = name else {
                return Err(mlua::Error::runtime("Entity:addWeapon requires a weapon name"));
            };
            let name = name.to_str()?.to_owned();
            let mut c = e.ctx.borrow_mut();
            let weapon = c.content.as_ref().and_then(|db| db.key(odf_stem(&name)).filter(|&k| db.weapon(k).is_some()));
            match weapon.filter(|_| c.has_loader_hook()) {
                Some(weapon) => {
                    spawn::queue_action(&mut c, e.key.clone(), EntityAction::AddWeapon(weapon));
                }
                None => c.unsupported(&format!("Entity:addWeapon: weapon '{name}' not found")),
            }
            Ok(())
        });
        m.add_method("explode", |_, e, _: MultiValue| {
            spawn::queue_action(&mut e.ctx.borrow_mut(), e.key.clone(), EntityAction::Explode);
            Ok(())
        });
        // MMM's entity hooks (`entity_hook`).
        m.add_method("hook", |_, e, args: MultiValue| super::entity_hook::hook(&e.ctx, &e.key, &args.into_vec()));
        m.add_method("unhook", |_, e, which: Value| super::entity_hook::unhook(&e.ctx, &e.key, &which));
        // `entity:replace(odf)`: Armada II's `ReplaceObject` as the Fleet Operations hook has it
        // (`mmm_loader.dll` and the hook, static): `odf` is built in the object's place, for its
        // owner, with its race and label and a replacement link, and the object goes silently; this
        // handle names the new object at once, the other handles of the old one from the update
        // pass that sees the replacement (with their `OnReplace` hooks). An ODF the content lacks
        // keeps the object and leaves this handle naming nothing. A dead handle does nothing.
        // Outside the hook profiles it is the stock removal and spawn: an unknown ODF is counted and
        // keeps the handle.
        m.add_function("replace", |_, (this, odf): (AnyUserData, Value)| {
            let Value::String(odf) = odf else {
                return Err(mlua::Error::runtime("Entity:replace requires an ODF name"));
            };
            let odf = odf.to_str()?.to_owned();
            let ctx = this.borrow::<Entity>()?.ctx.clone();
            let Some(id) = this.borrow::<Entity>()?.key.id() else { return Ok(()) };
            let replacement = {
                let mut c = ctx.borrow_mut();
                if c.alive(id).is_none() {
                    return Ok(());
                }
                let key = c.content.as_ref().and_then(|db| db.key(odf_stem(&odf)).filter(|k| db.unit(*k).is_some()));
                let Some(key) = key else {
                    c.unsupported(&format!("Entity:replace: ODF '{odf}' not found"));
                    if spawn::hook_replaces(&c) {
                        drop(c);
                        this.borrow_mut::<Entity>()?.key = EntityRef::Existing(EntityId::NONE);
                    }
                    return Ok(());
                };
                spawn::queue_replacement(&mut c, key, id).map_err(mlua::Error::runtime)?
            };
            this.borrow_mut::<Entity>()?.key = replacement;
            Ok(())
        });
        m.add_method("giveOrder", |_, e, args: MultiValue| {
            give_order(&e.ctx, e.key.clone(), &args);
            Ok(())
        });
        m.add_meta_method(MetaMethod::Eq, |_, e, o: UserDataRef<Entity>| Ok(Rc::ptr_eq(&e.ctx, &o.ctx) && e.key.same_entity(&o.key)));
        m.add_meta_method(MetaMethod::ToString, |_, e, ()| Ok(match e.key.id() {
            Some(id) => format!("Entity#{}", id.0),
            None => format!("Entity<{}>", if e.key.pending() { "pending" } else { "invalid" }),
        }));
        super::handle_fields::add(m, "entity");
    }
}

/// `unit:giveOrder(Order.X, target?, queue?)`. Orders the sim has no
/// command for are counted in `Ctx::unsupported`.
fn give_order(ctx: &Shared, key: EntityRef, args: &MultiValue) {
    // Without a unit (no second argument, or a number) MMM hands the engine the caller itself as
    // the object, through the call that acts only on a live craft (MMM loader source, read; the
    // engine call read from the executable, static). A nil second argument selects the object
    // form instead, which has no such check: it keeps the object form's handling below.
    let without_unit = matches!(args.get(1), None | Some(Value::Integer(_) | Value::Number(_)));
    if without_unit && let Some(id) = key.id() {
        let c = ctx.borrow();
        if !c.alive(id).is_some_and(|unit| super::a2::queries::engine_craft(&c, unit)) {
            return;
        }
    }
    let parsed = parse_order(ctx, args);
    match parsed {
        Ok(intent) if without_unit => { spawn::queue_action(&mut ctx.borrow_mut(), key, EntityAction::SelfOrder(intent)); }
        Ok(intent) => { spawn::queue_action(&mut ctx.borrow_mut(), key, EntityAction::Order(intent)); }
        Err(reason) => ctx.borrow_mut().unsupported(&reason),
    }
}

/// Entities matching a filter, ascending id.
fn odf_stem(name: &str) -> &str {
    if name.get(name.len().saturating_sub(4)..).is_some_and(|s| s.eq_ignore_ascii_case(".odf")) {
        &name[..name.len() - 4]
    } else {
        name
    }
}

fn validate_owner_filter(ctx: &Shared, value: &Value, owner: Option<sta_core::PlayerId>) -> mlua::Result<()> {
    if !value.is_nil() && owner.is_none() && ctx.borrow().player_numbering == super::PlayerNumbering::ArmadaTeams {
        return Err(mlua::Error::runtime("EntityFinder requires a valid Armada team number or Player"));
    }
    Ok(())
}

fn find(lua: &Lua, ctx: &Shared, filter: &Value, predicates: &[mlua::Function], cap: Option<usize>) -> mlua::Result<Vec<EntityRef>> {
    let ci = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let (mut label, mut odf, mut class, mut ty, mut owner) = (None, None, None, None, None);
    let mut any_name: Option<String> = None;
    let mut circle = None;
    match filter {
        Value::String(s) => any_name = Some(s.to_string_lossy()),
        Value::Table(t) => {
            label = t.get::<Value>("label")?.as_string().map(|s| s.to_string_lossy());
            odf = t.get::<Value>("odf")?.as_string().map(|s| s.to_string_lossy());
            class = t.get::<Value>("class")?.as_string().map(|s| s.to_string_lossy());
            ty = Some(t.get::<Value>("type")?).filter(|v| !v.is_nil());
            let player = t.get::<Value>("player")?;
            owner = player_of(&ctx.borrow(), &player);
            validate_owner_filter(ctx, &player, owner)?;
            let centre = point_of(ctx, &t.get::<Value>("center")?);
            let radius: Option<f64> = t.get("radius")?;
            if let (Some(p), Some(r)) = (centre, radius) {
                circle = Some((p, r));
            }
        }
        Value::Integer(_) | Value::Number(_) | Value::UserData(_) => {
            owner = player_of(&ctx.borrow(), filter);
            validate_owner_filter(ctx, filter, owner)?;
        }
        _ => {}
    }
    // Filter fields may execute Lua and queue edits. Borrow the view only
    // after all such lookups finish, as with the predicates below.
    let c = ctx.borrow();
    // One candidate's ODF name, class label, map label, owner and place.
    let pass_one = |name: &str, cls: &str, lab: Option<&str>, own: Option<sta_core::PlayerId>, pos: (f64, f64, f64)| -> bool {
        if any_name.as_ref().is_some_and(|a| !(lab.is_some_and(|l| ci(l, a)) || ci(odf_stem(name), odf_stem(a)) || ci(cls, a))) {
            return false;
        }
        if label.as_deref().is_some_and(|l| !lab.is_some_and(|x| ci(x, l))) {
            return false;
        }
        if odf.as_deref().is_some_and(|o| !ci(odf_stem(name), odf_stem(o))) {
            return false;
        }
        if class.as_deref().is_some_and(|k| !ci(cls, k)) {
            return false;
        }
        if ty.as_ref().is_some_and(|t| !is_type_value(cls, t)) {
            return false;
        }
        if owner.is_some_and(|o| own != Some(o)) {
            return false;
        }
        !circle.is_some_and(|(p, r)| dist(pos, p) > r)
    };
    let pass = |u: &UnitView, lab: Option<&str>| -> bool {
        let cls = c.def(u).map(|d| d.class.0.as_str()).unwrap_or("");
        pass_one(&c.odf_name(u), cls, lab, Some(u.owner), pos_f64(u.pos))
    };
    let mut out = Vec::new();
    for u in &c.view.units {
        if u.flags.contains(UnitFlags::DYING) || spawn::is_killed(&c, u.id) {
            continue;
        }
        if pass(u, c.labels.get(&u.id).map(String::as_str)) {
            out.push(u.id);
        }
    }
    // The map's nebulae after the units: the loader's finder walks every live object (read from the
    // loader source, static). A map nebula belongs to the neutral team, as its `player` says.
    for id in map_nebula::handles(&c) {
        let Some(i) = map_nebula::index(&c, id) else { continue };
        let pos = pos_f64(map_nebula::position(&c, i));
        if pass_one(map_nebula::odf(&c, i), map_nebula::NEBULA_CLASS, map_nebula::label(&c, i), Some(sta_sim::world::NEUTRAL), pos) {
            out.push(id);
        }
    }
    out.sort();
    let mut out: Vec<EntityRef> = out.into_iter().map(EntityRef::Existing).collect();
    for h in spawn::pending_spawns(&c) {
        if pass(&h.hint, h.inherit_label.as_ref().map(|(_, l)| l.as_str())) {
            out.push(EntityRef::Spawn(h));
        }
    }
    drop(c);
    if predicates.is_empty() && filter.as_function().is_none() {
        out.truncate(cap.unwrap_or(usize::MAX));
        return Ok(out);
    }
    // Lua predicates may query entities or queue commands. Never retain a
    // context borrow while calling them, and snapshot candidate IDs first.
    let mut matched = Vec::new();
    for key in out {
        let entity = entity_ref_value(lua, ctx, key.clone())?;
        let mut keep = true;
        for predicate in predicates.iter().chain(filter.as_function()) {
            match predicate.call::<bool>(entity.clone()) {
                Ok(true) => {}
                Ok(false) => {
                    keep = false;
                    break;
                }
                // MMM logs a filter's error and counts the filter as passed: the other filters
                // still run and the candidate stays unless one of them rejects it
                // (`mmm_loader.dll`, static). It then stops the mission script; STA64 goes on.
                Err(e) => {
                    let mut c = ctx.borrow_mut();
                    if c.log.len() < 1000 {
                        c.log.push(format!("EntityFinder filter failed: {e}"));
                    }
                    c.unsupported("EntityFinder filter error (counted as passed)");
                }
            }
        }
        if keep {
            matched.push(key);
            // The loader stops at the cap: later candidates are not filtered at all.
            if Some(matched.len()) == cap {
                break;
            }
        }
    }
    Ok(matched)
}

/// The filter argument of `finder:find(f)`, with or without `self`.
fn filter_arg(args: &MultiValue) -> Value {
    match args.len() {
        0 => Value::Nil,
        1 => args[0].clone(),
        _ => args[1].clone(),
    }
}

/// `finder:find(n)`: MMM's counted form, where a number is the most matches to return, not a
/// filter; the search stops at the n-th match (`mmm_loader.dll`, read from its source). A count
/// below one returns every match, as the loader's check only stops at exactly n. Any other
/// argument is STA64's filter (label or ODF name, table, Player).
fn find_args(args: &MultiValue) -> (Value, Option<usize>) {
    match filter_arg(args) {
        Value::Integer(n) => (Value::Nil, usize::try_from(n).ok().filter(|&n| n >= 1)),
        Value::Number(n) if n.is_finite() => (Value::Nil, (n.trunc() >= 1.0).then(|| n.trunc().min(usize::MAX as f64) as usize)),
        other => (other, None),
    }
}

fn finder_methods(lua: &Lua, ctx: &Shared, predicates: Vec<mlua::Function>) -> mlua::Result<mlua::Table> {
    let finder = lua.create_table()?;
    let c = ctx.clone();
    let pred = predicates.clone();
    finder.set(
        "find",
        lua.create_function(move |lua, args: MultiValue| {
            let (filter, cap) = find_args(&args);
            let found = find(lua, &c, &filter, &pred, cap)?;
            let t = lua.create_table()?;
            for (i, key) in found.into_iter().enumerate() {
                t.set(i + 1, entity_ref_value(lua, &c, key)?)?;
            }
            Ok(t)
        })?,
    )?;
    let c = ctx.clone();
    finder.set(
        "findOne",
        lua.create_function(move |lua, args: MultiValue| match find(lua, &c, &filter_arg(&args), &predicates, Some(1))?.into_iter().next() {
            Some(key) => entity_ref_value(lua, &c, key),
            None => Ok(Value::Nil),
        })?,
    )?;
    Ok(finder)
}

/// Whether `t` is an instance of a script's luabind class (`class 'Name'`): a userdata in the
/// loader, a table whose metatable is the class here.
fn class_instance(t: &mlua::Table) -> bool {
    t.metatable().is_some_and(|mt| matches!(mt.raw_get::<Value>("__name"), Ok(Value::String(_))))
}

/// An object filter: its `evaluate(self, entity)`, looked up at each call as a Lua method call
/// does; `None` when it has no `evaluate`.
fn object_filter(lua: &Lua, object: &mlua::Table) -> mlua::Result<Option<mlua::Function>> {
    if !matches!(object.get::<Value>("evaluate")?, Value::Function(_)) {
        return Ok(None);
    }
    lua.load("local o = ...; return function(e) return o:evaluate(e) end")
        .set_name("=EntityFinder evaluate")
        .call::<mlua::Function>(object.clone())
        .map(Some)
}

/// The filters of `EntityFinder(x)`, as MMM's constructor reads them (`mmm_loader.dll`, static):
/// a function is one filter; an object (a class instance) with `evaluate` is one object filter; a
/// plain table is a list, whose function values are filters, whose objects with `evaluate` are
/// object filters and whose other values are skipped; anything else, or an object without
/// `evaluate`, gives no filter, which every entity passes.
fn finder_filters(lua: &Lua, x: &Value) -> mlua::Result<Vec<mlua::Function>> {
    Ok(match x {
        Value::Function(f) => vec![f.clone()],
        Value::Table(t) if class_instance(t) => object_filter(lua, t)?.into_iter().collect(),
        Value::Table(t) => {
            let mut out = Vec::new();
            for pair in t.pairs::<Value, Value>() {
                match pair?.1 {
                    Value::Function(f) => out.push(f),
                    Value::Table(o) if class_instance(&o) => out.extend(object_filter(lua, &o)?),
                    _ => {}
                }
            }
            out
        }
        _ => Vec::new(),
    })
}

pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let entities: mlua::Table = lua.globals().raw_get("Entity")?;
    entities.raw_set("remove", lua.create_function(|_, args: MultiValue| {
        if args.len() != 1 {
            return Err(mlua::Error::runtime("Entity.remove expects one Entity handle"));
        }
        let Value::UserData(value) = &args[0] else {
            return Err(mlua::Error::runtime("Entity.remove requires an Entity handle"));
        };
        let entity = value.borrow::<Entity>()
            .map_err(|_| mlua::Error::runtime("Entity.remove requires an Entity handle"))?;
        entity.remove();
        Ok(())
    })?)?;
    let c = ctx.clone();
    entities.raw_set("add", lua.create_function(move |lua, args: MultiValue| {
        if args.len() != 3 {
            return Err(mlua::Error::runtime("Entity.add expects ODF, player and Vector"));
        }
        let Value::String(name) = &args[0] else {
            return Err(mlua::Error::runtime("Entity.add requires an ODF name"));
        };
        let name = name.to_str()?.to_owned();
        if let Value::Number(n) = &args[1]
            && (!n.is_finite() || n.fract() != 0.0) {
            return Err(mlua::Error::runtime("Entity.add requires an integer player slot"));
        }
        let owner = player_of(&c.borrow(), &args[1])
            .filter(|p| p.is_player() || *p == sta_sim::world::NEUTRAL)
            .ok_or_else(|| mlua::Error::runtime("Entity.add requires a valid player or neutral owner in the configured numbering mode"))?;
        let Value::Table(point) = &args[2] else {
            return Err(mlua::Error::runtime("Entity.add requires a Vector"));
        };
        // Read Lua fields before borrowing the context: user-defined table
        // lookups may reenter the API. Coordinates must fit the sim's fixed point.
        let (x, y, z) = (point.get::<f64>("x")?, point.get::<Option<f64>>("y")?.unwrap_or(0.0), point.get::<f64>("z")?);
        if [x, y, z].iter().any(|v| !v.is_finite() || !(-2147483648.0..2147483648.0).contains(v)) {
            return Err(mlua::Error::runtime("Entity.add position must be finite and fit 32.32 fixed point"));
        }
        // An ODF the engine does not find: it logs "ODF not found" and returns nil (Roots, read
        // from the executable, static). The miss is reported here as an unsupported call, since
        // STA64's content may simply lack what the original install has.
        let key = {
            let mut c = c.borrow_mut();
            let key = c.content.as_ref().and_then(|db| db.key(odf_stem(&name)).filter(|key| db.unit(*key).is_some()));
            match key {
                Some(key) => key,
                None => {
                    c.unsupported(&format!("Entity.add: ODF '{name}' not found"));
                    return Ok(Value::Nil);
                }
            }
        };
        let key = spawn::queue_spawn(&mut c.borrow_mut(), key, owner, to_vec3(x, y, z))
            .map_err(mlua::Error::runtime)?;
        Ok(Value::UserData(lua.create_userdata(Entity { key, ctx: c.clone() })?))
    })?)?;
    // `EntityFinder()` makes an object with the same methods; the methods
    // ignore `self`, so `EntityFinder.find(f)` works too.
    let class = lua.create_table()?;
    let methods = finder_methods(lua, ctx, Vec::new())?;
    let class_mt = lua.create_table()?;
    let c = ctx.clone();
    class_mt.set(
        "__call",
        lua.create_function(move |lua, args: MultiValue| {
            if args.len() > 2 {
                return Err(mlua::Error::runtime("EntityFinder expects at most one predicate"));
            }
            let predicates = finder_filters(lua, args.get(1).unwrap_or(&Value::Nil))?;
            let o = lua.create_table()?;
            let omt = lua.create_table()?;
            omt.set("__index", finder_methods(lua, &c, predicates)?)?;
            o.set_metatable(Some(omt))?;
            Ok(o)
        })?,
    )?;
    class_mt.set("__index", methods)?;
    class.set_metatable(Some(class_mt))?;
    lua.globals().raw_set("EntityFinder", class)?;
    Ok(())
}

/// An entity handle for `id`. The context must not be borrowed mutably.
pub(crate) fn handle(lua: &Lua, ctx: &Shared, id: EntityId) -> mlua::Result<AnyUserData> {
    let key = ctx.borrow().unit_refs.borrow_mut().get(id);
    lua.create_userdata(Entity { key, ctx: ctx.clone() })
}
