//! Effect objects fire their area launchers: which weapons, at whom, for what, and until when. Invented data.

use std::sync::Arc;

use sta_content::def::AreaVolley;
use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
use sta_content::{A2Effect, A2SpecialDef, A2Target, ClassLabel, ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::event::{SimEvent, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn launcher(class: &str) -> WeaponDef {
    let mut w = WeaponDef::new("burst", class, WeaponKind::Projectile);
    w.class = ClassLabel::new(class);
    w.range = Fixed::from_int(300);
    w.damage = Fixed::from_int(10);
    w.shot_speed = Fixed::from_int(6000);
    w.refire = 10;
    // Ready at once, and no jitter where the key exists.
    w.initial_shot_delay_modifier = Some(Fixed::ZERO);
    w.ignore_shot_delay_effects = true;
    w.area_launcher = true;
    w.area_volley = Some(AreaVolley { max_targets: 20, hit_condition: 0 });
    w
}

fn ball(life: Option<u64>, weapon: &WeaponDef) -> UnitDef {
    let mut u = UnitDef::new("ball", "u_ball_obj");
    u.hull = Fixed::from_int(100);
    u.life = life;
    u.special_energy_max = Fixed::from_int(100);
    u.special_energy_rate = Fixed::from_int(30);
    u.hardpoints = vec![Hardpoint { weapon: DefRef::new(&weapon.odf), node: "hp01".into(), arc: None }];
    u
}

fn sim(profile: Profile, life: Option<u64>, weapon: WeaponDef) -> Sim {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = Fixed::from_int(100_000);
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ball(life, &weapon)).unit(craft).weapon(weapon).build().unwrap();
    with(db)
}

fn with(db: ContentDb) -> Sim {
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 5, content: Arc::new(db), map: Arc::new(MapDef::empty()),
        options: GameOptions::default(), players: vec![seat(0), seat(1)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

/// What `by` fires at over `ticks` steps, by step.
fn fired(sim: &mut Sim, by: EntityId, ticks: usize) -> Vec<Vec<Target>> {
    (0..ticks).map(|_| {
        sim.step(&[]).events.iter().filter_map(|e| match e {
            SimEvent::Fired { shooter, target, .. } if *shooter == by => Some(*target),
            _ => None,
        }).collect()
    }).collect()
}

/// Both launchers hit every craft in reach, own ones too, nearest first, without a sight, an alert or an order, from the
/// first tick of a game on, and again when the shot timer allows.
#[test]
fn an_effect_object_fires_its_area_launchers_at_everybody_in_reach() {
    for profile in FAMILY {
        for class in ["areacannon", "areamissile"] {
            let mut sim = sim(profile, Some(1000), launcher(class));
            let object = spawn(&mut sim, "ball", 0, 0);
            let enemy = spawn(&mut sim, "craft", 1, 200);
            let own = spawn(&mut sim, "craft", 0, 100);
            let far = spawn(&mut sim, "craft", 1, 900);
            let shots: Vec<_> = fired(&mut sim, object, 30).into_iter().filter(|shots| !shots.is_empty()).collect();
            let name = format!("{profile:?} {class}");
            assert!((2..=4).contains(&shots.len()), "{name}: {shots:?}");
            assert!(shots.iter().all(|s| *s == [Target::Entity(own), Target::Entity(enemy)]), "{name}: {shots:?}");
            let whole = Fixed::from_int(100_000);
            let hull = |id| sim.units.get(id).unwrap().hull[0];
            assert!(hull(enemy) < whole && hull(own) < whole && hull(far) == whole, "{name}: damage");
        }
    }
}

/// `maxTargets` and `hitCondition` choose.
#[test]
fn an_effect_objects_launcher_keeps_its_count_and_its_condition() {
    for profile in FAMILY {
        let mut weapon = launcher("areamissile");
        weapon.area_volley = Some(AreaVolley { max_targets: 1, hit_condition: 2 });
        let mut sim = sim(profile, Some(1000), weapon);
        let object = spawn(&mut sim, "ball", 0, 0);
        spawn(&mut sim, "craft", 0, 50);
        spawn(&mut sim, "craft", 1, 200);
        let near = spawn(&mut sim, "craft", 1, 100);
        let shots = fired(&mut sim, object, 5).concat();
        assert_eq!(shots, [Target::Entity(near)], "{profile:?}");
    }
}

/// A `special` launcher goes off in Roots only.
#[test]
fn only_roots_triggers_an_effect_objects_specials() {
    for profile in FAMILY {
        let mut weapon = launcher("areamissile");
        assert!(super::triggers(profile, &weapon), "{profile:?}");
        weapon.base.special = Some(true);
        assert_eq!(super::triggers(profile, &weapon), profile == Profile::Fo4, "{profile:?}");
    }
    for profile in [Profile::Native, Profile::Sta1Classic] {
        assert!(!super::triggers(profile, &launcher("areamissile")), "{profile:?}");
    }
}

/// The object does not fire in the update its life ends in: with one tick of life, or none, it never fires.
#[test]
fn an_effect_object_does_not_fire_in_its_last_update() {
    for profile in FAMILY {
        for (life, volleys) in [(None, 0), (Some(0), 0), (Some(1), 0), (Some(3), 1)] {
            let mut sim = sim(profile, life, launcher("areamissile"));
            let object = spawn(&mut sim, "ball", 0, 0);
            spawn(&mut sim, "craft", 1, 100);
            assert_eq!(fired(&mut sim, object, 8).concat().len(), volleys, "{profile:?} {life:?}");
            assert!(!sim.units.contains(object), "{profile:?} {life:?}: gone");
        }
    }
}

/// Energy is paid and the timer started before the search, so also with nobody there; short of energy nothing goes off.
/// The object's energy starts full and does not come back.
#[test]
fn an_effect_object_pays_before_it_looks() {
    for profile in FAMILY {
        for nobody in [false, true] {
            let mut weapon = launcher("areamissile");
            weapon.shot_energy = Fixed::from_int(40);
            weapon.refire = 2;
            let mut sim = sim(profile, Some(1000), weapon);
            let object = spawn(&mut sim, "ball", 0, 0);
            if !nobody {
                spawn(&mut sim, "craft", 1, 100);
            }
            let shots = fired(&mut sim, object, 40).concat().len();
            assert_eq!(shots, if nobody { 0 } else { 2 }, "{profile:?} {nobody}");
            assert_eq!(sim.specials.energy_of(object), Some(Fixed::from_int(20)), "{profile:?} {nobody}");
        }
    }
}

/// With nobody in reach the area cannon shoots once at a point its range away; the area missile does not.
#[test]
fn an_area_cannon_without_a_target_shoots_at_a_point() {
    for profile in FAMILY {
        for (class, count) in [("areacannon", 1), ("areamissile", 0)] {
            let mut sim = sim(profile, Some(1000), launcher(class));
            let object = spawn(&mut sim, "ball", 0, 0);
            let shots = fired(&mut sim, object, 5).concat();
            assert_eq!(shots.len(), count, "{profile:?} {class}");
            for shot in shots {
                let Target::Point(at) = shot else { panic!("{profile:?}: {shot:?}") };
                let distance = crate::combat::weapons::flat(Vec3::ZERO, at).1;
                assert!((distance - Fixed::from_int(300)).abs() < Fixed::ONE, "{profile:?}: {distance:?}");
            }
        }
    }
}

/// An object far off the map reaches nobody by a wrapped distance, and everybody with a range to match.
#[test]
fn an_effect_object_far_off_the_map_measures_right() {
    for profile in FAMILY {
        for class in ["areacannon", "areamissile"] {
            for (range, hits) in [(300, false), (1_000_000, true)] {
                let mut weapon = launcher(class);
                weapon.range = Fixed::from_int(range);
                let mut sim = sim(profile, Some(1000), weapon);
                let object = spawn(&mut sim, "ball", 0, 0);
                let craft = spawn(&mut sim, "craft", 1, 0);
                sim.units.get_mut(object).unwrap().pos.x = Fixed::from_int(65_536);
                let shots = fired(&mut sim, object, 5).concat();
                assert_eq!(shots.contains(&Target::Entity(craft)), hits, "{profile:?} {class} {range}");
            }
        }
    }
}

/// A shot outlives its object and still does its damage; saved and loaded in mid-life, all goes on the same.
#[test]
fn an_effect_objects_shots_outlive_it_through_a_save() {
    for profile in FAMILY {
        let mut weapon = launcher("areamissile");
        weapon.shot_speed = Fixed::from_int(300);
        let mut sim = sim(profile, Some(4), weapon);
        let object = spawn(&mut sim, "ball", 0, 0);
        let enemy = spawn(&mut sim, "craft", 1, 250);
        sim.step(&[]);
        sim.step(&[]);
        assert!(sim.units.contains(object), "{profile:?}: alive");
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        for _ in 0..60 {
            assert_eq!(sim.step(&[]).view.digest, loaded.step(&[]).view.digest, "{profile:?}");
        }
        assert!(!sim.units.contains(object), "{profile:?}: gone");
        assert!(sim.units.get(enemy).unwrap().hull[0] < Fixed::from_int(100_000), "{profile:?}: hit after its object is gone");
    }
}

/// The ball an ultritium beam makes does its damage by its own weapon and only by that: one shot, one hit, none in the
/// tick it is made in. The ball's `damageValue` and `effectRadius` do nothing.
#[test]
fn an_ultritium_burst_does_its_damage_once() {
    for profile in FAMILY {
        let mut weapon = launcher("areacannon");
        weapon.refire = 1000;
        let mut beam = WeaponDef::new("beam", "cannon", WeaponKind::Beam);
        beam.base.special = Some(true);
        beam.range = Fixed::from_int(2000);
        beam.stock_object = Some("ball".into());
        beam.a2_special = Some(A2SpecialDef {
            effect: A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, growth: 0, shrink: 0, scale: Fixed::ONE }),
            target: A2Target::Point, duration: 0, flight: 5, max_targets: 1, hit_condition: 0, projectile: false,
        });
        let mut ball = ball(Some(20), &weapon);
        ball.special_hazard = Some(Hazard { radius: Fixed::from_int(250), damage: Fixed::from_int(7), lifetime: 20, storm: None });
        let mut craft = UnitDef::new("craft", "craft");
        craft.hull = Fixed::from_int(100_000);
        let mut caster = craft.clone();
        caster.odf = "caster".into();
        caster.hardpoints = vec![Hardpoint { weapon: DefRef::new("beam"), node: "hp01".into(), arc: None }];
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(ball).unit(craft).unit(caster).weapon(weapon).weapon(beam).build().unwrap();
        let mut sim = with(db);
        let caster = spawn(&mut sim, "caster", 0, 1000);
        let enemy = spawn(&mut sim, "craft", 1, 100);
        sim.step(&[]);
        let order = Order::Special { units: vec![caster], slot: 0, target: Target::Point(Vec3::ZERO) };
        let mut out = sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }]);
        let ball = sim.content().unwrap().key("ball").unwrap();
        let (mut made, mut fired, mut hits) = (None, Vec::new(), Vec::new());
        for step in 0..60 {
            let object = sim.units.iter().find(|u| u.def == ball).map(|u| u.id);
            if made.is_none() && object.is_some() {
                made = Some(step);
            }
            for event in &out.events {
                match event {
                    SimEvent::Fired { shooter, .. } if Some(*shooter) == object => fired.push(step),
                    SimEvent::Hit { target, by, .. } if *target == enemy => hits.push(*by),
                    _ => {}
                }
            }
            out = sim.step(&[]);
        }
        let made = made.unwrap_or_else(|| panic!("{profile:?}: no ball"));
        assert_eq!(fired, [made + 1], "{profile:?}: one shot, on the tick after");
        assert_eq!(hits.len(), 1, "{profile:?}: {hits:?}");
        assert_ne!(hits[0], caster, "{profile:?}: the ball's own shot");
    }
}
