//! Where the Armada II family's computer player looks for a station's site (read from the executable, static, the
//! same in every game of the family; the Fleet Operations 4 and Roots hooks leave it alone).
//!
//! Every search starts afresh at the base's middle and tries up to [`CELLS`] points of a square grid ring by ring, each
//! ring row by row; the first point where the station may stand is taken. A point it took stays out of the search for
//! the next [`REST`] searches, whether the station came to stand there or not.
//!
//! STA64's own: when a builder finds the way to its point closed by solids that stand still, the points round it that
//! are probably shut in with it sit out as well ([`StationSites::shut_in`]); with no point free the planner goes on to
//! its wider rings (the original tries its next base), and the Fleet Operations 4 profiles prefer a site their rig
//! reaches without crossing a station.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::Profile;
use sta_core::{Fixed, Vec3};

/// The distance between two points of the grid.
pub(super) const STEP: i32 = 65;
/// Points tried round one base.
pub(super) const CELLS: usize = 1000;
/// Searches a taken point sits out.
const REST: u8 = 20;
/// How far round a point out of reach others sit out at most, in steps.
const SHUT_IN: i32 = 5;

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

    /// A builder got no nearer to `site` than `from`: the points round the site that are nearer to it than the builder
    /// got, at most [`SHUT_IN`] steps, sit out like a taken one. `home`: the grid's middle.
    pub(super) fn shut_in(&mut self, home: Vec3, site: Vec3, from: Vec3) {
        let squared = |a: Vec3, b: Vec3| {
            let d = |p: Fixed, q: Fixed| i128::from(p.to_bits()) - i128::from(q.to_bits());
            d(a.x, b.x).pow(2) + d(a.z, b.z).pow(2)
        };
        let reach = squared(site, from).min(i128::from(Fixed::from_int(SHUT_IN * STEP).to_bits()).pow(2));
        for (n, cell) in (0u32..).zip(cells()) {
            if squared(point(home, cell), site) < reach {
                self.0.insert(n, REST);
            }
        }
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

/// The point of the grid round `home` at `cell`.
pub(super) fn point(home: Vec3, (x, z): (i32, i32)) -> Vec3 {
    Vec3 { x: home.x + Fixed::from_int(x * STEP), y: home.y, z: home.z + Fixed::from_int(z * STEP) }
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
    fn the_points_shut_in_with_a_site_sit_out() {
        let home = Vec3 { x: Fixed::from_int(700), y: Fixed::ZERO, z: Fixed::from_int(-300) };
        let resting = |from: (i32, i32)| {
            let mut sites = StationSites::default();
            sites.shut_in(home, point(home, (4, 0)), point(home, from));
            cells().enumerate().filter(|&(n, _)| sites.rests(n)).map(|(_, cell)| cell).collect::<Vec<_>>()
        };
        // The builder got within two steps: only what is nearer than that.
        let near = resting((6, 0));
        assert_eq!(near.len(), 9);
        assert!(near.iter().all(|&(x, z)| (x - 4).abs() <= 1 && z.abs() <= 1), "{near:?}");
        // From far off, five steps at most.
        let far = resting((14, 0));
        assert!(far.contains(&(4, 4)) && !far.contains(&(4, 5)) && !far.contains(&(-1, 0)), "{far:?}");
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
