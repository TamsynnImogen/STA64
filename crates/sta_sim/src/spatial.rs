//! Space queries and collision (SIM-03): a uniform grid over the XZ plane,
//! unit separation, and push-out from planets and solid regions.
//!
//! Everything here is a pure function of its inputs and [`Fixed`] arithmetic:
//!
//! - [`Grid`] is a sorted `Vec` of `(cell, body index)`, no hash maps. Queries
//!   return ids in ascending order whatever the cell size.
//! - [`separate`] works from a snapshot, so the result does not depend on the
//!   order bodies are visited; displacements come back ascending by id.
//! - [`Solid`]s are spheres and boxes (map planets, region volumes). Bodies
//!   are pushed out along the shortest way.
//! - [`resolve`] applies both to [`Entities`] for a few passes. Immovable
//!   bodies (stations, moons) never move; they only push others.
//!
//! Collision is in the XZ plane: height is ignored, as ships fly level in
//! this game. Radii are not in the entity model yet, so callers supply them
//! (a [`Table`] of radii, set from the definition at spawn).

use sta_core::{EntityId, Fixed, Vec3};

use crate::world::{Entities, Entity, Table};

/// One thing that takes up room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub id: EntityId,
    pub pos: Vec3,
    pub radius: Fixed,
    /// False for bodies that only push others (stations, moons).
    pub movable: bool,
}

/// A fixed obstacle bodies cannot enter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Solid {
    Sphere { centre: Vec3, radius: Fixed },
    Box { min: Vec3, max: Vec3 },
}

const NO_SHIFT: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ZERO);

/// Cells are `2^cell_log2` world units wide on both axes.
fn cell_of(v: Fixed, cell_bits: u32) -> i64 {
    v.to_bits() >> cell_bits
}

fn overlaps(a: &Body, b: &Body) -> bool {
    let (dx, dz) = (b.pos.x - a.pos.x, b.pos.z - a.pos.z);
    let r = a.radius + b.radius;
    dx * dx + dz * dz < r * r
}

/// A uniform grid of bodies, built fresh whenever it is needed.
#[derive(Debug, Clone)]
pub struct Grid {
    cell_bits: u32,
    /// Ascending id.
    bodies: Vec<Body>,
    /// `(cell x, cell z, index into bodies)`, sorted.
    cells: Vec<(i64, i64, u32)>,
    max_radius: Fixed,
}

impl Grid {
    /// Cell width `2^cell_log2` world units (so `5` is 32 units). Pick about
    /// the size of the common unit's diameter or a little more.
    pub fn build(bodies: &[Body], cell_log2: u32) -> Grid {
        let cell_bits = 32 + cell_log2.min(24);
        let mut bodies = bodies.to_vec();
        bodies.sort_by_key(|b| b.id);
        let mut cells: Vec<(i64, i64, u32)> = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                (
                    cell_of(b.pos.x, cell_bits),
                    cell_of(b.pos.z, cell_bits),
                    i as u32,
                )
            })
            .collect();
        cells.sort_unstable();
        let max_radius = bodies.iter().map(|b| b.radius).max().unwrap_or(Fixed::ZERO);
        Grid {
            cell_bits,
            bodies,
            cells,
            max_radius,
        }
    }

    pub fn len(&self) -> usize {
        self.bodies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    /// Body indices in the cells touched by the square of `reach` around `pos`.
    fn nearby_indices(&self, pos: Vec3, reach: Fixed) -> impl Iterator<Item = u32> + '_ {
        let bits = self.cell_bits;
        let (x0, x1) = (cell_of(pos.x - reach, bits), cell_of(pos.x + reach, bits));
        let (z0, z1) = (cell_of(pos.z - reach, bits), cell_of(pos.z + reach, bits));
        (x0..=x1).flat_map(move |cx| {
            // Cells are sorted by (x, z): one binary-searched run per column.
            let lo = self.cells.partition_point(|c| (c.0, c.1) < (cx, z0));
            self.cells[lo..].iter()
                .take_while(move |c| c.0 == cx && c.1 <= z1)
                .map(|c| c.2)
        })
    }

    /// Candidate indices in ascending body order.
    fn near(&self, pos: Vec3, reach: Fixed) -> Vec<u32> {
        let mut out: Vec<_> = self.nearby_indices(pos, reach).collect();
        out.sort_unstable();
        out
    }

    /// Indices into the ID-sorted bodies that overlap the disc, in cell order.
    pub(crate) fn overlapping_indices(
        &self,
        pos: Vec3,
        radius: Fixed,
    ) -> impl Iterator<Item = usize> + '_ {
        let probe = Body {
            id: EntityId::NONE,
            pos,
            radius,
            movable: false,
        };
        self.nearby_indices(pos, radius + self.max_radius)
            .map(|i| i as usize)
            .filter(move |&i| overlaps(&probe, &self.bodies[i]))
    }

    /// Ids of bodies overlapping the disc at `pos` with `radius`, ascending.
    pub fn query(&self, pos: Vec3, radius: Fixed) -> Vec<EntityId> {
        let mut ids: Vec<_> = self.overlapping_indices(pos, radius)
            .map(|i| self.bodies[i].id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// Every overlapping pair `(a, b)` with `a < b`, ascending. Touching
    /// (distance equal to the radii's sum) is not overlap.
    pub fn pairs(&self) -> Vec<(EntityId, EntityId)> {
        self.pair_indices()
            .into_iter()
            .map(|(i, j)| (self.bodies[i].id, self.bodies[j].id))
            .collect()
    }

    fn pair_indices(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (i, a) in self.bodies.iter().enumerate() {
            for j in self.near(a.pos, a.radius + self.max_radius) {
                let j = j as usize;
                if j > i && overlaps(a, &self.bodies[j]) {
                    out.push((i, j));
                }
            }
        }
        out
    }
}

/// `v * v` as 32.32 bits in 128, truncated as `Fixed`'s product is but never
/// wrapping: a `Fixed` square overflows from about 46,341 units.
fn wide_square(v: Fixed) -> i128 {
    let bits = i128::from(v.to_bits());
    (bits * bits) >> 32
}

/// How far a disc of `radius` at `p` must move to clear `solid`, in XZ; zero
/// when it does not touch.
pub fn push_from_solid(p: Vec3, radius: Fixed, solid: &Solid) -> (Fixed, Fixed) {
    match *solid {
        Solid::Sphere { centre, radius: sr } => {
            let (dx, dz) = (p.x - centre.x, p.z - centre.z);
            let r = sr + radius;
            let d2 = wide_square(dx) + wide_square(dz);
            if d2 >= wide_square(r) {
                return NO_SHIFT;
            }
            // `Fixed::sqrt` of the wide sum; below `r`, so it fits a `Fixed`.
            let d = Fixed::from_bits(((d2 as u128) << 32).isqrt() as i64);
            if d == Fixed::ZERO {
                // Dead centre: out along +X.
                return (r, Fixed::ZERO);
            }
            let gap = r - d;
            (dx / d * gap, dz / d * gap)
        }
        Solid::Box { min, max } => {
            let (lo_x, hi_x, lo_z, hi_z) = (
                min.x - radius,
                max.x + radius,
                min.z - radius,
                max.z + radius,
            );
            if p.x <= lo_x || p.x >= hi_x || p.z <= lo_z || p.z >= hi_z {
                return NO_SHIFT;
            }
            // Shortest exit along an axis; ties prefer X, then the low side.
            let opts = [
                (lo_x - p.x, Fixed::ZERO),
                (hi_x - p.x, Fixed::ZERO),
                (Fixed::ZERO, lo_z - p.z),
                (Fixed::ZERO, hi_z - p.z),
            ];
            let mut best = opts[0];
            for o in &opts[1..] {
                if o.0.abs() + o.1.abs() < best.0.abs() + best.1.abs() {
                    best = *o;
                }
            }
            best
        }
    }
}

/// The flat outline of a solid's shield ellipsoid (the Armada II family's station hulls, see
/// [`crate::avoid`]): its centre, its semi-axes along its own x and z, and its heading, the
/// world direction of its own z axis (`(0, 1)` keeps its axes on the world's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ellipse {
    pub centre: Vec3,
    pub radii: (Fixed, Fixed),
    pub heading: (Fixed, Fixed),
}

/// `a * b + c * d` of 32.32 values in 128 bits, `None` where it does not fit a `Fixed`.
fn dot2(a: Fixed, b: Fixed, c: Fixed, d: Fixed) -> Option<Fixed> {
    let wide = |x: Fixed, y: Fixed| i128::from(x.to_bits()) * i128::from(y.to_bits());
    i64::try_from((wide(a, b) + wide(c, d)) >> 32).ok().map(Fixed::from_bits)
}

impl Ellipse {
    /// The radius of its bounding circle: the longer semi-axis.
    pub fn bounding_radius(&self) -> Fixed {
        self.radii.0.max(self.radii.1)
    }

    /// The same outline with both semi-axes grown by `by`.
    pub fn grown(&self, by: Fixed) -> Ellipse {
        Ellipse { radii: (self.radii.0 + by, self.radii.1 + by), ..*self }
    }

    /// A world offset from the centre in the ellipse's own axes.
    pub fn local(&self, (wx, wz): (Fixed, Fixed)) -> Option<(Fixed, Fixed)> {
        let (hx, hz) = self.heading;
        Some((dot2(wx, hz, -wz, hx)?, dot2(wx, hx, wz, hz)?))
    }

    /// An offset in the ellipse's own axes as a world offset.
    pub fn world(&self, (lx, lz): (Fixed, Fixed)) -> Option<(Fixed, Fixed)> {
        let (hx, hz) = self.heading;
        Some((dot2(lx, hz, lz, hx)?, dot2(-lx, hx, lz, hz)?))
    }

    /// `p` in the ellipse's own axes, each divided by its semi-axis, as raw 32.32 bits: the
    /// outline is the unit circle there. `None` when a coordinate does not fit (far beyond the
    /// outline) or a semi-axis is not positive.
    pub fn unit(&self, p: Vec3) -> Option<(i64, i64)> {
        let (lx, lz) = self.local((p.x - self.centre.x, p.z - self.centre.z))?;
        let scaled = |l: Fixed, a: Fixed| -> Option<i64> {
            (a > Fixed::ZERO).then_some(())?;
            // The low zero bits a semi-axis has (a whole number has 32) spare shifting by them, and
            // most quotients the 128-bit division.
            let spare = a.to_bits().trailing_zeros().min(32);
            let (l, a, shift) = (l.to_bits(), a.to_bits() >> spare, 32 - spare);
            if (l << shift) >> shift == l {
                return Some((l << shift) / a);
            }
            i64::try_from((i128::from(l) << shift) / i128::from(a)).ok()
        };
        Some((scaled(lx, self.radii.0)?, scaled(lz, self.radii.1)?))
    }

    /// The world point at unit-circle coordinates `(ux, uz)` (raw 32.32 bits, see [`Ellipse::unit`]).
    pub fn from_unit(&self, (ux, uz): (i64, i64), y: Fixed) -> Option<Vec3> {
        let back = |u: i64, a: Fixed| i64::try_from((i128::from(u) * i128::from(a.to_bits())) >> 32).ok().map(Fixed::from_bits);
        let (dx, dz) = self.world((back(ux, self.radii.0)?, back(uz, self.radii.1)?))?;
        Some(Vec3 { x: self.centre.x + dx, y, z: self.centre.z + dz })
    }
}

/// Whether the unit-circle point `(ux, uz)` (raw 32.32 bits) lies strictly inside the circle.
pub fn inside_unit((ux, uz): (i64, i64)) -> bool {
    let square = |v: i64| u128::from(v.unsigned_abs()) * u128::from(v.unsigned_abs());
    square(ux) + square(uz) < 1u128 << 64
}

/// Where a round body of `radius` at `p` touches `ellipse` along the line from its centre:
/// `(distance, contact)` from the centre, raw 32.32 bits, the contact distance being the
/// outline's own distance in `p`'s direction plus `radius` (the original's narrow phase, the
/// overlap measured along the line between the centres). `None` when `p` is so far off that a
/// coordinate does not fit (it touches nothing) or a semi-axis is not positive. At dead centre
/// the direction is the ellipse's own x axis.
fn centre_line_contact(p: Vec3, radius: Fixed, ellipse: &Ellipse) -> Option<(i128, i128)> {
    let (distance, norm) = centre_line(p, ellipse)?;
    // The outline's distance from the centre in `p`'s direction: |p - c| / |u|.
    let outline = if norm == 0 { i128::from(ellipse.radii.0.to_bits()) } else { (distance << 32) / norm };
    Some((distance, outline + i128::from(radius.to_bits())))
}

/// The distance of `p` from the centre and the length of [`Ellipse::unit`], raw 32.32 bits, for
/// [`centre_line_contact`].
fn centre_line(p: Vec3, ellipse: &Ellipse) -> Option<(i128, i128)> {
    let (wx, wz) = (i128::from((p.x - ellipse.centre.x).to_bits()), i128::from((p.z - ellipse.centre.z).to_bits()));
    let distance = i128::try_from((wx.unsigned_abs().pow(2).checked_add(wz.unsigned_abs().pow(2))?).isqrt()).ok()?;
    let (ux, uz) = ellipse.unit(p)?;
    let norm = i128::try_from((u128::from(ux.unsigned_abs()).pow(2) + u128::from(uz.unsigned_abs()).pow(2)).isqrt()).ok()?;
    Some((distance, norm))
}

/// Whether the distance [`centre_line_contact`] gives is at least its contact distance, without the
/// division: `floor(a / n) <= g` is `a < (g + 1) * n`.
fn clear_along_centre_line(p: Vec3, radius: Fixed, ellipse: &Ellipse) -> bool {
    let Some((distance, norm)) = centre_line(p, ellipse) else { return true };
    let gap = distance - i128::from(radius.to_bits());
    if norm == 0 {
        return gap >= i128::from(ellipse.radii.0.to_bits());
    }
    gap >= 0 && (gap + 1).checked_mul(norm).is_none_or(|most| distance << 32 < most)
}

/// Whether a round body of `radius` at `p` lies beyond `ellipse`'s bounding circle along X or Z:
/// it touches nothing, which spares the square roots of [`centre_line_contact`]. The spare unit
/// is more than their rounding can add to the contact distance.
fn beyond_ellipse(p: Vec3, radius: Fixed, ellipse: &Ellipse) -> bool {
    let reach = i128::from(ellipse.bounding_radius().to_bits()) + i128::from(radius.to_bits()) + i128::from(Fixed::ONE.to_bits());
    let off = |d: Fixed| i128::from(d.to_bits()).abs() > reach;
    off(p.x - ellipse.centre.x) || off(p.z - ellipse.centre.z)
}

/// What the circles round the ellipse and in it say of a body of `radius` at `p`: `Some(true)`
/// clear of the outer one, `Some(false)` within the inner one, `None` between the two. Both leave
/// a unit to spare, more than the rounding of [`centre_line_contact`] comes to: its outline
/// distance is off by at most about `r * r / (d * 2^30)` for a longer semi-axis `r` and a body at
/// `d`, which the bounds on the two here keep below a quarter of a unit. That takes a heading of
/// length one, which every ellipse has.
fn by_circles(p: Vec3, radius: Fixed, ellipse: &Ellipse) -> Option<bool> {
    let raw = |v: Fixed| i128::from(v.to_bits());
    let one = raw(Fixed::ONE);
    let square = |v: i128| v.unsigned_abs().pow(2);
    let (long, short) = (raw(ellipse.bounding_radius()), raw(ellipse.radii.0.min(ellipse.radii.1)));
    if short < one || long > one << 16 || radius < Fixed::ZERO {
        return None;
    }
    let distance2 = square(raw(p.x - ellipse.centre.x)).checked_add(square(raw(p.z - ellipse.centre.z)))?;
    if distance2 < square(16 * one) {
        return None;
    }
    if distance2 >= square(long + raw(radius) + one) {
        return Some(true);
    }
    (distance2 < square(short + raw(radius) - one)).then_some(false)
}

/// Whether a round body of `radius` at `p` keeps clear of `ellipse` ([`push_from_ellipse`]'s
/// contact): touching keeps clear.
pub fn clear_of_ellipse(p: Vec3, radius: Fixed, ellipse: &Ellipse) -> bool {
    beyond_ellipse(p, radius, ellipse)
        || by_circles(p, radius, ellipse).unwrap_or_else(|| clear_along_centre_line(p, radius, ellipse))
}

/// How far a disc of `radius` at `p` must move to clear `ellipse`, in XZ; zero when it does not
/// touch. It touches when its centre is nearer the ellipse's centre than the outline in its
/// direction plus `radius`, and leaves along the line from the centre to that distance (the
/// original's push for ellipsoids, with STA64's round body in place of the craft's own
/// ellipsoid).
pub fn push_from_ellipse(p: Vec3, radius: Fixed, ellipse: &Ellipse) -> (Fixed, Fixed) {
    if beyond_ellipse(p, radius, ellipse) {
        return NO_SHIFT;
    }
    let Some((distance, contact)) = centre_line_contact(p, radius, ellipse) else { return NO_SHIFT };
    if distance >= contact {
        return NO_SHIFT;
    }
    let Ok(contact) = i64::try_from(contact) else { return NO_SHIFT };
    if distance == 0 {
        // Dead centre: out along the ellipse's own x axis.
        return ellipse.world((Fixed::from_bits(contact), Fixed::ZERO)).unwrap_or(NO_SHIFT);
    }
    let out = |w: Fixed| i64::try_from(i128::from(w.to_bits()) * i128::from(contact) / distance).ok().map(|v| Fixed::from_bits(v) - w);
    match (out(p.x - ellipse.centre.x), out(p.z - ellipse.centre.z)) {
        (Some(dx), Some(dz)) => (dx, dz),
        _ => NO_SHIFT,
    }
}

/// A collision shape: a [`Solid`], or a station's [`Ellipse`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Solid(Solid),
    Ellipse(Ellipse),
}

impl From<Solid> for Shape {
    fn from(solid: Solid) -> Shape {
        Shape::Solid(solid)
    }
}

/// How far a ball of `radius` at `p` must move to clear the sphere (`centre`, `sphere`) along the line
/// between the centres, in X, Y and Z; zero when their centres are at least `sphere + radius` apart in
/// space. The Armada II family's push off a planet on the deep map depth, where height counts (read
/// from the executable, static). Dead centre leaves along +X.
pub fn push_from_sphere_3d(p: Vec3, radius: Fixed, centre: Vec3, sphere: Fixed) -> Shift3 {
    let (dx, dy, dz) = (p.x - centre.x, p.y - centre.y, p.z - centre.z);
    let r = sphere + radius;
    let d2 = wide_square(dx) + wide_square(dy) + wide_square(dz);
    if d2 >= wide_square(r) {
        return (Fixed::ZERO, Fixed::ZERO, Fixed::ZERO);
    }
    let d = Fixed::from_bits(((d2 as u128) << 32).isqrt() as i64);
    if d == Fixed::ZERO {
        return (r, Fixed::ZERO, Fixed::ZERO);
    }
    let gap = r - d;
    (dx / d * gap, dy / d * gap, dz / d * gap)
}

/// [`push_from_solid`] or [`push_from_ellipse`].
pub fn push_from_shape(p: Vec3, radius: Fixed, shape: &Shape) -> (Fixed, Fixed) {
    match shape {
        Shape::Solid(solid) => push_from_solid(p, radius, solid),
        Shape::Ellipse(ellipse) => push_from_ellipse(p, radius, ellipse),
    }
}

/// Displacements that separate overlapping bodies, from the positions as
/// they are (a snapshot). Two movable bodies each move half the overlap;
/// against an immovable one the movable body moves all of it. Bodies on the
/// same spot split along X by id. Only non-zero displacements of movable
/// bodies are returned, ascending by id.
pub fn separate(grid: &Grid) -> Vec<(EntityId, (Fixed, Fixed))> {
    let mut acc = vec![NO_SHIFT; grid.bodies.len()];
    let half = Fixed::from_bits(Fixed::ONE.to_bits() / 2);
    for (ai, bi) in grid.pair_indices() {
        let (a, b) = (grid.bodies[ai], grid.bodies[bi]);
        let (wa, wb) = match (a.movable, b.movable) {
            (true, true) => (half, half),
            (true, false) => (Fixed::ONE, Fixed::ZERO),
            (false, true) => (Fixed::ZERO, Fixed::ONE),
            (false, false) => continue,
        };
        let (dx, dz) = (b.pos.x - a.pos.x, b.pos.z - a.pos.z);
        let r = a.radius + b.radius;
        let d = (dx * dx + dz * dz).sqrt();
        // Unit normal from a to b, and the overlap.
        let (nx, nz, gap) = if d == Fixed::ZERO {
            (Fixed::ONE, Fixed::ZERO, r)
        } else {
            (dx / d, dz / d, r - d)
        };
        acc[ai] = (acc[ai].0 - nx * gap * wa, acc[ai].1 - nz * gap * wa);
        acc[bi] = (acc[bi].0 + nx * gap * wb, acc[bi].1 + nz * gap * wb);
    }
    grid.bodies
        .iter()
        .zip(acc)
        .filter(|(b, d)| b.movable && *d != NO_SHIFT)
        .map(|(b, d)| (b.id, d))
        .collect()
}

/// A displacement in X, Y and Z.
pub type Shift3 = (Fixed, Fixed, Fixed);

/// Armada II craft separation (SIM-67; evidence: measured on the original
/// bench for the Armada II family; the vertical bias constant is fitted to
/// those marks, not read).
///
/// `reach` says how far a body extends from its position along a unit direction (the same both
/// ways), at most its radius. The Armada II family measures each craft's padded shield ellipsoid
/// there (read from the executable, static).
///
/// For each pair whose bodies overlap along the line between them in 3D: the push is
/// `depth` along the centre line between the two craft plus a vertical part
/// `vertical_bias * depth` that lifts the higher craft and lowers the lower
/// one (equal heights: the lower id goes up and the higher id down; not
/// measured). The push is shared by speed: each craft takes
/// `|v| / (|v_a| + |v_b|)`, so a craft at speed exactly zero is never moved
/// and the mover takes all of it (a braking or turning craft keeps a small
/// speed and takes a small share); both nearly still (sum under 0.01) split
/// 0.5 / 0.5. An immovable body never moves and the other takes all.
/// Coincident centres push straight up and down. Displacements come back
/// ascending by id, non-zero only, for movable bodies. A pure function of the
/// snapshot, in [`Fixed`] arithmetic.
pub fn separate_3d(
    grid: &Grid,
    speed_of: &dyn Fn(EntityId) -> Fixed,
    vertical_bias: Fixed,
    reach: &dyn Fn(&Body, Vec3) -> Fixed,
) -> Vec<(EntityId, Shift3)> {
    let zero = (Fixed::ZERO, Fixed::ZERO, Fixed::ZERO);
    let mut acc = vec![zero; grid.bodies.len()];
    let half = Fixed::from_bits(Fixed::ONE.to_bits() / 2);
    let still = Fixed::from_f64(0.01);
    for (ai, bi) in grid.pair_indices() {
        let (a, b) = (grid.bodies[ai], grid.bodies[bi]);
        let (wa, wb) = match (a.movable, b.movable) {
            (true, true) => {
                let (sa, sb) = (speed_of(a.id).abs(), speed_of(b.id).abs());
                let sum = sa + sb;
                if sum < still { (half, half) } else { (sa / sum, sb / sum) }
            }
            (true, false) => (Fixed::ONE, Fixed::ZERO),
            (false, true) => (Fixed::ZERO, Fixed::ONE),
            (false, false) => continue,
        };
        let (dx, dy, dz) = (b.pos.x - a.pos.x, b.pos.y - a.pos.y, b.pos.z - a.pos.z);
        let r = a.radius + b.radius;
        // Box test first: squares overflow past about 46000 units.
        if dx.abs() >= r || dy.abs() >= r || dz.abs() >= r {
            continue;
        }
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 >= r * r {
            continue;
        }
        let d = d2.sqrt();
        let (nx, ny, nz, gap) = if d == Fixed::ZERO {
            // On the same spot: a goes up, b goes down.
            (Fixed::ZERO, -Fixed::ONE, Fixed::ZERO, r)
        } else {
            let n = Vec3 { x: dx / d, y: dy / d, z: dz / d };
            (n.x, n.y, n.z, reach(&a, n) + reach(&b, n) - d)
        };
        if gap <= Fixed::ZERO {
            continue;
        }
        // The higher craft of the pair goes up, the lower one down; on an
        // exact tie the lower id goes up and the higher id down, so a tie
        // lifts nothing in total (the original's tie is noise: not measured).
        let (sa, sb) = match dy.cmp(&Fixed::ZERO) {
            std::cmp::Ordering::Greater => (-Fixed::ONE, Fixed::ONE),
            std::cmp::Ordering::Less => (Fixed::ONE, -Fixed::ONE),
            std::cmp::Ordering::Equal => (Fixed::ONE, -Fixed::ONE),
        };
        let lift = vertical_bias * gap;
        acc[ai] = (
            acc[ai].0 - nx * gap * wa,
            acc[ai].1 - ny * gap * wa + sa * lift * wa,
            acc[ai].2 - nz * gap * wa,
        );
        acc[bi] = (
            acc[bi].0 + nx * gap * wb,
            acc[bi].1 + ny * gap * wb + sb * lift * wb,
            acc[bi].2 + nz * gap * wb,
        );
    }
    grid.bodies
        .iter()
        .zip(acc)
        .filter(|(b, d)| b.movable && *d != zero)
        .map(|(b, d)| (b.id, d))
        .collect()
}

/// Separation plus solid push-out over `entities`, up to `passes` times (each
/// pass moves bodies, then looks again; it stops early once nothing moves).
/// Entities without a radius in `radii` are ignored; `movable` says which
/// bodies yield. Positions change only in X and Z. Returns the ids that
/// moved, ascending.
pub fn resolve(
    entities: &mut Entities,
    radii: &Table<Fixed>,
    movable: impl Fn(&Entity) -> bool,
    solids: &[Solid],
    cell_log2: u32,
    passes: u32,
) -> Vec<EntityId> {
    let mut moved: Vec<EntityId> = Vec::new();
    for _ in 0..passes {
        let bodies: Vec<Body> = entities
            .iter()
            .filter_map(|e| {
                radii.get(e.id).map(|&radius| Body {
                    id: e.id,
                    pos: e.pos,
                    radius,
                    movable: movable(e),
                })
            })
            .collect();
        let grid = Grid::build(&bodies, cell_log2);
        let mut shifts = separate(&grid);
        for s in solids {
            for b in grid.bodies.iter().filter(|b| b.movable) {
                // Judge against the position after what this pass has moved.
                let at = shifts.binary_search_by_key(&b.id, |x| x.0);
                let (sx, sz) = at.map_or(NO_SHIFT, |i| shifts[i].1);
                let p = Vec3 {
                    x: b.pos.x + sx,
                    y: b.pos.y,
                    z: b.pos.z + sz,
                };
                let (px, pz) = push_from_solid(p, b.radius, s);
                if (px, pz) == NO_SHIFT {
                    continue;
                }
                match at {
                    Ok(i) => shifts[i].1 = (sx + px, sz + pz),
                    Err(i) => shifts.insert(i, (b.id, (px, pz))),
                }
            }
        }
        if shifts.is_empty() {
            break;
        }
        for (id, (dx, dz)) in shifts {
            if let Some(e) = entities.get_mut(id) {
                e.pos.x = e.pos.x + dx;
                e.pos.z = e.pos.z + dz;
                if let Err(i) = moved.binary_search(&id) {
                    moved.insert(i, id);
                }
            }
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use crate::world::{EntityKind, Fnv};
    use sta_content::{ContentKey, MoveStats};
    use sta_core::PlayerId;

    fn f(v: i32) -> Fixed {
        Fixed::from_int(v)
    }
    fn at(x: i32, z: i32) -> Vec3 {
        Vec3 {
            x: f(x),
            y: Fixed::ZERO,
            z: f(z),
        }
    }
    /// A random integer in `-range..range`.
    fn rnd(rng: &mut Rng, range: i32) -> i32 {
        (rng.next_u64() % (2 * range as u64)) as i32 - range
    }
    fn scatter(seed: u64, n: u32, range: i32) -> Vec<Body> {
        let mut rng = Rng::new(seed);
        (1..=n)
            .map(|i| Body {
                id: EntityId(i),
                pos: at(rnd(&mut rng, range), rnd(&mut rng, range)),
                radius: f(1 + (rng.next_u64() % 4) as i32),
                movable: !rng.next_u64().is_multiple_of(5),
            })
            .collect()
    }
    /// Brute force pairs, the thing the grid must equal.
    fn brute(bodies: &[Body]) -> Vec<(EntityId, EntityId)> {
        let mut out = Vec::new();
        for a in bodies {
            for b in bodies.iter().filter(|b| b.id > a.id) {
                if overlaps(a, b) {
                    out.push((a.id, b.id));
                }
            }
        }
        out
    }

    #[test]
    fn grid_pairs_match_brute_force() {
        for seed in 1..40 {
            let bodies = scatter(seed, 120, 60);
            for cell in [1, 3, 6] {
                let mut want = brute(&bodies);
                want.sort();
                assert_eq!(
                    Grid::build(&bodies, cell).pairs(),
                    want,
                    "seed {seed} cell {cell}"
                );
            }
        }
    }

    #[test]
    fn grid_ignores_input_order() {
        for seed in 1..20 {
            let mut bodies = scatter(seed, 80, 40);
            let forward = Grid::build(&bodies, 3);
            bodies.reverse();
            let backward = Grid::build(&bodies, 3);
            assert_eq!(forward.pairs(), backward.pairs());
            assert_eq!(separate(&forward), separate(&backward));
        }
    }

    #[test]
    fn query_matches_brute_force_with_negative_coordinates() {
        let bodies = scatter(7, 150, 80);
        let grid = Grid::build(&bodies, 4);
        let mut rng = Rng::new(99);
        for _ in 0..200 {
            let probe = Body {
                id: EntityId::NONE,
                pos: at(rnd(&mut rng, 90), rnd(&mut rng, 90)),
                radius: f(1 + (rng.next_u64() % 12) as i32),
                movable: false,
            };
            let want: Vec<_> = bodies
                .iter()
                .filter(|b| overlaps(&probe, b))
                .map(|b| b.id)
                .collect();
            assert_eq!(grid.query(probe.pos, probe.radius), want);
        }
    }

    #[test]
    fn touching_is_not_overlap() {
        let bodies = [
            Body {
                id: EntityId(1),
                pos: at(0, 0),
                radius: f(2),
                movable: true,
            },
            Body {
                id: EntityId(2),
                pos: at(5, 0),
                radius: f(3),
                movable: true,
            },
        ];
        assert!(Grid::build(&bodies, 3).pairs().is_empty());
    }

    #[test]
    fn separation_of_a_pair_is_symmetric() {
        let bodies = [
            Body {
                id: EntityId(1),
                pos: at(0, 0),
                radius: f(3),
                movable: true,
            },
            Body {
                id: EntityId(2),
                pos: at(4, 0),
                radius: f(3),
                movable: true,
            },
        ];
        let s = separate(&Grid::build(&bodies, 3));
        assert_eq!(
            s,
            vec![
                (EntityId(1), (f(-1), Fixed::ZERO)),
                (EntityId(2), (f(1), Fixed::ZERO))
            ]
        );
    }

    #[test]
    fn coincident_bodies_split_by_id() {
        let bodies = [
            Body {
                id: EntityId(3),
                pos: at(5, 5),
                radius: f(1),
                movable: true,
            },
            Body {
                id: EntityId(9),
                pos: at(5, 5),
                radius: f(1),
                movable: true,
            },
        ];
        let s = separate(&Grid::build(&bodies, 3));
        assert!(s[0].1.0 < Fixed::ZERO && s[1].1.0 > Fixed::ZERO);
    }

    #[test]
    fn immovable_bodies_stay_and_movable_take_it_all() {
        let bodies = [
            Body {
                id: EntityId(1),
                pos: at(0, 0),
                radius: f(3),
                movable: false,
            },
            Body {
                id: EntityId(2),
                pos: at(4, 0),
                radius: f(3),
                movable: true,
            },
        ];
        let s = separate(&Grid::build(&bodies, 3));
        assert_eq!(s, vec![(EntityId(2), (f(2), Fixed::ZERO))]);
    }

    #[test]
    fn solids_push_out_to_the_surface() {
        let sphere = Solid::Sphere {
            centre: at(0, 0),
            radius: f(10),
        };
        assert_eq!(
            push_from_solid(at(5, 0), f(1), &sphere),
            (f(6), Fixed::ZERO)
        );
        assert_eq!(push_from_solid(at(20, 0), f(1), &sphere), NO_SHIFT);
        let b = Solid::Box {
            min: at(-10, -10),
            max: at(10, 10),
        };
        assert_eq!(push_from_solid(at(9, 0), f(1), &b), (f(2), Fixed::ZERO));
        assert_eq!(push_from_solid(at(0, -9), f(1), &b), (Fixed::ZERO, f(-2)));
        assert_eq!(push_from_solid(at(12, 0), f(1), &b), NO_SHIFT);
    }

    /// The quick reject never drops a body that touches, and drops one well off the outline.
    #[test]
    fn a_body_beyond_an_ellipse_touches_nothing() {
        let k = Fixed::ONE / f(5);
        for heading in [(Fixed::ZERO, Fixed::ONE), (k * f(3), k * f(4)), (k * f(-4), k * f(3))] {
            let e = Ellipse { centre: at(7, -20), radii: (f(40), f(15)), heading };
            let mut beyond = 0;
            for x in -60..=60 {
                for z in -60..=60 {
                    let p = at(7 + x, z - 20);
                    if beyond_ellipse(p, f(5), &e) {
                        beyond += 1;
                        assert!(centre_line_contact(p, f(5), &e).is_none_or(|(distance, contact)| distance >= contact), "{x} {z}");
                    }
                }
            }
            assert_eq!(beyond, 121 * 121 - 93 * 93);
        }
    }

    /// The quick answers are those of the contact along the centre line, on long, short, small and
    /// large ellipses and close to their outlines above all.
    #[test]
    fn a_body_is_clear_of_an_ellipse_as_the_centre_line_says() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut below = |n: i64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 1) as i64 % n
        };
        let one = Fixed::ONE.to_bits();
        let (mut quick, mut clear) = (0, 0);
        for round in 0..200_000 {
            let size = [40, 400, 4_000, 60_000][round % 4] * one;
            let mut axis = || Fixed::from_bits(if round % 3 == 0 { below(size) >> 32 << 32 } else { below(size) });
            let radii = (axis(), axis());
            let turned = (Fixed::from_int(3) / f(5), Fixed::from_int(4) / f(5));
            let e = Ellipse { centre: at(700, -300), radii, heading: [(Fixed::ZERO, Fixed::ONE), turned][round / 4 % 2] };
            let radius = Fixed::from_bits(below(200 * one));
            // Out from the centre to the contact, and up to two units to either side of it.
            let (dx, dz) = (Fixed::from_bits(below(2 * size) - size), Fixed::from_bits(below(2 * size) - size));
            let far = Vec3 { x: e.centre.x + dx, y: Fixed::ZERO, z: e.centre.z + dz };
            let mut points = vec![far];
            if let Some((distance, contact)) = centre_line_contact(far, radius, &e).filter(|c| c.0 > 0) {
                let near = contact + i128::from(below(4 * one) - 2 * one);
                let to = |d: Fixed| Fixed::from_bits((i128::from(d.to_bits()) * near / distance) as i64);
                points.push(Vec3 { x: e.centre.x + to(dx), y: Fixed::ZERO, z: e.centre.z + to(dz) });
            }
            for p in points {
                let exact = centre_line_contact(p, radius, &e).is_none_or(|(distance, contact)| distance >= contact);
                assert_eq!(clear_of_ellipse(p, radius, &e), exact, "{p:?} {radius:?} {e:?}");
                assert_eq!(clear_along_centre_line(p, radius, &e), exact, "{p:?} {radius:?} {e:?}");
                quick += u32::from(by_circles(p, radius, &e).is_some());
                clear += u32::from(exact);
            }
        }
        assert!(quick > 100_000 && (100_000..300_000).contains(&clear), "{quick} {clear}");
    }

    /// A disc leaves an ellipse along the line from its centre, to the outline grown by its
    /// radius; a turned ellipse is pushed in its own axes.
    #[test]
    fn ellipses_push_out_along_the_centre_line() {
        #![allow(clippy::disallowed_methods)] // the reference distance in floats
        // Equal to a few bits: the push goes through the ellipse's unit-circle coordinates.
        let close = |(dx, dz): (Fixed, Fixed), (x, z): (i32, i32)| {
            let hair = Fixed::from_bits(1 << 12);
            (dx - f(x)).abs() < hair && (dz - f(z)).abs() < hair
        };
        let ahead = Ellipse { centre: at(10, 0), radii: (f(30), f(12)), heading: (Fixed::ZERO, Fixed::ONE) };
        assert!(close(push_from_ellipse(at(20, 0), f(5), &ahead), (25, 0)));
        assert!(close(push_from_ellipse(at(10, -3), f(5), &ahead), (0, -14)));
        assert_eq!(push_from_ellipse(at(46, 0), f(5), &ahead), NO_SHIFT);
        assert_eq!(push_from_ellipse(at(10, 18), f(5), &ahead), NO_SHIFT);
        // Between the axes: afterwards the outline's own distance plus the body from the centre,
        // along the centre line.
        let (dx, dz) = push_from_ellipse(at(20, 4), f(5), &ahead);
        let (x, z) = ((f(10) + dx).to_f32() as f64, (f(4) + dz).to_f32() as f64);
        let outline = (1.0f64 + 0.16).sqrt() / ((0.4f64 / 12.0).powi(2) + (1.0f64 / 30.0).powi(2)).sqrt();
        assert!(((x * x + z * z).sqrt() - (outline + 5.0)).abs() < 1e-5, "{x} {z}");
        assert!(((f(4) + dz) / (f(10) + dx) - Fixed::from_f64(0.4)).abs() < Fixed::from_f64(1e-6));
        assert!(clear_of_ellipse(Vec3 { x: f(20) + dx, y: Fixed::ZERO, z: f(4) + dz }, f(5), &ahead));
        // Dead centre: out along the ellipse's x axis by its semi-axis and the body.
        assert!(close(push_from_ellipse(at(10, 0), f(5), &ahead), (35, 0)));
        // A long outline: at 45 degrees the outline lies about 70 from the centre, so a body of
        // 50 touches at about 120; the outline grown by the body on both axes would reach about
        // 138 there. A body at 130 is clear.
        let long = Ellipse { centre: at(0, 0), radii: (f(400), f(50)), heading: (Fixed::ZERO, Fixed::ONE) };
        assert!(clear_of_ellipse(at(92, 92), f(50), &long));
        assert_eq!(push_from_ellipse(at(92, 92), f(50), &long), NO_SHIFT);
        assert!(!clear_of_ellipse(at(80, 80), f(50), &long));
        // Facing +x: the ellipse's own x runs along the world's -z.
        let east = Ellipse { heading: (Fixed::ONE, Fixed::ZERO), ..ahead };
        assert!(close(push_from_ellipse(at(10, -10), f(5), &east), (0, -25)));
        assert!(close(push_from_ellipse(at(13, 0), f(5), &east), (14, 0)));
        assert!(close(push_from_shape(at(20, 0), f(5), &Shape::Ellipse(ahead)), (25, 0)));
    }

    /// A squared separation beyond 2^31 does not fit a `Fixed`: it must not
    /// wrap round to a small or negative number and pull a far solid near.
    #[test]
    fn far_solids_do_not_push() {
        let sphere = Solid::Sphere {
            centre: at(0, 0),
            radius: f(10),
        };
        // One axis past the wrap (negative before), a whole turn (zero), and
        // two axes that only wrap when summed.
        for p in [at(50_000, 0), at(0, -65_536), at(40_000, 40_000)] {
            assert_eq!(push_from_solid(p, f(1), &sphere), NO_SHIFT, "{p:?}");
        }
        // A reach that large still pushes what is inside it, by the true depth.
        let huge = Solid::Sphere {
            centre: at(0, 0),
            radius: f(60_000),
        };
        assert_eq!(
            push_from_solid(at(50_000, 0), f(1), &huge),
            (f(10_001), Fixed::ZERO)
        );
        assert_eq!(push_from_solid(at(70_000, 0), f(1), &huge), NO_SHIFT);
    }

    fn world(seed: u64, n: u32, range: i32) -> (Entities, Table<Fixed>) {
        let mut ents = Entities::new();
        let mut radii = Table::new();
        for b in scatter(seed, n, range) {
            let kind = if b.movable {
                EntityKind::Craft
            } else {
                EntityKind::Station
            };
            let heading = (Fixed::ZERO, Fixed::ONE);
            let id = ents.spawn(Entity::new(
                kind,
                ContentKey::NONE,
                PlayerId(0),
                b.pos,
                heading,
                MoveStats::from_f32(1.0, 1.0, 1.0, 1.0, 1.0),
            ));
            radii.insert(id, b.radius);
        }
        (ents, radii)
    }
    fn movable(e: &Entity) -> bool {
        e.kind == EntityKind::Craft
    }
    fn digest(e: &Entities) -> u64 {
        let mut h = Fnv::new();
        e.hash_into(&mut h);
        h.0
    }
    fn overlap_count(e: &Entities, radii: &Table<Fixed>) -> usize {
        let bodies: Vec<Body> = e
            .iter()
            .map(|u| Body {
                id: u.id,
                pos: u.pos,
                radius: *radii.get(u.id).unwrap(),
                movable: movable(u),
            })
            .collect();
        Grid::build(&bodies, 3).pairs().len()
    }

    #[test]
    fn resolve_clears_a_planet_and_never_moves_immovables() {
        for seed in 1..15 {
            let (mut ents, radii) = world(seed, 60, 50);
            let fixed_before: Vec<_> = ents.iter().filter(|e| !movable(e)).map(|e| e.pos).collect();
            let planet = Solid::Sphere {
                centre: at(10, 10),
                radius: f(12),
            };
            resolve(&mut ents, &radii, movable, &[planet], 3, 8);
            let fixed_after: Vec<_> = ents.iter().filter(|e| !movable(e)).map(|e| e.pos).collect();
            assert_eq!(fixed_before, fixed_after);
            for e in ents.iter().filter(|e| movable(e)) {
                // Neighbours can shove a unit back in between passes; allow a sliver.
                let (px, pz) = push_from_solid(e.pos, *radii.get(e.id).unwrap(), &planet);
                assert!(
                    px.abs() + pz.abs() <= Fixed::from_f64(0.5),
                    "seed {seed} unit {:?}",
                    e.id
                );
            }
        }
    }

    #[test]
    fn resolve_leaves_units_outside_a_box() {
        let (mut ents, radii) = world(4, 40, 30);
        let region = Solid::Box {
            min: at(-10, -10),
            max: at(10, 10),
        };
        resolve(&mut ents, &radii, movable, &[region], 3, 1);
        for e in ents.iter().filter(|e| movable(e)) {
            let ((x, z), r) = ((e.pos.x, e.pos.z), *radii.get(e.id).unwrap());
            let inside = x > f(-10) - r && x < f(10) + r && z > f(-10) - r && z < f(10) + r;
            // A pass may push a unit out one side into a neighbour, but never
            // leaves it strictly inside the box proper.
            assert!(!(x > f(-10) && x < f(10) && z > f(-10) && z < f(10)) || !inside);
        }
    }

    #[test]
    fn resolve_does_not_add_overlaps() {
        for seed in 1..15 {
            let (mut ents, radii) = world(seed, 80, 200);
            let before = overlap_count(&ents, &radii);
            resolve(&mut ents, &radii, movable, &[], 3, 16);
            assert!(overlap_count(&ents, &radii) <= before, "seed {seed}");
        }
    }

    fn run_500() -> Vec<u64> {
        let (mut ents, radii) = world(500, 500, 120);
        let planet = Solid::Sphere {
            centre: at(0, 0),
            radius: f(15),
        };
        (0..10)
            .map(|_| {
                resolve(&mut ents, &radii, movable, &[planet], 3, 4);
                digest(&ents)
            })
            .collect()
    }

    #[test]
    fn digest_is_stable_with_500_units() {
        let a = run_500();
        assert_eq!(a, run_500());
        assert_ne!(a[0], a[9], "separation should still be changing things");
        // Pinned: any change to arithmetic or order shows here.
        assert_eq!(a[9], PINNED_500, "got {:#x}", a[9]);
    }

    /// Digest of the 500-unit run after ten resolves.
    const PINNED_500: u64 = 0xddb1_45e8_3fa4_fccb;
}
