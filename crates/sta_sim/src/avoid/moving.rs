//! Moving asteroid fields as steering obstacles: straight on, pass, or wait.
//!
//! STA64's own rule, in every profile. Armada I moves the fields a map binds to a belt; the
//! Armada II family reads the binding but never moves them; Native moves them
//! ([`crate::belts`]). Stock Armada I plans as if a moving field were not there and only pushes a
//! craft out of it, so a craft ordered across a belt flies into it and is carried along. Here,
//! before kinematics, a craft whose straight flight would meet a moving field is steered round it:
//!
//! - **Meeting.** Each field is taken as moving on at its present velocity (from the belt's saved
//!   place on its path) and the craft as flying straight at the speed it will fly: its cruise
//!   speed (Armada I: its warp, where its order warps and the end of its course is at least
//!   `tooCloseForWarp` away) under its nebula, freighter, attack and group pace caps, and its
//!   present speed too where that is more; a craft slower now than that gets up to speed up to
//!   [`SPEED_UP`] seconds late (at rest), and a field that meets it then or comes over where it
//!   starts meanwhile meets it too. They meet when, seen from the
//!   field, the craft's course comes within the field's radius plus the craft's body and half the
//!   steering margin before the craft reaches its point (at most [`HORIZON`] ahead). A course no
//!   field meets is flown straight on: a field that will have moved off it by then is no obstacle,
//!   nor is one behind the craft moving along its course slower than the craft flies now, where
//!   it also passes clear of the craft's body (the margin is not kept from it).
//! - **Ways round.** For every field in the way (met straight on, or crossed by a way round one
//!   that is, and so on) near enough to matter, on either side: seen from that field,
//!   the tangent to its ring (radius, body and margin), flown at the craft's speed; the aim point
//!   is where that course takes the craft. A way counts only where no field (each where it will
//!   be) comes within reach on it, up to the tangent point and on past it for as long again as the
//!   ring is wide (and at least until the craft would have met the first field straight on), so
//!   the notch between two fields close together is no way past, nor is a way round a field
//!   beside the course that leads into the one ahead. The way with
//!   the earliest estimated arrival is taken: the flight to the aim point and on to the point, plus
//!   the turns there and back at the craft's cruise turn rate. A way whose aim point lies back
//!   toward where the craft came from is no way past: it is taken only to escape a field about
//!   to run over a craft that cannot stand.
//! - **Behind first.** Behind a field (round its trailing side, opposite its motion) is the way a
//!   player would take. Ahead of it goes round a ring a body wider (where the craft is outside
//!   that) and counts only where the way clears at the speed the craft flies now, at least half
//!   its speed, after half the turn onto it, and where it arrives [`AHEAD`] seconds sooner than
//!   any other way. A craft heading along the way already ([`ALIGNED`]) has no turn to make and
//!   no bias against it, and is judged at cruise speed less the time speeding up loses it (up to
//!   [`SPEED_UP`] seconds from rest). A field coming almost head-on
//!   along the course (or straight ahead of it, within [`HEAD_ON`]) is gone round anticlockwise,
//!   so craft either side of its line do not split.
//! - **Each tick afresh.** The craft swings back onto its leg as soon as its way is clear. Nothing
//!   is stored. Steering puts the aim point at least a second's flight on, and beyond where the
//!   flight model would read it as the end of the order (braking onto it, or dropping out of warp).
//! - **Wait or pass.** Waiting is estimated as the time until every field met on the straight
//!   line has cleared it, plus the straight flight and its turn. The craft waits (brakes, keeping
//!   its order) only when passing gains nothing over waiting, or when no way past exists, and only
//!   where no field met will run over it, where it is and half a second ahead. A craft that can
//!   neither pass nor wait safely never flies straight on: it takes the best way ahead that failed
//!   only for its speed, or heads for the tangent behind the field met first.
//! - **Formations.** A formation's leader decides for its group: when it waits, its followers
//!   wait where waiting is safe for them; otherwise, and when it passes, they go round its side
//!   (if their first field moves the way its field does). A follower that cannot pass waits where
//!   that is safe, or heads for the tangent point (or judges for itself, where the leader's side is
//!   ahead of its own field); it never flies straight on into a field. When
//!   the leader's way is clear, a follower that can pass does rather than wait alone.
//!
//! The push out of a field ([`crate::regions`]) is unchanged. The route planner neither sees the
//! fields' live places nor costs the belt's track (`nav::asteroids`): this judge alone weighs them.

use sta_core::{EntityId, Fixed, Vec3};

use crate::Sim;
use crate::kinematics::atan2;

/// How far ahead a meeting is looked for, seconds; also the longest pass or wait estimated.
const HORIZON: i32 = 20;
/// Offsets beyond this (units) are left out, so squared distances cannot overflow.
const LIMIT: i32 = 30_000;
/// A field coming at the craft within this angle of its course (cosine, about 15 degrees) is
/// head-on: its side is fixed, so craft either side of its line do not split.
const HEAD_ON: f64 = 0.966;
/// A pass whose speed relative to the field (seen from it) is below this share of the craft's
/// speed does not count: the craft would barely gain on the field.
const SLOW_PASS: i32 = 16;
/// Going ahead of a field must reach the point this many seconds sooner than any way behind:
/// behind is the way a player would take, and it leaves room for the field to come on.
const AHEAD: i32 = 1;
/// A craft heading within this angle (radians, about 15 degrees) of a way ahead of a field is on
/// it already.
const ALIGNED: f64 = 0.26;
/// Seconds a craft heading along a way ahead loses on it speeding up from rest (in proportion
/// below its cruise speed).
const SPEED_UP: i32 = 1;

/// A moving field as steering sees it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MovingField {
    pub(crate) centre: Vec3,
    pub(crate) radius: Fixed,
    /// Units per second in X and Z.
    pub(crate) velocity: (Fixed, Fixed),
}

/// The craft being steered.
pub(super) struct Craft<'a> {
    pub(super) pos: Vec3,
    pub(super) target: Vec3,
    /// The speed it may fly now, units per second.
    pub(super) speed: Fixed,
    /// Its speed now, units per second.
    pub(super) moving: Fixed,
    /// Body radius.
    pub(super) body: Fixed,
    /// Unit heading in X and Z.
    pub(super) heading: (Fixed, Fixed),
    /// Cruise turn rate, radians per second (zero: turns are not counted); asked only when a
    /// field is met.
    pub(super) turn_rate: &'a dyn Fn() -> Fixed,
}

/// What a craft does about the moving fields this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Way {
    /// No moving field on the way.
    Clear,
    /// Fly at this point, behind the field.
    Pass(Vec3),
    /// Brake and wait for the field to go by.
    Wait,
}

/// A judgement: the way, the side it goes round (+1 anticlockwise), the velocity of the field it
/// goes round, and whether waiting is safe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Judgement {
    pub(super) way: Way,
    pub(super) side: Fixed,
    pub(super) velocity: (Fixed, Fixed),
    pub(super) may_wait: bool,
    /// The best way past, when there is one, even where the craft waits instead.
    pub(super) pass: Option<Vec3>,
}

impl Judgement {
    fn clear() -> Judgement {
        Judgement { way: Way::Clear, side: Fixed::ONE, velocity: (Fixed::ZERO, Fixed::ZERO), may_wait: false, pass: None }
    }
}

/// What steering needs to judge each craft against the moving fields this tick.
pub(super) struct Plan {
    pub(super) fields: Vec<MovingField>,
    /// The speed each unit may fly now, in unit order.
    pub(super) speeds: Vec<Fixed>,
    /// Each formation member's leader, ascending member id.
    leaders: Vec<(EntityId, EntityId)>,
    /// Each formation leader's judgement, ascending leader id.
    decisions: Vec<(EntityId, Judgement)>,
}

impl Plan {
    /// The leader of `id`'s formation and its judgement.
    pub(super) fn leader(&self, id: EntityId) -> Option<(EntityId, Judgement)> {
        let leader = self.leaders.binary_search_by_key(&id, |m| m.0).ok().map(|i| self.leaders[i].1)?;
        let j = self.decisions.binary_search_by_key(&leader, |d| d.0).ok().map(|i| self.decisions[i].1)?;
        Some((leader, j))
    }

    /// The judgement for `id` flying as `craft`: a formation leader's own, a follower's after its
    /// leader's, anyone else's for itself.
    pub(super) fn judge_member(&self, id: EntityId, craft: &Craft, margin: Fixed) -> Judgement {
        match self.leader(id) {
            Some((leader, j)) if leader == id => j,
            // A formation follower does as its leader: waits with it where waiting is safe
            // for it, or passes on its side.
            Some((_, j)) => match j.way {
                Way::Wait if safe_to_wait(craft, margin, &self.fields) => j,
                Way::Wait | Way::Pass(_) => judge(craft, margin, &self.fields, Some((j.side, j.velocity))),
                // The leader's way is clear: a follower that can pass does, rather than
                // wait alone while the group goes on.
                Way::Clear => {
                    let mine = judge(craft, margin, &self.fields, None);
                    match (mine.way, mine.pass) {
                        (Way::Wait, Some(aim)) => Judgement { way: Way::Pass(aim), ..mine },
                        _ => mine,
                    }
                }
            },
            None => judge(craft, margin, &self.fields, None),
        }
    }
}

impl Sim {
    /// The moving asteroid fields now, ascending region index (empty on a map without belts).
    pub(crate) fn moving_fields(&self) -> Vec<MovingField> {
        if self.belts.is_empty() {
            return Vec::new();
        }
        self.belts
            .velocities()
            .into_iter()
            .filter_map(|(region, velocity)| match self.regions.get(region as usize)?.shape {
                sta_content::RegionShape::Sphere { centre, radius } => Some(MovingField { centre, radius, velocity }),
                _ => None,
            })
            .collect()
    }

    /// The plan for this tick, or `None` without moving fields. `caps` are the tick's speed caps
    /// (nebulae, freighters), ascending id; the group pace caps are added here.
    pub(super) fn moving_plan(&self, caps: &[(EntityId, (Fixed, Fixed))], plans: &[(EntityId, crate::kinematics::Plan)], margin: Fixed) -> Option<Plan> {
        let fields = self.moving_fields();
        if fields.is_empty() {
            return None;
        }
        let pace = self.group_pace_caps(caps);
        let mut combat: Vec<(EntityId, Fixed)> = plans.iter().filter_map(|(id, p)| Some((*id, p.cap?))).collect();
        combat.sort_unstable();
        let model = self.content.as_deref().map_or(crate::kinematics::Model::Native, crate::kinematics::Model::for_content);
        let mut no_warp: Vec<EntityId> = plans.iter().filter(|(_, p)| p.a1_no_warp).map(|(id, _)| *id).collect();
        no_warp.sort_unstable();
        // Armada I cruises at warp where its order allows it and the end of its course is at
        // least `tooCloseForWarp` away (the flight model's own test).
        let warps = |u: &crate::Unit| {
            model == crate::kinematics::Model::A1
                && u.stats.warp_speed > Fixed::ZERO
                && no_warp.binary_search(&u.id).is_err()
                && self.movement.course(u.id).and_then(|c| c.waypoints.last().copied()).or(u.target).is_some_and(|end| {
                    use crate::combat::ordnance_motion::{difference, length};
                    length(difference(end, u.pos)) >= u.stats.too_close_for_warp
                })
        };
        let speeds: Vec<Fixed> = self.units.iter().map(|u| allowed_speed(u, warps(u), caps, &combat, &pace)).collect();
        let mut leaders = Vec::new();
        let mut decisions = Vec::new();
        for g in self.groups.iter().filter(|g| g.mode == crate::command::MoveMode::Formation && g.members.len() >= 2) {
            let Some(u) = self.units.get(g.leader) else { continue };
            let Some(target) = u.target.filter(|_| u.mobile()) else { continue };
            let turn = || crate::kinematics::cruise_turn_rate(self.content.as_deref(), u, model);
            let speed = allowed_speed(u, warps(u), caps, &combat, &pace);
            let craft = Craft { pos: u.pos, target, speed, moving: u.speed, body: self.body_radius(u.def), heading: u.heading, turn_rate: &turn };
            decisions.push((g.leader, judge(&craft, margin, &fields, None)));
            // A follower flying a solo plan (G6) is on its own.
            leaders.extend(g.members.iter().filter(|m| m.state.solo_target.is_none()).map(|m| (m.entity, g.leader)));
        }
        leaders.sort_unstable();
        leaders.dedup_by_key(|m| m.0);
        decisions.sort_by_key(|d| d.0);
        Some(Plan { fields, speeds, leaders, decisions })
    }
}

/// The speed `u` will fly: its cruise speed (Armada I warp where it `warps`) under the tick's
/// caps, its attack approach's cap (`combatSpeed`) and its group's pace.
fn allowed_speed(u: &crate::Unit, warps: bool, caps: &[(EntityId, (Fixed, Fixed))], combat: &[(EntityId, Fixed)], pace: &[(EntityId, crate::group::pace::PaceCap)]) -> Fixed {
    use crate::group::pace::PaceCap;
    let cruise = if warps { u.stats.warp_speed.max(u.stats.max_speed) } else { u.stats.max_speed };
    let mut s = cruise;
    if let Ok(i) = caps.binary_search_by_key(&u.id, |c| c.0) {
        // A nebula or freighter cap: on impulse, and on warp where the craft warps.
        let (impulse, warp) = caps[i].1;
        s = s.min(if warps { warp.max(impulse) } else { impulse });
    }
    if let Ok(i) = combat.binary_search_by_key(&u.id, |c| c.0) {
        s = s.min(combat[i].1);
    }
    if let Ok(i) = pace.binary_search_by_key(&u.id, |c| c.0) {
        s = match pace[i].1 {
            PaceCap::A1LeaderThrottle(share) => s.min(cruise * share),
            PaceCap::A1FollowerSpeed(cap) | PaceCap::MaxSpeeds { impulse: Some(cap), .. } => s.min(cap),
            PaceCap::MaxSpeeds { impulse: None, .. } => s,
        };
    }
    s
}

type V2 = (Fixed, Fixed);

fn dot(a: V2, b: V2) -> Fixed {
    a.0 * b.0 + a.1 * b.1
}

fn cross(a: V2, b: V2) -> Fixed {
    a.0 * b.1 - a.1 * b.0
}

/// Length and unit direction of `a`, overflow-free for any offset; `None` for zero.
fn unit(a: V2) -> Option<(Fixed, V2)> {
    let m = a.0.abs().max(a.1.abs());
    if m == Fixed::ZERO {
        return None;
    }
    let (x, z) = (a.0 / m, a.1 / m);
    let len = m * (x * x + z * z).sqrt();
    Some((len, (a.0 / len, a.1 / len)))
}

/// The angle from `a` to `b`, radians, `0..=pi`.
fn angle(a: V2, b: V2) -> Fixed {
    atan2(cross(a, b), dot(a, b)).abs()
}

/// The way from `p` past the circle (`c`, `ring`) on side `sign` (+1: the tangent turned
/// anticlockwise from the bearing of the centre): its unit direction and length to the tangent point.
/// From inside the ring: square to the bearing, leaning outward.
fn tangent(p: Vec3, c: Vec3, ring: Fixed, sign: Fixed) -> Option<(V2, Fixed)> {
    let (d, n) = unit((c.x - p.x, c.z - p.z))?;
    if d <= ring {
        let side = (-sign * n.1, sign * n.0);
        let lean = (side.0 - n.0 / Fixed::from_int(4), side.1 - n.1 / Fixed::from_int(4));
        return Some((unit(lean)?.1, ring));
    }
    let sa = ring / d;
    let ca = (Fixed::ONE - sa * sa).sqrt();
    let s = sign * sa;
    Some(((n.0 * ca - n.1 * s, n.0 * s + n.1 * ca), d * ca))
}

/// When the craft flying straight at `s` along `dir` for at most `horizon` seconds first comes
/// within `reach` of the field; `None` if it does not.
fn meets(p: Vec3, dir: V2, s: Fixed, horizon: Fixed, f: &MovingField, reach: Fixed) -> Option<Fixed> {
    let q = (p.x - f.centre.x, p.z - f.centre.z);
    let limit = Fixed::from_int(LIMIT);
    let ahead = reach + (s + f.velocity.0.abs() + f.velocity.1.abs()) * horizon;
    if q.0.abs() > ahead.min(limit) || q.1.abs() > ahead.min(limit) {
        return None;
    }
    // Relative to the field.
    let d = (dir.0 * s - f.velocity.0, dir.1 * s - f.velocity.1);
    let qd = dot(q, d);
    if qd >= Fixed::ZERO {
        return None;
    }
    let dd = dot(d, d);
    if dd < Fixed::from_f64(1e-6) {
        return None;
    }
    let t = (-qd / dd).min(horizon);
    let close = (q.0 + d.0 * t, q.1 + d.1 * t);
    if close.0.abs() >= reach || close.1.abs() >= reach {
        return None;
    }
    let miss = dot(close, close);
    if miss >= reach * reach {
        return None;
    }
    // Back from the closest approach to where the ring is entered.
    Some((t - ((reach * reach - miss) / dd).sqrt()).max(Fixed::ZERO))
}

/// Whether a field moving on at its velocity stays `reach` clear of a craft standing at `p`.
fn misses(p: Vec3, f: &MovingField, reach: Fixed) -> bool {
    let q = (p.x - f.centre.x, p.z - f.centre.z);
    match unit(f.velocity) {
        Some((_, u)) if dot(q, u) > Fixed::ZERO => cross(u, q).abs() >= reach,
        _ => q.0.abs() >= reach || q.1.abs() >= reach || dot(q, q) >= reach * reach,
    }
}

/// Whether a craft could stand and wait: no moving field runs over it where it is or half a second
/// ahead on its course.
pub(super) fn safe_to_wait(craft: &Craft, margin: Fixed, fields: &[MovingField]) -> bool {
    let (p, t) = (craft.pos, craft.target);
    let dir = unit((t.x - p.x, t.z - p.z)).map_or((Fixed::ZERO, Fixed::ZERO), |(_, d)| d);
    let ahead = craft.moving / Fixed::from_int(2);
    let stop = Vec3 { x: p.x + dir.0 * ahead, y: p.y, z: p.z + dir.1 * ahead };
    fields.iter().all(|f| {
        let reach = f.radius + craft.body + margin / Fixed::from_int(2);
        misses(p, f, reach) && misses(stop, f, reach)
    })
}

/// Whether `f` is near enough to matter to a craft at `p` flying at `s` for `horizon` seconds,
/// with `ring` the ring it would go round.
fn weighed(p: Vec3, s: Fixed, horizon: Fixed, f: &MovingField, ring: Fixed) -> bool {
    let drift = unit(f.velocity).map_or(Fixed::ZERO, |(d, _)| d);
    let bound = (ring + (s + drift) * horizon).min(Fixed::from_int(LIMIT));
    (f.centre.x - p.x).abs() <= bound && (f.centre.z - p.z).abs() <= bound
}

/// When `craft`'s straight course meets each field it meets, as [`judge`] counts it: `(seconds,
/// field index)`, in field order; empty where the craft has no speed or no way to go.
fn meetings(craft: &Craft, margin: Fixed, fields: &[MovingField]) -> Vec<(Fixed, usize)> {
    let (p, t, s) = (craft.pos, craft.target, craft.speed);
    if s <= Fixed::ZERO {
        return Vec::new();
    }
    let Some((len, dir)) = unit((t.x - p.x, t.z - p.z)) else { return Vec::new() };
    let most = Fixed::from_int(HORIZON);
    let reach = |f: &MovingField| f.radius + craft.body + margin / Fixed::from_int(2);
    // Straight on, where each field will be when the craft gets there: at the speed allowed, and
    // at the speed it flies now where that is more (Armada I warp, or slowing to a cap). Clear
    // only if clear at both; the earlier meeting counts. A craft slower now than allowed gets up
    // to speed late by up to [`SPEED_UP`] seconds (at rest), and no field may come over where it
    // starts meanwhile: that meeting counts too.
    let now = craft.moving.min(s);
    let late = (s - now) / s * Fixed::from_int(SPEED_UP);
    let met: Vec<(Fixed, usize)> = fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            // A field behind the craft that moves along its course slower than it flies now is
            // outrun where it also passes clear of the craft's body: no reason to turn for it
            // (the margin is not kept from it).
            let outrun = dot((f.centre.x - p.x, f.centre.z - p.z), dir) < Fixed::ZERO && dot(f.velocity, dir) < now;
            let r = if outrun { f.radius + craft.body } else { reach(f) };
            let at = |speed: Fixed| meets(p, dir, speed, (len / speed).min(most), f, r);
            let faster = (craft.moving > s).then(|| at(craft.moving)).flatten();
            let slow = (late > Fixed::ZERO)
                .then(|| {
                    let g = MovingField { centre: Vec3 { x: f.centre.x + f.velocity.0 * late, z: f.centre.z + f.velocity.1 * late, ..f.centre }, ..*f };
                    meets(p, dir, Fixed::ZERO, late, f, r).or_else(|| meets(p, dir, s, (len / s).min(most), &g, r).map(|t| t + late))
                })
                .flatten();
            let first = [at(s), faster, slow].into_iter().flatten().min()?;
            Some((first, i))
        })
        .collect();
    met
}

/// The craft's way round field `f` along `e` (seen from the field) for `l`, at speed `s`: the time
/// to the tangent point, its velocity `vf + k e`, that velocity's direction and the speed `k`
/// seen from the field.
fn solve(f: &MovingField, e: V2, l: Fixed, s: Fixed) -> Option<(Fixed, V2, V2, Fixed)> {
    let vf = f.velocity;
    let drift = unit(vf).map_or(Fixed::ZERO, |(d, _)| d);
    let ve = dot(vf, e);
    let disc = ve * ve - drift * drift + s * s;
    if disc <= Fixed::ZERO {
        return None;
    }
    let k = -ve + disc.sqrt();
    if k < s / Fixed::from_int(SLOW_PASS) {
        return None;
    }
    let w = (vf.0 + e.0 * k, vf.1 + e.1 * k);
    Some(((l / k).min(Fixed::from_int(HORIZON)), w, unit(w)?.1, k))
}

/// The fields in the way of `craft`, given its straight-on `met`ings (non-empty): those met, and
/// those a way round one of them runs into, and so on. Ways go round these only, so a way never
/// wraps round a belt's fields its course does not cross.
fn in_way(craft: &Craft, margin: Fixed, fields: &[MovingField], met: &[(Fixed, usize)]) -> Vec<bool> {
    let (p, s) = (craft.pos, craft.speed);
    let most = Fixed::from_int(HORIZON);
    let reach = |f: &MovingField| f.radius + craft.body + margin / Fixed::from_int(2);
    let ring = |f: &MovingField| f.radius + craft.body + margin;
    let mut in_way = vec![false; fields.len()];
    let Some(&(first_met, hit)) = met.iter().min() else { return in_way };
    // As in `judge`: every way stays clear at least until the first meeting straight on.
    let past_first = first_met + ring(&fields[hit]) / s;
    let mut grown: Vec<usize> = met.iter().map(|&(_, i)| i).collect();
    for &i in &grown {
        in_way[i] = true;
    }
    while let Some(i) = grown.pop() {
        let f = &fields[i];
        let r = ring(f);
        for sign in [Fixed::ONE, -Fixed::ONE] {
            let Some((e, l)) = tangent(p, f.centre, r, sign) else { continue };
            let Some((tau, _, wd, k)) = solve(f, e, l, s) else { continue };
            let on_past = (tau + r / k).max(past_first).min(most);
            for (j, g) in fields.iter().enumerate() {
                if !in_way[j] && meets(p, wd, s, on_past, g, reach(g)).is_some() {
                    in_way[j] = true;
                    grown.push(j);
                }
            }
        }
    }
    in_way
}

/// The fields [`judge`] weighs for `craft` (for the path debug overlay): in the way and near
/// enough to matter, with when its straight course meets each, in field order. Empty where the
/// judge finds the way clear without weighing any.
fn judged(craft: &Craft, margin: Fixed, fields: &[MovingField]) -> Vec<(usize, Option<Fixed>)> {
    let (p, t, s) = (craft.pos, craft.target, craft.speed);
    let met = meetings(craft, margin, fields);
    let Some(&(_, hit)) = met.iter().min() else { return Vec::new() };
    if unit(fields[hit].velocity).is_none() {
        return Vec::new();
    }
    let Some((len, _)) = unit((t.x - p.x, t.z - p.z)) else { return Vec::new() };
    let horizon = (len / s).min(Fixed::from_int(HORIZON));
    let in_way = in_way(craft, margin, fields, &met);
    fields
        .iter()
        .enumerate()
        .filter(|&(i, f)| in_way[i] && weighed(p, s, horizon, f, f.radius + craft.body + margin))
        .map(|(i, _)| (i, met.iter().find(|m| m.1 == i).map(|m| m.0)))
        .collect()
}

/// A way past the fields: the aim point, the side it goes round its field, that field's velocity,
/// and its estimated arrival (with the bias against going ahead).
#[derive(Clone, Copy)]
struct Course {
    aim: Vec3,
    side: Fixed,
    velocity: V2,
    arrival: Fixed,
}

/// The craft's way past the moving `fields` this tick; `margin` is the steering margin. `side`
/// is a formation leader's side and the velocity of the field it goes round: a follower whose
/// first field moves the same way goes round that side, and then waits only where waiting is safe
/// and no pass exists, otherwise heads for the tangent point.
pub(super) fn judge(craft: &Craft, margin: Fixed, fields: &[MovingField], side: Option<(Fixed, (Fixed, Fixed))>) -> Judgement {
    let (p, t, s) = (craft.pos, craft.target, craft.speed);
    if s <= Fixed::ZERO || fields.is_empty() {
        return Judgement::clear();
    }
    let Some((len, dir)) = unit((t.x - p.x, t.z - p.z)) else { return Judgement::clear() };
    let most = Fixed::from_int(HORIZON);
    let horizon = (len / s).min(most);
    let half = margin / Fixed::from_int(2);
    let reach = |f: &MovingField| f.radius + craft.body + half;
    let ring = |f: &MovingField| f.radius + craft.body + margin;
    // Straight on: when the course meets each field (see `meetings`).
    let met = meetings(craft, margin, fields);
    let Some(&(first_met, hit)) = met.iter().min() else { return Judgement::clear() };
    // Its speed now, and how late speeding up to the speed allowed makes it (up to [`SPEED_UP`]
    // seconds from rest).
    let now = craft.moving.min(s);
    let late = (s - now) / s * Fixed::from_int(SPEED_UP);
    let field = fields[hit];
    let v = field.velocity;
    let Some((_, along)) = unit(v) else { return Judgement::clear() };
    let forced = side.filter(|&(_, lead)| dot(lead, v) > Fixed::ZERO).map(|(sign, _)| sign);
    // A field coming almost head-on along the course (or straight ahead of it) is gone round
    // anticlockwise, so craft either side of its line do not split.
    let head_on = forced.is_none() && dot(along, dir).abs() >= Fixed::from_f64(HEAD_ON);
    let turn = |a: V2, b: V2| {
        let rate = (craft.turn_rate)();
        if rate > Fixed::ZERO { angle(a, b) / rate } else { Fixed::ZERO }
    };
    // Whether flying `way` at `speed` for `time` from `from`, `late` seconds from now, keeps clear
    // of every field, each where it will be.
    let clear_from = |from: Vec3, way: V2, speed: Fixed, time: Fixed, late: Fixed| {
        fields.iter().all(|g| {
            let g = MovingField { centre: Vec3 { x: g.centre.x + g.velocity.0 * late, z: g.centre.z + g.velocity.1 * late, ..g.centre }, ..*g };
            meets(from, way, speed, time, &g, reach(&g)).is_none()
        })
    };
    // Every way must stay clear at least until the craft would have met the first field straight
    // on, so a way round a field beside the course does not lead into the one ahead of it.
    let past_first = first_met + ring(&fields[hit]) / s;
    let in_way = in_way(craft, margin, fields, &met);
    let solve = |f: &MovingField, e: V2, l: Fixed| solve(f, e, l, s);
    // The behind side of the field met first, where it has one.
    let mut hit_behind = None;
    // Every way round a field near enough to matter: on either side, seen from the field, the
    // tangent to its ring, flown at the craft's speed.
    let mut best: Option<Course> = None;
    // The best way that failed only the test for going ahead of a field.
    let mut slow_ahead: Option<Course> = None;
    // The best checked way back toward where the craft came from: only an escape.
    let mut back: Option<Course> = None;
    for (i, f) in fields.iter().enumerate() {
        let vf = f.velocity;
        let drift = unit(vf).map_or(Fixed::ZERO, |(d, _)| d);
        let r = ring(f);
        if !in_way[i] || !weighed(p, s, horizon, f, r) {
            continue;
        }
        let plus = tangent(p, f.centre, r, Fixed::ONE);
        let minus = tangent(p, f.centre, r, -Fixed::ONE);
        // Ahead of a field, a body's width more where the craft is outside that: the way must
        // clear even if the craft is slower than judged.
        let wider = r + craft.body;
        let outside = unit((f.centre.x - p.x, f.centre.z - p.z)).is_some_and(|(d, _)| d > wider);
        let (wide, wide_minus) = if outside { (tangent(p, f.centre, wider, Fixed::ONE), tangent(p, f.centre, wider, -Fixed::ONE)) } else { (plus, minus) };
        // Behind: of the two ways round, the one leaning against the field's motion.
        let behind = match (plus, minus) {
            _ if drift == Fixed::ZERO => None,
            (Some((a, _)), Some((b, _))) => Some(if dot(b, vf) < dot(a, vf) { -Fixed::ONE } else { Fixed::ONE }),
            _ => None,
        };
        if i == hit {
            hit_behind = behind;
        }
        for (sign, way, wide) in [(Fixed::ONE, plus, wide), (-Fixed::ONE, minus, wide_minus)] {
            if forced.is_some_and(|f| f != sign) || (head_on && i == hit && sign != Fixed::ONE) {
                continue;
            }
            // The fixed head-on side is neither behind nor ahead.
            let ahead = !(head_on && i == hit) && behind.is_some_and(|b| b != sign);
            let Some((e, l)) = (if ahead { wide } else { way }) else { continue };
            let Some((tau, w, wd, k)) = solve(f, e, l) else { continue };
            // On past the tangent point for as long again as the ring is wide, so a notch between
            // two fields close together is no way past.
            let on_past = (tau + r / k).max(past_first).min(most);
            if !clear_from(p, wd, s, on_past, Fixed::ZERO) {
                continue;
            }
            let aim = Vec3 { x: p.x + w.0 * tau, y: t.y, z: p.z + w.1 * tau };
            // Never back: an aim behind the craft, seen toward its point, is no way past (only an
            // escape where the craft can neither pass nor stand).
            let backward = dot((aim.x - p.x, aim.z - p.z), dir) < Fixed::ZERO;
            let rest = (t.x - aim.x, t.z - aim.z);
            let on = unit(rest).map_or(Fixed::ZERO, |(d, r)| d / s + turn(w, r));
            let onto = turn(craft.heading, w);
            let arrival = tau + on + onto;
            // Ahead of a field only where the way clears at the speed the craft flies now, flown
            // from where half the turn onto it takes the craft, and only at half speed or more. A
            // craft heading along the way already has no turn to make and no bias against it (so
            // it does not swing between the sides); it is judged at cruise speed, late by the time
            // speeding up loses it.
            let aligned = angle(craft.heading, wd) <= Fixed::from_f64(ALIGNED);
            let quick = !ahead
                || if aligned {
                    // Speeding up loses it up to a second (at rest) on the way at cruise speed;
                    // meanwhile no field may come over where it starts.
                    fields.iter().all(|g| meets(p, wd, Fixed::ZERO, late, g, reach(g)).is_none()) && clear_from(p, wd, s, on_past, late)
                } else {
                    now * Fixed::from_int(2) >= s && on_past * s <= most * now && {
                        let late = onto / Fixed::from_int(2);
                        let from = Vec3 { x: p.x + craft.heading.0 * now * late, z: p.z + craft.heading.1 * now * late, ..p };
                        clear_from(from, wd, now, on_past * s / now, late)
                    }
                };
            let preferred = arrival + if ahead && !aligned { Fixed::from_int(AHEAD) } else { Fixed::ZERO };
            let course = Course { aim, side: sign, velocity: vf, arrival: preferred };
            let slot = if backward {
                if !quick {
                    continue;
                }
                &mut back
            } else if quick {
                &mut best
            } else {
                &mut slow_ahead
            };
            if slot.is_none_or(|b: Course| preferred < b.arrival) {
                *slot = Some(course);
            }
        }
    }
    let blocking: Vec<usize> = met.iter().map(|&(_, i)| i).collect();
    // Waiting: until each field met is off the craft's line, on the side it moves to.
    let normal = (-dir.1, dir.0);
    let clear_in = blocking.iter().try_fold(Fixed::ZERO, |most_yet, &j| {
        let f = &fields[j];
        let vn = dot(f.velocity, normal);
        let (n, vn) = if vn < Fixed::ZERO { ((-normal.0, -normal.1), -vn) } else { (normal, vn) };
        if vn == Fixed::ZERO {
            return None;
        }
        let h = dot((f.centre.x - p.x, f.centre.z - p.z), n);
        Some(most_yet.max(((reach(f) - h) / vn).max(Fixed::ZERO)))
    }).map(|w| w.min(most));
    // A craft braking to a stand must not be in the way of one of them, where it is or half a
    // second on.
    let ahead = craft.moving / Fixed::from_int(2);
    let stop = Vec3 { x: p.x + dir.0 * ahead, y: p.y, z: p.z + dir.1 * ahead };
    let safe = blocking.iter().all(|&j| misses(p, &fields[j], reach(&fields[j])) && misses(stop, &fields[j], reach(&fields[j])));
    let may_wait = safe && clear_in.is_some();
    let pass = best.map(|c| c.aim);
    let (sign, velocity) = best.or(slow_ahead).map_or((forced.or(hit_behind).unwrap_or(Fixed::ONE), v), |c| (c.side, c.velocity));
    // No checked way: head for the tangent point on `sign`'s side of the field met first,
    // unchecked, rather than fly straight on into it. A point back toward where the craft came
    // from is taken only to escape a field about to run over it; where it could stand, it brakes.
    let tangent_point = |sign: Fixed| match tangent(p, field.centre, ring(&field), sign) {
        Some((e, l)) if dot(e, dir) >= Fixed::ZERO || !safe => Way::Pass(Vec3 { x: p.x + e.0 * l, y: t.y, z: p.z + e.1 * l }),
        _ => Way::Wait,
    };
    if let Some(sign) = forced {
        let way = match best {
            Some(c) => Way::Pass(c.aim),
            None if safe => Way::Wait,
            // The leader's side is ahead of this follower's own field: it judges for itself.
            None if hit_behind.is_some_and(|b| b != sign) => return judge(craft, margin, fields, None),
            None => back.filter(|c| c.side == sign).map_or_else(|| tangent_point(sign), |c| Way::Pass(c.aim)),
        };
        return Judgement { way, side: sign, velocity: v, may_wait: safe, pass };
    }
    let wait = clear_in.filter(|_| safe).map(|w| w + len / s + turn(craft.heading, dir));
    let way = match (best, wait) {
        (None, Some(_)) => Way::Wait,
        // Never straight on into a field: a checked way back where it cannot stand, the best way
        // ahead that failed only for speed, or the tangent behind the field met first.
        (None, None) => match back.filter(|_| !safe).or(slow_ahead) {
            Some(c) => Way::Pass(c.aim),
            None => tangent_point(if head_on { Fixed::ONE } else { hit_behind.unwrap_or(Fixed::ONE) }),
        },
        (Some(c), None) => Way::Pass(c.aim),
        (Some(c), Some(wait)) => if c.arrival >= wait { Way::Wait } else { Way::Pass(c.aim) },
    };
    Judgement { way, side: sign, velocity, may_wait, pass }
}

#[path = "moving_debug.rs"]
mod debug;

#[cfg(test)]
#[path = "moving_tests.rs"]
mod tests;
