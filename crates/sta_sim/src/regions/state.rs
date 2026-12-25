//! Nebulae a mission moved or removed (#1485): `SetPosition` and `RemoveObject` on a nebula the map
//! placed (Armada I scripts find one by its map label).
//!
//! Rules (read from the Armada I executable, static; measured on the original):
//! - **Moving** a nebula moves its drawing only. Its effect stays where the map placed it: the
//!   original's containment grid is filled once, at the map position, and a move does not touch it.
//! - **Removing** a nebula takes its drawing away at once and withdraws its effect at its *drawn*
//!   position: the original subtracts the nebula's count from the grid cells around its current
//!   position. A nebula never moved is gone without a trace. One that was moved leaves its effect
//!   acting at the map position and at its last drawn position (a count of -1 there, which the
//!   original's test for a non-zero count takes as inside), with nothing drawn at either. This
//!   reproduces the original's behaviour as measured, invisible hazards included.
//! - So every nebula of the map contributes to its kind's cover: +1 at its map position while it is
//!   there or removed, and -1 at its drawn position once removed ([`RegionStates::contributions`]). A
//!   craft is in a kind where the sum of the contributions covering it is not zero.
//! - A removed nebula cannot be moved or removed again (the original's handle names nothing then).
//!   Asteroid fields are neither moved nor removed here (not measured).
//!
//! Saved (snapshot format 66) and in the digest once a nebula has a row.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::{Region, RegionKind, RegionShape};
use sta_core::{Fixed, Vec3};

use crate::world::Fnv;

/// A nebula a mission moved or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionState {
    /// Taken away by the mission.
    pub removed: bool,
    /// Where it is drawn (the map position until moved).
    pub drawn: Vec3,
}

/// The rows of the nebulae a mission moved or removed, by index into the map's regions.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RegionStates {
    rows: BTreeMap<u32, RegionState>,
}

/// The saved form ([`RegionStates::to_rec`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RegionStatesRec {
    pub version: u8,
    /// Ascending region index.
    pub rows: Vec<(u32, RegionState)>,
}

/// The centre and radius of the nebula `index` of `regions`, when it is one.
fn nebula(regions: &[Region], index: u32) -> Option<(Vec3, Fixed)> {
    let r = regions.get(usize::try_from(index).ok()?)?;
    match (r.kind, r.shape) {
        (RegionKind::Nebula, RegionShape::Sphere { centre, radius }) => Some((centre, radius)),
        _ => None,
    }
}

impl RegionStates {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(crate) fn is_removed(&self, index: u32) -> bool {
        self.rows.get(&index).is_some_and(|r| r.removed)
    }

    /// Where the nebula `index` the map placed at `centre` is drawn, `None` once removed.
    pub(crate) fn position(&self, index: u32, centre: Vec3) -> Option<Vec3> {
        match self.rows.get(&index) {
            Some(r) if r.removed => None,
            Some(r) => Some(r.drawn),
            None => Some(centre),
        }
    }

    /// `RemoveObject` on nebula `index`: false when it is no nebula of `regions` or already removed.
    pub(crate) fn remove(&mut self, regions: &[Region], index: u32) -> bool {
        let Some((centre, _)) = nebula(regions, index) else { return false };
        let row = self.rows.entry(index).or_insert(RegionState { removed: false, drawn: centre });
        !std::mem::replace(&mut row.removed, true)
    }

    /// `SetPosition` on nebula `index`: false when it is no nebula of `regions` or removed.
    pub(crate) fn move_to(&mut self, regions: &[Region], index: u32, to: Vec3) -> bool {
        if nebula(regions, index).is_none() || self.is_removed(index) {
            return false;
        }
        self.rows.insert(index, RegionState { removed: false, drawn: to });
        true
    }

    /// Every nebula of `regions` as `(index, centre, radius, sign)`, in map order: +1 at the map
    /// position, and -1 at the drawn position of a removed one. A removed nebula never moved
    /// contributes nothing (its two contributions cancel).
    pub(crate) fn contributions<'a>(&'a self, regions: &'a [Region]) -> impl Iterator<Item = (u32, Vec3, Fixed, i32)> + 'a {
        (0..u32::try_from(regions.len()).unwrap_or(u32::MAX))
            .filter_map(|i| nebula(regions, i).map(|n| (i, n)))
            .flat_map(move |(i, (centre, radius))| self.cover(i, centre).map(move |(at, sign)| (i, at, radius, sign)))
    }

    /// The contributions of the nebula `index` the map placed at `centre`, as `(centre, sign)`
    /// ([`RegionStates::contributions`]).
    pub(crate) fn cover(&self, index: u32, centre: Vec3) -> impl Iterator<Item = (Vec3, i32)> + use<> {
        let (home, drawn) = match self.rows.get(&index) {
            Some(r) if r.removed && r.drawn == centre => (None, None),
            Some(r) if r.removed => (Some((centre, 1)), Some((r.drawn, -1))),
            _ => (Some((centre, 1)), None),
        };
        home.into_iter().chain(drawn)
    }

    /// Every row, ascending region index.
    pub(crate) fn rows(&self) -> impl Iterator<Item = (u32, RegionState)> + '_ {
        let RegionStates { rows } = self;
        rows.iter().map(|(&i, &r)| (i, r))
    }

    /// Nothing is hashed while empty, so a sim whose mission moved no nebula keeps its digests.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("region-state-v1");
        for (&i, r) in &self.rows {
            h.u64(u64::from(i) << 1 | u64::from(r.removed));
            for v in [r.drawn.x, r.drawn.y, r.drawn.z] {
                h.u64(v.to_bits() as u64);
            }
        }
    }

    pub(crate) fn to_rec(&self) -> RegionStatesRec {
        RegionStatesRec { version: 1, rows: self.rows().collect() }
    }

    /// The rows of `rec` over the map's `regions`; refused when a row names no nebula or rows are out
    /// of order.
    pub(crate) fn from_rec(rec: RegionStatesRec, regions: &[Region]) -> Result<Self, &'static str> {
        if rec.version != 1 {
            return Err("unknown region state record version");
        }
        if !rec.rows.windows(2).all(|w| w[0].0 < w[1].0) {
            return Err("region state rows out of order");
        }
        if !rec.rows.iter().all(|(i, _)| nebula(regions, *i).is_some()) {
            return Err("region state names no nebula of the map");
        }
        Ok(RegionStates { rows: rec.rows.into_iter().collect() })
    }
}
