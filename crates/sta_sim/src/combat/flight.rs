//! The flight of a torpedo under `ordnance_flight` (issue #1068, stock Armada II).
//!
//! A shot of a torpedo class ([`sta_content::weapon::TORPEDO_CLASSES`], in the Armada II family the
//! engine's plain [`sta_content::weapon::MISSILE_CLASS`], and under the Fleet Operations profiles the
//! hooks' [`sta_content::weapon::UNI_TORPEDO_CLASS`], which run the same stock missile routine: read
//! from the executable and the hooks, static) whose ordnance names a `lifeSpan` is flown
//! as the original flies it, instead of homing on its target's current position every tick:
//!
//! - It has a life, `lifeSpan`, counted from the tick it was fired. On the tick the life has
//!   run out it vanishes with no effect and no hit event (measured, repeated; the exact tick
//!   of the boundary is INTERIM).
//! - While its `seekTime` runs it flies straight ahead along its heading at `shotSpeed` and
//!   turns toward its target at most `omegaTurn` radians per second (read from the
//!   executable, static; the capped turn is measured once per geometry, as a flight time).
//!   Afterwards it points at its target every tick, with no turn limit (read from the
//!   executable, static).
//! - It steers only while its target is within [`SEEK_RANGE_FACTOR`] times the weapon's range;
//!   beyond that it flies straight on (read from the executable, static).
//! - It hits when the remaining distance is under one step (read from the executable,
//!   static). A target that cloaks is kept and hit (measured, once, with a control); one that
//!   starts to die is still followed and hit (read from the executable, static). A target that
//!   is gone, or phased, is lost: the shot flies straight on until its life ends and hits
//!   nothing (read from the executable, static).
//!
//! The stock missile routine flies in three dimensions, makes no contact until the
//! seek phase ends, and can strike the model-derived shield surface on approach.
//! Entering a hiding nebula can break the lock. Ordinary cloak preserves it.
//! Missing life is effectively unlimited in the originals.
//! Launch uses the resolved muzzle and the target's lateral velocity. Homing
//! uses the target's model origin, or in the Armada II family the aim node the
//! shot chose when it was made (`casualty::aim_node`). Pulse, plasma cannon and chain pulsar
//! use other ordnance routines.
//!
//! The heading and the end tick are the shot's own state ([`Flight`]); the seek phase's end and
//! the turn rate come from the weapon's data keys and are not stored.

use serde::{Deserialize, Serialize};
use sta_content::{ContentDb, Features, Profile, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, TICK_HZ, Vec3};

use super::weapons::{BEAM_BREAK_RANGE_FACTOR, Shot, flat};
use super::ordnance_motion::{difference, direction, dot, length, shield_entry, steer, travel};
use crate::world::{Entities, Entity};

/// A torpedo steers only while its target is within this many times the weapon's range: the
/// constant that cuts a beam (read from the executable, static; the same constant).
pub const SEEK_RANGE_FACTOR: i32 = BEAM_BREAK_RANGE_FACTOR;

/// `seekTime` of an ordnance that does not set it, seconds: no launch phase (read from the
/// executable, static).
pub const DEFAULT_SEEK_TIME: Fixed = Fixed::ZERO;

/// `omegaTurn` of an ordnance that does not set it, radians per second (read from the
/// executable, static).
pub const DEFAULT_OMEGA_TURN: Fixed = Fixed::ONE;

// The native default is beyond the fixed-point range and effectively
// unlimited in a match. A finite tick count still preserves the launch time.
const DEFAULT_STOCK_LIFE: Fixed = Fixed::from_int(1_000_000_000);

/// How far the squared length of a loaded heading may be from one (a loaded flight is refused beyond it): a
/// quarter-thousandth, far above what the fixed-point steps leave and far below what would change a step.
pub const HEADING_TOLERANCE: Fixed = Fixed::from_bits(1 << 22);

/// What a flown shot carries beyond a straight one: its heading and the tick its life ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Flight {
    /// X and Z components of the unit vector.
    pub(super) heading: (Fixed, Fixed),
    /// Serialized separately so older snapshots retain their horizontal flights.
    #[serde(skip)]
    pub(super) heading_y: Fixed,
    /// The tick the shot vanishes: the fire tick plus its life in ticks.
    pub(super) ends: u64,
}

/// What a shot's tick came to.
pub(super) enum Fate {
    Flying,
    Hit(Vec3),
    Gone,
}

/// Whether a flight loaded at `tick` (the next tick to compute) can be one a live game made for a shot of life
/// `life`: it ends no earlier than now and no later than a life from now, and its heading is a direction.
pub(super) fn plausible(f: &Flight, tick: u64, life: u64) -> bool {
    if [f.heading.0, f.heading.1, f.heading_y].into_iter()
        .any(|v| v < -Fixed::ONE - HEADING_TOLERANCE || v > Fixed::ONE + HEADING_TOLERANCE)
    {
        return false;
    }
    let len2 = f.heading.0 * f.heading.0 + f.heading.1 * f.heading.1 + f.heading_y * f.heading_y;
    f.ends >= tick && f.ends <= tick.saturating_add(life) && (len2 - Fixed::ONE).abs() <= HEADING_TOLERANCE
}

/// Whether a shot of `w` flies by its own flight under `features` (the drawing asks, to read the view's shot rows).
pub fn flies(profile: Profile, features: &Features, w: &WeaponDef) -> bool {
    life_ticks(profile, features, w).is_some()
}

/// Profiles whose engine flies a torpedo by the stock missile routine: both games and the FO
/// engines, which keep it unpatched (read from the executable and the hook, static). They take
/// the stock default life, the 3D launch and flight, and drop a target that turns hidden.
pub(super) fn stock(profile: Profile) -> bool {
    match profile {
        // Read from the executables and the hooks, static.
        Profile::Sta1Classic | Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => true,
        // Ours.
        Profile::Native => false,
    }
}

/// The shot's life in ticks. Other profiles keep the authored positive-life rule.
pub(super) fn life_ticks(profile: Profile, features: &Features, w: &WeaponDef) -> Option<u64> {
    if !features.ordnance_flight || w.kind != WeaponKind::Projectile || !sta_content::weapon::flies_as_torpedo(profile, &w.class.0) {
        return None;
    }
    let life = if stock(profile) {
        w.base.life_span.unwrap_or(DEFAULT_STOCK_LIFE)
    } else {
        w.base.life_span.filter(|l| *l > Fixed::ZERO)?
    };
    Some(ticks(life).max(1))
}

/// Seconds as ticks, rounded to the nearest, as the data's other times are.
fn ticks(seconds: Fixed) -> u64 {
    let t = i128::from(seconds.to_bits()) * i128::from(TICK_HZ) + (1 << 31);
    (t >> 32).max(0) as u64
}

/// Where a shot from `mount` of `shooter` starts and how it flies. `node`: the node it leaves
/// from (`fire_node`, the Armada II family), which is its start in every case.
#[allow(clippy::too_many_arguments)]
pub(super) fn launch(
    db: &ContentDb, w: &WeaponDef, shooter: &Entity, mount: usize, target: &Entity, tick: u64,
    native_muzzle: Option<(Vec3, bool)>, node: super::fire_node::Muzzle,
) -> (Vec3, Option<Flight>) {
    let from_node = matches!(node, super::fire_node::Muzzle::Node { .. });
    let origin = if from_node { node.at(shooter) } else { native_muzzle.map_or(shooter.pos, |(at, _)| at) };
    let Some(life) = life_ticks(db.profile(), db.weapon_features(w), w) else {
        return (origin, None);
    };
    let (at, heading) = if from_node {
        (origin, lead(origin, target, w.shot_speed))
    } else if stock(db.profile()) {
        let offset = db.unit(shooter.def).and_then(|d| {
            let i = d.torpedo_origins.binary_search_by_key(&mount, |(i, _)| *i).ok()?;
            Some(crate::kinematics::attitude::body_offset(shooter, d.torpedo_origins[i].1))
        }).unwrap_or(Vec3::ZERO);
        let at = Vec3 { x: shooter.pos.x + offset.x, y: shooter.pos.y + offset.y, z: shooter.pos.z + offset.z };
        (at, lead(at, target, w.shot_speed))
    } else if native_muzzle.is_some_and(|(_, articulated)| articulated) {
        (origin, lead(origin, target, w.shot_speed))
    } else {
        (origin, Vec3 { x: shooter.heading.0, y: Fixed::ZERO, z: shooter.heading.1 })
    };
    let flight = Flight { heading: (heading.x, heading.z), heading_y: heading.y, ends: tick.saturating_add(life) };
    (at, Some(flight))
}

/// The flight a shot loaded from a snapshot that had none gets: its heading toward its target
/// (the shooter's heading at the shot's launch is not known), and a life counted from `tick`.
pub(super) fn adopt(profile: Profile, features: &Features, w: &WeaponDef, from: Vec3, target: Option<&Entity>, tick: u64) -> Option<Flight> {
    let toward = target.map(|t| flat(from, t.pos).0).filter(|d| *d != (Fixed::ZERO, Fixed::ZERO));
    let life = life_ticks(profile, features, w)?;
    Some(Flight {
        heading: toward.unwrap_or((Fixed::ZERO, Fixed::ONE)), heading_y: Fixed::ZERO, ends: tick.saturating_add(life),
    })
}

/// Cannon aim corrects for the component of target velocity across its line of sight.
fn lead(at: Vec3, target: &Entity, speed: Fixed) -> Vec3 {
    lead_to(at, target.pos, target, speed)
}

/// The engine's lead for a shot at `at` flying at `speed` toward `goal` on `target`: the course to `goal` turned by the
/// part of the target's velocity across it (read from the executable, static; the torpedo launch and the micro drain's
/// every-tick aim share the routine).
pub(crate) fn lead_to(at: Vec3, goal: Vec3, target: &Entity, speed: Fixed) -> Vec3 {
    let difference_to_target = difference(goal, at);
    let distance = length(difference_to_target);
    let epsilon = Fixed::from_f64(0.001);
    if distance < epsilon {
        return Vec3 { x: Fixed::ONE, y: Fixed::ZERO, z: Fixed::ZERO };
    }
    let course = direction(difference_to_target, distance);
    if speed < epsilon || target.speed == Fixed::ZERO {
        return course;
    }
    let velocity = travel(Vec3 { x: target.heading.0, y: Fixed::ZERO, z: target.heading.1 }, target.speed);
    let across = difference(velocity, travel(course, dot(course, velocity)));
    let across_speed = length(across);
    if across_speed >= speed * Fixed::from_f64(0.994987437) {
        let guess = Vec3 {
            x: difference_to_target.x + velocity.x,
            y: difference_to_target.y + velocity.y,
            z: difference_to_target.z + velocity.z,
        };
        let length = length(guess);
        return if length > Fixed::ZERO { direction(guess, length) } else { course };
    }
    let side = direction(across, speed);
    let along = travel(course, (Fixed::ONE - dot(side, side)).max(Fixed::ZERO).sqrt());
    let aim = Vec3 { x: along.x + side.x, y: along.y + side.y, z: along.z + side.z };
    direction(aim, length(aim))
}

/// One tick of a flown shot at tick `tick`: it turns, moves, and hits or is gone. `target` is the
/// shot's target when it is a valid one (alive, not phased).
/// `aim`: where on the target the shot flies to, as an offset from its centre in world axes
/// (zero: the centre; see `Shot::aim_offset`).
pub(super) fn fly(db: &ContentDb, tick: u64, s: &mut Shot, target: Option<&Entity>, aim: Vec3) -> Fate {
    let Some(mut f) = s.flight else { return Fate::Gone };
    let Some(w) = db.weapon(s.weapon) else { return Fate::Gone };
    let Some(life) = life_ticks(db.profile(), db.weapon_features(w), w) else { return Fate::Gone };
    if tick >= f.ends {
        return Fate::Gone;
    }
    let age = tick.saturating_sub(f.ends.saturating_sub(life));
    let seek_ticks = ticks(w.base.seek_time.unwrap_or(DEFAULT_SEEK_TIME));
    if stock(db.profile()) {
        return fly_stock(db, s, f, w, target, aim, age < seek_ticks);
    }
    let goal = target.map(|t| plus(t.pos, aim));
    let (dir, d) = goal.map_or(((Fixed::ZERO, Fixed::ZERO), Fixed::ZERO), |goal| flat(s.pos, goal));
    if let Some(goal) = goal.filter(|_| d <= s.step) {
        return Fate::Hit(goal);
    }
    let in_reach = d <= w.range * Fixed::from_int(SEEK_RANGE_FACTOR);
    if target.is_some() && in_reach {
        f.heading = if age <= seek_ticks {
            let omega = w.base.omega_turn.unwrap_or(DEFAULT_OMEGA_TURN);
            turn(f.heading, dir, omega / Fixed::from_int(TICK_HZ as i32))
        } else {
            dir
        };
    }
    s.pos.x = s.pos.x + f.heading.0 * s.step;
    s.pos.z = s.pos.z + f.heading.1 * s.step;
    s.flight = Some(f);
    Fate::Flying
}

fn plus(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z }
}

fn fly_stock(db: &ContentDb, s: &mut Shot, mut flight: Flight, weapon: &WeaponDef, target: Option<&Entity>, aim: Vec3, seeking: bool) -> Fate {
    let mut heading = Vec3 { x: flight.heading.0, y: flight.heading_y, z: flight.heading.1 };
    if let Some(t) = target {
        let goal = plus(t.pos, aim);
        let offset = difference(goal, s.pos);
        let distance = length(offset);
        if distance <= weapon.range * Fixed::from_int(SEEK_RANGE_FACTOR) {
            let aim = if distance > Fixed::ZERO { direction(offset, distance) } else { heading };
            if seeking {
                let alignment = dot(heading, aim).clamp(-Fixed::ONE, Fixed::ONE);
                let tangent = (Fixed::ONE - alignment * alignment).sqrt();
                let limit = weapon.base.omega_turn.unwrap_or(DEFAULT_OMEGA_TURN) / Fixed::from_int(TICK_HZ as i32);
                heading = steer(heading, aim, limit.clamp(Fixed::ZERO, tangent));
            } else {
                heading = aim;
                let shields_up = match db.profile() {
                    // Its one health pool stands in for the shields; that the shot asks for it is not established.
                    Profile::Sta1Classic => t.hull[0] > crate::combat::casualty::A1_HEALTH_ZERO,
                    // Not established for the shot either.
                    Profile::Sta2Classic | Profile::Fo3 | Profile::FleetOps4 | Profile::Fo4 => t.shields.now[0] > Fixed::ZERO,
                    // Not reached: no torpedo of Native flies here (`stock`).
                    Profile::Native => t.shields.now[0] > Fixed::ZERO,
                };
                if shields_up && weapon.base.ignore_shield != Some(true)
                    && let Some(shape) = super::ordnance_motion::shield_hit_shape(db, t.def)
                    && let Some(impact) = shield_entry(s.pos, travel(heading, s.step), t, shape)
                {
                    return Fate::Hit(impact);
                }
                if distance < s.step {
                    return Fate::Hit(goal);
                }
            }
        }
    }
    let shift = travel(heading, s.step);
    s.pos = Vec3 { x: s.pos.x + shift.x, y: s.pos.y + shift.y, z: s.pos.z + shift.z };
    flight.heading = (heading.x, heading.z);
    flight.heading_y = heading.y;
    s.flight = Some(flight);
    Fate::Flying
}

/// `heading` turned toward `dir` by at most `max` radians.
fn turn(heading: (Fixed, Fixed), dir: (Fixed, Fixed), max: Fixed) -> (Fixed, Fixed) {
    let cross = heading.0 * dir.1 - heading.1 * dir.0;
    let dot = heading.0 * dir.0 + heading.1 * dir.1;
    let angle = crate::kinematics::atan2(cross, dot);
    if angle.abs() <= max {
        dir
    } else {
        crate::kinematics::rotate_by(heading, if angle < Fixed::ZERO { -max } else { max })
    }
}

/// The target of a shot as the flight sees it: present, including a dying
/// craft, with phase cloak and a unit ordnance passes through
/// ([`crate::specials::Specials::passes_ordnance`]) excluded. The weapons step handles nebula cover.
pub(crate) fn valid<'a>(units: &'a Entities, specials: &crate::specials::Specials, db: &ContentDb, id: EntityId) -> Option<&'a Entity> {
    units.get(id).filter(|u| u.hull[1] > Fixed::ZERO && !specials.phased(db, u) && !specials.passes_ordnance(u.id))
}
