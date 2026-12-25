//! The camera shake of a Fleet Operations rumble explosion (class `rumbleexplode`, #1989, #1728). Rules read from the
//! hooks, static:
//!
//! - **Who.** An explosion whose definition carries the rumble keys ([`sta_content::RumbleDef`], read under the Fleet
//!   Operations hooks only; the other engines have no such class) with a positive `rumbleStrength` and
//!   `rumbleDuration`. It starts with the explosion and runs its own `rumbleDuration`, whatever the fireball's `length`
//!   (the explosion is removed only once both have ended).
//! - **Shake.** Each step `t` grows by the step's `dt` and, while `t` was below the duration, the camera scrolls on each
//!   map axis by `(r - S / 2) · dt · d · k`, with `r` a whole number drawn from `0..S` (`S` = `rumbleStrength`),
//!   `d = max(0, 1 - (|Δx| / A + |Δz| / A) / 2)` for the explosion's offset from the camera's eye on the map plane
//!   (`A` = `rumbleArea`) and `k = 1 - (t / rumbleDuration)²` ([`step`]). The last step, which passes the duration, still
//!   scrolls (its `k` is below zero), as the hook's does.
//! - **Random numbers.** The client's own stream ([`super::stock_chunks::PieceRng`], seeded by the explosion), never the
//!   sim's: the hook draws from the engine's generator that is not synchronised. Nothing here reaches the sim, the
//!   digest or a replay; each client shakes its own camera.
//!
//! INTERIM, not traced: whether the engine's scroll moves along the map's axes (STA64: yes) or the view's, and in what
//! unit (STA64: world units, as the explosion's offset); a `rumbleArea` of zero or below shakes nothing here (the
//! hook divides by it). Steps follow the client's frames on game time (none while paused), as the hook's follow the
//! engine's simulate calls. Only the overview camera shakes, not a scripted shot or the tactical view. An explosion
//! the client does not draw (a hit on a unit out of sight) does not shake.

use bevy::prelude::*;
use sta_content::RumbleDef;
use sta_sim::TICK_HZ;

use super::stock_chunks::PieceRng;
use crate::clock::AnimClock;
use crate::map::CameraLimits;
use crate::shared::camera::{MainCamera, Orbit};

/// One rumble: where, when (game time in ticks), its keys and its random stream.
#[derive(Component, Debug, Clone)]
pub struct CameraRumble {
    pub at: Vec3,
    pub born: f64,
    pub area: f32,
    pub duration: f32,
    pub strength: i32,
    /// Seconds of shake run so far (the hook's `t`).
    pub t: f32,
    rng: PieceRng,
}

impl CameraRumble {
    /// The rumble of `def` at `at` (render space) made at `born`, or none when it does not shake.
    pub fn new(def: &RumbleDef, at: Vec3, born: f64, seed: u64) -> Option<Self> {
        def.shakes().then(|| CameraRumble {
            at,
            born,
            area: def.area().to_f32(),
            duration: def.duration().to_f32(),
            strength: def.strength(),
            t: 0.0,
            rng: PieceRng::new(seed),
        })
    }
}

/// How strongly an explosion at offset `(dx, dz)` from the camera's eye, `area` wide, shakes it: `d` of the rule.
pub fn reach(dx: f32, dz: f32, area: f32) -> f32 {
    if area <= 0.0 {
        return 0.0;
    }
    (1.0 - (dx.abs() / area + dz.abs() / area) / 2.0).max(0.0)
}

/// The fade over the shake's life at `t` seconds of `duration`: `k` of the rule (below zero past the end).
pub fn envelope(t: f32, duration: f32) -> f32 {
    let f = t / duration;
    1.0 - f * f
}

/// One step of `dt` seconds with the camera's eye at `eye`: the scroll on the map's x and z axes (render space),
/// or none once the shake has run its duration (it is then removed).
pub fn step(r: &mut CameraRumble, eye: Vec3, dt: f32) -> Option<Vec2> {
    if r.t >= r.duration {
        return None;
    }
    r.t += dt;
    let d = reach(r.at.x - eye.x, r.at.z - eye.z, r.area);
    let k = envelope(r.t, r.duration);
    let s = r.strength as f32;
    let mut axis = || (r.rng.below(r.strength.max(1) as usize) as f32 - 0.5 * s) * dt * d * k;
    let (x, z) = (axis(), axis());
    // The hook's map z runs against render space's (`units::to_bevy`).
    Some(Vec2::new(x, -z))
}

/// Start the shake of each new rumble explosion (`stock_explosions::spawn_explosions` queues them).
pub(super) fn spawn_rumble(cmds: &mut Commands, def: Option<&RumbleDef>, at: Vec3, born: f64, seed: u64) {
    if let Some(r) = def.and_then(|d| CameraRumble::new(d, at, born, seed)) {
        cmds.spawn(r);
    }
}

/// Scroll the overview camera by every live rumble's step and end the ones that have run.
pub(super) fn shake_camera(
    mut cmds: Commands,
    clock: Res<AnimClock>,
    limits: Option<Res<CameraLimits>>,
    eye: Query<&GlobalTransform, MainCamera>,
    mut orbit: Query<&mut Orbit>,
    mut rumbles: Query<(Entity, &mut CameraRumble)>,
) {
    let eye = eye.iter().next().map(GlobalTransform::translation);
    for (e, mut r) in &mut rumbles {
        let now = ((clock.now() * TICK_HZ as f64 - r.born) / TICK_HZ as f64) as f32;
        let dt = (now - r.t).max(0.0);
        let Some(eye) = eye else {
            // No camera to shake: the time still runs out.
            r.t = now;
            if r.t >= r.duration {
                cmds.entity(e).try_despawn();
            }
            continue;
        };
        if dt <= 0.0 && r.t < r.duration {
            continue;
        }
        match step(&mut r, eye, dt) {
            Some(s) => {
                for mut o in &mut orbit {
                    o.focus += Vec3::new(s.x, 0.0, s.y);
                    if let Some(l) = &limits {
                        o.focus = l.clamp_focus(o.focus);
                    }
                }
                if r.t >= r.duration {
                    cmds.entity(e).try_despawn();
                }
            }
            None => cmds.entity(e).try_despawn(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_core::Fixed;

    fn def(area: f64, duration: f64, strength: i32) -> RumbleDef {
        RumbleDef { area: Some(Fixed::from_f64(area)), duration: Some(Fixed::from_f64(duration)), strength: Some(strength), root_node: None }
    }

    #[test]
    fn the_reach_falls_linearly_with_the_map_offset_and_is_zero_outside_the_area() {
        assert_eq!(reach(0.0, 0.0, 1000.0), 1.0);
        assert!((reach(500.0, 0.0, 1000.0) - 0.75).abs() < 1e-6);
        assert!((reach(-500.0, 500.0, 1000.0) - 0.5).abs() < 1e-6, "both axes, by their sizes");
        assert_eq!(reach(1500.0, 600.0, 1000.0), 0.0, "past the area: nothing");
        assert_eq!(reach(0.0, 0.0, 0.0), 0.0, "no area");
    }

    #[test]
    fn the_envelope_fades_quadratically_over_the_duration() {
        assert_eq!(envelope(0.0, 2.0), 1.0);
        assert!((envelope(1.0, 2.0) - 0.75).abs() < 1e-6);
        assert_eq!(envelope(2.0, 2.0), 0.0);
        assert!(envelope(2.2, 2.0) < 0.0, "the step that passes the end");
    }

    /// The step on each axis is `(r - S/2) dt d k` with `r` in `0..S`: its size is bounded by the envelope and the reach,
    /// and with the same seed the shake is the same.
    #[test]
    fn each_step_is_the_random_offset_times_time_reach_and_envelope() {
        let d = def(1000.0, 2.0, 6);
        let mut a = CameraRumble::new(&d, Vec3::new(500.0, 0.0, 0.0), 0.0, 7).unwrap();
        let mut b = a.clone();
        let eye = Vec3::ZERO;
        let (mut steps, mut t) = (Vec::new(), 0.0f32);
        while let Some(s) = step(&mut a, eye, 0.25) {
            t += 0.25;
            let bound = 3.0 * 0.25 * 0.75 * envelope(t, 2.0).abs() + 1e-5;
            assert!(s.x.abs() <= bound && s.y.abs() <= bound, "{t}: {s:?} within {bound}");
            // Each component is a whole multiple of the factor, offset by half the strength.
            let unit = 0.25 * 0.75 * envelope(t, 2.0);
            if unit.abs() > 1e-4 {
                let r = s.x / unit + 3.0;
                assert!((r - r.round()).abs() < 1e-3 && (0.0..6.0).contains(&r.round()), "{r}");
            }
            steps.push(s);
        }
        assert_eq!(steps.len(), 8, "two seconds of quarter-second steps, the last one at the end");
        let again: Vec<Vec2> = std::iter::from_fn(|| step(&mut b, eye, 0.25)).collect();
        assert_eq!(steps, again, "the same seed shakes the same");
        assert!(steps.iter().any(|s| s.x != steps[0].x), "it varies");
    }

    #[test]
    fn a_strength_of_one_drifts_and_an_explosion_outside_the_area_does_not_move_the_camera() {
        // `0..1` holds only 0: every step is -S/2 dt d k on both axes (the hook's own arithmetic).
        let mut r = CameraRumble::new(&def(1000.0, 1.0, 1), Vec3::ZERO, 0.0, 1).unwrap();
        let s = step(&mut r, Vec3::ZERO, 0.5).unwrap();
        let want = -0.5 * 0.5 * envelope(0.5, 1.0);
        assert!((s.x - want).abs() < 1e-6 && (s.y + want).abs() < 1e-6, "{s:?}");
        let mut far = CameraRumble::new(&def(100.0, 1.0, 8), Vec3::new(5000.0, 0.0, 0.0), 0.0, 1).unwrap();
        assert!(std::iter::from_fn(|| step(&mut far, Vec3::ZERO, 0.25)).all(|s| s == Vec2::ZERO));
    }

    #[test]
    fn no_strength_or_no_duration_makes_no_rumble() {
        assert!(CameraRumble::new(&def(1000.0, 2.0, 0), Vec3::ZERO, 0.0, 1).is_none());
        assert!(CameraRumble::new(&def(1000.0, 0.0, 4), Vec3::ZERO, 0.0, 1).is_none());
        assert!(CameraRumble::new(&def(1000.0, 2.0, -3), Vec3::ZERO, 0.0, 1).is_none());
    }

    /// In an app: the overview camera's focus moves while the rumble runs and stops moving after it; the sim is not
    /// involved (no `SimLink`).
    #[test]
    fn the_overview_camera_shakes_for_the_duration_and_then_stops() {
        // One sim tick of game time per update.
        fn tick(mut clock: ResMut<AnimClock>) {
            clock.ticked();
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<AnimClock>().add_systems(Update, (tick, shake_camera).chain());
        app.world_mut().spawn((Camera3d::default(), GlobalTransform::default(), Orbit { focus: Vec3::ZERO, yaw: 0.0, pitch: 0.9, dist: 100.0, home: (Vec3::ZERO, 100.0) }));
        app.update();
        let born = app.world().resource::<AnimClock>().now() * TICK_HZ as f64;
        app.world_mut().spawn(CameraRumble::new(&def(1000.0, 1.0, 50), Vec3::new(10.0, 0.0, 0.0), born, 3).unwrap());
        let focus = |app: &mut App| app.world_mut().query::<&Orbit>().single(app.world()).unwrap().focus;
        let mut moved = false;
        for _ in 0..(2 * TICK_HZ) {
            let before = focus(&mut app);
            app.update();
            moved |= focus(&mut app) != before;
        }
        assert!(moved, "the camera shook");
        assert!(app.world_mut().query::<&CameraRumble>().iter(app.world()).next().is_none(), "ended after its duration");
        let still = focus(&mut app);
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(focus(&mut app), still, "no shake afterwards");
        assert_eq!(focus(&mut app).y, 0.0, "only on the map plane");
    }
}
