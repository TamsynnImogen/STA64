//! The light a nebula sheds on the hulls around it, in the Stock look (#1785).
//!
//! Rule (read from the executable, static; Armada II, with the same routines in Fleet Operations and
//! Roots; Armada I has the same light, pulse and lighting arithmetic, its registration was not traced):
//!
//! - Every nebula (`classLabel = nebula_obj`) carries one point light at its centre. Its colour is
//!   `red_glow`, `green_glow`, `blue_glow` (absent: [`DEFAULT_GLOW`] each) plus `sin(divisor x phase)`
//!   times `red_glow_range`, `green_glow_range`, `blue_glow_range` (absent: 0), each channel floored at 0.
//! - The phase is the one the nebula's puffs tumble by: it starts at 0, and each game cycle in which the
//!   nebula was drawn it grows by `min_speed_change + speed_change_range x K x |sin(divisor x phase)|`,
//!   `divisor` being `speed_change_period_divisor` and `K` one draw per nebula in
//!   [`K_BASE`, `K_BASE + K_SPREAD`). The light is set up after the step, from the new phase. A nebula out
//!   of view keeps its phase and sheds no light.
//! - The light lights a hull surface at distance `d` with `material diffuse x colour x N.L x f`, added
//!   to the directional lights' sum: `f` is 1 up to `glow_falloff_start` (absent: [`DEFAULT_FALLOFF_START`])
//!   and falls linearly to 0 over the next `glow_falloff_range` (absent: [`DEFAULT_FALLOFF_RANGE`]); past
//!   their sum the light does nothing. A lighting material of model 2 takes that; one of model 1 takes it
//!   divided by `d` once more (the engine's per-light routine for that model scales the light vector by
//!   `1/d^2` where the other one normalises it: bug-compatible); one of model 0 takes no light.
//! - The light is used only while its reach (a sphere of radius start + range) is in view.
//!
//! STA64's own choices (INTERIM, see the TODO file): the original steps the phase once per game cycle, which in a
//! single-player game is once per drawn frame; STA64 steps it [`CYCLES_PER_SECOND`] times per second of
//! game time, so the pulse does not run faster on a faster screen (the original's rate on a given
//! machine is not measured). The shader lights each pixel where the engine lit each vertex. At most
//! [`MAX_LIGHTS`] nebula lights (the nearest to the camera) light the hulls at once; the original has no
//! such limit. `K` is drawn from the map object's id, not from the engine's random sequence. The
//! puffs' tumble itself is not drawn yet.
//!
//! The Refit look keeps its own nebula light (a Bevy point light calibrated by Refit, `map/mod.rs`);
//! under the Stock look that light is switched off and this one is used.
//!
//! Data keys read: `red_glow`, `green_glow`, `blue_glow`, `red_glow_range`, `green_glow_range`,
//! `blue_glow_range`, `glow_falloff_start`, `glow_falloff_range`, `min_speed_change`,
//! `speed_change_period_divisor`, `speed_change_range`.

use bevy::camera::primitives::{Frustum, Sphere};
use bevy::math::Vec3A;
use bevy::prelude::*;

/// Each colour channel of a nebula whose definition does not set it (read from the executable, static).
pub const DEFAULT_GLOW: f32 = 0.5;
/// `glow_falloff_start` when absent (read from the executable, static).
pub const DEFAULT_FALLOFF_START: f32 = 140.0;
/// `glow_falloff_range` when absent (read from the executable, static).
pub const DEFAULT_FALLOFF_RANGE: f32 = 10.0;
/// `min_speed_change` when absent (read from the executable, static).
pub const DEFAULT_MIN_STEP: f32 = 0.002_52;
/// `speed_change_period_divisor` when absent (read from the executable, static).
pub const DEFAULT_DIVISOR: f32 = 0.319;
/// `speed_change_range` when absent (read from the executable, static).
pub const DEFAULT_STEP_RANGE: f32 = 0.619;
/// The smallest per-nebula step factor `K` (read from the executable, static).
pub const K_BASE: f32 = 1.282;
/// The spread of `K` above [`K_BASE`] (read from the executable, static).
pub const K_SPREAD: f32 = 0.015;
/// Game cycles per second of game time at which STA64 steps the phase. INTERIM: not measured, see the module.
pub const CYCLES_PER_SECOND: f64 = 60.0;
/// Most cycles one frame catches up; a longer stall is dropped (STA64's).
const MAX_CYCLES_PER_FRAME: i64 = 30;
/// Nebula lights the hull shader takes at once (STA64's limit, INTERIM, see the module).
pub const MAX_LIGHTS: usize = 8;

/// One nebula's light: its keys and its phase.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct NebulaGlow {
    pub glow: Vec3,
    pub glow_range: Vec3,
    pub falloff_start: f32,
    pub falloff_range: f32,
    pub min_step: f32,
    pub divisor: f32,
    pub step_range: f32,
    /// This nebula's step factor `K`.
    pub k: f32,
    /// The nebula's own radius: the light is used only while the nebula is in view.
    pub radius: f32,
    /// The tumble phase (radians before the divisor).
    pub phase: f64,
    /// The last game cycle seen, if any.
    cycle: Option<i64>,
}

impl NebulaGlow {
    /// The light of a nebula whose definition answers `key`, with `draw` in [0, 1) for its `K`.
    pub fn from_keys(key: impl Fn(&str) -> Option<f32>, draw: f32, radius: f32) -> NebulaGlow {
        let or = |name: &str, default: f32| key(name).unwrap_or(default);
        NebulaGlow {
            glow: Vec3::new(or("red_glow", DEFAULT_GLOW), or("green_glow", DEFAULT_GLOW), or("blue_glow", DEFAULT_GLOW)),
            glow_range: Vec3::new(or("red_glow_range", 0.0), or("green_glow_range", 0.0), or("blue_glow_range", 0.0)),
            falloff_start: or("glow_falloff_start", DEFAULT_FALLOFF_START),
            falloff_range: or("glow_falloff_range", DEFAULT_FALLOFF_RANGE),
            min_step: or("min_speed_change", DEFAULT_MIN_STEP),
            divisor: or("speed_change_period_divisor", DEFAULT_DIVISOR),
            step_range: or("speed_change_range", DEFAULT_STEP_RANGE),
            k: K_BASE + K_SPREAD * draw.clamp(0.0, 1.0),
            radius,
            phase: 0.0,
            cycle: None,
        }
    }

    /// One game cycle in which the nebula was drawn: the tumble step.
    pub fn step(&mut self) {
        let s = (f64::from(self.divisor) * self.phase).sin().abs();
        self.phase += f64::from(self.min_step) + f64::from(self.step_range) * f64::from(self.k) * s;
    }

    /// The light's colour at the current phase.
    pub fn colour(&self) -> Vec3 {
        let s = (f64::from(self.divisor) * self.phase).sin() as f32;
        (self.glow + self.glow_range * s).max(Vec3::ZERO)
    }

    /// Distance past which the light does nothing.
    pub fn reach(&self) -> f32 {
        self.falloff_start + self.falloff_range
    }

    /// Advance to game time `now` (seconds): every cycle passed is a step while `drawn`, none while not.
    pub fn advance(&mut self, now: f64, drawn: bool) {
        let cycle = (now * CYCLES_PER_SECOND).floor() as i64;
        let last = self.cycle.replace(cycle).unwrap_or(cycle);
        if drawn {
            for _ in 0..(cycle - last).clamp(0, MAX_CYCLES_PER_FRAME) {
                self.step();
            }
        }
    }
}

/// How much of a nebula light's colour reaches a surface at distance `d` whose normal makes
/// `cos_angle` with the direction to the light, for SOD lighting model `model`. A CPU copy of
/// `hulls.wesl`'s `nebula_light`, for its tests.
#[cfg(test)]
pub fn reaches(model: u8, cos_angle: f32, d: f32, start: f32, range: f32) -> f32 {
    if model == 0 || d >= start + range || d <= 0.0 || cos_angle <= 0.0 {
        return 0.0;
    }
    let f = if d < start { cos_angle } else { cos_angle * (1.0 - (d - start) / range) };
    if model == 1 { f / d } else { f }
}

/// The nebula lights the Stock hulls take this frame: world position and falloff start, colour and
/// falloff range, and how many.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StockNebulaLights {
    pub pos: [Vec4; MAX_LIGHTS],
    pub col: [Vec4; MAX_LIGHTS],
    pub count: usize,
}

/// Each frame: step each nebula's phase, pick the lights in view, and switch the Refit look's own
/// nebula light off under the Stock look.
pub(crate) fn update(
    clock: Option<Res<crate::clock::AnimClock>>,
    profile: Option<Res<crate::render::profile::RenderProfile>>,
    effects: Option<Res<crate::render::profile::ProfileEffects>>,
    camera: Query<(&Frustum, &GlobalTransform), crate::map::MainCamera>,
    mut glows: Query<(&mut NebulaGlow, &GlobalTransform, Option<&mut Visibility>, Has<PointLight>)>,
    mut view: ResMut<crate::render::hulls::HullView>,
) {
    let stock = matches!((profile, effects), (Some(p), Some(e)) if e.implementation(*p, crate::render::profile::Effect::Hulls) == crate::render::profile::RenderProfile::Stock);
    let now = clock.as_deref().map_or(0.0, crate::clock::AnimClock::now);
    let cam = camera.single().ok();
    let in_view = |c: Vec3, r: f32| cam.is_none_or(|(f, _)| f.intersects_sphere(&Sphere { center: Vec3A::from(c), radius: r }, false));
    let eye = cam.map_or(Vec3::ZERO, |(_, t)| t.translation());
    let mut lit: Vec<(f32, Vec4, Vec4)> = Vec::new();
    for (mut g, t, vis, refit_light) in &mut glows {
        let at = t.translation();
        let drawn = in_view(at, g.radius);
        g.advance(now, drawn);
        if stock && drawn && g.reach() > 0.0 && in_view(at, g.reach()) {
            lit.push((at.distance_squared(eye), at.extend(g.falloff_start), g.colour().extend(g.falloff_range)));
        }
        // The Refit look's light: off under the Stock look.
        if let (true, Some(mut vis)) = (refit_light, vis) {
            let want = if stock { Visibility::Hidden } else { Visibility::Inherited };
            if *vis != want {
                *vis = want;
            }
        }
    }
    lit.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lights = StockNebulaLights::default();
    for (i, (_, pos, col)) in lit.into_iter().take(MAX_LIGHTS).enumerate() {
        lights.pos[i] = pos;
        lights.col[i] = col;
        lights.count = i + 1;
    }
    if view.nebula_lights() != &lights {
        view.set_nebula_lights(lights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glow(keys: &[(&str, f32)]) -> NebulaGlow {
        NebulaGlow::from_keys(|k| keys.iter().find(|(n, _)| *n == k).map(|(_, v)| *v), 0.0, 50.0)
    }

    #[test]
    fn absent_keys_take_the_engines_defaults() {
        let g = glow(&[]);
        assert_eq!(g.glow, Vec3::splat(DEFAULT_GLOW), "a nebula with no glow keys still lights");
        assert_eq!(g.glow_range, Vec3::ZERO);
        assert_eq!((g.falloff_start, g.falloff_range), (DEFAULT_FALLOFF_START, DEFAULT_FALLOFF_RANGE));
        assert_eq!((g.min_step, g.divisor, g.step_range), (DEFAULT_MIN_STEP, DEFAULT_DIVISOR, DEFAULT_STEP_RANGE));
        assert_eq!(g.colour(), Vec3::splat(DEFAULT_GLOW), "no range: no pulse");
    }

    #[test]
    fn the_phase_steps_by_the_tumble_rule_and_drives_the_pulse() {
        // Invented values.
        let mut g = glow(&[("red_glow", 0.2), ("green_glow", 0.7), ("blue_glow", 0.4), ("red_glow_range", 0.3), ("blue_glow_range", 0.9),
            ("min_speed_change", 0.01), ("speed_change_period_divisor", 0.5), ("speed_change_range", 0.4)]);
        assert_eq!(g.colour(), Vec3::new(0.2, 0.7, 0.4), "phase 0: the base colour");
        g.step();
        let first = 0.01f64;
        assert!((g.phase - first).abs() < 1e-9, "first step from phase 0 is the minimum: {}", g.phase);
        g.step();
        let second = first + 0.01 + 0.4 * f64::from(K_BASE) * (0.5 * first).sin().abs();
        assert!((g.phase - second).abs() < 1e-6, "{} vs {second}", g.phase);
        let s = (0.5 * second).sin() as f32;
        let c = g.colour();
        assert!((c.x - (0.2 + 0.3 * s)).abs() < 1e-6 && c.y == 0.7 && (c.z - (0.4 + 0.9 * s)).abs() < 1e-6, "{c}");
        // A phase where the sine is negative: channels floor at 0.
        g.phase = std::f64::consts::PI * 3.0;
        assert_eq!(g.colour().x, 0.0, "0.2 - 0.3 floors at 0");
        assert_eq!(g.colour().z, 0.0);
    }

    #[test]
    fn the_phase_holds_while_out_of_view_and_follows_game_time() {
        let mut g = glow(&[("min_speed_change", 0.01), ("speed_change_range", 0.0)]);
        g.advance(1.0, true);
        assert_eq!(g.phase, 0.0, "the first frame only notes the cycle");
        g.advance(1.5, false);
        assert_eq!(g.phase, 0.0, "out of view: no step");
        g.advance(2.0, true);
        let cycles = (CYCLES_PER_SECOND * 0.5).round();
        assert!((g.phase - 0.01 * cycles).abs() < 1e-6, "{}", g.phase);
        let held = g.phase;
        g.advance(2.0, true);
        assert_eq!(g.phase, held, "paused game time: no step");
    }

    #[test]
    fn k_comes_from_its_draw() {
        assert_eq!(NebulaGlow::from_keys(|_| None, 0.0, 1.0).k, K_BASE);
        assert!((NebulaGlow::from_keys(|_| None, 0.5, 1.0).k - (K_BASE + 0.5 * K_SPREAD)).abs() < 1e-6);
    }

    #[test]
    fn falloff_is_flat_then_linear_and_model_one_divides_by_distance() {
        // Invented start 30, range 20.
        assert_eq!(reaches(2, 1.0, 10.0, 30.0, 20.0), 1.0, "inside the start: full");
        assert_eq!(reaches(2, 0.5, 29.0, 30.0, 20.0), 0.5, "N.L");
        assert!((reaches(2, 1.0, 40.0, 30.0, 20.0) - 0.5).abs() < 1e-6, "halfway down the range");
        assert_eq!(reaches(2, 1.0, 50.0, 30.0, 20.0), 0.0, "at the reach: none");
        assert_eq!(reaches(2, -0.1, 10.0, 30.0, 20.0), 0.0, "facing away");
        assert!((reaches(1, 1.0, 10.0, 30.0, 20.0) - 0.1).abs() < 1e-6, "model 1: divided by d");
        assert!((reaches(1, 1.0, 40.0, 30.0, 20.0) - 0.5 / 40.0).abs() < 1e-6);
        assert_eq!(reaches(0, 1.0, 10.0, 30.0, 20.0), 0.0, "model 0: no light");
        assert_eq!(reaches(2, 1.0, 10.0, 0.0, 0.0), 0.0, "no reach");
    }

    fn scene(profile: crate::render::profile::RenderProfile, refit_light: bool) -> (App, Entity) {
        let mut app = App::new();
        let mut effects = crate::render::profile::ProfileEffects::default();
        effects.register_stock(crate::render::profile::Effect::Hulls);
        app.insert_resource(profile)
            .insert_resource(effects)
            .init_resource::<crate::render::hulls::HullView>()
            .add_systems(Update, update);
        let mut g = glow(&[("red_glow", 0.3), ("green_glow", 0.6), ("blue_glow", 0.1), ("glow_falloff_start", 25.0), ("glow_falloff_range", 15.0)]);
        g.radius = 40.0;
        let at = GlobalTransform::from_xyz(5.0, 0.0, -7.0);
        let e = if refit_light {
            app.world_mut().spawn((g, at, Visibility::default(), PointLight::default())).id()
        } else {
            app.world_mut().spawn((g, at, Visibility::default())).id()
        };
        app.update();
        (app, e)
    }

    #[test]
    fn the_stock_look_lights_hulls_with_the_nebula_and_turns_the_refit_light_off() {
        let (app, e) = scene(crate::render::profile::RenderProfile::Stock, true);
        let lights = *app.world().resource::<crate::render::hulls::HullView>().nebula_lights();
        assert_eq!(lights.count, 1);
        assert_eq!(lights.pos[0], Vec4::new(5.0, 0.0, -7.0, 25.0), "position and falloff start");
        assert_eq!(lights.col[0], Vec4::new(0.3, 0.6, 0.1, 15.0), "the glow colour as is, and the falloff range");
        assert_eq!(*app.world().get::<Visibility>(e).unwrap(), Visibility::Hidden, "Refit's light is off");
        // A nebula without Refit's light (no glow keys set) still lights in the Stock look.
        let (app, _) = scene(crate::render::profile::RenderProfile::Stock, false);
        assert_eq!(app.world().resource::<crate::render::hulls::HullView>().nebula_lights().count, 1);
    }

    #[test]
    fn the_refit_look_keeps_its_own_light_and_takes_none_of_these() {
        let (app, e) = scene(crate::render::profile::RenderProfile::Refit, true);
        assert_eq!(app.world().resource::<crate::render::hulls::HullView>().nebula_lights().count, 0);
        assert_eq!(*app.world().get::<Visibility>(e).unwrap(), Visibility::Inherited);
    }

    /// A Stock hull material carries the light count and its lighting model; a Refit one takes none.
    #[test]
    fn stock_hull_materials_take_the_lights_and_their_model() {
        use crate::render::hulls::{hull_material, HullPart};
        let mut view = crate::render::hulls::HullView::default();
        let mut lights = StockNebulaLights::default();
        lights.pos[0] = Vec4::new(1.0, 2.0, 3.0, 25.0);
        lights.col[0] = Vec4::new(0.5, 0.5, 0.5, 15.0);
        lights.count = 1;
        view.set_nebula_lights(lights);
        let part = HullPart { stock: Some(crate::render::stock::hulls::StockLight { model: 1, diffuse: [1.0; 3], ..default() }), ..default() };
        let refit = hull_material(&StandardMaterial::default(), &part, &view);
        assert_eq!(refit.params.nmod.x, 0.0, "the Refit look takes no nebula light");
        view.set_stock(true);
        let stock = hull_material(&StandardMaterial::default(), &part, &view);
        assert_eq!(stock.params.nmod, Vec4::new(1.0, 1.0, 0.0, 0.0));
        assert_eq!(stock.params.npos[0], lights.pos[0]);
        assert_eq!(stock.params.ncol[0], lights.col[0]);
    }

    /// The shader carries the same rule as [`reaches`].
    #[test]
    fn the_hull_shader_applies_the_nebula_lights() {
        let shader = include_str!("../hulls.wesl").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(shader.contains("fn nebula_light("), "the stock branch has the nebula light");
        assert!(shader.contains("if model < 1.5 { f = f / d; }"), "model 1 divides by the distance");
        assert!(shader.contains("sum += nl; sum_diffuse += nl;"), "added with the directional lights");
    }
}
