//! Moving asteroid fields as steering obstacles: pass behind, or wait.
//!
//! STA64's own rule, in every profile. Armada I moves the fields a map binds to a belt; the
//! Armada II family reads the binding but never moves them; Native moves them
//! ([`crate::belts`]). Stock Armada I plans as if a moving field were not there and only pushes a
//! craft out of it, so a craft ordered across a belt flies into it and is carried along. Here,
//! before kinematics, a craft whose straight flight would meet a moving field is steered round it:
//!
//! - **Meeting.** The field is taken as moving on at its present velocity (from the belt's saved
//!   place on its path) and the craft as flying straight at its speed now allowed (cruise speed
//!   under its nebula, freighter and group pace caps). They meet when, seen from the field, the
//!   craft's course comes within the field's radius plus the craft's body and half the steering
//!   margin before the craft reaches its point (at most [`HORIZON`] ahead). The field the craft
//!   would enter first counts.
//! - **Side.** The craft passes behind the field: round its trailing side, opposite its
//!   motion. The side comes from the field's velocity, not from where the craft is, so craft that
//!   meet the same field go round the same side; a field coming almost head-on along the course
//!   (or straight ahead of it, within [`HEAD_ON`]) is always gone round anticlockwise. Fields whose rings the way behind
//!   runs into (a belt's fields close together), and fields met on the way to the aim point, are
//!   gone round as one: the craft aims behind the last of them.
//! - **Course.** Seen from the field, the craft flies at the tangent to the ring behind it; the
//!   aim point is where that course takes it. Each tick is judged afresh, so the craft swings back
//!   onto its leg as soon as the field has gone by. Nothing is stored.
//! - **Wait or pass.** Passing is estimated as the flight to that tangent and on to the point,
//!   plus the turns there and back at the craft's cruise turn rate; waiting as the time until
//!   every field met on the straight line has cleared it, plus the straight flight and its turn.
//!   The craft waits (brakes, keeping its order) only when passing gains nothing over waiting, or
//!   when it cannot outrun the field behind it, and only where no field met will run over it,
//!   where it is and half a second ahead.
//! - **Formations.** A formation's leader decides for its group: when it waits, its followers
//!   wait where waiting is safe for them; otherwise, and when it passes, they go round its side
//!   (if their first field moves the way its field does). A follower that cannot pass waits where
//!   that is safe, or heads for the tangent point; it never flies straight on into a field.
//!
//! The push out of a field ([`crate::regions`]) is unchanged; the route planner keeps the belt's
//! authored track and does not see the fields' live places.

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
}

impl Judgement {
    fn clear() -> Judgement {
        Judgement { way: Way::Clear, side: Fixed::ONE, velocity: (Fixed::ZERO, Fixed::ZERO), may_wait: false }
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
        let speeds: Vec<Fixed> = self.units.iter().map(|u| allowed_speed(u, caps, &combat, &pace)).collect();
        let model = self.content.as_deref().map_or(crate::kinematics::Model::Native, crate::kinematics::Model::for_content);
        let mut leaders = Vec::new();
        let mut decisions = Vec::new();
        for g in self.groups.iter().filter(|g| g.mode == crate::command::MoveMode::Formation && g.members.len() >= 2) {
            let Some(u) = self.units.get(g.leader) else { continue };
            let Some(target) = u.target.filter(|_| u.mobile()) else { continue };
            let turn = || crate::kinematics::cruise_turn_rate(self.content.as_deref(), u, model);
            let speed = allowed_speed(u, caps, &combat, &pace);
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

/// The speed `u` may fly now: its cruise speed under the tick's caps, its attack approach's cap
/// (`combatSpeed`) and its group's pace.
fn allowed_speed(u: &crate::Unit, caps: &[(EntityId, (Fixed, Fixed))], combat: &[(EntityId, Fixed)], pace: &[(EntityId, crate::group::pace::PaceCap)]) -> Fixed {
    use crate::group::pace::PaceCap;
    let mut s = u.stats.max_speed;
    if let Ok(i) = caps.binary_search_by_key(&u.id, |c| c.0) {
        s = s.min(caps[i].1.0);
    }
    if let Ok(i) = combat.binary_search_by_key(&u.id, |c| c.0) {
        s = s.min(combat[i].1);
    }
    if let Ok(i) = pace.binary_search_by_key(&u.id, |c| c.0) {
        s = match pace[i].1 {
            PaceCap::A1LeaderThrottle(share) => s.min(u.stats.max_speed * share),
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
    let met: Vec<(Fixed, usize)> =
        fields.iter().enumerate().filter_map(|(i, f)| Some((meets(p, dir, s, horizon, f, reach(f))?, i))).collect();
    let Some(&(_, hit)) = met.iter().min() else { return Judgement::clear() };
    let field = fields[hit];
    let v = field.velocity;
    let Some((drift, along)) = unit(v) else { return Judgement::clear() };
    let forced = side.filter(|&(_, lead)| dot(lead, v) > Fixed::ZERO).map(|(sign, _)| sign);
    // Behind: of the two ways round, the one leaning against the field's motion; head-on (or
    // straight behind), anticlockwise.
    let sign = forced.unwrap_or_else(|| {
        if dot(along, dir).abs() >= Fixed::from_f64(HEAD_ON) {
            return Fixed::ONE;
        }
        let plus = tangent(p, field.centre, ring(&field), Fixed::ONE);
        let minus = tangent(p, field.centre, ring(&field), -Fixed::ONE);
        match (plus, minus) {
            (Some((a, _)), Some((b, _))) if dot(b, v) < dot(a, v) => -Fixed::ONE,
            _ => Fixed::ONE,
        }
    });
    let Some((mut e, mut l)) = tangent(p, field.centre, ring(&field), sign) else { return Judgement::clear() };
    let mut members = vec![hit];
    // The craft's velocity when, seen from the field, it flies along `e`: `v + k e` at its speed.
    let solve = |e: V2, l: Fixed| {
        let ve = dot(v, e);
        let disc = ve * ve - drift * drift + s * s;
        if disc <= Fixed::ZERO {
            return None;
        }
        let k = -ve + disc.sqrt();
        if k < s / Fixed::from_int(SLOW_PASS) {
            return None;
        }
        let tau = (l / k).min(most);
        let w = (v.0 + e.0 * k, v.1 + e.1 * k);
        Some((Vec3 { x: p.x + w.0 * tau, y: t.y, z: p.z + w.1 * tau }, w, tau))
    };
    let mut pass = None;
    for _ in 0..=2 * fields.len() {
        // Further round the fields that way runs into, to behind the last of them.
        let next = fields.iter().enumerate().filter(|(j, _)| !members.contains(j)).find_map(|(j, f)| {
            let r = ring(f);
            let w = (f.centre.x - p.x, f.centre.z - p.z);
            let bound = l + r + r;
            if w.0.abs() > bound || w.1.abs() > bound {
                return None;
            }
            let along = dot(w, e);
            if along <= Fixed::ZERO || along > l + r || cross(e, w).abs() >= r {
                return None;
            }
            let (ej, lj) = tangent(p, f.centre, r, sign)?;
            (sign * cross(e, ej) > Fixed::ZERO).then_some((j, ej, lj))
        });
        if let Some((j, ej, lj)) = next {
            members.push(j);
            (e, l) = (ej, lj);
            continue;
        }
        pass = solve(e, l);
        let Some((_, w, tau)) = pass else { break };
        // Another field met on the way to the aim point: go round it too, or give up passing.
        let Some((_, way)) = unit(w) else { break };
        // (A field gone round already is looked at again if it drifts against the first one.)
        let other = fields.iter().enumerate().filter(|(j, f)| !members.contains(j) || f.velocity != v).find_map(|(j, f)| {
            meets(p, way, s, tau, f, reach(f)).map(|at| (j, at))
        });
        let Some((j, at)) = other else { break };
        // Seen from the first field, the other one drifts at the difference of their velocities:
        // go round where it will be when the craft would meet it.
        let f = &fields[j];
        let drift = (f.velocity.0 - v.0, f.velocity.1 - v.1);
        let there = Vec3 { x: f.centre.x + drift.0 * at, y: f.centre.y, z: f.centre.z + drift.1 * at };
        match tangent(p, there, ring(f), sign) {
            Some((ej, lj)) if sign * cross(e, ej) > Fixed::ZERO => {
                if !members.contains(&j) {
                    members.push(j);
                }
                (e, l) = (ej, lj);
                pass = None;
            }
            _ => {
                pass = None;
                break;
            }
        }
    }
    let turn = |a: V2, b: V2| {
        let rate = (craft.turn_rate)();
        if rate > Fixed::ZERO { angle(a, b) / rate } else { Fixed::ZERO }
    };
    // Every field in the way: those met on the straight line and those gone round.
    let mut blocking: Vec<usize> = met.iter().map(|&(_, i)| i).chain(members.iter().copied()).collect();
    blocking.sort_unstable();
    blocking.dedup();
    // Waiting: until each is off the craft's line, on the side it moves to.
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
    if forced.is_some() {
        let way = match pass {
            Some((aim, _, _)) => Way::Pass(aim),
            None if safe => Way::Wait,
            None => Way::Pass(Vec3 { x: p.x + e.0 * l, y: t.y, z: p.z + e.1 * l }),
        };
        return Judgement { way, side: sign, velocity: v, may_wait: safe };
    }
    let wait = clear_in.filter(|_| safe).map(|w| w + len / s + turn(craft.heading, dir));
    let way = match (pass, wait) {
        (None, Some(_)) => Way::Wait,
        (None, None) => Way::Clear,
        (Some((aim, _, _)), None) => Way::Pass(aim),
        (Some((aim, w, tau)), Some(wait)) => {
            let rest = (t.x - aim.x, t.z - aim.z);
            let on = unit(rest).map_or(Fixed::ZERO, |(d, r)| d / s + turn(w, r));
            let passing = tau + on + turn(craft.heading, w);
            if passing >= wait { Way::Wait } else { Way::Pass(aim) }
        }
    };
    Judgement { way, side: sign, velocity: v, may_wait }
}

#[cfg(test)]
#[path = "moving_tests.rs"]
mod tests;
