//! What each game's nebulae do to a craft's systems, one function per question. The nebula code asks these rules and
//! never the game.
//!
//! Each value carries its evidence: **S** read from the game's executable, static (the Fleet Operations hooks and
//! Roots leave the nebula routine alone); **ours** STA64's own choice; **?** not traced.

use sta_content::{ContentDb, NebulaEffects, Profile, UnitDef};

use crate::command::Subsystem;

/// Whether `repairValue` also mends a system a hit destroyed. A repaired one is on again once it is whole.
pub(super) fn repair_reaches_destroyed_systems(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ?
        Profile::Sta1Classic => false,
        // ours
        Profile::Native => false,
    }
}

/// Whether `disableWeapons` leaves the weapons of this class of craft on.
pub(super) fn weapons_stay_on(profile: Profile, def: &UnitDef) -> bool {
    let freighter = def.class.0 == "freighter";
    let colony_ship = def.class.0 == "colony";
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => freighter || colony_ship,
        // S: the game has no colony ships.
        Profile::Sta1Classic => freighter,
        // ours, as Armada II.
        Profile::Native => freighter || colony_ship,
    }
}

/// Whether a nebula of these effects starts the one-second disable timer of `sub`, renewed on every tick inside, so
/// that the system stays off for a second after the craft has left. The shield generator has rules of its own
/// ([`super::shields`]), and no nebula touches the engines.
pub(crate) fn starts_disable_timer(db: &ContentDb, effects: &NebulaEffects, sub: Subsystem) -> bool {
    let weapons_and_life_support = match db.profile() {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ?: they are off only inside.
        Profile::Sta1Classic => false,
        // ours: off only inside.
        Profile::Native => false,
    };
    db.nebula_sensor_holds() && match sub {
        Subsystem::Sensors => effects.disable_sensors,
        Subsystem::Weapons => weapons_and_life_support && effects.disable_weapons,
        Subsystem::LifeSupport => weapons_and_life_support && effects.disable_crew,
        Subsystem::Engines | Subsystem::Shields => false,
    }
}

/// Whether a system whose timer a nebula started comes back only once its hit points are full.
pub(super) fn back_only_when_whole(profile: Profile) -> bool {
    match profile {
        // S
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ?
        Profile::Sta1Classic => false,
        // ours: no timer there.
        Profile::Native => false,
    }
}

/// Whether a nebula that a script or a replacement built during the match acts on the craft inside it, as one the map
/// placed does.
pub(super) fn a_built_nebula_acts(profile: Profile) -> bool {
    match profile {
        // S: a nebula takes its cells when it is built, whoever builds it.
        Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // ?
        Profile::Sta1Classic => false,
        // ours, as Armada II.
        Profile::Native => true,
    }
}
