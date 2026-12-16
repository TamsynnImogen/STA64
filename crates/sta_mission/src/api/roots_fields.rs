//! Roots Lua loader values and fields on existing seams (#2028 batch R1). Each follows MMM's
//! loader (`mmm_loader.dll`, read from its source and binary, static):
//!
//! - entity `hide` is the render-off flag (Armada II's `HideObject`); `underAttack` is
//!   `UnderAttack(h, 5)`; `specialEnergy` reads the raw energy and writes a fraction of the maximum
//!   (asymmetric in the loader too); `specialEnergyValue` reads `energy * maximum` (the loader's
//!   getter multiplies the raw value; its setter writes the maximum, as the loader's does);
//!   `maxSpecialEnergy` is the pool's maximum, read and written raw (batch R3);
//! - craft `impulseSpeed` is `GetImpulseSpeed` / `SetImpulseSpeed`, `alert` the engine's alert
//!   setter (the one the Armada II alert calls use, without their live-craft guard; read from the
//!   executable, static) with `Craft.AlertState` numbers, `shieldsValue` the absolute shields;
//! - wormhole `owner` is the gate's team (not the unit owner), `deleteOnTransport` the
//!   delete-on-transport switch, `link` the partner gate, `expireOnClose` the expiry switch and
//!   `status` the gate state (`Wormhole.State`);
//! - `Debug.commandLine` is `mods/` on Roots, "" elsewhere (in `ignored.rs`, with the rest of
//!   `Debug`; [`super::command_line`]);
//! - `Game.updateTime`: seconds between the loader's update passes (text input, entity hooks,
//!   monitors, timers, registered callbacks and mission objects), 0 for every tick.
//!
//! The getters read the engine's fields (batch S1), so a value an Armada II call or the
//! simulation set reads back too: the sim's view, and a script's write in the tick it was made
//! (the loader's setters are synchronous, the sim applies the edit on the next step).
//!
//! A craft field on an entity that is no craft (or a wormhole field on one that is no wormhole)
//! is a name the loader's class does not have: stored on the handle and read back, as any
//! unknown field ([`super::handle_fields`]).

use mlua::{AnyUserData, Lua, MultiValue, UserDataFields, Value};
use sta_core::{EntityId, Fixed, PlayerId};
use sta_sim::command::{AlertState, Edit, WormholeEdit};
use sta_sim::view::{GateState, UnitView};

use super::entity::{is_type, Entity};
use super::entity_action::{AttrEdit, EntityAction};
use super::{handle_fields, spawn, Ctx, Shared};

/// The update gate, and the travel switches written this tick.
#[derive(Default)]
pub(crate) struct Store {
    /// `useWormholes` writes by seat, with the view tick they were made in: read back until the
    /// sim's view shows them.
    travel: Vec<(PlayerId, u64, bool)>,
    /// Seats whose AI flag the AI step forces back, which switches their travel on: queued after
    /// the script's commands of the tick ([`Store::take_forced_travel`]).
    forced_travel: Vec<PlayerId>,
    /// `Game.updateTime`, seconds.
    pub update_time: f64,
    /// Game time of the last update pass (0 before any, as the loader's static starts).
    last_update: f64,
}

impl Store {
    /// Whether the loader runs its update pass at game time `time`.
    pub(crate) fn update_due(&self, time: f64) -> bool {
        time - self.last_update >= self.update_time
    }

    /// An update pass ran at `time`.
    pub(crate) fn updated(&mut self, time: f64) {
        self.last_update = time;
    }

    /// The travel switch written for `seat` in view tick `tick`, if any (the last write wins).
    pub(crate) fn travel_written(&self, seat: PlayerId, tick: u64) -> Option<bool> {
        self.travel.iter().rev().find(|w| w.0 == seat && w.1 == tick).map(|w| w.2)
    }

    pub(crate) fn force_travel(&mut self, seat: PlayerId) {
        if !self.forced_travel.contains(&seat) {
            self.forced_travel.push(seat);
        }
    }

    pub(crate) fn take_forced_travel(&mut self) -> Vec<PlayerId> {
        std::mem::take(&mut self.forced_travel)
    }

    pub(crate) fn write_travel(&mut self, seat: PlayerId, tick: u64, on: bool) {
        self.travel.retain(|w| w.1 == tick && w.0 != seat);
        self.travel.push((seat, tick, on));
    }
}

fn with<R>(e: &Entity, f: impl FnOnce(&Ctx, Option<&UnitView>) -> R) -> R {
    let c = e.ctx.borrow();
    let u = e.key.id().and_then(|id| c.alive(id)).or_else(|| e.key.hint());
    f(&c, u)
}

/// Whether the handle names a craft (any live or pending unit whose class is one, or whose class
/// is unknown).
fn craft(e: &Entity) -> bool {
    with(e, |c, u| u.is_some_and(|u| c.def(u).is_none_or(|d| is_type(&d.class.0, super::entity::CRAFT))))
}

fn wormhole(e: &Entity) -> bool {
    with(e, |c, u| u.and_then(|u| c.def(u)).is_some_and(|d| d.class.0 == "wormhole_obj"))
}

/// A script's write of a wormhole field, read back in the tick it was made.
fn written(c: &Ctx, e: &Entity, label: &'static str) -> Option<f64> {
    spawn::overlay_num(c, &e.key, label)
}

fn write(c: &mut Ctx, key: &super::entity_ref::EntityRef, label: &'static str, v: f64) {
    spawn::overlay_set(c, key, label, spawn::Overlay::Num(v));
}

/// The gate row of a live gate.
fn gate<'a>(c: &'a Ctx, e: &Entity) -> Option<&'a sta_sim::script_reads::GateLinkRow> {
    e.key.id().filter(|&id| c.alive(id).is_some()).and_then(|id| c.view.script_reads.gate(id))
}

pub(super) fn name(lua: &Lua, key: &str) -> mlua::Result<Value> {
    Ok(Value::String(lua.create_string(key)?))
}

/// The value of a field the class does not have: what the handle stores, else the counted stub.
pub(super) fn unknown(lua: &Lua, this: &AnyUserData, key: &'static str) -> mlua::Result<Value> {
    match handle_fields::stored(this, &name(lua, key)?)? {
        Some(v) => Ok(v),
        None => super::stub_member(lua, "entity", name(lua, key)?),
    }
}

fn number(label: &str, v: &Value) -> mlua::Result<f64> {
    let n = match v {
        Value::Integer(n) => *n as f64,
        Value::Number(n) => *n,
        _ => return Err(mlua::Error::runtime(format!("{label} requires a number"))),
    };
    if !n.is_finite() {
        return Err(mlua::Error::runtime(format!("{label} requires a finite number")));
    }
    Ok(n)
}

/// `[current, maximum]` special energy: the live row, else the definition's full pool.
fn energy(c: &Ctx, u: &UnitView) -> [f64; 2] {
    match u.energy {
        Some([now, max]) => [f64::from(now.to_f32()), f64::from(max.to_f32())],
        None => {
            let max = c.def(u).map_or(0.0, |d| f64::from(d.special_energy_max.to_f32()));
            [max, max]
        }
    }
}

/// Shields as the `Entity` fields average them over the four facings: `[current, maximum]`.
fn shields(u: &UnitView) -> [f64; 2] {
    let sum = |i: usize| u.shields.iter().map(|s| f64::from(s[i].to_f32())).sum::<f64>() / 4.0;
    [sum(0), sum(1)]
}

fn alert_number(s: AlertState) -> i64 {
    match s {
        AlertState::Red => 0,
        AlertState::Yellow => 1,
        _ => 2,
    }
}

fn gate_number(s: GateState) -> i64 {
    match s {
        GateState::Closed => 0,
        GateState::Closing => 1,
        GateState::Open => 2,
        GateState::Opening => 3,
    }
}

/// The fields, on the `Entity` userdata.
pub(crate) fn add_entity_fields<F: UserDataFields<Entity>>(f: &mut F) {
    // The render-off flag the sim keeps, which the Armada II `HideObject` sets as well.
    f.add_field_method_get("hide", |_, e| {
        let c = e.ctx.borrow();
        if let Some(v) = spawn::overlay_num(&c, &e.key, "Entity.hide") {
            return Ok(v != 0.0);
        }
        Ok(e.key.id().filter(|&id| c.alive(id).is_some()).is_some_and(|id| c.view.script_reads.is_hidden(id)))
    });
    f.add_field_method_set("hide", |_, e, v: Value| {
        let Value::Boolean(on) = v else { return Err(mlua::Error::runtime("Entity.hide requires a boolean")) };
        spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::Hidden(on));
        Ok(())
    });
    // Any game object; a dead handle answers false (the loader's getter has no check).
    f.add_field_method_get("underAttack", |_, e| {
        let c = e.ctx.borrow();
        Ok(e.key.id().is_some_and(|id| super::alert::under_attack(&c, id, 5.0)))
    });
    f.add_field_method_get("specialEnergy", |_, e| {
        let c = e.ctx.borrow();
        if let Some(v) = spawn::overlay_num(&c, &e.key, "Entity.specialEnergy") {
            return Ok(v);
        }
        let u = e.key.id().and_then(|id| c.alive(id)).or_else(|| e.key.hint());
        Ok(u.map_or(0.0, |u| energy(&c, u)[0]))
    });
    f.add_field_method_set("specialEnergy", |_, e, v: Value| {
        let fraction = number("Entity.specialEnergy", &v)?;
        let max = with(e, |c, u| u.map_or(0.0, |u| energy(c, u)[1]));
        spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::SpecialEnergy(fraction * max));
        Ok(())
    });
    f.add_field_method_get("specialEnergyValue", |_, e| Ok(with(e, |c, u| u.map_or(0.0, |u| {
        let [now, max] = energy(c, u);
        now * max
    }))));
    // The loader's setter writes the maximum, not the energy (bug-compatible; docs/behaviour-changes).
    f.add_field_method_set("specialEnergyValue", |_, e, v: Value| {
        let max = number("Entity.specialEnergyValue", &v)?;
        spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::MaxSpecialEnergy(max));
        Ok(())
    });
    f.add_field_method_get("maxSpecialEnergy", |_, e| {
        let c = e.ctx.borrow();
        if let Some(v) = spawn::overlay_num(&c, &e.key, "Entity.maxSpecialEnergy") {
            return Ok(v);
        }
        let u = e.key.id().and_then(|id| c.alive(id)).or_else(|| e.key.hint());
        Ok(u.map_or(0.0, |u| energy(&c, u)[1]))
    });
    f.add_field_method_set("maxSpecialEnergy", |_, e, v: Value| {
        let max = number("Entity.maxSpecialEnergy", &v)?;
        spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::MaxSpecialEnergy(max));
        Ok(())
    });
    f.add_field_function_get("impulseSpeed", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !craft(&e) {
            return unknown(lua, &this, "impulseSpeed");
        }
        match e.key.id() {
            Some(id) => {
                let a2: mlua::Table = lua.globals().raw_get("A2")?;
                a2.get::<mlua::Function>("GetImpulseSpeed")?.call::<Value>(i64::from(id.0))
            }
            None => Ok(Value::Number(with(&e, |c, u| u.and_then(|u| c.def(u)).map_or(0.0, |d| f64::from(d.movement.max_speed.to_f32()))))),
        }
    });
    f.add_field_function_set("impulseSpeed", |lua, this, v: Value| {
        let e = this.borrow::<Entity>()?;
        if !craft(&e) {
            return handle_fields::store(lua, &this, name(lua, "impulseSpeed")?, v);
        }
        let speed = number("Craft.impulseSpeed", &v)?;
        spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::ImpulseSpeed(speed));
        Ok(())
    });
    f.add_field_function_get("alert", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !craft(&e) {
            return unknown(lua, &this, "alert");
        }
        let c = e.ctx.borrow();
        Ok(Value::Integer(alert_number(e.key.id().map_or(AlertState::Red, |id| super::alert::state(&c, id)))))
    });
    f.add_field_function_set("alert", |lua, this, v: Value| {
        let e = this.borrow::<Entity>()?;
        if !craft(&e) {
            return handle_fields::store(lua, &this, name(lua, "alert")?, v);
        }
        let n = number("Craft.alert", &v)?;
        let Some(state) = [AlertState::Red, AlertState::Yellow, AlertState::Green].into_iter().zip(0..).find(|(_, i)| f64::from(*i) == n).map(|(s, _)| s) else {
            e.ctx.borrow_mut().unsupported("Craft.alert = a value outside Craft.AlertState");
            return Ok(());
        };
        spawn::assign(&mut e.ctx.borrow_mut(), &e.key, AttrEdit::Alert(state));
        Ok(())
    });
    f.add_field_function_get("shieldsValue", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !craft(&e) {
            return unknown(lua, &this, "shieldsValue");
        }
        let c = e.ctx.borrow();
        let u = e.key.id().and_then(|id| c.alive(id)).or_else(|| e.key.hint());
        let Some([now, max]) = u.map(shields) else { return Ok(Value::Number(0.0)) };
        Ok(Value::Number(spawn::overlay_num(&c, &e.key, "Entity.shields").map_or(now, |f| f * max)))
    });
    // STA64's shield pools never exceed their maximum: the absolute value becomes the fraction
    // `Entity.shields` sets, clamped to 0..1 (the loader writes it raw).
    f.add_field_function_set("shieldsValue", |lua, this, v: Value| {
        let e = this.borrow::<Entity>()?;
        if !craft(&e) {
            return handle_fields::store(lua, &this, name(lua, "shieldsValue")?, v);
        }
        let value = number("Craft.shieldsValue", &v)?;
        let max = with(&e, |_, u| u.map_or(0.0, |u| shields(u)[1]));
        let mut c = e.ctx.borrow_mut();
        if max < 0.01 {
            c.unsupported("Craft.shieldsValue = x on a craft with no shields");
            return Ok(());
        }
        spawn::assign(&mut c, &e.key, AttrEdit::Shields(value / max));
        Ok(())
    });
    f.add_field_function_get("deleteOnTransport", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !wormhole(&e) {
            return unknown(lua, &this, "deleteOnTransport");
        }
        let c = e.ctx.borrow();
        Ok(Value::Boolean(written(&c, &e, "Wormhole.deleteOnTransport").map_or_else(|| gate(&c, &e).is_some_and(|g| g.delete_on_transport), |v| v != 0.0)))
    });
    f.add_field_function_set("deleteOnTransport", |lua, this, v: Value| {
        let e = this.borrow::<Entity>()?;
        let (true, Some(id)) = (wormhole(&e), e.key.id()) else {
            return handle_fields::store(lua, &this, name(lua, "deleteOnTransport")?, v);
        };
        let Value::Boolean(on) = v else { return Err(mlua::Error::runtime("Wormhole.deleteOnTransport requires a boolean")) };
        let mut c = e.ctx.borrow_mut();
        super::edit_feedback::queue(&mut c, "Wormhole.deleteOnTransport", Edit::Wormhole(WormholeEdit::DeleteOnTransport(id, on)))?;
        write(&mut c, &e.key, "Wormhole.deleteOnTransport", f64::from(u8::from(on)));
        Ok(())
    });
    // A gate the sim has not animated yet (no crossing so far) is in its first state, Closed.
    f.add_field_function_get("status", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !wormhole(&e) {
            return unknown(lua, &this, "status");
        }
        let c = e.ctx.borrow();
        let state = e.key.id().and_then(|id| c.view.wormhole_gate(id)).map_or(GateState::Closed, |g| g.state);
        Ok(Value::Integer(gate_number(state)))
    });
    // `link = w`: the engine's partner setter when `w` is a wormhole (its old partner is left
    // unpaired, the new pair names each other), nothing otherwise. `link` reads the partner the
    // sim routes through; an unpaired gate answers an invalid wormhole handle, not nil.
    f.add_field_function_get("link", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !wormhole(&e) {
            return unknown(lua, &this, "link");
        }
        let c = e.ctx.borrow();
        let partner = match written(&c, &e, "Wormhole.link") {
            Some(id) => Some(EntityId(id as u32)),
            None => gate(&c, &e).and_then(|g| g.partner),
        };
        let partner = partner.filter(|&p| c.alive(p).is_some()).unwrap_or(EntityId::NONE);
        Ok(Value::UserData(super::entity::handle(lua, &e.ctx, partner)?))
    });
    f.add_field_function_set("link", |lua, this, value: Value| {
        let e = this.borrow::<Entity>()?;
        if !wormhole(&e) {
            return handle_fields::store(lua, &this, name(lua, "link")?, value);
        }
        if let Value::UserData(other) = &value
            && let Ok(other) = other.borrow::<Entity>()
            && wormhole(&other)
        {
            let mut c = e.ctx.borrow_mut();
            if spawn::queue_action(&mut c, e.key.clone(), EntityAction::WormholeLink(other.key.clone()))
                && let (Some(a), Some(b)) = (e.key.id(), other.key.id())
            {
                write(&mut c, &e.key, "Wormhole.link", f64::from(b.0));
                write(&mut c, &other.key, "Wormhole.link", f64::from(a.0));
            }
        }
        Ok(())
    });
    // `expireOnClose = b` arms the gate's expiry whatever `b` is (the engine's setter writes 1).
    f.add_field_function_get("expireOnClose", |lua, this| {
        let e = this.borrow::<Entity>()?;
        if !wormhole(&e) {
            return unknown(lua, &this, "expireOnClose");
        }
        let c = e.ctx.borrow();
        Ok(Value::Boolean(written(&c, &e, "Wormhole.expireOnClose").is_some() || gate(&c, &e).is_some_and(|g| g.expire_on_close)))
    });
    f.add_field_function_set("expireOnClose", |lua, this, value: Value| {
        let e = this.borrow::<Entity>()?;
        if !wormhole(&e) {
            return handle_fields::store(lua, &this, name(lua, "expireOnClose")?, value);
        }
        let mut c = e.ctx.borrow_mut();
        if spawn::queue_action(&mut c, e.key.clone(), EntityAction::WormholeExpireOnClose) {
            write(&mut c, &e.key, "Wormhole.expireOnClose", 1.0);
        }
        Ok(())
    });
}

/// Wormhole `owner`: the gate's team, nil while it has none; `None` for an entity that is no
/// wormhole (its `owner` is the unit's).
pub(crate) fn gate_owner(e: &Entity) -> Option<Option<PlayerId>> {
    if !wormhole(e) {
        return None;
    }
    let c = e.ctx.borrow();
    Some(match written(&c, e, "Wormhole.owner") {
        Some(seat) => Some(PlayerId(seat as u8)),
        None => gate(&c, e).and_then(|g| g.owner),
    })
}

/// Wormhole `owner = player`: the gate's team (`SetWormholeTeam`). `false` for an entity that is
/// no wormhole (the caller stores the value on the handle).
pub(crate) fn set_gate_owner(e: &Entity, player: &Value) -> mlua::Result<bool> {
    let (true, Some(id)) = (wormhole(e), e.key.id()) else { return Ok(false) };
    let mut c = e.ctx.borrow_mut();
    let Some(team) = super::player::player_of(&c, player) else {
        return Err(mlua::Error::runtime("Wormhole.owner requires a Player"));
    };
    super::edit_feedback::queue(&mut c, "Wormhole.owner", Edit::Wormhole(WormholeEdit::Team(id, Some(team))))?;
    write(&mut c, &e.key, "Wormhole.owner", f64::from(team.0));
    Ok(true)
}

/// The loader's numbering of `Container.Type` (its resource enumeration) and of
/// `Player.TradeDirection`.
pub(crate) const RESOURCE_TYPES: [(&str, i64); 9] = [
    ("Crew", 0), ("Officers", 1), ("Dilithium", 2), ("Latinum", 3), ("Metal", 4), ("Biomatter", 5),
    ("Tritanium", 3), ("Supply", 5), ("CollectiveConnections", 4),
];

/// `player:getAmountTraded(resource, direction, other)`: the crew, dilithium, latinum or metal this
/// seat's cargo ships unloaded at `other`'s stations (`To`, 0); any other resource answers 0. The
/// engine registers a delivery on the sender twice: under the receiver's team in its sent row,
/// and under its own team in its received row, so `From` (1) answers this seat's deliveries to
/// everyone when `other` is the seat itself and 0 for any other seat (the loader's read; engine
/// quirk kept). Read from the loader source and the executable, static.
pub(crate) fn amount_traded(ctx: &Shared, me: PlayerId, args: &MultiValue) -> mlua::Result<f64> {
    let int = |i: usize| match args.get(i) {
        Some(Value::Integer(n)) => Some(*n),
        Some(Value::Number(n)) if n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    };
    let (Some(resource), Some(direction)) = (int(0), int(1)) else {
        return Err(mlua::Error::runtime("Player:getAmountTraded requires a resource type and a trade direction"));
    };
    let c = ctx.borrow();
    let Some(other) = args.get(2).and_then(|v| super::player::player_of(&c, v)) else {
        return Err(mlua::Error::runtime("Player:getAmountTraded requires a Player"));
    };
    let sent = |to: PlayerId| -> f64 {
        let other = |slot: usize| f64::from(c.view.script_reads.traded(me, to)[slot].to_f32());
        match resource {
            0 => other(0),
            2 => other(1),
            4 => other(2),
            3 => c.view.attrs.latinum_traded.iter().find(|r| (r.0, r.1) == (me, to)).map_or(0.0, |r| f64::from(r.2.to_f32())),
            _ => 0.0,
        }
    };
    Ok(match direction {
        0 => sent(other),
        _ if other == me => (0..PlayerId::MAX_PLAYERS).map(|p| sent(PlayerId(p))).sum(),
        _ => 0.0,
    })
}

/// `Container.Type`, `Player.TradeDirection` and `Wormhole.State`.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    let table = |values: &[(&str, i64)]| -> mlua::Result<mlua::Table> {
        let t = lua.create_table()?;
        for (k, v) in values {
            t.raw_set(*k, *v)?;
        }
        Ok(t)
    };
    for (global, key, values) in [
        ("Container", "Type", &RESOURCE_TYPES[..]),
        ("Wormhole", "State", &[("Closed", 0), ("Closing", 1), ("Open", 2), ("Opening", 3)][..]),
    ] {
        let t = lua.create_table()?;
        t.raw_set(key, table(values)?)?;
        let meta = lua.create_table()?;
        meta.raw_set("__index", lua.create_function(move |lua, (_, k): (Value, Value)| super::stub_member(lua, global, k))?)?;
        t.set_metatable(Some(meta))?;
        g.raw_set(global, t)?;
    }
    let player: mlua::Table = g.raw_get("Player")?;
    player.raw_set("TradeDirection", table(&[("To", 0), ("From", 1)])?)?;
    Ok(())
}

/// `Fixed` of a script number, saturating.
pub(crate) fn fixed(v: f64) -> Fixed {
    Fixed::from_f64(v.clamp(-1.0e9, 1.0e9))
}
