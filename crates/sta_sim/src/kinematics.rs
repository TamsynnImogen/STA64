//! How a unit flies to its current leg (SIM-15): one movement model per
//! content profile, picked by [`Model::of`].
//!
//! [`movement`](crate::movement) decides *where* a unit goes (its target and
//! the legs queued after it); this module decides *how* it gets there, one
//! tick at a time, in fixed point and without platform maths (see the crate
//! rules). Each model reads its own share of [`MoveStats`](sta_content::MoveStats);
//! fields a model does not read change nothing.
//!
//! # Models
//!
//! **Native** (STA64's own, SIM-01). Speed eases toward cruise scaled by how
//! well the unit faces its target (never below [`MIN_ALIGN`]), the turn rate
//! is the fastest that can still stop on the heading, the unit brakes to land
//! exactly on each point and stops at every waypoint. Reads the first five
//! `MoveStats` fields as rates directly (`forwardAccel` per second of cruise,
//! `turnOmega` radians per second, `turnAlpha` radians per second squared).
//!
//! **Smooth** (Armada II's "smooth" physics). Stock Armada II, its STA2
//! Classic mod and Fleet Operations 4 all run the same executable, so they
//! share this model; only their physics ODFs differ (stock: quick ships;
//! FO: slow acceleration, slow turn acceleration). Fleet Operations' hooks
//! change one rule, the braking to a stop (`brake_accel`, below). Behaviour as
//! analysed from the stock executable and the hooks (read from the executable,
//! static), in our words:
//!
//! - *Scale.* Rates scale with `combatSpeed` (`K`), not `impulseSpeed`
//!   (cruise speed, the cap). Acceleration and braking are both
//!   `1.3 K forwardAccel` per second; stock Armada II reads `backwardAccel`
//!   but never uses it. The turn rate limit is `0.5 K turnOmega` radians per
//!   second, the turn acceleration `turnAlpha` times that.
//! - *Zero request* (`brake_accel` feature, the Fleet Operations family):
//!   whenever the speed a unit asks for this tick is zero (no target, arrived,
//!   turning to face, or the whole approach to its last point, speeding up as
//!   well as braking), it accelerates at `backwardAccel` times its forward
//!   acceleration; an explicit `backwardAccel = 0` means no acceleration at
//!   all then. Following a moving chase point keeps the forward acceleration.
//!   The hooks also replace the asked-for speed of a moving chase point: the
//!   length of the nose and chase velocity multiplied component by component
//!   (never negative) instead of their dot product.
//! - *Above impulse.* With `s` the unit's speed over its impulse speed, the
//!   turn rate limit is scaled by `f + (1 - f) max(1, s)` for
//!   `f = turnOmegaFractionAtRest`, the turn acceleration likewise by
//!   `turnAlphaFractionAtRest`. At or below impulse speed (at rest too) the
//!   fractions change nothing; at warp they raise the turn rates. Despite
//!   their names they never make a craft car-like.
//! - *Controllers.* Speed and turn rate follow a time-optimal bang-bang
//!   controller: full acceleration, cruise at the limit, full braking timed
//!   to stop on the goal (or to pass it at an end speed), integrated exactly
//!   within the tick.
//! - *Steering.* The goal heading is the direction to a chase point. Inside
//!   `turnControlAngle` of it, the controller aims only `err * (err / angle)`
//!   (squared with `turnControlSquared`) of the remaining error, so the turn
//!   eases in instead of snapping.
//! - *Speed.* A unit not facing its chase point within 45 degrees asks for
//!   full cruise speed (no slowing to turn) and turns as it goes. Inside the
//!   cone, speed is set by distance: reach the chase point at the chase
//!   point's own speed, braking to rest only for the last point. Inside
//!   `forwardControlDistance` (a float; zero or less: off) the signed
//!   distance `d` is reshaped to `d * |d| / distance`, then floored at zero.
//! - *Too close to turn.* On the last leg within `tooCloseToTurn` of the
//!   final point, or when the chase point lies inside the full-speed turning
//!   circle, the unit stops steering and only controls its speed along the
//!   nose: it does not circle round to a point behind it but stays where it
//!   is. A class whose turning circle is wider than `tooCloseToTurn` so
//!   stands beside a goal between the two (measured on Roots with an invented
//!   class; no shipped physics file is like that).
//! - *Paths.* The chase point runs `pathLeadDistance` ahead of the unit, or its
//!   bounding radius and ten units where that is more (STA64's own: never
//!   nearer than its turning circle is wide), on its path and moves at
//!   cruise speed, at rest on the last leg. A unit
//!   moves on to the next waypoint once within `pathLeadDistance` of the
//!   current one, or within its bounding radius and ten units where that is
//!   more ([`Model::waypoint_radius`]), so it flies through waypoints without
//!   stopping.
//! - *Arrival.* Within `tooCloseToTurn` of the final point and below half
//!   of `combatSpeed`, the unit is told to stop: it brakes to rest where it
//!   is, without snapping onto the point.
//!
//! The game runs this once per game step (the frame time in a single-player
//! game, a negotiated rate in a network game) and integrates the controllers
//! exactly within the step, so for a fixed goal the result does not depend on
//! the step (read from the executable, static). It re-reads the goal once a
//! step; we re-read it every one of our fixed ticks, so the damped tail of a
//! turn can settle a little differently from the game's. Heights follow the pitch servo and the
//! craft banks into its turns ([`attitude`]); a craft whose physics file has
//! no pitch servo moves its height along STA64's straight line to the goal,
//! on warp legs too.
//!
//! **Borg** (Armada II's "borg" control, [`borg`]). Not a profile model: under
//! [`Model::Smooth`], a unit whose physics file names the Borg control flies
//! [`borg::step`] instead (velocity servo independent of the facing, the
//! nearest side leading, the Borg spin law). Hover-control units fly smooth
//! (interim: no hover model yet).
//!
//! Units with no target brake to rest under every model.

use sta_content::Profile;
use sta_core::{Fixed, TICK_HZ, Vec3};

use crate::{Sim, Unit};

mod placement;
pub(crate) mod tumble;
pub mod a1;
pub(crate) mod attitude;
pub(crate) mod borg;

/// The movement model a profile flies by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// STA64's own (the SIM-01 model): no physics file to follow, so tuned
    /// for feel. Stops at every waypoint.
    Native,
    /// Armada II's "smooth" physics (stock, STA2 Classic, FO4).
    Smooth,
    /// Armada I's plain-move model ([`a1`], SIM-66). Never the answer of
    /// [`Model::of`]: only [`Model::for_content`] gives it, and only once the
    /// content supplies the play-physics parameters.
    A1,
}

impl Model {
    /// The model of a profile. Armada I (`Sta1Classic`) flies the native model
    /// here; its own model needs the content's parameters, see
    /// [`Model::for_content`].
    pub fn of(profile: Profile) -> Model {
        match profile {
            Profile::Sta2Classic | Profile::Fo4 | Profile::FleetOps4 | Profile::Fo3 => Model::Smooth,
            Profile::Native | Profile::Sta1Classic => Model::Native,
        }
    }

    /// The model a database flies by: [`Model::of`] its profile, except that
    /// Armada I flies the [`a1`] model when the content supplies its
    /// parameters ([`a1::params`]; today it never does, so nothing changes).
    pub fn for_content(db: &sta_content::ContentDb) -> Model {
        if db.profile() == Profile::Sta1Classic && a1::params(db, sta_core::ContentKey::NONE).is_some() {
            Model::A1
        } else {
            Model::of(db.profile())
        }
    }

    /// How near a craft of bounding radius `radius` must come to a waypoint with more legs behind it
    /// to go on to the next one. Armada II family: `pathLeadDistance`, or the radius and ten units
    /// where that is more, so that craft which push each other off a shared waypoint still pass it.
    /// Armada I: `pathLeadDistance` alone. (Both read from the executables, static.)
    pub(crate) fn waypoint_radius(self, st: &crate::MoveStats, radius: Fixed) -> Fixed {
        let lead = st.path_lead.max(arrive_distance());
        match self {
            Model::Smooth => lead.max(radius + Fixed::from_int(10)),
            Model::Native | Model::A1 => lead,
        }
    }

    /// The speed under which a craft within `tooCloseToTurn` of its last point has arrived there,
    /// for the models that end an order at that distance.
    pub(crate) fn arrival_speed(self, st: &crate::MoveStats) -> Option<Fixed> {
        match self {
            Model::Native => None,
            Model::Smooth => Some(smooth::arrive_share() * st.combat_speed),
            Model::A1 => Some(st.max_speed / Fixed::from_int(2)),
        }
    }

    /// Whether a unit flies through a waypoint that has another leg queued
    /// behind it, instead of coming to rest on it.
    pub fn flows_through_waypoints(self) -> bool {
        matches!(self, Model::Smooth | Model::A1)
    }
}

/// What a step needs to know beyond the unit itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct Leg<'a> {
    /// The legs queued after the current target, in order (empty for
    /// models that stop at every waypoint).
    pub queued: &'a [Vec3],
    /// [`Model::waypoint_radius`] of this unit (smooth model; the path lead at least): how near a
    /// waypoint is passed, and how far ahead the craft steers.
    pub waypoint: Fixed,
    /// The Armada I parameters of this unit ([`Model::A1`] only).
    pub a1: Option<&'a a1::A1Params>,
    /// The speed the smooth model's turn limits see when it is not the unit's own: at warp,
    /// where the step runs at impulse speed for its speed controller but the craft flies at
    /// warp speed (`None`: the unit's speed).
    pub turn_speed: Option<Fixed>,
    /// The unit's own impulse speed when `stats.max_speed` is lowered for the tick by a
    /// temporary cap (approach, group pace, gravity, chant): the turn limits measure the speed
    /// against it, so a craft slowing to a cap keeps its impulse-level limits (`None`: `max_speed`).
    pub impulse: Option<Fixed>,
    /// Pursue the target: the chase point moves at the speed limit, so the craft neither brakes
    /// onto the target nor arrives at it (the missile controller's ram,
    /// `orders::missile_detonator`; the circle and cloverleaf attack patterns,
    /// `movement::approach`). Smooth and Borg flight.
    pub pursue: bool,
    /// Armada II family combat height band `(floor, ceiling)` of the match's map depth (#2258,
    /// `Sim::combat_band`):
    /// levels the vertical aim of a smooth-control craft above the ceiling aiming up or below the
    /// floor aiming down (read from the executables, static).
    pub combat_band: Option<(Fixed, Fixed)>,
}

/// Armada II family (#2258; read from the executables, static): a smooth-control craft above the
/// combat ceiling aiming up, or below the combat floor aiming down, has the vertical component of
/// its aim zeroed before the direction servo runs, so its pitch aim is level there.
pub(crate) fn bound_vertical_aim(y: Fixed, dy: Fixed, band: Option<(Fixed, Fixed)>) -> Fixed {
    let Some((floor, ceiling)) = band else { return dy };
    if (y > ceiling && dy > Fixed::ZERO) || (y < floor && dy < Fixed::ZERO) {
        Fixed::ZERO
    } else {
        dy
    }
}

pub(crate) fn dt() -> Fixed {
    Fixed::ONE / Fixed::from_int(TICK_HZ as i32)
}

pub(crate) fn clamp(v: Fixed, lo: Fixed, hi: Fixed) -> Fixed {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Move `v` toward `goal` by at most `step`.
pub(crate) fn approach(v: Fixed, goal: Fixed, step: Fixed) -> Fixed {
    if v < goal {
        if goal - v < step { goal } else { v + step }
    } else if v - goal < step {
        goal
    } else {
        v - step
    }
}

/// Rotate a unit vector by a small angle `a` (radians; |a| well under 1):
/// sin and cos from their Taylor series, then renormalised.
pub(crate) fn rotate(h: (Fixed, Fixed), a: Fixed) -> (Fixed, Fixed) {
    let a2 = a * a;
    let s = a - a * a2 / Fixed::from_int(6);
    let c = Fixed::ONE - a2 / Fixed::from_int(2) + a2 * a2 / Fixed::from_int(24);
    let x = h.0 * c - h.1 * s;
    let z = h.0 * s + h.1 * c;
    let len = (x * x + z * z).sqrt();
    if len == Fixed::ZERO {
        h
    } else {
        (x / len, z / len)
    }
}

/// [`rotate`] for any angle, in steps of at most a quarter radian.
pub fn rotate_by(mut h: (Fixed, Fixed), a: Fixed) -> (Fixed, Fixed) {
    let quarter = Fixed::ONE / Fixed::from_int(4);
    let mut left = a;
    while left.abs() > quarter {
        let s = if left < Fixed::ZERO {
            -quarter
        } else {
            quarter
        };
        h = rotate(h, s);
        left = left - s;
    }
    if left != Fixed::ZERO {
        rotate(h, left)
    } else {
        h
    }
}

pub(crate) fn pi() -> Fixed {
    Fixed::from_f64(std::f64::consts::PI)
}

/// `atan2(y, x)` in radians, `(-pi, pi]`: an octant reduction and a
/// polynomial for `atan` on `[0, 1]` (Abramowitz and Stegun 4.4.49, error
/// under 1e-5 rad).
pub(crate) fn atan2(y: Fixed, x: Fixed) -> Fixed {
    let (ax, ay) = (x.abs(), y.abs());
    if ax == Fixed::ZERO && ay == Fixed::ZERO {
        return Fixed::ZERO;
    }
    let (r, swap) = if ay <= ax {
        (ay / ax, false)
    } else {
        (ax / ay, true)
    };
    let r2 = r * r;
    let c = |v: f64| Fixed::from_f64(v);
    let mut a = r
        * (c(0.999_866)
            + r2 * (c(-0.330_299_5)
                + r2 * (c(0.180_141) + r2 * (c(-0.085_133) + r2 * c(0.020_835_1)))));
    if swap {
        a = pi() / Fixed::from_int(2) - a;
    }
    if x < Fixed::ZERO {
        a = pi() - a;
    }
    if y < Fixed::ZERO { -a } else { a }
}

/// A craft's turn rate at cruise speed under `model`, radians per second (zero when it has none):
/// an estimate for weighing courses ([`crate::avoid::moving`]), never used to fly.
pub(crate) fn cruise_turn_rate(db: Option<&sta_content::ContentDb>, u: &Unit, model: Model) -> Fixed {
    match model {
        Model::Native => u.stats.turn_omega,
        Model::Smooth => smooth::limits(u, Some(u.stats.max_speed), None).omega_full,
        Model::A1 => db
            .and_then(|db| a1::params(db, u.def))
            .map_or(Fixed::ZERO, |p| a1::full_turn_rate(&p.play, p.play.impulse_speed)),
    }
}

/// Smallest share of cruise speed a unit keeps while turning toward a target
/// it is not facing (native model).
pub(crate) const MIN_ALIGN: f64 = 0.1;

/// How far `u` is from resting at `point`, as its flight model measures its arrival there (`step`): in three
/// dimensions for Borg flight control and with a pitch servo, else on the plane.
pub(crate) fn way_to_rest(u: &Unit, point: Vec3) -> Fixed {
    let (dx, dy, dz) = (point.x - u.pos.x, point.y - u.pos.y, point.z - u.pos.z);
    let climbs = borg::params(u).is_some() || attitude::pitches(u);
    (dx * dx + dz * dz + if climbs { dy * dy } else { Fixed::ZERO }).sqrt()
}

/// Distance at which a unit counts as arrived (native model; the smooth
/// model's floor for `tooCloseToTurn`).
pub(crate) fn arrive_distance() -> Fixed {
    Fixed::from_int(4)
}

/// What an attack approach (SIM-36, [`crate::movement`]) asks of one unit's
/// step this tick, beyond its target.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Plan {
    /// Speed limit in place of `impulseSpeed` (`combatSpeed` on a stock
    /// approach); never above it.
    pub cap: Option<Fixed>,
    /// The Armada I order requests impulse for this part of its approach.
    pub a1_no_warp: bool,
    /// In warp: fly straight along the heading toward `warpSpeed`. Under `warp_shape`: the
    /// craft is to be at warp (entering it, or flying it), as [`step_shaped`] runs it.
    pub warp: bool,
    /// Dropping out of warp: straight on, down to the cap. Not used under `warp_shape`, where
    /// the craft's warp row says that it is leaving.
    pub warp_out: bool,
    /// The craft's order asks for warp on this leg, whether or not it is at warp now (an attack
    /// approach from beyond the warp distance): the planner routes such a leg round the fields
    /// that stop warp (#1148).
    pub wants_warp: bool,
    /// With no target: turn to face this point while braking.
    pub face: Option<Vec3>,
    /// Armada I Director’s Cut's pursuit or maneuver for this tick.
    pub dogfight: Option<Dogfight>,
    /// Hold the speed limit onto the target with no arrival braking ([`Leg::pursue`]).
    pub pursue: bool,
    /// Fly an attack pattern's curve: pursue its aim point like [`Plan::pursue`], but within the
    /// combat height band ([`Leg::combat_band`]), which the missile controller's ram leaves.
    pub curve: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dogfight {
    pub aim: Vec3,
    pub throttle: Fixed,
    /// A waypoint's outward steering component is cut beyond this band.
    pub combat_area: Option<sta_content::A1CombatArea>,
}

/// Speed change per second in and out of warp, as a multiple of `warpSpeed`:
/// impulse to warp and warp to combat speed each take about 0.3 to 0.5 s
/// (measured on stock A2 and Roots, `state` marks every 0.25 s; the
/// executable's warp-out runs 0.1 to 3 s, static). No ODF key sets it.
fn warp_rate() -> Fixed {
    Fixed::from_int(2)
}

/// The ramp between impulse and warp speed as the view reports it: its length
/// in ticks (rounded up) and how many ticks of it `speed` has covered, going
/// up (`rising`) or down. Whole ticks of the same rate [`step_planned`] uses;
/// zero outside the range between impulse and warp speed.
pub(crate) fn warp_ramp(stats: &sta_content::MoveStats, speed: Fixed, rising: bool) -> (u32, u32) {
    let (vi, vw) = (stats.max_speed, stats.warp_speed);
    if vw <= vi {
        return (0, 0);
    }
    let step = vw * warp_rate() * dt();
    let ticks = |span: Fixed| -> u32 {
        let bits = (span / step).to_bits().max(0);
        u32::try_from((bits + Fixed::ONE.to_bits() - 1) >> 32).unwrap_or(u32::MAX)
    };
    let len = ticks(vw - vi);
    let done = if rising { speed - vi } else { vw - speed };
    (len, ticks(done.max(Fixed::ZERO).min(vw - vi)).min(len))
}

/// Whether `u` enters, flies and leaves warp by the measured shape: the feature switch
/// `warp_shape` (the unit's, as `ContentDb::unit_features` resolves it).
pub(crate) fn warp_shape(db: Option<&sta_content::ContentDb>, u: &Unit) -> bool {
    db.is_some_and(|db| db.unit(u.def).map_or(db.features(), |d| db.unit_features(d)).warp_shape)
}

/// One tick at the speed `v` plus the extra forward `shift`, with the model's own controller
/// doing the steering as it would at impulse speed: the craft turns (and hands a waypoint on)
/// as on any move, and its travel along the heading the tick began with is `v` for the tick
/// and the shift. The smooth model's turn limits see the speed `v` (at warp, they rise with
/// the at-rest fractions as the original's do: read from the executable, static).
fn steer_at(model: Model, u: &mut Unit, leg: Leg, v: Fixed, shift: Fixed) {
    let dt = dt();
    // A Borg craft travels toward its goal (the engine's warp moves it along the velocity it
    // asks for, at its chase point), else along its velocity; not along its nose.
    let heading = match u.target {
        Some(t) if borg::params(u).is_some() && (t.x != u.pos.x || t.z != u.pos.z) =>
            crate::world::unit_heading((t.x - u.pos.x, t.z - u.pos.z)),
        _ => borg::travel_dir(u),
    };
    let (from, goal) = (u.pos, u.target);
    // A craft with a pitch servo moves along its pitched nose with its servo running, in every
    // warp phase (read from the executable, static). As at impulse speed STA64 moves it along
    // the nose the tick starts with, one tick behind the original (which uses the new nose).
    let pitched = model == Model::Smooth && attitude::pitches(u);
    let (level, rise) = if pitched { attitude::cos_sin(smooth::pitch_of(u)) } else { (Fixed::ONE, Fixed::ZERO) };
    u.speed = u.speed.min(u.stats.max_speed);
    step(model, u, Leg { turn_speed: Some(v), ..leg });
    let ds = v * dt + shift;
    let flat = ds * level;
    u.pos = Vec3 { x: from.x + heading.0 * flat, y: from.y + ds * rise, z: from.z + heading.1 * flat };
    if let Some(t) = goal.filter(|_| !pitched) {
        match model {
            Model::Smooth => climb_line(u, t, ds, flat_distance(from, t), dt),
            _ => climb(u, t, dt),
        }
    }
    u.speed = v;
    borg::carry(u, heading);
}

/// The leaving side of a warp under `warp_shape`, for this tick: a craft still faster than its
/// impulse speed starts its exit here (its speed drops to impulse at once, measured); the
/// return value is the extra forward shift of the tick, and the row is dropped with the last
/// tick of its ramp. `forced`: the craft leaves whatever its row says (its engines are off).
pub(crate) fn leave_step(warp: &mut crate::movement::approach::Warp, u: &mut Unit, now: sta_core::Tick, radius: Fixed, forced: bool) -> Fixed {
    use crate::movement::approach::{Ramp, WARP_OUT};
    let (vi, vw) = (u.stats.max_speed, u.stats.warp_speed);
    if forced {
        warp.end(u.id);
    }
    if warp.ramp(u.id).is_none() {
        if u.speed <= vi {
            warp.remove(u.id);
            return Fixed::ZERO;
        }
        warp.set_phase(u.id, WARP_OUT);
        warp.set_ramp(u.id, Ramp::leaving(now, radius, vw, vi, u.speed));
    }
    u.speed = u.speed.min(vi);
    let Some(ramp) = warp.ramp(u.id) else { return Fixed::ZERO };
    if ramp.ends_at(now) {
        warp.remove(u.id);
    }
    ramp.shift_at(now, false)
}

/// One tick of a craft that has a warp phase, under `warp_shape` (#1102 part 2; measured on
/// stock Armada II unless marked). There is no speed ramp.
///
/// - **Entering:** the craft keeps the speed it had; over the later half of its ramp it is
///   carried forward by the extra shift; with the ramp's last tick it is at warp speed.
/// - **At warp:** warp speed, steering with the normal controller.
/// - **Leaving:** the speed drops to impulse at once, the extra shift comes over the first
///   half of the ramp, and the craft flies on under its plan. A craft whose entry is cut short
///   leaves on the ramp it has (read from the executable, static; INTERIM).
pub(crate) fn step_shaped(model: Model, u: &mut Unit, leg: Leg, plan: Option<Plan>, warp: &mut crate::movement::approach::Warp, now: sta_core::Tick, radius: Fixed) {
    use crate::movement::approach::{ENTERING, IN_WARP, Ramp};
    let (vi, vw) = (u.stats.max_speed, u.stats.warp_speed);
    if !(plan.is_some_and(|p| p.warp) && vw > vi) {
        warp.end(u.id);
    }
    match warp.phase(u.id) {
        Some(ENTERING) => {
            let ramp = warp.ramp(u.id).unwrap_or_else(|| {
                let ramp = Ramp::entering(now, radius, vw, vi, u.speed.min(vi));
                warp.set_ramp(u.id, ramp);
                ramp
            });
            let held = u.speed.min(vi);
            steer_at(model, u, leg, held, ramp.shift_at(now, true));
            if ramp.ends_at(now) {
                warp.set_phase(u.id, IN_WARP);
                u.speed = vw;
            }
        }
        Some(IN_WARP) => steer_at(model, u, leg, vw, Fixed::ZERO),
        _ => {
            let shift = leave_step(warp, u, now, radius, false);
            let heading = borg::travel_dir(u);
            // The exit's forward push goes along the pitched nose of a pitching craft too.
            let pitched = model == Model::Smooth && borg::params(u).is_none() && attitude::pitches(u);
            let (level, rise) = if pitched { attitude::cos_sin(smooth::pitch_of(u)) } else { (Fixed::ONE, Fixed::ZERO) };
            let plan = Plan { warp: false, warp_out: false, ..plan.unwrap_or_default() };
            step_planned(model, u, leg, plan);
            u.pos.x = u.pos.x + heading.0 * shift * level;
            u.pos.y = u.pos.y + shift * rise;
            u.pos.z = u.pos.z + heading.1 * shift * level;
        }
    }
}

/// One tick of `u` under an approach plan: warp, the warp-out down to the
/// cap, then the model's own step at the capped speed, or turning to face.
pub(crate) fn step_planned(model: Model, u: &mut Unit, leg: Leg, plan: Plan) {
    let dt = dt();
    let warp = u.stats.warp_speed;
    if plan.warp && warp > u.stats.max_speed {
        // The planner allows entry within a heading tolerance. Set the exact
        // course at impulse before accelerating so the straight warp leg does
        // not drift away from its aim and repeatedly drop out to correct it.
        let borg = borg::params(u).is_some();
        if model == Model::Smooth
            && !borg
            && u.speed <= u.stats.max_speed
            && let Some(target) = u.target
        {
            u.heading = crate::world::unit_heading((target.x - u.pos.x, target.z - u.pos.z));
        }
        u.speed = approach(u.speed, warp, warp * warp_rate() * dt);
        u.omega = Fixed::ZERO;
        // Straight on: no yaw change, so no bank.
        attitude::bank(u, Fixed::ZERO);
        let flat = u.target.map(|t| flat_distance(u.pos, t));
        if model == Model::Smooth && !borg && attitude::pitches(u) {
            straight_pitched(u, dt, leg.combat_band);
            return;
        }
        if borg {
            // A Borg craft warps along its velocity, toward its goal, whatever its facing.
            let dir = u.target.map_or_else(|| borg::travel_dir(u), |t| crate::world::unit_heading((t.x - u.pos.x, t.z - u.pos.z)));
            u.pos.x = u.pos.x + dir.0 * u.speed * dt;
            u.pos.z = u.pos.z + dir.1 * u.speed * dt;
            borg::carry(u, dir);
        } else {
            advance(u, dt);
        }
        if let Some(t) = u.target {
            match (model, flat) {
                (Model::Smooth, Some(flat)) => climb_line(u, t, u.speed * dt, flat, dt),
                _ => climb(u, t, dt),
            }
        }
        return;
    }
    let cap = plan.cap.map_or(u.stats.max_speed, |c| c.min(u.stats.max_speed));
    if u.speed > u.stats.max_speed || (plan.warp_out && u.speed > cap) {
        // Dropping out of warp: straight on, down to the cap.
        u.speed = approach(u.speed, cap, warp.max(u.speed) * warp_rate() * dt);
        u.omega = Fixed::ZERO;
        attitude::bank(u, Fixed::ZERO);
        let dir = borg::travel_dir(u);
        if model == Model::Smooth && borg::params(u).is_none() && attitude::pitches(u) {
            straight_pitched(u, dt, leg.combat_band);
        } else if borg::params(u).is_some() {
            u.pos.x = u.pos.x + dir.0 * u.speed * dt;
            u.pos.z = u.pos.z + dir.1 * u.speed * dt;
            borg::carry(u, dir);
        } else {
            advance(u, dt);
        }
        return;
    }
    if u.target.is_none()
        && let Some(p) = plan.face
    {
        face(model, u, p, dt);
        return;
    }
    let impulse = u.stats.max_speed;
    u.stats.max_speed = cap;
    let combat_band = if plan.pursue { None } else { leg.combat_band };
    step(model, u, Leg { pursue: plan.pursue || plan.curve, combat_band, ..leg });
    u.stats.max_speed = impulse;
}

/// A straight tick (no yaw) of a smooth craft with a pitch servo on a warp leg: it moves along
/// its pitched nose while its pitch servo aims at its goal (the idle rule without one), as in
/// every phase of the original's warp (read from the executable, static). STA64 takes the
/// nose the tick starts with, one tick behind the original, as at impulse speed.
fn straight_pitched(u: &mut Unit, dt: Fixed, combat_band: Option<(Fixed, Fixed)>) {
    let (level, rise) = attitude::cos_sin(smooth::pitch_of(u));
    let lim = smooth::limits(u, None, None);
    let goal = u.target.map(|t| atan2(bound_vertical_aim(u.pos.y, t.y - u.pos.y, combat_band), flat_distance(u.pos, t)));
    attitude::servo(u, goal, lim.pitch.0, lim.pitch.1);
    let ds = u.speed * dt;
    let flat = ds * level;
    u.pos = Vec3 { x: u.pos.x + u.heading.0 * flat, y: u.pos.y + ds * rise, z: u.pos.z + u.heading.1 * flat };
}

/// Brake to rest while turning to face `p` (an attacker in range turns its
/// nose to the target, SIM-36: read from the executable, static).
fn face(model: Model, u: &mut Unit, p: Vec3, dt: Fixed) {
    let (dx, dz) = (p.x - u.pos.x, p.z - u.pos.z);
    let d = (dx * dx + dz * dz).sqrt();
    let (cross, dot) = if d == Fixed::ZERO {
        (Fixed::ZERO, Fixed::ONE)
    } else {
        let (tx, tz) = (dx / d, dz / d);
        (u.heading.0 * tz - u.heading.1 * tx, u.heading.0 * tx + u.heading.1 * tz)
    };
    let err = atan2(cross, dot);
    match model {
        // The Borg control has no facing servo: it brakes and keeps its last facing goal.
        Model::Smooth if let Some(b) = borg::params(u).copied() => borg::step(u, &b, Leg::default()),
        // The facing servo sets the pitch goal too: the target's elevation from the craft's
        // centre (an attacker standing to shoot steers its whole direction to the target; read
        // from the executable, static; the combat height bound does not apply here).
        Model::Smooth => smooth::face(u, err, atan2(p.y - u.pos.y, d), dt),
        Model::Native | Model::A1 => {
            let st = u.stats;
            let accel = st.forward_accel * st.max_speed;
            u.speed = approach(u.speed, Fixed::ZERO, accel * dt);
            let want = clamp(err / dt, -st.turn_omega, st.turn_omega);
            u.omega = approach(u.omega, want, st.turn_alpha * dt);
            advance(u, dt);
        }
    }
}

/// The rate at which a craft that is not under power loses speed, per second: each tick the
/// speed falls by this rate times the tick's length times itself, a continuous decay at that
/// rate stepped per tick (so after one second a little more is left than one minus the rate).
/// The one constant for both drifts, which are the same motion in the original: a craft
/// coasting with its engines off (`engines_off_drift`; measured, coarse, two repetitions) and a
/// dying craft (`dying_phase`; measured, repeated), on stock Armada II. INTERIM for the exact
/// curve.
pub const DRIFT_DECAY: Fixed = Fixed::from_bits(19 * (1i64 << 32) / 100);

/// Whether `u` coasts this tick: a craft whose engines are offline, that still has speed,
/// under the feature switch `engines_off_drift` (the unit's, as `ContentDb::unit_features`
/// resolves it). Measured with the engines switched off by a script; engines destroyed by
/// damage set the same flag, and the movement code of the original tests the same
/// condition either way (read from the executable, static), but that case was not staged.
fn drifts(db: Option<&sta_content::ContentDb>, u: &Unit) -> bool {
    u.kind == crate::world::EntityKind::Craft
        && u.flags.contains(crate::view::UnitFlags::ENGINES_OFF)
        && u.speed > Fixed::ZERO
        && db.is_some_and(|db| db.unit(u.def).map_or(db.features(), |d| db.unit_features(d)).engines_off_drift)
}

/// One tick of a craft coasting with its engines off ([`drift`]). A spin a script gave it is
/// `step_drifting_spin`'s, unchanged, and it keeps its target for when its engines return.
///
/// A craft that was at warp is first brought down to its impulse speed and drifts from there
/// (measured for engines going off: the normal warp exit on the next tick, then the drift).
/// Under `warp_shape` the caller adds the exit's forward shift ([`leave_step`]); without it the
/// drop is all there is.
pub(crate) fn coast(u: &mut Unit) {
    u.speed = u.speed.min(u.stats.max_speed);
    drift(u);
}

/// One tick of drifting for a craft that is not under power, the one function for a craft
/// coasting with its engines off and for a dying craft: straight on along the heading at the
/// present speed, which then falls by [`DRIFT_DECAY`]. No turn and no power: the heading is
/// left as it is and nothing steers towards a target.
///
/// The map's edge needs nothing here: the confinement that holds every unit on the map holds a
/// drifting craft too (the caller applies it to this step's result).
pub(crate) fn drift(u: &mut Unit) {
    let hz = Fixed::from_int(TICK_HZ as i32);
    // A Borg craft drifts along its velocity.
    let dir = borg::travel_dir(u);
    u.pos.x = u.pos.x + dir.0 * u.speed / hz;
    u.pos.z = u.pos.z + dir.1 * u.speed / hz;
    u.speed = u.speed - u.speed * DRIFT_DECAY / hz;
    borg::carry(u, dir);
    attitude::bank(u, Fixed::ZERO);
    // The engine's drift makes the current facing the one wanted (read from the executable,
    // static).
    borg::hold_facing(u);
}

/// What is left of the speed `speed` of a craft without power after one tick ([`drift`]; Armada I's loses a fixed
/// amount instead, [`crate::movement::gravity::BlackHoleDrift::coast_a1`]).
pub(crate) fn coasting_share(loses: crate::specials::rules::Coasting, speed: Fixed) -> Fixed {
    use crate::specials::rules::Coasting;
    let hz = Fixed::from_int(TICK_HZ as i32);
    match loses {
        Coasting::FixedAmount if speed < Fixed::from_f64(0.1) => Fixed::ONE,
        Coasting::FixedAmount => (Fixed::ONE - Fixed::from_int(2) / hz / speed).max(Fixed::ZERO),
        Coasting::Share => Fixed::ONE - DRIFT_DECAY / hz,
    }
}

impl Sim {
    /// Step every mobile unit under the content's movement model; units
    /// with an approach plan (ascending id) step under it.
    /// `caps`: SIM-75 nebula speed caps, `(craft, (impulse, warp))` ascending,
    /// in force for this step only. `detoured`: the craft that fly to a point of
    /// [`Sim::steer_around`] this tick, ascending.
    pub(crate) fn step_kinematics(&mut self, plans: &[(sta_core::EntityId, Plan)], caps: &[(sta_core::EntityId, (Fixed, Fixed))], detoured: &[(sta_core::EntityId, Vec3)], obstacles: &[crate::avoid::Obstacle]) {
        let model = match self.content.as_deref() {
            Some(db) => Model::for_content(db),
            None => Model::of(Profile::default()),
        };
        let flows = model.flows_through_waypoints();
        let stock_gates = self.a2_gate_transit();
        let mut pace_caps = self.group_pace_caps(caps);
        // Armada II family guards ahead of their station (`orders::guard`).
        if !self.scripted.guard_tick.pace.is_empty() {
            pace_caps.extend(self.scripted.guard_tick.pace.iter().map(|&(id, speed)| (id, crate::group::pace::PaceCap::MaxSpeeds { impulse: Some(speed), warp: None })));
            pace_caps.sort_by_key(|c| c.0);
        }
        self.step_drifting_spin();
        self.step_tumbles();
        let db = self.content.as_deref();
        let armada_one = db.is_some_and(|db| db.profile() == Profile::Sta1Classic);
        let combat_band = self.combat_band();
        let profile = db.map_or(Profile::default(), |db| db.profile());
        // A dying unit drifts instead (#1100, `Sim::drift_dying`): it is not stepped here, and one
        // whose engines are off as well is not coasted twice.
        for u in self.units.iter_mut().filter(|u| !self.dying.contains(u.id)) {
            // It keeps its speed, its turn and its place in a warp entry or exit.
            if self.specials.update_skipped(profile, u.id, self.clock) {
                self.approach_warp.hold_ramp(u.id);
                continue;
            }
            let a1_mover = armada_one && u.kind == crate::world::EntityKind::Craft
                && u.stats.max_speed > Fixed::ZERO;
            if !a1_mover && !u.mobile() && !drifts(db, u) {
                continue;
            }
            if self.repairs.guided(u.id) || self.economy.guiding_miner(u.id) || (stock_gates && self.wormhole_transit.in_transit(u.id))
                || self.wormhole_transit.is_stuffed(u.id)
                || self.specials.fusion_guides(u.id)
            {
                u.a1_flight = None;
                continue;
            }
            let engines_held = self.specials.engines_held(u.id, self.clock);
            if a1_mover {
                if self.specials.stasis(u.id, self.clock) {
                    self.black_hole_drift.remove(u.id);
                    u.speed = Fixed::ZERO;
                    u.omega = Fixed::ZERO;
                    u.a1_flight = None;
                    continue;
                }
                if !u.mobile() || engines_held || u.is_unfinished() {
                    let previous = u.pos;
                    u.a1_flight = None;
                    self.black_hole_drift.coast_a1(u);
                    crate::avoid::finish_motion(&mut self.confinement, u, previous, db, obstacles, &self.economy);
                    continue;
                }
                self.black_hole_drift.remove(u.id);
            }
            if !u.mobile() {
                // Engines offline and still moving: it coasts, held by the same confinement
                // as a craft under power.
                let previous = u.pos;
                // `warp_shape`: one that was at warp first leaves it the normal way (measured).
                let shaped = warp_shape(db, u) && (u.speed > u.stats.max_speed || self.approach_warp.phase(u.id).is_some());
                let shift = if shaped {
                    let radius = db.and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.class_radius());
                    leave_step(&mut self.approach_warp, u, self.clock, radius, true)
                } else {
                    Fixed::ZERO
                };
                let dir = borg::travel_dir(u);
                coast(u);
                u.pos.x = u.pos.x + dir.0 * shift;
                u.pos.z = u.pos.z + dir.1 * shift;
                crate::avoid::finish_motion(&mut self.confinement, u, previous, db, obstacles, &self.economy);
                continue;
            }
            if engines_held {
                u.speed = Fixed::ZERO;
                u.omega = Fixed::ZERO;
                continue;
            }
            // A detour point is no waypoint of the course: within its lead distance the craft would
            // already steer at the next leg, through the solid it goes round.
            let on_detour = detoured.binary_search_by_key(&u.id, |d| d.0).is_ok();
            // An attacker's legs wait until its attack ends: it flies to its approach point and stops.
            let legs_wait = on_detour || self.weapons.attack_of(u.id).is_some();
            let queued = match self.movement.course(u.id) {
                Some(c) if flows && !legs_wait => c.waypoints.as_slice(),
                _ => &[],
            };
            let waypoint = model.waypoint_radius(&u.stats, db.and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.radius));
            // On a detour the length of the whole course still decides whether Armada I flies it at warp.
            let end = if on_detour { self.movement.course(u.id).and_then(|c| c.waypoints.last().copied()) } else { None };
            let previous = u.pos;
            let target = u.target;
            let mut plan = plans.binary_search_by_key(&u.id, |p| p.0).ok().map(|i| plans[i].1);
            let dogfight = plan.is_some_and(|p| p.dogfight.is_some());
            if !dogfight {
                u.a1_flight = None;
            }
            let a1 = db.and_then(|db| {
                if dogfight {
                    a1::combat_params(db, u.def)
                } else if model == Model::A1 {
                    a1::params(db, u.def)
                } else {
                    None
                }
            });
            let cap = caps.binary_search_by_key(&u.id, |c| c.0).ok().map(|i| caps[i].1);
            let own = (u.stats.max_speed, u.stats.warp_speed, u.stats.turn_omega, u.stats.combat_speed);
            if let Some((impulse, warp)) = cap {
                (u.stats.max_speed, u.stats.warp_speed) = (impulse, warp);
            }
            // The chant's speed factor (`SpeedModifier`): in the Armada II family only the hover control
            // reads it, so a craft under any other control ignores it on purpose there (read from the
            // executable, static; Roots derived). Native applies it to every craft. The speed boost's
            // `speedModifier` is not this rule: its class sets the impulse of every control class.
            let chant_speed = db.is_some_and(|db| {
                !db.profile().is_armada2()
                    || db.unit(u.def).is_some_and(|d| d.movement.control == sta_content::FlightControl::Hover)
            });
            // The chant changes no turn rate in any game (`TurnModifier` is no factor; read from the executables,
            // static).
            if let Some(sta_content::A2Effect::DeathChant { speed, .. }) =
                db.filter(|_| chant_speed).and_then(|db| self.specials.a2_chant(db, u.id, self.clock))
            {
                u.stats.max_speed = (own.0 * speed).min(cap.map_or(Fixed::from_bits(i64::MAX), |v| v.0));
            }
            if let Some(db) = db {
                // The speed boost multiplies the impulse of a craft under any control class in every
                // game that has it (read from the executable, static).
                let boost = self.specials.stock_boost(db, u.id, self.clock);
                if boost > Fixed::ONE {
                    u.stats.max_speed = (own.0 * boost).min(cap.map_or(crate::speed_override::MAX_OVERRIDE, |v| v.0));
                }
                if let Some(slow) = self.specials.gravity_slow(u.id, self.clock) {
                    match db.profile() {
                        sta_content::Profile::Sta1Classic => {
                            // Armada I alters the multiplier above standard impulse.
                            if u.stats.warp_speed > Fixed::ZERO {
                                u.stats.warp_speed = u.stats.max_speed + (u.stats.warp_speed - u.stats.max_speed) * slow;
                            }
                        }
                        sta_content::Profile::Sta2Classic => {
                            let authored = db.unit(u.def).map_or(own.3, |d| d.movement.combat_speed);
                            let reduce = |speed| crate::speed_override::a2_gravity_mine_speed(authored, speed, slow);
                            let impulse = reduce(u.stats.max_speed);
                            u.stats.max_speed = cap.map_or(impulse, |(ceiling, _)| impulse.min(ceiling));
                            u.stats.combat_speed = reduce(own.3);
                            if let Some(plan) = &mut plan && plan.cap == Some(own.3) {
                                plan.cap = Some(u.stats.combat_speed);
                            }
                            u.stats.warp_speed = Fixed::ZERO;
                        }
                        _ => {
                            u.stats.max_speed = (u.stats.max_speed * slow).max(own.3 / Fixed::from_int(2)).min(u.stats.max_speed);
                            u.stats.warp_speed = Fixed::ZERO;
                        }
                    }
                }
            }
            use crate::group::pace::PaceCap;
            let pace = pace_caps.binary_search_by_key(&u.id, |c| c.0).ok().map(|i| pace_caps[i].1);
            match pace {
                Some(PaceCap::MaxSpeeds { impulse, warp }) => {
                    if let Some(imp) = impulse {
                        u.stats.max_speed = u.stats.max_speed.min(imp);
                    }
                    if let Some(wrp) = warp && u.stats.warp_speed > u.stats.max_speed {
                        u.stats.warp_speed = u.stats.warp_speed.min(wrp).max(u.stats.max_speed + Fixed::from_bits(1));
                    }
                }
                // A mod without a usable play-physics file falls back to the basic mover.
                Some(PaceCap::A1LeaderThrottle(scale)) if a1.is_none() => u.stats.max_speed = u.stats.max_speed * scale,
                Some(PaceCap::A1FollowerSpeed(speed)) if a1.is_none() => u.stats.max_speed = u.stats.max_speed.min(speed),
                _ => {}
            }
            match (&a1, plan) {
                // Armada I (SIM-66): its own step; no warp phase, no drop-out.
                (Some(p), plan) => a1::step(u, p, queued, end, plan, pace),
                // `warp_shape`: a craft with a warp phase enters, flies and leaves by the shape.
                (None, plan) if self.approach_warp.phase(u.id).is_some() && warp_shape(db, u) => {
                    let radius = db.and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.class_radius());
                    step_shaped(model, u, Leg { queued, waypoint, a1: None, turn_speed: None, impulse: Some(own.0), pursue: false, combat_band }, plan, &mut self.approach_warp, self.clock, radius);
                }
                (None, Some(plan)) => step_planned(model, u, Leg { queued, waypoint, a1: None, turn_speed: None, impulse: Some(own.0), pursue: false, combat_band }, plan),
                // Out of warp with no attack left: the warp-out still runs.
                (None, None) if u.speed > u.stats.max_speed => step_planned(model, u, Leg { queued, waypoint, a1: None, turn_speed: None, impulse: Some(own.0), pursue: false, combat_band }, Plan::default()),
                (None, None) => step(model, u, Leg { queued, waypoint, a1: None, turn_speed: None, impulse: Some(own.0), pursue: false, combat_band }),
            }
            (u.stats.max_speed, u.stats.warp_speed, u.stats.turn_omega, u.stats.combat_speed) = own;
            if crate::avoid::finish_motion(&mut self.confinement, u, previous, db, obstacles, &self.economy) {
                // A clipped step cannot have arrived at its original destination.
                u.target = u.target.or(target);
            }
        }
        if self.confinement.is_active() {
            for u in self.units.iter_mut() {
                if !self.repairs.guided(u.id) && !self.economy.guiding_miner(u.id) && !self.wormhole_transit.is_stuffed(u.id) && !self.specials.fusion_guides(u.id) && self.confinement.ticks(u) {
                    let previous = u.pos;
                    let radius = db.and_then(|db| db.unit(u.def)).map_or(Fixed::ZERO, |d| d.radius * Fixed::from_int(3) / Fixed::from_int(4));
                    crate::avoid::constrain_position(&mut self.confinement, u, previous, radius, obstacles, self.economy.collision_dock_of(u.id));
                }
            }
        }
    }
}

/// One tick of `u` under `model`.
pub fn step(model: Model, u: &mut Unit, leg: Leg) {
    match model {
        Model::Native => native::step(u),
        Model::Smooth => match borg::params(u).copied() {
            Some(b) => borg::step(u, &b, leg),
            None => smooth::step(u, leg),
        },
        Model::A1 => match leg.a1 {
            Some(p) => a1::step(u, p, leg.queued, None, None, None),
            None => native::step(u),
        },
    }
}

/// Heading and position from the current turn rate and speed.
fn advance(u: &mut Unit, dt: Fixed) {
    if u.omega != Fixed::ZERO {
        u.heading = rotate(u.heading, u.omega * dt);
    }
    u.pos.x = u.pos.x + u.heading.0 * u.speed * dt;
    u.pos.z = u.pos.z + u.heading.1 * u.speed * dt;
}

/// Height: straight toward the target's, no faster than the cruise speed.
fn climb(u: &mut Unit, target: Vec3, dt: Fixed) {
    let st = u.stats;
    let dy = target.y - u.pos.y;
    u.pos.y = u.pos.y + clamp(dy, -st.max_speed * dt, st.max_speed * dt);
}

/// Horizontal distance between two points, saturating at 32000 (half the
/// widest span whose squares fit: the sum of two squares wraps past a
/// diagonal of about 46000). The callers only use it as a divisor.
fn flat_distance(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let limit = Fixed::from_int(32_000);
    if dx.abs() >= limit || dz.abs() >= limit {
        return limit;
    }
    (dx * dx + dz * dz).sqrt()
}

/// The height the straight way from `from` to `goal` has as far out as `via`, the goal's own from there on.
pub(crate) fn height_on_the_way(from: Vec3, goal: Vec3, via: Vec3) -> Fixed {
    let (part, whole) = (flat_distance(from, via), flat_distance(from, goal));
    if part < whole { from.y + (goal.y - from.y) * (part / whole) } else { goal.y }
}

/// Height under the Armada II family model (SIM-67; evidence: measured on
/// the original bench): a straight line to the goal, vertical speed = speed
/// x height difference / remaining horizontal distance, so the craft is at
/// the goal's height as it arrives, brakes with the horizontal approach and
/// never overshoots. `ds` is the distance covered this tick, `flat` the
/// horizontal distance left before it. A craft with no goal never gets here
/// and holds its height. Known difference: a craft displaced late in its
/// route arrives with a small residual height, as the arrival halts it
/// before the line is finished. Straight above its goal (`flat` zero) it climbs at
/// cruise speed as before.
fn climb_line(u: &mut Unit, target: Vec3, ds: Fixed, flat: Fixed, dt: Fixed) {
    if flat == Fixed::ZERO {
        climb(u, target, dt);
        return;
    }
    let share = (ds / flat).max(Fixed::ZERO).min(Fixed::ONE);
    u.pos.y = u.pos.y + (target.y - u.pos.y) * share;
}

/// STA64's own model, unchanged from SIM-01 (its digests are pinned).
mod native {
    use super::*;

    pub(super) fn step(u: &mut Unit) {
        let dt = dt();
        let st = u.stats;
        let accel = st.forward_accel * st.max_speed;
        let Some(target) = u.target else {
            u.speed = approach(u.speed, Fixed::ZERO, accel * dt);
            u.omega = approach(u.omega, Fixed::ZERO, st.turn_alpha * dt);
            advance(u, dt);
            return;
        };
        let (dx, dz) = (target.x - u.pos.x, target.z - u.pos.z);
        let dist = (dx * dx + dz * dz).sqrt();
        if dist <= arrive_distance().max(u.speed * dt) {
            u.pos = target;
            u.target = None;
            u.speed = Fixed::ZERO;
            u.omega = Fixed::ZERO;
            return;
        }
        let (tx, tz) = (dx / dist, dz / dist);
        // cross > 0: the target lies toward +omega; dot: how aligned we are.
        let cross = u.heading.0 * tz - u.heading.1 * tx;
        let dot = u.heading.0 * tx + u.heading.1 * tz;

        let frac = if st.max_speed > crate::speed_override::HELD_SPEED {
            clamp(u.speed / st.max_speed, Fixed::ZERO, Fixed::ONE)
        } else {
            Fixed::ZERO
        };
        let omega_max = st.turn_omega * (st.turn_at_rest + (Fixed::ONE - st.turn_at_rest) * frac);
        let sign = if cross < Fixed::ZERO {
            -Fixed::ONE
        } else {
            Fixed::ONE
        };
        // Remaining turn angle from the sine and the side: asin(c) ~ c + c^3/6
        // ahead, pi minus that behind.
        let c = cross.abs();
        let ahead = c + c * c * c / Fixed::from_int(6);
        let angle = if dot >= Fixed::ZERO {
            ahead
        } else {
            pi() - ahead
        };
        // The fastest turn that can still stop on the heading with the turn
        // acceleration available: omega = sqrt(2 alpha angle). Asking for more
        // overshoots and weaves; this settles without oscillating.
        // Near the heading, also no more than closes the angle this tick, so the
        // discrete steps do not overshoot and chatter across the course.
        let want_omega = sign
            * (Fixed::from_int(2) * st.turn_alpha * angle)
                .sqrt()
                .min(omega_max)
                .min(angle / dt);
        u.omega = approach(u.omega, want_omega, st.turn_alpha * dt);

        // Speed: slower when facing away, and able to stop at the target.
        let align = clamp(dot, Fixed::from_f64(MIN_ALIGN), Fixed::ONE);
        let brake = (Fixed::from_int(2) * accel * dist).sqrt();
        let want_speed = (st.max_speed * align).min(brake);
        u.speed = approach(u.speed, want_speed, accel * dt);

        climb(u, target, dt);
        advance(u, dt);
    }
}

/// Armada II's smooth physics; see the module docs.
mod smooth {
    use super::*;

    /// Linear acceleration per unit of `combatSpeed * forwardAccel`.
    fn accel_scale() -> Fixed {
        Fixed::from_f64(1.3)
    }

    /// Turn rate limit per unit of `combatSpeed * turnOmega`.
    fn turn_scale() -> Fixed {
        Fixed::ONE / Fixed::from_int(2)
    }

    /// The controllers' tolerance (distance, angle and rate alike).
    fn tol() -> Fixed {
        Fixed::from_f64(0.001)
    }

    /// Within this distance of its chase point, the speed asked for outside
    /// the cone falls off linearly.
    fn slow_radius() -> Fixed {
        Fixed::from_int(20)
    }

    /// Cosine of the half-angle of the cone ahead (45 degrees) inside which
    /// speed is set by distance.
    fn cone() -> Fixed {
        Fixed::from_f64(0.707)
    }

    /// Share of `combatSpeed` under which a unit near its final point
    /// counts as arrived.
    pub(super) fn arrive_share() -> Fixed {
        Fixed::ONE / Fixed::from_int(2)
    }

    /// Most segments one controller call splits a tick into.
    const MAX_SEGMENTS: usize = 8;

    /// One stretch of constant acceleration: `(distance, new rate)`.
    fn integrate(v: Fixed, acc: Fixed, t: Fixed) -> (Fixed, Fixed) {
        (v * t + acc * t * t / Fixed::from_int(2), v + acc * t)
    }

    /// Rate `v` toward `goal` at acceleration `a`, for `dt`; then constant.
    /// Returns the distance covered and the new rate.
    pub(super) fn vc(v: Fixed, goal: Fixed, a: Fixed, dt: Fixed) -> (Fixed, Fixed) {
        let gap = goal - v;
        if gap.abs() < tol() || a <= Fixed::ZERO {
            let v = if gap.abs() < tol() { goal } else { v };
            return (v * dt, v);
        }
        let acc = if gap > Fixed::ZERO { a } else { -a };
        let t = (gap.abs() / a).min(dt);
        let (s, nv) = integrate(v, acc, t);
        let nv = if t < dt { goal } else { nv };
        (s + nv * (dt - t), nv)
    }

    /// Time-optimal move of a position `d` ahead to rest there, from rate
    /// `v`, with acceleration `a` and rate limit `vmax`, for `dt`. Signed.
    /// Returns the distance covered and the new rate.
    pub(super) fn pc(
        mut d: Fixed,
        mut v: Fixed,
        a: Fixed,
        vmax: Fixed,
        dt: Fixed,
    ) -> (Fixed, Fixed) {
        if a <= Fixed::ZERO {
            return (v * dt, v);
        }
        let two = Fixed::from_int(2);
        let mut moved = Fixed::ZERO;
        let mut left = dt;
        for _ in 0..MAX_SEGMENTS {
            if left <= Fixed::ZERO {
                break;
            }
            // Work in the frame where the rate is not negative.
            let sg = if v < Fixed::ZERO || (v == Fixed::ZERO && d < Fixed::ZERO) {
                -Fixed::ONE
            } else {
                Fixed::ONE
            };
            let (dd, vv) = (d * sg, v * sg);
            if vv < tol() && dd.abs() < tol() {
                v = Fixed::ZERO;
                break;
            }
            let rem = dd - vv * vv / (two * a);
            let arg = vv * vv / two + a * dd;
            let t_peak = if arg > Fixed::ZERO {
                (arg.sqrt() - vv) / a
            } else {
                Fixed::ZERO
            };
            let (acc, t) = if t_peak > Fixed::ZERO && rem > tol() {
                if vv < vmax - tol() {
                    (a, ((vmax - vv) / a).min(t_peak))
                } else if vv > vmax + tol() {
                    (-a, (vv - vmax) / a)
                } else {
                    (Fixed::ZERO, rem / vv)
                }
            } else {
                (-a, (vv + tol() / two) / a)
            };
            let t = if t > Fixed::ZERO { t.min(left) } else { left };
            let (s, nv) = integrate(vv, acc, t);
            d = (dd - s) * sg;
            v = nv * sg;
            moved = moved + s * sg;
            left = left - t;
        }
        if left > Fixed::ZERO {
            moved = moved + v * left;
        }
        (moved, v)
    }

    /// Forward speed `v` (not negative) to pass a point `d` ahead at speed
    /// `ve` (positive), limit `vmax`, acceleration `a`, for `dt`. Returns
    /// the distance covered and the new speed.
    pub(super) fn pc_through(
        mut d: Fixed,
        mut v: Fixed,
        ve: Fixed,
        a: Fixed,
        vmax: Fixed,
        dt: Fixed,
    ) -> (Fixed, Fixed) {
        if a <= Fixed::ZERO {
            return (v * dt, v);
        }
        let two = Fixed::from_int(2);
        let mut moved = Fixed::ZERO;
        let mut left = dt;
        for _ in 0..MAX_SEGMENTS {
            if left <= Fixed::ZERO {
                break;
            }
            if d <= tol() {
                // Reached or passed: hold the end speed.
                let (s, nv) = vc(v, ve, a, left);
                return (moved + s, nv);
            }
            let brake = if v > ve {
                (v * v - ve * ve) / (two * a)
            } else {
                Fixed::ZERO
            };
            let rem = d - brake;
            let (acc, t) = if rem > tol() {
                if v < vmax - tol() {
                    let peak2 = (v * v + ve * ve) / two + a * d;
                    (a, ((vmax - v) / a).min((peak2.sqrt() - v) / a))
                } else if v > vmax + tol() {
                    (-a, (v - vmax) / a)
                } else {
                    (Fixed::ZERO, rem / v)
                }
            } else if v > ve + tol() {
                (-a, (v - ve) / a)
            } else {
                (Fixed::ZERO, left)
            };
            let t = if t > Fixed::ZERO { t.min(left) } else { left };
            let (s, nv) = integrate(v, acc, t);
            d = d - s;
            v = nv.max(Fixed::ZERO);
            moved = moved + s;
            left = left - t;
        }
        if left > Fixed::ZERO {
            moved = moved + v * left;
        }
        (moved, v)
    }

    /// A unit's rate limits this tick.
    pub(super) struct Limits {
        pub(super) accel: Fixed,
        /// The acceleration when the speed asked for is zero: `accel`, or `backwardAccel` times
        /// it under `brake_accel` (the loader keeps the key only there; zero stays zero).
        pub(super) brake: Fixed,
        pub(super) omega: Fixed,
        pub(super) alpha: Fixed,
        /// The turn rate limit at impulse speed (sets the turning circle).
        pub(super) omega_full: Fixed,
        /// The pitch rate limit and acceleration ([`attitude`]), zero without a pitch servo.
        pub(super) pitch: (Fixed, Fixed),
    }

    /// The limits at the unit's speed, or at `turn_speed` for the turn ([`Leg::turn_speed`]); `impulse`
    /// is the unit's own impulse speed where `max_speed` is capped ([`Leg::impulse`]).
    /// The turn limits are scaled by `f + (1 - f) max(1, s)`, `s` the speed over the unit's own impulse
    /// speed and `f` the at-rest fraction: no change at or below impulse speed (read from the
    /// executable, static). A held craft (a script's speed 0) has no share to take and turns
    /// at its impulse limits.
    pub(super) fn limits(u: &Unit, turn_speed: Option<Fixed>, impulse: Option<Fixed>) -> Limits {
        let st = u.stats;
        let k = st.combat_speed;
        let speed = turn_speed.unwrap_or(u.speed);
        let impulse = impulse.unwrap_or(st.max_speed);
        let s = if impulse > crate::speed_override::HELD_SPEED {
            (speed / impulse).max(Fixed::ONE)
        } else {
            Fixed::ONE
        };
        let omega_full = turn_scale() * k * st.turn_omega;
        let scale = |f: Fixed| f + (Fixed::ONE - f) * s;
        let accel = accel_scale() * k * st.forward_accel;
        // The pitch limits scale as the turn limits do, with the pitch keys (read from the
        // executable, static).
        let pitch = attitude::params(u).and_then(|a| a.pitch).map_or((Fixed::ZERO, Fixed::ZERO), |p| {
            let full = turn_scale() * k * p.omega;
            (full * scale(p.omega_at_rest), p.alpha * full * scale(p.alpha_at_rest))
        });
        Limits {
            accel,
            brake: st.backward_accel.map_or(accel, |f| accel * f),
            omega: omega_full * scale(st.turn_at_rest),
            alpha: st.turn_alpha * omega_full * scale(st.turn_alpha_at_rest),
            omega_full,
            pitch,
        }
    }

    /// The speed a unit asks for to keep pace with a chase point moving at `chase_speed` along
    /// the unit direction `to`, seen from the nose `h`. Stock: the chase velocity along the
    /// nose, `chase_speed (h . to)`, floored at zero. Under `brake_accel` (the Fleet Operations
    /// hooks replace the routine): the length of the component-wise product of nose and chase
    /// velocity, `chase_speed sqrt((h.x to.x)^2 + (h.z to.z)^2)`, never negative and not zero
    /// while the chase point moves off both axes of the nose (read from the hook, static).
    pub(super) fn requested_speed(brake_accel: bool, h: (Fixed, Fixed), to: (Fixed, Fixed), chase_speed: Fixed) -> Fixed {
        requested_speed_3d(brake_accel, [h.0, Fixed::ZERO, h.1], [to.0, Fixed::ZERO, to.1], chase_speed)
    }

    /// [`requested_speed`] with a pitched nose `n` and a chase direction `to` that climbs:
    /// the height terms join the projection and the hooks' component-wise product as the other
    /// two axes do (read from the executable and the hooks, static).
    pub(super) fn requested_speed_3d(brake_accel: bool, n: [Fixed; 3], to: [Fixed; 3], chase_speed: Fixed) -> Fixed {
        if brake_accel {
            let [x, y, z] = [n[0] * to[0], n[1] * to[1], n[2] * to[2]];
            chase_speed * (x * x + y * y + z * z).sqrt()
        } else {
            (chase_speed * (n[0] * to[0] + n[1] * to[1] + n[2] * to[2])).max(Fixed::ZERO)
        }
    }

    /// Turn by `dyaw`, then move `ds` along the nose the tick started with (as the game does):
    /// pitched by `pitch` for a craft with a pitch servo, level otherwise. Sets the bank.
    fn apply(u: &mut Unit, dyaw: Fixed, ds: Fixed, pitch: Fixed) {
        let h = u.heading;
        let (level, climb) = if attitude::pitches(u) { attitude::cos_sin(pitch) } else { (Fixed::ONE, Fixed::ZERO) };
        let flat = ds * level;
        u.pos.x = u.pos.x + h.0 * flat;
        u.pos.z = u.pos.z + h.1 * flat;
        u.pos.y = u.pos.y + ds * climb;
        if dyaw != Fixed::ZERO {
            u.heading = rotate_by(h, dyaw);
        }
        attitude::bank(u, dyaw);
    }

    /// The pitch `u` starts the tick with.
    pub(super) fn pitch_of(u: &Unit) -> Fixed {
        u.attitude.map_or(Fixed::ZERO, |a| a.pitch)
    }

    /// Brake to rest while turning by `err` radians and pitching toward `pitch_goal` (radians,
    /// nose up) to face a target.
    pub(super) fn face(u: &mut Unit, err: Fixed, pitch_goal: Fixed, dt: Fixed) {
        let lim = limits(u, None, None);
        let (ds, v) = vc(u.speed, Fixed::ZERO, lim.brake, dt);
        let (dyaw, w) = pc(err, u.omega, lim.alpha, lim.omega, dt);
        u.speed = v.max(Fixed::ZERO);
        u.omega = w;
        let pitch = pitch_of(u);
        attitude::servo(u, Some(pitch_goal), lim.pitch.0, lim.pitch.1);
        apply(u, dyaw, ds, pitch);
    }

    /// No target: brake to rest and stop turning, at the turn acceleration.
    fn halt(u: &mut Unit, lim: &Limits, dt: Fixed) {
        let (ds, v) = vc(u.speed, Fixed::ZERO, lim.brake, dt);
        let (dyaw, w) = vc(u.omega, Fixed::ZERO, lim.alpha, dt);
        u.speed = v.max(Fixed::ZERO);
        u.omega = w;
        let pitch = pitch_of(u);
        attitude::servo(u, None, lim.pitch.0, lim.pitch.1);
        apply(u, dyaw, ds, pitch);
    }

    pub(super) fn step(u: &mut Unit, leg: Leg) {
        let dt = dt();
        let st = u.stats;
        let lim = limits(u, leg.turn_speed, leg.impulse);
        let Some(target) = u.target else {
            halt(u, &lim, dt);
            return;
        };
        // How far ahead the chase point runs: `pathLeadDistance`, or the bounding radius and ten
        // units where that is more, as for passing a waypoint (read from the executable, static).
        let pass = st.path_lead.max(arrive_distance()).max(leg.waypoint);
        // STA64's own: never inside the turning circle. A craft at rest neither turns to such a point
        // beside it nor moves, and would stand under its order, however far its goal. Before a goal
        // that is itself nearer than the circle is wide it still stands, as in the original.
        let lead = if lim.omega_full > Fixed::ZERO {
            pass.max(st.max_speed / lim.omega_full * Fixed::from_int(2) + Fixed::ONE)
        } else {
            pass
        };
        let near = st.too_close_to_turn.max(arrive_distance());
        let final_point = leg.queued.last().copied().unwrap_or(target);

        // Within the waypoint radius of a waypoint with legs behind it, aim
        // at the next leg; the course hands it over at the end of the tick.
        let pos = u.pos;
        let to = |p: Vec3| {
            let (dx, dy, dz) = (p.x - pos.x, p.y - pos.y, p.z - pos.z);
            (dx, dy, dz, (dx * dx + dy * dy + dz * dz).sqrt())
        };
        let (aim, last_leg) = match leg.queued.first() {
            Some(&next) if to(target).3 < pass => {
                u.target = None;
                (next, leg.queued.len() == 1)
            }
            _ => (target, leg.queued.is_empty()),
        };

        let (dx, dy, dz, _) = to(aim);
        let flat = (dx * dx + dz * dz).sqrt();
        let (fx, _, fz, to_final_3d) = to(final_point);
        let to_final = (fx * fx + fz * fz).sqrt();
        // A craft with a pitch servo arrives within `tooCloseToTurn` of its point in three
        // dimensions and stops where it is: a height still left is kept, not corrected (read
        // from the executable, static). Without a pitch servo the straight line has already
        // landed it on the height, and the plane distance decides.
        let arrive_dist = if attitude::pitches(u) { to_final_3d } else { to_final };
        if last_leg && !leg.pursue && arrive_dist < near && u.speed < arrive_share() * st.combat_speed {
            u.target = None;
            halt(u, &lim, dt);
            return;
        }
        if flat == Fixed::ZERO {
            halt(u, &lim, dt);
            climb(u, aim, dt);
            return;
        }

        // The chase point: `lead` ahead toward the aim, or the aim itself;
        // it moves at cruise speed, at rest on the last leg.
        let (tx, tz) = (dx / flat, dz / flat);
        let chase_dist = flat.min(lead);
        let (cx, cz) = (tx * chase_dist, tz * chase_dist);
        let h = u.heading;
        let cross = h.0 * tz - h.1 * tx;
        let dot = h.0 * tx + h.1 * tz;
        let chase_speed = if last_leg && !leg.pursue { Fixed::ZERO } else { st.max_speed };

        // Too close to turn: the final point is near, or the chase point
        // lies inside the full-speed turning circle on its side.
        let inside_circle = if lim.omega_full > Fixed::ZERO {
            let r = st.max_speed / lim.omega_full;
            let (nx, nz) = if cross >= Fixed::ZERO {
                (-h.1, h.0)
            } else {
                (h.1, -h.0)
            };
            let (ex, ez) = (cx - nx * r, cz - nz * r);
            ex * ex + ez * ez < r * r
        } else {
            true
        };
        let height_ok = (aim.y - u.pos.y).abs() <= st.too_close_to_turn;
        // The close test measures the final point in three dimensions for a pitched craft, as
        // its arrival does (read from the executable, static): a point within reach on the
        // plane but farther in height is still steered to.
        let near_final = if attitude::pitches(u) { to_final_3d } else { to_final };
        // A pursuit always steers at its aim: no too-close band (the missile controller's ram
        // servos its direction straight at the target every tick; read from the executables,
        // static).
        // Passing near the final point on the way to an earlier waypoint is not arriving, as under
        // the Armada I model: a craft at rest near the last point of its route still sets off.
        // (STA64's own; the original gives such an order up at once, measured on Roots.)
        let at_final = last_leg && near_final <= st.too_close_to_turn;
        let close = !leg.pursue && height_ok && (at_final || inside_circle);

        // Speed by distance along the nose, or full speed.
        // A pitched craft measures it along its pitched nose to the chase point on the line to
        // the aim (read from the executable, static), so a steep climb is not taken for arrival.
        let along = if attitude::pitches(u) {
            let (level, rise) = attitude::cos_sin(pitch_of(u));
            (h.0 * cx + h.1 * cz) * level + dy * (chase_dist / flat) * rise
        } else {
            h.0 * cx + h.1 * cz
        };
        let by_distance = close || dot > cone();
        let (ds, v) = if leg.pursue {
            // The ram asks for its impulse speed straight, an attack pattern's curve for combat
            // speed, whatever its heading: no braking rule and no slowing by distance (read from
            // the executables, static; the Fleet Operations hooks replace no part of it).
            vc(u.speed, st.max_speed, lim.accel, dt)
        } else if by_distance {
            let fcd = st.forward_control_distance;
            let mut d = along;
            if fcd > Fixed::ZERO && d.abs() < fcd {
                d = d * d.abs() / fcd;
            }
            let d = d.max(Fixed::ZERO);
            let ve = if attitude::pitches(u) && chase_speed > Fixed::ZERO {
                let (level, rise) = attitude::cos_sin(pitch_of(u));
                let span = (flat * flat + dy * dy).sqrt();
                let to = [dx / span, dy / span, dz / span];
                requested_speed_3d(st.brake_accel, [h.0 * level, rise, h.1 * level], to, chase_speed)
            } else {
                requested_speed(st.brake_accel, h, (tx, tz), chase_speed)
            };
            if ve > Fixed::ZERO {
                pc_through(d, u.speed, ve, lim.accel, st.max_speed, dt)
            } else {
                // Nothing ahead to cover: the speed asked for is zero. The whole approach runs at
                // the zero-request acceleration, which is the forward one unless `brake_accel`.
                pc(d, u.speed, lim.brake, st.max_speed, dt)
            }
        } else {
            let want = st.max_speed * (chase_dist / slow_radius()).min(Fixed::ONE);
            vc(u.speed, want, lim.accel, dt)
        };

        // Turn toward the chase point, damped near the heading; or not at all.
        let (dyaw, w) = if close {
            vc(u.omega, Fixed::ZERO, lim.alpha, dt)
        } else {
            let err = atan2(cross, dot);
            let band = st.turn_control_angle * pi() / Fixed::from_int(180);
            let mut aim_err = err;
            if band > Fixed::ZERO && err.abs() < band {
                let share = err.abs() / band;
                aim_err = aim_err * share;
                if st.turn_control_squared {
                    aim_err = aim_err * share;
                }
            }
            pc(aim_err, u.omega, lim.alpha, lim.omega, dt)
        };

        u.speed = v.max(Fixed::ZERO);
        u.omega = w;
        let pitch = pitch_of(u);
        if attitude::pitches(u) {
            // The nose turns up or down toward the chase point, which lies on the line to the
            // aim: its elevation is the aim's, levelled when above the combat ceiling aiming up
            // or below the combat floor aiming down (#2258; read from the executables, static).
            // Inside the too-close band no direction servo runs, so the pitch takes the idle rule
            // as the yaw rate runs down.
            let dy = bound_vertical_aim(u.pos.y, aim.y - u.pos.y, leg.combat_band);
            let goal = (!close).then(|| atan2(dy, flat));
            attitude::servo(u, goal, lim.pitch.0, lim.pitch.1);
        } else {
            climb_line(u, aim, ds, flat, dt);
        }
        apply(u, dyaw, ds, pitch);
    }
}

#[cfg(test)]
mod slow_turn_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod drift_tests;
#[cfg(test)]
mod attitude_tests;
#[cfg(test)]
mod warp_shape_tests;
#[cfg(test)]
pub(crate) mod a1_tests;
