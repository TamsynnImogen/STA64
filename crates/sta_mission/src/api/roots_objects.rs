//! More Roots Lua loader names on existing seams (#2028 batch R1, part 2). Each follows MMM's
//! loader (`mmm_loader.dll`, read from its source and binary, static) and the engine it calls
//! (read from the executable, static):
//!
//! - entity `aiControlled` is the engine's AI-team test of the unit's owner (`IsAITeam`, the
//!   per-team flag the AI switches set), false for a dead handle;
//! - entity `accel` and `alpha` are the engine's acceleration and angular acceleration fields.
//!   The engine's movement controllers recompute (hover craft) or ignore (smooth craft) them, so a
//!   write never changes motion: STA64 stores what the script wrote and reads it back (the zero
//!   vector before any write). A hover craft in the original reports its controller's last value
//!   instead (interim; docs/todo);
//! - entity `class` is the class object: `label` (the class label), `odf` (the ODF file name) and
//!   `name` (the ODF's `unitName`, as authored). `name = s` would rewrite the class for every unit of
//!   it, which is not in STA64 yet: accepted and counted, no effect;
//! - on a repair ship's class object, `repairRate` is the class's `repairRate` (the engine's class
//!   default when the ODF has none). The loader's `class` property builds the class object through
//!   its class factory, which makes a repair ship's class a `RepairShipClass` and every terrain
//!   object's class a plain `GameObjectClass`: the area-effect, black hole, latinum nebula, scrap
//!   and utritium ball class objects are built only by the object wrappers' own `getClass`, which
//!   nothing in the loader calls (read from the Roots binary, static). Their properties therefore
//!   read nil on every class object, as in Roots. Every class-object setter would change the class
//!   for every unit of it, which is not in STA64 yet: accepted and counted, no effect;
//! - `Map.min` and `Map.max` are the map's bounds. Their setters rewrite the bounds mid-game, which
//!   is not in STA64 yet: accepted and counted, no effect;
//! - `Resources.Type` is the loader's resource numbering;
//! - `Map:loadStarfield(model, odf)` asks the client for that background, and `Map_.Visibility` holds the
//!   loader's three visibility numbers while `Map.Visibility` is nil.

use std::collections::BTreeMap;

use mlua::{Lua, UserData, UserDataFields, UserDataMethods, Value};
use sta_core::{ContentKey, EntityId};

use super::entity::Entity;
use super::script_sight::Visibility;
use super::{Shared, vector};
use sta_sim::present::{Arg, Presentation};

/// What the script wrote to `accel` and `alpha`, by unit.
#[derive(Default)]
pub(crate) struct Store {
    accel: BTreeMap<EntityId, [f64; 3]>,
    alpha: BTreeMap<EntityId, [f64; 3]>,
}

impl Store {
    fn field(&mut self, alpha: bool) -> &mut BTreeMap<EntityId, [f64; 3]> {
        if alpha { &mut self.alpha } else { &mut self.accel }
    }
}

/// A `Vector` a script assigns: finite `x`, `y` and `z`.
fn vector_value(label: &str, v: &Value) -> mlua::Result<[f64; 3]> {
    let bad = || mlua::Error::runtime(format!("{label} requires a Vector"));
    let Value::Table(t) = v else { return Err(bad()) };
    let num = |k: &str| match t.get::<Value>(k) {
        Ok(Value::Integer(n)) => Ok(n as f64),
        Ok(Value::Number(n)) if n.is_finite() => Ok(n),
        _ => Err(bad()),
    };
    Ok([num("x")?, num("y")?, num("z")?])
}

/// The engine's `repairRate` when the ODF has none (read from the executable, static; the Roots
/// hook's repair ship class keeps it).
pub(crate) const REPAIR_RATE_DEFAULT: f32 = 0.2;

/// Properties MMM's loader registers on the terrain class objects (`AreaEffectObjectClass`,
/// `BlackHoleClass`, `LatinumNebulaClass`, `ScrapClass`, `UtritiumBallClass`). Its `class`
/// property never builds those objects (see the module notes), so they read nil.
const TERRAIN_CLASS_FIELDS: [&str; 11] =
    ["radius", "gravityRadius", "eventRadius", "gravityForce", "rotation", "scaleSize", "rotationSpeed", "damage", "lifetime", "scalingStepSize", "scalingCount"];

/// The class object behind `entity.class`.
struct GameObjectClass {
    label: String,
    odf: String,
    name: String,
    /// `Some` on a repair ship's class (a `RepairShipClass`): its `repairRate`.
    repair_rate: Option<f32>,
    ctx: Shared,
}

impl GameObjectClass {
    /// The loader's class type, as a counted setter names it.
    fn type_name(&self) -> &'static str {
        if self.repair_rate.is_some() { "RepairShipClass" } else { "GameObjectClass" }
    }

    /// `<type>.<field> = v`: the class for every unit of it, which is not in STA64 yet.
    fn count_setter(&self, field: &str) {
        let what = format!("{}.{field} = v (class data at run time, not in STA64 yet)", self.type_name());
        self.ctx.borrow_mut().unsupported(&what);
    }
}

impl UserData for GameObjectClass {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("label", |_, c| Ok(c.label.clone()));
        f.add_field_method_get("odf", |_, c| Ok(c.odf.clone()));
        f.add_field_method_get("name", |_, c| Ok(c.name.clone()));
        f.add_field_method_set("name", |_, c, _: Value| {
            c.ctx.borrow_mut().unsupported("GameObjectClass.name = s (class data at run time, not in STA64 yet)");
            Ok(())
        });
        f.add_field_method_get("repairRate", |_, c| Ok(c.repair_rate.map(f64::from)));
        f.add_field_method_set("repairRate", |_, c, _: Value| {
            c.count_setter("repairRate");
            Ok(())
        });
        for field in TERRAIN_CLASS_FIELDS {
            f.add_field_method_get(field, |_, _| Ok(Value::Nil));
            f.add_field_method_set(field, move |_, c, _: Value| {
                c.count_setter(field);
                Ok(())
            });
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_meta_method(mlua::MetaMethod::Index, |lua, _, key: Value| super::stub_member(lua, "GameObjectClass", key));
    }
}

/// The fields, on the `Entity` userdata.
pub(crate) fn add_entity_fields<F: UserDataFields<Entity>>(f: &mut F) {
    f.add_field_method_get("aiControlled", |_, e| {
        let Some(owner) = e.with(|_, u| u.map(|u| u.owner)) else { return Ok(false) };
        Ok(super::state_queries::is_ai_team(&mut e.ctx.borrow_mut(), owner, "Entity.aiControlled"))
    });
    for (name, alpha) in [("accel", false), ("alpha", true)] {
        f.add_field_method_get(name, move |lua, e| {
            let v = e.key.id().and_then(|id| e.ctx.borrow_mut().motion.field(alpha).get(&id).copied()).unwrap_or_default();
            vector(lua, (v[0], v[1], v[2]))
        });
        f.add_field_method_set(name, move |_, e, v: Value| {
            let v = vector_value(&format!("Entity.{name}"), &v)?;
            if let Some(id) = e.key.id() {
                e.ctx.borrow_mut().motion.field(alpha).insert(id, v);
            }
            Ok(())
        });
    }
    f.add_field_method_get("class", |lua, e| {
        let nebula = e.map_nebula();
        let def = e.with(|c, u| match nebula {
            Some(i) => c.content.as_ref().and_then(|db| db.key(super::map_nebula::odf(c, i))),
            None => u.map(|u| u.def),
        });
        match def {
            Some(def) => class_value(lua, &e.ctx, def),
            None => Ok(Value::Nil),
        }
    });
}

/// The class object of `def` (nil when the content has no such unit): what `entity.class` and
/// the producer fields that name a class give.
pub(crate) fn class_value(lua: &Lua, ctx: &Shared, def: ContentKey) -> mlua::Result<Value> {
    let class = {
        let c = ctx.borrow();
        c.content.as_ref().and_then(|db| {
            let d = db.unit(def)?;
            let odf = db.name(def).unwrap_or_default().to_owned();
            let odf = if odf.is_empty() || odf.to_ascii_lowercase().ends_with(".odf") { odf } else { format!("{odf}.odf") };
            let repair_rate = d.class.0.eq_ignore_ascii_case("repairship").then(|| d.raw.f32("repairRate").unwrap_or(REPAIR_RATE_DEFAULT));
            Some((d.class.0.clone(), odf, d.raw.quoted("unitName").unwrap_or_default().to_owned(), repair_rate))
        })
    };
    match class {
        Some((label, odf, name, repair_rate)) => {
            Ok(Value::UserData(lua.create_userdata(GameObjectClass { label, odf, name, repair_rate, ctx: ctx.clone() })?))
        }
        None => Ok(Value::Nil),
    }
}

/// `Map`: the map's corners. x and z are the map's own bounds; y is the match's combat floor
/// (`min`) and ceiling (`max`), which a scripted mission always takes from the header's plain
/// pair, the executable's own value for an entry the header omits in the Armada II family (read from the
/// executable, static; [`sta_content::OverviewCfg::match_height_bounds`] at the normal depth).
struct Map(Shared);

impl UserData for Map {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        for (name, max) in [("min", false), ("max", true)] {
            f.add_field_method_get(name, move |lua, m| {
                let (bounds, heights) = {
                    let c = m.0.borrow();
                    let heights = c.content.as_ref().map_or_else(
                        || sta_content::OverviewCfg::default().height_bounds(),
                        |db| db.rules().overview.match_height_bounds(db.profile(), sta_content::MapDepth::Normal),
                    );
                    (c.map_bounds, heights)
                };
                let p = match bounds {
                    Some((lo, hi)) => {
                        let (x, _, z) = super::pos_f64(if max { hi } else { lo });
                        (x, f64::from(if max { heights.1 } else { heights.0 }), z)
                    }
                    None => {
                        m.0.borrow_mut().unsupported(&format!("Map.{name}: the host passed no map bounds"));
                        (0.0, 0.0, 0.0)
                    }
                };
                vector(lua, p)
            });
            f.add_field_method_set(name, move |_, m, _: Value| {
                m.0.borrow_mut().unsupported(&format!("Map.{name} = v (map bounds at run time, not in STA64 yet)"));
                Ok(())
            });
        }
    }

    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        // `loadStarfield(model, odf)` is the engine's background call: with no ODF the one Armada II's
        // `Starfield_Load_Background_Geometry` makes, else its `Starfield_Load_New_Background_Geometry`
        // (the loader source); the client loads the background.
        m.add_method("loadStarfield", |_, map, (model, odf): (Value, Value)| {
            let text = |v: &Value| match v {
                Value::String(s) => Ok(s.to_str()?.to_owned()),
                _ => Err(mlua::Error::runtime("Map:loadStarfield requires (model, odf) strings")),
            };
            let model = text(&model)?;
            let odf = text(&odf)?;
            let call = if odf.is_empty() {
                Presentation::Call { name: "A2.Starfield_Load_Background_Geometry".into(), args: vec![Arg::Text(model)] }
            } else {
                Presentation::Call { name: "A2.Starfield_Load_New_Background_Geometry".into(), args: vec![Arg::Text(model), Arg::Text(odf)] }
            };
            map.0.borrow_mut().edit(sta_sim::command::Edit::Present(call));
            Ok(())
        });
        // `getVisibility(pos, player)`: that seat's own sight of the spot now ([`super::script_sight`]).
        m.add_method("getVisibility", |_, map, (pos, player): (Value, Value)| {
            let at = super::point_of(&map.0, &pos);
            let mut c = map.0.borrow_mut();
            let (Some((x, _, z)), Some(seat)) = (at, super::player::player_of(&c, &player)) else {
                return Err(mlua::Error::runtime("Map:getVisibility requires (position, Player)"));
            };
            let answer = super::script_sight::visibility(&mut c, x, z, seat);
            if answer.is_none() {
                c.unsupported("Map:getVisibility: the game passed no map bounds or no sight");
            }
            Ok(answer.map(|v| v as i64))
        });
        // `Map.Visibility` reads a table of the loader that does not exist, so it is nil; the
        // constants are on `Map_.Visibility` (the loader source).
        m.add_meta_method(mlua::MetaMethod::Index, |lua, _, key: Value| {
            if matches!(&key, Value::String(s) if s.as_bytes() == b"Visibility") {
                return Ok(Value::Nil);
            }
            super::stub_member(lua, "Map", key)
        });
    }
}

/// The loader's visibility numbering (`Map_.Visibility`), which `Map.getVisibility` answers in.
const VISIBILITY: [(&str, i64); 3] = [
    ("Shrouded", Visibility::Shrouded as i64),
    ("Fogged", Visibility::Fogged as i64),
    ("Visible", Visibility::Visible as i64),
];

/// `Map` and `Resources.Type`.
pub(crate) fn install(lua: &Lua, ctx: &Shared) -> mlua::Result<()> {
    let g = lua.globals();
    g.raw_set("Map", lua.create_userdata(Map(ctx.clone()))?)?;
    let class = lua.create_table()?;
    let visibility = lua.create_table()?;
    for (name, value) in VISIBILITY {
        visibility.raw_set(name, value)?;
    }
    class.raw_set("Visibility", visibility)?;
    g.raw_set("Map_", class)?;
    let resources = lua.create_table()?;
    let types = lua.create_table()?;
    for (k, v) in super::roots_fields::RESOURCE_TYPES {
        types.raw_set(k, v)?;
    }
    resources.raw_set("Type", types)?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.create_function(|lua, (_, k): (Value, Value)| super::stub_member(lua, "Resources", k))?)?;
    resources.set_metatable(Some(meta))?;
    g.raw_set("Resources", resources)
}
