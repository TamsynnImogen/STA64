//! The free unit of a mining station: when a construction rig finishes a
//! station whose def names `freighterName`, that unit appears for the
//! station's owner at the station's dock node.
//!
//! Rule STA64 follows (read from the executables, static; on screen not measured):
//! - The completion of a station welded by a rig, and a mission's
//!   `buildFreighter()` on a mining or trading station (the Roots loader,
//!   `Edit::BuildFreighter`), which runs the same routine on demand. A station
//!   placed by a map, spawned or replaced by a mission script, or taken over
//!   gets none: those paths never reach [`spawn`], and neither does a yard
//!   queue.
//! - The unit is created for the station's owner at the pose of the dock
//!   node (`dockingHardpoint`, default `dock`); it costs no resources, no
//!   build time and no officers, and its starting crew (`crewCost`) is taken
//!   from the station's crew. Interim: the station's crew stops at zero when
//!   it is lower than that cost.
//! - In the Armada II family the unit takes the station's race where that is
//!   not its class's own; in Armada I it keeps its class's (`rules::FreeUnitRace`,
//!   `Sim::inherit_station_races`; the mission call in `script.rs` is the
//!   Roots loader's and hands the race on).
//! - First act: a freighter heads for the nearest compatible live resource
//!   node, measured from the station origin; without one it stays idle.
//! - A name that is not a unit (the loader warns), or an absent key, spawns nothing.
//! - A def without a readable dock node (STA64's own fallback, interim):
//!   [`sta_content::launch::DOCK_FALLBACK_AHEAD`] units in front of the station.

use sta_content::{ContentDb, Fixed};
use sta_core::EntityId;

use crate::event::SimEvent;
use crate::world::{Entities, Entity};

/// Spawn the free unit of the just-finished station `station`, if its def has one.
pub(super) fn spawn(
    units: &mut Entities,
    db: &ContentDb,
    eco: &mut crate::economy::Economy,
    station: EntityId,
    confinement: &mut crate::boundary::state::Confinement,
    events: &mut Vec<SimEvent>,
) -> Option<EntityId> {
    let s = units.get(station)?;
    let (owner, pos, heading, def) = (s.owner, s.pos, s.heading, s.def);
    let sdef = db.unit(def)?;
    let name = sdef.free_unit.as_deref()?;
    let free = db.key(name).and_then(|k| db.unit(k))?;
    let (at, face) = match sdef.dock.as_ref().filter(|d| d.node.is_some()) {
        Some(d) => {
            let (ox, oz) = super::launch::turn(heading, d.offset);
            let dir = super::launch::turn(heading, d.dir);
            (sta_content::Vec3 { x: pos.x + ox, y: pos.y, z: pos.z + oz }, dir)
        }
        None => {
            let a = Fixed::from_int(sta_content::launch::DOCK_FALLBACK_AHEAD);
            (sta_content::Vec3 { x: pos.x + heading.0 * a, y: pos.y, z: pos.z + heading.1 * a }, heading)
        }
    };
    let unit = Entity::from_def(free, db.features(), owner, at, face);
    let cost = unit.crew.map_or(Fixed::ZERO, |c| c[0]);
    let id = units.spawn(unit);
    confinement.initialize(units.get_mut(id).expect("spawned"));
    if let Some(c) = units.get_mut(station).and_then(|s| s.crew.as_mut()) {
        c[0] = (c[0] - cost).max(Fixed::ZERO);
    }
    eco.start_free_miner(db, units, station, id);
    events.push(SimEvent::Spawned { id });
    Some(id)
}
