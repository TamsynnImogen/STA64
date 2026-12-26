//! Where the Armada II family's computer player looks for a station's site (read from the executable, static, the
//! same in every game of the family; the Fleet Operations 4 and Roots hooks leave it alone).
//!
//! Every search starts afresh at the base's middle and tries up to [`CELLS`] points of a square grid ring by ring, each
//! ring row by row; the first point where the station may stand is taken. A point it took stays out of the search for
//! the next [`REST`] searches, whether the station came to stand there or not.
//!
//! STA64's own: with no point free the planner goes on to its wider rings (the original tries its next base), and the
//! Fleet Operations 4 profiles prefer a site their rig reaches without crossing a station.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::Profile;

/// The distance between two points of the grid.
pub(super) const STEP: i32 = 65;
/// Points tried round one base.
pub(super) const CELLS: usize = 1000;
/// Searches a taken point sits out.
const REST: u8 = 20;

/// How a computer player of the game looks for a station's site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SiteSearch {
    /// The grid, then STA64's rings.
    Grid,
    /// STA64's own six points a ring, each tried once.
    Rings,
}

impl SiteSearch {
    pub(super) fn of(profile: Profile) -> SiteSearch {
        match profile {
            Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => SiteSearch::Grid,
            Profile::Sta1Classic => SiteSearch::Rings, // not read
            Profile::Native => SiteSearch::Rings,      // ours
        }
    }

    /// The number of the first ring point: the grid's come before it.
    pub(super) fn first_ring(self) -> usize {
        match self {
            SiteSearch::Grid => CELLS,
            SiteSearch::Rings => 0,
        }
    }
}

/// The points sitting out, by their number in the search, with the searches left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct StationSites(BTreeMap<u32, u8>);

impl StationSites {
    pub(super) fn rests(&self, n: usize) -> bool {
        u32::try_from(n).is_ok_and(|n| self.0.contains_key(&n))
    }

    /// A search is over; it took the point `taken`, if any.
    pub(super) fn searched(&mut self, taken: Option<usize>) {
        if let Some(n) = taken.and_then(|n| u32::try_from(n).ok()) {
            self.0.insert(n, REST);
        }
        self.0.retain(|_, left| {
            *left -= 1;
            *left > 0
        });
    }
}

/// The grid points in the order they are tried, in steps from the base's middle.
pub(super) fn cells() -> impl Iterator<Item = (i32, i32)> {
    let ring = |r: i32| (-r..=r).flat_map(move |z| (-r..=r).map(move |x| (x, z))).filter(move |&(x, z)| x.abs().max(z.abs()) == r);
    (0..).flat_map(ring).take(CELLS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_is_walked_ring_by_ring_and_row_by_row() {
        let cells: Vec<_> = cells().collect();
        assert_eq!(cells.len(), CELLS);
        assert_eq!(cells[..9], [(0, 0), (-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]);
        assert_eq!(cells[9..13], [(-2, -2), (-1, -2), (0, -2), (1, -2)]);
        assert_eq!(cells.iter().collect::<std::collections::BTreeSet<_>>().len(), CELLS);
    }

    #[test]
    fn a_taken_point_sits_out_and_comes_back() {
        let mut sites = StationSites::default();
        sites.searched(Some(7));
        for search in 1..REST {
            assert!(sites.rests(7) && !sites.rests(8), "after {search}");
            sites.searched(None);
        }
        assert!(!sites.rests(7));
    }
}
