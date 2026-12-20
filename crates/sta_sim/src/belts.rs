//! Armada I asteroid belts (#1482): asteroid fields the map binds to a belt path move along it.
//!
//! Rules (read from the Armada I executable, static; measured on the original: the position model,
//! the rate and the wrap):
//! - **Which fields.** An asteroid field whose map payload names a path of the asteroid-belt type
//!   ([`sta_content::AsteroidBelt`]; the phase and offset are fixed at load). A nonzero speed moves it.
//! - **Each tick** the field's centre is the path's position at its parameter `t` plus its offset;
//!   then `t` grows by the path's speed (path points per second) times the tick's length, and once
//!   it passes the last point it drops back by the path's length in points: the belt runs from the
//!   start of its path to the end, then jumps back to the start (no bounce).
//! - **Path position** ([`sta_content::BeltPath::at`]): per segment a cubic Hermite curve whose
//!   tangents are the unit chords round its ends scaled by the segment's length.
//! - **Ships** are pushed out of a moving field as out of any field (no damage; measured). Stock
//!   Armada I has no look-ahead for a moving field. The route planner registers the authored
//!   track once, independently of the fields' live centres and offsets.
//! - **Steering** (STA64's own, every profile): a craft passes behind a moving field or waits for
//!   it to go by ([`crate::avoid::moving`]), from the velocity [`Belts::velocities`] derives.
//!
//! INTERIM (not measured; `TODO.md`): a moving field blocks a build site while it passes, its map
//! footprint stays at the start place, and under fog its remembered drawing keeps moving.
//!
//! Armada II and Fleet Operations: the original reads the same binding but never moves a field
//! (its belt-move code has no caller; read from the executable, static), so no belt is built for
//! their maps. Saved (snapshot format 72) and in the digest once a belt exists.

use serde::{Deserialize, Serialize};
use sta_content::{AsteroidBelt, BeltPath, Region, RegionShape};
use sta_core::{Fixed, TICK_HZ, Vec3};

use crate::world::Fnv;

/// One moving field: the map's belt and its parameter now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Belt {
    /// Index into the map's regions.
    pub region: u32,
    /// Index into [`Belts::paths`].
    pub path: u32,
    pub offset: Vec3,
    /// Where on the path, in path points.
    pub t: Fixed,
}

/// The moving fields of a map, ascending region index.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Belts {
    pub paths: Vec<BeltPath>,
    pub rows: Vec<Belt>,
}

/// The saved form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct BeltsRec {
    pub version: u8,
    pub belts: Belts,
}

impl Belts {
    /// The belts of a map whose regions are `regions`; a belt naming no asteroid field or no path is left out.
    pub(crate) fn of_map(paths: &[BeltPath], belts: &[AsteroidBelt], regions: &[Region]) -> Belts {
        let mut rows: Vec<Belt> = belts
            .iter()
            .filter(|b| (b.path as usize) < paths.len() && regions.get(b.region as usize).is_some_and(|r| r.kind == sta_content::RegionKind::AsteroidField))
            .map(|b| Belt { region: b.region, path: b.path, offset: b.offset, t: b.t })
            .collect();
        rows.sort_by_key(|b| b.region);
        rows.dedup_by_key(|b| b.region);
        Belts { paths: paths.to_vec(), rows }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    fn binding(&self, index: usize) -> Option<&Belt> {
        self.rows.binary_search_by_key(&index, |b| b.region as usize).ok().map(|i| &self.rows[i])
    }

    /// Whether the planner represents the field by its path.
    pub(crate) fn attached(&self, index: usize) -> bool {
        self.binding(index).is_some()
    }

    /// Whether region `index` is a moving field.
    pub(crate) fn moving(&self, index: usize) -> bool {
        self.binding(index).is_some_and(|belt| self.paths[belt.path as usize].speed != Fixed::ZERO)
    }

    /// One tick: every moving field to its place on its path, then on along it.
    pub(crate) fn step(&mut self, regions: &mut [Region]) {
        let dt = Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
        for b in &mut self.rows {
            let path = &self.paths[b.path as usize];
            if path.speed == Fixed::ZERO {
                continue;
            }
            if let Some(RegionShape::Sphere { centre, .. }) = regions.get_mut(b.region as usize).map(|r| &mut r.shape) {
                let p = path.at(b.t);
                *centre = Vec3 { x: p.x + b.offset.x, y: p.y + b.offset.y, z: p.z + b.offset.z };
            }
            b.t = b.t + path.speed * dt;
            let end = Fixed::from_int(path.points.len().saturating_sub(1) as i32);
            if b.t > end {
                b.t = b.t - end;
            }
        }
    }

    /// How fast each moving field travels now, units per second in X and Z, ascending region index:
    /// the move [`Belts::step`] gives it over the coming tick (or, just after the jump back to the
    /// path's start, over the one after). Derived from the saved place on the path: nothing new is kept.
    pub(crate) fn velocities(&self) -> Vec<(u32, (Fixed, Fixed))> {
        let hz = Fixed::from_int(TICK_HZ as i32);
        self
            .rows
            .iter()
            .filter_map(|b| {
                let path = &self.paths[b.path as usize];
                if path.speed == Fixed::ZERO {
                    return None;
                }
                let step = path.speed / hz;
                let (from, to) = if b.t >= step { (b.t - step, b.t) } else { (b.t, b.t + step) };
                let (a, z) = (path.at(from), path.at(to));
                Some((b.region, ((z.x - a.x) * hz, (z.z - a.z) * hz)))
            })
            .collect()
    }

    /// The live centres of the moving fields, ascending region index.
    pub(crate) fn centres(&self, regions: &[Region]) -> Vec<(u32, Vec3)> {
        self
            .rows
            .iter()
            .filter_map(|b| match regions.get(b.region as usize)?.shape {
                RegionShape::Sphere { centre, .. } => Some((b.region, centre)),
                _ => None,
            })
            .collect()
    }

    /// Nothing is hashed while empty, so a map without belts keeps its digests.
    pub(crate) fn hash_into(&self, h: &mut Fnv, regions: &[Region]) {
        if self.is_empty() {
            return;
        }
        h.str("asteroid-belts-v1");
        for b in &self.rows {
            h.u64(u64::from(b.region));
            h.u64(b.t.to_bits() as u64);
        }
        for (_, c) in self.centres(regions) {
            for v in [c.x, c.y, c.z] {
                h.u64(v.to_bits() as u64);
            }
        }
    }

    pub(crate) fn to_rec(&self) -> BeltsRec {
        BeltsRec { version: 1, belts: self.clone() }
    }

    /// The belts of `rec` over the restored `regions`; refused when one names no path or no asteroid field,
    /// or the rows are not in ascending region order.
    pub(crate) fn from_rec(rec: BeltsRec, regions: &[Region]) -> Result<Belts, &'static str> {
        if rec.version != 1 {
            return Err("unknown asteroid belt record version");
        }
        let b = rec.belts;
        let ok = b.rows.is_sorted_by(|x, y| x.region < y.region) && b.rows.iter().all(|r| (r.path as usize) < b.paths.len() && regions.get(r.region as usize).is_some_and(|g| g.kind == sta_content::RegionKind::AsteroidField));
        if !ok {
            return Err("asteroid belt rows are out of order or name no path or no asteroid field");
        }
        Ok(b)
    }
}

#[cfg(test)]
mod tests;
