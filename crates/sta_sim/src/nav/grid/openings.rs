//! Narrow ways the cell centres miss (STA64's own).
//!
//! A cell is blocked when its centre lies within a solid's reach, so a gap between two solids
//! that a craft fits through is invisible where its clear strip holds no cell centre. Only when a
//! goal cannot be reached on the plain grid does the planner ask for the *opened* one
//! ([`Grid::opened`]): each blocked cell that two solids share is searched for clear points, a
//! few units apart, and opens at one in the middle of them. A move into or out of an opened cell
//! needs the exact leg between the two points to keep the clearance, so nothing opens that a
//! craft could not fly.
//!
//! The opened grid is a pure function of the grid's spec, as the plain one is.

use super::{Area, BLOCKED, Grid, MOVES, NO_COMPONENT, Spec, distance2, shape_extent};
use crate::spatial::{Shape, Solid};
use sta_core::Fixed;

/// World units between the points tried in a cell, at most: about the narrowest strip found.
const PITCH: i64 = 10;

/// A cell that is not opened.
pub(super) const NO_OPENING: u32 = u32::MAX;

/// A blocked cell opened at a clear point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Opening {
    pub(super) cell: u32,
    /// Fixed bits of the point that stands for the cell in place of its centre.
    pub(super) point: (i64, i64),
    /// Bit `d`: the move [`MOVES`]`[d]` out of the cell can be flown.
    links: u8,
}

/// The index in [`MOVES`] of the move back.
const fn back(d: usize) -> usize {
    [1, 0, 3, 2, 7, 6, 5, 4][d]
}

impl Grid {
    /// The opening at `k`, if it is an opened cell. Asked for every move of a search, so it is an
    /// index and not a search.
    #[inline]
    pub(super) fn opening(&self, k: u32) -> Option<&Opening> {
        // On a plain grid there is no entry to find.
        let &at = self.opening_at.get(k as usize)?;
        self.openings.get(at as usize)
    }

    /// Whether the move [`MOVES`]`[d]` from cell `k` at `(i, j)` to `m` can be flown, as far as
    /// the cells beside it and the openings go; `m` itself may be blocked. On a plain grid a
    /// diagonal needs both cells beside it passable (no corner cutting).
    #[inline]
    pub(super) fn linked(&self, k: u32, (i, j): (i64, i64), d: usize, m: u32) -> bool {
        let (di, dj, diagonal) = MOVES[d];
        if self.openings.is_empty() {
            return !diagonal || (self.passable(self.index((i + di, j))) && self.passable(self.index((i, j + dj))));
        }
        if let Some(o) = self.opening(k) {
            return o.links & (1 << d) != 0;
        }
        if let Some(o) = self.opening(m) {
            return o.links & (1 << back(d)) != 0;
        }
        let plain = |k: u32| self.passable(k) && self.opening(k).is_none();
        !diagonal || (plain(self.index((i + di, j))) && plain(self.index((i, j + dj))))
    }

    /// This plain grid with its narrow ways opened, `None` when there are none. `spec` is the
    /// spec asked for: a cached grid may hold where creeping solids were.
    pub(crate) fn opened(&self, spec: &Spec) -> Option<Grid> {
        debug_assert!(self.openings.is_empty());
        let mut openings = self.find_openings(spec);
        if openings.is_empty() {
            return None;
        }
        openings.sort_unstable_by_key(|o| o.cell);
        let mut opening_at = vec![NO_OPENING; self.len()];
        for (at, o) in openings.iter().enumerate() {
            opening_at[o.cell as usize] = at as u32;
        }
        let mut grid = Grid {
            spec: spec.clone(),
            open: self.open.clone(),
            cost: self.cost.clone(),
            component: vec![NO_COMPONENT; self.len()],
            sizes: Vec::new(),
            openings,
            opening_at,
        };
        for o in &grid.openings {
            grid.cost[o.cell as usize] = terrain(spec, o.point);
        }
        let links: Vec<u8> = grid.openings.iter().map(|o| grid.links_of(o)).collect();
        for (o, links) in grid.openings.iter_mut().zip(links) {
            o.links = links;
        }
        grid.label_along_moves();
        Some(grid)
    }

    /// Connected components, numbered in index order as [`Grid::label`] does, but found along the
    /// moves themselves: an opened cell is joined to some of its neighbours only, and across its
    /// corners too.
    fn label_along_moves(&mut self) {
        let mut open = Vec::new();
        for start in 0..self.len() as u32 {
            if !self.passable(start) || self.component[start as usize] != NO_COMPONENT {
                continue;
            }
            let label = self.sizes.len() as u32;
            let mut size = 1;
            self.component[start as usize] = label;
            open.push(start);
            while let Some(k) = open.pop() {
                let mut found = [NO_COMPONENT; 8];
                for (slot, (m, _)) in found.iter_mut().zip(self.moves(k)) {
                    *slot = m;
                }
                for m in found {
                    if m != NO_COMPONENT && self.passable(m) && self.component[m as usize] == NO_COMPONENT {
                        self.component[m as usize] = label;
                        size += 1;
                        open.push(m);
                    }
                }
            }
            self.sizes.push(size);
        }
    }

    /// Whether `other` answers every query as `self` does ([`Grid::same_cells`], openings too).
    pub(crate) fn same_opened(&self, other: &Grid) -> bool {
        self.openings == other.openings && self.same_cells(other)
    }

    fn links_of(&self, o: &Opening) -> u8 {
        let (i, j) = self.coords(o.cell);
        let (w, h) = (i64::from(self.spec.width), i64::from(self.spec.height));
        let from = self.centre(o.cell, Fixed::ZERO);
        let mut links = 0;
        for (d, &(di, dj, _)) in MOVES.iter().enumerate() {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a >= w || b >= h {
                continue;
            }
            let m = self.index((a, b));
            // Both ways, so that the cells at the two ends agree on the move and a search and the
            // descent of its field see the same ones.
            let to = self.centre(m, Fixed::ZERO);
            if self.passable(m) && self.spec.leg_keeps_clear(from, to) && self.spec.leg_keeps_clear(to, from) {
                links |= 1 << d;
            }
        }
        links
    }

    /// The blocked cells near two solids at once that hold a clear point (links not yet set).
    fn find_openings(&self, spec: &Spec) -> Vec<Opening> {
        let cell = Fixed::from_int(i32::try_from(spec.cell).unwrap_or(i32::MAX));
        // Deeper in a solid's reach than this, no point of the cell is clear of it: half the
        // cell's diagonal, rounded up.
        let rim = cell * Fixed::from_int(3) / Fixed::from_int(4);
        // Where a gap widens, a cell one solid blocks lies this far from the other's reach.
        let mouth = cell * Fixed::from_int(2);
        let reach: Vec<Fixed> = spec.solids.iter().map(|s| spec.reach(s)).collect();
        // Fixed bits of the cells near a solid.
        let extents: Vec<_> = spec.solids.iter().zip(&reach).map(|(s, &r)| shape_extent(s, r + mouth)).collect();
        let meet = |a: &(i64, i64, i64, i64), b: &(i64, i64, i64, i64)| a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3;
        let mut seen = vec![false; self.len()];
        let mut out = Vec::new();
        let mut near = Vec::new();
        for (a, ea) in extents.iter().enumerate() {
            near.clear();
            near.extend((0..extents.len()).filter(|&b| b != a && meet(ea, &extents[b])));
            for &b in &near {
                // Each pair once, in the cells near both.
                if b < a {
                    continue;
                }
                let eb = &extents[b];
                let (i0, i1) = spec.range(ea.0.max(eb.0), ea.2.min(eb.2), spec.origin.0, spec.width);
                let (j0, j1) = spec.range(ea.1.max(eb.1), ea.3.min(eb.3), spec.origin.1, spec.height);
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        let k = self.index((i, j));
                        if self.passable(k) || seen[k as usize] {
                            continue;
                        }
                        let (x, z) = spec.centre_bits(i, j);
                        // Both must be near the cell, and none cover it whole.
                        if [a, b].iter().any(|&s| !Spec::covers(&spec.solids[s], reach[s] + mouth, x, z)) || near.iter().chain([&a]).any(|&s| deep(&spec.solids[s], reach[s] - rim, x, z)) {
                            continue;
                        }
                        seen[k as usize] = true;
                        let solids = || std::iter::once(a).chain(near.iter().copied()).map(|s| (&spec.solids[s], reach[s]));
                        if let Some(point) = clear_point(spec, (i, j), solids) {
                            out.push(Opening { cell: k, point, links: 0 });
                        }
                    }
                }
            }
        }
        out
    }
}

/// Whether every point of a cell round `(x, z)` is within the reach of `solid`: its centre lies
/// within `inner` (the reach less the cell's half diagonal). Only a quick reject: false is safe,
/// as for an outline, whose reach runs along the line from its centre and not square to its edge.
fn deep(solid: &Shape, inner: Fixed, x: i64, z: i64) -> bool {
    inner > Fixed::ZERO && matches!(solid, Shape::Solid(_)) && Spec::covers(solid, inner, x, z)
}

/// Of the points of cell `(i, j)` tried, clear of every solid and of what blocks the terrain, the
/// one nearest their middle, in Fixed bits: the middle of the strip through the cell.
fn clear_point<'a, I: Iterator<Item = (&'a Shape, Fixed)>>(spec: &Spec, (i, j): (i64, i64), solids: impl Fn() -> I) -> Option<(i64, i64)> {
    let n = ((spec.cell + PITCH - 1) / PITCH).max(1);
    let (cx, cz) = spec.centre_bits(i, j);
    let width = spec.cell << super::FRAC;
    let at = |c: i64, s: i64| c - width / 2 + width / (2 * n) * (2 * s + 1);
    let mut clear = Vec::new();
    for t in 0..n {
        for s in 0..n {
            let p = (at(cx, s), at(cz, t));
            if solids().all(|(solid, r)| !Spec::covers(solid, r, p.0, p.1)) && terrain(spec, p) != BLOCKED {
                clear.push(p);
            }
        }
    }
    let count = i128::try_from(clear.len()).ok().filter(|&c| c > 0)?;
    let mean = |f: fn(&(i64, i64)) -> i64| clear.iter().map(|p| i128::from(f(p))).sum::<i128>() / count;
    let (mx, mz) = (mean(|p| p.0), mean(|p| p.1));
    clear.into_iter().min_by_key(|&(x, z)| ((i128::from(x) - mx).pow(2) + (i128::from(z) - mz).pow(2), z, x))
}

/// The cost at a point apart from the solids, as [`Grid::build`] gives a cell by its centre.
fn terrain(spec: &Spec, (x, z): (i64, i64)) -> u32 {
    let outside = |a: &Area| x < a.min.0.to_bits() || x > a.max.0.to_bits() || z < a.min.1.to_bits() || z > a.max.1.to_bits();
    let base = spec.area.as_ref().filter(|a| outside(a)).map_or(spec.default_cost, |a| a.outside);
    let mut hazard = None::<u32>;
    for h in spec.hazards.iter() {
        let d2 = distance2(x, z, &h.shape);
        let inside = match h.shape {
            Solid::Sphere { radius, .. } => d2 < i128::from(radius.to_bits()).pow(2),
            Solid::Box { .. } => d2 == 0,
        };
        if inside {
            hazard = Some(match (hazard, h.cost) {
                (Some(BLOCKED), _) | (_, BLOCKED) => BLOCKED,
                (Some(c), d) => c.max(d),
                (None, d) => d,
            });
        }
    }
    match hazard {
        None => base,
        Some(BLOCKED) => BLOCKED,
        Some(_) if base == BLOCKED => BLOCKED,
        Some(c) if base != spec.default_cost => base.max(c),
        Some(c) => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_core::Vec3;

    fn v(x: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
    }

    /// A wall of two boxes across the grid with a gap of clear width `strip` round `x`.
    fn walled(x: i32, strip: i32) -> Grid {
        let body = 40;
        let half = strip / 2 + body + crate::avoid::clearance_margin().to_f32() as i32;
        let wall = |x0: i32, x1: i32| Shape::Solid(Solid::Box { min: v(x0, 450), max: v(x1, 560) });
        Grid::build(Spec {
            origin: (0, 0),
            cell: 50,
            width: 20,
            height: 20,
            default_cost: 100,
            body: Fixed::from_int(body),
            solids: vec![wall(-500, x - half), wall(x + half, 1500)],
            hazards: Default::default(),
            area: None,
        })
    }

    /// Wherever the strip lies against the cells, the opened grid joins both sides of the wall,
    /// and every step across it keeps the clearance.
    #[test]
    fn a_strip_between_the_cell_centres_is_opened_wherever_it_lies() {
        let (from, to) = (v(525, 125), v(525, 875));
        let mut missed = 0;
        for x in 500..550 {
            let plain = walled(x, 24);
            let joined = |g: &Grid| g.component(g.cell_of(from)) == g.component(g.cell_of(to));
            if joined(&plain) {
                continue;
            }
            missed += 1;
            let open = plain.opened(&plain.spec).unwrap_or_else(|| panic!("nothing opened at {x}"));
            assert!(joined(&open), "the strip at {x} is not joined");
            let mut field = open.field(open.cell_of(to));
            let mut k = open.cell_of(from);
            field.settle(&open, k);
            while let Some(n) = open.descend(&field, k) {
                assert!(open.spec.leg_keeps_clear(open.centre(k, Fixed::ZERO), open.centre(n, Fixed::ZERO)), "strip at {x}: a step cuts a wall");
                k = n;
            }
            assert_eq!(k, open.cell_of(to));
        }
        assert!(missed > 10, "the plain grid should miss the strip at many places ({missed})");
    }

    /// A gap the craft does not fit through stays shut.
    #[test]
    fn a_gap_too_narrow_for_the_craft_stays_shut() {
        for x in 500..550 {
            let plain = walled(x, -4);
            let open = plain.opened(&plain.spec);
            let g = open.as_ref().unwrap_or(&plain);
            assert_ne!(g.component(g.cell_of(v(525, 125))), g.component(g.cell_of(v(525, 875))), "opened at {x}");
        }
    }
}
