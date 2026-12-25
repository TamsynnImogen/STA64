//! Fleet Operations: the open spots at its side's base that a computer player's damaged craft without a yard fly to
//! ([`Sim::step_ai_retreat`]).
//!
//! STA64's own, an accepted difference (docs/DIFFERENCES.md). The original keeps no spot: a craft searches again on every
//! step and counts itself as an obstacle, so by its code a parked craft moves on for as long as it is damaged, and craft
//! that search at the same moment get the same spot (read from the executable and the hooks, static; not measured).
//! Here a craft's spot is its own from the order on, and the craft stays there. One whose flight ended short of its spot
//! tries again as long as each flight brings it nearer.
//!
//! So a ship holds its place here even where the game's sites pass over ships ([`SiteObjects`]).
//!
//! Saved in a record appended in the development format, and in the digest once any exists.

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, Vec3};

use super::retreat::RALLY_ARRIVED_RANGE;
use crate::Sim;
use crate::combat::weapons::flat;
use crate::orders::Job;
use crate::production::{rules::SiteObjects, site};
use crate::world::{Entities, EntityKind, Fnv, Table};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RetreatSpot {
    /// The base site it belongs to: a craft leaves for a new base.
    pub site: Vec3,
    /// Where the craft flies, or where it stopped.
    pub at: Vec3,
    /// How far from `at` the flight began.
    pub start: Fixed,
    pub parked: bool,
}

/// The spots, ascending by craft.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RetreatSpots(Table<RetreatSpot>);

impl RetreatSpots {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.0.remove(id);
    }

    pub(super) fn take(&mut self, id: EntityId, spot: RetreatSpot) {
        self.0.insert(id, spot);
    }

    /// Whether `id` has its place at the base at `site`.
    pub(super) fn holds(&self, id: EntityId, site: Vec3) -> bool {
        self.0.get(id).is_some_and(|spot| spot.site == site)
    }

    /// The snapshot record.
    pub(crate) fn rows(&self) -> Vec<(EntityId, RetreatSpot)> {
        self.0.iter().map(|(id, spot)| (id, *spot)).collect()
    }

    /// `None` unless ascending and of units that exist.
    pub(crate) fn from_rows(rows: Vec<(EntityId, RetreatSpot)>, units: &Entities) -> Option<Self> {
        rows.iter().all(|&(id, _)| units.contains(id)).then_some(())?;
        Table::from_rows(rows).map(Self)
    }

    /// Hash the spots, once any exists.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if !self.0.is_empty() {
            h.str("retreat-spots");
            h.u64(self.0.len() as u64);
            for (id, spot) in self.0.iter() {
                h.u64(u64::from(id.0));
                for p in [spot.site, spot.at] {
                    for v in [p.x, p.y, p.z] {
                        h.fixed(v);
                    }
                }
                h.fixed(spot.start);
                h.u64(u64::from(spot.parked));
            }
        }
    }
}

impl Sim {
    /// Follow the craft with a spot. One whose flight has ended at its spot has parked. One that stopped well short of it
    /// (the way is blocked, or the stuck watch ended the order) gives the spot up and so looks again, but only if the
    /// flight brought it nearer by more than the arrival range: else the next would end the same way, and it parks where
    /// it is. One that was sent elsewhere gives its spot up.
    pub(super) fn step_retreat_spots(&mut self) {
        for (id, spot) in self.retreat_spots.rows() {
            let Some(u) = self.units.get(id) else {
                self.retreat_spots.remove(id);
                continue;
            };
            let near = |range: Fixed| flat(u.pos, spot.at).1 <= range;
            if spot.parked {
                if !near(RALLY_ARRIVED_RANGE) {
                    self.retreat_spots.remove(id);
                }
            } else if !matches!(self.scripted.job(id), Some(Job::Warp)) {
                let stopped = u.target.is_none()
                    && self.weapons.attack_of(id).is_none()
                    && self.movement.course(id).is_none_or(|c| c.waypoints.is_empty());
                let left = flat(u.pos, spot.at).1;
                let again = left > RALLY_ARRIVED_RANGE && left + RALLY_ARRIVED_RANGE < spot.start;
                if stopped && !again {
                    self.retreat_spots.take(id, RetreatSpot { at: u.pos, parked: true, ..spot });
                } else {
                    self.retreat_spots.remove(id);
                }
            }
        }
    }

    /// The craft on their way to a spot, ascending.
    pub(crate) fn flying_to_retreat_spots(&self) -> Vec<EntityId> {
        self.retreat_spots.0.iter()
            .filter(|&(id, spot)| !spot.parked && self.units.contains(id) && matches!(self.scripted.job(id), Some(Job::Warp)))
            .map(|(id, _)| id)
            .collect()
    }

    /// The room other craft than `id` take: where they are, and at the spots they are on their way to.
    pub(super) fn spots_taken(&self, db: &sta_content::ContentDb, id: EntityId) -> Vec<site::Obstacle> {
        let bound = self.retreat_spots.0.iter()
            .filter(|&(other, spot)| other != id && !spot.parked)
            .filter_map(|(other, spot)| Some((self.units.get(other)?.def, spot.at, site::FORWARD)));
        let present = self.units.iter().filter(|u| u.id != id && u.kind == EntityKind::Craft).map(|u| (u.def, u.pos, u.heading));
        present.chain(bound)
            .filter_map(|(def, at, heading)| site::obstacle_among(db, def, at, heading, self.map_depth, SiteObjects::All))
            .collect()
    }
}
