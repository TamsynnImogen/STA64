//! Stock wormhole transit: the gates opening and closing, the craft flying an entry
//! spline down into a gate and an exit spline up out of its partner, and the order a craft
//! carries through.
//!
//! Rules (read from the Armada I executable, static, and measured on the original unless marked;
//! the Armada II family's own queue spline, exit point and sounding ends are read from the
//! Armada II executable, static, and every Fleet Operations engine shares them byte for byte):
//! - **Gate.** Closed, opening, open or closing, with a uniform model scale. A closed gate whose
//!   entry queue gains a craft opens, with its partner; the scale moves linearly from
//!   `ClosedScale` to `OpenScale` in `AnimationTime` seconds. An open gate closes, with its
//!   partner, when the entry and exit queues of both ends are empty, and takes `AnimationTime`
//!   to reach `ClosedScale`. The craft never waits for the gate. The opening gate sounds its
//!   `openSound`. Armada I: on closing, the gate whose turn comes first (STA64: the lower id)
//!   sounds its `closeSound` (INTERIM: which end sounds on closing is not traced). Armada II
//!   family: the end whose queue did not hold the last craft sounds it (on an ordinary trip the
//!   entry gate; see `step_stock_a2_gates`).
//! - **Entry.** A craft joins the entry queue within its `tooCloseToTurn` of the entry point,
//!   [`ENTRY_OUT`] from the centre towards the craft at plane height (so within
//!   `tooCloseToTurn + ENTRY_OUT` of the centre). It then flies a cubic spline from where it is
//!   to the gate centre: the start tangent is its own heading times [`ENTRY_START_TANGENT`] of
//!   the distance. Only its height has an end tangent, downwards, [`ENTRY_END_TANGENT`] of the
//!   distance; across the plane the curve ends unbent (no second derivative), so the craft
//!   arrives still moving forward, nose partly down.
//! - **Depth.** A gate placed below the combat area (`moveBelowCombatArea`, set unless the
//!   definition clears it) has its centre half the area's height (`SHIP_COMBAT_FLOOR` to
//!   `SHIP_COMBAT_CEILING`) plus `distanceBelowGrid` under the craft plane; another gate has it
//!   `distanceBelowGrid` under.
//! - **Speed.** Along a spline the craft moves at its top speed times
//!   `f(d) = Max + d² (1 - Max) / Range²` inside `SpeedEffectRange` of the centre (`Max` is
//!   `MaxSpeedFactor`); 1 outside. The original also caps the step by a turn-rate term, not
//!   modelled (INTERIM).
//! - **Stretch.** Inside `ScaleEffectRange` the craft is drawn longer along its forward axis by
//!   `s(d) = MaxScaleFactor + d² (1 - MaxScaleFactor) / Range²` and thinner across it by `1/s`;
//!   the same on the way out. Nothing hides it: it stays selectable and targetable throughout.
//! - **Transport.** At the end of the entry spline the craft is set at the partner's centre in
//!   one tick (its own gate's when unpaired) and joins that gate's exit queue.
//! - **Nose.** Along a spline the craft's front is the spline's direction; a `borgPhysics` craft
//!   turns in yaw only and stays level.
//! - **Exit.** The craft keeps the front it arrived with, mirrored upwards (not the gate's
//!   facing). The spline starts at the partner centre with [`EXIT_TANGENT`] of that mirrored
//!   front and ends at plane height, [`ENTRY_OUT`] times the front's level part ahead of the
//!   centre (so a nose that arrived dipped comes out a little short of [`ENTRY_OUT`]), with
//!   [`EXIT_TANGENT`] of that level part.
//! - **After.** The order the craft carried through (follow, attack, move: [`Post`]) resumes;
//!   without one it stops. Any other order given meanwhile drops the carried one. Roots: a cargo
//!   ship that carried an order takes up its trade route instead (read from the executable,
//!   static; it also stops a craft whose carried order was a repair trip, which no STA64 path
//!   carries through a gate).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sta_content::UnitDef;
use sta_core::{EntityId, Fixed, Vec3};

pub(crate) use crate::view::{GateState, TransitPhase as Phase};
use crate::world::Fnv;

/// How far from a gate centre the entry point lies, and how far ahead of the exit gate the exit
/// spline ends (read from the executable, static).
pub(crate) const ENTRY_OUT: i32 = 100;
/// The entry spline's start tangent, in tenths of the distance to the centre (static).
const ENTRY_START_TANGENT: i32 = 3;
/// The entry spline's end tangent in height (downwards), in hundredths of the distance (static).
const ENTRY_END_TANGENT: i32 = 42;
/// The exit spline's tangents, in units (static).
const EXIT_TANGENT: i32 = 45;

/// One gate's animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GateAnim {
    pub state: GateState,
    pub scale: Fixed,
}

/// The order a craft carries through a gate and resumes on the far side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Post {
    Follow(EntityId),
    Attack(EntityId),
    Move(Vec3),
    /// A script's go command toward a ship (`crate::orders::follow`).
    Go(EntityId),
}

/// A craft sent through a gate, still flying to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Pending {
    pub gate: EntityId,
    pub post: Option<Post>,
}

/// A cubic Hermite spline: start, start tangent, end, end tangent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spline {
    pub p0: Vec3,
    pub m0: Vec3,
    pub p1: Vec3,
    pub m1: Vec3,
}

/// A craft in a gate's entry or exit queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Transit {
    /// The entry gate while entering, the exit gate while exiting.
    pub gate: EntityId,
    pub phase: Phase,
    /// 0 to 1 along the spline.
    pub t: Fixed,
    pub spline: Spline,
    /// The gate centre the speed and stretch are measured from.
    pub centre: Vec3,
    /// The x/z heading the craft has when it comes out: the one it joined with while entering,
    /// the direction it arrived at the entry gate in while exiting.
    pub heading: (Fixed, Fixed),
    /// The craft's plane height.
    pub plane: Fixed,
    pub post: Option<Post>,
}

/// A gate definition's transit keys, with the engines' defaults for absent ones (the scales' are the same in every
/// game; read from the executables, static).
#[derive(Debug, Clone, Copy)]
pub(crate) struct GateParams {
    pub animation_ticks: Fixed,
    pub closed: Fixed,
    pub open: Fixed,
    pub speed_range: Fixed,
    pub max_speed: Fixed,
    pub scale_range: Fixed,
    pub max_scale: Fixed,
    /// `distanceBelowGrid`, and whether the gate hangs below the combat area (see the module's
    /// depth rule).
    pub depth: Fixed,
    pub below_area: bool,
    /// The class's `expireOnClose` (Armada II family; the content leaves it off for Armada I).
    pub expire_on_close: bool,
}

impl GateParams {
    pub(crate) fn of(def: Option<&UnitDef>) -> GateParams {
        let w = def.map(|d| d.wormhole_transit).unwrap_or_default();
        let or = |v: Option<Fixed>, default: f64| v.unwrap_or(Fixed::from_f64(default));
        let seconds = or(w.animation_time, 2.0);
        GateParams {
            animation_ticks: (seconds * Fixed::from_int(sta_core::TICK_HZ as i32)).max(Fixed::ONE),
            closed: or(w.closed_scale, 10.0),
            open: or(w.open_scale, 50.0),
            speed_range: or(w.speed_effect_range, 50.0),
            max_speed: or(w.max_speed_factor, 4.0),
            scale_range: or(w.scale_effect_range, 50.0),
            max_scale: or(w.max_scale_factor, 2.5),
            depth: def.and_then(|d| d.stats.distance_below_grid).unwrap_or(Fixed::ZERO),
            below_area: w.move_below_combat_area.unwrap_or(true),
            expire_on_close: w.expire_on_close,
        }
    }

    /// `Max + d² (1 - Max) / Range²` inside `range`, else 1.
    fn falloff(max: Fixed, range: Fixed, d: Fixed) -> Fixed {
        if range <= Fixed::ZERO || d >= range {
            return Fixed::ONE;
        }
        max + d * d * (Fixed::ONE - max) / (range * range)
    }

    pub(crate) fn speed_factor(&self, d: Fixed) -> Fixed {
        Self::falloff(self.max_speed, self.speed_range, d)
    }

    pub(crate) fn stretch(&self, d: Fixed) -> Fixed {
        Self::falloff(self.max_scale, self.scale_range, d)
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

fn scale(a: Vec3, k: Fixed) -> Vec3 {
    Vec3 { x: a.x * k, y: a.y * k, z: a.z * k }
}

pub(crate) fn length(a: Vec3) -> Fixed {
    (a.x * a.x + a.y * a.y + a.z * a.z).sqrt()
}

pub(crate) fn distance(a: Vec3, b: Vec3) -> Fixed {
    length(add(a, scale(b, -Fixed::ONE)))
}

impl Spline {
    /// From `from` (level, heading `h`) down into `centre`.
    pub(crate) fn entry(from: Vec3, h: (Fixed, Fixed), centre: Vec3) -> Spline {
        let d = distance(from, centre);
        let start = d * Fixed::from_int(ENTRY_START_TANGENT) / Fixed::from_int(10);
        let end = d * Fixed::from_int(ENTRY_END_TANGENT) / Fixed::from_int(100);
        Spline {
            p0: from,
            m0: Vec3 { x: h.0 * start, y: Fixed::ZERO, z: h.1 * start },
            p1: centre,
            // Across the plane the end tangent is the one that leaves no second derivative there.
            m1: Vec3 {
                x: ((centre.x - from.x) * Fixed::from_int(3) - h.0 * start) / Fixed::from_int(2),
                y: -end,
                z: ((centre.z - from.z) * Fixed::from_int(3) - h.1 * start) / Fixed::from_int(2),
            },
        }
    }

    /// Armada II's queue spline is set from one endpoint's tangent and the midpoint.
    /// The midpoint bows up over the opening by `radii`, the gate's class radius plus the craft's (executable, static).
    pub(crate) fn a2_entry(from: Vec3, heading: (Fixed, Fixed), centre: Vec3, radii: Fixed) -> Spline {
        let tangent = distance(from, centre);
        Self::through_middle(from, centre, (heading.0 * tangent, heading.1 * tangent), centre.y + radii)
    }

    pub(crate) fn a2_exit(centre: Vec3, to: Vec3, heading: (Fixed, Fixed), tangent: Fixed, radii: Fixed) -> Spline {
        let reverse = Self::through_middle(to, centre, (-heading.0 * tangent, -heading.1 * tangent), to.y + radii);
        Spline { p0: centre, m0: scale(reverse.m1, -Fixed::ONE), p1: to, m1: scale(reverse.m0, -Fixed::ONE) }
    }

    fn through_middle(from: Vec3, to: Vec3, tangent: (Fixed, Fixed), height: Fixed) -> Spline {
        Spline {
            p0: from,
            m0: Vec3 { x: tangent.0, y: Fixed::ZERO, z: tangent.1 },
            p1: to,
            m1: Vec3 {
                x: tangent.0,
                y: ((from.y + to.y) / Fixed::from_int(2) - height) * Fixed::from_int(8),
                z: tangent.1,
            },
        }
    }

    /// The front a craft has at the end of this spline: its unit direction there, level for a
    /// craft that turns in yaw only (`level`).
    pub(crate) fn arrival_front(&self, level: bool) -> Vec3 {
        let mut d = self.tangent(Fixed::ONE);
        if level {
            d.y = Fixed::ZERO;
        }
        let len = length(d);
        if len == Fixed::ZERO { d } else { Vec3 { x: d.x / len, y: d.y / len, z: d.z / len } }
    }

    /// From `centre` up to the plane at `plane` for a craft that arrived with the unit `front`.
    pub(crate) fn exit(centre: Vec3, front: Vec3, plane: Fixed) -> Spline {
        let k = Fixed::from_int(EXIT_TANGENT);
        let out = Fixed::from_int(ENTRY_OUT);
        Spline {
            p0: centre,
            m0: Vec3 { x: front.x * k, y: -front.y * k, z: front.z * k },
            p1: Vec3 { x: centre.x + front.x * out, y: plane, z: centre.z + front.z * out },
            m1: Vec3 { x: front.x * k, y: Fixed::ZERO, z: front.z * k },
        }
    }

    pub(crate) fn at(&self, t: Fixed) -> Vec3 {
        let (one, two, three) = (Fixed::ONE, Fixed::from_int(2), Fixed::from_int(3));
        let (t2, t3) = (t * t, t * t * t);
        let h00 = two * t3 - three * t2 + one;
        let h10 = t3 - two * t2 + t;
        let h01 = three * t2 - two * t3;
        let h11 = t3 - t2;
        add(add(scale(self.p0, h00), scale(self.m0, h10)), add(scale(self.p1, h01), scale(self.m1, h11)))
    }

    pub(crate) fn tangent(&self, t: Fixed) -> Vec3 {
        let (one, two, three, four, six) = (Fixed::ONE, Fixed::from_int(2), Fixed::from_int(3), Fixed::from_int(4), Fixed::from_int(6));
        let t2 = t * t;
        let d00 = six * t2 - six * t;
        let d10 = three * t2 - four * t + one;
        let d01 = six * t - six * t2;
        let d11 = three * t2 - two * t;
        add(add(scale(self.p0, d00), scale(self.m0, d10)), add(scale(self.p1, d01), scale(self.m1, d11)))
    }
}

/// Every gate's animation, the craft on their way into a gate and the craft in a queue. Empty
/// outside the stock profiles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Transits {
    pub gates: BTreeMap<EntityId, GateAnim>,
    pub pending: BTreeMap<EntityId, Pending>,
    pub transits: BTreeMap<EntityId, Transit>,
    pub stuffed: Vec<StuffedCraft>,
    /// Armada II family: the tick each gate's queue last lost a craft (end of its spline, or
    /// deleted on transport), read when the pair closes to pick the end that sounds it; both
    /// ends' rows go as the pair closes.
    pub emptied: BTreeMap<EntityId, u64>,
    /// Armada II family: the guards and fighters that are through a gate their ward or carrier is
    /// still bound for, with that gate. They wait on the far side and do not take it again.
    pub ahead: BTreeMap<EntityId, EntityId>,
}

/// A craft moved off-map while waiting to emerge from a script-selected gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StuffedCraft {
    pub gate: EntityId,
    pub craft: EntityId,
    pub origin: Vec3,
}

/// The snapshot record (format 69).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct TransitsRec {
    version: u8,
    gates: Vec<(EntityId, GateAnim)>,
    pending: Vec<(EntityId, Pending)>,
    transits: Vec<(EntityId, Transit)>,
}

impl Transits {
    pub(crate) fn is_empty(&self) -> bool {
        self.gates.is_empty() && self.pending.is_empty() && self.transits.is_empty() && self.stuffed.is_empty() && self.emptied.is_empty() && self.ahead.is_empty()
    }

    pub(crate) fn in_transit(&self, id: EntityId) -> bool {
        self.transits.contains_key(&id) || self.is_stuffed(id)
    }

    /// Every craft [`Self::in_transit`].
    pub(crate) fn craft(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.transits.keys().copied().chain(self.stuffed.iter().map(|row| row.craft))
    }

    pub(crate) fn is_stuffed(&self, id: EntityId) -> bool {
        self.stuffed.iter().any(|row| row.craft == id)
    }

    /// Whether `id` is on its way through a gate, or through one its ward or carrier has yet to pass.
    pub(crate) fn escorts_through_a_gate(&self, id: EntityId) -> bool {
        self.pending.contains_key(&id) || self.in_transit(id) || self.ahead.contains_key(&id)
    }

    /// The gate `id` is going into: sent to it, or in its entry queue.
    pub(crate) fn going_into(&self, id: EntityId) -> Option<EntityId> {
        self.pending.get(&id).map(|p| p.gate).or_else(|| self.transits.get(&id).filter(|t| t.phase == Phase::Entering).map(|t| t.gate))
    }

    /// Craft `old` goes on as `new` with its order (a promotion, a class for its new owner): its way to a gate, its
    /// place in a queue and the gate it is through ahead of its leader are `new`'s. Without them a craft in a queue
    /// would be left on its spline and an escort ahead would fly back through the gate.
    pub(crate) fn replace_craft(&mut self, old: EntityId, new: EntityId) {
        if let Some(row) = self.pending.remove(&old) {
            self.pending.insert(new, row);
        }
        if let Some(row) = self.transits.remove(&old) {
            self.transits.insert(new, row);
        }
        if let Some(gate) = self.ahead.remove(&old) {
            self.ahead.insert(new, gate);
        }
        for row in self.stuffed.iter_mut().filter(|row| row.craft == old) {
            row.craft = new;
        }
    }

    /// The craft that go after `object` through a gate: on their way to it, and in a queue.
    pub(crate) fn going_after(&self, object: EntityId) -> Vec<EntityId> {
        let posts = self.pending.iter().map(|(id, p)| (id, p.post)).chain(self.transits.iter().map(|(id, t)| (id, t.post)));
        posts.filter(|(_, post)| *post == Some(Post::Go(object))).map(|(id, _)| *id).collect()
    }

    /// The craft that go after `old` go after `new`, which takes its place.
    pub(crate) fn replace_goal(&mut self, old: EntityId, new: EntityId) {
        let posts = self.pending.values_mut().map(|p| &mut p.post).chain(self.transits.values_mut().map(|t| &mut t.post));
        for post in posts.filter(|post| **post == Some(Post::Go(old))) {
            *post = Some(Post::Go(new));
        }
    }

    /// A fresh order for `id` drops the order it carried.
    pub(crate) fn drop_post(&mut self, id: EntityId) {
        self.pending.remove(&id);
        if let Some(t) = self.transits.get_mut(&id) {
            t.post = None;
        }
    }

    /// An entity left the world.
    pub(crate) fn removed(&mut self, id: EntityId) {
        self.gates.remove(&id);
        self.pending.remove(&id);
        self.transits.remove(&id);
        self.emptied.remove(&id);
        self.ahead.retain(|&escort, &mut gate| escort != id && gate != id);
    }

    /// Nothing is hashed while empty, so a sim without gates keeps its digests.
    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        if self.is_empty() {
            return;
        }
        h.str("wormhole-transit-v1");
        let post = |h: &mut Fnv, p: &Option<Post>| match p {
            None => h.u64(0),
            Some(Post::Follow(id)) => {
                h.u64(1);
                h.u64(u64::from(id.0));
            }
            Some(Post::Attack(id)) => {
                h.u64(2);
                h.u64(u64::from(id.0));
            }
            Some(Post::Move(to)) => {
                h.u64(3);
                h.fixed(to.x);
                h.fixed(to.y);
                h.fixed(to.z);
            }
            Some(Post::Go(id)) => {
                h.u64(4);
                h.u64(u64::from(id.0));
            }
        };
        let v = |h: &mut Fnv, a: Vec3| {
            h.fixed(a.x);
            h.fixed(a.y);
            h.fixed(a.z);
        };
        for (&id, g) in &self.gates {
            h.u64(u64::from(id.0));
            h.u64(g.state as u64);
            h.fixed(g.scale);
        }
        h.u64(self.pending.len() as u64);
        for (&id, p) in &self.pending {
            h.u64(u64::from(id.0));
            h.u64(u64::from(p.gate.0));
            post(h, &p.post);
        }
        h.u64(self.transits.len() as u64);
        for (&id, t) in &self.transits {
            h.u64(u64::from(id.0));
            h.u64(u64::from(t.gate.0));
            h.u64(t.phase as u64);
            h.fixed(t.t);
            for p in [t.spline.p0, t.spline.m0, t.spline.p1, t.spline.m1, t.centre] {
                v(h, p);
            }
            h.fixed(t.heading.0);
            h.fixed(t.heading.1);
            h.fixed(t.plane);
            post(h, &t.post);
        }
        if !self.emptied.is_empty() {
            h.str("wormhole-emptied-queues");
            for (id, &tick) in &self.emptied {
                h.u64(u64::from(id.0));
                h.u64(tick);
            }
        }
        if !self.ahead.is_empty() {
            h.str("wormhole-escorts-ahead");
            for (id, gate) in &self.ahead {
                h.u64(u64::from(id.0));
                h.u64(u64::from(gate.0));
            }
        }
        if !self.stuffed.is_empty() {
            h.str("wormhole-stuffed-craft");
            for row in &self.stuffed {
                h.u64(u64::from(row.gate.0));
                h.u64(u64::from(row.craft.0));
                v(h, row.origin);
            }
        }
    }

    pub(crate) fn to_rec(&self) -> TransitsRec {
        let Transits { gates, pending, transits, stuffed: _, emptied: _, ahead: _ /* records of their own */ } = self;
        TransitsRec {
            version: 1,
            gates: gates.iter().map(|(&k, &v)| (k, v)).collect(),
            pending: pending.iter().map(|(&k, &v)| (k, v)).collect(),
            transits: transits.iter().map(|(&k, &v)| (k, v)).collect(),
        }
    }

    /// The state of `rec`; `is_unit` says which entities exist. Refused for an unknown version,
    /// rows out of order or an unknown entity.
    pub(crate) fn from_rec(rec: TransitsRec, is_unit: impl Fn(EntityId) -> bool) -> Result<Self, &'static str> {
        if rec.version != 1 {
            return Err("unknown wormhole transit record version");
        }
        let ordered = |ids: &mut dyn Iterator<Item = EntityId>| {
            let ids: Vec<EntityId> = ids.collect();
            ids.windows(2).all(|w| w[0] < w[1])
        };
        if !ordered(&mut rec.gates.iter().map(|r| r.0)) || !ordered(&mut rec.pending.iter().map(|r| r.0)) || !ordered(&mut rec.transits.iter().map(|r| r.0)) {
            return Err("wormhole transit rows out of order");
        }
        let known = rec.gates.iter().all(|r| is_unit(r.0))
            && rec.pending.iter().all(|r| is_unit(r.0) && is_unit(r.1.gate))
            && rec.transits.iter().all(|r| is_unit(r.0) && is_unit(r.1.gate));
        if !known {
            return Err("wormhole transit names an unknown entity");
        }
        Ok(Transits { gates: rec.gates.into_iter().collect(), pending: rec.pending.into_iter().collect(), transits: rec.transits.into_iter().collect(), stuffed: Vec::new(), emptied: BTreeMap::new(), ahead: BTreeMap::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: i32, y: i32, z: i32) -> Vec3 {
        Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::from_int(z) }
    }

    #[test]
    fn the_entry_spline_runs_from_the_craft_down_into_the_centre() {
        let s = Spline::entry(v(-120, 0, 0), (Fixed::ONE, Fixed::ZERO), v(0, -50, 0));
        assert_eq!(s.at(Fixed::ZERO), v(-120, 0, 0));
        assert_eq!(s.at(Fixed::ONE), v(0, -50, 0));
        // d = 130: start tangent 39, level end 1.5 * 120 - 39 / 2, down 0.42 * 130.
        let end = s.tangent(Fixed::ONE);
        assert!((end.x.to_f32() - 160.5).abs() < 0.1 && end.z == Fixed::ZERO && (end.y.to_f32() + 54.6).abs() < 0.1, "still moving forward, nose partly down: {end:?}");
        assert!(s.arrival_front(false).y < Fixed::ZERO && s.arrival_front(true).y == Fixed::ZERO, "a yaw-only craft arrives level");
    }

    #[test]
    fn the_exit_spline_mirrors_the_arrival_front_and_ends_ahead_at_plane_height() {
        let front = Vec3 { x: Fixed::ZERO, y: -Fixed::from_f64(0.5), z: -Fixed::from_f64(0.75) };
        let s = Spline::exit(v(1000, -40, 0), front, Fixed::ZERO);
        assert_eq!(s.at(Fixed::ONE), v(1000, 0, -75));
        let up = s.tangent(Fixed::ZERO);
        assert!((up.y.to_f32() - 22.5).abs() < 0.01 && (up.z.to_f32() + 33.75).abs() < 0.01, "the nose mirrored: {up:?}");
    }

    #[test]
    fn the_armada_ii_splines_rise_by_both_radii_half_way() {
        let (half, radii, ahead) = (Fixed::ONE / Fixed::from_int(2), Fixed::from_int(40), (Fixed::ONE, Fixed::ZERO));
        let entry = Spline::a2_entry(v(-200, 0, 0), ahead, v(0, -30, 0), radii);
        assert_eq!(entry.at(half).y, Fixed::from_int(10), "over the gate's centre");
        let exit = Spline::a2_exit(v(0, -30, 0), v(200, 5, 0), ahead, Fixed::from_int(100), radii);
        assert_eq!(exit.at(half).y, Fixed::from_int(45), "over the end point");
    }

    #[test]
    fn a_gate_without_authored_scales_opens_by_the_built_in_ones() {
        let p = GateParams::of(None);
        assert_eq!((p.closed, p.open), (Fixed::from_int(10), Fixed::from_int(50)));
    }

    #[test]
    fn speed_and_stretch_fall_off_with_the_square_of_the_distance() {
        let p = GateParams { animation_ticks: Fixed::ONE, closed: Fixed::ONE, open: Fixed::ONE, speed_range: Fixed::from_int(75), max_speed: Fixed::from_int(5), scale_range: Fixed::from_int(75), max_scale: Fixed::from_int(2), depth: Fixed::ZERO, below_area: false, expire_on_close: false };
        assert_eq!(p.stretch(Fixed::ZERO), Fixed::from_int(2));
        assert_eq!(p.stretch(Fixed::from_int(75)), Fixed::ONE);
        assert_eq!(p.speed_factor(Fixed::from_int(200)), Fixed::ONE);
        assert!(p.stretch(Fixed::from_int(37)) > Fixed::ONE && p.stretch(Fixed::from_int(37)) < Fixed::from_int(2));
    }
}
