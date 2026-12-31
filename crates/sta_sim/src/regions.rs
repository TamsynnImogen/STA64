//! What the map's regions do to units flying through them.
//!
//! # Asteroid fields
//!
//! The games' data (Fleet Operations 4 / Roots, stock Armada II) has no key
//! that slows, damages or hides ships in an asteroid field. A field is an
//! `asteroidfield`-class object (`fieldRadius`, `minAsteroids`..`maxAsteroids`,
//! `ScaleSOD`) whose rocks are physical objects, and Fleet Operations builds
//! its walls out of them: `trigger_blocking` (`fieldRadius = 400`) and
//! `trigger_blocking_sml` (100) are hidden one-rock fields whose rock model
//! is a sphere of exactly that radius. So a field is an obstacle: units do
//! not enter it. [`MapDef`](sta_content::MapDef) conversion already turns each
//! such object into a [`RegionKind::AsteroidField`] sphere of `fieldRadius`;
//! here the sphere (or box) becomes a [`Solid`] units are pushed out of.
//!
//! This is push-out only; steering round a field is [`avoid`](crate::avoid)'s
//! (SIM-21), which also gives units their radius (zero: a point).
//!
//! Nebulae are a different effect (speed coefficient, disabled systems) and
//! not handled here. A map without asteroid fields takes the early return and
//! its digests do not change.
//!
//! # Nebula lifetime
//!
//! A map nebula whose class sets a non-zero `lifeTimer` goes when the timer runs out, as a mission's
//! removal takes it ([`state`]); one with 0 or no key stays (read from the executables, static; the
//! same in every game). The update it goes in is [`sta_content::lifecycle::nebula_expiry`], counted
//! in game time from the first update of the match: the timer stops with the pause and follows the
//! game speed. Nothing new is saved: the removal is a region row, and the clock says which nebulae
//! are due.

use sta_content::{Region, RegionKind, RegionShape};

pub(crate) mod state;
pub use state::RegionState;

use crate::Sim;
use crate::spatial::{Solid, push_from_solid};
use sta_core::{Fixed, Vec3};

/// The obstacles among `regions`, in map order.
pub fn solids(regions: &[Region]) -> Vec<Solid> {
    solids_where(regions, |_| true)
}

/// The obstacles among `regions` whose index passes `keep`, in map order.
pub fn solids_where(regions: &[Region], keep: impl Fn(usize) -> bool) -> Vec<Solid> {
    regions
        .iter()
        .enumerate()
        .filter(|(i, r)| r.kind == RegionKind::AsteroidField && keep(*i))
        .map(|(_, r)| r)
        .filter_map(|r| match r.shape {
            RegionShape::Sphere { centre, radius } => Some(Solid::Sphere { centre, radius }),
            RegionShape::Box { min, max } => Some(Solid::Box { min, max }),
            _ => None,
        })
        .collect()
}

/// Whether one of `fields` pushes a craft of body radius `body` at `at` back. A craft on a guided way out of a yard or
/// off a freight berth is put along its line every tick; held up here it would stand for good, so its guide ends and it
/// steers for itself (STA64's own).
pub(crate) fn hold_up<'a>(mut fields: impl Iterator<Item = &'a Solid>, at: Vec3, body: Fixed) -> bool {
    fields.any(|field| push_from_solid(at, body, field) != (Fixed::ZERO, Fixed::ZERO))
}

/// Where a guided way in starts for a craft of `def`: `entry`, or beside the field that covers it, where the craft can
/// get to (STA64's own).
pub(crate) fn entry_beside<'a>(fields: impl Iterator<Item = &'a Solid>, entry: Vec3, def: &sta_content::UnitDef) -> Vec3 {
    fields.fold(entry, |at, field| {
        let (dx, dz) = push_from_solid(at, crate::avoid::goal_room(def), field);
        Vec3 { x: at.x + dx, z: at.z + dz, ..at }
    })
}

impl Sim {
    /// The asteroid fields and map barriers that stand still.
    pub(crate) fn still_fields(&self) -> Vec<Solid> {
        solids_where(&self.regions, |i| !self.belts.moving(i))
    }

    /// Take away the map nebulae whose `lifeTimer` ran out by this update (see the module).
    pub(crate) fn step_nebula_lifetimes(&mut self) {
        let Some(db) = self.content.as_deref() else { return };
        // The update this step runs: the first update of the match runs at clock 0.
        let update = self.clock.saturating_add(1);
        let due: Vec<u32> = self.regions.iter().enumerate().filter_map(|(i, r)| {
            let i = u32::try_from(i).ok()?;
            if r.kind != RegionKind::Nebula || self.region_states.is_removed(i) {
                return None;
            }
            let expiry = db.key(&r.odf).and_then(|k| db.unit(k)).and_then(|d| d.nebula_effects).and_then(|n| n.expiry)?;
            (update >= expiry).then_some(i)
        }).collect();
        for i in due {
            self.region_states.remove(&self.regions, i);
        }
    }

    /// Push every moving unit out of the asteroid fields (X and Z only).
    pub(crate) fn push_out_of_fields(&mut self) {
        let solids = solids(&self.regions);
        if solids.is_empty() {
            return;
        }
        let radii: Vec<Fixed> = self.units.iter().map(|u| self.body_radius(u.def)).collect();
        let obstacles = if self.confinement.is_active() { self.obstacles() } else { Vec::new() };
        let profile = self.content.as_ref().map(|db| db.profile()).unwrap_or_default();
        for (u, &radius) in self.units.iter_mut().zip(&radii)
            .filter(|(u, _)| u.mobile() && !self.specials.update_skipped(profile, u.id, self.clock) && !self.production.is_welding(u.id)) {
            for s in &solids {
                let previous = u.pos;
                let (dx, dz) = push_from_solid(u.pos, radius, s);
                u.pos.x = u.pos.x + dx;
                u.pos.z = u.pos.z + dz;
                if u.pos != previous {
                    crate::avoid::constrain_position(&mut self.confinement, u, previous, radius, &obstacles, self.economy.collision_dock_of(u.id));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
