//! Tests of the special weapons' shockwave rings (#1989). Content is authored here with invented names.
use super::*;
use sta_content::special_wave::SpecialWave;
use sta_content::{ChunkCfg, ContentBuilder, ExplosionTable, Fixed, WeaponDef, WeaponKind};

fn wave(name: &str, class: &str) -> ShockwaveDef {
    ShockwaveDef { name: name.into(), class: class.into(), rays: Some(8), ..ShockwaveDef::default() }
}

fn weapon(odf: &str, wave: &str, radius: f64, when: WaveWhen, speed: f64) -> WeaponDef {
    let mut w = WeaponDef::new(odf, "areacannon", WeaponKind::Projectile);
    w.special_wave = Some(SpecialWave { wave: wave.into(), radius: Fixed::from_f64(radius), when });
    w.shot_speed = Fixed::from_f64(speed);
    w
}

fn db() -> ContentDb {
    let table = ExplosionTable::from_parts([], [wave("pulse", "shockwavexplode"), wave("push", "shockwavecannon")], ChunkCfg::default());
    ContentBuilder::default()
        .weapon(weapon("caster", "pulse", 600.0, WaveWhen::Fire, 0.0))
        .weapon(weapon("pusher", "push", 900.0, WaveWhen::FireToward, 0.0))
        .weapon(weapon("lander", "pulse", 300.0, WaveWhen::Impact, 100.0))
        .weapon(weapon("toggler", "pulse", 500.0, WaveWhen::Pulse(20), 0.0))
        .weapon(weapon("lost", "nowhere", 500.0, WaveWhen::Fire, 0.0))
        .weapon(WeaponDef::new("plain", "cannon", WeaponKind::Projectile))
        .build()
        .unwrap()
        .with_explosions(table)
}

const SHOOTER: (Vec3, Vec3) = (Vec3::new(100.0, 5.0, -50.0), Vec3::new(0.0, 0.0, -1.0));

fn fire(db: &ContentDb, name: &str, target: Target) -> Option<WaveSpawn> {
    fire_wave(db, db.key(name).unwrap(), &target, SHOOTER, |_| Some(Vec3::new(100.0, 0.0, 400.0)))
}

fn point(x: i32, z: i32) -> Target {
    Target::Point(sta_sim::Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) })
}

#[test]
fn a_wave_on_fire_is_built_at_the_shooter_with_its_radius_and_definition() {
    let db = db();
    let w = fire(&db, "caster", Target::None).unwrap();
    assert_eq!((w.at, w.rotation, w.radius, w.delay, w.wave.name.as_str()), (SHOOTER.0, Quat::IDENTITY, 600.0, 0, "pulse"));
    // Before #1989 no special weapon built a ring; a weapon without a wave, a pulse and a wave that did not resolve still build none.
    assert_eq!(fire(&db, "plain", Target::None), None);
    assert_eq!(fire(&db, "toggler", Target::None), None, "a pulse is not built on fire");
    assert_eq!(fire(&db, "lost", Target::None), None);
}

#[test]
fn the_repulsion_arc_is_turned_toward_its_aim_else_the_target_else_the_heading() {
    let db = db();
    let toward = |target| {
        let w = fire(&db, "pusher", target).unwrap();
        let dir = w.rotation * Vec3::Z;
        (dir.x.round() as i32, dir.z.round() as i32)
    };
    // The point (100, 0, 50) in the sim is (100, 0, -50) here: the shooter's own place, so the heading stands.
    assert_eq!(toward(point(100, 50)), (0, -1));
    assert_eq!(toward(point(600, 50)), (1, 0), "toward +x");
    assert_eq!(toward(Target::Entity(EntityId(9))), (0, 1), "toward the target unit at +z");
    assert_eq!(fire(&db, "pusher", Target::None).unwrap().radius, 900.0);
}

#[test]
fn a_wave_on_impact_is_built_at_the_point_once_the_shot_has_flown_there() {
    let db = db();
    // 300 units at 100 a second: three seconds.
    let w = fire(&db, "lander", point(100, 350)).unwrap();
    assert_eq!((w.at, w.delay), (Vec3::new(100.0, 0.0, -350.0), 3 * TICK_HZ as Tick));
    assert_eq!(fire(&db, "lander", Target::Entity(EntityId(9))), None, "only a point is landed on");
    assert_eq!(travel_ticks(Vec3::ZERO, Vec3::new(0.5, 7.0, 0.0), 100.0), 1, "rounded up, flat distance");
    assert_eq!(travel_ticks(Vec3::ZERO, Vec3::new(50.0, 0.0, 0.0), 0.0), 0);
}

#[test]
fn a_pulse_is_built_when_switched_on_and_then_every_interval() {
    assert_eq!(pulse(None, 100, 20), (true, 120), "at once when switched on");
    assert_eq!(pulse(Some(120), 110, 20), (false, 120));
    assert_eq!(pulse(Some(120), 120, 20), (true, 140));
    assert_eq!(pulse(Some(120), 165, 20), (true, 180), "a long frame builds one and keeps the beat");
    assert_eq!(pulse(None, 5, 0), (true, 6), "never more than once a tick");
}

#[test]
fn the_roots_pulse_beats_early_and_the_other_games_on_the_interval() {
    use sta_content::Profile;
    let beat = |profile| pulse_beat(&ContentDb::builder().profile(profile).features(profile.features()).build().unwrap(), 120);
    assert_eq!(beat(Profile::Sta2Classic), 120);
    assert_eq!(beat(Profile::Fo3), 120);
    assert_eq!(beat(Profile::FleetOps4), 120);
    assert!(beat(Profile::Fo4) < 120, "Roots' timer runs at twice its rate through its last window");
}
