//! The map's nebulae and Armada I asteroid footprints, kept from tick to tick while the content,
//! the regions they come from and the nebulae removed stay the same (a memo in
//! [`Cache`](super::Cache), outside the digest and snapshots), with buckets that let the per-unit
//! tests skip far nebulae.
//!
//! The buckets only ever skip a nebula the exact test would refuse: every answer is the one a
//! scan of all of them gives.

use std::sync::{Arc, Mutex};

use sta_content::{ContentDb, Region};
use sta_core::{Fixed, Vec3};

use super::grid::{BLOCKED, Hazard, ceil_units, floor_units};
use super::{Nebula, Speeds, circle, inside, segment_near};
use crate::regions::state::{RegionState, RegionStates};
use crate::spatial::Solid;

/// Whole-unit extent `(min x, min z, max x, max z)`, as [`super::frame`] grows the grid by.
pub(super) type Extent = (i64, i64, i64, i64);

pub(crate) struct NebulaPlan {
    /// Held so that its address, which identifies it, cannot be reused by other content.
    content: Option<Arc<ContentDb>>,
    regions: Vec<Region>,
    /// The rows of the nebulae removed when it was built, which are all the planned cover depends
    /// on (a nebula only moved is planned where the map placed it): a removal rebuilds it, a move
    /// does not.
    removed: Vec<(u32, RegionState)>,
    nebulae: Vec<Nebula>,
    /// The nebula hazards followed by asteroid planner footprints.
    pub(super) hazards: Arc<[Hazard]>,
    /// The extent of `hazards` (none without any).
    pub(super) extent: Option<Extent>,
    /// `None`: every test scans all nebulae.
    buckets: Option<Buckets>,
    /// The nebulae that end a cloak or a tow and are costed by time
    /// ([`NebulaRule::Time`](super::NebulaRule::Time)), with what they end, as a craft that has it
    /// ([`Keeps`]) pays them: at the danger cost where they act, at [`MARGIN`] of it over the rest of
    /// their radius times the safety coefficient (the [`Nebula::hazard`]).
    /// Every other craft does not see them here.
    enders: Vec<(Keeps, Nebula)>,
    /// Whether some nebula's time cost depends on a craft's own speeds
    /// ([`NebulaRule::speed_dependent`](super::NebulaRule::speed_dependent)).
    speed_dependent: bool,
    /// `hazards` as costed for craft of given speeds and [`Keeps`] ([`NebulaPlan::hazards_for`]),
    /// most recent first; equal lists share one allocation, so craft of different speeds whose
    /// costs agree share their grids. A memo: every answer is the one a fresh build gives.
    for_speeds: Mutex<Vec<(Costed, Arc<[Hazard]>)>>,
}

/// What a craft, or its group, has running that some nebulae end for good, so that leaving the
/// nebula does not undo it: its route keeps out of those as danger ([`Sim::route_keeps`](crate::Sim::route_keeps)).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Keeps {
    /// A cloak, full or engaging (`disableCloak`; ADR 0011, "Cloaked craft keep out of nebulae that decloak them").
    pub(crate) cloak: bool,
    /// A tow: a tractor beam on another unit (`disableWeapons`).
    pub(crate) tow: bool,
}

impl Keeps {
    /// Whether a craft that keeps `self` loses some of it to a nebula that ends `ended`.
    fn loses(self, ended: Keeps) -> bool {
        self.cloak && ended.cloak || self.tow && ended.tow
    }

    pub(crate) fn any(self) -> bool {
        self.cloak || self.tow
    }

    pub(super) fn or(self, other: Keeps) -> Keeps {
        Keeps { cloak: self.cloak || other.cloak, tow: self.tow || other.tow }
    }
}

/// What [`NebulaPlan::hazards_for`] costs the hazards for: a craft's speeds and what it keeps.
type Costed = (Speeds, Keeps);

/// What the safety margin round a nebula that ends something ([`Keeps`]) costs: this share of the danger cost.
/// A craft inside the margin flies out or along it rather than across the nebula (the way round inside it is less
/// than twice as long as the way across), and the margin is still dearer than any way round.
pub(super) const MARGIN: u32 = 4;

/// How far outside its radius a nebula can act on a craft: it acts on the cells whose centre it covers, so up to
/// half a cell's diagonal (rounded up).
fn touch() -> Fixed {
    Fixed::from_int(crate::nebula::CELL * 3 / 4)
}

/// What a craft that loses something to the nebula `n` of [`NebulaPlan::enders`] pays for it: the margin, and
/// the danger cost where it acts.
fn danger(n: &Nebula) -> [Hazard; 2] {
    let acts = match n.core {
        Solid::Sphere { centre, radius } => Solid::Sphere { centre, radius: radius + touch() },
        solid => solid,
    };
    [n.hazard, Hazard { shape: acts, cost: n.hazard.cost.saturating_mul(MARGIN) }]
}

/// How many speed sets [`NebulaPlan::hazards_for`] keeps.
const SPEED_SETS: usize = 16;

fn union(a: Extent, b: Extent) -> Extent {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

impl NebulaPlan {
    pub(super) fn new<'a>(content: Option<Arc<ContentDb>>, regions: impl Iterator<Item = &'a Region>, states: &RegionStates, nebulae: Vec<Nebula>, enders: Vec<(Keeps, Nebula)>, asteroids: Vec<Hazard>) -> NebulaPlan {
        let hazards: Arc<[Hazard]> = nebulae.iter().map(|n| n.hazard).chain(asteroids).collect();
        let extent = hazards.iter().map(hazard_extent).reduce(union);
        let buckets = Buckets::new(&nebulae);
        let speed_dependent = nebulae.iter().any(|n| n.rule.speed_dependent());
        NebulaPlan { content, regions: regions.cloned().collect(), removed: removed(states).collect(), nebulae, hazards, extent, buckets, enders, speed_dependent, for_speeds: Mutex::new(Vec::new()) }
    }

    /// Whether nothing is planned round, for any craft.
    pub(super) fn is_empty(&self) -> bool {
        self.hazards.is_empty() && self.enders.is_empty()
    }

    /// The extent a craft's grid is grown by: that of the hazards it sees.
    pub(super) fn extent_for(&self, keeps: Keeps) -> Option<Extent> {
        self.extent.into_iter().chain(self.dangers(keeps).map(|h| hazard_extent(&h))).reduce(union)
    }

    /// The nebulae a craft that `keeps` something stays out of besides the others, as danger.
    pub(super) fn ending(&self, keeps: Keeps) -> impl Iterator<Item = &Nebula> {
        self.enders.iter().filter(move |(ended, _)| keeps.loses(*ended)).map(|(_, n)| n)
    }

    /// What the nebulae of [`NebulaPlan::ending`] cost that craft.
    pub(super) fn dangers(&self, keeps: Keeps) -> impl Iterator<Item = Hazard> {
        self.ending(keeps).flat_map(danger)
    }

    /// [`KeepOut::ends_at`](super::KeepOut::ends_at).
    pub(super) fn ends_at(&self, p: Vec3, place: Vec3, keeps: Keeps) -> bool {
        self.ending(keeps).any(|n| inside(p, &n.hazard.shape) && !inside(place, &n.core))
    }

    /// Whether some nebula matters only to craft that keep something.
    pub(super) fn has_enders(&self) -> bool {
        !self.enders.is_empty()
    }

    /// The hazards as a craft flying at `speeds` pays them: [`NebulaPlan::hazards`] but for the
    /// nebulae whose time cost depends on its speeds, costed for it (open space `default`), and,
    /// for a craft that `keeps` something, with the nebulae that end it as danger (the
    /// dearest hazard over a cell sets its cost, so the danger outweighs their time cost).
    pub(super) fn hazards_for(&self, speeds: Speeds, default: u32, keeps: Keeps) -> Arc<[Hazard]> {
        let keeps = if self.ending(keeps).next().is_some() { keeps } else { Keeps::default() };
        if !self.speed_dependent && !keeps.any() {
            return Arc::clone(&self.hazards);
        }
        let key = (speeds, keeps);
        let mut memo = self.for_speeds.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(i) = memo.iter().position(|(s, _)| *s == key) {
            let e = memo.remove(i);
            memo.insert(0, e.clone());
            return e.1;
        }
        let profile = self.content.as_deref().map_or(sta_content::Profile::Native, |db| db.profile());
        let built: Vec<Hazard> = self
            .nebulae
            .iter()
            .map(|n| match n.rule {
                rule @ super::NebulaRule::Time(_) if rule.speed_dependent() => Hazard { cost: super::rule_cost(&rule, n.hazard.cost, default, profile, Some(speeds)), ..n.hazard },
                _ => n.hazard,
            })
            .chain(self.asteroids().iter().copied())
            .chain(self.dangers(keeps))
            .collect();
        let shared = if *built == *self.hazards {
            Arc::clone(&self.hazards)
        } else {
            memo.iter().find(|(_, h)| **h == *built).map_or_else(|| built.into(), |(_, h)| Arc::clone(h))
        };
        memo.insert(0, (key, Arc::clone(&shared)));
        memo.truncate(SPEED_SETS);
        shared
    }

    pub(super) fn holds<'a>(&self, content: Option<&Arc<ContentDb>>, regions: impl Iterator<Item = &'a Region>, states: &RegionStates) -> bool {
        let same = match (&self.content, content) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        same && self.removed.iter().copied().eq(removed(states)) && self.regions.iter().eq(regions)
    }

    fn asteroids(&self) -> &[Hazard] {
        &self.hazards[self.nebulae.len()..]
    }

    /// Whether the leg `p`-`goal` of a craft of `body` passes, within its contact distance, a
    /// hazard (a nebula dearer than open space, `floor`, or one that blocks) that does not hold
    /// `goal`. The nebulae the goal lies in are flown into; every other hazard is planned round,
    /// whatever its cost against theirs (#1502). A craft that `keeps` something also plans round the
    /// nebulae that end it ([`NebulaPlan::ending`]) on the same terms, and clear of every cell they act on.
    pub(super) fn blocks(&self, p: Vec3, goal: Vec3, body: Fixed, floor: u32, keeps: Keeps) -> bool {
        if self.asteroids().iter().any(|h| {
            (h.cost == BLOCKED || h.cost > floor && !inside(goal, &h.shape)) && {
                let (centre, radius) = circle(&h.shape);
                segment_near(p, goal, centre, radius)
            }
        }) {
            return true;
        }
        let near = |n: &Nebula, room: Fixed| {
            hazard(n, floor) && !inside(goal, &n.core) && {
                let (c, r) = circle(&n.core);
                segment_near(p, goal, c, r + room)
            }
        };
        let test = |n: &Nebula| near(n, body);
        // One touch ends what the craft keeps, so this leg stays clear of everything such a nebula acts on.
        if self.ending(keeps).any(|n| near(n, body.max(touch()))) {
            return true;
        }
        let grow = ceil_units(body) as i128 + 2;
        let lo = |a: Fixed, b: Fixed| (floor_units(a).min(floor_units(b)) as i128 - grow) << 32;
        let hi = |a: Fixed, b: Fixed| (floor_units(a).max(floor_units(b)) as i128 + grow) << 32;
        let rect = (lo(p.x, goal.x), lo(p.z, goal.z), hi(p.x, goal.x), hi(p.z, goal.z));
        match self.buckets.as_ref().and_then(|b| b.visit(rect, |i| test(&self.nebulae[i as usize]))) {
            Some(found) => found,
            None => self.nebulae.iter().any(test),
        }
    }

    /// Whether `p` lies in the area planned round a hazard (as [`NebulaPlan::blocks`] has it;
    /// its extent times the safety coefficient, which a planned route keeps out of) whose own
    /// extent does not hold `anchor`; for a group that `keeps` something, the nebulae that end it
    /// count too.
    pub(super) fn keeps_out(&self, p: Vec3, anchor: Vec3, floor: u32, keeps: Keeps) -> bool {
        self.nebulae.iter().chain(self.ending(keeps)).any(|n| hazard(n, floor) && inside(p, &n.hazard.shape) && !inside(anchor, &n.core))
            || self.asteroids().iter().any(|h| (h.cost == BLOCKED || h.cost > floor) && inside(p, &h.shape) && !inside(anchor, &h.shape))
    }
}

/// The rows of the removed nebulae of `states`.
fn removed(states: &RegionStates) -> impl Iterator<Item = (u32, RegionState)> + '_ {
    states.rows().filter(|(_, r)| r.removed)
}

/// Whether `n` is a hazard: dearer than open space (`floor`), or blocking.
fn hazard(n: &Nebula, floor: u32) -> bool {
    n.hazard.cost == BLOCKED || n.hazard.cost > floor
}

/// The whole-unit extent [`super::frame`] adds for a hazard.
pub(super) fn hazard_extent(h: &Hazard) -> Extent {
    let (x0, z0, x1, z1) = match h.shape {
        Solid::Sphere { centre, radius } => (centre.x - radius, centre.z - radius, centre.x + radius, centre.z + radius),
        Solid::Box { min, max } => (min.x, min.z, max.x, max.z),
    };
    (floor_units(x0), floor_units(z0), ceil_units(x1), ceil_units(z1))
}

/// The nebulae bucketed in squares (XZ) by a rectangle round each that holds its own extent
/// and, grown by its radius and two units, the centre of its circle: every point `inside` it
/// and every leg `segment_near` it (grown by the craft's body and two units) meets that
/// rectangle.
struct Buckets {
    origin: (i128, i128),
    side: i128,
    width: i128,
    height: i128,
    /// Per bucket, row-major, indices into the nebulae.
    cells: Vec<Vec<u32>>,
    /// Entries in all buckets, to tell when a scan of all is cheaper.
    entries: usize,
    count: usize,
}

impl Buckets {
    /// Bits a coordinate may reach for the buckets to be used (no difference can wrap).
    const SAFE: i128 = 1 << 60;
    const SIDE: i128 = 64;

    fn new(nebulae: &[Nebula]) -> Option<Buckets> {
        let mut rects = Vec::with_capacity(nebulae.len());
        for n in nebulae {
            let (c, r) = circle(&n.core);
            if r.to_bits() < 0 {
                return None;
            }
            let reach = (ceil_units(r) as i128 + 2) << 32;
            let (cx, cz) = (c.x.to_bits() as i128, c.z.to_bits() as i128);
            let (mut x0, mut z0, mut x1, mut z1) = (cx - reach, cz - reach, cx + reach, cz + reach);
            match n.core {
                Solid::Sphere { centre, radius } => {
                    let r = (radius.to_bits() as i128).abs();
                    let (x, z) = (centre.x.to_bits() as i128, centre.z.to_bits() as i128);
                    (x0, z0, x1, z1) = (x0.min(x - r), z0.min(z - r), x1.max(x + r), z1.max(z + r));
                }
                Solid::Box { min, max } => {
                    let (a, b) = (min.x.to_bits() as i128, max.x.to_bits() as i128);
                    let (c, d) = (min.z.to_bits() as i128, max.z.to_bits() as i128);
                    (x0, z0, x1, z1) = (x0.min(a).min(b), z0.min(c).min(d), x1.max(a).max(b), z1.max(c).max(d));
                }
            }
            if [x0, z0, x1, z1].iter().any(|v| v.abs() > Self::SAFE) {
                return None;
            }
            rects.push((x0, z0, x1, z1));
        }
        if rects.is_empty() {
            return None;
        }
        let lo = rects.iter().fold((i128::MAX, i128::MAX), |a, r| (a.0.min(r.0), a.1.min(r.1)));
        let hi = rects.iter().fold((i128::MIN, i128::MIN), |a, r| (a.0.max(r.2), a.1.max(r.3)));
        let side = ((hi.0 - lo.0).max(hi.1 - lo.1) / Self::SIDE + 1).max(1);
        let (width, height) = ((hi.0 - lo.0) / side + 1, (hi.1 - lo.1) / side + 1);
        let mut cells = vec![Vec::new(); (width * height) as usize];
        let mut entries = 0;
        for (n, &(x0, z0, x1, z1)) in rects.iter().enumerate() {
            for j in (z0 - lo.1) / side..=(z1 - lo.1) / side {
                for i in (x0 - lo.0) / side..=(x1 - lo.0) / side {
                    cells[(j * width + i) as usize].push(n as u32);
                    entries += 1;
                }
            }
        }
        Some(Buckets { origin: lo, side, width, height, cells, entries, count: rects.len() })
    }

    /// Calls `f` for every nebula whose rectangle may meet `rect` (some more than once) until
    /// it returns true; `Some(true)` if it did. `None` when `rect` spans so many buckets that
    /// a scan of all is cheaper (nothing was called).
    fn visit(&self, rect: (i128, i128, i128, i128), mut f: impl FnMut(u32) -> bool) -> Option<bool> {
        let (x0, z0, x1, z1) = rect;
        if [x0, z0, x1, z1].iter().any(|v| v.abs() > Self::SAFE) {
            return None;
        }
        let clamp_x = |v: i128| ((v - self.origin.0).div_euclid(self.side)).clamp(-1, self.width);
        let clamp_z = |v: i128| ((v - self.origin.1).div_euclid(self.side)).clamp(-1, self.height);
        let (i0, i1) = (clamp_x(x0).max(0), clamp_x(x1).min(self.width - 1));
        let (j0, j1) = (clamp_z(z0).max(0), clamp_z(z1).min(self.height - 1));
        if i0 > i1 || j0 > j1 {
            return Some(false);
        }
        let spanned = ((i1 - i0 + 1) * (j1 - j0 + 1)) as usize;
        if spanned * self.entries > self.count * self.cells.len() {
            return None;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                for &n in &self.cells[(j * self.width + i) as usize] {
                    if f(n) {
                        return Some(true);
                    }
                }
            }
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: u64) -> impl FnMut() -> u64 {
        let mut s = seed;
        move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s >> 16
        }
    }

    fn at(x: i64, z: i64, frac: u64) -> Vec3 {
        Vec3 { x: Fixed::from_bits((x << 32) + (frac & 0xffff_ffff) as i64), y: Fixed::ZERO, z: Fixed::from_bits((z << 32) - (frac >> 8 & 0xffff_ffff) as i64) }
    }

    /// Spheres and boxes over a 20000-unit square, some blocked, some cheap.
    fn plan(seed: u64, count: usize) -> NebulaPlan {
        let mut next = rng(seed);
        let nebulae = (0..count)
            .map(|_| {
                let c = at((next() % 20000) as i64 - 10000, (next() % 20000) as i64 - 10000, next());
                let cost = [BLOCKED, 2, 300, 2000, 90000][(next() % 5) as usize];
                let core = if next().is_multiple_of(4) {
                    let (w, h) = ((next() % 900) as i64, (next() % 900) as i64);
                    Solid::Box { min: c, max: at(floor_units(c.x) + w, floor_units(c.z) + h, next()) }
                } else {
                    Solid::Sphere { centre: c, radius: Fixed::from_bits((next() % (700 << 32)) as i64) }
                };
                let shape = match core {
                    Solid::Sphere { centre, radius } => Solid::Sphere { centre, radius: radius * Fixed::from_bits(7730941133) },
                    b => b,
                };
                Nebula { hazard: Hazard { shape, cost }, core, rule: super::super::NebulaRule::Declared }
            })
            .collect();
        NebulaPlan::new(None, std::iter::empty(), &RegionStates::default(), nebulae, Vec::new(), Vec::new())
    }

    #[test]
    fn the_buckets_answer_as_a_scan_of_all_nebulae() {
        for seed in 0..6 {
            let plan = plan(seed, 300 + 200 * seed as usize);
            assert!(plan.buckets.is_some());
            let mut next = rng(1000 + seed);
            for _ in 0..3000 {
                let p = at((next() % 24000) as i64 - 12000, (next() % 24000) as i64 - 12000, next());
                // Mostly short legs, some across the map.
                let reach = if next().is_multiple_of(8) { 24000 } else { 1500 };
                let goal = at(floor_units(p.x) + (next() % (2 * reach)) as i64 - reach as i64, floor_units(p.z) + (next() % (2 * reach)) as i64 - reach as i64, next());
                let body = Fixed::from_int((next() % 300) as i32);
                let floor = [1, 100, 300][(next() % 3) as usize];
                let blocked = plan.nebulae.iter().any(|n| {
                    (n.hazard.cost == BLOCKED || n.hazard.cost > floor) && !inside(goal, &n.core) && {
                        let (c, r) = circle(&n.core);
                        segment_near(p, goal, c, r + body)
                    }
                });
                assert_eq!(plan.blocks(p, goal, body, floor, Keeps::default()), blocked, "{p:?} -> {goal:?}, body {body:?}");
            }
        }
    }

    #[test]
    fn the_extent_is_the_one_frame_adds() {
        let plan = plan(9, 200);
        let mut lo = (i64::MAX, i64::MAX);
        let mut hi = (i64::MIN, i64::MIN);
        for h in plan.hazards.iter() {
            let (x0, z0, x1, z1) = match h.shape {
                Solid::Sphere { centre, radius } => (centre.x - radius, centre.z - radius, centre.x + radius, centre.z + radius),
                Solid::Box { min, max } => (min.x, min.z, max.x, max.z),
            };
            lo = (lo.0.min(floor_units(x0)), lo.1.min(floor_units(z0)));
            hi = (hi.0.max(ceil_units(x1)), hi.1.max(ceil_units(z1)));
        }
        assert_eq!(plan.extent, Some((lo.0, lo.1, hi.0, hi.1)));
    }
}
