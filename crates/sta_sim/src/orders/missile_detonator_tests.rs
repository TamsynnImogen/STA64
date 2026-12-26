use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const DETONATING: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn ship(name: &str, mounts: &[&str], detonator: Option<&str>) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.crew = Fixed::from_int(40);
    u.special_energy_max = Fixed::from_int(500);
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.sensor = Fixed::from_int(3000);
    u.stats.missile_detonator = detonator.map(str::to_owned);
    u
}

/// A detonator special (range 300) on `missile`, which has no regular weapon, and on `gunship`,
/// whose regular weapon reaches 100.
fn sim(profile: Profile) -> Sim {
    sim_with(profile, None)
}

/// [`sim`] with `missile`'s `canAttack` set.
fn sim_with(profile: Profile, can_attack: Option<bool>) -> Sim {
    let mut det = WeaponDef::new("det", "det", WeaponKind::Beam);
    det.base.special = Some(true);
    det.range = Fixed::from_int(300);
    det.energy_cost = Fixed::ONE;
    det.a2_special = Some(A2SpecialDef {
        effect: A2Effect::SensorJammer, target: A2Target::Entity, duration: 50, flight: 100,
        max_targets: 1, hit_condition: 0, projectile: false,
    });
    let mut gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
    gun.range = Fixed::from_int(100);
    gun.damage = Fixed::ONE;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit({ let mut m = ship("missile", &["det"], Some("det")); m.stats.can_attack = can_attack; m })
        .unit(ship("gunship", &["gun", "det"], Some("det")))
        .unit(ship("target", &[], None))
        .weapon(det).weapon(gun).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

fn spawn(sim: &mut Sim, name: &str, player: u8, x: i32) -> EntityId {
    let key = sim.content.as_ref().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn attack(unit: EntityId, target: EntityId) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![unit], target }) }
}

#[test]
fn each_game_gets_its_use_of_the_detonator() {
    use super::DetonatorUse;
    let games = |detonator_use| Profile::ALL.into_iter().filter(|&p| DetonatorUse::of(p) == detonator_use).collect::<Vec<_>>();
    assert_eq!(games(DetonatorUse::IsTheOrder), [Profile::Fo4, Profile::FleetOps4, Profile::Fo3, Profile::Sta2Classic]);
    assert_eq!(games(DetonatorUse::EndsTheAttack), [Profile::Native]);
    assert_eq!(games(DetonatorUse::Ignored), [Profile::Sta1Classic]);
}

#[test]
fn an_unarmed_craft_takes_an_attack_order_through_its_detonator_except_in_armada_one() {
    for profile in DETONATING.into_iter().chain([Profile::Sta1Classic]) {
        let mut sim = sim(profile);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        sim.step(&[attack(missile, target)]);
        let takes = profile != Profile::Sta1Classic;
        assert_eq!(sim.weapons.attack_of(missile) == Some(target), takes, "{profile:?}");
        let view = sim.step(&[]).view;
        let order = crate::context::context_order(sim.content.as_deref(), &view, PlayerId(0), &[missile], target);
        assert_eq!(matches!(order, Some(Order::Attack { .. })), takes, "{profile:?}: the attack cursor");
    }
}

/// #1766: `canAttack = 0` refuses a player's detonator attack order only in Native (STA64's own
/// rule); the game profiles take it (no original game reads the key for an order, static).
#[test]
fn a_detonator_attack_order_on_a_class_that_may_not_attack_is_refused_only_in_native() {
    for (profile, can_attack, takes) in [
        (Profile::Sta2Classic, Some(false), true),
        (Profile::Native, Some(false), false),
        (Profile::Native, None, true),
    ] {
        let mut sim = sim_with(profile, can_attack);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        sim.step(&[attack(missile, target)]);
        assert_eq!(sim.weapons.attack_of(missile) == Some(target), takes, "{profile:?} {can_attack:?}");
        let view = sim.step(&[]).view;
        let order = crate::context::context_order(sim.content.as_deref(), &view, PlayerId(0), &[missile], target);
        assert_eq!(matches!(order, Some(Order::Attack { .. })), takes, "{profile:?} {can_attack:?}: the attack cursor");
    }
}

#[test]
fn the_attack_order_closes_to_the_detonators_range_not_the_regular_weapons() {
    for profile in DETONATING.into_iter().chain([Profile::Sta1Classic]) {
        let mut sim = sim(profile);
        let gunship = spawn(&mut sim, "gunship", 0, 0);
        // Beyond the regular weapon, inside the detonator.
        let target = spawn(&mut sim, "target", 1, 200);
        // No energy: the detonator cannot fire yet, so the order stands.
        sim.step(&[]);
        if let Some(pool) = sim.specials.energy_mut(gunship) {
            *pool = Fixed::ZERO;
        }
        sim.step(&[attack(gunship, target)]);
        assert_eq!(sim.weapons.attack_of(gunship), Some(target), "{profile:?}");
        sim.steer_attackers(&sim.gravity_wells(), &[]);
        let closes = sim.unit(gunship).unwrap().target.is_some();
        assert_eq!(closes, profile == Profile::Sta1Classic, "{profile:?}: Armada I closes to its regular weapon");
    }
}

/// Without the missile controller the detonator is a commanded special: once it fires, the
/// order follows the shot as every commanded special's does. Here (`switchToAttack` absent,
/// an enemy target) the craft attacks again; Native keeps STA64's earlier end of the attack.
#[test]
fn the_detonator_fires_at_the_ordered_target_once_in_range_and_the_attack_follows_the_shot() {
    for profile in DETONATING.into_iter().chain([Profile::Native]) {
        let mut sim = sim(profile);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        let out = sim.step(&[attack(missile, target)]);
        assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == missile)), "{profile:?}");
        assert_eq!(sim.weapons.attack_of(missile), Some(target));
        sim.units.get_mut(target).unwrap().pos.x = Fixed::from_int(200);
        let fired = (0..10).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e,
            SimEvent::Fired { shooter, target: Target::Entity(t), .. } if *shooter == missile && *t == target)));
        assert!(fired, "{profile:?}");
        let kept = profile != Profile::Native;
        assert_eq!(sim.weapons.attack_of(missile) == Some(target), kept, "{profile:?}: the attack after the shot");
    }
}

/// The push of a craft out of a planet it overlaps skips the planet its detonator weapon
/// targets, and only that one (read from the executable, static): the detonator craft stays
/// inside the planet it attacks, one with no attack on it is pushed out, and Armada I (no such
/// key) pushes it out too.
#[test]
fn a_detonator_craft_is_not_pushed_out_of_the_planet_it_attacks() {
    for profile in DETONATING.into_iter().chain([Profile::Sta1Classic]) {
        let mut world = UnitDef::new("world", "planet");
        world.radius = Fixed::from_int(400);
        let mut missile = ship("missile", &["det"], Some("det"));
        missile.radius = Fixed::from_int(100);
        let mut det = WeaponDef::new("det", "det", WeaponKind::Beam);
        det.base.special = Some(true);
        det.range = Fixed::from_int(300);
        let db = ContentDb::builder().profile(profile).features(profile.features())
            .unit(missile).unit(world).weapon(det).build().unwrap();
        let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
            players: vec![seat(0), seat(1)],
        });
        let planet = spawn(&mut sim, "world", 1, 0);
        let attacking = spawn(&mut sim, "missile", 0, 200);
        let idle = spawn(&mut sim, "missile", 0, -200);
        sim.weapons.set_attack(attacking, planet);
        assert_eq!(sim.detonator_planet(attacking), (profile != Profile::Sta1Classic).then_some(planet), "{profile:?}");
        assert_eq!(sim.detonator_planet(idle), None, "{profile:?}");
        sim.separate_units();
        let x = |id| sim.units.get(id).unwrap().pos.x;
        assert_eq!(x(attacking) == Fixed::from_int(200), profile != Profile::Sta1Classic, "{profile:?}: the attacked planet");
        assert!(x(idle) < Fixed::from_int(-200), "{profile:?}: pushed out");
    }
}

/// A detonator (`range`) on `missile`, whose `aiName` names the missile controller, a gun of
/// range 100 on `armed`, which also has the controller and the detonator, and a `target`;
/// every craft has radius 20 and the missile a combat speed below its impulse speed.
fn missile_sim(profile: Profile, effect: A2Effect, range: i32) -> Sim {
    missile_sim_in_tree(profile, effect, range, None)
}

/// [`missile_sim`] in a match with the text tech tree `tree`, with a `carrier` that mounts the detonator weapon as an
/// ordinary special.
fn missile_sim_in_tree(profile: Profile, effect: A2Effect, range: i32, tree: Option<&str>) -> Sim {
    let mut det = WeaponDef::new("det", "det", WeaponKind::Beam);
    det.base.special = Some(true);
    det.range = Fixed::from_int(range);
    det.a2_special = Some(A2SpecialDef {
        effect, target: A2Target::Entity, duration: 50, flight: 100, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let mut gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
    gun.range = Fixed::from_int(100);
    gun.damage = Fixed::ONE;
    let controlled = |name: &str, mounts: &[&str]| {
        let mut u = ship(name, mounts, Some("det"));
        u.stats.missile_controller = true;
        u.radius = Fixed::from_int(20);
        u.movement.combat_speed = Fixed::from_int(30);
        u
    };
    let mut target = ship("target", &[], None);
    target.radius = Fixed::from_int(20);
    // A missile under the Fleet Operations speed controller, quick to reach its impulse speed.
    let mut braking = controlled("braking", &["det"]);
    braking.movement.brake_accel = true;
    braking.movement.forward_accel = Fixed::from_int(10);
    // A detonator craft whose first special is aimed at a point.
    let mut storm = WeaponDef::new("storm", "storm", WeaponKind::Beam);
    storm.base.special = Some(true);
    storm.range = Fixed::from_int(1000);
    storm.shot_speed = Fixed::from_int(1000);
    storm.stock_object = Some("storm_fixture".into());
    let mut field = UnitDef::new("storm_fixture", "ionstorm_obj");
    field.special_hazard = Some(sta_content::stock_special::Hazard {
        radius: Fixed::from_int(75), damage: Fixed::from_int(60), lifetime: 5, storm: None,
    });
    storm.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(sta_content::stock_special::StockSpecial::Field {
            kind: sta_content::stock_special::FieldKind::IonStorm, growth: 0, shrink: 0, scale: Fixed::ONE,
        }),
        target: A2Target::Point, duration: 50, flight: 100, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let mut world = UnitDef::new("world", "planet");
    world.radius = Fixed::from_int(400);
    world.hull = Fixed::from_int(500);
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(controlled("missile", &["det"])).unit(controlled("armed", &["gun", "det"])).unit(target).unit(world)
        .unit(braking).unit(controlled("stormer", &["storm", "det"])).unit(field).unit(ship("carrier", &["det"], None))
        .weapon(det).weapon(gun).weapon(storm).build().unwrap();
    let db = match tree {
        Some(text) => {
            let (tree, warnings) = sta_content::TechTree::parse("fixture.tt", text);
            assert!(warnings.is_empty(), "{warnings:?}");
            db.with_tech_tree(tree)
        }
        None => db,
    };
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

fn fired_at(events: &[SimEvent], shooter: EntityId, target: EntityId) -> bool {
    events.iter().any(|e| matches!(e, SimEvent::Fired { shooter: s, target: Target::Entity(t), .. } if *s == shooter && *t == target))
}

fn place(sim: &mut Sim, id: EntityId, x: i32, y: i32) {
    let u = sim.units.get_mut(id).unwrap();
    u.pos = Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::ZERO };
}

/// The missile controller fires once the gap between the bounding spheres, in 3D, is below the
/// weapon's range (read from the executables, static): a gap of 5 fires a range-10 detonator,
/// the same gap on the map plane with a height difference does not.
#[test]
fn the_missile_controller_fires_when_the_sphere_gap_in_3d_is_below_the_range() {
    for profile in DETONATING {
        for (height, fires) in [(0, true), (60, false)] {
            let mut sim = missile_sim(profile, A2Effect::SensorJammer, 10);
            let missile = spawn(&mut sim, "missile", 0, 0);
            let target = spawn(&mut sim, "target", 1, 2000);
            sim.weapons.set_attack(missile, target);
            place(&mut sim, target, 45, height);
            let db = sim.content.clone().unwrap();
            sim.events.clear();
            sim.step_missile_detonators(&db);
            assert_eq!(fired_at(&sim.events, missile, target), fires, "{profile:?} height {height}");
            assert_eq!(sim.weapons.attack_of(missile), Some(target), "{profile:?}: the order stays after the shot");
        }
    }
}

/// The missile controller does not ask the tech tree for its detonator (read from the executables, static); a
/// player's order of the same weapon on a craft without the controller does.
#[test]
fn the_missile_controller_fires_a_detonator_the_tech_tree_does_not_list() {
    let fires = |profile, craft: &str, tree| {
        let mut sim = missile_sim_in_tree(profile, A2Effect::SensorJammer, 100, Some(tree));
        let caster = spawn(&mut sim, craft, 0, 0);
        let target = spawn(&mut sim, "target", 1, 60);
        let order = match craft {
            "missile" => attack(caster, target),
            _ => Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
                units: vec![caster], slot: 0, target: Target::Entity(target),
            }) },
        };
        fired_at(&sim.step(&[order]).events, caster, target)
            || (0..100).any(|_| fired_at(&sim.step(&[]).events, caster, target))
    };
    for profile in DETONATING {
        let (unlisted, listed) = ("target.odf 0\n", "target.odf 0\ndet.odf 0\n");
        assert!(fires(profile, "missile", unlisted), "{profile:?}: the missile controller");
        assert!(!fires(profile, "carrier", unlisted), "{profile:?}: a player's order, unlisted");
        assert!(fires(profile, "carrier", listed), "{profile:?}: a player's order, listed");
    }
}

/// The missile controller flies at the target's centre, so a detonator shorter than the
/// attack approach's stand-off still fires; the order stays after the shot. Without the
/// controller (Native reads none) STA64's approach parks it outside.
#[test]
fn the_missile_controller_rams_its_target_and_keeps_the_order() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 600);
        sim.step(&[attack(missile, target)]);
        let fired = (0..1200).any(|_| fired_at(&sim.step(&[]).events, missile, target));
        assert!(fired, "{profile:?}");
        assert_eq!(sim.weapons.attack_of(missile), Some(target), "{profile:?}");
    }
}

/// Inside a gap of 100 the missile controller steers at the target's centre at impulse speed,
/// with no combat-speed cap; with its weapons system off it gets no steering. Farther off it
/// moves to the centre (read from the executables, static).
#[test]
fn the_missile_controller_rams_at_impulse_close_in_and_coasts_with_weapons_off() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        sim.weapons.set_attack(missile, target);
        let plan = |sim: &mut Sim| sim.steer_attackers(&sim.gravity_wells(), &[]).into_iter().find(|p| p.0 == missile).map(|p| p.1);
        let goal = |sim: &Sim| sim.unit(missile).unwrap().target;
        let centre = Some(sim.unit(target).unwrap().pos);
        assert!(plan(&mut sim).is_some_and(|p| p.cap.is_none()), "{profile:?}: far");
        assert_eq!(goal(&sim), centre, "{profile:?}: far, at the centre");
        place(&mut sim, target, 120, 0);
        let centre = Some(sim.unit(target).unwrap().pos);
        assert_eq!(plan(&mut sim), Some(crate::kinematics::Plan { pursue: true, ..Default::default() }), "{profile:?}: close in, no cap, no braking");
        assert_eq!(goal(&sim), centre, "{profile:?}: close in");
        sim.units.get_mut(missile).unwrap().flags = sim.unit(missile).unwrap().flags | crate::view::UnitFlags::WEAPONS_OFF;
        assert_eq!(plan(&mut sim), Some(crate::kinematics::Plan::default()), "{profile:?}: weapons off");
        assert_eq!(goal(&sim), None, "{profile:?}: weapons off, no steering");
    }
}

/// A planet farther than a gap of 1000 is approached beside it, its own radius plus one and a
/// half planet radii from the centre on the craft's side, with a warp request; nearer, at its
/// centre (read from the executables, static).
#[test]
fn the_missile_controller_aims_beside_a_far_planet_and_at_a_near_one() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let planet = spawn(&mut sim, "world", 1, 3000);
        let db = sim.content.clone().unwrap();
        let (u, t) = (sim.unit(missile).unwrap().clone(), sim.unit(planet).unwrap().clone());
        let beside = Vec3 { x: Fixed::from_int(3000 - 20 - 600), ..Vec3::ZERO };
        assert_eq!(super::missile_course(&db, &u, &t, false), super::MissileCourse::Move { goal: beside, warp: true }, "{profile:?}");
        place(&mut sim, planet, 1300, 0);
        let t = sim.unit(planet).unwrap().clone();
        assert_eq!(super::missile_course(&db, &u, &t, false), super::MissileCourse::Move { goal: t.pos, warp: false }, "{profile:?}");
    }
}

/// The missile controller's order ends when the target dies, and under a cease-fire.
#[test]
fn the_missile_controllers_order_ends_with_its_target_or_a_cease_fire() {
    for profile in DETONATING {
        for cease_fire in [false, true] {
            let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
            let missile = spawn(&mut sim, "missile", 0, 0);
            let target = spawn(&mut sim, "target", 1, 2000);
            sim.weapons.set_attack(missile, target);
            if cease_fire {
                sim.fleet_ops4.rules.cease_fire_until = sim.clock + 100;
            } else {
                sim.units.get_mut(target).unwrap().flags = sim.unit(target).unwrap().flags | crate::view::UnitFlags::DYING;
            }
            let db = sim.content.clone().unwrap();
            sim.step_missile_detonators(&db);
            assert_eq!(sim.weapons.attack_of(missile), None, "{profile:?} cease-fire {cease_fire}");
        }
    }
}

/// The missile controller keeps flying at a target its team does not see; a craft without it
/// flies to where it last steered.
#[test]
fn the_missile_controller_homes_on_a_target_out_of_sight() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        sim.weapons.set_attack(missile, target);
        place(&mut sim, target, 9000, 0);
        // Where it was last steered: a craft that does not see its target keeps flying there.
        sim.units.get_mut(missile).unwrap().target = Some(Vec3 { x: Fixed::from_int(-100), ..Vec3::ZERO });
        sim.steer_attackers(&sim.gravity_wells(), &[]);
        assert_eq!(sim.unit(missile).unwrap().target, Some(sim.unit(target).unwrap().pos), "{profile:?}");
    }
}

/// The missile controller's ram fires no regular weapon: an armed craft with it is held.
#[test]
fn the_missile_controller_holds_regular_fire_during_its_attack() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let armed = spawn(&mut sim, "armed", 0, 0);
        let target = spawn(&mut sim, "target", 1, 50);
        sim.weapons.set_attack(armed, target);
        let db = sim.content.clone().unwrap();
        assert_eq!(sim.missile_controller_fire(&db).0, vec![armed], "{profile:?}");
    }
    let mut sim = missile_sim(Profile::Native, A2Effect::SensorJammer, 1);
    let armed = spawn(&mut sim, "armed", 0, 0);
    let target = spawn(&mut sim, "target", 1, 50);
    sim.weapons.set_attack(armed, target);
    let db = sim.content.clone().unwrap();
    assert!(sim.missile_controller_fire(&db).0.is_empty(), "Native has no missile controller");
}

/// Without the missile controller, the commanded special-weapon task closes on a craft
/// target's centre in the Armada II family; Native keeps the stand-off point.
#[test]
fn the_commanded_detonator_closes_on_the_targets_centre() {
    for profile in DETONATING.into_iter().chain([Profile::Native]) {
        let mut sim = sim(profile);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        sim.weapons.set_attack(missile, target);
        sim.steer_attackers(&sim.gravity_wells(), &[]);
        let at_centre = sim.unit(missile).unwrap().target == Some(sim.unit(target).unwrap().pos);
        assert_eq!(at_centre, profile != Profile::Native, "{profile:?}");
    }
}

/// The Roots shape: a missile-controller craft whose detonator launches a black hole rams its
/// target, fires, and is gone with the black hole's first frame.
#[test]
fn a_black_hole_detonator_rams_fires_and_takes_its_caster() {
    use sta_content::stock_special::{ModelScale, StockSpecial};
    let model = ModelScale { initial: Fixed::ONE, max: Fixed::from_int(2), visual: Fixed::ONE };
    let hole = StockSpecial::Singularity { radius: Fixed::from_int(50), start: Fixed::from_int(10), growth: 30, shrink: 30, centred: true, model };
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::Stock(hole), 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 600);
        sim.step(&[attack(missile, target)]);
        let fired = (0..1200).any(|_| fired_at(&sim.step(&[]).events, missile, target));
        assert!(fired, "{profile:?}");
        sim.step(&[]);
        assert!(sim.unit(missile).is_none(), "{profile:?}: the caster is gone");
    }
}

/// A regular weapon `gun` (range 100) as the detonator of `rammer` (with the missile
/// controller when `controller`), which also carries a regular `spare`; `gun`'s
/// `switchToAttack` and `needTarget` as given.
fn regular_sim(profile: Profile, controller: bool, switch_to_attack: Option<bool>, need_target: Option<bool>) -> Sim {
    let mut gun = WeaponDef::new("gun", "gun", WeaponKind::Beam);
    gun.range = Fixed::from_int(100);
    gun.damage = Fixed::ONE;
    gun.base.switch_to_attack = switch_to_attack;
    gun.base.need_target = need_target;
    let mut spare = WeaponDef::new("spare", "spare", WeaponKind::Beam);
    spare.range = Fixed::from_int(100);
    spare.damage = Fixed::ONE;
    let mut rammer = ship("rammer", &["gun", "spare"], Some("gun"));
    rammer.stats.missile_controller = controller;
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(rammer).unit(ship("target", &[], None)).weapon(gun).weapon(spare).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    })
}

/// A missile controller whose detonator is a regular weapon fires that weapon alone during its
/// attack; without the controller both regular weapons fire.
#[test]
fn a_missile_controller_fires_only_its_regular_detonator() {
    for profile in DETONATING {
        for controller in [true, false] {
            let mut sim = regular_sim(profile, controller, None, None);
            let rammer = spawn(&mut sim, "rammer", 0, 0);
            let target = spawn(&mut sim, "target", 1, 50);
            sim.step(&[attack(rammer, target)]);
            let db = sim.content.clone().unwrap();
            let (gun, spare) = (db.key("gun").unwrap(), db.key("spare").unwrap());
            let mut fired = Vec::new();
            for _ in 0..60 {
                for e in sim.step(&[]).events {
                    if let SimEvent::Fired { shooter, weapon, .. } = e && shooter == rammer {
                        fired.push(weapon);
                    }
                }
            }
            assert!(fired.contains(&gun), "{profile:?} {controller}");
            assert_eq!(fired.contains(&spare), !controller, "{profile:?} {controller}: the other weapon");
        }
    }
}

/// Without the missile controller a regular detonator's shot is followed as a commanded
/// special's: with `switchToAttack` off and `needTarget` on the craft stops; with the keys
/// absent the attack stands. Native keeps attacking.
#[test]
fn a_regular_detonators_shot_is_followed_as_a_commanded_specials() {
    for profile in DETONATING.into_iter().chain([Profile::Native]) {
        for (switch, need, stops) in [(None, None, false), (Some(false), Some(true), profile != Profile::Native), (Some(false), None, false)] {
            let mut sim = regular_sim(profile, false, switch, need);
            let rammer = spawn(&mut sim, "rammer", 0, 0);
            let target = spawn(&mut sim, "target", 1, 50);
            sim.step(&[attack(rammer, target)]);
            let fired = (0..60).any(|_| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == rammer)));
            assert!(fired, "{profile:?}");
            assert_eq!(sim.weapons.attack_of(rammer).is_none(), stops, "{profile:?} {switch:?} {need:?}");
        }
    }
}

/// Inside the close gap the ram holds impulse speed onto the target's centre: it does not brake
/// for the point it steers at, as an arriving craft would (read from the executables, static).
#[test]
fn the_ram_holds_impulse_speed_close_in() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 2000);
        sim.step(&[]);
        place(&mut sim, target, 130, 0);
        sim.weapons.set_attack(missile, target);
        let impulse = sim.unit(missile).unwrap().stats.max_speed;
        sim.units.get_mut(missile).unwrap().speed = impulse;
        // Until the spheres touch: an arriving craft would brake well before.
        let mut ticks = 0;
        while sim.unit(missile).unwrap().pos.x < Fixed::from_int(88) {
            sim.step(&[]);
            assert_eq!(sim.unit(missile).unwrap().speed, impulse, "{profile:?} tick {ticks}");
            ticks += 1;
            assert!(ticks < 60, "{profile:?}: the ram reaches the target");
        }
    }
}

/// An explicit special order on an object to a detonator craft becomes the detonator's order,
/// as an attack order does, whatever the target's relation and whether the craft is armed; one
/// on a point does not, and casts its special. Native keeps the special order.
#[test]
fn a_special_order_on_an_object_becomes_the_detonators_order() {
    for profile in DETONATING.into_iter().chain([Profile::Native]) {
        for (name, friendly) in [("missile", false), ("armed", true)] {
            let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
            let craft = spawn(&mut sim, name, 0, 0);
            let target = spawn(&mut sim, "target", u8::from(!friendly), 2000);
            // The detonator is the craft's only special: slot 0.
            let slot = 0;
            let special = |target| Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![craft], slot, target }) };
            sim.step(&[special(Target::Point(Vec3 { x: Fixed::from_int(500), ..Vec3::ZERO }))]);
            assert_eq!(sim.weapons.attack_of(craft), None, "{profile:?} {name}: a point order");
            sim.step(&[special(Target::Entity(target))]);
            assert_eq!(sim.weapons.attack_of(craft) == Some(target), profile != Profile::Native, "{profile:?} {name} friendly {friendly}");
        }
        // A point order casts the special pressed.
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let stormer = spawn(&mut sim, "stormer", 0, 0);
        let point = Vec3 { x: Fixed::from_int(300), ..Vec3::ZERO };
        let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![stormer], slot: 0, target: Target::Point(point) }) };
        let events = sim.step(&[order]).events;
        assert!(events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, target: Target::Point(_), .. } if *shooter == stormer)), "{profile:?}: the point special casts");
        assert_eq!(sim.weapons.attack_of(stormer), None, "{profile:?}");
    }
}

/// A beneficial special may turn an attacker onto another enemy (`Sim::beneficial_picks`); the
/// missile controller's ram keeps to the order's target, and a craft without it takes the pick.
#[test]
fn the_ram_keeps_to_the_ordered_target_after_a_beneficial_pick() {
    for profile in DETONATING {
        for controller in [true, false] {
            // `sim`'s missile has the same detonator craft shape without the controller.
            let mut sim = if controller { missile_sim(profile, A2Effect::SensorJammer, 1) } else { sim(profile) };
            let missile = spawn(&mut sim, "missile", 0, 0);
            let ordered = spawn(&mut sim, "target", 1, 2000);
            let other = spawn(&mut sim, "target", 1, -2000);
            sim.weapons.set_attack(missile, ordered);
            sim.weapons.set_beneficial_picks(vec![(missile, Some(other))]);
            sim.steer_attackers(&sim.gravity_wells(), &[]);
            let goal = sim.unit(missile).unwrap().target.unwrap();
            assert_eq!(goal.x > Fixed::ZERO, controller, "{profile:?} controller {controller}");
        }
    }
}

/// Under the Fleet Operations speed controller too, the ram asks for its impulse speed straight,
/// at any heading: from rest on a diagonal it reaches impulse and holds it up to the target
/// (read from the executables, static).
#[test]
fn the_ram_reaches_and_holds_impulse_on_a_diagonal_under_the_brake_rule() {
    let diagonal = Fixed::from_f64(std::f64::consts::FRAC_1_SQRT_2);
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let key = sim.content.as_ref().unwrap().key("braking").unwrap();
        let missile = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, (diagonal, diagonal)).unwrap();
        let target = spawn(&mut sim, "target", 1, 0);
        sim.units.get_mut(target).unwrap().pos = Vec3 { x: Fixed::from_int(92), y: Fixed::ZERO, z: Fixed::from_int(92) };
        sim.weapons.set_attack(missile, target);
        let impulse = sim.unit(missile).unwrap().stats.max_speed;
        let mut reached = None;
        for tick in 0..40 {
            sim.step(&[]);
            let u = sim.unit(missile).unwrap();
            if u.pos.x > Fixed::from_int(55) {
                break;
            }
            match reached {
                None if u.speed == impulse => reached = Some(tick),
                Some(_) => assert_eq!(u.speed, impulse, "{profile:?} tick {tick}: held"),
                None => {}
            }
        }
        assert!(reached.is_some(), "{profile:?}: impulse reached before the target");
    }
}

/// A caster the shot does not take turns back at the target's centre after passing it: it
/// neither stalls nor flies off.
#[test]
fn a_surviving_ram_turns_back_to_its_target() {
    for profile in DETONATING {
        let mut sim = missile_sim(profile, A2Effect::SensorJammer, 1);
        let missile = spawn(&mut sim, "missile", 0, 0);
        let target = spawn(&mut sim, "target", 1, 120);
        sim.weapons.set_attack(missile, target);
        sim.units.get_mut(missile).unwrap().speed = sim.unit(missile).unwrap().stats.max_speed;
        let centre = sim.unit(target).unwrap().pos;
        let mut farthest = Fixed::ZERO;
        for _ in 0..300 {
            sim.step(&[]);
            let u = sim.unit(missile).unwrap();
            let (dx, dz) = (u.pos.x - centre.x, u.pos.z - centre.z);
            farthest = farthest.max((dx * dx + dz * dz).sqrt());
            assert!(u.speed > Fixed::ZERO, "{profile:?}: no stall");
        }
        assert!(farthest < Fixed::from_int(400), "{profile:?}: stays at the target ({farthest:?})");
        assert_eq!(sim.weapons.attack_of(missile), Some(target), "{profile:?}");
    }
}
