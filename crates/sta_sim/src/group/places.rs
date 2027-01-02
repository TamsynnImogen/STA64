//! The places at the goal of one order's clusters (ADR 0011 G1), kept apart: STA64's own rule, Armada II family.
//!
//! The slots inside a cluster grow with the craft (G3), the distance between the clusters does not, so the places of
//! two clusters of large craft can overlap, seen from above. Such craft do not come to rest touching, but they hold
//! each other off, and some never finish the move. So where the places of two clusters would overlap by the body
//! radius of their craft, the later cluster is moved further out along the same line, or to the other side of the
//! ordered point, until they do not; with no free place nearby it keeps its own. Nearby is at most [`REACHES`]
//! from the ordered point: whoever orders ships to a point expects them there.

use sta_core::{Fixed, Vec3};

use super::formation_move::flat_dist_xz;
use super::unit_vec_xz;
use crate::Sim;
use crate::nav::GoalGround;

/// How far apart the points are that the search tries, in units (STA64's tuning).
const STEP: i32 = 20;

/// How far from the ordered point a cluster is moved at most, in reaches (centre to the edge of the outermost
/// place) of the widest cluster so far (STA64's tuning: three clusters find room in open space).
const REACHES: (i32, i32) = (7, 2);

/// The places given out so far at the goal of one order.
#[derive(Default)]
pub(super) struct Places {
    /// Each with the body radius of its craft.
    taken: Vec<(Vec3, Fixed)>,
    /// What a goal must keep clear of; made when the first cluster has to move.
    ground: Option<GoalGround>,
    /// The widest cluster's reach.
    reach: Fixed,
}

pub(super) fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

impl Places {
    /// The destination of the next cluster, whose craft come to rest at `places` relative to it (with
    /// their body radii): `dest`, or where a place would overlap one of an earlier cluster the nearest
    /// free point on the line through `dest` and the ordered point `to`, further out or on the other
    /// side of `to` (`right`: which way that is for a cluster on `to` itself), no farther from `to` than
    /// [`REACHES`]; with nothing free there `dest` stands.
    /// `keeps`: what the order's craft keep ([`Sim::route_keeps`]).
    pub(super) fn settle(&mut self, sim: &mut Sim, dest: Vec3, to: Vec3, right: (Fixed, Fixed), places: &[(Vec3, Fixed)], keeps: crate::nav::Keeps) -> Vec3 {
        let reach = places.iter().map(|&(p, r)| flat_dist_xz(p, Vec3::ZERO) + r).fold(Fixed::ZERO, Fixed::max);
        self.reach = self.reach.max(reach);
        let dest = self.free(sim, dest, to, right, places, keeps).unwrap_or(dest);
        self.taken.extend(places.iter().map(|&(p, r)| (add(dest, p), r)));
        dest
    }

    fn free(&mut self, sim: &mut Sim, dest: Vec3, to: Vec3, right: (Fixed, Fixed), places: &[(Vec3, Fixed)], keeps: crate::nav::Keeps) -> Option<Vec3> {
        let overlaps = |taken: &[(Vec3, Fixed)], dest: Vec3| {
            places.iter().any(|&(p, r)| taken.iter().any(|&(other, reach)| flat_dist_xz(add(dest, p), other) < r + reach))
        };
        if !overlaps(&self.taken, dest) {
            return Some(dest);
        }
        let ground = self.ground.get_or_insert_with(|| sim.goal_ground());
        let limit = self.reach * Fixed::from_int(REACHES.0) / Fixed::from_int(REACHES.1);
        let (ox, oz) = unit_vec_xz(dest.x - to.x, dest.z - to.z).unwrap_or(right);
        let out = flat_dist_xz(dest, to);
        let steps = (limit.to_bits() / Fixed::from_int(STEP).to_bits()) as i32;
        (1..=steps)
            .map(|k| Fixed::from_int(k * STEP))
            .flat_map(|shift| [out + shift, -shift])
            .filter(|off| off.abs() <= limit)
            .map(|off| Vec3 { x: to.x + ox * off, y: dest.y, z: to.z + oz * off })
            .find(|&d| !overlaps(&self.taken, d) && places.iter().all(|&(p, r)| sim.goal_is_clear(ground, add(d, p), to, r, keeps)))
    }
}
