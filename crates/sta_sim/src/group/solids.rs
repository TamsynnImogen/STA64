//! Formation followers and solids (ADR 0011 G5, the solids rule; STA64's own, every profile).
//!
//! The leader plans on the grid of the group's largest body (G5), so its route is one every
//! member can fly, but a follower's slot offset can put its body into a solid the leader passes
//! beside: an asteroid field, a station or a planet on one side of a narrow gap. SIM-21 then
//! pushes the follower off the solid, round whichever side its own position favours, and the
//! group splits or a follower is held against the solid.
//!
//! The rule: a follower whose slot lane ahead (its slot beside the leader, carried a short way
//! along the leader's leg) or whose way back to that slot comes within its body of a solid
//! follows the leader's track instead. Left to the leader are only its berth and a solid it is
//! inside (the station it is leaving): a solid it merely passes close to, at one side of the
//! gap, still counts, so the rule does not flicker as the leader grazes it. The follower steers
//! at a point on the leader's leg a little ahead of itself and is paced to its place in the file,
//! on the leader's leg at its slot's distance (behind the leader, or ahead of it for a slot
//! ahead of the leader), so the members file through; one whose leg to its point crosses a solid
//! plans the leg (`Sim::route_formation_followers`). Nothing is stored: every tick the rule is
//! judged afresh, so a follower returns to its slot as soon as the lane and its way back
//! are clear. In a group move the rule is applied once, to the shifted route taken when the order
//! is given: a point on the way that puts the follower's body into a solid the leader's point is
//! clear of is left out, as one in a hazard nebula is (#1543).
//!
//! What is not moved (as the nebula rule, #1543): the slot at the destination, so a member
//! whose destination slot touches a solid still flies to it as before, and slots while the
//! leader has no move order.
//!
//! Evidence: STA64's own. The originals plan without the mover's size and leave followers to
//! their steering (read from the executables, static); nothing here is measured.
//!
//! Cost per tick: for each formation follower while its leader moves, two segment tests and a
//! point test against every solid (`O(followers × solids)`, integer arithmetic), plus one point
//! test per solid and group for the leader's exemptions. It reads the tick's collision solids,
//! which the step builds once anyway; nothing runs unless a formation group's leader moves. A filing
//! follower whose leg is blocked plans it on the cached grid of its own body (SIM-23). A group
//! move pays two point tests per shifted point and solid, once, when the order is given.

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::avoid::Obstacle;
use crate::group::unit_vec_xz;
use crate::nav::{ceil_units, floor_units, segment_near};
use crate::spatial::{Solid, push_from_solid};

/// A follower filing behind its leader this tick: read by the pace caps of the same step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trail {
    pub(crate) follower: EntityId,
    pub(crate) leader: EntityId,
    /// Its place in the file: on the leader's leg, its slot's distance behind the leader.
    pub(crate) point: Vec3,
    /// The leader's leg direction (unit, XZ).
    pub(crate) dir: (Fixed, Fixed),
}

/// The solids formation followers keep their bodies out of: the collision solids (SIM-21's).
pub(crate) struct Lanes<'a>(&'a [Obstacle]);

/// A formation follower's slot this tick, as [`Lanes::follow`] judges it.
pub(crate) struct Slot {
    pub(crate) follower: EntityId,
    pub(crate) pos: Vec3,
    /// Its berth, which it may enter.
    pub(crate) dock: Option<EntityId>,
    /// Body radius: the clearance kept from solids.
    pub(crate) body: Fixed,
    /// The follower's aim-ahead distance (`path_lead`).
    pub(crate) lead: Fixed,
    /// Its offset from the leader, rotated into the formation heading.
    pub(crate) offset: Vec3,
    /// Its slot point: the leader's aim point (or destination) plus the offset.
    pub(crate) point: Vec3,
}

/// The leader as [`Lanes::follow`] needs it.
pub(crate) struct Lead {
    pub(crate) id: EntityId,
    pub(crate) pos: Vec3,
    /// The solids the rule leaves to the leader ([`Lanes::exempt`]), as indices.
    pub(crate) exempt: Vec<usize>,
    /// The point it flies at this tick: a planner's aim point or its destination.
    pub(crate) anchor: Vec3,
    /// Whether `anchor` is the destination (the leader is on its last leg).
    pub(crate) last_leg: bool,
}

fn add(a: Vec3, dir: (Fixed, Fixed), s: Fixed) -> Vec3 {
    Vec3 { x: a.x + dir.0 * s, y: a.y, z: a.z + dir.1 * s }
}

fn along(p: Vec3, from: Vec3, dir: (Fixed, Fixed)) -> Fixed {
    (p.x - from.x) * dir.0 + (p.z - from.z) * dir.1
}

fn flat_len(v: Vec3) -> Fixed {
    crate::group::formation_move::flat_dist_xz(Vec3::ZERO, Vec3 { y: Fixed::ZERO, ..v })
}

/// Whether `p` is within `clearance` of `solid` (XZ).
fn point_near(p: Vec3, solid: &Solid, clearance: Fixed) -> bool {
    push_from_solid(p, clearance, solid) != (Fixed::ZERO, Fixed::ZERO)
}

/// Whether the segment `a`-`b` comes within `clearance` of `solid` (XZ), exact in whole units
/// and conservative by a unit: a sphere by its circle grown by `clearance`; a box by the box
/// grown by `clearance` on every side with square corners, so near a corner a leg up to about
/// 0.41 × `clearance` farther off than the true rounded clearance still counts.
fn leg_near(a: Vec3, b: Vec3, solid: &Solid, clearance: Fixed) -> bool {
    match *solid {
        Solid::Sphere { centre, radius } => segment_near(a, b, centre, radius + clearance),
        Solid::Box { min, max } => {
            let grow = ceil_units(clearance) as i128 + 1;
            let (lo_x, hi_x) = (floor_units(min.x) as i128 - grow, ceil_units(max.x) as i128 + grow);
            let (lo_z, hi_z) = (floor_units(min.z) as i128 - grow, ceil_units(max.z) as i128 + grow);
            let u = |v: Fixed| floor_units(v) as i128;
            let (ax, az, bx, bz) = (u(a.x), u(a.z), u(b.x), u(b.z));
            if ax.max(bx) < lo_x || ax.min(bx) > hi_x || az.max(bz) < lo_z || az.min(bz) > hi_z {
                return false;
            }
            // The box's corners all on one side of the segment's line: apart.
            let (dx, dz) = (bx - ax, bz - az);
            let side = |x: i128, z: i128| dx * (z - az) - dz * (x - ax);
            let k = [side(lo_x, lo_z), side(lo_x, hi_z), side(hi_x, lo_z), side(hi_x, hi_z)];
            !(k.iter().all(|&s| s > 0) || k.iter().all(|&s| s < 0))
        }
    }
}

impl<'a> Lanes<'a> {
    /// The rule over this tick's collision solids (`Sim::obstacles`), or `None` when there are
    /// none.
    pub(crate) fn new(solids: &'a [Obstacle]) -> Option<Lanes<'a>> {
        (!solids.is_empty()).then_some(Lanes(solids))
    }

    /// The solids `follower` collides with, with their indices (a moving solid never blocks
    /// itself; its berth, `dock`, lets a freighter in).
    fn solids(&self, follower: EntityId, dock: Option<EntityId>) -> impl Iterator<Item = (usize, &'a Solid)> + '_ {
        self.0.iter().enumerate().filter(move |(_, o)| o.blocks(follower, dock)).map(|(i, o)| (i, &o.solid))
    }

    /// The solids the rule leaves to the leader at `pos` (once per group and tick): its own
    /// berth (`dock`), and a solid it is inside, such as the station it is leaving. A solid the
    /// leader merely passes close to, at one side of a gap, still counts for its followers.
    pub(crate) fn exempt(&self, pos: Vec3, dock: Option<EntityId>) -> Vec<usize> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, o)| (dock.is_some() && o.source == dock) || point_near(pos, &o.solid, Fixed::ZERO))
            .map(|(i, _)| i)
            .collect()
    }

    /// ADR 0011 G5, the solids rule, for a formation-move follower: `None` keeps its slot; else
    /// the point on the leader's track to steer at this tick and its place in the file.
    pub(crate) fn follow(&self, lead: &Lead, slot: &Slot) -> Option<(Vec3, Trail)> {
        let dir = unit_vec_xz(lead.anchor.x - lead.pos.x, lead.anchor.z - lead.pos.z)?;
        let spread = flat_len(slot.offset);
        if spread == Fixed::ZERO {
            return None;
        }
        // The slot beside the leader now, and its lane a short way along the leader's leg: far
        // enough to file in behind before the solid (STA64's own length, not measured).
        let beside = Vec3 { x: lead.pos.x + slot.offset.x, y: lead.pos.y, z: lead.pos.z + slot.offset.z };
        let to_anchor = flat_len(Vec3 { x: lead.anchor.x - lead.pos.x, y: Fixed::ZERO, z: lead.anchor.z - lead.pos.z });
        let look = slot.lead.max(spread) + spread * Fixed::from_int(2);
        let ahead = add(beside, dir, look.min(to_anchor));
        // The way back: only while the follower is about its place in the formation (a follower
        // farther off is G6's).
        let near = crate::group::formation_move::within_xz(slot.pos, beside, look);
        let blocked = self.solids(slot.follower, slot.dock).any(|(i, s)| {
            if lead.exempt.contains(&i) {
                return false;
            }
            // The destination slot's own solid: flown to as before.
            if lead.last_leg && point_near(slot.point, s, slot.body) {
                return false;
            }
            leg_near(beside, ahead, s, slot.body) || (near && leg_near(slot.pos, beside, s, slot.body))
        });
        if !blocked {
            return None;
        }
        // The place in the file, on the leader's leg at the slot's distance: behind the leader,
        // or ahead of it for a slot ahead of the leader (that follower leads the file through).
        let forward = along(beside, lead.pos, dir) > Fixed::ZERO;
        let point = add(lead.pos, dir, if forward { spread } else { -spread });
        // Steer at the leg a little ahead of the follower (its lead, or as far as it is off the
        // leg, so it closes on the leg at 45 degrees or steeper), never past the anchor.
        let lateral = ((slot.pos.x - lead.pos.x) * dir.1 - (slot.pos.z - lead.pos.z) * dir.0).abs();
        let s = along(slot.pos, lead.pos, dir) + slot.lead.max(lateral);
        let aim = if s >= to_anchor { lead.anchor } else { add(lead.pos, dir, s) };
        Some((aim, Trail { follower: slot.follower, leader: lead.id, point, dir }))
    }

    /// ADR 0011 G5, the solids rule, for a group-move follower's shifted point on the way
    /// `point` (not the last): whether it lies within `body` of a solid that the leader's
    /// matching point `anchor` is clear of. Such a point is left out, as one in a hazard nebula
    /// is (#1543), and the follower's own planning connects the points either side of it.
    pub(crate) fn keeps_out(&self, dock: Option<EntityId>, follower: EntityId, body: Fixed, point: Vec3, anchor: Vec3) -> bool {
        self.solids(follower, dock).any(|(_, s)| point_near(point, s, body) && !point_near(anchor, s, body))
    }
}

impl Sim {
    /// The pace of followers filing behind their leader (ADR 0011 G5, the solids rule): one
    /// level with or ahead of its place in the file is held to the leader's current speed times
    /// G7's factor (`0.8 * f + 0.2`, `f` falling from 1 at the place to 0 one leader lead ahead
    /// of it); one behind it is not capped and catches up. Replaces the follower's own pace cap
    /// for this tick in every profile (in Armada I, the follower cap of G7's Armada I rule).
    pub(crate) fn trail_pace(&self, out: &mut Vec<(EntityId, crate::group::pace::PaceCap)>) {
        use crate::group::pace::PaceCap;
        for t in &self.nav.formation_trail {
            let (Some(u), Some(leader)) = (self.units.get(t.follower), self.units.get(t.leader)) else {
                continue;
            };
            if self.is_group_member_warping(u) {
                continue;
            }
            out.retain(|(id, _)| *id != t.follower);
            let ahead = along(u.pos, t.point, t.dir);
            if ahead >= Fixed::ZERO {
                let lead = leader.stats.path_lead.max(crate::kinematics::arrive_distance());
                let f = (Fixed::ONE - ahead / lead).max(Fixed::ZERO).min(Fixed::ONE);
                let factor = Fixed::from_f64(0.8) * f + Fixed::from_f64(0.2);
                let speed = leader.speed.max(Fixed::ZERO) * factor;
                out.push((t.follower, PaceCap::MaxSpeeds { impulse: Some(speed), warp: None }));
            }
        }
        out.sort_by_key(|(id, _)| *id);
    }
}

#[cfg(test)]
#[path = "solids_tests.rs"]
mod tests;
