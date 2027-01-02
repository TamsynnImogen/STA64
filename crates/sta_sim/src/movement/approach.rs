//! Attack approach (SIM-36): how a craft with an attack target closes on it.
//! Implements D5, D9.
//!
//! Distances are surface to surface: `D` = centre distance minus both
//! bounding radii. `W` is the attacker's weapon range: the longest range of
//! its regular weapons (no specials, point defence or resource beams; which
//! weapons the engine takes is not established, the ships measured have one
//! range), plus the target's radius when the target is a craft.
//!
//! - **Closing in.** The attacker flies toward a point `R_target + R_own + 50`
//!   short of the target, on its own side, while `D > W - buffer - R_target`,
//!   with `buffer = min(0.2 W + 5, 50)` (stock) or, under `attack_buffer_roots`,
//!   `0.2 W + 5` below 100 and 80 from there (the Roots engine). Then it brakes
//!   where it is and turns to face the target. The test runs every tick, so a
//!   target that moves away restarts the approach. Read from the executable
//!   (both engines), static; the stop distances measured on both engines for a
//!   small and a large class. The approach also
//!   closes until the target is within the weapons' reach: range plus both radii
//!   under `fire_reach_radii` (measured on stock Armada II, #883), else centre to
//!   centre.
//! - **Speed.** When the target is slower than `combatSpeed` and nearer than
//!   `cfg_MIN_MOVE_WARP_DISTANCE` (`RTS_CFG.h`, typed in `Rules::approach`),
//!   the approach is capped at `combatSpeed`: at once under
//!   `attack_combat_speed` (stock), only once in weapon range otherwise (the
//!   Roots engine, which closes at `impulseSpeed`). Read from the executable,
//!   measured. Stock Armada II with an ordered attack pattern: at `combatSpeed` and without warp
//!   from any distance (measured; `movement::rules`). Roots closes in as without a pattern (measured).
//!   The original steers at the pattern's own point meanwhile, STA64 at the usual goal, so that
//!   detours and the stuck-order watch work as in any attack.
//! - **Warp.** From the warp distance out, a craft whose `warpSpeed` exceeds
//!   its `impulseSpeed` goes to warp once it faces the goal (cosine above 0.99)
//!   at more than 0.9 of impulse speed. The combat-speed cap ends it (stock:
//!   at the warp distance), else the engine's lead rule near the goal (Roots:
//!   about 450 to 500 from the target). Stock (1100) and STA2 Classic on Roots
//!   (1100) warp; Roots and Fleet Ops (999999) never do. Measured on stock and
//!   on Roots + Classic (distances 700 to 3800); the entry conditions and the
//!   lead rule read from the executable, static.
//! - **The shape of warp** (`warp_shape`, #1102 part 2; stock Armada II): no speed ramp. The
//!   planners here only decide whether a craft warps; the movement step
//!   (`kinematics::step_shaped`) holds its speed over a short ramp, shifts it forward and puts
//!   it at warp speed, and mirrors that on the way out. The heading is tested to enter warp
//!   and not to stay at it: a craft at warp steers with its normal controller and follows a
//!   new line at warp. Measured, repeated (the turn at warp once). Without the switch speed
//!   ramps both ways and a craft at warp flies straight and brakes to turn.
//! - **Attack patterns** (Armada II family: stock, Fleet Operations 3.x and 4.0, Roots; one
//!   engine routine each, unchanged by every hook). Once the craft no longer closes in, an
//!   ordered pattern (or, under Roots, the one a computer or neutral craft's buffer slots pick) is
//!   flown at no more than `combatSpeed`, every aim point kept on the map. Fly-by
//!   ([`flyby_aim`]): runs from an anchor past the target on a side drawn at random, then
//!   back from where it ended on the other side. Circle ([`circle_aim`]): an orbit at
//!   `cfgDOGFIGHT_RADIUS_MODIFIER` times the target's radius, aimed `ANCHOR_PURSUIT_POINT_ANGLE`
//!   ahead. Cloverleaf ([`cloverleaf_aim`]). Read from the executables, static; not measured.
//!   Native keeps STA64's own pattern steering.
//! - Not modelled: the engine's AI fleets (a fleet member at low or medium
//!   movement autonomy may not close in or warp; STA64 has no AI fleets yet),
//!   the engine's 10 Hz AI tick.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, UnitDef};
use sta_core::{EntityId, Fixed, TICK_HZ, Tick, Vec3};

use super::rules;
use crate::command::AttackMode;
use crate::avoid::object_centre;
use crate::kinematics::Plan;
use crate::orders::missile_detonator::{self, DetonatorUse, MissileCourse};
use crate::movement::gravity::GravityWells;
use crate::world::{Entity, EntityKind, Fnv, Table};
use crate::Sim;

/// Aim along a pass, an orbit or a succession of lobes. This uses the normal
/// fixed-point movement controller and keeps its waypoints outside the hulls.
fn pattern_aim(
    mode: AttackMode,
    ship: &Entity,
    target: &Entity,
    radial: (Fixed, Fixed),
    distance: Fixed,
    range: Fixed,
    clearance: Fixed,
) -> Vec3 {
    let (x, z) = if distance > Fixed::ZERO {
        (radial.0 / distance, radial.1 / distance)
    } else {
        (-ship.heading.0, -ship.heading.1)
    };
    let near = clearance + Fixed::from_int(20);
    let orbit = (range * Fixed::from_f64(0.65)).max(near);
    let lead = (orbit / Fixed::from_int(2)).max(Fixed::from_int(40));
    let (radius, tangent) = match mode {
        AttackMode::FlyBy => {
            let along = ship.heading.0 * x + ship.heading.1 * z;
            if along > Fixed::ZERO && distance < orbit {
                (orbit, lead)
            } else {
                (near, lead)
            }
        }
        AttackMode::Circle => (orbit, lead),
        AttackMode::Cloverleaf => {
            // A lobe curves out on one side of the current quadrant and back
            // in on the other. Each crossing advances through the next lobe.
            let lobe = (x * x - z * z).abs();
            (near + (orbit - near) * lobe, lead)
        }
    };
    Vec3 {
        x: target.pos.x + x * radius - z * tangent,
        z: target.pos.z + z * radius + x * tangent,
        y: target.pos.y,
    }
}

/// The radius of a cloverleaf's lobes and the target's own, which the lobes keep clear of. A lobe reaches out to twice
/// its radius beyond the target's.
fn cloverleaf_radii(target_radius: Fixed, weapon_range: Fixed, scan_range: Fixed, modifier: Fixed) -> (Fixed, Fixed) {
    let diagonal_radius = target_radius * Fixed::from_f64(1.42);
    let radius = (diagonal_radius * modifier).min(weapon_range)
        .min((scan_range - diagonal_radius) / Fixed::from_int(2))
        .max(Fixed::from_int(50));
    (radius, diagonal_radius)
}

// Armada II uses the target's bounding sphere for lobe size, the attacker's scan
// range to limit it, and an orbit around the target if the lobes would run off-map.
// Read from the executable, static. Steering uses STA64's regular movement controller.
pub(super) fn cloverleaf_aim(
    ship: &Entity,
    target: Vec3,
    target_radius: Fixed,
    weapon_range: Fixed,
    scan_range: Fixed,
    modifier: Fixed,
    bounds: Option<(Vec3, Vec3)>,
) -> Vec3 {
    let (radius, diagonal_radius) = cloverleaf_radii(target_radius, weapon_range, scan_range, modifier);
    let offset = (radius + diagonal_radius) / Fixed::from_f64(1.42);
    let extent = radius * Fixed::from_int(2) + offset;
    let (dx, dz) = (ship.pos.x - target.x, ship.pos.z - target.z);
    let left = dx < Fixed::ZERO;
    let north = dz > Fixed::ZERO;
    let near_edge = bounds.is_some_and(|(lo, hi)| {
        (if left { target.x - extent < lo.x } else { target.x + extent > hi.x })
            || (if north { target.z + extent > hi.z } else { target.z - extent < lo.z })
    });
    let (centre, radius, angle) = if near_edge {
        (target, offset, crate::kinematics::pi() / Fixed::from_int(6))
    } else {
        let (hx, hz) = ship.heading;
        let inside = dx.abs() < offset && dz.abs() < offset;
        // Inside the centre square, heading decides when pursuit switches to the next lobe.
        let (left, north) = match (left, north) {
            (true, true) if inside && hx > hz => (true, false),
            (true, false) if inside && hz > -hx => (false, false),
            (false, false) if inside && hx > hz => (false, true),
            (false, true) if inside && hz < -hx => (true, true),
            quadrant => quadrant,
        };
        let centre = Vec3 {
            x: target.x + if left { -offset } else { offset },
            z: target.z + if north { offset } else { -offset },
            y: ship.pos.y,
        };
        (centre, radius, -crate::kinematics::pi() / Fixed::from_int(6))
    };
    let radial = (ship.pos.x - centre.x, ship.pos.z - centre.z);
    let radial = if radial == (Fixed::ZERO, Fixed::ZERO) { (-ship.heading.0, -ship.heading.1) } else { crate::world::unit_heading(radial) };
    let (x, z) = crate::kinematics::rotate_by(radial, angle);
    Vec3 { x: centre.x + x * radius, z: centre.z + z * radius, y: ship.pos.y }
}

/// How many points of a curve ([`circle_point`], [`open_point`]) are tried: more than one round of every pattern.
const CURVE_POINTS: usize = 24;

/// The aim point of a circle flown as `aim` gives it, one way round or (`true`) the other, kept off
/// what the craft cannot reach. A circle with every point open is flown the engines' way round. Of any
/// other the craft flies the open part to and fro: on the way it is heading, and back where the next
/// point is not open. STA64's own rule, as [`open_point`]; past the closed part the way would lead
/// through the target.
fn circle_point(ship: &Entity, aim: impl Fn(&Entity, bool) -> Vec3, free: impl Fn(Vec3) -> Vec3) -> Vec3 {
    let open = |point: Vec3| free(point) == point;
    let mut round = ship.clone();
    let whole = (0..CURVE_POINTS).all(|_| {
        round.pos = aim(&round, false);
        open(round.pos)
    });
    let ways = [aim(ship, false), aim(ship, true)];
    if whole {
        return ways[0];
    }
    let toward = |p: Vec3| ship.heading.0 * (p.x - ship.pos.x) + ship.heading.1 * (p.z - ship.pos.z);
    let back = toward(ways[1]) > toward(ways[0]);
    let ways = if back { [ways[1], ways[0]] } else { ways };
    ways.into_iter().find(|&point| open(point)).unwrap_or_else(|| open_point(ship, |at| aim(at, false), free))
}

/// The aim point of a cloverleaf, `aim` ahead of a craft, kept off what the craft cannot reach: a
/// point is open where `free`, the nearest place the craft can reach, leaves it. When the point ahead
/// is not, the next point the pattern leads to from there that is open, and no nearer to the craft than
/// the point ahead, takes its place, else the farthest open one. With none open (a pattern inside the
/// station it is flown round) the craft flies along the edge: the point ahead moved to the nearest free
/// place. STA64's own rule; the engines only pull the point back to the map's edge and let ships slide
/// over stations (read from the executables, static). A craft that reaches the edge there, or that of
/// the solid, has the point beside itself from then on and would stand.
fn open_point(ship: &Entity, aim: impl Fn(&Entity) -> Vec3, free: impl Fn(Vec3) -> Vec3) -> Vec3 {
    use crate::combat::ordnance_motion::{difference, length};
    let first = aim(ship);
    if free(first) == first {
        return first;
    }
    let step = length(difference(first, ship.pos));
    let mut ahead = ship.clone();
    let mut point = first;
    let mut farthest: Option<(Fixed, Vec3)> = None;
    for _ in 1..CURVE_POINTS {
        let way = (point.x - ahead.pos.x, point.z - ahead.pos.z);
        if way != (Fixed::ZERO, Fixed::ZERO) {
            ahead.heading = crate::world::unit_heading(way);
        }
        ahead.pos = point;
        point = aim(&ahead);
        if free(point) == point {
            let way = length(difference(point, ship.pos));
            if way >= step {
                return point;
            }
            if farthest.is_none_or(|(most, _)| way > most) {
                farthest = Some((way, point));
            }
        }
    }
    farthest.map_or_else(|| free(first), |(_, point)| point)
}

/// What a craft's weapons give its attack patterns (the Armada II family, read from the
/// executable, static): the longest range of all its weapons, special weapons included; the
/// longest range of its regular weapons (those not marked `special`); and whether a regular weapon
/// is aimed at a point (`targetLocation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct PatternReach {
    pub(crate) all: Fixed,
    pub(crate) regular: Fixed,
    pub(crate) point_aimed: bool,
}

pub(crate) fn pattern_reach(db: &ContentDb, def: &UnitDef) -> PatternReach {
    let mut reach = PatternReach::default();
    for w in def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)) {
        reach.all = reach.all.max(w.range);
        if w.base.special != Some(true) {
            reach.regular = reach.regular.max(w.range);
            reach.point_aimed |= w.base.targets.location == Some(true);
        }
    }
    reach
}

/// The fly-by's run past its pass point, as a share of the longest regular weapon range (a hard
/// constant of every Armada II engine, not a config entry; read from the executable, static).
fn flyby_length_modifier() -> Fixed {
    Fixed::from_f64(0.8)
}

/// How near the craft must come to a fly-by run's aim point for the next run to start (the
/// engines compare the square of it; read from the executable, static).
fn flyby_threshold() -> Fixed {
    Fixed::from_int(25)
}

/// The smallest circle radius of a craft with a regular weapon aimed at a point (read from the
/// executable, static).
fn circle_point_aimed_min_radius() -> Fixed {
    Fixed::from_int(200)
}

/// A craft's fly-by run (the Armada II family): the target it is flown against, the anchor the run
/// started from and the side of the target it passes on. Started at the first fly-by update of an
/// attack, from where the craft is, on a side drawn from the simulation's random stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FlyByRun {
    pub(crate) target: EntityId,
    pub(crate) anchor: Vec3,
    pub(crate) side: bool,
    /// Where the craft was at the last update.
    pub(crate) last: Vec3,
}

impl FlyByRun {
    /// This run at the next update, with the craft at `own`; or the next run from there, when the craft
    /// flew part of this one and now stands: the flight model took its aim for the end of an order, or
    /// something (the map's edge, a station, its target) holds it off the aim, at whatever speed it
    /// pushes. Slower than one unit a second counts as standing. STA64's own rule; the engines end a run
    /// only near its aim ([`flyby_threshold`]).
    pub(super) fn after_a_stand(self, own: Vec3) -> FlyByRun {
        use crate::combat::ordnance_motion::{difference, length};
        let stands = length(difference(own, self.last)) < Fixed::ONE / Fixed::from_int(TICK_HZ as i32);
        if stands && length(difference(own, self.anchor)) > flyby_threshold() {
            FlyByRun { anchor: own, side: !self.side, last: own, ..self }
        } else {
            FlyByRun { last: own, ..self }
        }
    }
}

/// The Armada II family's fly-by aim (read from the executable, static; the same routine in
/// every Armada II engine). From the anchor `A` the run passes the target `T` at `radius` on its
/// side: the pass point `P` is `T` plus `T - A` turned a quarter turn about the vertical (its
/// height kept) and scaled to `radius`. The aim runs on along `A -> P` past `P` by
/// [`flyby_length_modifier`] times `regular` (the longest regular range) less `radius`. When the
/// craft at `own` comes within [`flyby_threshold`] of that aim, the next run starts from `own`
/// on the other side (this update still flies to the aim found).
pub(crate) fn flyby_aim(run: &mut FlyByRun, own: Vec3, target: Vec3, radius: Fixed, regular: Fixed) -> Vec3 {
    use crate::combat::ordnance_motion::{difference, length};
    let d = difference(target, run.anchor);
    let span = length(d);
    let pass = if span == Fixed::ZERO {
        target
    } else {
        let turned = if run.side { Vec3 { x: -d.z, y: d.y, z: d.x } } else { Vec3 { x: d.z, y: d.y, z: -d.x } };
        Vec3 { x: target.x + turned.x * radius / span, y: target.y + turned.y * radius / span, z: target.z + turned.z * radius / span }
    };
    let run_line = difference(pass, run.anchor);
    let run_len = length(run_line);
    let aim = if run_len == Fixed::ZERO {
        pass
    } else {
        let scale = (run_len + regular * flyby_length_modifier() - radius) / run_len;
        Vec3 { x: run.anchor.x + run_line.x * scale, y: run.anchor.y + run_line.y * scale, z: run.anchor.z + run_line.z * scale }
    };
    if length(difference(aim, own)) < flyby_threshold() {
        run.anchor = own;
        run.side = !run.side;
    }
    aim
}

/// The fly-by's pass radius: the longest weapon range or twice the two bounding radii, whichever
/// is smaller (read from the executable, static).
pub(crate) fn flyby_radius(reach: PatternReach, target_radius: Fixed, own_radius: Fixed) -> Fixed {
    reach.all.min(Fixed::from_int(2) * (target_radius + own_radius))
}

/// The Armada II family's circle aim (read from the executable, static; the same routine in every
/// Armada II engine). The circle's radius is `modifier` (`cfgDOGFIGHT_RADIUS_MODIFIER`) times the
/// target's bounding radius, at most the longest weapon range, and for a craft with a point-aimed
/// regular weapon at least [`circle_point_aimed_min_radius`]. Its centre is over the target at the
/// lower of the craft's own height and the height at which a point on the circle is exactly at
/// that range. The aim is the point on the circle `angle` ahead of the craft's own bearing from the
/// centre (`ANCHOR_PURSUIT_POINT_ANGLE`).
pub(crate) fn circle_aim(ship: &Entity, target: Vec3, target_radius: Fixed, reach: PatternReach, modifier: Fixed, angle: Fixed) -> Vec3 {
    let mut radius = reach.all.min(modifier * target_radius);
    if reach.point_aimed && radius < circle_point_aimed_min_radius() {
        radius = circle_point_aimed_min_radius();
    }
    // INTERIM: a radius raised past the weapon range leaves no height at range; the engine takes
    // the root of a negative number there. STA64 takes zero.
    let at_range = (reach.all * reach.all - radius * radius).max(Fixed::ZERO).sqrt();
    let centre = Vec3 { x: target.x, y: at_range.min(ship.pos.y), z: target.z };
    let radial = (ship.pos.x - centre.x, ship.pos.z - centre.z);
    let radial = if radial == (Fixed::ZERO, Fixed::ZERO) { (-ship.heading.0, -ship.heading.1) } else { crate::world::unit_heading(radial) };
    let (x, z) = crate::kinematics::rotate_by(radial, -angle);
    Vec3 { x: centre.x + x * radius, y: centre.y, z: centre.z + z * radius }
}

/// An attack pattern's aim point kept on the map, as every pattern of the Armada II family keeps
/// it (read from the executable, static).
fn keep_on_map(aim: Vec3, bounds: Option<(Vec3, Vec3)>) -> Vec3 {
    crate::boundary::keep_on_map(aim, bounds, Fixed::ZERO)
}

/// Phase of a craft in [`Warp`].
pub(crate) const IN_WARP: u8 = 1;
/// Dropping out: speed falls straight to the approach's limit.
pub(crate) const WARP_OUT: u8 = 2;
/// Entering warp under `warp_shape`: on its ramp, still at the speed it had.
pub(crate) const ENTERING: u8 = 3;

/// Stretch factor: the gain on the ratio of warp to impulse speed (read from the executable, static).
fn stretch_gain() -> Fixed {
    Fixed::from_f64(0.6)
}
/// Stretch factor: the offset added to the impulse speed (read from the executable, static).
fn stretch_offset() -> Fixed {
    Fixed::from_f64(0.1)
}
/// Stretch factor: its lowest value (read from the executable, static; not measured).
fn stretch_min() -> Fixed {
    Fixed::from_f64(1.5)
}
/// Stretch factor: its highest value (read from the executable, static; measured).
fn stretch_max() -> Fixed {
    Fixed::from_int(6)
}
/// Warp ramp: its shortest length in seconds (read from the executable, static; measured).
fn ramp_min() -> Fixed {
    Fixed::from_f64(0.1)
}
/// Warp ramp: its longest length in seconds (read from the executable, static; not measured).
fn ramp_max() -> Fixed {
    Fixed::from_int(3)
}

/// The stretch factor of a craft whose warp speed is `vw` and impulse speed `vi` (both as this
/// tick's speed ceiling leaves them): the gain times `vw / (vi + offset)`, within its bounds,
/// and the lowest value when warp is no faster than impulse. Read from the executable, static.
pub(crate) fn stretch(vw: Fixed, vi: Fixed) -> Fixed {
    if vw <= vi {
        return stretch_min();
    }
    (stretch_gain() * vw / (vi + stretch_offset())).max(stretch_min()).min(stretch_max())
}

/// The length of a warp ramp in ticks: `2 R (S - 1) / dv` seconds for a craft of bounding
/// radius `R`, stretch factor `S` and speed change `dv`, within its bounds. Read from the
/// executable, static. INTERIM: rounded up to whole ticks of STA64; the original's time step
/// differs.
pub(crate) fn ramp_ticks(radius: Fixed, s: Fixed, dv: Fixed) -> u32 {
    let span = Fixed::from_int(2) * radius * (s - Fixed::ONE);
    // the quotient is only formed where it lies below the upper bound (a tiny `dv` would overflow)
    let secs = if dv <= Fixed::ZERO || dv * ramp_max() <= span { ramp_max() } else { (span / dv).max(ramp_min()) };
    whole_ticks(secs)
}

/// `secs` in ticks, rounded up, at least one.
fn whole_ticks(secs: Fixed) -> u32 {
    let bits = (secs * Fixed::from_int(TICK_HZ as i32)).to_bits().max(0);
    u32::try_from((bits + Fixed::ONE.to_bits() - 1) >> 32).unwrap_or(u32::MAX).max(1)
}

/// The longest ramp [`ramp_ticks`] gives.
pub(crate) fn longest_ramp() -> u32 {
    whole_ticks(ramp_max())
}

/// The ramp of a craft entering or leaving warp under `warp_shape` (#1102 part 2), fixed on
/// the tick it starts: that tick, its length in ticks, and the whole extra forward shift
/// `(S - 1) R` the craft is given over one half of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ramp {
    pub start: Tick,
    pub ticks: u32,
    pub shift: Fixed,
}

impl Ramp {
    /// The ramp of a craft that starts to enter warp on tick `now` at speed `v0` (at most its
    /// impulse speed).
    pub(crate) fn entering(now: Tick, radius: Fixed, vw: Fixed, vi: Fixed, v0: Fixed) -> Ramp {
        let s = stretch(vw, vi);
        Ramp { start: now, ticks: ramp_ticks(radius, s, vw - v0), shift: (s - Fixed::ONE) * radius }
    }

    /// The ramp of a craft that starts to leave warp on tick `now` at speed `v`.
    pub(crate) fn leaving(now: Tick, radius: Fixed, vw: Fixed, vi: Fixed, v: Fixed) -> Ramp {
        let s = stretch(vw, vi);
        Ramp { start: now, ticks: ramp_ticks(radius, s, v.max(vw) - vi), shift: (s - Fixed::ONE) * radius }
    }

    /// The extra forward shift of tick `now`: entering, the whole shift is spread evenly over
    /// the later half of the ramp; leaving, over the first half. Measured (the halves and the
    /// total), repeated.
    ///
    /// INTERIM: leaving, the measurement shows one step of the original at impulse speed
    /// before the shifted ones. That step is shorter than a tick of STA64, so it cannot be put
    /// here without inventing a part of a tick: the shift starts with the exit's first tick.
    pub(crate) fn shift_at(&self, now: Tick, entering: bool) -> Fixed {
        let len = Fixed::from_int(self.ticks.max(1) as i32);
        let at = |k: u64| Fixed::from_int(k.min(u64::from(self.ticks)) as i32) / len;
        let done = now.saturating_sub(self.start);
        let (a, b) = (at(done), at(done + 1));
        let half = Fixed::ONE / Fixed::from_int(2);
        let share = if entering { b.max(half) - a.max(half) } else { b.min(half) - a.min(half) };
        self.shift * Fixed::from_int(2) * share
    }

    /// Whether this ramp is one the rules can have made for a craft of bounding radius
    /// `radius` by tick `now`: a length within the longest there is, a shift between nothing
    /// and what the highest stretch factor gives that radius, a start not in the future. A
    /// stored ramp is checked with this when a snapshot is loaded, so a crafted one cannot make
    /// an entry that never ends or move a craft by an arbitrary amount.
    pub(crate) fn plausible(&self, now: Tick, radius: Fixed) -> bool {
        (1..=longest_ramp()).contains(&self.ticks)
            && self.shift >= Fixed::ZERO
            && self.shift <= (stretch_max() - Fixed::ONE) * radius.max(Fixed::ZERO)
            && self.start <= now
    }

    /// Whether tick `now` is the last of the ramp (or lies behind it).
    pub(crate) fn ends_at(&self, now: Tick) -> bool {
        now.saturating_sub(self.start) + 1 >= u64::from(self.ticks)
    }
}

/// Which crafts are in warp, entering it or dropping out of it, ascending id; under
/// `warp_shape` with the ramp of each one that has entered or is leaving.
#[derive(Debug, Clone, Default)]
pub struct Warp {
    on: Table<u8>,
    /// Only under `warp_shape`, only for ids in `on`: the entry ramp of a craft entering or at
    /// warp (kept at warp for the view), the exit ramp of one that is leaving.
    ramps: Table<Ramp>,
}

impl Warp {
    pub(crate) fn is_empty(&self) -> bool {
        self.on.is_empty()
    }

    /// In warp or entering it (not dropping out).
    pub fn contains(&self, id: EntityId) -> bool {
        matches!(self.on.get(id), Some(&IN_WARP | &ENTERING))
    }

    pub(crate) fn set_phase(&mut self, id: EntityId, phase: u8) {
        self.on.insert(id, phase);
    }

    pub(crate) fn phase(&self, id: EntityId) -> Option<u8> {
        self.on.get(id).copied()
    }

    pub(crate) fn ramp(&self, id: EntityId) -> Option<Ramp> {
        self.ramps.get(id).copied()
    }

    /// Gives the craft `id`, which has a phase, its ramp.
    pub(crate) fn set_ramp(&mut self, id: EntityId, ramp: Ramp) {
        if self.on.get(id).is_some() {
            self.ramps.insert(id, ramp);
        }
    }

    /// The ramp of `id` stands still for a tick.
    pub(crate) fn hold_ramp(&mut self, id: EntityId) {
        if let Some(ramp) = self.ramps.get_mut(id) {
            ramp.start += 1;
        }
    }

    pub(crate) fn remove(&mut self, id: EntityId) {
        self.on.remove(id);
        self.ramps.remove(id);
    }

    /// A finished or replaced order can still be coasting out of warp. Under `warp_shape`: a
    /// craft at warp starts to leave (the movement step makes its exit ramp); one still entering
    /// leaves on the ramp it has (it keeps the ramp's start), and one that had not begun is
    /// simply out.
    pub(crate) fn end(&mut self, id: EntityId) {
        match self.phase(id) {
            Some(IN_WARP) => {
                self.set_phase(id, WARP_OUT);
                self.ramps.remove(id);
            }
            Some(ENTERING) if self.ramps.get(id).is_some() => self.set_phase(id, WARP_OUT),
            Some(ENTERING) => self.remove(id),
            _ => {}
        }
    }

    /// A warp nothing asks for any more: the craft leaves it when it is still `fast` (above its
    /// impulse speed) or, under `warp_shape`, has a ramp; a craft that is leaving goes on
    /// leaving; anything else is forgotten.
    pub(crate) fn stop(&mut self, id: EntityId, fast: bool) {
        let ramp = self.ramps.get(id).is_some();
        match self.phase(id) {
            Some(WARP_OUT) if fast || ramp => {}
            Some(IN_WARP | ENTERING) if fast || ramp => self.end(id),
            _ => self.remove(id),
        }
    }

    /// Under `warp_shape`: what the planner decided for the craft `id` this tick. The movement
    /// step runs the ramps and moves the phases on.
    pub(crate) fn decide(&mut self, id: EntityId, warp: bool) {
        match (warp, self.phase(id)) {
            (true, Some(IN_WARP | ENTERING)) => {}
            // a leave that has nothing left to do does not stand in the way
            (true, _) if self.ramps.get(id).is_none() => {
                self.on.insert(id, ENTERING);
            }
            (true, _) => {}
            (false, _) => self.end(id),
        }
    }

    pub(crate) fn hash_into(&self, h: &mut Fnv) {
        // The earlier form while nothing of `warp_shape` is stored, so a game without it keeps
        // its digests.
        if self.ramps.is_empty() && !self.on.iter().any(|(_, p)| *p == ENTERING) {
            h.str("attack-warp-v1");
            h.u64(self.on.len() as u64);
            for (id, phase) in self.on.iter() {
                h.u64(id.0 as u64);
                h.u64(*phase as u64);
            }
            return;
        }
        h.str("attack-warp-v2");
        h.u64(self.on.len() as u64);
        for (id, phase) in self.on.iter() {
            h.u64(id.0 as u64);
            h.u64(*phase as u64);
            match self.ramps.get(id) {
                Some(r) => {
                    h.u64(1);
                    h.u64(r.start);
                    h.u64(u64::from(r.ticks));
                    h.u64(r.shift.to_bits() as u64);
                }
                None => h.u64(0),
            }
        }
    }

    pub(crate) fn to_rec(&self) -> Vec<(EntityId, u8)> {
        let Warp { on, ramps: _ /* `ramps_rec` */ } = self;
        on.iter().map(|(id, p)| (id, *p)).collect()
    }

    pub(crate) fn ramps_rec(&self) -> Vec<(EntityId, Ramp)> {
        self.ramps.iter().map(|(id, r)| (id, *r)).collect()
    }

    /// Whether stored ramps fit stored phase rows: ascending ids, each with a length and with
    /// a phase row of its own.
    pub(crate) fn ramps_fit(rows: &[(EntityId, u8)], ramps: &[(EntityId, Ramp)]) -> bool {
        ramps.windows(2).all(|w| w[0].0 < w[1].0)
            && ramps.iter().all(|(id, r)| r.ticks > 0 && rows.iter().any(|(row, _)| row == id))
    }

    /// `None` when the ids do not ascend, a phase is unknown, or the ramps do not fit
    /// ([`Warp::ramps_fit`]).
    pub(crate) fn from_rec(rows: Vec<(EntityId, u8)>, ramps: Vec<(EntityId, Ramp)>) -> Option<Warp> {
        if rows.iter().any(|(_, p)| !matches!(*p, IN_WARP | WARP_OUT | ENTERING)) || !Self::ramps_fit(&rows, &ramps) {
            return None;
        }
        Some(Warp { on: Table::from_rows(rows)?, ramps: Table::from_rows(ramps)? })
    }
}

/// The `buttonSlot` value by which Roots leaves a weapon out of the craft's engagement range (read from the
/// executable, static; Roots only).
const RANGE_SKIP_BUTTON_SLOT: i64 = 9999;

/// The attack range of a unit: the longest weapon that attacks units (not a tool), if any. Roots (`Fo4`)
/// leaves out every weapon whose `buttonSlot` is [`RANGE_SKIP_BUTTON_SLOT`] (read from the executable,
/// static); with every weapon left out there is no range, as for an unarmed craft.
pub(crate) fn attack_range(db: &ContentDb, def: &UnitDef) -> Option<Fixed> {
    let roots = db.profile() == sta_content::Profile::Fo4;
    def.hardpoints
        .iter()
        .filter_map(|hp| db.weapon(hp.weapon.key))
        // `status_match` carries the weapon's `buttonSlot` in every hook profile, Roots included.
        .filter(|w| !(roots && w.status_match.button_slot == RANGE_SKIP_BUTTON_SLOT))
        .filter(|w| crate::combat::weapons::attacks_units(w) && w.resource.is_none())
        .map(|w| w.range)
        .max()
}

/// Whether `t` lies beyond weapons of `range` on `u`: the weapons' own reach under
/// `fire_reach_radii`, what their nodes reach in Armada I, else centre to centre on the map plane.
pub(crate) fn out_of_reach(db: &ContentDb, u: &Entity, t: &Entity, range: Fixed) -> bool {
    if let Some(reached) = crate::combat::fire_node::a_node_reaches(db, u, t, false) {
        !reached
    } else if db.features().fire_reach_radii {
        !crate::combat::weapons::in_fire_reach(db, u, t, range)
    } else {
        let (dx, dz) = (u.pos.x - t.pos.x, u.pos.z - t.pos.z);
        (dx * dx + dz * dz).sqrt() > range
    }
}

/// The class key `canAttack` (default 1).
pub(crate) fn class_may_attack(def: &UnitDef) -> bool {
    def.stats.can_attack.unwrap_or(true)
}

/// May `def` take up a fight by itself (assist, answering an attacker)? Automatic
/// pursuit and assist require the class key `canAttack` (default 1) and a weapon
/// that attacks units and is not marked by its `special` key as a special weapon
/// (read from the executable, static; also in Roots). A craft
/// that fails stays where it is; whether it flees is not measured, not modelled.
pub(crate) fn engages_alone(db: &ContentDb, def: &UnitDef) -> bool {
    class_may_attack(def)
        && def.hardpoints.iter().filter_map(|hp| db.weapon(hp.weapon.key)).any(|w| {
            crate::combat::weapons::attacks_units(w) && w.resource.is_none()
        })
}

/// How near its goal an Armada I craft that closes in for a node counts as there (STA64's choice).
const ARRIVED: Fixed = Fixed::from_int(5);

/// Gap kept to the target's surface by the goal point (`sk_ATTACK_BUFFER`,
/// read from the executable, static).
fn goal_gap() -> Fixed {
    Fixed::from_int(50)
}

/// The engine's warp lead: drop out of warp when the goal is nearer than
/// `(vw + vi) / 2 + 2 (k - 1) vi / (vw - vi) R` with `R` the class radius and `k` the stretch factor ([`stretch`]; read
/// from the executable, static).
pub(crate) fn warp_lead(vw: Fixed, vi: Fixed, r: Fixed) -> Fixed {
    let k = stretch(vw, vi);
    (vw + vi) / Fixed::from_int(2) + Fixed::from_int(2) * (k - Fixed::ONE) * vi / (vw - vi) * r
}

/// The engines system's slot in `UnitDef::system_hit_points` and in a subsystem row.
const ENGINES: usize = 0;

/// The share of its hit points the engines system must still have for warp, as a fraction
/// numerator and denominator (a constant of the rule, not a data key; #1102).
pub(crate) const WARP_ENGINES_SHARE: (i128, i128) = (3, 5);

/// Whether an engines system with `hit_points` and `damage` (fixed-point bits, as a
/// subsystem row holds it) is healthy enough for warp: what is left of it, over its maximum,
/// is at or above [`WARP_ENGINES_SHARE`]; just below fails. Read from the executable, static;
/// the threshold is not measured.
///
/// STA64's own choice, the evidence not settling it: a craft whose engines system has no
/// hit points (so it cannot be damaged) is allowed.
pub(crate) fn engines_share_met(hit_points: Fixed, damage: i64) -> bool {
    let max = i128::from(hit_points.to_bits());
    if max <= 0 {
        return true;
    }
    let left = (max - i128::from(damage)).max(0);
    left * WARP_ENGINES_SHARE.1 >= max * WARP_ENGINES_SHARE.0
}

/// Whether this tick's speed ceiling leaves room for warp: the craft's impulse speed must
/// lie strictly below it. `cap` is the craft's nebula speed cap of this tick, `(impulse,
/// warp)`, the one thing in STA64 that lowers the ceiling; with none there is no ceiling.
/// (A plan's own cap blocks warp where the plan is made, and a scripted speed is the
/// craft's impulse itself, not a cap.) Read from the executable, static; not measured.
/// How a nebula's speed limit maps to the ceiling under Armada I's coefficient rule is not
/// settled; `warp_gates` is off for that profile, so the question does not arise there.
pub(crate) fn ceiling_allows_warp(impulse: Fixed, cap: Option<(Fixed, Fixed)>) -> bool {
    cap.is_none_or(|(_, ceiling)| impulse < ceiling)
}

/// Distance and alignment of the current steering aim, in the map plane. A Borg craft is
/// aligned when its facing is near the facing it wants for that travel direction
/// ([`crate::kinematics::borg::warp_facing_ok`]).
pub(crate) fn warp_leg(unit: &Entity, goal: Vec3) -> (Fixed, bool) {
    let (gx, gz) = (goal.x - unit.pos.x, goal.z - unit.pos.z);
    let distance = (gx * gx + gz * gz).sqrt();
    let aligned = if crate::kinematics::borg::params(unit).is_some() {
        crate::kinematics::borg::warp_facing_ok(unit, goal)
    } else {
        distance > Fixed::ZERO
            && (unit.heading.0 * gx + unit.heading.1 * gz) / distance > Fixed::from_f64(0.99)
    };
    (distance, aligned)
}

/// Whether a craft is fast enough to enter warp: above 0.9 of impulse speed; a Borg craft at
/// any speed (read from the executable, static).
pub(crate) fn up_to_warp_speed(unit: &Entity) -> bool {
    crate::kinematics::borg::params(unit).is_some() || unit.speed > Fixed::from_f64(0.9) * unit.stats.max_speed
}

/// Whether an armed craft's definition offers Armada II combat patterns.
pub fn can_set_attack_mode(db: &ContentDb, def: &UnitDef) -> bool {
    !def.attack_modes_off && attack_range(db, def).is_some()
}

impl Sim {
    /// The gates a craft's own state puts on warp this tick, for entering and for staying
    /// (#1102): its engines system is on and has its share of hit points
    /// ([`engines_share_met`]; a craft with no damage row is undamaged), and the tick's
    /// speed ceiling leaves room ([`ceiling_allows_warp`]). A craft that fails one while at
    /// warp leaves it the ordinary way, and warps again by itself once it passes.
    ///
    /// Under the feature switch `warp_gates` (the unit's, as `ContentDb::unit_features`
    /// resolves it); off, or without content, every craft passes. INTERIM, not settled:
    /// engines held by a special weapon or in stasis are not counted as offline here.
    pub(crate) fn warp_gates_pass(&self, u: &Entity, caps: &[(EntityId, (Fixed, Fixed))]) -> bool {
        let Some(db) = self.content.as_deref() else { return true };
        let def = db.unit(u.def);
        if !def.map_or(db.features(), |d| db.unit_features(d)).warp_gates {
            return true;
        }
        if u.flags.contains(crate::view::UnitFlags::ENGINES_OFF)
            || db.profile() == sta_content::Profile::Sta2Classic && self.specials.gravity_slow(u.id, self.clock).is_some()
        {
            return false;
        }
        let hit_points = def.map_or(Fixed::ZERO, |d| d.system_hit_points[ENGINES]);
        let damage = self.subsystems.get(u.id).map_or(0, |row| row.damage[ENGINES]);
        let cap = caps.binary_search_by_key(&u.id, |c| c.0).ok().map(|i| caps[i].1);
        engines_share_met(hit_points, damage) && ceiling_allows_warp(u.stats.max_speed, cap)
    }

    /// Whether `u` enters, flies and leaves warp by the measured shape (#1102 part 2): the
    /// feature switch `warp_shape`, the unit's, as `ContentDb::unit_features` resolves it.
    pub(crate) fn warp_shape_on(&self, u: &Entity) -> bool {
        crate::kinematics::warp_shape(self.content.as_deref(), u)
    }

    /// The view's warp rows (#1102 part 1), ascending id. Under `warp_shape` a row is the
    /// stored ramp of its craft; otherwise it is derived from the warp record and the craft's
    /// speed. Never hashed.
    pub(crate) fn warp_rows(&self) -> Vec<crate::view::WarpRow> {
        use crate::view::{WarpPhase, WarpRow};
        self.approach_warp.to_rec().into_iter().filter_map(|(id, phase)| {
            let u = self.units.get(id)?;
            let stretch = stretch(u.stats.warp_speed, u.stats.max_speed);
            if let Some(ramp) = self.approach_warp.ramp(id) {
                let phase = match phase {
                    ENTERING => WarpPhase::Entering,
                    IN_WARP => WarpPhase::AtWarp,
                    _ => WarpPhase::Leaving,
                };
                return Some(WarpRow { id, phase, ramp_start: ramp.start, ramp_len: ramp.ticks, stretch });
            }
            if self.warp_shape_on(u) {
                // no ramp: not begun yet, or loaded from a snapshot that stored none
                let phase = if phase == WARP_OUT { WarpPhase::Leaving } else { WarpPhase::AtWarp };
                return Some(WarpRow { id, phase, ramp_start: self.clock, ramp_len: 0, stretch });
            }
            let leaving = phase == WARP_OUT;
            let (len, done) = crate::kinematics::warp_ramp(&u.stats, u.speed, !leaving);
            let (phase, started) = if leaving {
                (WarpPhase::Leaving, done)
            } else if u.speed < u.stats.warp_speed {
                (WarpPhase::Entering, done)
            } else {
                (WarpPhase::AtWarp, len)
            };
            Some(WarpRow { id, phase, ramp_start: self.clock.saturating_sub(u64::from(started)), ramp_len: len, stretch })
        }).collect()
    }

    /// Set the course of every craft with an attack target and say how it
    /// steps this tick (ascending id). Runs before the movement step.
    /// `caps`: the nebula speed caps of this tick (ascending id).
    pub(crate) fn hash_attack_modes(&self, h: &mut Fnv) {
        if !self.attack_modes.is_empty() {
            h.str("attack-modes");
            h.u64(self.attack_modes.len() as u64);
            for (id, mode) in self.attack_modes.iter() {
                h.u64(u64::from(id.0));
                h.u64(*mode as u64);
            }
        }
        if !self.flyby_runs.is_empty() {
            h.str("flyby-runs");
            h.u64(self.flyby_runs.len() as u64);
            for (id, run) in self.flyby_runs.iter() {
                h.u64(u64::from(id.0));
                h.u64(u64::from(run.target.0));
                h.fixed(run.anchor.x);
                h.fixed(run.anchor.y);
                h.fixed(run.anchor.z);
                h.u64(u64::from(run.side));
                h.fixed(run.last.x);
                h.fixed(run.last.y);
                h.fixed(run.last.z);
            }
        }
    }

    pub fn attack_mode(&self, id: EntityId) -> Option<AttackMode> {
        self.attack_modes.get(id).copied()
    }

    /// The pattern `u` flies in combat: the one ordered for it; without one, under Roots, the one its
    /// class's buffer slots pick ([`UnitDef::buffer_attack_pattern`]) for a computer-controlled craft
    /// and for any craft of the neutral side (read from the executable, static).
    pub(crate) fn dogfight_pattern(&self, db: &ContentDb, u: &Entity, def: &UnitDef) -> Option<AttackMode> {
        self.attack_mode(u.id).or_else(|| {
            if !(u.owner == crate::world::NEUTRAL || self.computer_seat(u.owner)) {
                return None;
            }
            def.buffer_attack_pattern(db.profile()).map(|pattern| match pattern {
                sta_content::BufferPattern::Circle => AttackMode::Circle,
                sta_content::BufferPattern::Cloverleaf => AttackMode::Cloverleaf,
                sta_content::BufferPattern::FlyBy => AttackMode::FlyBy,
            })
        })
    }

    /// Order the attack pattern `mode`. A ship that has it already drops it and fights without an ordered pattern
    /// again, each ship of the order for itself (Armada II and every game on its engine: read from the executables,
    /// static; Native follows). Either way a fly-by run starts afresh.
    pub(crate) fn order_attack_mode(&mut self, player: sta_core::PlayerId, ids: &[EntityId], mode: AttackMode) -> bool {
        let Some(db) = self.content.as_deref() else { return false };
        let mut accepted = false;
        for &id in ids {
            if self.units.get(id).is_some_and(|unit| {
                unit.kind == EntityKind::Craft && unit.mobile() && unit.hull[0] > Fixed::ZERO
                    && unit.progress.is_none_or(|progress| progress >= Fixed::ONE)
                    && (!player.is_player() || unit.owner == player)
                    && db.unit(unit.def).is_some_and(|def| can_set_attack_mode(db, def))
            }) {
                if self.attack_modes.get(id) == Some(&mode) {
                    self.attack_modes.remove(id);
                } else {
                    self.attack_modes.insert(id, mode);
                }
                self.flyby_runs.remove(id);
                accepted = true;
            }
        }
        accepted
    }

    pub(crate) fn steer_attackers(&mut self, gravity: &GravityWells, caps: &[(EntityId, (Fixed, Fixed))]) -> Vec<(EntityId, Plan)> {
        let Some(db) = self.content.clone() else { return Vec::new() };
        let f = db.features();
        let armada_one = db.profile() == sta_content::Profile::Sta1Classic;
        let min_warp = db.rules().approach().min_move_warp_distance;
        let mut plans = Vec::new();
        // The solids of this tick, asked for the first craft that flies a circle or cloverleaf.
        let mut solids: Option<Vec<crate::avoid::Obstacle>> = None;
        let attacks = self.weapons.attacks();
        self.a1_maneuvers.retain_attacks(|id| self.weapons.attack_of(id));
        // A fly-by run lasts as long as its craft's attack (a new attack starts a new run).
        let ended: Vec<EntityId> = self.flyby_runs.iter().filter(|(id, run)| self.weapons.attack_of(*id) != Some(run.target)).map(|(id, _)| id).collect();
        for id in ended {
            self.flyby_runs.remove(id);
        }
        // What the attacker's team sees. A target it cannot see (out of sensor
        // range, or cloaked to it) is flown to where the craft was last steered,
        // at impulse and without warp; the order stands and the approach resumes
        // once the target is seen again, so nothing homes on what is not seen.
        // (The Roots + Classic attack on a target 3800 away on mp02eye ran at
        // impulse to about 1400, then warped: measured once; this reading of it
        // is not established.) Seatless sims (bench, legacy) are omniscient, as
        // their views are.
        let seats = !self.players.is_empty();
        let seen = if attacks.is_empty() || !seats { Vec::new() } else { crate::sensors::compute_memo(&mut self.nav.sight, &self.units, Some(&db), crate::relations::Diplomacy::new(&self.players, &self.relations), &self.specials, &self.subsystems, self.clock, self.bounds).shared };
        let dip = crate::relations::Diplomacy::new(&self.players, &self.relations);
        // Armada II family: planets across the line of fire (`combat::fire_node`); empty elsewhere.
        let planets = if attacks.is_empty() { Default::default() } else { crate::combat::fire_node::Planets::of(&db, &self.units) };
        for (id, tid) in attacks {
            // After a beneficial special the craft may close on another enemy than its order's
            // target (`Sim::beneficial_picks`).
            // With no target left (`None`), it closes on the ordered target's centre, with no
            // buffer and no turn to face it. The missile controller's ram keeps to the order's
            // target, as it consults no target choice (`orders::missile_detonator`).
            let pick = if self.runs_missile_controller(&db, id) { None } else { self.weapons.beneficial_pick(id) };
            let centre_goal = pick == Some(None);
            let tid = pick.flatten().unwrap_or(tid);
            if self.scripted.a1_special_detouring(id) || db.profile() == sta_content::Profile::Sta2Classic && self.wormhole_transit.in_transit(id) {
                continue;
            }
            let (Some(u), Some(t)) = (self.units.get(id), self.units.get(tid)) else { continue };
            // A craft on a transport attack stops while it boards (`combat::boarding`).
            if self.transports.boarding_target_of(id) == Some(tid) {
                self.approach_warp.stop(id, u.speed > u.stats.max_speed);
                if let Some(u) = self.units.get_mut(id).filter(|u| u.kind == EntityKind::Craft) {
                    u.target = None;
                }
                // It closes in on nothing while it stands there: a watch on its way to this enemy (`watchdog`) is
                // over, or it would run out and end the attack while the parties still go over.
                self.watchdog.note_closing(id, None, self.clock);
                continue;
            }
            // The missile controller steers by its own rule and never asks what its team sees
            // (`orders::missile_detonator`).
            let missile = db.unit(u.def).filter(|d| missile_detonator::missile_controller(&db, d))
                .map(|_| missile_detonator::missile_course(&db, u, t, self.weapons_system_off(id)));
            let cloaked = !seats && t.flags.contains(crate::view::UnitFlags::CLOAKED) && !dip.confirmed_ally(t.owner, u.owner);
            let visible = !seats || seen.iter().find(|(p, _)| *p == u.owner).is_some_and(|(_, ids)| ids.binary_search(&tid).is_ok());
            if (cloaked || !visible) && missile.is_none() {
                let last = u.target.or_else(|| (!self.directors_cut).then_some(t.pos));
                let craft = u.kind == EntityKind::Craft && u.mobile();
                self.approach_warp.stop(id, craft && u.speed > u.stats.max_speed);
                if craft {
                    if let Some(u) = self.units.get_mut(id) {
                        u.target = last;
                    }
                    plans.push((id, Plan { a1_no_warp: armada_one, ..Plan::default() }));
                }
                continue;
            }
            if u.kind != EntityKind::Craft || !u.mobile() || t.hull[1] <= Fixed::ZERO || self.production.is_welding(id) || self.production.is_deploying(id) || self.economy.is_mining(id) {
                continue;
            }
            if let Some(course @ (MissileCourse::Ram(_) | MissileCourse::Coast)) = missile {
                self.approach_warp.stop(id, u.speed > u.stats.max_speed);
                self.units.get_mut(id).expect("attacker exists").target = match course {
                    MissileCourse::Ram(aim) => Some(aim),
                    _ => None,
                };
                // The ram holds impulse speed onto the centre and never brakes for it.
                plans.push((id, Plan { pursue: matches!(course, MissileCourse::Ram(_)), ..Plan::default() }));
                continue;
            }
            let Some(def) = db.unit(u.def) else { continue };
            // `missileDetonator` closes to its weapon's range instead (see `orders::missile_detonator`).
            let Some(range) = crate::orders::missile_detonator::attack_order_range(&db, def) else { continue };
            // By the class radii about the objects' centres, as the weapons reach.
            let r_own = def.class_radius();
            let r_t = db.unit(t.def).map_or(Fixed::ZERO, UnitDef::class_radius);
            let (u_at, t_at) = (object_centre(&db, u), object_centre(&db, t));
            let (dx, dz) = (u_at.x - t_at.x, u_at.z - t_at.z);
            let centre = (dx * dx + dz * dz).sqrt();
            if self.directors_cut && let Some(p) = crate::kinematics::a1::combat_params(&db, u.def) {
                use crate::combat::ordnance_motion::{difference, length};
                let in_reach = length(difference(t.pos, u.pos)) <= range;
                let steering = self.a1_maneuvers.steer(u, t, &def.a1_attack_paths, in_reach,
                    db.rules().a1_combat_area(), p.borg.is_none() && p.play.attitude.is_some(), &mut self.rng)
                    .or_else(|| in_reach.then(|| crate::kinematics::Dogfight {
                        aim: super::directors_cut::pursuit_point(u, t, centre, r_own + r_t,
                            p.play.turn_radius, db.rules().a1_dogfight()),
                        throttle: Fixed::ONE,
                        combat_area: None,
                    }));
                if let Some(dogfight) = steering {
                    self.approach_warp.remove(id);
                    self.units.get_mut(id).expect("attacker exists").target = None;
                    plans.push((id, Plan { dogfight: Some(dogfight), ..Plan::default() }));
                    continue;
                }
            }
            let job = self.scripted.job(id);
            let tactical = matches!(job, Some(crate::orders::Job::TacticalAttack | crate::orders::Job::AttackAny));
            let a1_band = (armada_one && !matches!(job, Some(crate::orders::Job::SearchAndDestroy))
                && crate::kinematics::a1::params(&db, u.def).is_some()).then(|| {
                use crate::combat::ordnance_motion::{difference, length};
                // The common target record supplies half the target radius on the craft approach.
                let distance = length(difference(t.pos, u.pos)) - r_own - r_t / Fixed::from_int(2);
                (distance, crate::orders::a1_attack_range(&db, def, tactical))
            });
            let d = (centre - r_own - r_t).max(Fixed::ZERO);
            let w = range + if t.kind == EntityKind::Craft { r_t } else { Fixed::ZERO };
            let base = w / Fixed::from_int(5) + Fixed::from_int(5);
            let buffer = if f.attack_buffer_roots {
                if base >= Fixed::from_int(100) { Fixed::from_int(80) } else { base }
            } else {
                base.min(goal_gap())
            };
            let mut plan = Plan::default();
            let out_of_reach = out_of_reach(&db, u, t, range);
            // Armada II family: a planet across the line from the attacker's centre to the target
            // keeps it closing, whatever the distance (read from the executable, static).
            let blocked = planets.block(u.pos, t.pos, t.id);
            // Armada I: a craft whose stopping distance leaves every node short of the target closes in until one
            // reaches, but no nearer than the goal it is given below; there it rests and faces the target, silent
            // or not. STA64's own (`docs/DIFFERENCES.md`).
            let node_reaches = crate::combat::fire_node::a_node_reaches(&db, u, t, a1_band.is_some() && tactical);
            let short = match node_reaches {
                Some(reached) => !reached && centre > r_t + r_own + goal_gap() + ARRIVED,
                None => a1_band.is_none() && out_of_reach,
            };
            let closer = short || a1_band.map_or(d > w - buffer - r_t || blocked, |(distance, range)| {
                distance > range - Fixed::from_int(50)
            });
            // The missile controller always moves to its own goal. The commanded special-weapon task
            // of another detonator craft closes on a target's centre, a planet's edge as any attack
            // does (Armada II family, read from the executables, static).
            let closer = closer || missile.is_some();
            // The stuck-order watch ends an attack without a target or on an own pick that gets no nearer (`watchdog`),
            // but none whose guns reach the enemy from where the craft stands.
            let closes_in = closer && (out_of_reach || blocked) && self.attack_is_watched(id);
            self.watchdog.note_closing(id, closes_in.then_some(tid), self.clock);
            // Nor is a craft stuck that others keep from the last bit of its way, once its guns reach the target.
            if !(out_of_reach || blocked || missile.is_some()) {
                self.watchdog.excuse(id, self.clock);
            }
            let to_centre = DetonatorUse::of(db.profile()) == DetonatorUse::IsTheOrder && !missile_detonator::is_planet(&db, t)
                && missile_detonator::detonator(&db, def).is_some();
            let missile_warp = matches!(missile, Some(MissileCourse::Move { warp: true, .. }));
            let goal = if let Some(MissileCourse::Move { goal, .. }) = missile {
                Some(goal)
            } else if closer && to_centre {
                Some(t.pos)
            } else if closer {
                let off = if centre_goal { Fixed::ZERO } else { r_t + r_own + goal_gap() };
                let (ux, uz) = if centre == Fixed::ZERO { (Fixed::ZERO, Fixed::ZERO) } else { (dx / centre, dz / centre) };
                // A place for the craft's origin: less how far its shape's middle lies from there.
                Some(Vec3 { x: t_at.x + ux * off - (u_at.x - u.pos.x), y: t.pos.y, z: t_at.z + uz * off - (u_at.z - u.pos.z) })
            } else {
                // `turnToFire = 0` (the Fleet Operations hooks only; the loader reads it under those
                // profiles alone): the craft holds its heading while it stands and shoots (read from
                // the hooks, static). The hooks also skip the turn for every craft while it is fully
                // cloaked by the Fleet Operations cloak, whatever `turnToFire` says (hook, static).
                let fleet_cloaked = db.profile().has_fo_hook() && self.specials.fleet_fully_cloaked(&db, u);
                if !def.fleet_policy.hold_heading && !fleet_cloaked && !centre_goal {
                    plan.face = Some(t.pos);
                }
                None
            };
            let (vi, vw, combat) = (u.stats.max_speed, u.stats.warp_speed, u.stats.combat_speed);
            if let Some((distance, range)) = a1_band {
                // Attack and AI_Attack choose impulse inside their respective range bands
                // unless the target is faster than the attacker's impulse speed.
                plan.a1_no_warp = distance <= range && t.speed <= vi;
                plan.wants_warp = goal.is_some() && !plan.a1_no_warp && vw > vi;
                self.approach_warp.remove(id);
                self.units.get_mut(id).expect("attacker exists").target = goal;
                plans.push((id, plan));
                continue;
            }
            let far = d >= min_warp;
            let phase = self.approach_warp.phase(id);
            let shape = self.warp_shape_on(u);
            let mut warp = self.approach_warp.contains(id);
            // The cap also keeps the craft out of warp. A craft with no combat speed would stand.
            let slow_pattern = missile.is_none() && goal.is_some() && combat > Fixed::ZERO && self.attack_mode(id).is_some()
                && rules::an_ordered_pattern_closes_in_at_combat_speed(db.profile());
            if slow_pattern {
                plan.cap = Some(combat);
            }
            if let Some(g) = goal {
                let (to_goal, aligned) = warp_leg(u, g);
                if missile.is_none() && !far && t.speed < combat && (f.attack_combat_speed || d < w) {
                    plan.cap = Some(combat);
                }
                // `warp_shape`: the heading is tested to enter warp, not to stay at it (read
                // from the executable, static; a craft at warp follows a new line at warp: measured).
                let on_line = aligned || (shape && warp);
                let can = self.warp_allowed() && vw > vi && vi > crate::speed_override::HELD_SPEED && plan.cap.is_none() && on_line
                    && to_goal >= warp_lead(vw, vi, r_own) && !gravity.suppresses(u.pos, r_own) && self.warp_gates_pass(u, caps);
                let still_braking = phase == Some(WARP_OUT) && (u.speed > vi || self.approach_warp.ramp(id).is_some());
                warp = if warp { can } else { can && (far || missile_warp) && up_to_warp_speed(u) && !still_braking };
                // LUA-31: a keyed craft's warp speed below impulse caps the aligned far leg.
                if plan.cap.is_none() && far && aligned && u.stats.too_close_for_warp > Fixed::ZERO && to_goal > u.stats.too_close_for_warp {
                    plan.cap = crate::warp_override::slow_leg(vw, vi);
                }
            } else {
                warp = false;
            }
            plan.warp = warp;
            plan.wants_warp = goal.is_some() && (far || missile_warp) && vw > vi && !slow_pattern;
            let limit = plan.cap.unwrap_or(vi);
            if shape {
                self.approach_warp.decide(id, warp);
            } else if warp {
                self.approach_warp.on.insert(id, IN_WARP);
            } else if phase.is_some() && u.speed > limit {
                // Out of warp: straight down to the limit (combat speed on stock).
                plan.warp_out = true;
                self.approach_warp.on.insert(id, WARP_OUT);
            } else {
                self.approach_warp.remove(id);
            }
            let goal = match (!closer && phase.is_none() && combat > Fixed::ZERO).then(|| self.dogfight_pattern(&db, u, def)).flatten() {
                None => goal,
                Some(mode) => {
                    plan.face = None;
                    plan.cap = Some(combat);
                    // Every Armada II engine flies the same three patterns (read from the
                    // executables, static); Native keeps STA64's own steering.
                    let a2 = db.profile().is_armada2();
                    // Circle and cloverleaf keep the aim point ahead of the craft: it is steered
                    // at with combat speed and never arrived at, however near it lies (read from the
                    // executables, static).
                    plan.curve = a2 && mode != AttackMode::FlyBy;
                    let reach = pattern_reach(&db, def);
                    if !(a2 && mode == AttackMode::FlyBy) {
                        self.flyby_runs.remove(id);
                    }
                    if plan.curve && solids.is_none() {
                        solids = Some(self.obstacles());
                    }
                    let body = self.body_radius(u.def);
                    // The volume crafts are held in can end short of the map's bounds.
                    let limits = self.confinement.active_volume(u).map(|v| v.comparison_limits()).or(self.bounds);
                    let free = |p: Vec3| {
                        let solids = solids.iter().flatten().filter(|o| o.bars_goals_of(id, None));
                        keep_on_map(crate::avoid::out_of_solids(solids, p, body), limits)
                    };
                    Some(match mode {
                        AttackMode::Cloverleaf if a2 => open_point(u, |at| {
                            cloverleaf_aim(at, t_at, r_t, range, def.sensor, db.rules().cloverleaf_radius_modifier(), self.bounds)
                        }, free),
                        AttackMode::Circle if a2 => {
                            let angle = db.rules().pattern_pursuit_angle();
                            circle_point(u, |at, back| {
                                circle_aim(at, t_at, r_t, reach, db.rules().dogfight_radius_modifier(), if back { -angle } else { angle })
                            }, free)
                        }
                        AttackMode::FlyBy if a2 => {
                            let mut run = match self.flyby_runs.get(id) {
                                Some(run) if run.target == tid => run.after_a_stand(u.pos),
                                _ => FlyByRun { target: tid, anchor: u.pos, side: !self.rng.next_u64().is_multiple_of(2), last: u.pos },
                            };
                            let aim = flyby_aim(&mut run, u.pos, t_at, flyby_radius(reach, r_t, r_own), reach.regular);
                            self.flyby_runs.insert(id, run);
                            keep_on_map(aim, self.bounds)
                        }
                        _ => pattern_aim(mode, u, t, (dx, dz), centre, range, r_own + r_t),
                    })
                }
            };
            if let Some(u) = self.units.get_mut(id) {
                u.target = goal;
            }
            plans.push((id, plan));
        }
        // Crafts whose attack ended leave warp.
        let stale: Vec<EntityId> = self.approach_warp.on.iter().map(|(id, _)| id).filter(|id| plans.binary_search_by_key(id, |p| p.0).is_err() && !self.scripted.is_warp(*id)).collect();
        for id in stale {
            let fast = self.units.get(id).is_some_and(|unit| unit.mobile() && unit.speed > unit.stats.max_speed);
            self.approach_warp.stop(id, fast);
        }
        plans
    }

    /// The Fleet Operations fighters that circle their carrier ([`Sim::circled_carrier`]) fly the cloverleaf round it
    /// that an attack flies round its target (read from the hooks, static), at combat speed. From farther off
    /// than the pattern reaches they fly to the carrier as on a move, round what lies between.
    pub(crate) fn fighter_plans(&mut self) -> Vec<(EntityId, Plan)> {
        let circling: Vec<(EntityId, EntityId)> = self.fleet_ops4.carriers().into_iter().filter(|&(id, carrier)| self.circled_carrier(id) == Some(carrier)).collect();
        let Some(db) = self.content.clone().filter(|_| !circling.is_empty()) else { return Vec::new() };
        let solids = self.obstacles();
        let mut plans = Vec::new();
        for (id, carrier) in circling {
            let (Some(u), Some(c)) = (self.units.get(id), self.units.get(carrier)) else { continue };
            let Some(def) = db.unit(u.def).filter(|_| u.mobile()) else { continue };
            let reach = attack_range(&db, def).unwrap_or(def.sensor);
            let (at, radius) = (object_centre(&db, c), self.class_radius(c.def));
            let modifier = db.rules().cloverleaf_radius_modifier();
            let (lobe, own) = cloverleaf_radii(radius, reach, def.sensor, modifier);
            // Half as much again: a craft swings wide.
            let extent = (lobe * Fixed::from_int(2) + own) * Fixed::from_int(3) / Fixed::from_int(2);
            let aim = if crate::combat::weapons::flat(u.pos, at).1 <= extent {
                let body = self.body_radius(u.def);
                let limits = self.confinement.active_volume(u).map(|v| v.comparison_limits()).or(self.bounds);
                let combat = u.stats.combat_speed;
                plans.push((id, Plan { cap: (combat > Fixed::ZERO).then_some(combat), curve: true, ..Plan::default() }));
                // It never arrives, so it is not stuck.
                self.watchdog.excuse(id, self.clock);
                open_point(u, |from| cloverleaf_aim(from, at, radius, reach, def.sensor, modifier, self.bounds),
                    |p| keep_on_map(crate::avoid::out_of_solids(solids.iter().filter(|o| o.bars_goals_of(id, None)), p, body), limits))
            } else {
                // One and the same point while the carrier stands, so that the stuck-order watch sees it get nearer.
                Vec3 { y: u.pos.y, ..at }
            };
            self.units.get_mut(id).expect("a fighter").target = Some(aim);
        }
        plans
    }

    /// Navigation may supply a different aim after attack planning. Brake
    /// straight before following a detour that requires a turn.
    pub(crate) fn brake_for_attack_detours(&mut self, plans: &mut [(EntityId, Plan)]) {
        for (id, plan) in plans.iter_mut().filter(|(_, plan)| plan.warp) {
            let Some(unit) = self.units.get(*id) else { continue };
            if unit.target.is_some_and(|goal| warp_leg(unit, goal).1) {
                continue;
            }
            // `warp_shape`: a craft that was at warp before this tick keeps warp and steers
            // round (measured for a new warp order at warp; an attack detour is taken to be the
            // same). One that would only now enter waits until it is on the line.
            if self.warp_shape_on(unit) && self.approach_warp.ramp(*id).is_some() {
                continue;
            }
            plan.warp = false;
            if unit.speed > unit.stats.max_speed {
                plan.warp_out = true;
                self.approach_warp.end(*id);
            } else {
                self.approach_warp.remove(*id);
            }
        }
    }
}
