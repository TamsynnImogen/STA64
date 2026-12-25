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

use super::{Area, BLOCKED, Grid, Hazard, MOVES, NO_COMPONENT, Spec, distance2, shape_extent};
use crate::boundary::contact::leg_between_keeps_clear;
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
    ///
    /// `last` is an earlier answer, with the spec asked for then. It changes nothing but the work: only where a solid is no longer as it was is the search repeated.
    pub(crate) fn opened(&self, spec: &Spec, last: Option<(&Spec, Option<&Grid>)>) -> Option<Grid> {
        debug_assert!(self.openings.is_empty());
        let last = last.filter(|(old, _)| old.same_but_solids(spec));
        let stale = last.map(|(old, _)| self.stale_cells(old, spec));
        let stale = |k: u32| stale.as_ref().is_none_or(|s| s[k as usize]);
        let mut openings = self.find_openings(spec, stale);
        if let Some((_, kept)) = last {
            openings.extend(kept.into_iter().flat_map(|g| &g.openings).filter(|o| !stale(o.cell)));
            openings.sort_unstable_by_key(|o| o.cell);
        }
        if openings.is_empty() {
            return None;
        }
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
        // Every move ends in one of the nine cells round the opening.
        let mut near = Near::new(spec, 1, |k| grid.opening_at[k as usize] != NO_OPENING && stale(k));
        for at in 0..grid.openings.len() {
            let cell = grid.openings[at].cell;
            if stale(cell) {
                grid.openings[at].links = grid.links_of(at, near.of(cell));
            }
        }
        grid.label_joined(self);
        Some(grid)
    }

    /// Which cells may open or link otherwise than they did for `old`: those near a solid that is
    /// in only one of the two specs, which differ in nothing else.
    fn stale_cells(&self, old: &Spec, spec: &Spec) -> Vec<bool> {
        let mut stale = vec![false; self.len()];
        let mut mark = |s: &Shape| {
            // As far as a solid counts for an opening, and a cell more for the links to that one.
            let (i0, i1, j0, j1) = spec.cells_touched(s, spec.reach(s) + mouth(spec), 1);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    stale[self.index((i, j)) as usize] = true;
                }
            }
        };
        // Side by side: a solid that moved keeps its place in the list. Where one is gone or new,
        // more than that one may count as changed, which costs time only.
        let (mut a, mut b) = (&old.solids[..], &spec.solids[..]);
        while a.first().or(b.first()).is_some() {
            if a.first() == b.first() {
                (a, b) = (&a[1..], &b[1..]);
                continue;
            }
            let (left, right) = (a.len(), b.len());
            if left >= right {
                mark(&a[0]);
                a = &a[1..];
            }
            if right >= left {
                mark(&b[0]);
                b = &b[1..];
            }
        }
        stale
    }

    /// Connected components, numbered in index order as [`Grid::label`] does. The openings change no
    /// move between two other cells, so they only join components of the `plain` grid.
    fn label_joined(&mut self, plain: &Grid) {
        /// The first of those `n` is joined with.
        fn first(of: &mut [u32], mut n: u32) -> u32 {
            while of[n as usize] != n {
                of[n as usize] = of[of[n as usize] as usize];
                n = of[n as usize];
            }
            n
        }
        // The plain components, then the openings.
        let openings_from = plain.sizes.len() as u32;
        let mut of: Vec<u32> = (0..openings_from + self.openings.len() as u32).collect();
        for (at, o) in self.openings.iter().enumerate() {
            let (i, j) = self.coords(o.cell);
            for (_, &(di, dj, _)) in MOVES.iter().enumerate().filter(|(d, _)| o.links & (1 << d) != 0) {
                let m = self.index((i + di, j + dj)) as usize;
                let other = if self.opening_at[m] == NO_OPENING { plain.component[m] } else { openings_from + self.opening_at[m] };
                let (x, y) = (first(&mut of, openings_from + at as u32), first(&mut of, other));
                of[x.max(y) as usize] = x.min(y);
            }
        }
        let mut label = vec![NO_COMPONENT; of.len()];
        for k in 0..self.len() {
            let n = match self.opening_at[k] {
                NO_OPENING => plain.component[k],
                at => openings_from + at,
            };
            if n == NO_COMPONENT {
                continue;
            }
            let f = first(&mut of, n) as usize;
            if label[f] == NO_COMPONENT {
                label[f] = self.sizes.len() as u32;
                self.sizes.push(0);
            }
            self.sizes[label[f] as usize] += 1;
            self.component[k] = label[f];
        }
    }

    /// Whether `other` answers every query as `self` does ([`Grid::same_cells`], openings too).
    pub(crate) fn same_opened(&self, other: &Grid) -> bool {
        self.openings == other.openings && self.same_cells(other)
    }

    /// The moves out of opening `at` that can be flown, those of the openings before it being
    /// known; `near` are the solids whose reach may touch the nine cells round it.
    fn links_of(&self, at: usize, near: &[(u32, u32)]) -> u8 {
        let o = &self.openings[at];
        let (i, j) = self.coords(o.cell);
        let clearance = self.spec.clearance();
        let near: Vec<_> = near.iter().map(|&(_, s)| &self.spec.solids[s as usize]).map(|s| (s, shape_extent(s, self.spec.reach(s)))).collect();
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
            // descent of its field see the same ones. The ends are clear: no solid's reach covers a
            // passable cell's centre or an opening's point.
            if !self.passable(m) {
                continue;
            }
            if m < o.cell && let Some(before) = self.opening(m) {
                links |= u8::from(before.links & (1 << back(d)) != 0) << d;
                continue;
            }
            let to = self.centre(m, Fixed::ZERO);
            let beside = |&(x0, z0, x1, z1): &(i64, i64, i64, i64)| {
                let along = |a: Fixed, b: Fixed, lo: i64, hi: i64| a.max(b).to_bits() < lo || a.min(b).to_bits() > hi;
                along(from.x, to.x, x0, x1) || along(from.z, to.z, z0, z1)
            };
            if near.iter().all(|(s, extent)| beside(extent) || leg_between_keeps_clear(from, to, s, clearance)) {
                links |= 1 << d;
            }
        }
        links
    }

    /// The blocked cells near two solids at once that hold a clear point, ascending (links not yet
    /// set); of the cells `asked` only.
    fn find_openings(&self, spec: &Spec, asked: impl Fn(u32) -> bool) -> Vec<Opening> {
        // Deeper in a solid's reach than this, no point of the cell is clear of it: half the
        // cell's diagonal, rounded up.
        let rim = Fixed::from_int(i32::try_from(spec.cell).unwrap_or(i32::MAX)) * Fixed::from_int(3) / Fixed::from_int(4);
        let mouth = mouth(spec);
        /// One of the solids covers the cell whole.
        const COVERED: u8 = u8::MAX;
        // How many solids each cell is near, up to two.
        let mut close = vec![0u8; self.len()];
        for s in &spec.solids {
            let r = spec.reach(s);
            let (i0, i1, j0, j1) = spec.cells_touched(s, r + mouth, 0);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = self.index((i, j));
                    let count = &mut close[k as usize];
                    if self.passable(k) || *count == COVERED || !asked(k) {
                        continue;
                    }
                    let (x, z) = spec.centre_bits(i, j);
                    if deep(s, r - rim, x, z) {
                        *count = COVERED;
                    } else if *count < 2 && Spec::covers(s, r + mouth, x, z) {
                        *count += 1;
                    }
                }
            }
        }
        let shut: Vec<&Hazard> = spec.hazards.iter().filter(|h| h.cost == BLOCKED).collect();
        let mut near = Near::new(spec, 0, |k| close[k as usize] == 2);
        let mut solids = Vec::new();
        let mut out = Vec::new();
        for k in (0..self.len() as u32).filter(|&k| close[k as usize] == 2) {
            solids.clear();
            let (x, z) = spec.centre_bits(self.coords(k).0, self.coords(k).1);
            // One farther from the centre than its reach and the rim covers no point of the cell.
            let away = |s: &Shape, r: Fixed| match s {
                Shape::Solid(_) => !Spec::covers(s, r + rim, x, z),
                // An ellipse by its bounding circle, with a unit for the rounding of its outline.
                Shape::Ellipse(e) => {
                    let r = e.bounding_radius() + r + Fixed::ONE;
                    !Spec::covers(&Shape::Solid(Solid::Sphere { centre: e.centre, radius: r }), r + rim, x, z)
                }
            };
            solids.extend(near.of(k).iter().map(|&(_, s)| &spec.solids[s as usize]).map(|s| (s, spec.reach(s))).filter(|&(s, r)| !away(s, r)));
            // The dearest to ask last.
            solids.sort_by_key(|(s, _)| matches!(s, Shape::Ellipse(_)));
            out.extend(clear_point(spec, self.coords(k), &solids, &shut).map(|point| Opening { cell: k, point, links: 0 }));
        }
        out
    }
}

/// Where a gap widens, a cell one solid blocks lies this far from the other's reach.
fn mouth(spec: &Spec) -> Fixed {
    Fixed::from_int(i32::try_from(spec.cell).unwrap_or(i32::MAX)) * Fixed::from_int(2)
}

impl Spec {
    /// The cells `solid` may touch with the reach `r`, and `by` more on every side: the first and
    /// the last column, then the first and the last row.
    fn cells_touched(&self, solid: &Shape, r: Fixed, by: i64) -> (i64, i64, i64, i64) {
        let (x0, z0, x1, z1) = shape_extent(solid, r);
        let more = |(a, b): (i64, i64), n: u32| ((a - by).max(0), (b + by).min(i64::from(n) - 1));
        let (i0, i1) = more(self.range(x0, x1, self.origin.0, self.width), self.width);
        let (j0, j1) = more(self.range(z0, z1, self.origin.1, self.height), self.height);
        (i0, i1, j0, j1)
    }
}

/// The solids near some cells, to be asked for the cells in ascending order.
struct Near {
    /// `(cell, place in the spec's solids)`, ascending.
    pairs: Vec<(u32, u32)>,
    from: usize,
}

impl Near {
    /// For each cell `wanted`, the solids whose reach may touch it or one up to `by` cells away.
    fn new(spec: &Spec, by: i64, wanted: impl Fn(u32) -> bool) -> Near {
        let mut pairs = Vec::new();
        for (n, s) in spec.solids.iter().enumerate() {
            let (i0, i1, j0, j1) = spec.cells_touched(s, spec.reach(s), by);
            for j in j0..=j1 {
                let row = j as u32 * spec.width;
                pairs.extend((i0..=i1).map(|i| row + i as u32).filter(|&k| wanted(k)).map(|k| (k, n as u32)));
            }
        }
        pairs.sort_unstable();
        Near { pairs, from: 0 }
    }

    fn of(&mut self, cell: u32) -> &[(u32, u32)] {
        let rest = &self.pairs[self.from..];
        let skip = rest.iter().take_while(|p| p.0 < cell).count();
        let len = rest[skip..].iter().take_while(|p| p.0 == cell).count();
        self.from += skip + len;
        &self.pairs[self.from - len..self.from]
    }
}

/// Whether every point of a cell round `(x, z)` is within the reach of `solid`: its centre lies
/// within `inner` (the reach less the cell's half diagonal). Only a quick reject: false is safe,
/// as for an outline, whose reach runs along the line from its centre and not square to its edge.
fn deep(solid: &Shape, inner: Fixed, x: i64, z: i64) -> bool {
    inner > Fixed::ZERO && matches!(solid, Shape::Solid(_)) && Spec::covers(solid, inner, x, z)
}

/// Of the points of cell `(i, j)` tried, clear of `solids` (those near the cell, each with its
/// reach), of the hazards `shut` and of a limit that shuts craft in, the one nearest their middle,
/// in Fixed bits: the middle of the strip through the cell.
fn clear_point(spec: &Spec, (i, j): (i64, i64), solids: &[(&Shape, Fixed)], shut: &[&Hazard]) -> Option<(i64, i64)> {
    let n = ((spec.cell + PITCH - 1) / PITCH).max(1);
    let (cx, cz) = spec.centre_bits(i, j);
    let width = spec.cell << super::FRAC;
    let at = |c: i64, s: i64| c - width / 2 + width / (2 * n) * (2 * s + 1);
    let mut clear = Vec::new();
    for t in 0..n {
        for s in 0..n {
            let p = (at(cx, s), at(cz, t));
            if solids.iter().all(|(solid, r)| !Spec::covers(solid, *r, p.0, p.1)) && base(spec, p) != BLOCKED && !shut.iter().any(|h| inside(h, p)) {
                clear.push(p);
            }
        }
    }
    let count = i128::try_from(clear.len()).ok().filter(|&c| c > 0)?;
    let mean = |f: fn(&(i64, i64)) -> i64| clear.iter().map(|p| i128::from(f(p))).sum::<i128>() / count;
    let (mx, mz) = (mean(|p| p.0), mean(|p| p.1));
    clear.into_iter().min_by_key(|&(x, z)| ((i128::from(x) - mx).pow(2) + (i128::from(z) - mz).pow(2), z, x))
}

/// The cost at a point apart from the solids and the hazards.
fn base(spec: &Spec, (x, z): (i64, i64)) -> u32 {
    let outside = |a: &Area| x < a.min.0.to_bits() || x > a.max.0.to_bits() || z < a.min.1.to_bits() || z > a.max.1.to_bits();
    spec.area.as_ref().filter(|a| outside(a)).map_or(spec.default_cost, |a| a.outside)
}

fn inside(h: &Hazard, (x, z): (i64, i64)) -> bool {
    let d2 = distance2(x, z, &h.shape);
    match h.shape {
        Solid::Sphere { radius, .. } => d2 < i128::from(radius.to_bits()).pow(2),
        Solid::Box { .. } => d2 == 0,
    }
}

/// The cost at a point apart from the solids, as [`Grid::build`] gives a cell by its centre.
fn terrain(spec: &Spec, p: (i64, i64)) -> u32 {
    let base = base(spec, p);
    let hazard = spec.hazards.iter().filter(|h| inside(h, p)).map(|h| h.cost).reduce(|c, d| if c == BLOCKED || d == BLOCKED { BLOCKED } else { c.max(d) });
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
    use super::super::Hazards;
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
            let open = plain.opened(&plain.spec, None).unwrap_or_else(|| panic!("nothing opened at {x}"));
            assert!(joined(&open), "the strip at {x} is not joined");
            let mut field = open.field(open.cell_of(to), open.cell_of(from));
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
            let open = plain.opened(&plain.spec, None);
            let g = open.as_ref().unwrap_or(&plain);
            assert_ne!(g.component(g.cell_of(v(525, 125))), g.component(g.cell_of(v(525, 875))), "opened at {x}");
        }
    }

    /// The openings by their definition, every cell, point and move against every solid, and the
    /// components by a flood along the moves.
    fn by_definition(plain: &Grid) -> (Vec<Opening>, Vec<u32>, Vec<u32>) {
        let spec = &plain.spec;
        let cell = Fixed::from_int(spec.cell as i32);
        let (rim, mouth) = (cell * Fixed::from_int(3) / Fixed::from_int(4), cell * Fixed::from_int(2));
        let all: Vec<(&Shape, Fixed)> = spec.solids.iter().map(|s| (s, spec.reach(s))).collect();
        let hazards: Vec<&Hazard> = spec.hazards.iter().collect();
        let mut openings = Vec::new();
        for k in (0..plain.len() as u32).filter(|&k| !plain.passable(k)) {
            let (x, z) = spec.centre_bits(plain.coords(k).0, plain.coords(k).1);
            let close = all.iter().filter(|(s, r)| Spec::covers(s, *r + mouth, x, z)).count();
            if close < 2 || all.iter().any(|(s, r)| deep(s, *r - rim, x, z)) {
                continue;
            }
            let shut: Vec<&Hazard> = hazards.iter().copied().filter(|h| h.cost == BLOCKED).collect();
            openings.extend(clear_point(spec, plain.coords(k), &all, &shut).map(|point| Opening { cell: k, point, links: 0 }));
        }
        let point = |k: u32| {
            let (x, z) = openings.iter().find(|o| o.cell == k).map_or_else(|| spec.centre_bits(plain.coords(k).0, plain.coords(k).1), |o| o.point);
            Vec3 { x: Fixed::from_bits(x), y: Fixed::ZERO, z: Fixed::from_bits(z) }
        };
        let open = |k: u32| plain.passable(k) || openings.iter().any(|o| o.cell == k && terrain(spec, o.point) != BLOCKED);
        let step = |k: u32, d: usize| {
            let (i, j) = (plain.coords(k).0 + MOVES[d].0, plain.coords(k).1 + MOVES[d].1);
            (i >= 0 && j >= 0 && i < i64::from(spec.width) && j < i64::from(spec.height)).then(|| plain.index((i, j)))
        };
        let flown = |a: u32, b: u32| spec.leg_keeps_clear(point(a), point(b)) && spec.leg_keeps_clear(point(b), point(a));
        let links: Vec<u8> = openings.iter().map(|o| (0..8).filter(|&d| step(o.cell, d).is_some_and(|m| open(m) && flown(o.cell, m))).map(|d| 1 << d).sum()).collect();
        openings.iter_mut().zip(links).for_each(|(o, links)| o.links = links);
        let opening = |k: u32| openings.iter().find(|o| o.cell == k);
        let joined = |k: u32, d: usize, m: u32| match (opening(k), opening(m)) {
            (Some(o), _) => o.links & (1 << d) != 0,
            (_, Some(o)) => o.links & (1 << back(d)) != 0,
            _ => plain.linked(k, plain.coords(k), d, m),
        };
        let (mut component, mut sizes) = (vec![NO_COMPONENT; plain.len()], Vec::new());
        for start in 0..plain.len() as u32 {
            if !(plain.passable(start) || opening(start).is_some()) || component[start as usize] != NO_COMPONENT {
                continue;
            }
            component[start as usize] = sizes.len() as u32;
            let mut open = vec![start];
            let mut size = 0;
            while let Some(k) = open.pop() {
                size += 1;
                for d in 0..8 {
                    let Some(m) = step(k, d).filter(|&m| plain.passable(m) || opening(m).is_some()) else { continue };
                    if component[m as usize] == NO_COMPONENT && joined(k, d, m) {
                        component[m as usize] = sizes.len() as u32;
                        open.push(m);
                    }
                }
            }
            sizes.push(size);
        }
        (openings, component, sizes)
    }

    /// Whatever the search leaves out as too far away changes nothing: solids of every shape,
    /// two at one place, crowded and overlapping, nebulae and limits that shut craft in, two cell widths.
    #[test]
    fn the_opened_grid_is_the_one_its_definition_gives() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut below = |n: i32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as i32 % n
        };
        let mut found = 0;
        for round in 0..60 {
            let cell = [50, 100][round % 2];
            let side = 24 * cell as i32;
            let mut solids = Vec::new();
            for _ in 0..8 + below(22) {
                let centre = v(below(side), below(side));
                let r = Fixed::from_int(20 + below(3 * cell as i32));
                // A station is in the list twice, by its footprint and its outline.
                if below(3) == 0 {
                    solids.push(Shape::Solid(Solid::Sphere { centre, radius: r / Fixed::from_int(2) }));
                }
                solids.push(match below(3) {
                    0 => Shape::Solid(Solid::Sphere { centre, radius: r }),
                    1 => Shape::Solid(Solid::Box { min: centre, max: Vec3 { x: centre.x + r, y: Fixed::ZERO, z: centre.z + Fixed::from_int(20 + below(200)) } }),
                    _ => Shape::Ellipse(crate::spatial::Ellipse { centre, radii: (r, Fixed::from_int(20 + below(200))), heading: [(Fixed::ZERO, Fixed::ONE), (Fixed::from_int(3) / Fixed::from_int(5), Fixed::from_int(4) / Fixed::from_int(5))][below(2) as usize] }),
                });
            }
            let hazard = |centre, radius, cost| Hazard { shape: Solid::Sphere { centre, radius: Fixed::from_int(radius) }, cost };
            let own = vec![hazard(v(below(side), below(side)), 100 + below(300), BLOCKED), hazard(v(below(side), below(side)), 100 + below(300), 900)];
            let edge = |low: bool| Fixed::from_int(if low { cell as i32 + 7 } else { side - cell as i32 - 7 });
            let plain = Grid::build(Spec {
                origin: (0, 0),
                cell,
                width: 24,
                height: 24,
                default_cost: 100,
                body: Fixed::from_int(10 + below(60)),
                solids,
                hazards: Hazards { shared: Default::default(), own },
                area: (round % 3 == 0).then(|| Area { min: (edge(true), edge(true)), max: (edge(false), edge(false)), outside: [BLOCKED, 500][round % 2] }),
            });
            let mut answers: Vec<(Spec, Option<Grid>)> = Vec::new();
            // Then as solids move, go and come, with the answer before to build on; at last with
            // the oldest one, when a solid also jumped across the grid.
            let mut plain = plain;
            for step in 0..5 {
                let (openings, component, sizes) = by_definition(&plain);
                found += openings.len();
                let before = if step < 4 { answers.last() } else { answers.first() };
                let before = before.map(|(spec, open)| (spec, open.as_ref()));
                let open = plain.opened(&plain.spec, before);
                match &open {
                    None => assert!(openings.is_empty(), "round {round}, step {step}: openings missed"),
                    Some(open) => {
                        assert_eq!(open.openings, openings, "round {round}, step {step}");
                        assert_eq!((&open.component, &open.sizes), (&component, &sizes), "round {round}, step {step}");
                    }
                }
                let mut spec = plain.spec.clone();
                let at = below(spec.solids.len() as i32) as usize;
                let far = if step == 3 { side } else { 30 };
                let by = v(below(far) - far / 2, below(far) - far / 2);
                let shift = |p: Vec3| Vec3 { x: p.x + by.x, y: p.y, z: p.z + by.z };
                let moved = match spec.solids[at] {
                    Shape::Solid(Solid::Sphere { centre, radius }) => Shape::Solid(Solid::Sphere { centre: shift(centre), radius }),
                    Shape::Solid(Solid::Box { min, max }) => Shape::Solid(Solid::Box { min: shift(min), max: shift(max) }),
                    Shape::Ellipse(e) => Shape::Ellipse(crate::spatial::Ellipse { centre: shift(e.centre), ..e }),
                };
                match step {
                    0 | 3 => spec.solids[at] = moved,
                    1 => drop(spec.solids.remove(at)),
                    _ => spec.solids.insert(at, moved),
                }
                answers.push((std::mem::replace(&mut plain, Grid::build(spec)).spec.clone(), open));
            }
        }
        assert!(found > 500, "too few openings to compare ({found})");
    }
}
