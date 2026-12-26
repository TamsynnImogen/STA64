//! MMM's `Craft` class (the Roots Lua loader, `mmm_loader.dll`; rules read from the loader's
//! source and binary, static): its enumerations, the two autonomy properties and the `systems`
//! table.
//!
//! - `Craft.AlertState`, `Craft.MovementAutonomy`, `Craft.WeaponAutonomy` and `Craft.System`
//!   are the loader's numbers (0, 1, 2, ...).
//! - `craft.movementAutonomy = Craft.MovementAutonomy.High` and `specialWeaponAutonomy` call the
//!   engine's level setter directly: the craft takes the level whoever owns it, and, unlike the
//!   autonomy orders, it does not stop. Reads give the level the craft has.
//! - `craft.systems` is a new table each read, `{shields, engines, weapons, lifeSupport,
//!   sensors}`, each with `active`, `permanentDisable`, `hitpoints`, `health` (`hitpoints /
//!   maxHitpoints`) and `maxHitpoints`. The loader writes the system's raw fields: `active` and
//!   `permanentDisable` are two flags and `maxHitpoints` the system's maximum for this craft
//!   (`Edit::CraftSystem`; the engine's step rule that brings an offline system back is in
//!   `sta_sim::craft_systems`). A hit point write becomes the damage that brings the system
//!   there.

use mlua::{Lua, UserData, UserDataFields, Value};
use sta_core::{EntityId, Fixed};
use sta_sim::command::{AutonomyKind, AutonomyLevel, Edit, Subsystem, SystemField};

use super::entity::Entity;
use super::entity_action::{EntityAction, OrderIntent};
use super::{spawn, Ctx, Shared};

/// The loader's numbering of the enumerations of its `Craft` class.
const ENUMS: [(&str, &[(&str, i64)]); 4] = [
    ("AlertState", &[("Red", 0), ("Yellow", 1), ("Green", 2)]),
    ("MovementAutonomy", &[("Low", 0), ("Medium", 1), ("High", 2)]),
    ("WeaponAutonomy", &[("None", 0), ("Medium", 1), ("High", 2)]),
    ("System", &[("Engines", 0), ("LifeSupport", 1), ("Shields", 2), ("Weapons", 3), ("Sensors", 4)]),
];

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let craft = lua.create_table()?;
    for (name, values) in ENUMS {
        let t = lua.create_table()?;
        for (k, v) in values {
            t.raw_set(*k, *v)?;
        }
        craft.raw_set(name, t)?;
    }
    lua.globals().raw_set("Craft", craft)
}

fn slot(kind: AutonomyKind) -> usize {
    match kind {
        AutonomyKind::Movement => 0,
        _ => 1,
    }
}

/// `craft.movementAutonomy` / `specialWeaponAutonomy`: the level the view shows, nil for an
/// entity without one.
pub(super) fn autonomy(e: &Entity, kind: AutonomyKind) -> Value {
    let c = e.ctx.borrow();
    let u = e.key.id().and_then(|id| c.unit(id)).or_else(|| e.key.hint());
    match u.and_then(|u| u.autonomy) {
        Some(levels) => Value::Integer(i64::from(levels[slot(kind)])),
        None => Value::Nil,
    }
}

/// `craft.movementAutonomy = level`: one of the loader's three numbers; anything else is counted.
pub(super) fn set_autonomy(e: &Entity, kind: AutonomyKind, value: &Value) {
    let level = match value {
        Value::Integer(0) => Some(AutonomyLevel::Low),
        Value::Integer(1) => Some(AutonomyLevel::Medium),
        Value::Integer(2) => Some(AutonomyLevel::High),
        Value::Number(n) if *n == 0.0 => Some(AutonomyLevel::Low),
        Value::Number(n) if *n == 1.0 => Some(AutonomyLevel::Medium),
        Value::Number(n) if *n == 2.0 => Some(AutonomyLevel::High),
        _ => None,
    };
    let mut c = e.ctx.borrow_mut();
    let Some(level) = level else {
        let name = if kind == AutonomyKind::Movement { "movementAutonomy" } else { "specialWeaponAutonomy" };
        c.unsupported(&format!("Entity.{name} = a value outside the loader's levels"));
        return;
    };
    spawn::queue_action(&mut c, e.key.clone(), EntityAction::Order(OrderIntent::SetAutonomy { kind, level }));
}

/// The loader's `systems` keys, by STA64's system index (engines, weapons, shield generator,
/// life support, sensors: `appearance.systems` and `held_systems`).
const SYSTEMS: [(&str, Subsystem); 5] = [
    ("engines", Subsystem::Engines),
    ("weapons", Subsystem::Weapons),
    ("shields", Subsystem::Shields),
    ("lifeSupport", Subsystem::LifeSupport),
    ("sensors", Subsystem::Sensors),
];

/// One system of one craft (`CraftSystem`).
struct CraftSystem {
    id: Option<EntityId>,
    n: usize,
    ctx: Shared,
}

impl CraftSystem {
    /// `(online, permanently disabled, [hit points, maximum])`; the maximum is the one a script
    /// wrote for this craft, else the class's.
    fn state(&self) -> (bool, bool, [f64; 2]) {
        let c = self.ctx.borrow();
        let Some(u) = self.id.and_then(|id| c.unit(id)) else { return (false, false, [0.0; 2]) };
        let held = c.view.attrs.held_systems.binary_search_by_key(&u.id, |r| r.0)
            .is_ok_and(|i| c.view.attrs.held_systems[i].1 & (1 << self.n) != 0);
        let row = c.view.script_reads.systems(u.id);
        let permanent = row.is_some_and(|r| r.permanent & (1 << self.n) != 0);
        let system = c.view.appearance.systems(u.id).and_then(|s| s[self.n]);
        // As `state_queries::system_state`: a system at zero hit points counts as offline.
        let online = system.map_or_else(|| super::state_queries::online_without_points(&c, u, self.n, held), |s| s.enabled && s.health[0] > Fixed::ZERO);
        let [now, max] = system.map_or([0.0; 2], |s| [s.health[0].to_f32() as f64, s.health[1].to_f32() as f64]);
        let max = row.and_then(|r| r.max[self.n]).map_or(max, f64::from);
        (online, permanent, [now, max])
    }

    fn write(&self, label: &'static str, field: SystemField) -> mlua::Result<()> {
        let mut c = self.ctx.borrow_mut();
        match self.id.filter(|id| c.alive(*id).is_some()) {
            Some(id) => super::edit_feedback::queue(&mut c, label, Edit::CraftSystem(id, SYSTEMS[self.n].1, field)),
            None => {
                c.unsupported(&format!("{label}: entity not alive"));
                Ok(())
            }
        }
    }

    fn set_points(&self, label: &'static str, to: f64) -> mlua::Result<()> {
        if !to.is_finite() {
            self.ctx.borrow_mut().unsupported(&format!("{label} = non-finite number"));
            return Ok(());
        }
        let (_, _, [now, _]) = self.state();
        let mut c = self.ctx.borrow_mut();
        match self.id.filter(|id| c.alive(*id).is_some()) {
            Some(id) => {
                let damage = Edit::SubsystemDamage(id, SYSTEMS[self.n].1, Fixed::from_f64((now - to).clamp(-1.0e9, 1.0e9)));
                super::edit_feedback::queue(&mut c, label, damage)
            }
            None => {
                c.unsupported(&format!("{label}: entity not alive"));
                Ok(())
            }
        }
    }
}

impl UserData for CraftSystem {
    fn add_fields<F: UserDataFields<Self>>(f: &mut F) {
        f.add_field_method_get("active", |_, s| Ok(s.state().0));
        f.add_field_method_get("permanentDisable", |_, s| Ok(s.state().1));
        f.add_field_method_get("hitpoints", |_, s| Ok(s.state().2[0]));
        f.add_field_method_get("maxHitpoints", |_, s| Ok(s.state().2[1].floor() as i64));
        f.add_field_method_get("health", |_, s| {
            let [now, max] = s.state().2;
            Ok(if max > 0.0 { now / max } else { 0.0 })
        });
        f.add_field_method_set("active", |_, s, on: bool| s.write("CraftSystem.active", SystemField::Active(on)));
        f.add_field_method_set("permanentDisable", |_, s, on: bool| s.write("CraftSystem.permanentDisable", SystemField::PermanentDisable(on)));
        f.add_field_method_set("hitpoints", |_, s, to: f64| s.set_points("CraftSystem.hitpoints", to));
        f.add_field_method_set("health", |_, s, to: f64| {
            let max = s.state().2[1];
            s.set_points("CraftSystem.health", max * to)
        });
        // The loader writes the integer raw.
        f.add_field_method_set("maxHitpoints", |_, s, v: Value| {
            let n = match v {
                Value::Integer(n) => n as f64,
                Value::Number(n) if n.is_finite() => n,
                _ => return Err(mlua::Error::runtime("CraftSystem.maxHitpoints requires a finite number")),
            };
            s.write("CraftSystem.maxHitpoints", SystemField::MaxHitpoints(n.trunc().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32))
        });
    }
}

/// `craft.systems`: a new table each read. An entity that is not a craft has no such property
/// in the loader; it reads nil here.
pub(super) fn systems(lua: &Lua, e: &Entity) -> mlua::Result<Value> {
    let craft = {
        let c: std::cell::Ref<'_, Ctx> = e.ctx.borrow();
        let u = e.key.id().and_then(|id| c.unit(id)).or_else(|| e.key.hint());
        u.is_some_and(|u| c.def(u).is_none_or(|d| super::entity::is_type(&d.class.0, super::entity::CRAFT)))
    };
    if !craft {
        return Ok(Value::Nil);
    }
    let t = lua.create_table()?;
    for (n, (name, _)) in SYSTEMS.iter().enumerate() {
        t.raw_set(*name, CraftSystem { id: e.key.id(), n, ctx: e.ctx.clone() })?;
    }
    Ok(Value::Table(t))
}
