//! Effect objects fire their area launchers: which weapons, at whom, for what, and until when. Invented data.

use std::sync::Arc;

use sta_content::def::{AreaVolley, CannonTargets};
use sta_content::stock_special::{FieldKind, Hazard, StockSpecial};
use sta_content::weapon::OrdnanceEffect;
use sta_content::{A2Effect, A2SpecialDef, A2Target, ClassLabel, ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order};
use crate::event::{SimEvent, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// A launcher of `class` whose ordnance is a torpedo, as the parser makes it: `class` is the ordnance's.
fn launcher(class: &str) -> WeaponDef {
    let mut w = WeaponDef::new("burst", "photontorpedo", WeaponKind::Projectile);
    w.launcher = ClassLabel::new(class);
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

/// The same launcher with the regular beam, which lasts `ticks` and does its damage at the end.
fn beam_launcher(class: &str, ticks: u64) -> WeaponDef {
    let mut w = launcher(class);
    (w.class, w.kind, w.duration) = (ClassLabel::new("phaser"), WeaponKind::Beam, ticks);
    w
}

/// As the games' own are: no hull, no controller, and an energy pool only where the weapon costs some.
fn ball(life: Option<u64>, weapon: &WeaponDef) -> UnitDef {
    let mut u = UnitDef::new("ball", "u_ball_obj");
    u.life = life;
    if weapon.shot_energy != Fixed::ZERO {
        u.special_energy_max = Fixed::from_int(100);
        u.special_energy_rate = Fixed::from_int(30);
    }
    u.hardpoints = vec![Hardpoint { weapon: DefRef::new(&weapon.odf), node: "hp01".into(), arc: None }];
    u
}

fn sim(profile: Profile, life: Option<u64>, weapon: WeaponDef) -> Sim {
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = Fixed::from_int(100_000);
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ball(life, &weapon)).unit(craft).unit(frail()).weapon(weapon).build().unwrap();
    with(db)
}

/// A craft one shot destroys.
fn frail() -> UnitDef {
    let mut u = UnitDef::new("frail", "craft");
    u.hull = Fixed::ONE;
    u
}

/// Seats 0 and 1 are enemies, seat 2 is seat 0's ally.
fn with(db: ContentDb) -> Sim {
    with_shared(Arc::new(db))
}

fn with_shared(db: Arc<ContentDb>) -> Sim {
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p % 2), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 5, content: db, map: Arc::new(MapDef::empty()),
        options: GameOptions::default(), players: vec![seat(0), seat(1), seat(2)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn steps(sim: &mut Sim, count: usize) {
    for _ in 0..count {
        sim.step(&[]);
    }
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

/// A station under construction is not hit; the finished one is.
#[test]
fn an_effect_objects_area_launcher_passes_over_a_construction_site() {
    for profile in FAMILY {
        for class in ["areacannon", "areamissile"] {
            let mut sim = sim(profile, Some(1000), launcher(class));
            let object = spawn(&mut sim, "ball", 0, 0);
            let site = spawn(&mut sim, "craft", 1, 100);
            sim.units.get_mut(site).unwrap().progress = Some(Fixed::ONE / Fixed::from_int(2));
            let shots = fired(&mut sim, object, 30).concat();
            assert!(!shots.contains(&Target::Entity(site)), "{profile:?} {class}: {shots:?}");
            sim.units.get_mut(site).unwrap().progress = None;
            assert!(fired(&mut sim, object, 30).concat().contains(&Target::Entity(site)), "{profile:?} {class}: finished");
        }
    }
}

/// An area launcher asks no hit roll for ordnance that flies: a scrambler that makes every rolled shot miss does not
/// help against it. The searching cannon beside it does roll.
#[test]
fn an_effect_objects_area_launcher_never_misses_a_scrambled_target() {
    use sta_content::stock_special::Aura;
    let hurt = |profile, weapon: WeaponDef| {
        let mut jam = WeaponDef::new("jam", "", WeaponKind::Beam);
        (jam.base.special, jam.range) = (Some(true), Fixed::from_int(300));
        jam.a2_special = Some(A2SpecialDef {
            effect: A2Effect::Stock(StockSpecial::Aura { effect: Aura::Sensors { fraction: Fixed::ONE }, interval: 30 }),
            target: A2Target::Immediate, duration: 0, flight: 0, max_targets: 1, hit_condition: 0, projectile: false,
        });
        let mut craft = UnitDef::new("craft", "craft");
        craft.hull = Fixed::from_int(100_000);
        // Only a craft that can move is rolled.
        craft.movement = sta_content::MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
        craft.hardpoints = vec![Hardpoint { weapon: DefRef::new("jam"), node: "hp01".into(), arc: None }];
        let mut sim = with(ContentDb::builder().profile(profile).features(profile.features())
            .unit(ball(Some(1000), &weapon)).unit(craft).weapon(weapon).weapon(jam).build().unwrap());
        let craft = spawn(&mut sim, "craft", 1, 100);
        let order = Order::Special { units: vec![craft], slot: 0, target: Target::None };
        sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
        assert_eq!(sim.view().aura_rows.len(), 1, "{profile:?}: the scrambler runs");
        let object = spawn(&mut sim, "ball", 0, 0);
        assert!(!fired(&mut sim, object, 40).concat().is_empty(), "{profile:?}");
        sim.units.get(craft).unwrap().hull[0] < Fixed::from_int(100_000)
    };
    for profile in FAMILY {
        for class in ["areacannon", "areamissile"] {
            assert!(hurt(profile, launcher(class)), "{profile:?} {class}");
        }
    }
    for profile in HOOKS {
        assert!(!hurt(profile, cannon(1)), "{profile:?}: the cannon rolls");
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

/// A torpedo outlives its object and still does its damage; saved and loaded in mid-life, all goes on the same.
#[test]
fn an_effect_objects_torpedoes_outlive_it_through_a_save() {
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
        let mut weapon = beam_launcher("areacannon", 6);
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

/// The regular beam does its damage at the end of its life. The object has no hull, and its beam lands all the same;
/// but a beam ends with its object, while a torpedo flies on.
#[test]
fn an_effect_objects_beam_lands_without_a_hull_and_ends_with_the_object() {
    for profile in FAMILY {
        for class in ["areacannon", "areamissile"] {
            for (beam, life, hits) in [(true, 20, 1), (true, 6, 0), (false, 6, 1)] {
                let mut weapon = if beam { beam_launcher(class, 10) } else { launcher(class) };
                weapon.shot_speed = Fixed::from_int(300);
                weapon.refire = 1000;
                let mut sim = sim(profile, Some(life), weapon);
                let object = spawn(&mut sim, "ball", 0, 0);
                let enemy = spawn(&mut sim, "craft", 1, 250);
                let landed: usize = (0..60).map(|_| sim.step(&[]).events.iter()
                    .filter(|e| matches!(e, SimEvent::Hit { target, by, .. } if (*target, *by) == (enemy, object))).count()).sum();
                assert_eq!(landed, hits, "{profile:?} {class}, beam {beam}, life {life}");
                assert_eq!(sim.units.get(enemy).unwrap().hull[0] < Fixed::from_int(100_000), hits > 0, "{profile:?} {class}, beam {beam}, life {life}");
            }
        }
    }
}

/// `hitCondition` 1 spares enemies and 2 allies, own craft included; neutrals are hit by all of 0 to 2.
#[test]
fn an_effect_object_tells_allies_and_neutrals_from_enemies() {
    for profile in FAMILY {
        for class in ["areacannon", "areamissile"] {
            for condition in 0..=2 {
                let mut weapon = launcher(class);
                weapon.area_volley = Some(AreaVolley { max_targets: 20, hit_condition: condition });
                let mut sim = sim(profile, Some(1000), weapon);
                let object = spawn(&mut sim, "ball", 0, 0);
                let ids = [(0, 60), (2, 90), (7, 120), (1, 150)].map(|(owner, x)| spawn(&mut sim, "craft", owner, x));
                let shots = fired(&mut sim, object, 5).concat();
                let wanted = [condition != 2, condition != 2, true, condition != 1];
                assert_eq!(ids.map(|id| shots.contains(&Target::Entity(id))), wanted, "{profile:?} {class} {condition}: own, ally, neutral, enemy");
            }
        }
    }
}

/// Above 2 the two launchers read the number differently in Roots, whatever ordnance they fire: 8 is a valid enemy to
/// the cannon and an ally with a damaged hull to the missile.
#[test]
fn the_launchers_class_and_not_its_ordnance_picks_the_table() {
    for (class, takes) in [("areacannon", 1), ("areamissile", 0)] {
        let mut weapon = beam_launcher(class, 10);
        weapon.area_volley = Some(AreaVolley { max_targets: 20, hit_condition: 8 });
        let mut sim = sim(Profile::Fo4, Some(1000), weapon);
        let object = spawn(&mut sim, "ball", 0, 0);
        let ids = [0, 1].map(|owner| spawn(&mut sim, "craft", owner, 100 + 50 * i32::from(owner)));
        for id in ids {
            sim.units.get_mut(id).unwrap().hull[0] = Fixed::from_int(90_000);
        }
        assert_eq!(fired(&mut sim, object, 5).concat(), [Target::Entity(ids[takes])], "{class}");
    }
}

/// An object a mission script makes fires like any other.
#[test]
fn an_effect_object_a_mission_makes_fires() {
    use crate::command::Edit;
    for profile in FAMILY {
        let mut sim = sim(profile, Some(5), launcher("areamissile"));
        let enemy = spawn(&mut sim, "craft", 1, 100);
        let odf = sim.content().unwrap().key("ball").unwrap();
        let make = Edit::Spawn { odf, player: PlayerId(0), pos: Vec3::ZERO, heading: (Fixed::ONE, Fixed::ZERO) };
        let mut events = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(make) }]).events;
        for _ in 0..10 {
            events.extend(sim.step(&[]).events);
        }
        let shots = events.iter().filter(|e| matches!(e, SimEvent::Fired { target: Target::Entity(t), .. } if *t == enemy)).count();
        assert_eq!(shots, 1, "{profile:?}");
        assert!(sim.units.iter().all(|u| u.def != odf), "{profile:?}: gone");
    }
}

/// A unit goes through its dying phase first, and by then the object is gone, or its torpedo landed after it. The view
/// still knows whose kill it was, through a save too, and forgets the object afterwards.
#[test]
fn an_effect_objects_kill_is_its_teams_after_it_is_gone() {
    for profile in FAMILY {
        for (beam, life) in [(true, 12), (false, 4)] {
            let name = format!("{profile:?}, beam {beam}");
            let mut weapon = if beam { beam_launcher("areacannon", 6) } else { launcher("areamissile") };
            weapon.shot_speed = Fixed::from_int(300);
            weapon.refire = 1000;
            let mut sim = sim(profile, Some(life), weapon);
            let object = spawn(&mut sim, "ball", 0, 0);
            let victim = spawn(&mut sim, "frail", 1, 250);
            let mut before = sim.view();
            let mut killed = false;
            for _ in 0..400 {
                if !sim.gone_objects.is_empty() {
                    let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
                    assert_eq!((loaded.digest(), &loaded.gone_objects), (sim.digest(), &sim.gone_objects), "{name}: loaded");
                    sim = loaded;
                }
                let out = sim.step(&[]);
                for event in &out.events {
                    if let SimEvent::Destroyed { id, by, .. } = event && *id == victim {
                        assert_eq!(*by, Some(object), "{name}");
                        assert!(!sim.units.contains(object), "{name}: gone by then");
                        assert_eq!(before.owner_of(object), Some(PlayerId(0)), "{name}: whose kill");
                        killed = true;
                    }
                }
                before = out.view.clone();
            }
            assert!(killed, "{name}: destroyed");
            assert!(sim.gone_objects.is_empty(), "{name}: forgotten");
        }
    }
}

/// The team's weapon upgrade counts for an object without a hull (`ordnance_damage_multiplier`).
#[test]
fn a_shot_of_an_object_without_a_hull_takes_the_teams_upgrade() {
    use crate::combat::weapons::ordnance_damage_multiplier;
    use crate::ship_upgrades::{Effect, ShipUpgrades};
    let mut sim = sim(Profile::Fo4, Some(1000), launcher("areamissile"));
    let object = spawn(&mut sim, "ball", 0, 0);
    let wreck = spawn(&mut sim, "craft", 0, 100);
    sim.units.get_mut(wreck).unwrap().hull[0] = Fixed::ZERO;
    let upgrades = ShipUpgrades::of_team(PlayerId(0), Effect::WeaponDamage, Fixed::from_int(2));
    assert_eq!(ordnance_damage_multiplier(&sim.units, &upgrades, object), Fixed::from_int(2));
    assert_eq!(ordnance_damage_multiplier(&sim.units, &upgrades, wreck), Fixed::ONE, "destroyed");
}

/// The Fleet Operations cannon with its own search, `hitMode` 4 (enemies), `count` targets a volley.
fn cannon(count: i32) -> WeaponDef {
    let mut w = launcher("cannonimp");
    (w.area_launcher, w.area_volley) = (false, None);
    w.cannon_targets = Some(CannonTargets { base: count, extra: 0, primary: false, repeat_targets: false,
        self_target: false, closest: true, relation: 4, invalid: 0, cloaked: 0 });
    w
}

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// A cannon that finds its targets itself fires at the nearest ones; one that waits for a primary target has none on an
/// effect object.
#[test]
fn a_searching_cannon_on_an_effect_object_fires_at_the_nearest() {
    for profile in HOOKS {
        for primary in [false, true] {
            let mut weapon = cannon(2);
            weapon.refire = 1000;
            weapon.cannon_targets.as_mut().unwrap().primary = primary;
            let mut sim = sim(profile, Some(1000), weapon);
            let object = spawn(&mut sim, "ball", 0, 0);
            let ids = [(1, 200), (1, 100), (1, 150), (0, 50)].map(|(owner, x)| spawn(&mut sim, "craft", owner, x));
            let wanted = if primary { vec![] } else { vec![Target::Entity(ids[1]), Target::Entity(ids[2])] };
            assert_eq!(fired(&mut sim, object, 20).concat(), wanted, "{profile:?}, primary {primary}");
        }
    }
}

/// With nobody to hit the cannon pays nothing and searches again on the next update; `alwaysDeductValues` pays and
/// reloads all the same.
#[test]
fn a_searching_cannon_pays_only_for_a_shot() {
    for profile in HOOKS {
        for always in [false, true] {
            let mut weapon = cannon(1);
            weapon.refire = 1000;
            weapon.shot_energy = Fixed::from_int(40);
            weapon.always_deduct_values = always;
            let mut sim = sim(profile, Some(1000), weapon);
            let object = spawn(&mut sim, "ball", 0, 0);
            assert_eq!(fired(&mut sim, object, 5).concat(), [], "{profile:?} {always}: nobody");
            let energy = |sim: &Sim| sim.specials.energy_of(object).unwrap();
            assert_eq!(energy(&sim), Fixed::from_int(if always { 60 } else { 100 }), "{profile:?} {always}: paid once or not");
            let enemy = spawn(&mut sim, "craft", 1, 100);
            let shots = fired(&mut sim, object, 5).concat();
            assert_eq!(shots, if always { vec![] } else { vec![Target::Entity(enemy)] }, "{profile:?} {always}");
            assert_eq!(energy(&sim), Fixed::from_int(60), "{profile:?} {always}: one volley");
        }
    }
}

/// `hitMode` 0 takes only what the object's team sees, and the object itself sees nothing; the named modes ask no sight.
#[test]
fn only_hit_mode_zero_asks_the_teams_sight() {
    for profile in HOOKS {
        for (mode, scout, hits) in [(0, false, false), (0, true, true), (4, false, true)] {
            let mut weapon = cannon(1);
            weapon.cannon_targets.as_mut().unwrap().relation = mode;
            let mut craft = UnitDef::new("craft", "craft");
            craft.hull = Fixed::from_int(100_000);
            let mut eye = frail();
            eye.sensor = Fixed::from_int(1000);
            let mut sim = with(ContentDb::builder().profile(profile).features(profile.features())
                .unit(ball(Some(1000), &weapon)).unit(craft).unit(eye).weapon(weapon).build().unwrap());
            let object = spawn(&mut sim, "ball", 0, 0);
            spawn(&mut sim, "craft", 1, 100);
            if scout {
                spawn(&mut sim, "frail", 0, 50);
            }
            assert_eq!(!fired(&mut sim, object, 5).concat().is_empty(), hits, "{profile:?} hitMode {mode}, scout {scout}");
        }
    }
}

/// A `hitMode` that names a relation finds a hidden craft; mode 0 does not.
#[test]
fn only_hit_mode_zero_passes_over_a_hidden_craft() {
    for profile in HOOKS {
        for mode in 0..=6 {
            let mut weapon = cannon(1);
            weapon.cannon_targets.as_mut().unwrap().relation = mode;
            let mut beacon = UnitDef::new("beacon", "craft");
            (beacon.hull, beacon.hidden) = (Fixed::from_int(100_000), true);
            let mut eye = frail();
            eye.sensor = Fixed::from_int(1000);
            let mut sim = with(ContentDb::builder().profile(profile).features(profile.features())
                .unit(ball(Some(1000), &weapon)).unit(beacon).unit(eye).weapon(weapon).build().unwrap());
            let object = spawn(&mut sim, "ball", 0, 0);
            // Modes 3, 5 and 6 want the owner's own side, the others take an enemy.
            let own = matches!(mode, 3 | 5 | 6);
            let hidden = spawn(&mut sim, "beacon", u8::from(!own), 100);
            if !own {
                // Mode 0 asks the side's sight, so somebody looks.
                spawn(&mut sim, "frail", 0, 500);
            }
            let shots = fired(&mut sim, object, 12).concat();
            assert_eq!(shots.contains(&Target::Entity(hidden)), mode != 0, "{profile:?} hitMode {mode}: {shots:?}");
        }
    }
}

/// An ordnance with a negative cost gives the object energy. In Roots its cannon also finds what is no craft or station;
/// such a thing takes no damage.
#[test]
fn a_cannon_that_gains_energy_finds_any_object_in_roots() {
    for profile in HOOKS {
        let mut weapon = cannon(1);
        weapon.refire = 1000;
        weapon.shot_energy = Fixed::from_int(-7);
        weapon.cannon_targets.as_mut().unwrap().relation = 1;
        let mut object = ball(Some(1000), &weapon);
        object.special_energy_max = Fixed::from_int(100);
        let mut craft = UnitDef::new("craft", "craft");
        craft.hull = Fixed::from_int(100_000);
        let mut moon = UnitDef::new("moon", "moon");
        moon.hull = Fixed::from_int(100);
        let mut sim = with(ContentDb::builder().profile(profile).features(profile.features())
            .unit(object).unit(craft).unit(moon).weapon(weapon).build().unwrap());
        let object = spawn(&mut sim, "ball", 0, 0);
        let (moon, ship) = (spawn(&mut sim, "moon", 7, 60), spawn(&mut sim, "craft", 1, 100));
        assert!(!super::super::cannon_targets::is_unit(sim.units.get(moon).unwrap()), "{profile:?}: the fixture");
        let def = sim.content().unwrap().unit(sim.units.get(object).unwrap().def).unwrap().clone();
        sim.specials.pay_energy(object, &def, Fixed::from_int(50));
        let wanted = if profile == Profile::Fo4 { moon } else { ship };
        assert_eq!(fired(&mut sim, object, 20).concat(), [Target::Entity(wanted)], "{profile:?}");
        assert_eq!(sim.units.get(moon).unwrap().hull[0], Fixed::from_int(100), "{profile:?}: no damage");
        assert_eq!(sim.specials.energy_of(object), Some(Fixed::from_int(57)), "{profile:?}");
    }
}

/// The energy is gained also when the ordnance does nothing STA64 knows; the target takes no hit then.
#[test]
fn a_cannon_gains_energy_without_an_effect_of_its_ordnance() {
    for profile in HOOKS {
        let mut weapon = cannon(1);
        weapon.refire = 1000;
        weapon.damage = Fixed::ZERO;
        weapon.shot_energy = Fixed::from_int(-7);
        let mut sim = sim(profile, Some(1000), weapon);
        let object = spawn(&mut sim, "ball", 0, 0);
        let ship = spawn(&mut sim, "craft", 1, 100);
        let def = sim.content().unwrap().unit(sim.units.get(object).unwrap().def).unwrap().clone();
        sim.specials.pay_energy(object, &def, Fixed::from_int(50));
        let events: Vec<_> = (0..20).flat_map(|_| sim.step(&[]).events).collect();
        assert!(events.iter().any(|e| matches!(e, SimEvent::Fired { target: Target::Entity(t), .. } if *t == ship)), "{profile:?}");
        assert!(!events.iter().any(|e| matches!(e, SimEvent::Hit { .. })), "{profile:?}: no attack");
        assert_eq!(sim.specials.energy_of(object), Some(Fixed::from_int(57)), "{profile:?}");
    }
}

/// A ship's cannon that gains energy finds a moon beside its target in Roots, and does it no damage either.
#[test]
fn a_ships_cannon_that_gains_energy_spares_a_moon() {
    for profile in HOOKS {
        let mut weapon = cannon(2);
        weapon.shot_energy = Fixed::from_int(-7);
        weapon.cannon_targets.as_mut().unwrap().relation = 1;
        let mut gunship = UnitDef::new("gunship", "craft");
        gunship.hardpoints = ball(None, &weapon).hardpoints;
        gunship.hull = Fixed::from_int(1000);
        let mut craft = UnitDef::new("craft", "craft");
        craft.hull = Fixed::from_int(100_000);
        let mut moon = UnitDef::new("moon", "moon");
        moon.hull = Fixed::from_int(100);
        let mut sim = with(ContentDb::builder().profile(profile).features(profile.features())
            .unit(gunship).unit(craft).unit(moon).weapon(weapon).build().unwrap());
        let gunship = spawn(&mut sim, "gunship", 0, 0);
        let (moon, ship) = (spawn(&mut sim, "moon", 7, 60), spawn(&mut sim, "craft", 1, 100));
        let attack = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![gunship], target: ship }) };
        let mut events = sim.step(&[attack]).events;
        events.extend((0..200).flat_map(|_| sim.step(&[]).events));
        let shot_at = |id| events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, target: Target::Entity(t), .. } if *shooter == gunship && *t == id));
        let hit = |id| events.iter().any(|e| matches!(e, SimEvent::Hit { target, .. } if *target == id));
        assert!(shot_at(ship) && hit(ship), "{profile:?}");
        assert_eq!(shot_at(moon), profile == Profile::Fo4, "{profile:?}");
        assert!(!hit(moon), "{profile:?}");
        assert_eq!(sim.units.get(moon).unwrap().hull[0], Fixed::from_int(100), "{profile:?}: no damage");
    }
}

/// Roots triggers an object's `special` weapons as well, the other games do not.
#[test]
fn only_roots_fires_an_effect_objects_specials() {
    for profile in HOOKS {
        for mut weapon in [cannon(1), launcher("areacannon"), launcher("areamissile")] {
            weapon.base.special = Some(true);
            let class = weapon.launcher.0.clone();
            let mut sim = sim(profile, Some(1000), weapon);
            let object = spawn(&mut sim, "ball", 0, 0);
            spawn(&mut sim, "craft", 1, 100);
            assert_eq!(!fired(&mut sim, object, 5).concat().is_empty(), profile == Profile::Fo4, "{profile:?} {class}");
        }
    }
}

/// The numbered delays run on an object as on a ship, and an object saved with its place in them and in `targetLoop`'s
/// list goes on the same.
#[test]
fn an_effect_objects_cannon_keeps_its_cycle_and_its_loop_through_a_save() {
    for profile in [Profile::FleetOps4, Profile::Fo4] {
        let mut weapon = cannon(1);
        weapon.cannon_targets.as_mut().unwrap().repeat_targets = true;
        weapon.cannon_cycle = Some(sta_content::def::CannonCycleDef { delays: vec![3, 7], repeat_at: 1, ready_idle_reset: 0 });
        let mut sim = sim(profile, Some(1000), weapon);
        let object = spawn(&mut sim, "ball", 0, 0);
        let ids = [100, 150].map(|x| spawn(&mut sim, "craft", 1, x));
        let volleys = fired(&mut sim, object, 12);
        let at: Vec<_> = volleys.iter().enumerate().filter(|(_, v)| !v.is_empty()).map(|(tick, v)| (tick, v[0])).collect();
        let first = at[0].0;
        assert_eq!(at, [(first, Target::Entity(ids[0])), (first + 3, Target::Entity(ids[1])), (first + 10, Target::Entity(ids[0]))], "{profile:?}");
        let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!(fired(&mut loaded, object, 30), fired(&mut sim, object, 30), "{profile:?}");
        assert_eq!(loaded.digest(), sim.digest(), "{profile:?}");
    }
}

/// Stock Armada II's own ultritium burst, cast by a ship that carries it: its ball damages a ship beside it, at most
/// once for each of its shots, with the caster gone as well. The other games make their effect objects by replacement:
/// [`installed_effect_objects_damage_a_ship_beside_them`].
///
/// Install-gated (docs/GATED_TESTS.md).
#[test]
fn an_installed_ultritium_burst_damages_a_ship_beside_it() {
    use crate::command::Edit;
    use crate::world::EntityKind;
    use sta_testkit::Kind;
    for (kind, profile) in [(Kind::StockSecond, Profile::Sta2Classic)] {
        let Some(vfs) = sta_testkit::install_with_mod(kind).and_then(|found| found.mount()) else { continue };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile);
        // A weapon that makes a ball with a weapon to fire, on a craft that carries it.
        let ball_of = |w: &WeaponDef| {
            matches!(w.a2_special?.effect, A2Effect::Stock(StockSpecial::Field { kind: FieldKind::Ultritium, .. })).then_some(())?;
            let ball = db.unit(db.key(w.stock_object.as_deref()?)?)?;
            ball.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(|w| w.damage > Fixed::ZERO && super::fires(&db, ball, w))).then_some(ball.key)
        };
        let Some((caster, slot, burst, ball)) = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && u.hull > Fixed::ZERO).find_map(|unit| {
            crate::specials::specials_indexed(&db, unit).enumerate()
                .find_map(|(slot, (_, _, w))| Some((unit.key, u8::try_from(slot).ok()?, w.key, ball_of(w)?)))
        }) else {
            sta_testkit::skip(&format!("{profile:?}: no craft carries an ultritium burst"));
            continue;
        };
        let target = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden && u.hardpoints.is_empty() && !u.invalid_as_target)
            .filter(|u| u.hull > Fixed::ZERO).max_by_key(|u| (u.hull, u.key)).expect("an unarmed craft").key;
        let tree = sta_content::TechTree::parse("fixture.tt", &format!("{}.odf 0\n", db.weapon(burst).unwrap().odf)).0;
        let db = Arc::new(db.with_tech_tree(tree));
        let range = db.weapon(burst).unwrap().range;
        let mut sim = with_shared(db.clone());
        let ahead = (Fixed::ZERO, Fixed::ONE);
        let centre = Vec3 { z: range * Fixed::from_f64(0.75), ..Vec3::ZERO };
        let ship = sim.spawn_def(caster, PlayerId(0), Vec3::ZERO, ahead).unwrap();
        let victim = sim.spawn_def(target, PlayerId(1), Vec3 { x: Fixed::from_int(60), ..centre }, ahead).unwrap();
        let quiet = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Alert(ship, crate::command::AlertState::Green)) };
        let mut cast = Vec::from([quiet]);
        let (mut balls, mut shots, mut hits, mut after) = (Vec::new(), 0, 0, 0);
        let mut health = Vec::new();
        for step in 0..900 {
            if step == 90 {
                let order = Order::Special { units: vec![ship], slot, target: Target::Point(centre) };
                cast.push(Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) });
            }
            let out = sim.step(&std::mem::take(&mut cast));
            balls.extend(out.view.units.iter().filter(|u| u.def == ball).map(|u| u.id));
            balls.dedup();
            if !balls.is_empty() && out.view.unit(ship).is_some() {
                // The caster's own weapons would join in.
                cast.push(Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::Remove(ship)) });
            }
            for event in &out.events {
                match event {
                    SimEvent::Fired { shooter, target: Target::Entity(t), .. } if balls.contains(shooter) && *t == victim => shots += 1,
                    SimEvent::Hit { target, by, .. } if *target == victim => {
                        assert!(balls.contains(by), "{profile:?}: only the ball does damage");
                        hits += 1;
                        after = step;
                    }
                    _ => {}
                }
            }
            health.push(out.view.unit(victim).map(|u| u.hull[0] + u.shields.iter().fold(Fixed::ZERO, |sum, s| sum + s[0])));
        }
        assert_eq!(balls.len(), 1, "{profile:?}: one ball");
        assert!((1..=shots).contains(&hits), "{profile:?}: {hits} hits by {shots} shots");
        assert!(health[after] < health[89], "{profile:?}: damaged");
        eprintln!("{profile:?}: {shots} shots, {hits} hits");
    }
}

/// Every effect object of the installed games with a damaging area launcher or searching cannon that takes enemies:
/// placed beside an enemy ship, it fires at it, hits it at most once for each shot, and each game's hits do damage. (A shot
/// may miss, so one object need not hit.)
///
/// Install-gated (docs/GATED_TESTS.md), over every game of the family that is set.
#[test]
fn installed_effect_objects_damage_a_ship_beside_them() {
    use crate::world::EntityKind;
    use sta_testkit::Kind;
    for (kind, profile) in [
        (Kind::StockSecond, Profile::Sta2Classic), (Kind::DominionWar, Profile::Fo3),
        (Kind::Evolution, Profile::FleetOps4), (Kind::ModFamily, Profile::Fo4),
    ] {
        let Some(vfs) = sta_testkit::install_with_mod(kind).and_then(|found| found.mount()) else { continue };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile);
        let target = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden && u.hardpoints.is_empty() && !u.invalid_as_target)
            .filter(|u| u.hull > Fixed::ZERO).max_by_key(|u| (u.hull, u.key)).expect("an unarmed craft").key;
        let balls: Vec<_> = db.units().filter(|ball| ball.life.is_some_and(|life| life > 1) && ball.hardpoints.iter().any(|hp| db.weapon(hp.weapon.key).is_some_and(|w|
            w.damage > Fixed::ZERO && super::fires(&db, ball, w)
                && (w.area_volley.is_some_and(|area| matches!(area.hit_condition, 0 | 2 | 3)) || w.cannon_targets.is_some_and(|rule| matches!(rule.relation, 1 | 2 | 4) && rule.cloaked != 2 && rule.invalid != 2))))).map(|u| u.key).collect();
        if balls.is_empty() {
            sta_testkit::skip(&format!("{profile:?}: no effect object damages enemies"));
            continue;
        }
        let db = Arc::new(db);
        let mut hitting = 0;
        for (n, &ball) in balls.iter().enumerate() {
            let mut sim = with_shared(db.clone());
            let ahead = (Fixed::ZERO, Fixed::ONE);
            let object = sim.spawn_def(ball, PlayerId(0), Vec3::ZERO, ahead).unwrap();
            let victim = sim.spawn_def(target, PlayerId(1), Vec3 { x: Fixed::from_int(40), ..Vec3::ZERO }, ahead).unwrap();
            let health = |sim: &Sim| sim.units.get(victim).map(|u| u.hull[0] + u.shields.now.iter().fold(Fixed::ZERO, |sum, s| sum + *s));
            let (full, mut lowest) = (health(&sim), health(&sim));
            let (mut shots, mut hits) = (0, 0);
            for _ in 0..1200 {
                for event in sim.step(&[]).events {
                    match event {
                        SimEvent::Fired { shooter, target: Target::Entity(t), .. } if shooter == object && t == victim => shots += 1,
                        SimEvent::Hit { target, by, .. } if target == victim => {
                            assert_eq!(by, object, "{profile:?} object {n}: only it does damage");
                            hits += 1;
                        }
                        _ => {}
                    }
                }
                lowest = lowest.min(health(&sim));
            }
            assert!(shots > 0 && hits <= shots, "{profile:?} object {n}: {hits} hits by {shots} shots");
            assert_eq!(lowest < full, hits > 0, "{profile:?} object {n}: damaged by a hit only");
            hitting += usize::from(hits > 0);
            if hits == 0 {
                eprintln!("{profile:?}: {shots} shots and no hit by {}", db.unit(ball).unwrap().odf);
            }
        }
        assert!(hitting > 0, "{profile:?}: no object hits");
        eprintln!("{profile:?}: {} objects, {hitting} hit", balls.len());
    }
}

/// The searching cannons of the installed games' own effect objects, those without damage of their own too, fire at an
/// enemy or an own ship beside the object. One made for something else (a cloaked ship, a class its
/// `validTargets` names) stays silent and is named in the output.
///
/// Install-gated (docs/GATED_TESTS.md), over every game with the Fleet Operations hooks that is set.
#[test]
fn installed_effect_objects_fire_their_searching_cannons() {
    use crate::world::EntityKind;
    use sta_testkit::Kind;
    for (kind, profile) in [(Kind::DominionWar, Profile::Fo3), (Kind::Evolution, Profile::FleetOps4), (Kind::ModFamily, Profile::Fo4)] {
        let Some(vfs) = sta_testkit::install_with_mod(kind).and_then(|found| found.mount()) else { continue };
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        let (db, _) = ContentDb::load(&vfs, &index).unwrap();
        assert_eq!(db.profile(), profile);
        let target = db.units().filter(|u| EntityKind::of_def(u) == EntityKind::Craft && !u.hidden && u.hardpoints.is_empty() && !u.invalid_as_target)
            .filter(|u| u.hull > Fixed::ZERO).max_by_key(|u| (u.hull, u.key)).expect("an unarmed craft").key;
        let cannons: Vec<_> = db.units().filter(|ball| ball.life.is_some_and(|life| life > 1))
            .flat_map(|ball| ball.hardpoints.iter().map(move |hp| (ball, hp.weapon.key)))
            .filter(|&(ball, weapon)| db.weapon(weapon).is_some_and(|w| w.cannon_targets.is_some() && super::fires(&db, ball, w)))
            .map(|(ball, weapon)| (ball.key, weapon)).collect();
        let db = Arc::new(db);
        let mut silent = Vec::new();
        for &(ball, cannon) in &cannons {
            let mut sim = with_shared(db.clone());
            let ahead = (Fixed::ZERO, Fixed::ONE);
            let object = sim.spawn_def(ball, PlayerId(0), Vec3::ZERO, ahead).unwrap();
            let ships = [(0, -40), (1, 40)].map(|(owner, x)| sim.spawn_def(target, PlayerId(owner), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, ahead).unwrap());
            let fired = (0..900).any(|_| sim.step(&[]).events.iter().any(|event| matches!(event,
                SimEvent::Fired { shooter, weapon, target: Target::Entity(t), .. } if *shooter == object && *weapon == cannon && ships.contains(t))));
            if !fired {
                silent.push(format!("{} {}", db.unit(ball).unwrap().odf, db.weapon(cannon).unwrap().odf));
            }
        }
        eprintln!("{profile:?}: {} of {} cannons fire, silent: {silent:?}", cannons.len() - silent.len(), cannons.len());
        assert!(silent.len() < cannons.len(), "{profile:?}");
    }
}

/// `launcher` with an ordnance that has an effect of its own. It keeps its damage, which does nothing.
fn with_effect(mut launcher: WeaponDef, effect: OrdnanceEffect) -> WeaponDef {
    launcher.ordnance_effect = Some(effect);
    launcher
}

/// A game with [`ball`] and its `weapon`, a craft with shields, a moon and the object `made`, which lives 200 ticks.
fn effect_sim(profile: Profile, weapon: WeaponDef, change: impl FnOnce(&mut UnitDef)) -> Sim {
    let mut object = ball(Some(200), &weapon);
    change(&mut object);
    let mut craft = UnitDef::new("craft", "craft");
    craft.hull = Fixed::from_int(1000);
    craft.shields.max = Fixed::from_int(400);
    let mut moon = UnitDef::new("moon", "moon");
    moon.hull = Fixed::from_int(100);
    let mut burst = launcher("areamissile");
    (burst.odf, burst.refire) = ("second".into(), 1000);
    let mut made = ball(Some(200), &burst);
    made.odf = "made".into();
    with(ContentDb::builder().profile(profile).features(profile.features())
        .unit(object).unit(craft).unit(moon).unit(made).weapon(weapon).weapon(burst).build().unwrap())
}

fn count(sim: &Sim, name: &str) -> usize {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.units.iter().filter(|u| u.def == key).count()
}

/// The effect comes in the tick of the shot; nothing flies, nothing is hit, and the ordnance's damage does nothing.
#[test]
fn an_effect_objects_pause_holds_the_enemies_around_its_target() {
    for profile in FAMILY {
        for class in ["areamissile", "areacannon"] {
            let pause = OrdnanceEffect::Pause { radius: Fixed::from_int(50), duration: 30 };
            let mut sim = effect_sim(profile, with_effect(launcher(class), pause), |_| {});
            let object = spawn(&mut sim, "ball", 0, 0);
            let (ally, enemy, near, away) = (spawn(&mut sim, "craft", 2, 110), spawn(&mut sim, "craft", 1, 100), spawn(&mut sim, "craft", 1, 140), spawn(&mut sim, "craft", 1, 900));
            let events = sim.step(&[]).events;
            assert!(events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == object)), "{profile:?} {class}");
            assert_eq!([ally, enemy, near, away].map(|id| sim.specials.stasis(id, sim.clock)), [false, true, true, false], "{profile:?} {class}");
            // Every shot of the volley warns; the event's own interval keeps the client from saying it three times.
            let mut warnings: Vec<_> = events.iter().filter_map(|e| match e {
                SimEvent::PauseLanded { owner, weapon, at } => Some((*owner, *weapon, at.x)),
                _ => None,
            }).collect();
            warnings.sort_unstable();
            let burst = sim.content().unwrap().key("burst").unwrap();
            assert_eq!(warnings, [100, 110, 140].map(|x| (PlayerId(0), burst, Fixed::from_int(x))), "{profile:?} {class}");
            let hits = (0..20).flat_map(|_| sim.step(&[]).events).chain(events).filter(|e| matches!(e, SimEvent::Hit { .. })).count();
            assert_eq!(hits, 0, "{profile:?} {class}: does damage");
        }
    }
}

/// The ordnance that acts at once asks the hit roll from a cannon that finds its targets, never from an area launcher.
#[test]
fn an_effect_objects_pause_can_miss_from_a_searching_cannon_only() {
    for profile in HOOKS {
        for (mut weapon, hits) in [(cannon(1), false), (launcher("areamissile"), true)] {
            weapon.base.hit_chance = Some(sta_content::Lookup { base: Fixed::ZERO, rows: std::iter::empty::<(Arc<str>, Fixed)>().collect() });
            let class = weapon.launcher.0.clone();
            let mut sim = effect_sim(profile, with_effect(weapon, OrdnanceEffect::Pause { radius: Fixed::from_int(50), duration: 30 }), |_| {});
            let object = spawn(&mut sim, "ball", 0, 0);
            let enemy = spawn(&mut sim, "craft", 1, 100);
            let fired = sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == object));
            assert!(fired, "{profile:?} {class}: fires");
            assert_eq!(sim.specials.stasis(enemy, sim.clock), hits, "{profile:?} {class}");
        }
    }
}

#[test]
fn an_effect_object_chants_at_its_target_and_charges_its_shields() {
    for profile in FAMILY {
        let chant = OrdnanceEffect::Chant { fire: Fixed::ONE, repair: Fixed::ONE, damage: Fixed::from_int(3), speed: Fixed::ONE, duration: 50 };
        let mut sim = effect_sim(profile, with_effect(launcher("areamissile"), chant), |_| {});
        spawn(&mut sim, "ball", 0, 0);
        let ship = spawn(&mut sim, "craft", 0, 100);
        let free = spawn(&mut sim, "craft", 0, 900);
        steps(&mut sim, 1);
        let db = sim.content().unwrap();
        assert_eq!([ship, free].map(|id| sim.specials.a2_chant(db, id, sim.clock).is_some()), [true, false], "{profile:?}");

        let mut weapon = with_effect(launcher("areamissile"), OrdnanceEffect::ShieldCharge { rate: Fixed::from_int(60) });
        weapon.refire = 1000;
        let mut sim = effect_sim(profile, weapon, |object| (object.special_energy_max, object.special_energy_rate) = (Fixed::from_int(5), Fixed::ZERO));
        spawn(&mut sim, "ball", 0, 0);
        let ship = spawn(&mut sim, "craft", 0, 100);
        sim.units.get_mut(ship).unwrap().shields.now[0] = Fixed::from_int(10);
        steps(&mut sim, 2);
        let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).expect("loads");
        steps(&mut sim, 60);
        // Its craft has no recharge of its own: what it gained is the object's whole pool.
        assert_eq!(sim.units.get(ship).unwrap().shields.now[0], Fixed::from_int(15), "{profile:?}");
    }
}

/// A made object stands at the target, belongs to the maker's team and fires from the next tick on.
#[test]
fn an_effect_object_makes_an_object_that_fires_in_its_turn() {
    for profile in FAMILY {
        let mut weapon = with_effect(launcher("areamissile"), OrdnanceEffect::MakeObject { object: "made".into() });
        weapon.refire = 1000;
        let mut sim = effect_sim(profile, weapon, |_| {});
        spawn(&mut sim, "ball", 0, 0);
        let ship = spawn(&mut sim, "craft", 1, 100);
        steps(&mut sim, 1);
        let key = sim.content().unwrap().key("made").unwrap();
        let made = sim.units.iter().find(|u| u.def == key).map(|u| (u.id, u.owner, u.pos.x)).expect("made");
        assert_eq!((made.1, made.2), (PlayerId(0), Fixed::from_int(100)), "{profile:?}");
        assert_eq!(fired(&mut sim, made.0, 5), [vec![Target::Entity(ship)], vec![], vec![], vec![], vec![]], "{profile:?}");
        // One shot of the made object, and nothing for the making.
        steps(&mut sim, 20);
        assert_eq!(sim.units.get(ship).unwrap().shields.now[0], Fixed::from_int(390), "{profile:?}");
        assert_eq!(count(&sim, "made"), 1, "{profile:?}");
    }
}

/// An area cannon with nobody in reach fires at a point, and its object stands there.
#[test]
fn an_area_cannon_makes_its_object_at_a_point_too() {
    for profile in FAMILY {
        let mut weapon = with_effect(launcher("areacannon"), OrdnanceEffect::MakeObject { object: "made".into() });
        weapon.refire = 1000;
        let mut sim = effect_sim(profile, weapon, |_| {});
        let object = spawn(&mut sim, "ball", 0, 0);
        let shots = fired(&mut sim, object, 1).concat();
        let key = sim.content().unwrap().key("made").unwrap();
        let places: Vec<_> = sim.units.iter().filter(|u| u.def == key).map(|u| Target::Point(u.pos)).collect();
        assert_eq!(shots.len(), 1, "{profile:?}");
        assert_eq!(places, shots, "{profile:?}");
    }
}

/// A cannon that gains energy finds a moon in Roots: the object is made there, and the moon takes no harm.
#[test]
fn a_moon_is_a_place_for_an_object_in_roots() {
    let mut weapon = with_effect(cannon(1), OrdnanceEffect::MakeObject { object: "made".into() });
    (weapon.refire, weapon.shot_energy) = (1000, Fixed::from_int(-7));
    weapon.cannon_targets.as_mut().unwrap().relation = 1;
    let mut sim = effect_sim(Profile::Fo4, weapon, |_| {});
    spawn(&mut sim, "ball", 0, 0);
    let moon = spawn(&mut sim, "moon", 7, 60);
    steps(&mut sim, 5);
    assert_eq!(count(&sim, "made"), 1);
    assert_eq!(sim.units.get(moon).unwrap().hull[0], Fixed::from_int(100));
}

/// Only Roots triggers an object's `special` launchers.
#[test]
fn only_roots_makes_an_object_with_a_special_launcher() {
    for profile in FAMILY {
        let mut weapon = with_effect(launcher("areamissile"), OrdnanceEffect::MakeObject { object: "made".into() });
        weapon.base.special = Some(true);
        weapon.refire = 1000;
        let mut sim = effect_sim(profile, weapon, |_| {});
        spawn(&mut sim, "ball", 0, 0);
        spawn(&mut sim, "craft", 1, 100);
        steps(&mut sim, 3);
        assert_eq!(count(&sim, "made"), usize::from(profile == Profile::Fo4), "{profile:?}");
    }
}

/// An object that makes its own kind makes one generation a tick, however fast its weapon is.
#[test]
fn a_chain_of_objects_grows_by_one_generation_a_tick() {
    for profile in FAMILY {
        let mut weapon = with_effect(launcher("areamissile"), OrdnanceEffect::MakeObject { object: "ball".into() });
        weapon.refire = 1000;
        let mut sim = effect_sim(profile, weapon, |_| {});
        spawn(&mut sim, "ball", 0, 0);
        spawn(&mut sim, "craft", 1, 100);
        let grown: Vec<usize> = (0..5).map(|_| { steps(&mut sim, 1); count(&sim, "ball") }).collect();
        assert_eq!(grown, [2, 3, 4, 5, 6], "{profile:?}");
    }
}

/// A ship's own regular weapon with such an ordnance does the same.
#[test]
fn a_ships_regular_weapon_makes_its_object() {
    for profile in FAMILY {
        let mut weapon = with_effect(launcher("cannon"), OrdnanceEffect::MakeObject { object: "made".into() });
        (weapon.area_launcher, weapon.area_volley, weapon.refire) = (false, None, 1000);
        let mut sim = effect_sim(profile, weapon, |object| {
            (object.class, object.life, object.hull, object.odf) = (ClassLabel::new("craft"), None, Fixed::from_int(100), "ball".into());
            object.sensor = Fixed::from_int(1000);
        });
        let ship = spawn(&mut sim, "ball", 0, 0);
        let target = spawn(&mut sim, "craft", 1, 100);
        sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![ship], target }) }]);
        steps(&mut sim, 100);
        assert_eq!(count(&sim, "made"), 1, "{profile:?}");
    }
}

/// A disruptor flies: its target's weapons go off when it hits. The object pays for the shot.
#[test]
fn an_effect_objects_disruptor_switches_weapons_off() {
    use crate::command::Subsystem::Weapons;
    for profile in FAMILY {
        let mut weapon = with_effect(launcher("areacannon"), OrdnanceEffect::DisableWeapons { duration: 60 });
        weapon.area_volley = Some(AreaVolley { max_targets: 1, hit_condition: 2 });
        (weapon.class, weapon.damage) = (ClassLabel::new("myotron"), Fixed::ZERO);
        (weapon.refire, weapon.shot_energy, weapon.shot_speed) = (1000, Fixed::from_int(7), Fixed::from_int(100));
        let mut sim = effect_sim(profile, weapon, |object| object.special_energy_rate = Fixed::ZERO);
        let object = spawn(&mut sim, "ball", 0, 0);
        let (ally, enemy) = (spawn(&mut sim, "craft", 0, 50), spawn(&mut sim, "craft", 1, 100));
        assert!(sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == object)), "{profile:?}: fires");
        // The shot takes a second to its target.
        for _ in 0..15 {
            assert!(!sim.specials.a2_held(enemy, Weapons, sim.clock), "{profile:?}: still in flight");
            steps(&mut sim, 1);
        }
        steps(&mut sim, 25);
        let mut sim = Sim::from_snapshot(&sim.snapshot(), sim.content().cloned()).expect("loads");
        let db = sim.content().unwrap();
        let def = db.unit(sim.units.get(object).unwrap().def).unwrap();
        assert_eq!(sim.specials.energy_left(object, def), Fixed::from_int(93), "{profile:?}");
        let off = |sim: &Sim| [ally, enemy].map(|id| sim.specials.a2_held(id, Weapons, sim.clock));
        assert_eq!(off(&sim), [false, true], "{profile:?}");
        steps(&mut sim, 70);
        assert_eq!(off(&sim), [false, false], "{profile:?}: for its time only");
    }
}

/// Roots: the higher values of `hitCondition` choose for ordnance without damage too.
#[test]
fn hit_condition_chooses_whom_an_effect_objects_special_ordnance_reaches() {
    use crate::command::Subsystem::Weapons;
    // The missile's 3: own and allied craft with worn shields.
    let mut weapon = with_effect(launcher("areamissile"), OrdnanceEffect::ShieldCharge { rate: Fixed::from_int(60) });
    (weapon.area_volley, weapon.refire) = (Some(AreaVolley { max_targets: 20, hit_condition: 3 }), 1000);
    let mut sim = effect_sim(Profile::Fo4, weapon, |object| (object.special_energy_max, object.special_energy_rate) = (Fixed::from_int(20), Fixed::ZERO));
    spawn(&mut sim, "ball", 0, 0);
    let ships = [(0, 100), (0, 50), (1, 60)].map(|(owner, x)| spawn(&mut sim, "craft", owner, x));
    for worn in [ships[0], ships[2]] {
        sim.units.get_mut(worn).unwrap().shields.now[0] = Fixed::from_int(10);
    }
    steps(&mut sim, 60);
    assert_eq!(ships.map(|id| sim.units.get(id).unwrap().shields.now[0]), [30, 400, 10].map(Fixed::from_int));

    // The cannon's 7: own and allied craft.
    let mut weapon = with_effect(launcher("areacannon"), OrdnanceEffect::DisableWeapons { duration: 60 });
    (weapon.class, weapon.damage) = (ClassLabel::new("myotron"), Fixed::ZERO);
    (weapon.area_volley, weapon.refire) = (Some(AreaVolley { max_targets: 20, hit_condition: 7 }), 1000);
    let mut sim = effect_sim(Profile::Fo4, weapon, |_| {});
    spawn(&mut sim, "ball", 0, 0);
    let ships = [(0, 100), (1, 60)].map(|(owner, x)| spawn(&mut sim, "craft", owner, x));
    steps(&mut sim, 20);
    assert_eq!(ships.map(|id| sim.specials.a2_held(id, Weapons, sim.clock)), [true, false]);
}
