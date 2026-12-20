//! Moving asteroid fields as steering obstacles: pass behind, or wait.
//!
//! STA64's own rule, in every profile (only Armada I maps move fields: [`crate::belts`]). Stock
//! Armada I plans as if a moving field were not there and only pushes a craft out of it, so a
//! craft ordered across a belt flies into it and is carried along. Here, before kinematics, a
//! craft whose straight flight would meet a moving field is steered round it:
//!
//! - **Meeting.** The field is taken as moving on at its present velocity (from the belt's saved
//!   place on its path) and the craft as flying straight at its cruise speed. They meet when, seen
//!   from the field, the craft's course comes within the field's radius plus the craft's body
//!   and half the steering margin before the craft reaches its point (at most [`HORIZON`] ahead).
//!   The first field met counts.
//! - **Side.** The craft passes behind the field: round its trailing side, opposite its
//!   motion. The side comes from the field's velocity, not from where the craft is, so every
//!   member of a group that meets the same field goes round the same side and the group stays
//!   together. Fields whose rings the way behind runs into (a belt's fields close together) are
//!   gone round as one: the craft aims behind the last of them.
//! - **Course.** Seen from the field, the craft flies at the tangent to the ring behind it; the
//!   aim point is where that course takes it at cruise speed. Each tick is judged afresh, so the
//!   craft swings back onto its leg as soon as the field has gone by. Nothing is stored.
//! - **Wait or pass.** Passing is estimated as the flight to that tangent and on to the point,
//!   plus the turns there and back at the craft's cruise turn rate; waiting as the time until
//!   the fields met have cleared the craft's line, plus the straight flight and its turn. The
//!   craft waits (brakes, keeping its order) only when passing gains nothing over waiting, or
//!   when it cannot outrun the field behind it, and only where the field will not run over it
//!   as it waits.
//!
//! The push out of a field ([`crate::regions`]) is unchanged; the route planner keeps the belt's
//! authored track and does not see the fields' live places.

use sta_core::{Fixed, Vec3};

use crate::Sim;
use crate::kinematics::atan2;

/// How far ahead a meeting is looked for, seconds.
const HORIZON: i32 = 20;
/// Offsets beyond this (units) are left out, so squared distances cannot overflow.
const LIMIT: i32 = 30_000;

/// A moving field as steering sees it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MovingField {
    pub(crate) centre: Vec3,
    pub(crate) radius: Fixed,
    /// Units per second in X and Z.
    pub(crate) velocity: (Fixed, Fixed),
}

/// The craft being steered.
pub(super) struct Craft {
    pub(super) pos: Vec3,
    pub(super) target: Vec3,
    /// Cruise speed, units per second.
    pub(super) speed: Fixed,
    /// Body radius.
    pub(super) body: Fixed,
    /// Unit heading in X and Z.
    pub(super) heading: (Fixed, Fixed),
    /// Cruise turn rate, radians per second; zero: turns are not counted.
    pub(super) turn_rate: Fixed,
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

/// Whether the craft flying straight at `s` along `dir` for at most `horizon` seconds comes within
/// `reach` of the field; the time of closest approach if so.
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
    let t = (-qd / dot(d, d)).min(horizon);
    let close = (q.0 + d.0 * t, q.1 + d.1 * t);
    if close.0.abs() >= reach || close.1.abs() >= reach {
        return None;
    }
    (dot(close, close) < reach * reach).then_some(t)
}

/// The craft's way past the moving `fields` this tick; `margin` is the steering margin.
pub(super) fn judge(craft: &Craft, margin: Fixed, fields: &[MovingField]) -> Way {
    let (p, t, s) = (craft.pos, craft.target, craft.speed);
    if s <= Fixed::ZERO || fields.is_empty() {
        return Way::Clear;
    }
    let Some((len, dir)) = unit((t.x - p.x, t.z - p.z)) else { return Way::Clear };
    let horizon = (len / s).min(Fixed::from_int(HORIZON));
    let half = margin / Fixed::from_int(2);
    let reach = |f: &MovingField| f.radius + craft.body + half;
    let ring = |f: &MovingField| f.radius + craft.body + margin;
    let Some((_, hit)) = fields
        .iter()
        .enumerate()
        .filter_map(|(i, f)| Some((meets(p, dir, s, horizon, f, reach(f))?, i)))
        .min()
    else {
        return Way::Clear;
    };
    let field = fields[hit];
    let v = field.velocity;
    if v == (Fixed::ZERO, Fixed::ZERO) {
        return Way::Clear;
    }
    // Behind: of the two ways round, the one leaning against the field's motion.
    let sign = {
        let plus = tangent(p, field.centre, ring(&field), Fixed::ONE);
        let minus = tangent(p, field.centre, ring(&field), -Fixed::ONE);
        match (plus, minus) {
            (Some((a, _)), Some((b, _))) if dot(b, v) < dot(a, v) => -Fixed::ONE,
            _ => Fixed::ONE,
        }
    };
    let Some((mut e, mut l)) = tangent(p, field.centre, ring(&field), sign) else { return Way::Clear };
    // Further round the fields that way runs into, to behind the last of them.
    let mut members = vec![hit];
    for _ in 0..fields.len() {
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
        let Some((j, ej, lj)) = next else { break };
        members.push(j);
        (e, l) = (ej, lj);
    }
    // Seen from the field the craft flies along `e`: its own velocity is `v + k e` at cruise speed.
    let ve = dot(v, e);
    let disc = ve * ve - dot(v, v) + s * s;
    let pass = (disc > Fixed::ZERO)
        .then(|| -ve + disc.sqrt())
        .filter(|&k| k > Fixed::ZERO)
        .map(|k| {
            let tau = l / k;
            let w = (v.0 + e.0 * k, v.1 + e.1 * k);
            (Vec3 { x: p.x + w.0 * tau, y: t.y, z: p.z + w.1 * tau }, w, tau)
        });
    let turn = |a: V2, b: V2| {
        if craft.turn_rate > Fixed::ZERO { angle(a, b) / craft.turn_rate } else { Fixed::ZERO }
    };
    // Waiting: until the fields met are off the craft's line, on the side they move to.
    let mut normal = (-dir.1, dir.0);
    let mut vn = dot(v, normal);
    if vn < Fixed::ZERO {
        normal = (-normal.0, -normal.1);
        vn = -vn;
    }
    let clear_in = (vn > Fixed::ZERO).then(|| {
        members.iter().map(|&j| {
            let f = &fields[j];
            let h = dot((f.centre.x - p.x, f.centre.z - p.z), normal);
            ((reach(f) - h) / vn).max(Fixed::ZERO)
        }).max().unwrap_or(Fixed::ZERO)
    });
    // A craft standing still must not be in the way of one of them.
    let safe = members.iter().all(|&j| {
        let f = &fields[j];
        let q = (p.x - f.centre.x, p.z - f.centre.z);
        let r = reach(f);
        match unit(f.velocity) {
            Some((_, u)) if dot(q, u) > Fixed::ZERO => cross(u, q).abs() >= r,
            _ => q.0.abs() >= r || q.1.abs() >= r || dot(q, q) >= r * r,
        }
    });
    let wait = clear_in.filter(|_| safe).map(|w| w + len / s + turn(craft.heading, dir));
    match (pass, wait) {
        (None, Some(_)) => Way::Wait,
        (None, None) => Way::Clear,
        (Some((aim, _, _)), None) => Way::Pass(aim),
        (Some((aim, w, tau)), Some(wait)) => {
            let rest = (t.x - aim.x, t.z - aim.z);
            let on = unit(rest).map_or(Fixed::ZERO, |(d, r)| d / s + turn(w, r));
            let passing = tau + on + turn(craft.heading, w);
            if passing >= wait { Way::Wait } else { Way::Pass(aim) }
        }
    }
}

#[cfg(test)]
#[path = "moving_tests.rs"]
mod tests;
