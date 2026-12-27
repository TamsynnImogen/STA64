//! The navigation grid and the searches over it (SIM-23).
//!
//! All arithmetic is integer: positions are [`Fixed`] bits (32.32), squared
//! distances are compared in `i128`, path costs are saturating `u64`.
//! Searches visit cells by `(cost, index)`, so ties always break toward the
//! lower index and every target computes the same field.

mod openings;

use std::sync::Arc;

use sta_core::{Fixed, Vec3};

use crate::spatial::{Shape, Solid};

/// A cell cost meaning "cannot enter".
pub(crate) const BLOCKED: u32 = 0;
/// A cell that is in no component (blocked).
const NO_COMPONENT: u32 = u32::MAX;
/// Unreached in a field.
const FAR: u64 = u64::MAX;
/// Step weights: orthogonal and diagonal (10 and 14 for 1 and about sqrt 2).
pub(crate) const ORTHOGONAL: u64 = 10;
const DIAGONAL: u64 = 14;
/// The eight moves, in the fixed order every search uses.
const MOVES: [(i64, i64, bool); 8] = [
    (1, 0, false),
    (-1, 0, false),
    (0, 1, false),
    (0, -1, false),
    (1, 1, true),
    (1, -1, true),
    (-1, 1, true),
    (-1, -1, true),
];

const FRAC: u32 = 32;

/// Whole world units at or below `v` (floor).
pub(crate) fn floor_units(v: Fixed) -> i64 {
    v.to_bits() >> FRAC
}

/// Whole world units at or above `v` (ceiling).
pub(crate) fn ceil_units(v: Fixed) -> i64 {
    (-((-(v.to_bits() as i128)) >> FRAC)) as i64
}

/// A region with a path cost: a nebula, as planned round (its radius times
/// the safety coefficient).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hazard {
    pub shape: Solid,
    /// The cost of a cell inside, [`BLOCKED`] if impassable.
    pub cost: u32,
}

/// A grid's hazards: the map's nebulae, one list shared by every unit's spec (built once per
/// [`NebulaPlan`](super::nebulae::NebulaPlan)), then the unit's own (the warp layer's fields).
/// Equal when both parts hold the same hazards in the same order; the shared part is compared
/// by address first, which is what spares the cache a compare of every nebula per unit.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hazards {
    pub shared: Arc<[Hazard]>,
    pub own: Vec<Hazard>,
}

impl Hazards {
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Hazard> {
        self.shared.iter().chain(&self.own)
    }
}

impl PartialEq for Hazards {
    fn eq(&self, other: &Self) -> bool {
        (Arc::ptr_eq(&self.shared, &other.shared) || self.shared == other.shared) && self.own == other.own
    }
}

/// Where a unit may be: a rectangle (XZ) and what lies outside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub min: (Fixed, Fixed),
    pub max: (Fixed, Fixed),
    /// The cost outside, [`BLOCKED`] for a confined unit.
    pub outside: u32,
}

/// Everything a grid is built from. Two equal specs build equal grids, which
/// is what lets the cache reuse one without changing any result.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spec {
    /// World units of the lower corner (X, Z).
    pub origin: (i64, i64),
    /// Cell width, world units.
    pub cell: i64,
    pub width: u32,
    pub height: u32,
    /// Open space.
    pub default_cost: u32,
    /// The craft's body radius.
    pub body: Fixed,
    pub solids: Vec<Shape>,
    pub hazards: Hazards,
    pub area: Option<Area>,
}

#[derive(Debug)]
pub(crate) struct Grid {
    pub spec: Spec,
    /// What each cell costs before the solids block theirs ([`Spec::open_costs`]): one list for
    /// all the grids that differ only in the body radius or the solids.
    open: Arc<[u32]>,
    /// Per cell, row-major (`z * width + x`).
    cost: Vec<u32>,
    component: Vec<u32>,
    /// Cells per component.
    sizes: Vec<u32>,
    /// The blocked cells opened at a clear point off their centre, ascending; empty on a plain
    /// grid ([`Grid::opened`]).
    openings: Vec<openings::Opening>,
    /// Per cell its place in `openings`, or [`NO_OPENING`](openings::NO_OPENING); empty on a plain
    /// grid.
    opening_at: Vec<u32>,
}

fn sq(v: i128) -> i128 {
    v * v
}

/// Squared distance (in squared Fixed bits) from `(x, z)` to `shape`; zero
/// inside a box, from the centre for a sphere.
fn distance2(x: i64, z: i64, shape: &Solid) -> i128 {
    match *shape {
        Solid::Sphere { centre, .. } => {
            sq(x as i128 - centre.x.to_bits() as i128) + sq(z as i128 - centre.z.to_bits() as i128)
        }
        Solid::Box { min, max } => {
            let axis = |v: i64, lo: Fixed, hi: Fixed| -> i128 {
                if v < lo.to_bits() {
                    lo.to_bits() as i128 - v as i128
                } else if v > hi.to_bits() {
                    v as i128 - hi.to_bits() as i128
                } else {
                    0
                }
            };
            sq(axis(x, min.x, max.x)) + sq(axis(z, min.z, max.z))
        }
    }
}

/// The XZ extent of `shape` grown by `grow`, in Fixed bits.
fn extent(shape: &Solid, grow: Fixed) -> (i64, i64, i64, i64) {
    let g = grow.to_bits();
    match *shape {
        Solid::Sphere { centre, .. } => (
            centre.x.to_bits().saturating_sub(g),
            centre.z.to_bits().saturating_sub(g),
            centre.x.to_bits().saturating_add(g),
            centre.z.to_bits().saturating_add(g),
        ),
        Solid::Box { min, max } => (
            min.x.to_bits().saturating_sub(g),
            min.z.to_bits().saturating_sub(g),
            max.x.to_bits().saturating_add(g),
            max.z.to_bits().saturating_add(g),
        ),
    }
}

/// The XZ extent of `shape` grown by its reach `grow`, in Fixed bits: an ellipse by its
/// bounding circle.
fn shape_extent(shape: &Shape, grow: Fixed) -> (i64, i64, i64, i64) {
    match shape {
        Shape::Solid(s) => extent(s, grow),
        Shape::Ellipse(e) => extent(&Solid::Sphere { centre: e.centre, radius: e.bounding_radius() }, e.bounding_radius() + grow),
    }
}

/// Points of a leg out of a solid that [`Spec::leg_leads_out`] looks at; a leg is a few cells long.
const LEG_POINTS: i32 = 8;

/// A block of cells: the first and last column, then the first and last row; none where a last
/// one is below its first.
type Cells = (i64, i64, i64, i64);

/// The solids of `old` that are not in `new` and those of `new` that are not in `old`. Side by
/// side: a solid that moved keeps its place in the list. Where one is gone or new, more than that
/// one may count as changed, which costs time only.
fn changed<'a>(old: &'a [Shape], new: &'a [Shape]) -> (Vec<&'a Shape>, Vec<&'a Shape>) {
    let (mut gone, mut come) = (Vec::new(), Vec::new());
    let (mut a, mut b) = (old, new);
    while a.first().or(b.first()).is_some() {
        if a.first() == b.first() {
            (a, b) = (&a[1..], &b[1..]);
            continue;
        }
        let (left, right) = (a.len(), b.len());
        if left >= right {
            gone.push(&a[0]);
            a = &a[1..];
        }
        if right >= left {
            come.push(&b[0]);
            b = &b[1..];
        }
    }
    (gone, come)
}

impl Spec {
    /// The body and SIM-21's contact margin ([`crate::avoid::clearance_margin`]): how far
    /// beyond a solid a craft's centre must stay.
    pub(crate) fn clearance(&self) -> Fixed {
        self.body + crate::avoid::clearance_margin()
    }

    /// How far round `solid` a cell centre is blocked: the solid's radius
    /// plus the clearance for a sphere, the clearance from the faces for a
    /// box, and for an ellipse the clearance beyond its outline along the line from its centre.
    pub(crate) fn reach(&self, solid: &Shape) -> Fixed {
        match *solid {
            Shape::Solid(Solid::Sphere { radius, .. }) => radius + self.clearance(),
            Shape::Solid(Solid::Box { .. }) | Shape::Ellipse(_) => self.clearance(),
        }
    }

    /// Whether the cell centre at Fixed bits `(x, z)` is blocked by `solid` (reach `r`).
    fn covers(solid: &Shape, r: Fixed, x: i64, z: i64) -> bool {
        match solid {
            Shape::Solid(s) => distance2(x, z, s) < sq(r.to_bits() as i128),
            // The contact region collision, the leg tests and the goal push share
            // ([`crate::spatial::clear_of_ellipse`]), not the outline grown on both axes.
            Shape::Ellipse(e) => !crate::spatial::clear_of_ellipse(Vec3 { x: Fixed::from_bits(x), y: Fixed::ZERO, z: Fixed::from_bits(z) }, r, e),
        }
    }

    /// The cells `solid` may block.
    fn cells_of(&self, solid: &Shape) -> Cells {
        let (x0, z0, x1, z1) = shape_extent(solid, self.reach(solid));
        let ((i0, i1), (j0, j1)) = (self.range(x0, x1, self.origin.0, self.width), self.range(z0, z1, self.origin.1, self.height));
        (i0, i1, j0, j1)
    }

    /// Block those of the cells `within` that `solid` covers.
    fn block(&self, cost: &mut [u32], solid: &Shape, within: Cells) {
        let r = self.reach(solid);
        let (i0, i1, j0, j1) = within;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let (x, z) = self.centre_bits(i, j);
                if Spec::covers(solid, r, x, z) {
                    cost[(j * i64::from(self.width) + i) as usize] = BLOCKED;
                }
            }
        }
    }

    /// Whether the leg `a` to `b` keeps the clearance from every solid it starts clear of:
    /// the exact test string pulling adds to the per-cell one, which lets a leg cut the
    /// corner of a passable cell up to half its diagonal inside a solid's reach.
    pub(crate) fn leg_keeps_clear(&self, a: Vec3, b: Vec3) -> bool {
        use crate::boundary::contact::{keeps_clear, leg_keeps_clear};
        let clearance = self.clearance();
        let (lo_x, hi_x) = (a.x.to_bits().min(b.x.to_bits()), a.x.to_bits().max(b.x.to_bits()));
        let (lo_z, hi_z) = (a.z.to_bits().min(b.z.to_bits()), a.z.to_bits().max(b.z.to_bits()));
        self.solids.iter().all(|s| {
            let (x0, z0, x1, z1) = shape_extent(s, self.reach(s));
            hi_x < x0 || lo_x > x1 || hi_z < z0 || lo_z > z1
                || !keeps_clear(a, s, clearance)
                || leg_keeps_clear(a, b, s, clearance)
        })
    }

    /// The body less a slack, for a craft that merely touches a solid.
    fn touching(&self) -> Fixed {
        (self.body - Fixed::from_int(2)).max(Fixed::ZERO)
    }

    /// Whether a craft at `a` gets to `b` in a straight line without pressing into a solid:
    /// the body alone counts, less a slack for one that touches the solid it stands at.
    fn leg_passes(&self, a: Vec3, b: Vec3) -> bool {
        use crate::boundary::contact::{keeps_clear, leg_keeps_clear};
        let body = self.touching();
        let (lo_x, hi_x) = (a.x.to_bits().min(b.x.to_bits()), a.x.to_bits().max(b.x.to_bits()));
        let (lo_z, hi_z) = (a.z.to_bits().min(b.z.to_bits()), a.z.to_bits().max(b.z.to_bits()));
        self.solids.iter().all(|s| {
            // The exact test is for the few solids next to the leg.
            let (x0, z0, x1, z1) = shape_extent(s, self.reach(s));
            hi_x < x0 || lo_x > x1 || hi_z < z0 || lo_z > z1 || !keeps_clear(a, s, body) || leg_keeps_clear(a, b, s, body)
        })
    }

    /// Whether the leg `a` to `b` leads a craft that overlaps solids at `a` no further into any of them, by a unit at
    /// most: [`Spec::leg_passes`] does not count those.
    fn leg_leads_out(&self, a: Vec3, b: Vec3) -> bool {
        self.solids.iter().all(|s| {
            // Points along the leg, not the start alone: the region round a shield outline is not quite convex.
            let depth = |t: i32| {
                let on = |a: Fixed, b: Fixed| a + (b - a) * Fixed::from_int(t) / Fixed::from_int(LEG_POINTS);
                let (x, z) = crate::spatial::push_from_shape(Vec3 { x: on(a.x, b.x), y: a.y, z: on(a.z, b.z) }, self.body, s);
                (x * x + z * z).sqrt()
            };
            crate::boundary::contact::keeps_clear(a, s, self.touching()) || {
                let start = depth(0) + Fixed::ONE;
                (1..=LEG_POINTS).all(|t| depth(t) <= start)
            }
        })
    }

    /// The hazard shape's own reach: its radius (spheres) or zero (boxes).
    fn hazard_reach(h: &Hazard) -> Fixed {
        match h.shape {
            Solid::Sphere { radius, .. } => radius,
            Solid::Box { .. } => Fixed::ZERO,
        }
    }

    /// Fixed bits of the centre of cell `(i, j)`.
    pub(crate) fn centre_bits(&self, i: i64, j: i64) -> (i64, i64) {
        let half = |o: i64, k: i64| ((o + k * self.cell) << FRAC) + (self.cell << (FRAC - 1));
        (half(self.origin.0, i), half(self.origin.1, j))
    }

    /// The cell holding Fixed bits `(x, z)`, clamped into the grid.
    pub(crate) fn cell_of_bits(&self, x: i64, z: i64) -> (i64, i64) {
        let one = |v: i64, o: i64, n: u32| {
            ((v >> FRAC) - o)
                .div_euclid(self.cell)
                .clamp(0, n as i64 - 1)
        };
        (
            one(x, self.origin.0, self.width),
            one(z, self.origin.1, self.height),
        )
    }

    /// Cell range (inclusive) covering Fixed-bit extents.
    fn range(&self, lo: i64, hi: i64, o: i64, n: u32) -> (i64, i64) {
        let a = ((lo >> FRAC) - o).div_euclid(self.cell).max(0);
        let b = ((hi >> FRAC) - o + 1)
            .div_euclid(self.cell)
            .min(n as i64 - 1);
        (a, b)
    }

    /// No open cell costs less: every cost is one of these, or the dearest of several.
    fn cheapest(&self) -> u32 {
        let outside = self.area.map(|a| a.outside);
        let hazards = self.hazards.iter().map(|h| h.cost);
        outside.into_iter().chain(hazards).filter(|&c| c != BLOCKED).fold(self.default_cost, u32::min)
    }

    /// What each cell costs before the solids block theirs: open space, off the map and in the
    /// hazards. The same for every body radius.
    fn open_costs(&self) -> Arc<[u32]> {
        let (w, h) = (self.width as i64, self.height as i64);
        let n = (w * h) as usize;
        let mut base = vec![self.default_cost; n];
        if let Some(area) = self.area {
            let (lx, lz, hx, hz) = (
                area.min.0.to_bits(),
                area.min.1.to_bits(),
                area.max.0.to_bits(),
                area.max.1.to_bits(),
            );
            // Every in-bounds row has the same horizontal limits. Compute its costs once.
            let row: Vec<_> = (0..w).map(|i| {
                let x = self.centre_bits(i, 0).0;
                if x < lx || x > hx { area.outside } else { self.default_cost }
            }).collect();
            for (j, cells) in base.chunks_exact_mut(w as usize).enumerate() {
                let z = self.centre_bits(0, j as i64).1;
                if z < lz || z > hz {
                    cells.fill(area.outside);
                } else {
                    cells.copy_from_slice(&row);
                }
            }
        }
        // Only the first hazard may lower the default cost. Remember even an equal-cost
        // first hit so a cheaper overlapping hazard cannot replace it.
        if self.hazards.shared.is_empty() && self.hazards.own.is_empty() {
            return base.into();
        }
        let mut covered = vec![false; n];
        for hz in self.hazards.iter() {
            let r = Spec::hazard_reach(hz);
            let (x0, z0, x1, z1) = extent(&hz.shape, r);
            let (i0, i1) = self.range(x0, x1, self.origin.0, self.width);
            let (j0, j1) = self.range(z0, z1, self.origin.1, self.height);
            let r2 = sq(r.to_bits() as i128);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let (x, z) = self.centre_bits(i, j);
                    let d2 = distance2(x, z, &hz.shape);
                    let inside = match hz.shape {
                        Solid::Sphere { .. } => d2 < r2,
                        Solid::Box { .. } => d2 == 0,
                    };
                    if inside {
                        let k = (j * w + i) as usize;
                        base[k] = match (base[k], hz.cost) {
                            (BLOCKED, _) | (_, BLOCKED) => BLOCKED,
                            (c, d) if !covered[k] && c == self.default_cost => d,
                            (c, d) => c.max(d),
                        };
                        covered[k] = true;
                    }
                }
            }
        }
        base.into()
    }

    /// Whether `other` differs at most in where the solids are.
    pub(crate) fn same_but_solids(&self, other: &Spec) -> bool {
        self.body == other.body && self.same_open_costs(other)
    }

    /// Whether `other` has the same [`Spec::open_costs`]: everything but the body and the solids.
    fn same_open_costs(&self, other: &Spec) -> bool {
        // Every field by name: a new one has to be judged here.
        let Spec { origin, cell, width, height, default_cost, body: _, solids: _, hazards, area } = self;
        (*origin, *cell, *width, *height, *default_cost) == (other.origin, other.cell, other.width, other.height, other.default_cost)
            && *area == other.area
            && *hazards == other.hazards
    }
}

impl Grid {
    #[cfg(test)]
    pub(crate) fn build(spec: Spec) -> Grid {
        Grid::build_beside(spec, [])
    }

    /// The grid of `spec`. From `others` it takes the open costs where one has the same, and the
    /// cells away from changed solids where one has the same body too. That saves work and changes
    /// nothing.
    pub(crate) fn build_beside<'a>(spec: Spec, others: impl IntoIterator<Item = &'a Grid>) -> Grid {
        let mut open = None;
        let mut moved = None;
        for o in others {
            if o.spec.same_open_costs(&spec) {
                open.get_or_insert_with(|| o.open.clone());
                if o.spec.body == spec.body {
                    moved = o.costs_with(&spec);
                }
            }
            if moved.is_some() {
                break;
            }
        }
        let open = open.unwrap_or_else(|| spec.open_costs());
        let cost = moved.unwrap_or_else(|| {
            let mut cost = open.to_vec();
            for s in &spec.solids {
                spec.block(&mut cost, s, spec.cells_of(s));
            }
            cost
        });
        let mut grid = Grid {
            spec,
            component: vec![NO_COMPONENT; cost.len()],
            open,
            cost,
            sizes: Vec::new(),
            openings: Vec::new(),
            opening_at: Vec::new(),
        };
        grid.label();
        grid
    }

    /// The cell costs of `spec`, which differs from this grid's own at most in the solids: only the
    /// cells round those that moved, went or came are worked out again. `None` where so many did
    /// that all may as well be.
    fn costs_with(&self, spec: &Spec) -> Option<Vec<u32>> {
        debug_assert!(self.openings.is_empty());
        let (gone, come) = changed(&self.spec.solids, &spec.solids);
        if 4 * (gone.len() + come.len()) > spec.solids.len() {
            return None;
        }
        let mut cost = self.cost.clone();
        // As if no solid were near where one is gone, then the solids there are.
        let gone: Vec<Cells> = gone.into_iter().map(|s| self.spec.cells_of(s)).collect();
        for (i0, i1, j0, j1) in &gone {
            for j in *j0..=*j1 {
                for i in *i0..=*i1 {
                    let k = self.index((i, j)) as usize;
                    cost[k] = self.open[k];
                }
            }
        }
        for s in &spec.solids {
            let (i0, i1, j0, j1) = spec.cells_of(s);
            for g in &gone {
                spec.block(&mut cost, s, (i0.max(g.0), i1.min(g.1), j0.max(g.2), j1.min(g.3)));
            }
        }
        for s in come {
            spec.block(&mut cost, s, spec.cells_of(s));
        }
        Some(cost)
    }

    /// Whether this grid is the one `spec` would build, found without building it: `spec` is
    /// this grid's own spec but for solids that moved, and every moved solid blocks the same
    /// cells where it is now as where it was. The cell costs are the base costs with the solids'
    /// cells blocked, so the same union of blocked cells is the same grid.
    pub(crate) fn matches_moved_solids(&self, spec: &Spec) -> bool {
        let old = &self.spec;
        if (old.origin, old.cell, old.width, old.height, old.default_cost, old.body) != (spec.origin, spec.cell, spec.width, spec.height, spec.default_cost, spec.body)
            || old.hazards != spec.hazards
            || old.area != spec.area
            || old.solids.len() != spec.solids.len()
        {
            return false;
        }
        for (a, b) in old.solids.iter().zip(&spec.solids) {
            if a == b {
                continue;
            }
            let (ra, rb) = (spec.reach(a), spec.reach(b));
            let (ea, eb) = (shape_extent(a, ra), shape_extent(b, rb));
            let (x0, z0, x1, z1) = (ea.0.min(eb.0), ea.1.min(eb.1), ea.2.max(eb.2), ea.3.max(eb.3));
            let (i0, i1) = spec.range(x0, x1, spec.origin.0, spec.width);
            let (j0, j1) = spec.range(z0, z1, spec.origin.1, spec.height);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let (x, z) = spec.centre_bits(i, j);
                    if Spec::covers(a, ra, x, z) != Spec::covers(b, rb, x, z) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Whether `other` answers every query exactly as `self` does: the same frame
    /// and cell costs. Nothing reads this grid's solids or hazards once the costs are
    /// built (components, sizes and fields follow from the costs), so two grids
    /// that match here are interchangeable, whatever shapes made them.
    pub(crate) fn same_cells(&self, other: &Grid) -> bool {
        let (a, b) = (&self.spec, &other.spec);
        (a.origin, a.cell, a.width, a.height, a.default_cost) == (b.origin, b.cell, b.width, b.height, b.default_cost) && self.cost == other.cost
    }

    pub(crate) fn len(&self) -> usize {
        self.cost.len()
    }

    pub(crate) fn index(&self, (i, j): (i64, i64)) -> u32 {
        (j * self.spec.width as i64 + i) as u32
    }

    pub(crate) fn coords(&self, k: u32) -> (i64, i64) {
        let w = self.spec.width as i64;
        (k as i64 % w, k as i64 / w)
    }

    pub(crate) fn cost(&self, k: u32) -> u32 {
        self.cost[k as usize]
    }

    pub(crate) fn passable(&self, k: u32) -> bool {
        self.cost[k as usize] != BLOCKED
    }

    pub(crate) fn component(&self, k: u32) -> Option<u32> {
        Some(self.component[k as usize]).filter(|&c| c != NO_COMPONENT)
    }

    /// Cells in component `c`.
    pub(crate) fn size(&self, c: u32) -> u32 {
        self.sizes[c as usize]
    }

    /// Whether no region has more cells than `c`.
    pub(crate) fn is_largest(&self, c: u32) -> bool {
        self.sizes.iter().all(|&size| size <= self.size(c))
    }

    /// The cost of entering `k`: a blocked cell (only ever a search's own
    /// goal) costs open space.
    fn enter(&self, k: u32) -> u64 {
        match self.cost(k) {
            BLOCKED => self.spec.default_cost as u64,
            c => c as u64,
        }
    }

    /// The point that stands for cell `k`, at height `y`: its centre, or an opened cell's point.
    pub(crate) fn centre(&self, k: u32, y: Fixed) -> Vec3 {
        let (i, j) = self.coords(k);
        let (x, z) = self.opening(k).map_or_else(|| self.spec.centre_bits(i, j), |o| o.point);
        Vec3 {
            x: Fixed::from_bits(x),
            y,
            z: Fixed::from_bits(z),
        }
    }

    pub(crate) fn cell_of(&self, p: Vec3) -> u32 {
        self.index(self.spec.cell_of_bits(p.x.to_bits(), p.z.to_bits()))
    }

    /// The moves out of `k` that land in the grid, with their weights ([`Grid::linked`]).
    fn moves(&self, k: u32) -> impl Iterator<Item = (u32, u64)> + '_ {
        let (i, j) = self.coords(k);
        let (w, h) = (self.spec.width as i64, self.spec.height as i64);
        MOVES.iter().enumerate().filter_map(move |(d, &(di, dj, diagonal))| {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a >= w || b >= h {
                return None;
            }
            let m = self.index((a, b));
            if !self.linked(k, (i, j), d, m) {
                return None;
            }
            Some((
                m,
                if diagonal { DIAGONAL } else { ORTHOGONAL },
            ))
        })
    }

    /// Connected components of passable cells, numbered in index order. A diagonal move needs
    /// both cells beside it passable, so cells are connected through their sides: a run of
    /// passable cells in a row joins the runs it touches in the row before.
    fn label(&mut self) {
        /// The first run of the component `r` is in.
        fn first(of: &mut [u32], mut r: u32) -> u32 {
            while of[r as usize] != r {
                of[r as usize] = of[of[r as usize] as usize];
                r = of[r as usize];
            }
            r
        }
        let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
        let mut of: Vec<u32> = Vec::new();
        let mut above = 0..0;
        for (j, row) in self.cost.chunks(self.spec.width as usize).enumerate() {
            let at = j * self.spec.width as usize;
            let begin = runs.len();
            let mut i = 0;
            while i < row.len() {
                let len = row[i..].iter().take_while(|&&c| c != BLOCKED).count();
                if len > 0 {
                    of.push(runs.len() as u32);
                    runs.push(at + i..at + i + len);
                }
                i += len + 1;
            }
            // Both rows' runs ascend, so one walk along the two finds every pair that touches.
            let (mut a, mut b) = (above.start, begin);
            while a < above.end && b < runs.len() {
                let (up, down) = (&runs[a], &runs[b]);
                let up = up.start + row.len()..up.end + row.len();
                if up.start < down.end && down.start < up.end {
                    let (x, y) = (first(&mut of, a as u32), first(&mut of, b as u32));
                    of[x.max(y) as usize] = x.min(y);
                }
                if up.end <= down.end { a += 1 } else { b += 1 }
            }
            above = begin..runs.len();
        }
        let mut label = vec![NO_COMPONENT; runs.len()];
        for (r, run) in runs.iter().enumerate() {
            let f = first(&mut of, r as u32) as usize;
            if label[f] == NO_COMPONENT {
                label[f] = self.sizes.len() as u32;
                self.sizes.push(0);
            }
            self.sizes[label[f] as usize] += run.len() as u32;
            self.component[run.clone()].fill(label[f]);
        }
    }

    /// The passable cell nearest `p`: its own, else the nearest within three
    /// cells (distance to `p`, then index), one the craft gets to without pressing
    /// into a solid it stands at before any other. `None`: walled in. `spec` is the spec
    /// asked for: a cached grid may hold where creeping solids were.
    pub(crate) fn entry(&self, spec: &Spec, p: Vec3) -> Option<u32> {
        let own = self.cell_of(p);
        if self.passable(own) {
            return Some(own);
        }
        let near = self.near(p);
        let open = near.iter().find(|&&(_, k)| spec.leg_passes(p, self.centre(k, p.y)));
        open.or(near.first()).map(|&(_, k)| k)
    }

    /// The free cell a craft at `p` gets out to, `None` when it hangs between solids: [`Grid::entry`] without its last
    /// resort, and by a leg that leads no further into a solid the craft overlaps. Only for that question: a craft that
    /// merely touches both sides of a gap plans from [`Grid::entry`].
    pub(crate) fn open_entry(&self, spec: &Spec, p: Vec3) -> Option<u32> {
        let own = self.cell_of(p);
        if self.passable(own) {
            return Some(own);
        }
        let out = |c: Vec3| spec.leg_passes(p, c) && spec.leg_leads_out(p, c);
        self.near(p).into_iter().map(|(_, k)| k).find(|&k| out(self.centre(k, p.y)))
    }

    /// The passable cells within three cells of `p`, nearest first, then by index.
    fn near(&self, p: Vec3) -> Vec<(i128, u32)> {
        let (ci, cj) = self.spec.cell_of_bits(p.x.to_bits(), p.z.to_bits());
        let (w, h) = (self.spec.width as i64, self.spec.height as i64);
        let mut near: Vec<(i128, u32)> = Vec::new();
        for j in (cj - 3).max(0)..=(cj + 3).min(h - 1) {
            for i in (ci - 3).max(0)..=(ci + 3).min(w - 1) {
                let k = self.index((i, j));
                if !self.passable(k) {
                    continue;
                }
                let (x, z) = self.spec.centre_bits(i, j);
                let d2 =
                    sq(x as i128 - p.x.to_bits() as i128) + sq(z as i128 - p.z.to_bits() as i128);
                near.push((d2, k));
            }
        }
        near.sort_unstable();
        near
    }

    /// The cell of `component` nearest `t`: distance in half cells, then
    /// nearest the cell `from` (so of equally near cells the unit takes the
    /// one on its own side), then index.
    #[cfg(test)]
    pub(crate) fn nearest_in(&self, component: u32, t: Vec3, from: u32) -> Option<u32> {
        self.nearest_of(&self.nearest_band(component, t), from)
    }

    /// The cells of `component` in the band of half cells nearest `t`, ascending: those
    /// [`Grid::nearest_of`] picks from. They do not depend on the unit's cell, so one band
    /// serves every unit after the same target.
    pub(crate) fn nearest_band(&self, component: u32, t: Vec3) -> Vec<u32> {
        let half = (self.spec.cell / 2).max(1) as u128;
        let (w, h) = (self.spec.width as i64, self.spec.height as i64);
        // The band is `isqrt(d2 >> 64) / half`, which grows with `d2`: the nearest band is the
        // one of the least `d2`, and a cell lies in it exactly when its `d2 >> 64` is below the
        // square of the band's upper edge. One pass finds the least, a second takes the band.
        let units2 = |i: i64, j: i64| -> u128 {
            let (x, z) = self.spec.centre_bits(i, j);
            ((sq(x as i128 - t.x.to_bits() as i128) + sq(z as i128 - t.z.to_bits() as i128)) >> (2 * FRAC)) as u128
        };
        let mut least: Option<u128> = None;
        for j in 0..h {
            let row = (j * w) as usize;
            for i in 0..w {
                if self.component[row + i as usize] == component {
                    let d = units2(i, j);
                    if least.is_none_or(|l| d < l) {
                        least = Some(d);
                    }
                }
            }
        }
        let Some(least) = least else { return Vec::new() };
        let edge = (least.isqrt() / half + 1) * half;
        let edge2 = edge.checked_mul(edge);
        let mut band = Vec::new();
        for j in 0..h {
            let row = (j * w) as usize;
            for i in 0..w {
                if self.component[row + i as usize] == component && edge2.is_none_or(|e2| units2(i, j) < e2) {
                    band.push((row + i as usize) as u32);
                }
            }
        }
        band
    }

    /// The cell of `band` ([`Grid::nearest_band`]) nearest the cell `from`, then the lowest.
    pub(crate) fn nearest_of(&self, band: &[u32], from: u32) -> Option<u32> {
        let (fi, fj) = self.coords(from);
        band.iter()
            .map(|&k| {
                let (i, j) = self.coords(k);
                ((i - fi) * (i - fi) + (j - fj) * (j - fj), k)
            })
            .min()
            .map(|(_, k)| k)
    }

    /// Cost-to-go to `goal`, not yet searched: [`Field::settle`] searches from the goal as far as
    /// a cell needs, towards that cell first (A*). The goal itself may be blocked; nothing else
    /// blocked is entered.
    pub(crate) fn field(&self, goal: u32) -> Field {
        let mut dist = Costs(vec![0; self.len()]);
        dist.set(goal, 0);
        let mut heap = RadixHeap::default();
        heap.push(0, goal);
        Field { goal, start: goal, cheapest: u64::from(self.spec.cheapest()), dist, heap, done: false }
    }

    /// One search step: settle the next cell of `field` and relax its moves. False when the
    /// search is over (every cell the goal reaches has its least cost).
    fn search_step(&self, field: &mut Field) -> bool {
        let w = self.spec.width;
        let h = self.spec.height;
        loop {
            let Some((key, n)) = field.heap.pop() else { return false };
            if key > field.key(self, n) {
                continue;
            }
            let cost = field.dist.get(n);
            let enter = self.enter(n);
            let (i, j) = (n % w, n / w);
            let open = |a: u32, b: u32| self.passable(b * w + a);
            let plain = self.openings.is_empty();
            // A move m -> n is the reverse of n -> m here: the same cells
            // either way, so the corner rule reads the same.
            for (d, &(di, dj, diagonal)) in MOVES.iter().enumerate() {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a < 0 || b < 0 || a >= w as i64 || b >= h as i64 {
                    continue;
                }
                let (a, b) = (a as u32, b as u32);
                let m = b * w + a;
                if plain {
                    if diagonal && !(open(a, j) && open(i, b)) {
                        continue;
                    }
                } else if !self.linked(n, (i64::from(i), i64::from(j)), d, m) {
                    continue;
                }
                if !self.passable(m) {
                    continue;
                }
                let step = if diagonal { DIAGONAL } else { ORTHOGONAL };
                let nd = cost.saturating_add(step * enter).min(FAR - 1);
                if nd < field.dist.get(m) {
                    field.dist.set(m, nd);
                    field.heap.push(field.key(self, m), m);
                }
            }
            return true;
        }
    }

    /// The next cell from `k` toward the field's goal: the move with the
    /// least step plus remaining cost, first in move order on a tie.
    pub(crate) fn descend(&self, field: &Field, k: u32) -> Option<u32> {
        debug_assert!(field.settled(self, k));
        if k == field.goal || field.dist.get(k) == FAR {
            return None;
        }
        let mut best: Option<(u64, u32)> = None;
        for (m, w) in self.moves(k) {
            let rest = field.dist.get(m);
            if rest == FAR || (m != field.goal && !self.passable(m)) {
                continue;
            }
            let total = rest.saturating_add(w * self.enter(m));
            if best.is_none_or(|b| total < b.0) {
                best = Some((total, m));
            }
        }
        best.map(|(_, m)| m)
    }

    /// Follow every grid boundary crossed by a leg. The starting cell may
    /// be blocked so a ship can fly out of it.
    fn clear_leg(&self, a: Vec3, b: Vec3) -> bool {
        // Soft terrain alone has a single component covering the grid.
        if self.sizes.as_slice() == [self.len() as u32] {
            return true;
        }
        let (ax, az) = (a.x.to_bits(), a.z.to_bits());
        let (bx, bz) = (b.x.to_bits(), b.z.to_bits());
        let mut cell = self.spec.cell_of_bits(ax, az);
        let finish = self.spec.cell_of_bits(bx, bz);
        let (dx, dz) = (bx as i128 - ax as i128, bz as i128 - az as i128);
        let (step_x, step_z) = (dx.signum() as i64, dz.signum() as i64);
        let cell_width = (self.spec.cell as i128) << FRAC;
        let edge = |origin: i64, i: i64, step: i64| {
            ((origin as i128) << FRAC) + (i + i64::from(step > 0)) as i128 * cell_width
        };
        // Compare crossing times with a common denominator. Moving one cell
        // forward increments the numerator by a constant.
        let mut x_at = (edge(self.spec.origin.0, cell.0, step_x) - ax as i128).abs() * dz.abs();
        let mut z_at = (edge(self.spec.origin.1, cell.1, step_z) - az as i128).abs() * dx.abs();
        let (advance_x, advance_z) = (cell_width * dz.abs(), cell_width * dx.abs());
        while cell != finish {
            let x_crossing = if cell.0 == finish.0 { i128::MAX } else { x_at };
            let z_crossing = if cell.1 == finish.1 { i128::MAX } else { z_at };
            let cross_x = x_crossing <= z_crossing;
            let cross_z = z_crossing <= x_crossing;
            let next = (
                cell.0 + if cross_x { step_x } else { 0 },
                cell.1 + if cross_z { step_z } else { 0 },
            );
            if !self.passable(self.index(next))
                || (cross_x
                    && cross_z
                    && !(self.passable(self.index((next.0, cell.1)))
                        && self.passable(self.index((cell.0, next.1)))))
            {
                return false;
            }
            if cross_x {
                x_at += advance_x;
            }
            if cross_z {
                z_at += advance_z;
            }
            cell = next;
        }
        true
    }

    /// The cost of flying the straight leg `a` -> `b`, in a field's units
    /// (`10 * cell cost` per cell width), or `None` when it crosses a
    /// blocked cell other than the one it starts in. Terrain costs are
    /// sampled at a quarter cell along the longer axis.
    pub(crate) fn line_cost(&self, a: Vec3, b: Vec3) -> Option<u64> {
        if !self.clear_leg(a, b) {
            return None;
        }
        let (ax, az, bx, bz) = (
            a.x.to_bits() as i128,
            a.z.to_bits() as i128,
            b.x.to_bits() as i128,
            b.z.to_bits() as i128,
        );
        let step = ((self.spec.cell as i128) << FRAC) / 4;
        let span = (bx - ax).abs().max((bz - az).abs());
        let n = (span / step.max(1) + 1).min(1 << 16);
        let first = self.cell_of(a);
        let mut sum: i128 = 0;
        // The sample points along the leg: 64-bit steps where the leg's extent fits (every leg
        // on a map does), the wide form otherwise; the same points bit for bit (#1017).
        let (mut walk_x, mut walk_z) = (Along::new(ax, bx - ax, n).steps(), Along::new(az, bz - az, n).steps());
        // Samples are a quarter cell apart, so most fall in the cell of the one before.
        let mut column = AxisCell::new(self.spec.origin.0, self.spec.cell, self.spec.width);
        let mut row = AxisCell::new(self.spec.origin.1, self.spec.cell, self.spec.height);
        for _ in 1..=n {
            let (x, z) = (walk_x.next_point(), walk_z.next_point());
            let k = self.index((column.of(x), row.of(z)));
            sum += match self.cost(k) {
                BLOCKED if k == first => self.spec.default_cost as i128,
                BLOCKED => return None,
                c => c as i128,
            };
        }
        let len = ((sq(bx - ax) + sq(bz - az)) as u128).isqrt() as i128;
        let cost = ORTHOGONAL as i128 * len * sum / (n * ((self.spec.cell as i128) << FRAC));
        Some(cost.clamp(0, u64::MAX as i128) as u64)
    }
}

/// The points `start + extent * s / n` for `s` in `1..=n`, each truncated toward zero and cast
/// to 64 bits as the wide form `(start + extent * s / n) as i64` gives it.
///
/// Where the extent fits 64 bits it is split once into `extent = q * n + r` (`r` with the
/// extent's sign, smaller than `n`). Then `extent * s / n = q * s + r * s / n`: both terms have
/// the extent's sign, so truncating the second alone truncates the sum, and both stay within
/// 64 bits (`|q * s| <= |extent|` because `s <= n`; `|r * s| < n * n` and `n` is at most 2^16).
/// So a point costs two multiplications and one small 64-bit division instead of a 128-bit
/// multiplication and division.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Along {
    Narrow { start: i64, q: i64, r: i64, n: i64 },
    Wide { start: i128, extent: i128, n: i128 },
}

impl Along {
    /// `n` is at least 1 and at most 2^16 (the caller's bound on the number of samples).
    pub(crate) fn new(start: i128, extent: i128, n: i128) -> Along {
        match (i64::try_from(start), i64::try_from(extent), i64::try_from(n)) {
            (Ok(start), Ok(extent), Ok(n)) if (1..=1 << 16).contains(&n) && extent != i64::MIN => Along::Narrow { start, q: extent / n, r: extent % n, n },
            _ => Along::Wide { start, extent, n },
        }
    }

    /// The point for sample `s` (`1..=n`).
    #[inline]
    pub(crate) fn at(&self, s: i128) -> i64 {
        match *self {
            // wrapping, as the wide form's cast wraps: within a map nothing wraps
            Along::Narrow { start, q, r, n } => start.wrapping_add(q.wrapping_mul(s as i64)).wrapping_add(r * s as i64 / n),
            Along::Wide { start, extent, n } => (start + extent * s / n) as i64,
        }
    }
}

/// [`Spec::cell_of_bits`] along one axis, remembering the last cell's span so a coordinate in
/// the same cell needs no division.
struct AxisCell {
    origin: i64,
    cell: i64,
    cells: u32,
    /// Whole units from the origin of the last cell's span, `[lo, hi)`, and its clamped index.
    lo: i64,
    hi: i64,
    index: i64,
}

impl AxisCell {
    fn new(origin: i64, cell: i64, cells: u32) -> AxisCell {
        AxisCell { origin, cell, cells, lo: 0, hi: 0, index: 0 }
    }

    /// The clamped cell index of Fixed bits `v`, as `cell_of_bits` gives it.
    fn of(&mut self, v: i64) -> i64 {
        let u = (v >> FRAC) - self.origin;
        if u < self.lo || u >= self.hi {
            let q = u.div_euclid(self.cell);
            self.lo = q * self.cell;
            self.hi = self.lo + self.cell;
            self.index = q.clamp(0, self.cells as i64 - 1);
        }
        self.index
    }
}

/// A monotone priority queue of `(key, cell)`: every key pushed is at least the last key
/// popped, which holds for a search whose step costs are not negative. Entries of equal key
/// leave in no particular order.
#[derive(Debug, Clone)]
struct RadixHeap {
    /// The last key popped.
    last: u64,
    /// Bucket `b > 0` holds the keys whose highest bit that differs from `last` is bit `b - 1`;
    /// bucket 0 the keys equal to `last`.
    buckets: Vec<Vec<(u64, u32)>>,
}

impl Default for RadixHeap {
    fn default() -> RadixHeap {
        RadixHeap { last: 0, buckets: (0..65).map(|_| Vec::new()).collect() }
    }
}

impl RadixHeap {
    fn bucket(last: u64, key: u64) -> usize {
        (u64::BITS - (key ^ last).leading_zeros()) as usize
    }

    fn push(&mut self, key: u64, cell: u32) {
        debug_assert!(key >= self.last);
        self.buckets[Self::bucket(self.last, key)].push((key, cell));
    }

    fn pop(&mut self) -> Option<(u64, u32)> {
        if self.buckets[0].is_empty() {
            let b = self.buckets.iter().position(|b| !b.is_empty())?;
            let moved = std::mem::take(&mut self.buckets[b]);
            self.last = moved.iter().map(|e| e.0).min().expect("a bucket with entries");
            for &(key, cell) in &moved {
                self.buckets[Self::bucket(self.last, key)].push((key, cell));
            }
            // Keep the emptied bucket's room for later keys.
            let mut moved = moved;
            moved.clear();
            self.buckets[b] = moved;
        }
        self.buckets[0].pop()
    }
}

/// [`Along::at`] for `s` = 1, 2, ... in turn: the narrow form carries `r * s` as a quotient and
/// a remainder by `n` from one point to the next instead of dividing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AlongSteps {
    along: Along,
    s: i128,
    /// `start + q * s` (wrapping), `|r| * s / n` and `|r| * s % n`.
    base: i64,
    whole: i64,
    part: i64,
}

impl Along {
    pub(crate) fn steps(self) -> AlongSteps {
        let base = match self {
            Along::Narrow { start, .. } => start,
            Along::Wide { .. } => 0,
        };
        AlongSteps { along: self, s: 0, base, whole: 0, part: 0 }
    }
}

impl AlongSteps {
    /// The next point: `at(1)` first.
    #[inline]
    pub(crate) fn next_point(&mut self) -> i64 {
        self.s += 1;
        match self.along {
            Along::Narrow { q, r, n, .. } => {
                self.base = self.base.wrapping_add(q);
                // `|r| < n`, so the remainder carries at most once.
                self.part += r.abs();
                if self.part >= n {
                    self.part -= n;
                    self.whole += 1;
                }
                // `r * s / n` truncates toward zero: the quotient of `|r| * s` with `r`'s sign.
                self.base.wrapping_add(if r < 0 { -self.whole } else { self.whole })
            }
            Along::Wide { .. } => self.along.at(self.s),
        }
    }
}

/// The cost found for every cell, [`FAR`] where none is. Kept inverted, so that a new table is
/// all zeros: the system hands those out unwritten, and a cell never reached costs nothing.
#[derive(Debug, Clone)]
struct Costs(Vec<u64>);

impl Costs {
    fn get(&self, k: u32) -> u64 {
        !self.0[k as usize]
    }

    fn set(&mut self, k: u32, cost: u64) {
        self.0[k as usize] = !cost;
    }
}

/// Cost-to-go to one goal cell, searched as far as the cells asked about need.
///
/// A cell's key is its cost plus the least that could still lie between it and `start`, the cell
/// asked for: open ground at the grid's cheapest cost. A move adds at least as much cost as it
/// takes off that rest, so keys never fall along a path and cells leave the queue in order of
/// their keys. Once the last key popped is above a cell's key, the cell's cost is final: the cell
/// is settled.
///
/// Another cell asked for turns the search towards it: the queue is keyed anew. The cells popped
/// so far keep their final costs and the queue still holds every cell next to them, so the search
/// goes on from there and no cell is searched twice.
///
/// Everything read of a field is read on the way from the cell asked for last, after
/// [`Field::settle`]: costs, and, by [`Grid::descend`], the neighbours'. A neighbour that the best
/// move leads to, or one tied with it, has no higher key than the cell itself, so it is settled
/// too. Any other neighbour holds at least its final cost and comes out dearer, as in the full
/// field. The least costs do not depend on the order cells leave the queue in, so the way is that
/// of the full search, whatever was asked for before.
#[derive(Debug, Clone)]
pub(crate) struct Field {
    pub goal: u32,
    /// The cell the search heads for.
    start: u32,
    /// No open cell costs less to enter ([`Spec::cheapest`]).
    cheapest: u64,
    /// Final at settled cells; at least the final cost elsewhere.
    dist: Costs,
    heap: RadixHeap,
    /// The search is over: every cost is final.
    done: bool,
}

impl Field {
    /// Search until `k`'s cost is final (or the search is over: `k` is unreachable).
    pub(crate) fn settle(&mut self, grid: &Grid, k: u32) {
        if !self.settled(grid, k) {
            self.head_for(grid, k);
        }
        while !self.settled(grid, k) {
            if !grid.search_step(self) {
                self.done = true;
            }
        }
    }

    /// Turn the search towards `k`: every cell in the queue gets its key for `k`.
    fn head_for(&mut self, grid: &Grid, k: u32) {
        let old = std::mem::take(&mut self.heap);
        let live: Vec<u32> = old.buckets.iter().flatten().filter(|&&(key, n)| key == self.key(grid, n)).map(|&(_, n)| n).collect();
        self.start = k;
        for n in live {
            self.heap.push(self.key(grid, n), n);
        }
    }

    /// Whether `k`'s cost is final, and so is that of every cell with no higher key.
    pub(crate) fn settled(&self, grid: &Grid, k: u32) -> bool {
        // Every key left in the queue is at least the last one popped.
        self.done || self.key(grid, k) < self.heap.last
    }

    /// The place of `k` in the search, by the cost found so far.
    fn key(&self, grid: &Grid, k: u32) -> u64 {
        let (a, b) = (grid.coords(k), grid.coords(self.start));
        let (di, dj) = ((a.0 - b.0).unsigned_abs(), (a.1 - b.1).unsigned_abs());
        let steps = DIAGONAL * di.min(dj) + ORTHOGONAL * di.abs_diff(dj);
        self.dist.get(k).saturating_add(steps * self.cheapest)
    }

    /// Whether the goal can be reached from `k`, a settled cell.
    pub(crate) fn reaches(&self, k: u32) -> bool {
        self.dist.get(k) != FAR
    }

    /// The cost to go from `k`, a settled cell.
    pub(crate) fn dist(&self, k: u32) -> u64 {
        self.dist.get(k)
    }

    pub(crate) fn len(&self) -> usize {
        self.dist.0.len()
    }
}

#[cfg(test)]
mod along_tests {
    use super::Along;

    /// The form before #1017, as `line_cost` wrote it: it defines the points.
    fn reference(start: i128, extent: i128, s: i128, n: i128) -> i64 {
        (start + extent * s / n) as i64
    }

    fn check(start: i128, extent: i128, n: i128) {
        let walk = Along::new(start, extent, n);
        let mut samples = vec![1, 2, 3, n / 2, n - 1, n];
        samples.retain(|s| (1..=n).contains(s));
        for s in samples {
            assert_eq!(walk.at(s), reference(start, extent, s, n), "start {start:#x}, extent {extent:#x}, sample {s} of {n}");
        }
        if n <= 1000 {
            stepped(start, extent, n);
        }
    }

    /// Stepped in turn ([`Along::steps`]), every point equals the wide form's.
    fn stepped(start: i128, extent: i128, n: i128) {
        let mut steps = Along::new(start, extent, n).steps();
        for s in 1..=n {
            assert_eq!(steps.next_point(), reference(start, extent, s, n), "stepped: start {start:#x}, extent {extent:#x}, sample {s} of {n}");
        }
    }

    #[test]
    fn long_stepped_walks_equal_the_wide_form() {
        for n in [4097, 65_535, 65_536] {
            for extent in [(1i128 << 47) + 1, -((1i128 << 33) - 1), 12_345_678_901, -n * 7 - 3, 1 << 70] {
                for start in [0, (1i128 << 40) + 5, -(1i128 << 62)] {
                    stepped(start, extent, n);
                }
            }
        }
    }

    /// Every sample point equals the wide form's, bit for bit: at the edges of what fits 64
    /// bits (both signs), for extents around multiples of the sample count (where the split
    /// into quotient and remainder changes), for every size of sample count, and beyond 64
    /// bits, where the wide form itself runs.
    #[test]
    fn the_sample_points_equal_the_wide_form_bit_for_bit() {
        let counts: [i128; 12] = [1, 2, 3, 4, 5, 7, 255, 256, 257, 65_535, 65_536, 1000];
        let mut extents: Vec<i128> = vec![0, 1, -1, i64::MAX as i128, i64::MIN as i128, i64::MIN as i128 + 1, i64::MAX as i128 + 1, i64::MIN as i128 - 1, 1 << 70, -(1 << 70)];
        for bit in [1, 8, 15, 16, 17, 31, 32, 33, 47, 48, 61, 62] {
            for d in [-1i128, 0, 1] {
                extents.push((1i128 << bit) + d);
                extents.push(-((1i128 << bit) + d));
            }
        }
        // starts a map can hold (the grid spans at most 2^30 units either way), and zero
        let starts: [i128; 7] = [0, 1, -1, 1 << 40, -(1 << 40), (1 << 62) - 1, -(1 << 62)];
        for &n in &counts {
            // around multiples of the count, both signs
            let mut around = extents.clone();
            for k in [1i128, 2, 1000, 1 << 30] {
                for d in [-1, 0, 1] {
                    around.push(k * n + d);
                    around.push(-(k * n + d));
                }
            }
            for &extent in &around {
                for &start in &starts {
                    check(start, extent, n);
                }
            }
        }
        // the narrow form is the one in use for everything a map can hold, the wide one beyond
        assert!(matches!(Along::new(-(1 << 62), (1 << 63) - 1, 65_536), Along::Narrow { .. }));
        assert!(matches!(Along::new(0, 1 << 63, 4), Along::Wide { .. }));
        assert!(matches!(Along::new(0, i64::MIN as i128, 4), Along::Wide { .. }));
        assert!(matches!(Along::new(1 << 63, 5, 4), Along::Wide { .. }));
        // a fixed sequence of random legs of every size (the same on every run and platform)
        let mut state = 0x243f_6a88_85a3_08d3u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as i64
        };
        for i in 0..60_000 {
            let start = (next() >> (2 + i % 40)) as i128;
            let extent = (next() >> (i % 61)) as i128;
            let n = ((next().unsigned_abs() % 65_536) + 1) as i128;
            let walk = Along::new(start, extent, n);
            let s = ((next().unsigned_abs() as i128) % n) + 1;
            assert_eq!(walk.at(s), reference(start, extent, s, n), "start {start:#x}, extent {extent:#x}, sample {s} of {n}");
            assert_eq!(walk.at(n), reference(start, extent, n, n));
        }
    }
}

#[cfg(test)]
mod search_tests {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    use sta_core::{Fixed, Vec3};

    use super::*;

    /// A grid of `w` x `h` cells with costs from `seed`: mostly open, some dear, some blocked.
    fn grid(w: u32, h: u32, seed: u64) -> Grid {
        let mut s = seed;
        let mut next = move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        let cost: Vec<u32> = (0..w * h)
            .map(|_| match next() % 10 {
                0 | 1 => BLOCKED,
                2 => 1 + next() % 90000,
                3 => 2,
                _ => 100,
            })
            .collect();
        let spec = Spec { origin: (-1000, 500), cell: 50, width: w, height: h, default_cost: 1, body: Fixed::ZERO, solids: Vec::new(), hazards: Hazards::default(), area: None };
        let mut g = Grid { spec, open: cost.clone().into(), cost, component: vec![NO_COMPONENT; (w * h) as usize], sizes: Vec::new(), openings: Vec::new(), opening_at: Vec::new() };
        g.label();
        g
    }

    /// The field as a binary-heap Dijkstra over `moves` computes it (the form before the radix heap).
    fn reference_field(g: &Grid, goal: u32) -> Vec<u64> {
        let mut dist = vec![FAR; g.len()];
        let mut heap = BinaryHeap::new();
        dist[goal as usize] = 0;
        heap.push(Reverse((0u64, goal)));
        while let Some(Reverse((d, n))) = heap.pop() {
            if d > dist[n as usize] {
                continue;
            }
            let enter = g.enter(n);
            for (m, w) in g.moves(n).filter(|&(m, _)| g.passable(m)) {
                let nd = d.saturating_add(w * enter).min(FAR - 1);
                if nd < dist[m as usize] {
                    dist[m as usize] = nd;
                    heap.push(Reverse((nd, m)));
                }
            }
        }
        dist
    }

    /// `nearest_in` as it scanned before: a square root per cell.
    fn reference_nearest(g: &Grid, component: u32, t: Vec3, from: u32) -> Option<u32> {
        let half = (g.spec.cell / 2).max(1) as u128;
        let (fi, fj) = g.coords(from);
        let mut best: Option<(u128, i64, u32)> = None;
        for k in 0..g.len() as u32 {
            if g.component[k as usize] != component {
                continue;
            }
            let (i, j) = g.coords(k);
            let (x, z) = g.spec.centre_bits(i, j);
            let d2 = sq(x as i128 - t.x.to_bits() as i128) + sq(z as i128 - t.z.to_bits() as i128);
            let band = ((d2 >> (2 * FRAC)) as u128).isqrt() / half;
            let near = (i - fi) * (i - fi) + (j - fj) * (j - fj);
            if best.is_none_or(|b| (band, near, k) < b) {
                best = Some((band, near, k));
            }
        }
        best.map(|(_, _, k)| k)
    }

    #[test]
    fn the_field_is_the_least_cost_to_go_from_every_cell() {
        for seed in 0..12 {
            let g = grid(37 + seed as u32, 29, seed);
            for goal in [0, 5, g.len() as u32 / 2, g.len() as u32 - 1] {
                let mut field = g.field(goal);
                // Settled cell by cell from a far corner, then everywhere: the same costs.
                field.settle(&g, g.len() as u32 / 3);
                field.settle(&g, 0);
                for k in 0..g.len() as u32 {
                    field.settle(&g, k);
                }
                assert_eq!(field.dist.0, inverted(&reference_field(&g, goal)), "seed {seed}, goal {goal}");
            }
        }
    }

    fn inverted(costs: &[u64]) -> Vec<u64> {
        costs.iter().map(|c| !c).collect()
    }

    /// A quarter of the cells blocked, the rest at one of `costs`.
    fn plain_grid(w: u32, h: u32, seed: u64, costs: &[u32]) -> Grid {
        let mut g = grid(w, h, seed);
        let mut s = seed;
        for c in &mut g.cost {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let r = (s >> 33) as usize;
            *c = if r.is_multiple_of(4) { BLOCKED } else { costs[r / 4 % costs.len()] };
        }
        g.spec.default_cost = *costs.iter().min().expect("a cost");
        g.open = g.cost.clone().into();
        g.component.fill(NO_COMPONENT);
        g.sizes.clear();
        g.label();
        g
    }

    /// The way from a cell and every cost on it are those of the full search, whichever cells the
    /// field was searched towards before.
    #[test]
    fn a_field_searched_towards_a_cell_gives_the_way_of_the_full_search() {
        for seed in 0..60 {
            let g = match seed % 3 {
                0 => grid(41, 33, 500 + seed),
                1 => plain_grid(41, 33, 500 + seed, &[100]),
                _ => plain_grid(41, 33, 500 + seed, &[100, 700]),
            };
            let n = g.len() as u32;
            for goal in [0, 7, n / 2, n - 1] {
                let mut full = g.field(goal);
                full.dist = Costs(inverted(&reference_field(&g, goal)));
                full.done = true;
                let mut field = g.field(goal);
                for start in [n / 3, n - 5, 40, n / 2 + 9, n / 3 + 1] {
                    field.settle(&g, start);
                    assert_eq!(field.reaches(start), full.reaches(start));
                    let mut k = start;
                    while let Some(m) = g.descend(&full, k) {
                        assert_eq!((g.descend(&field, k), field.dist(k)), (Some(m), full.dist(k)), "seed {seed}, goal {goal}, start {start}, at {k}");
                        k = m;
                    }
                }
            }
        }
    }

    /// With obstacles about, the search stays near the way, also when a second cell is asked for
    /// on the other side of the goal.
    #[test]
    fn a_search_stays_near_the_ways_asked_for() {
        let mut g = grid(100, 100, 1);
        g.cost.fill(100);
        g.spec.default_cost = 100;
        for k in (0..g.len()).step_by(37) {
            g.cost[k] = BLOCKED;
        }
        let at = |i, j| g.index((i, j));
        let mut field = g.field(at(50, 50));
        for (start, most) in [(at(90, 50), 12), (at(10, 50), 6)] {
            field.settle(&g, start);
            let reached = field.dist.0.iter().filter(|d| **d != 0).count();
            assert!(reached < g.len() / most, "{reached} of {} cells", g.len());
        }
    }

    #[test]
    fn the_nearest_cell_of_a_component_is_the_one_of_the_full_scan() {
        for seed in 0..12 {
            let g = grid(41, 23 + seed as u32, 100 + seed);
            let mut s = seed;
            for c in 0..g.sizes.len() as u32 {
                for _ in 0..6 {
                    s = s.wrapping_mul(2862933555777941757).wrapping_add(3037000493);
                    let x = -1500 + (s >> 40) as i64 % 3000;
                    let z = (s >> 20) as i64 % 2500;
                    // Off-centre targets, some off the grid.
                    let t = Vec3 { x: Fixed::from_bits((x << 32) + (s as i64 & 0xffff_ffff)), y: Fixed::ZERO, z: Fixed::from_bits(z << 32) };
                    let from = (s % g.len() as u64) as u32;
                    assert_eq!(g.nearest_in(c, t, from), reference_nearest(&g, c, t, from), "seed {seed}, component {c}");
                }
            }
        }
    }

    #[test]
    fn the_remembered_axis_cell_is_the_divided_one() {
        let g = grid(40, 30, 7);
        let mut column = AxisCell::new(g.spec.origin.0, g.spec.cell, g.spec.width);
        let mut row = AxisCell::new(g.spec.origin.1, g.spec.cell, g.spec.height);
        let mut s = 99u64;
        let mut v: i64 = -5000 << 32;
        for step in 0..20000u32 {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            // Mostly small steps either way (as along a leg), now and then a jump.
            v = if step.is_multiple_of(97) { ((s >> 16) as i64 % 8000 - 4000) << 32 } else { v + ((s >> 40) as i64 % (60 << 20)) * 1024 - (30 << 30) };
            let (x, z) = (v, v.wrapping_neg() / 3);
            assert_eq!((column.of(x), row.of(z)), g.spec.cell_of_bits(x, z), "step {step}: {x:#x}, {z:#x}");
        }
    }
}

#[cfg(test)]
mod build_tests {
    use super::*;

    /// A map of `n` scattered boxes and spheres and a nebula, for a body of `body` units.
    fn spec(n: u64, body: i32, nebula: u32) -> Spec {
        let mut s = 0x9e37_79b9_7f4a_7c15u64 ^ n;
        let mut next = move |m: i32| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 33) % m as u64) as i32
        };
        let at = |x: i32, z: i32| Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) };
        let solids = (0..n)
            .map(|k| {
                let (x, z) = (next(2000), next(1500));
                if k % 3 == 0 {
                    Shape::Solid(Solid::Sphere { centre: at(x, z), radius: Fixed::from_int(20 + next(120)) })
                } else {
                    Shape::Solid(Solid::Box { min: at(x, z), max: at(x + 10 + next(600), z + 10 + next(40)) })
                }
            })
            .collect();
        let hazards = Hazards { shared: Arc::from([Hazard { shape: Solid::Sphere { centre: at(900, 700), radius: Fixed::from_int(300) }, cost: nebula }]), own: Vec::new() };
        let area = Some(Area { min: (Fixed::from_int(60), Fixed::from_int(60)), max: (Fixed::from_int(1900), Fixed::from_int(1400)), outside: BLOCKED });
        Spec { origin: (0, 0), cell: 50, width: 40, height: 30, default_cost: 100, body: Fixed::from_int(body), solids, hazards, area }
    }

    #[test]
    fn overlapping_hazards_keep_the_dearest_cost_even_when_it_equals_open_space() {
        let mut s = spec(0, 10, 100);
        let shape = s.hazards.shared[0].shape;
        let centre = 14 * 40 + 18;
        for (a, b, expected) in [(100, 30, 100), (30, 100, 100), (30, 50, 50),
            (130, 110, 130), (BLOCKED, 110, BLOCKED), (110, BLOCKED, BLOCKED)] {
            s.hazards.shared = Arc::from([Hazard { shape, cost: a }]);
            s.hazards.own = vec![Hazard { shape, cost: b }];
            let costs = s.open_costs();
            assert_eq!(costs[centre], expected);
            assert_eq!(costs[0], BLOCKED);
            assert_eq!(costs[41], 100);
        }
        s.area.as_mut().unwrap().max.0 = Fixed::from_int(800);
        for (outside, expected) in [(BLOCKED, BLOCKED), (120, 120), (20, 50)] {
            s.area.as_mut().unwrap().outside = outside;
            s.hazards.shared = Arc::from([]);
            s.hazards.own = vec![Hazard { shape, cost: 50 }];
            assert_eq!(s.open_costs()[centre], expected);
        }
    }

    /// The components are those the search's own moves connect, numbered by their first cell.
    #[test]
    fn components_are_what_the_moves_connect() {
        let mut several = 0;
        for n in 0..60 {
            let grid = Grid::build(spec(n, 5 + n as i32 % 40, 300));
            let mut component = vec![NO_COMPONENT; grid.len()];
            let mut sizes = Vec::new();
            for start in 0..grid.len() as u32 {
                if !grid.passable(start) || component[start as usize] != NO_COMPONENT {
                    continue;
                }
                let label = sizes.len() as u32;
                component[start as usize] = label;
                let (mut open, mut size) = (vec![start], 0);
                while let Some(k) = open.pop() {
                    size += 1;
                    for (m, _) in grid.moves(k) {
                        if grid.passable(m) && component[m as usize] == NO_COMPONENT {
                            component[m as usize] = label;
                            open.push(m);
                        }
                    }
                }
                sizes.push(size);
            }
            assert_eq!((&grid.component, &grid.sizes), (&component, &sizes), "map {n}");
            several += usize::from(sizes.len() > 3);
        }
        assert!(several > 10, "{several} maps in more than three parts");
    }

    /// Carried over from an earlier grid of the same body or built from nothing, the cells are the
    /// same: solids of every shape, crowded, that creep, jump, turn, go and come, also several at once.
    #[test]
    fn a_grid_that_follows_moved_solids_is_the_grid_built_new() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut below = |n: i32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as i32 % n
        };
        let f = Fixed::from_int;
        let (mut followed, mut differ, mut thinned) = (0, 0, 0);
        for round in 0..40 {
            let mut grids = vec![Grid::build(spec(12 + round, 5 + round as i32, 300))];
            for step in 0..8 {
                let mut spec = grids[grids.len() - 1].spec.clone();
                for _ in 0..=below(3) {
                    let at = below(spec.solids.len() as i32) as usize;
                    let far = [40, 2000][usize::from(below(5) == 0)];
                    let (dx, dz) = (f(below(far) - far / 2), f(below(far) - far / 2));
                    let shift = |p: Vec3| Vec3 { x: p.x + dx, y: p.y, z: p.z + dz };
                    let moved = match spec.solids[at] {
                        Shape::Solid(Solid::Sphere { centre, radius }) => Shape::Solid(Solid::Sphere { centre: shift(centre), radius }),
                        Shape::Solid(Solid::Box { min, max }) => Shape::Solid(Solid::Box { min: shift(min), max: shift(max) }),
                        Shape::Ellipse(e) => Shape::Ellipse(crate::spatial::Ellipse { centre: shift(e.centre), heading: (e.heading.1, -e.heading.0), ..e }),
                    };
                    match below(8) {
                        0 => drop(spec.solids.remove(at)),
                        1 => spec.solids.insert(at, moved),
                        2 => {
                            let centre = Vec3 { x: f(below(2000)), y: Fixed::ZERO, z: f(below(1500)) };
                            let radii = (f(20 + below(200)), f(20 + below(60)));
                            spec.solids.push(Shape::Ellipse(crate::spatial::Ellipse { centre, radii, heading: (f(3) / f(5), f(4) / f(5)) }));
                        }
                        _ => spec.solids[at] = moved,
                    }
                }
                // Newest first, as the cache keeps them.
                let grid = Grid::build_beside(spec.clone(), grids.iter().rev());
                let new = Grid::build(spec.clone());
                assert_eq!(grid.cost, new.cost, "round {round}, step {step}");
                assert_eq!((&grid.component, &grid.sizes), (&new.component, &new.sizes), "round {round}, step {step}");
                // The same place without some of its solids, as a craft that flies over stations plans, and back.
                let mut fewer = spec.clone();
                let mut n = step;
                fewer.solids.retain(|_| { n += 1; n % 9 != 0 });
                let (without, alone) = (Grid::build_beside(fewer.clone(), [&grid]), Grid::build(fewer.clone()));
                assert_eq!((&without.cost, &without.component), (&alone.cost, &alone.component), "round {round}, step {step}");
                assert_eq!(Grid::build_beside(spec.clone(), [&without]).cost, new.cost, "round {round}, step {step}");
                thinned += usize::from(fewer.solids.len() < spec.solids.len() && grid.costs_with(&fewer).is_some());
                followed += usize::from(grids.iter().any(|g| g.costs_with(&spec).is_some()));
                differ += usize::from(!grids[grids.len() - 1].same_cells(&grid));
                grids.push(grid);
            }
        }
        assert!(followed > 200 && differ > 100 && thinned > 100, "{followed} of 320 followed, {differ} differ, {thinned} with fewer solids");
    }

    /// A grid built beside others is the one built alone, and shares their open costs only when
    /// they are its own.
    #[test]
    fn a_grid_beside_others_is_the_grid_alone() {
        let first = Grid::build(spec(12, 10, 300));
        let other_size = Grid::build_beside(spec(12, 45, 300), [&first]);
        assert!(Arc::ptr_eq(&first.open, &other_size.open));
        assert!(other_size.same_cells(&Grid::build(spec(12, 45, 300))) && !other_size.same_cells(&first));
        let other_nebula = Grid::build_beside(spec(12, 45, 900), [&first, &other_size]);
        assert!(!Arc::ptr_eq(&first.open, &other_nebula.open));
        assert!(other_nebula.same_cells(&Grid::build(spec(12, 45, 900))) && !other_nebula.same_cells(&other_size));
    }
}
