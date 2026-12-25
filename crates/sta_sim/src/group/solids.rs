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
//! clear of is left out, as one in a hazard nebula is (#1543), and where a shifted leg meets a
//! solid the leader's leg is clear of, the follower gets points on the leader's track before and
//! after it ([`Lanes::file_past`]) and keeps its place in the file there ([`Sim::file_pace`]).
//!
//! The file of a group move, in full (STA64's own; none of it measured):
//! - The points lie before, beside and after the solid, placed by slot, so no two members share
//!   one. The file starts just far enough before the solid for every member to fall in behind the
//!   next and ends where the solid ends; then the shifted route resumes. A shifted point between
//!   two files is left out, so the craft stays on the track from one to the next.
//! - In it, near the track, a craft with another less than a file gap (two of the largest craft's
//!   radii) ahead of it slows, down to a fifth of the cruise speed of the slower of the two. The
//!   one behind gives way, so none waits for one behind it, nor for one that is dead, disabled,
//!   captured, under another order or at a stand (under a tenth of the top speed of the group's
//!   slowest craft; a held craft keeps at least twice that).
//! - Not getting stuck comes first: a craft that stands without progress for 10 s leaves the file
//!   for its own way to the point after it, one that still moves without getting on after 20 s,
//!   when the stuck-order watch replans it. This holds while it has points in the file, also as
//!   the new leader or after its group has dissolved. The watch measures a held craft by the
//!   speed it is held to.
//! - Craft on a warp move order are not held. A queued move gets no file: it has no shared route.
//!   The file is fixed when the order is given, so round a station built later each craft plans
//!   its own way.
//! - The leader plans for the group's largest member in a group move too.
//! - **Armada I has none of this:** its group moves fly as they did without the file, each
//!   follower planning its own way past the solid and the leader planning for itself. In STA64's
//!   scenes the file only cost time there and kept no group together.
//!
//! What is not moved (as the nebula rule, #1543): the slot at the destination, so a member
//! whose destination slot touches a solid still flies to it as before, and slots while the
//! leader has no move order.
//!
//! Evidence: STA64's own. The originals plan without the mover's size and leave followers to
//! their steering (read from the executables, static); nothing here is measured.
//!
//! Solids are tested by the shapes collision pushes craft off (`Obstacle::shape`: a station's
//! shield outline in the Armada II family), with the contact tests collision and the planner use.
//!
//! Cost per tick: for each formation follower while its leader moves, two leg tests and a point
//! test against every solid (`O(followers × solids)`), plus one point test per solid and group for
//! the leader's exemptions. A far solid costs a few integer comparisons and products; only near a
//! shield outline do the tests take its square roots and divisions. It reads the tick's collision solids,
//! which the step builds once anyway; nothing runs unless a formation group's leader moves. A filing
//! follower whose leg is blocked plans it on the cached grid of its own body (SIM-23). A group
//! move pays two point tests per shifted point and solid, once, when the order is given, and
//! two leg tests per shifted leg and solid; while it has a stretch to file on, each tick sorts its
//! members there (no solid is read). The stretches are part of the group
//! record, the points in them are kept by craft beside it (`Groups::filed`).

use serde::{Deserialize, Serialize};
use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::avoid::Obstacle;
use crate::group::unit_vec_xz;
use crate::boundary::contact::{keeps_clear, leg_keeps_clear};
use crate::spatial::{Shape, Solid};

/// A follower filing behind its leader this tick: read by the pace caps of the same step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trail {
    pub(crate) follower: EntityId,
    pub(crate) leader: EntityId,
    /// Its place in the file: on the leader's leg at its slot's distance, behind the leader, or
    /// ahead of it for a forward slot.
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

/// Whether a body of `clearance` at `p` touches `shape` (XZ): the contact test collision and
/// the planner use (`boundary::contact::keeps_clear`; a station's shield outline as collision
/// meets it, a box with rounded corners). Touching keeps clear.
fn point_near(p: Vec3, shape: &Shape, clearance: Fixed) -> bool {
    !keeps_clear(p, shape, clearance)
}

/// Whether a body of `clearance` moving from `a` to `b` touches `shape` anywhere on the way
/// (XZ), exactly (`boundary::contact::leg_keeps_clear`, which the planner uses for its legs).
fn leg_near(a: Vec3, b: Vec3, shape: &Shape, clearance: Fixed) -> bool {
    point_near(a, shape, clearance) || !leg_keeps_clear(a, b, shape, clearance)
}

impl<'a> Lanes<'a> {
    /// The rule over this tick's collision solids (`Sim::obstacles`), or `None` when there are
    /// none.
    pub(crate) fn new(solids: &'a [Obstacle]) -> Option<Lanes<'a>> {
        (!solids.is_empty()).then_some(Lanes(solids))
    }

    /// The shapes `follower` collides with, with their indices (a moving solid never blocks
    /// itself; its berth, `dock`, lets a freighter in).
    fn solids(&self, follower: EntityId, dock: Option<EntityId>) -> impl Iterator<Item = (usize, Shape)> + '_ {
        self.0.iter().enumerate().filter(move |(_, o)| o.blocks(follower, dock)).map(|(i, o)| (i, o.shape()))
    }

    /// The solids the rule leaves to the leader at `pos` (once per group and tick): its own
    /// berth (`dock`), and a solid it is inside, such as the station it is leaving. A solid the
    /// leader merely passes close to, at one side of a gap, still counts for its followers.
    pub(crate) fn exempt(&self, pos: Vec3, dock: Option<EntityId>) -> Vec<usize> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, o)| (dock.is_some() && o.source == dock) || point_near(pos, &o.shape(), Fixed::ZERO))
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
        // The lane and the steering point end at the destination; a planner's aim point is only
        // the leader's next sight point, often close, and the way goes on past it.
        let to_anchor = flat_len(Vec3 { x: lead.anchor.x - lead.pos.x, y: Fixed::ZERO, z: lead.anchor.z - lead.pos.z });
        let end = if lead.last_leg { to_anchor } else { Fixed::from_bits(i64::MAX) };
        let look = slot.lead.max(spread) + spread * Fixed::from_int(2);
        let ahead = add(beside, dir, look.min(end));
        // The way back: only while the follower is about its place in the formation (a follower
        // farther off is G6's).
        let near = crate::group::formation_move::within_xz(slot.pos, beside, look);
        let blocked = self.solids(slot.follower, slot.dock).any(|(i, s)| {
            if lead.exempt.contains(&i) {
                return false;
            }
            // The destination slot's own solid: flown to as before.
            if lead.last_leg && point_near(slot.point, &s, slot.body) {
                return false;
            }
            leg_near(beside, ahead, &s, slot.body) || (near && leg_near(slot.pos, beside, &s, slot.body))
        });
        if !blocked {
            return None;
        }
        // The place in the file, on the leader's leg at the slot's distance: behind the leader,
        // or ahead of it for a slot ahead of the leader (that follower leads the file through).
        let forward = along(beside, lead.pos, dir) > Fixed::ZERO;
        let point = add(lead.pos, dir, if forward { spread } else { -spread });
        // Steer at the leg a little ahead of the follower (its lead, or as far as it is off the
        // leg, so it closes on the leg at 45 degrees or steeper), never past the destination.
        let lateral = ((slot.pos.x - lead.pos.x) * dir.1 - (slot.pos.z - lead.pos.z) * dir.0).abs();
        let s = along(slot.pos, lead.pos, dir) + slot.lead.max(lateral);
        let aim = if s >= end { lead.anchor } else { add(lead.pos, dir, s) };
        Some((aim, Trail { follower: slot.follower, leader: lead.id, point, dir }))
    }

    /// ADR 0011 G5, the solids rule, for a group-move follower's shifted point on the way
    /// `point` (not the last): whether it lies within `body` of a solid that the leader's
    /// matching point `anchor` is clear of. Such a point is left out, as one in a hazard nebula
    /// is (#1543), and the follower's own planning connects the points either side of it.
    pub(crate) fn keeps_out(&self, dock: Option<EntityId>, follower: EntityId, body: Fixed, point: Vec3, anchor: Vec3) -> bool {
        self.solids(follower, dock).any(|(_, s)| point_near(point, &s, body) && !point_near(anchor, &s, body))
    }
}

/// The stretch of the leader's track that a group move flies in file past a solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stretch {
    /// Where the file starts to form: far enough before the solid for every member to drop back.
    pub from: Vec3,
    /// Where the solid ends.
    pub to: Vec3,
    /// From one craft of the file to the next: two of the group's largest do not touch.
    pub gap: Fixed,
}

/// A follower's leg in a group move, as [`Lanes::in_the_way`] judges it.
pub(crate) struct ShiftedLeg {
    pub(crate) follower: EntityId,
    /// Its berth, which it may enter.
    pub(crate) dock: Option<EntityId>,
    /// The room its own planning keeps: its body and the clearance margin.
    pub(crate) reach: Fixed,
    pub(crate) from: Vec3,
    pub(crate) to: Vec3,
    /// Whether `to` is its slot at the destination, whose own solid is flown to as before.
    pub(crate) last: bool,
}

/// The leader's leg, with the measures of the group's file on it.
pub(crate) struct Track {
    from: Vec3,
    dir: (Fixed, Fixed),
    length: Fixed,
    gap: Fixed,
    /// The way a craft needs to come onto the track.
    run_in: Fixed,
    /// The followers, each with a place of its own.
    count: usize,
}

impl Track {
    /// `radius`: the group's largest craft; `lead`: its longest aim-ahead distance.
    pub(crate) fn new(from: Vec3, to: Vec3, radius: Fixed, lead: Fixed, count: usize) -> Option<Track> {
        let dir = unit_vec_xz(to.x - from.x, to.z - from.z)?;
        let gap = radius * Fixed::from_int(2);
        if gap <= Fixed::ZERO {
            return None;
        }
        // Half a gap more than whole gaps, so no craft's first point is another's second.
        let mut run_in = gap / Fixed::from_int(2);
        while run_in < lead {
            run_in = run_in + gap;
        }
        Some(Track { from, dir, length: along(to, from, dir), gap, run_in, count })
    }

    fn places(&self, n: usize) -> Fixed {
        self.gap * Fixed::from_int(n as i32)
    }

    /// The solids' extents as separate files: two with no room to leave the track between them
    /// are one, so the points of one file never reach into the next.
    pub(crate) fn merge(&self, mut extents: Vec<(Fixed, Fixed)>) -> Vec<(Fixed, Fixed)> {
        extents.sort_unstable();
        let room = (self.run_in + self.places(self.count)) * Fixed::from_int(2);
        let mut merged: Vec<(Fixed, Fixed)> = Vec::new();
        for (lo, hi) in extents {
            match merged.last_mut() {
                Some(m) if lo - m.1 <= room => m.1 = m.1.max(hi),
                _ => merged.push((lo, hi)),
            }
        }
        merged
    }

    pub(crate) fn stretch(&self, (lo, hi): (Fixed, Fixed)) -> Stretch {
        Stretch { from: add(self.from, self.dir, lo - self.run_in - self.places(self.count)), to: add(self.from, self.dir, hi), gap: self.gap }
    }

    /// The points of the follower with place `rank` (0 the first) past the solid from `lo` to
    /// `hi`: two before it, so the craft is on the track when it gets there, one about its middle,
    /// so it does not turn off to the next point before the narrow place, and one after it. No two
    /// members share one.
    fn points(&self, (lo, hi): (Fixed, Fixed), rank: usize) -> [Fixed; 4] {
        let (behind, ahead) = (self.places(rank), self.count.saturating_sub(rank + 1));
        // Before a destination close behind the solid the places close up instead.
        let step = self.gap.min((self.length - hi - self.run_in) / Fixed::from_int(self.count.max(1) as i32));
        let after = if step > Fixed::ZERO {
            hi + self.run_in + step * Fixed::from_int(ahead as i32)
        } else {
            hi + (self.length - hi) * Fixed::from_int(ahead as i32 + 1) / Fixed::from_int(self.count as i32 + 1)
        };
        let eighth = (hi - lo) / Fixed::from_int(8);
        let middle = lo + eighth * Fixed::from_int(4) + eighth * (Fixed::from_int(2 * rank as i32 + 1) / Fixed::from_int(self.count.max(1) as i32) - Fixed::ONE);
        [lo - behind - self.run_in, lo - behind, middle, after]
    }
}

/// How far `shape` with `reach` round it extends along the line from `from` in `dir`.
fn extent_along(shape: &Shape, reach: Fixed, from: Vec3, dir: (Fixed, Fixed)) -> (Fixed, Fixed) {
    let round = |centre: Vec3, r: Fixed| (along(centre, from, dir) - r, along(centre, from, dir) + r);
    let (lo, hi) = match shape {
        Shape::Solid(Solid::Sphere { centre, radius }) => round(*centre, *radius),
        Shape::Ellipse(e) => round(e.centre, e.bounding_radius()),
        Shape::Solid(Solid::Box { min, max }) => {
            let corners = [(min.x, min.z), (min.x, max.z), (max.x, min.z), (max.x, max.z)].map(|(x, z)| along(Vec3 { x, y: from.y, z }, from, dir));
            (corners.into_iter().fold(corners[0], Fixed::min), corners.into_iter().fold(corners[0], Fixed::max))
        }
    };
    (lo - reach, hi + reach)
}

impl Lanes<'_> {
    /// ADR 0011 G5, the solids rule, for a group-move follower's shifted leg: how far along the
    /// leader's leg each solid reaches that this leg meets and the leader's is clear of.
    pub(crate) fn in_the_way(&self, leg: &ShiftedLeg, track: &Track) -> Vec<(Fixed, Fixed)> {
        let end = add(track.from, track.dir, track.length);
        self.solids(leg.follower, leg.dock)
            .filter(|(_, s)| leg_near(leg.from, leg.to, s, leg.reach) && !leg_near(track.from, end, s, leg.reach))
            // A solid it stands against, or its destination slot's own.
            .filter(|(_, s)| !point_near(leg.from, s, Fixed::ZERO) && !(leg.last && point_near(leg.to, s, leg.reach)))
            .map(|(_, s)| extent_along(&s, leg.reach, track.from, track.dir))
            .collect()
    }

    /// The follower's points on the leader's track past the solid `extent`, for its place in the
    /// file. A point off the leg, or behind the follower, is left out, never moved onto another's.
    pub(crate) fn file_past(&self, leg: &ShiftedLeg, track: &Track, extent: (Fixed, Fixed), rank: usize) -> Vec<Vec3> {
        let own = along(leg.from, track.from, track.dir);
        let at = |s: Fixed| add(track.from, track.dir, s);
        // The track goes on straight behind the leg's start where nothing stands there.
        let open = |s: Fixed| s >= Fixed::ZERO || self.solids(leg.follower, leg.dock).all(|(_, shape)| !leg_near(at(s), track.from, &shape, leg.reach));
        track.points(extent, rank).into_iter().filter(|&s| s > own && s < track.length && open(s)).map(at).collect()
    }
}

/// A group move's routes and what of them is flown in file.
#[derive(Default)]
pub(crate) struct GroupRoutes {
    pub(crate) routes: Vec<(EntityId, Vec<Vec3>)>,
    pub(crate) files: Vec<Stretch>,
    /// The points of each craft's route that lie in a file.
    pub(crate) filed: Vec<(EntityId, Vec<Vec3>)>,
}

/// How far from the track a point on it may lie: its rounding.
const ON_TRACK: i32 = 1;

impl Stretch {
    fn dir(&self) -> Option<(Fixed, Fixed)> {
        unit_vec_xz(self.to.x - self.from.x, self.to.z - self.from.z)
    }
}

/// How far `p` lies beside the line from `from` in `dir`.
fn beside(p: Vec3, from: Vec3, dir: (Fixed, Fixed)) -> Fixed {
    ((p.x - from.x) * dir.1 - (p.z - from.z) * dir.0).abs()
}

impl Sim {
    /// The pace of a group move's file (ADR 0011 G5, the solids rule), ascending by craft:
    /// `(craft, highest speed)` for each craft with another less than a file gap ahead of it on
    /// the same stretch. The craft behind gives way, so the foremost is never held, and
    /// no craft waits for one behind it. It never waits for one that is out of the move either
    /// (dead, disabled, captured, under another order): that one is not in the file. Nor for one
    /// that has come to a stand ([`Sim::stand_speed`]): a blocked file does not hold the craft
    /// behind. One the stuck-order watch has sent another way is in no file.
    pub(crate) fn file_pace(&self) -> Vec<(EntityId, Fixed)> {
        let mut out = Vec::new();
        if self.groups.groups.iter().all(|g| g.files.is_empty()) {
            return out;
        }
        for g in self.groups.groups.iter().filter(|g| !g.files.is_empty()) {
            // A member may have become a larger class since the order.
            let largest = g.members.iter().filter_map(|m| self.units.get(m.entity)).map(|u| self.full_radius(u.def)).fold(Fixed::ZERO, Fixed::max);
            let owner = self.units.get(g.leader).map(|u| u.owner);
            let stand = self.stand_speed(g.members.iter().map(|m| m.entity));
            for file in &g.files {
                let Some(dir) = file.dir() else { continue };
                let length = along(file.to, file.from, dir);
                let gap = file.gap.max(largest * Fixed::from_int(2));
                let beside = |p: Vec3| beside(p, file.from, dir);
                // Foremost first: how far along the stretch, its cruise speed, and whether it moves.
                let mut line: Vec<(Fixed, EntityId, Fixed, bool)> = g
                    .members
                    .iter()
                    .filter_map(|m| self.units.get(m.entity))
                    .filter(|u| {
                        // On the track itself: a craft still on its way to a later stretch is level
                        // with the others bound for it, though none of them is there yet.
                        let bound = beside(u.pos) <= gap && (u.id == g.leader || u.target.is_some_and(|t| beside(t) <= Fixed::from_int(ON_TRACK)));
                        u.target.is_some() && bound && self.watchdog.row(u.id).is_none_or(|r| r.replanned == 0) && Some(u.owner) == owner && u.mobile() && !self.dying.contains(u.id)
                            && !self.specials.engines_held(u.id, self.clock) && !self.is_group_member_warping(u)
                    })
                    .map(|u| (along(u.pos, file.from, dir), u.id, u.stats.max_speed, u.speed >= stand))
                    .filter(|(s, ..)| *s >= Fixed::ZERO && *s <= length)
                    .collect();
                line.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                for (i, &(s, id, speed, _)) in line.iter().enumerate() {
                    let held = line[..i]
                        .iter()
                        .rev()
                        .take_while(|o| o.0 - s < gap)
                        .filter(|o| o.3)
                        .map(|o| speed.min(o.2) * (Fixed::from_f64(0.2) + Fixed::from_f64(0.8) * ((o.0 - s) / gap)))
                        .min();
                    out.extend(held.map(|cap| (id, cap)));
                }
            }
        }
        out.sort_unstable();
        out.dedup_by_key(|c| c.0);
        out
    }

    /// The speed under which a craft of a file has come to a stand: a tenth of the top speed of
    /// the slowest of `members` that can fly. A craft held in file keeps a fifth of the slower of
    /// two, so being held is never a stand.
    fn stand_speed(&self, members: impl Iterator<Item = EntityId>) -> Fixed {
        let slowest = members.filter_map(|id| self.units.get(id)).filter(|u| u.mobile() && u.stats.max_speed > crate::speed_override::HELD_SPEED).map(|u| u.stats.max_speed).min();
        slowest.map_or(Fixed::ZERO, |s| s / Fixed::from_int(10))
    }

    /// The start of a tick for the files of group moves: the stalled craft leave theirs, then the
    /// rest get their pace for the tick ([`Sim::file_pace`]).
    pub(crate) fn step_files(&mut self) {
        self.leave_stalled_files();
        self.nav.file_pace = self.file_pace();
    }

    /// A craft that has stood still without progress for [`LEAVE_FILE`](crate::watchdog::LEAVE_FILE)
    /// leaves the file: its remaining points there go, and it plans its own way to the next point
    /// after them. One that has made no progress for [`REPLAN`](crate::watchdog::REPLAN) leaves it
    /// even while it moves, so the stuck-order watch, whose time runs on, replans it this tick
    /// toward a point beyond the blocked place. This holds for every craft with points in a file:
    /// also one that has become the leader, or whose group has dissolved.
    pub(crate) fn leave_stalled_files(&mut self) {
        let mut leaving = Vec::new();
        let mut done = Vec::new();
        for (id, points) in self.groups.filed.iter() {
            let filed = |p: &Vec3| points.iter().any(|f| (f.x, f.z) == (p.x, p.z));
            let Some(u) = self.units.get(id) else { continue };
            let course = self.movement.course(id).map_or(&[][..], |c| c.waypoints.as_slice());
            let here = u.target.filter(filed);
            if here.is_none() && !course.iter().any(filed) {
                done.push(id);
                continue;
            }
            let Some(target) = here else { continue };
            let idle = self.watchdog.idle(id, target, self.clock);
            let stands = || match self.groups.of_entity(id) {
                Some(g) => u.speed < self.stand_speed(g.members.iter().map(|m| m.entity)),
                None => u.speed < self.stand_speed(std::iter::once(id)),
            };
            if idle < crate::watchdog::REPLAN && !(idle >= crate::watchdog::LEAVE_FILE && stands()) {
                continue;
            }
            // Its own place at the destination always follows the file.
            if let Some(next) = course.iter().position(|p| !filed(p)) {
                leaving.push((id, course[next], course[next + 1..].to_vec()));
            }
        }
        for id in done {
            self.groups.filed.remove(id);
        }
        for (id, target, rest) in leaving {
            self.set_target(id, Some(target));
            self.movement.set_waypoints(id, rest);
            self.watchdog.carry_over(id, target);
        }
    }

    /// Adds [`Sim::file_pace`]'s caps to the tick's pace caps; a slower cap stays.
    pub(crate) fn add_file_pace(&self, out: &mut Vec<(EntityId, crate::group::pace::PaceCap)>) {
        use crate::group::pace::PaceCap;
        for &(id, cap) in &self.nav.file_pace {
            match out.iter_mut().find(|c| c.0 == id) {
                Some((_, PaceCap::MaxSpeeds { impulse, .. })) => *impulse = Some(impulse.map_or(cap, |i| i.min(cap))),
                // Armada I's own cap: no file there.
                Some(_) => {}
                None => out.push((id, PaceCap::MaxSpeeds { impulse: Some(cap), warp: None })),
            }
        }
        out.sort_by_key(|(id, _)| *id);
    }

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
