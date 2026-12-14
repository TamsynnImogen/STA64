//! Asteroid field rules the original engine applies to its `asteroidfield` ODFs (render only: the
//! rocks' motion runs only while a field is on screen, so none of this touches the sim).
//!
//! The rocks move as a spring system (rule: read from the executable, static; Armada II, both
//! Fleet Operations engines and Roots; Armada I has the same routine by its energy check):
//! - every pair of rocks pulls on each other with `m_i m_j (s / d^2 - 1 / s) w^2` along the line
//!   between them, where `d` is their distance, `s` the spacing (`repelIfWithin` times
//!   `fieldRadius`) and `w` the field's `orbitingSpeed`: closer than `s` they push apart, further
//!   they pull together. Every rock weighs one.
//! - a rock starts at twice `w`, in a random direction at most about 78 degrees off square to the
//!   line from the field's centre; the field's total momentum is taken out.
//! - each step the rocks are put back about their common centre and inside `fieldRadius` less the
//!   largest rock, and their speeds are scaled so the total energy stays what it was at the start
//!   (unless it drifted by more than 2 %, when the new total is kept).
//! - each rock tumbles about its own three axes at `(0.5 r + 0.4)`, `(0.5 r + 0.2)` and
//!   `(0.5 r + 0.7)` times `rotationSpeed` rad/s (r in [0, 1]; no key: 0.2).
//!
//! Interim (STA64's own): the draws come from STA64's generator, the steps are one sim tick long
//! and only while the field is in sight, and the sense of the tumble axes is not measured.

use bevy::math::{Quat, Vec3};

/// Rocks a field makes when its ODF has no `minAsteroids` (rule: read from the executable, static).
pub const DEFAULT_MIN_ASTEROIDS: i64 = 7;

/// Rocks a field makes when its ODF has no `maxAsteroids` (rule: read from the executable, static).
pub const DEFAULT_MAX_ASTEROIDS: i64 = 10;

/// `orbitingSpeed` when the ODF has none (rule: read from the executable, static).
pub const DEFAULT_ORBITING_SPEED: f32 = 5.0;

/// `repelIfWithin` when the ODF has none (rule: read from the executable, static).
pub const DEFAULT_REPEL_IF_WITHIN: f32 = 0.5;

/// `rotationSpeed` of a field when the ODF has none (rule: read from the executable, static).
pub const DEFAULT_ROTATION_SPEED: f32 = 0.2;

/// A rock's start direction may be at most this far from square to its line from the centre,
/// as the cosine of the angle between them (rule: read from the executable, static).
const START_DIRECTION_SLACK: f32 = 0.2;

/// The relative drift of the total energy above which the engine stops holding it and keeps the
/// new total (rule: read from the executable, static).
const ENERGY_DRIFT: f32 = 0.02;

/// How many rocks a field with `odf` makes, `roll` in [0, 1): `minAsteroids` plus a uniform draw
/// over `0..=maxAsteroids - minAsteroids` (rule: read from the executable, static). A maximum below
/// the minimum gives the minimum (our choice; not measured).
pub fn asteroid_count(odf: &sta_odf::Odf, roll: f32) -> i64 {
    let lo = odf.i64("minAsteroids").unwrap_or(DEFAULT_MIN_ASTEROIDS).max(0);
    let hi = odf.i64("maxAsteroids").unwrap_or(DEFAULT_MAX_ASTEROIDS).max(lo);
    lo + (((hi - lo + 1) as f32 * roll) as i64).min(hi - lo)
}

/// The keys of a field that move its rocks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldKeys {
    /// `fieldRadius`.
    pub radius: f32,
    /// `orbitingSpeed`: the strength of the forces and the start speed, not a field spin.
    pub orbiting_speed: f32,
    /// `repelIfWithin` times `fieldRadius`: the spacing at which two rocks neither push nor pull.
    pub spacing: f32,
    /// `rotationSpeed`: the scale of each rock's tumble.
    pub rotation_speed: f32,
}

impl FieldKeys {
    /// The keys of `odf`, with `radius` the field's radius as STA64 reads it.
    pub fn of(odf: &sta_odf::Odf, radius: f32) -> Self {
        let repel = odf.f32("repelIfWithin").unwrap_or(DEFAULT_REPEL_IF_WITHIN);
        FieldKeys {
            radius,
            orbiting_speed: odf.f32("orbitingSpeed").unwrap_or(DEFAULT_ORBITING_SPEED),
            spacing: repel * radius,
            rotation_speed: odf.f32("rotationSpeed").unwrap_or(DEFAULT_ROTATION_SPEED),
        }
    }
}

/// One rock, in the field's own frame and the engine's axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rock {
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot: Quat,
    /// Tumble rates about the rock's own x, y and z axes, rad/s.
    pub rates: Vec3,
}

/// Every rock that weighs anything weighs one (rule: read from the executable, static).
const MASS: f32 = 1.0;

/// A field's rocks and what holds their motion together.
#[derive(Debug, Clone, PartialEq)]
pub struct RockField {
    pub rocks: Vec<Rock>,
    /// `orbitingSpeed`.
    w: f32,
    /// The spacing `s`.
    s: f32,
    /// The square of the radius the rocks' centres stay in: `fieldRadius` less the largest rock.
    contain2: f32,
    /// The total energy the steps hold.
    energy: f32,
}

impl RockField {
    /// Lays out rocks of `radii` (each rock's reach from its model's origin, in the order drawn)
    /// with `draw` giving numbers in [0, 1].
    ///
    /// Placement (rule: read from the executable, static): each rock at (a, b / 2, c) times the
    /// field's radius less the largest rock drawn so far, then all moved so their common centre is
    /// the field's and pulled inside the radius less the largest rock; a random orientation.
    pub fn new(keys: FieldKeys, radii: &[f32], mut draw: impl FnMut() -> f32) -> Self {
        let mut largest = 0.0f32;
        let mut rocks = Vec::with_capacity(radii.len());
        for &r in radii {
            largest = largest.max(r);
            let reach = keys.radius - largest;
            let (a, b, c) = (draw(), draw() * 0.5, draw());
            let pos = Vec3::new(reach * c, reach * b, reach * a);
            let rot = Quat::from_rotation_arc(Vec3::Z, unit_vector(&mut draw));
            rocks.push(Rock { pos, vel: Vec3::ZERO, rot, rates: Vec3::ZERO });
        }
        let reach = keys.radius - largest;
        let mut field = RockField { rocks, w: keys.orbiting_speed, s: keys.spacing, contain2: reach * reach, energy: 0.0 };
        field.recentre();
        let n = field.rocks.len();
        for rock in &mut field.rocks {
            let out = rock.pos.normalize_or_zero();
            let mut dir = unit_vector(&mut draw);
            while n > 1 && dir.dot(out).abs() > START_DIRECTION_SLACK {
                dir = unit_vector(&mut draw);
            }
            rock.vel = dir * (2.0 * field.w);
            let (x, z, y) = (draw(), draw(), draw());
            rock.rates = Vec3::new(0.5 * x + 0.4, 0.5 * y + 0.2, 0.5 * z + 0.7) * keys.rotation_speed;
        }
        if n > 0 {
            let drift = field.rocks.iter().map(|r| r.vel * MASS).sum::<Vec3>() / (n as f32 * MASS);
            for rock in &mut field.rocks {
                rock.vel -= drift;
            }
        }
        field.energy = field.kinetic() + field.potential();
        field
    }

    /// One step of `dt` seconds: the pair forces, a half-kick, drift, half-kick update, the tumble,
    /// then the energy hold (rule: read from the executable, static).
    pub fn step(&mut self, dt: f32) {
        let n = self.rocks.len();
        let mut acc = vec![Vec3::ZERO; n];
        for i in 0..n {
            for j in i + 1..n {
                let d = self.rocks[i].pos - self.rocks[j].pos;
                let len = d.length();
                if len <= f32::EPSILON {
                    continue;
                }
                let f = MASS * MASS * (self.s / (len * len) - 1.0 / self.s) * self.w * self.w;
                let push = d / len * f;
                acc[i] += push / MASS;
                acc[j] -= push / MASS;
            }
        }
        for (rock, a) in self.rocks.iter_mut().zip(acc) {
            rock.vel += a * (0.5 * dt);
            rock.pos += rock.vel * dt;
            rock.vel += a * (0.5 * dt);
            rock.rot = (rock.rot * Quat::from_scaled_axis(rock.rates * dt)).normalize();
        }
        self.recentre();
        let (kinetic, potential) = (self.kinetic(), self.potential());
        let total = kinetic + potential;
        if (total - self.energy).abs() / (total + self.energy) <= ENERGY_DRIFT {
            if self.energy - potential >= 0.0 && kinetic > 1e-4 {
                let k = ((self.energy - potential) / kinetic).sqrt();
                for rock in &mut self.rocks {
                    rock.vel *= k;
                }
            }
        } else {
            self.energy = total;
        }
    }

    /// Moves the rocks so their common centre is the field's, and pulls any rock outside the
    /// containing radius back onto it.
    fn recentre(&mut self) {
        let n = self.rocks.len();
        if n == 0 {
            return;
        }
        let centre = self.rocks.iter().map(|r| r.pos * MASS).sum::<Vec3>() / (n as f32 * MASS);
        let limit = self.contain2 - 1.0;
        for rock in &mut self.rocks {
            rock.pos -= centre;
            let d2 = rock.pos.length_squared();
            if limit > 0.0 && d2 > limit {
                rock.pos *= (limit / d2).sqrt();
            }
        }
    }

    fn kinetic(&self) -> f32 {
        self.rocks.iter().map(|r| 0.5 * MASS * r.vel.length_squared()).sum()
    }

    /// The spring energy `m_i m_j (d / s + s / d) w^2` summed over the pairs.
    fn potential(&self) -> f32 {
        let mut u = 0.0;
        for (i, a) in self.rocks.iter().enumerate() {
            for b in &self.rocks[i + 1..] {
                let d = (a.pos - b.pos).length();
                if d > f32::EPSILON {
                    u += MASS * MASS * (d / self.s + self.s / d) * self.w * self.w;
                }
            }
        }
        u
    }
}

/// A random direction: components drawn in [-1, 1] until the length is between 0.001 and 1
/// (rule: read from the executable, static).
fn unit_vector(draw: &mut impl FnMut() -> f32) -> Vec3 {
    loop {
        let v = Vec3::new(draw() * 2.0 - 1.0, draw() * 2.0 - 1.0, draw() * 2.0 - 1.0);
        let l2 = v.length_squared();
        if (0.001..=1.0).contains(&l2) {
            return v / l2.sqrt();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn odf(text: &str) -> sta_odf::Odf {
        sta_odf::resolve("field.odf", &mut |_| Some(text.to_owned())).unwrap()
    }

    fn draws(seed: u64) -> impl FnMut() -> f32 {
        let mut s = seed;
        move || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((s >> 40) as f32) / ((1u64 << 24) as f32)
        }
    }

    fn field(keys: FieldKeys, n: usize) -> RockField {
        RockField::new(keys, &vec![5.0; n], draws(7))
    }

    fn keys(text: &str) -> FieldKeys {
        FieldKeys::of(&odf(text), 100.0)
    }

    #[test]
    fn counts_default_to_the_engine_range() {
        let f = odf("classLabel = \"asteroidfield\"\n");
        assert_eq!(asteroid_count(&f, 0.0), DEFAULT_MIN_ASTEROIDS);
        assert_eq!(asteroid_count(&f, 0.999_999), DEFAULT_MAX_ASTEROIDS);
        for i in 0..100 {
            let n = asteroid_count(&f, i as f32 / 100.0);
            assert!((DEFAULT_MIN_ASTEROIDS..=DEFAULT_MAX_ASTEROIDS).contains(&n), "{n}");
        }
    }

    #[test]
    fn counts_follow_the_odf_keys() {
        let f = odf("minAsteroids = 2\nmaxAsteroids = 4\n");
        assert_eq!(asteroid_count(&f, 0.0), 2);
        assert_eq!(asteroid_count(&f, 0.999_999), 4);
        let g = odf("minAsteroids = 5\nmaxAsteroids = 1\n");
        assert_eq!(asteroid_count(&g, 0.5), 5);
    }

    #[test]
    fn keys_default_to_the_engine_values() {
        let k = keys("classLabel = \"asteroidfield\"\n");
        assert_eq!(k, FieldKeys { radius: 100.0, orbiting_speed: 5.0, spacing: 50.0, rotation_speed: 0.2 });
        let k = keys("orbitingSpeed = 3\nrepelIfWithin = 0.25\nrotationSpeed = 1\n");
        assert_eq!(k, FieldKeys { radius: 100.0, orbiting_speed: 3.0, spacing: 25.0, rotation_speed: 1.0 });
    }

    /// Each rock starts at twice `orbitingSpeed` before the field's drift is taken out, roughly
    /// square to its line from the centre, and the field as a whole does not drift.
    #[test]
    fn rocks_start_at_twice_the_orbiting_speed_without_drift() {
        let f = field(keys("orbitingSpeed = 3\n"), 8);
        let momentum: Vec3 = f.rocks.iter().map(|r| r.vel).sum();
        assert!(momentum.length() < 1e-3, "{momentum}");
        let mean = f.rocks.iter().map(|r| r.vel.length()).sum::<f32>() / 8.0;
        assert!((3.0..=6.5).contains(&mean), "{mean}");
        let centre: Vec3 = f.rocks.iter().map(|r| r.pos).sum::<Vec3>() / 8.0;
        assert!(centre.length() < 1e-3, "{centre}");
    }

    /// The speed scales with `orbitingSpeed`; a field with it at zero stands still.
    #[test]
    fn orbiting_speed_sets_how_fast_the_rocks_move() {
        let slow = field(keys("orbitingSpeed = 1\n"), 6);
        let fast = field(keys("orbitingSpeed = 4\n"), 6);
        for (a, b) in slow.rocks.iter().zip(&fast.rocks) {
            assert!((b.vel - a.vel * 4.0).length() < 1e-3);
        }
        let mut still = field(keys("orbitingSpeed = 0\n"), 6);
        let before = still.rocks.iter().map(|r| r.pos).collect::<Vec<_>>();
        for _ in 0..100 {
            still.step(1.0 / 30.0);
        }
        for (r, p) in still.rocks.iter().zip(before) {
            assert!((r.pos - p).length() < 1e-3);
        }
    }

    /// Two rocks closer than the spacing push apart; further apart they pull together.
    #[test]
    fn a_pair_pushes_inside_the_spacing_and_pulls_outside_it() {
        let k = keys("orbitingSpeed = 2\n");
        let pair = |gap: f32| {
            let rock = |x| Rock { pos: Vec3::new(x, 0.0, 0.0), vel: Vec3::ZERO, rot: Quat::IDENTITY, rates: Vec3::ZERO };
            let mut f = RockField { rocks: vec![rock(-gap / 2.0), rock(gap / 2.0)], w: k.orbiting_speed, s: k.spacing, contain2: 1e6, energy: 0.0 };
            f.energy = f.kinetic() + f.potential();
            f.step(0.1);
            f.rocks[1].pos.x - f.rocks[0].pos.x
        };
        assert!(pair(20.0) > 20.0, "inside the spacing they part");
        assert!(pair(80.0) < 80.0, "outside it they close");
        assert!((pair(50.0) - 50.0).abs() < 1e-4, "at it they rest");
    }

    /// The energy hold keeps the total where it started, and no rock leaves the field.
    #[test]
    fn the_energy_holds_and_the_rocks_stay_in_the_field() {
        let mut f = field(keys("orbitingSpeed = 5\n"), 10);
        let start = f.energy;
        for _ in 0..3000 {
            f.step(1.0 / 30.0);
        }
        let total = f.kinetic() + f.potential();
        assert!((total - start).abs() / start < 0.05, "{start} {total}");
        let limit = (100.0f32 - 5.0).powi(2);
        assert!(f.rocks.iter().all(|r| r.pos.length_squared() <= limit), "rocks stay inside");
        assert!(f.rocks.iter().any(|r| r.vel.length() > 0.5), "they keep moving");
    }

    /// Each rock tumbles at its three axis rates, scaled by `rotationSpeed`.
    #[test]
    fn rotation_speed_scales_the_tumble() {
        let f = field(keys("rotationSpeed = 2\n"), 5);
        for r in &f.rocks {
            assert!((0.8..=1.8).contains(&r.rates.x), "{}", r.rates);
            assert!((0.4..=1.4).contains(&r.rates.y), "{}", r.rates);
            assert!((1.4..=2.4).contains(&r.rates.z), "{}", r.rates);
        }
        assert!(field(keys("rotationSpeed = 0\n"), 5).rocks.iter().all(|r| r.rates == Vec3::ZERO));
    }

    /// Rocks are laid out within the field's radius less the largest rock, flattened in height.
    #[test]
    fn rocks_lie_inside_the_radius_less_the_largest_rock() {
        let f = RockField::new(keys(""), &[5.0, 20.0, 5.0, 5.0, 5.0], draws(3));
        for r in &f.rocks {
            assert!(r.pos.length() <= 80.0 + 1e-3, "{}", r.pos);
        }
        assert!(f.rocks.iter().map(|r| r.pos.y.abs()).fold(0.0, f32::max) <= 50.0);
    }
}
