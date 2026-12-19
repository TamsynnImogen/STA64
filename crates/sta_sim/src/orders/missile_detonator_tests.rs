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

#[test]
fn the_detonator_fires_at_the_ordered_target_once_in_range_and_the_attack_ends() {
    for profile in DETONATING {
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
        assert_eq!(sim.weapons.attack_of(missile), None, "{profile:?}: the fired detonator ends the attack");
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
