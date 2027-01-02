//! Craft that stations alone wall in fly out over them.
//!
//! STA64 pushes craft off stations in X and Z only, so a ring of stations with gaps narrower than
//! a craft would hold it for ever. The originals' rings hold nobody:
//!
//! - Armada II family: craft and station are pushed apart along the line between their shield
//!   ellipsoids, with an extra share up, or down for a craft lower than the station, so a craft
//!   flying against a station slides over or under it (read from the executable, static, for stock
//!   Armada II; the Fleet Operations and Roots hooks leave the routine alone; the packed 3.x executable was
//!   not read). Its build-site search does close such rings.
//! - Armada I: a craft ordered across its base rises and passes over a station (measured).
//! - Native: STA64's own choice, the same.
//!
//! The rule: a craft whose goal lies outside its region of the planner's grid, whose region is not
//! the largest, and which would reach the goal if no station stood there, flies over stations: it
//! neither plans nor steers round them and is not pushed off them, and it climbs over or dives under
//! the ones it meets ([`Sim::clear_stations_by_height`]). It does so until it is clear of every
//! station and no longer walled in, so it is never thrown out of a station it is above. A goal
//! inside a station still ends at its edge. Planets, fields and the map edge hold it as before.
//! Only the stations' bodies wall a craft in, not the footprints the planner keeps clear: where
//! those alone close the way, the craft plans without them. A craft inside a body, as a ship its
//! yard just built, is judged from where steering pushes it.
//!
//! Known difference: a craft in the largest region keeps out of a closed ring and flies to the
//! nearest point it can reach, where the originals let it in as well.
//!
//! The set is saved in a record appended in the development format, and in the digest once any
//! craft is in it.

use std::collections::BTreeSet;

use sta_core::{EntityId, Fixed, TICK_HZ};

use super::{Obstacle, three_quarters};
use crate::Sim;
use crate::boundary::contact::keeps_clear;
use crate::spatial::Shape;
use crate::world::{Entities, EntityKind, Fnv};

/// The craft that fly over stations now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OverStations(BTreeSet<EntityId>);

impl OverStations {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.0.contains(&id)
    }

    pub(crate) fn insert(&mut self, id: EntityId) {
        self.0.insert(id);
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(&id);
    }

    /// The snapshot record, ascending.
    pub(crate) fn rows(&self) -> Vec<EntityId> {
        self.0.iter().copied().collect()
    }

    /// `None` unless ascending and of units that exist.
    pub(crate) fn from_rows(rows: Vec<EntityId>, units: &Entities) -> Option<Self> {
        (rows.is_sorted_by(|a, b| a < b) && rows.iter().all(|&id| units.contains(id))).then(|| Self(rows.into_iter().collect()))
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.0.is_empty() {
            h.str("over-stations");
            h.u64(self.0.len() as u64);
            for id in &self.0 {
                h.u64(u64::from(id.0));
            }
        }
    }
}

impl Sim {
    /// Whether craft `id` stands clear of every station of `obstacles` but the one it docks at, with the room steering
    /// keeps.
    pub(crate) fn clear_of_stations(&self, id: EntityId, obstacles: &[Obstacle]) -> bool {
        self.units.get(id).is_none_or(|u| {
            let room = self.body_radius(u.def) + super::clearance_margin();
            let dock = self.economy.collision_dock_of(id);
            obstacles.iter().filter(|o| o.station && o.source != Some(id) && (dock.is_none() || o.source != dock)).all(|o| keeps_clear(u.pos, &o.shape(), room))
        })
    }

    /// Craft flying over stations that are clear of them and that nobody judges on the way are done: those at rest, the
    /// followers of a formation, which plan no way of their own, and all of them while path planning is off (`planning`).
    /// Any other is judged where its route is planned.
    pub(crate) fn settle_over_stations(&mut self, obstacles: &[Obstacle], planning: bool) {
        for id in self.over_stations.rows() {
            let judged = planning && self.units.get(id).is_some_and(|u| u.target.is_some()) && !self.is_formation_follower_following(id);
            if !judged && self.clear_of_stations(id, obstacles) {
                self.over_stations.remove(id);
            }
        }
    }

    /// Raise (or, from below a station's own height, lower) the craft flying over stations until
    /// their bodies clear the ones they meet, by at most twice their impulse a tick: a flight model
    /// on its way to its goal's height takes back up to once that.
    pub(super) fn clear_stations_by_height(&mut self) {
        if self.over_stations.is_empty() {
            return;
        }
        let Some(db) = self.content.clone() else { return };
        for id in self.over_stations.rows() {
            // A dock's guide sets the height of the craft it leads in, holds and leads out.
            if self.repairs.guided(id) || self.economy.guiding_miner(id) || self.specials.fusion_guides(id) {
                continue;
            }
            let dock = self.economy.collision_dock_of(id);
            let Some(u) = self.units.get(id) else { continue };
            let (y, body) = (u.pos.y, self.body_radius(u.def));
            let step = u.stats.max_speed * Fixed::from_int(2) / Fixed::from_int(TICK_HZ as i32);
            // The height that clears each station met, on the craft's side of it.
            let (mut over, mut under): (Option<Fixed>, Option<Fixed>) = (None, None);
            for e in self.units.iter().filter(|e| e.kind == EntityKind::Station && e.id != id && Some(e.id) != dock) {
                let Some(def) = db.unit(e.def).filter(|def| def.radius > Fixed::ZERO && !EntityKind::never_blocks(db.profile(), def)) else { continue };
                let shape = super::collision_shape(&db, e, def);
                if keeps_clear(u.pos, &shape, body) {
                    continue;
                }
                // An outline is a shield ellipsoid's.
                let (centre, half) = match (shape, def.shield_geometry) {
                    (Shape::Ellipse(_), Some(shield)) => (shield.centre.y, shield.axes.y),
                    _ => (Fixed::ZERO, three_quarters(def.radius)),
                };
                if y >= e.pos.y {
                    over = over.max(Some(e.pos.y + centre + half + body));
                } else {
                    let low = e.pos.y + centre - half - body;
                    under = Some(under.map_or(low, |v| v.min(low)));
                }
            }
            let to = match (over, under) {
                (Some(top), _) => (y + step).min(top).max(y),
                (None, Some(bottom)) => (y - step).max(bottom).min(y),
                (None, None) => continue,
            };
            if let Some(u) = self.units.get_mut(id) {
                u.pos.y = to;
            }
        }
    }
}
