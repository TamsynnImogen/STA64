//! Mission-side intents that can wait for a spawned entity's receipt.
//! Parsing retains the existing `Entity:giveOrder` call shapes and diagnostic
//! strings; dispatch and dependency scheduling belong to the runtime.

use mlua::{MultiValue, Value};
use sta_core::{PlayerId, Vec3};

use super::entity::Entity;
use super::entity_ref::EntityRef;
use super::{Shared, point_of, to_vec3};

#[derive(Debug, Clone)]
pub(crate) enum TargetRef {
    None,
    Entity(EntityRef),
    Point(Vec3),
}

#[derive(Debug, Clone)]
pub(crate) enum OrderIntent {
    Move { to: Vec3, queue: bool },
    /// GO_WARP to a point: a move that asks for warp.
    MoveWarp { to: Vec3, queue: bool },
    /// GO (GO_WARP: `warp`) along a path: one leg per point, the first asking for warp.
    Path { points: Vec<Vec3>, warp: bool },
    /// GO (GO_WARP: `warp`) toward an object, wherever it goes.
    Follow { target: EntityRef, warp: bool },
    Patrol { points: Vec<Vec3> },
    Stop,
    Attack { target: EntityRef },
    /// ATTACK at a point (`AI_Attack(unit, Vector3)`).
    AttackPoint { at: Vec3 },
    /// MINE; `None`: no node, the freighter picks its own (the sim's mining step).
    Mine { node: Option<EntityRef> },
    /// MINE with the unit itself as the object (`giveOrder(Order.Mine, number)`).
    MineSelf,
    Special { slot: u8, target: TargetRef },
    /// A command the engine carries out without reading its target (`engine_command`): scout,
    /// search and destroy, repair, the alerts, and the autonomy levels (the level, then Stop).
    Engine(super::engine_command::Untargeted),
    /// MMM's `movementAutonomy` / `specialWeaponAutonomy` setters: the engine's level setter, with
    /// no Stop, on any craft whatever its owner.
    SetAutonomy { kind: sta_sim::command::AutonomyKind, level: sta_sim::command::AutonomyLevel },
}

#[derive(Debug, Clone)]
pub(crate) enum EntityAction {
    Order(OrderIntent),
    /// `giveOrder(order)` or `giveOrder(order, number)`: the engine gives the order with the unit
    /// itself as the object, and only to a live craft (ships, stations and the rest of the engine's
    /// craft class tree); on anything else, or a dying craft, it does nothing (read from the
    /// executable, static).
    SelfOrder(OrderIntent),
    Remove,
    /// `invincible = b`: the per-object invincible flag (`Edit::Invincible`).
    Invincible(bool),
    Cloak(bool),
    /// `immediateCloak()`: straight to fully cloaked (`Edit::ImmediateCloak`).
    ImmediateCloak,
    /// `addWeapon(name)`: the weapon class (`Edit::AddWeapon`).
    AddWeapon(sta_core::ContentKey),
    /// `explode()`: destroyed at once, with its explosion (`Edit::Kill`).
    Explode,
    ForceOntoMap(bool),
    PerceivedTeam(PlayerId),
    /// A numeric or text attribute edit (SIM-54/55/57), held for a pending spawn like the others.
    Attr(AttrEdit),
    /// MMM `wormhole.link = other`: the two name each other when both are wormholes.
    WormholeLink(EntityRef),
    /// MMM `wormhole.expireOnClose = b`: the gate expires when it closes, whatever `b`.
    WormholeExpireOnClose,
}

/// An attribute assignment of the Roots `Entity` binding (and the A2/A1 setters of the same
/// rules) as a value that waits for a pending spawn's id and then becomes one sim edit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum AttrEdit {
    MaxHull(f64),
    HullValue(f64),
    MaxCrew(f64),
    Crew(f64),
    MaxShields(f64),
    /// A fraction of the maximum (`Entity.shields =`).
    Shields(f64),
    Name(String),
    Race(String),
    /// A horizontal direction (x, z), already scaled into range.
    Heading(f64, f64),
    Omega(f64),
    /// Roots `hide`, `impulseSpeed`, `alert` and `specialEnergy` (absolute; `roots_fields`).
    Hidden(bool),
    ImpulseSpeed(f64),
    Alert(sta_sim::command::AlertState),
    SpecialEnergy(f64),
    /// Roots `maxSpecialEnergy`, and the `specialEnergyValue` setter, which writes the maximum.
    MaxSpecialEnergy(f64),
}

impl AttrEdit {
    /// The call's name in counted feedback.
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::MaxHull(_) => "Entity.maxHull",
            Self::HullValue(_) => "Entity.hullValue",
            Self::MaxCrew(_) => "Entity.maxCrew",
            Self::Crew(_) => "Entity.crew",
            Self::MaxShields(_) => "Entity.maxShields",
            Self::Shields(_) => "Entity.shields",
            Self::Name(_) => "Entity.name",
            Self::Race(_) => "Entity.race",
            Self::Heading(..) => "Entity.forward",
            Self::Omega(_) => "Entity.omega",
            Self::Hidden(_) => "Entity.hide",
            Self::ImpulseSpeed(_) => "Craft.impulseSpeed",
            Self::Alert(_) => "Craft.alert",
            Self::SpecialEnergy(_) => "Entity.specialEnergy",
            Self::MaxSpecialEnergy(_) => "Entity.maxSpecialEnergy",
        }
    }

    /// What a read of the attribute shows until the sim's view does.
    /// The value as the sim will hold it (its clamps applied), or `None` when the sim ignores the
    /// assignment (a negative maximum hull), so a read-back never shows what the sim will not have.
    pub(super) fn overlay(&self) -> Option<super::spawn::Overlay> {
        use super::spawn::Overlay::{Num, Text};
        Some(match self {
            Self::MaxHull(v) if *v < 0.0 => return None,
            Self::MaxHull(v) | Self::MaxCrew(v) | Self::MaxShields(v) => Num(v.clamp(0.0, 1e9)),
            Self::HullValue(v) => Num(v.clamp(0.0, 1e9)),
            Self::Shields(v) => Num(v.clamp(0.0, 1.0)),
            Self::Crew(v) => Num(v.clamp(0.0, 1e9)),
            Self::Omega(v) => Num(*v),
            Self::Heading(x, _) => Num(*x),
            // The sim rejects a name over its limit and an empty one clears it.
            Self::Name(s) if s.len() > sta_sim::switches::MAX_NAME_BYTES => return None,
            Self::Name(s) => Text(s.clone()),
            Self::Race(s) => Text(s.clone()),
            Self::Hidden(on) => Num(f64::from(u8::from(*on))),
            Self::SpecialEnergy(v) => Num(v.max(0.0)),
            Self::MaxSpecialEnergy(v) => Num(v.clamp(0.0, 1e9)),
            // Read through the queued edit (`GetImpulseSpeed`, `alert::state`).
            Self::ImpulseSpeed(_) | Self::Alert(_) => return None,
        })
    }

    /// The sim edit for the resolved unit.
    pub(crate) fn edit(&self, id: sta_core::EntityId) -> sta_sim::command::Edit {
        use sta_core::Fixed;
        use sta_sim::command::Edit;
        match self {
            Self::MaxHull(v) => Edit::MaxHull(id, Fixed::from_f64(*v)),
            Self::HullValue(v) => Edit::HullValue(id, Fixed::from_f64(*v)),
            Self::MaxCrew(v) => Edit::MaxCrew(id, Fixed::from_f64(*v)),
            Self::Crew(v) => Edit::UnitCrew(id, Fixed::from_f64(*v)),
            Self::MaxShields(v) => Edit::MaxShieldsKeep(id, Fixed::from_f64(*v)),
            Self::Shields(v) => Edit::ShieldPercent(id, Fixed::from_f64(*v)),
            Self::Name(s) => Edit::Name(id, s.clone()),
            Self::Race(s) => Edit::UnitRace(id, s.clone()),
            Self::Heading(x, z) => Edit::Heading(id, (Fixed::from_f64(*x), Fixed::from_f64(*z))),
            Self::Omega(v) => Edit::AngularVelocity(id, Fixed::from_f64(*v)),
            Self::Hidden(on) => Edit::Hidden(id, *on),
            Self::ImpulseSpeed(v) => Edit::MaxSpeed(id, Some(super::roots_fields::fixed(*v))),
            Self::Alert(s) => Edit::Alert(id, *s),
            Self::SpecialEnergy(v) => Edit::SetEnergy(id, super::roots_fields::fixed(*v)),
            Self::MaxSpecialEnergy(v) => Edit::MaxSpecialEnergy(id, super::roots_fields::fixed(*v)),
        }
    }
}

impl EntityAction {
    /// References needed in addition to the action's source entity.
    pub(crate) fn dependencies(&self) -> Vec<&EntityRef> {
        match self {
            Self::Order(OrderIntent::Attack { target }) | Self::WormholeLink(target) => vec![target],
            Self::Order(OrderIntent::Follow { target, .. }) => vec![target],
            Self::Order(OrderIntent::Mine { node: Some(node) }) => vec![node],
            Self::Order(OrderIntent::Special {
                target: TargetRef::Entity(target),
                ..
            }) => vec![target],
            Self::Order(
                OrderIntent::Move { .. }
                | OrderIntent::MoveWarp { .. }
                | OrderIntent::Path { .. }
                | OrderIntent::Patrol { .. }
                | OrderIntent::Stop
                | OrderIntent::Mine { node: None }
                | OrderIntent::MineSelf
                | OrderIntent::AttackPoint { .. }
                | OrderIntent::Special { .. }
                | OrderIntent::Engine(_)
                | OrderIntent::SetAutonomy { .. },
            )
            | Self::Remove
            | Self::Invincible(_)
            | Self::Cloak(_)
            | Self::ImmediateCloak
            | Self::AddWeapon(_)
            | Self::Explode
            | Self::ForceOntoMap(_)
            | Self::PerceivedTeam(_)
            | Self::Attr(_)
            // A form without a unit names no other object.
            | Self::SelfOrder(_)
            | Self::WormholeExpireOnClose => Vec::new(),
        }
    }
}

/// Parse the same supported names, targets and queue flag as the existing
/// `Entity:giveOrder` bridge. No Lua value is retained after this call.
pub(crate) fn parse_order(ctx: &Shared, args: &MultiValue) -> Result<OrderIntent, String> {
    let Some(Value::String(name)) = args.front() else {
        return Err("giveOrder: no order".into());
    };
    let name = name.to_string_lossy();
    let target = args.get(1).cloned().unwrap_or(Value::Nil);
    let queue = matches!(args.get(2), Some(Value::Boolean(true)));
    let target_entity = |v: &Value| match v {
        Value::UserData(u) => u.borrow::<Entity>().ok().map(|e| e.key.clone()),
        _ => None,
    };

    // MMM hands the engine's command setter the point, object or path as it is, and with no
    // target the unit itself as the object (MMM loader source, read); the engine's command handler
    // decides what the target means (read from the executable, static; `engine_command`).
    let warp = matches!(name.as_str(), "GoWarp" | "GoWarpSingle");
    match name.as_str() {
        "Go" | "GoSingle" | "GoWarp" | "GoWarpSingle" => {
            if let Some(points) = super::a2::path_points(ctx, &target) {
                if points.is_empty() {
                    return Err("giveOrder Go: path without points".into());
                }
                return Ok(OrderIntent::Path { points, warp });
            }
            // A queued leg stays a point: where the object is now.
            if let Some(target) = target_entity(&target) && !queue {
                return Ok(OrderIntent::Follow { target, warp });
            }
            match point_of(ctx, &target) {
                Some((x, y, z)) if warp => Ok(OrderIntent::MoveWarp { to: to_vec3(x, y, z), queue }),
                Some((x, y, z)) => Ok(OrderIntent::Move {
                    to: to_vec3(x, y, z),
                    queue,
                }),
                None => Err("giveOrder Go: no point".into()),
            }
        }
        "Patrol" => match super::a2::path_points(ctx, &target) {
            Some(points) if !points.is_empty() => Ok(OrderIntent::Patrol { points }),
            _ => Err("giveOrder Patrol".into()),
        },
        "Stop" | "None" | "Default" => Ok(OrderIntent::Stop),
        "Attack" | "AnchoredAttack" => match (target_entity(&target), point_of(ctx, &target)) {
            (Some(target), _) => Ok(OrderIntent::Attack { target }),
            (None, Some((x, y, z))) if name == "Attack" => Ok(OrderIntent::AttackPoint { at: to_vec3(x, y, z) }),
            _ => Err("giveOrder Attack: no target entity".into()),
        },
        "Mine" => {
            // No target: MINE without a node, and the freighter picks its own when its hold is
            // empty (the sim's mining step), as the engine does.
            let node = if matches!(target, Value::Nil) {
                None
            } else if matches!(target, Value::Integer(_) | Value::Number(_)) {
                // A number: MMM hands the engine the unit itself as the object (MMM loader source,
                // read), and the engine's Mine case treats it as any live object that is no node.
                return Ok(OrderIntent::MineSelf);
            } else {
                Some(target_entity(&target).ok_or_else(|| "giveOrder Mine: no target entity".to_owned())?)
            };
            Ok(OrderIntent::Mine { node })
        }
        // The engine ignores the target of these (the autonomy commands set the level and then
        // stop the unit; the alerts set the alert as the player's buttons do).
        other => {
            use super::engine_command::{Untargeted, cmd};
            let command = match other {
                "Scout" => cmd::SCOUT,
                "SearchAndDestroy" => cmd::SEARCH_AND_DESTROY,
                "Repair" => cmd::GET_REPAIR,
                "RedAlert" => cmd::RED_ALERT,
                "YellowAlert" => cmd::YELLOW_ALERT,
                "GreenAlert" => cmd::GREEN_ALERT,
                "SpecialWeaponNone" => cmd::SPECIAL_WEAPON_NONE,
                "SpecialWeaponMedium" => cmd::SPECIAL_WEAPON_MED,
                "SpecialWeaponHigh" => cmd::SPECIAL_WEAPON_HIGH,
                "MoveLow" => cmd::MOVE_LOW,
                "MoveMedium" => cmd::MOVE_MED,
                "MoveHigh" => cmd::MOVE_HIGH,
                "SpecialAttack" => return Ok(special_attack(ctx, &target, target_entity(&target))),
                _ => return Err(format!("giveOrder {other}")),
            };
            Untargeted::of(command).map(OrderIntent::Engine).ok_or_else(|| format!("giveOrder {other}"))
        }
    }
}

fn special_attack(ctx: &Shared, target: &Value, entity: Option<EntityRef>) -> OrderIntent {
    let target = match (entity, point_of(ctx, target)) {
        (Some(entity), _) => TargetRef::Entity(entity),
        (None, Some((x, y, z))) => TargetRef::Point(to_vec3(x, y, z)),
        _ => TargetRef::None,
    };
    OrderIntent::Special { slot: 0, target }
}
