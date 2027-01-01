//! Fields a script stores on a handle. MMM's objects are luabind instances: assigning a name
//! the class has no property for stores the value in a table of that instance (created on the
//! first write), and a later read of the same handle returns it; another handle of the same
//! unit does not see it, and nothing raises (`mmm_loader.dll` and its luabind, static). The
//! entity, player, objectives and timer handles follow that rule here.

use mlua::{AnyUserData, Lua, MetaMethod, Table, UserData, UserDataMethods, Value};

const SLOT: &str = "fields";

fn table(handle: &AnyUserData) -> mlua::Result<Option<Table>> {
    handle.named_user_value::<Option<Table>>(SLOT)
}

/// What the script stored under `key` on this handle, if anything.
pub(crate) fn stored(handle: &AnyUserData, key: &Value) -> mlua::Result<Option<Value>> {
    let Some(t) = table(handle)? else { return Ok(None) };
    Ok(match t.raw_get::<Value>(key.clone())? {
        Value::Nil => None,
        value => Some(value),
    })
}

/// Store `value` under `key` on this handle (nil removes it).
pub(crate) fn store(lua: &Lua, handle: &AnyUserData, key: Value, value: Value) -> mlua::Result<()> {
    if matches!(key, Value::Nil) || matches!(key, Value::Number(n) if n.is_nan()) {
        return Ok(());
    }
    let t = match table(handle)? {
        Some(t) => t,
        None => {
            let t = lua.create_table()?;
            handle.set_named_user_value(SLOT, t.clone())?;
            t
        }
    };
    t.raw_set(key, value)
}

/// A member `key` that `owner` does not have and no script stored: nil, as on the loader's own
/// objects (read from the loader source, static), so `if x.field` is false and a call of it raises.
/// Counted like any unbound member ([`super::stub_member`]), so a gap still shows up.
pub(crate) fn absent(lua: &Lua, owner: &str, key: Value) -> mlua::Result<Value> {
    super::stub_member(lua, owner, key)?;
    Ok(Value::Nil)
}

/// The members the Roots loader gives the objects behind an `owner` handle, every class of it together
/// (read from the loader source, static). Only the ones STA64 does not bind yet are ever asked here.
const LOADER_MEMBERS: &[(&str, &[&str])] = &[
    ("entity", &[
        // Entity and GameObject.
        "accel", "addWeapon", "aiControlled", "alert", "alpha", "buildClass", "builder", "canCloak", "canPlayerSee",
        "cloak", "cloaked", "crew", "decloak", "deltaPitch", "deltaRoll", "deltaYaw", "destroyed", "expireOnClose",
        "explode", "forceOntoMap", "forward", "giveOrder", "hide", "hook", "hooks", "hull", "hullValue",
        "immediateCloak", "impulseSpeed", "invincible", "isType", "label", "link", "maxCrew", "maxHull", "maxShields",
        "maxSpecialEnergy", "movementAutonomy", "name", "odf", "officers", "omega", "perceivedTeam", "player",
        "position", "race", "remove", "replace", "resources", "scale", "shields", "shieldsValue", "specialEnergy",
        "specialEnergyValue", "specialWeaponAutonomy", "systems", "underAttack", "unhook", "valid", "velocity",
        // Cargo ships, freighters and resource nodes.
        "amount", "cargoAmount", "cargoName", "currentCargo", "destinationStation", "droppingOff", "full",
        "getMaxAmount", "infinite", "maxAmount", "maxCargo", "miner", "nextCargo", "orbitalStation", "resource",
        "source", "spaceRemaining", "startStation", "station", "trading",
        // Planets, colony ships and producers.
        "buildFreighter", "buildObjectTime", "buildQueue", "colonists", "colonyShip", "constructionObject",
        "dockedFerengi", "dockedShip", "dockingState", "hasShields", "initialColonists", "initialPopulation",
        "isShipDocked", "lastBuilt", "maxPopulation", "miningQueue", "numberOfHoldingBeams", "oldRace",
        "orbitalOmega", "planet", "pods", "population", "populationLevel", "rallyPoint", "transferRates",
        // Repair, wormholes, fields and mine arrays.
        "allowConstruction", "deleteOnTransport", "home", "owner", "repairQueue", "repairTarget", "repairingShip",
        "state", "status", "target", "timeLeft",
    ]),
    ("player", &[
        "color", "getAmountTraded", "getRelation", "isAI", "loadAIP", "maxCrew", "maxOfficers", "name", "number",
        "race", "racePostLoad", "resources", "setRelation", "slotType", "useWormholes",
    ]),
    ("Objectives", &["count", "load", "objectives", "visible"]),
];

/// Whether the loader's own objects behind an `owner` handle have a member `key`.
pub(crate) fn loader_member(owner: &str, key: &Value) -> bool {
    let Value::String(key) = key else { return false };
    LOADER_MEMBERS.iter().any(|(o, names)| *o == owner && names.iter().any(|n| n.as_bytes() == &*key.as_bytes()))
}

/// A member `key` of an `owner` handle that STA64 binds nowhere and no script stored. A name the loader
/// does not have either reads nil ([`absent`]). One of the loader's own members STA64 does not bind yet
/// answers the permissive stub instead, so a script that calls it goes on as it does in the original; both
/// are counted as `stub field <owner>.<key>` in the mission report.
pub(crate) fn unbound(lua: &Lua, owner: &str, key: Value) -> mlua::Result<Value> {
    if loader_member(owner, &key) {
        return super::stub_member(lua, owner, key);
    }
    absent(lua, owner, key)
}

/// Unknown fields of `T`: a write is stored on the handle; a read returns what was stored, else
/// what an unbound member answers ([`unbound`]).
pub(crate) fn add<T: UserData, M: UserDataMethods<T>>(m: &mut M, owner: &'static str) {
    m.add_meta_function(MetaMethod::Index, move |lua, (handle, key): (AnyUserData, Value)| {
        match stored(&handle, &key)? {
            Some(value) => Ok(value),
            // Roots fields the loader reads as nil on purpose: the engine's internal type id and
            // sound flag, and `dropping` (the freighter field is `droppingOff`); uncounted
            // (`mmm_loader.dll`, read from the loader source).
            None if owner == "entity" && matches!(&key, Value::String(s) if matches!(&*s.as_bytes(), b"type" | b"dropping" | b"soundPlayed")) => {
                Ok(Value::Nil)
            }
            None => unbound(lua, owner, key),
        }
    });
    m.add_meta_function(MetaMethod::NewIndex, |lua, (handle, key, value): (AnyUserData, Value, Value)| {
        store(lua, &handle, key, value)
    });
}
