use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const PROFILES: [Profile; 5] = [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.crew = Fixed::from_int(40);
    u.maximum_crew = Some(Fixed::from_int(400));
    u.special_energy_max = Fixed::from_int(500);
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.sensor = Fixed::from_int(400);
    u
}

/// A bore with weapon range 300 and the given `attackRange`.
fn sim(profile: Profile, attack_range: i32) -> (Sim, EntityId, EntityId) {
    let mut bore = WeaponDef::new("bore", "bore", WeaponKind::Beam);
    bore.base.special = Some(true);
    bore.range = Fixed::from_int(300);
    bore.energy_cost = Fixed::ONE;
    bore.a2_special = Some(A2SpecialDef {
        effect: A2Effect::AutoAssimilator { rate: Fixed::ONE, attack_range: Fixed::from_int(attack_range) },
        target: A2Target::Entity, duration: 0, flight: 10_000, max_targets: 1, hit_condition: 0, projectile: false,
    });
    let db = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["bore"])).unit(ship("target", &[])).weapon(bore).build().unwrap();
    let seat = |p| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "test".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(db), map: Arc::new(MapDef::empty()), options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, player: u8, x: i32| {
        let key = sim.content.as_ref().unwrap().key(name).unwrap();
        sim.spawn_def(key, PlayerId(player), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
    };
    let caster = spawn("caster", 0, 0);
    let target = spawn("target", 1, 100);
    (sim, caster, target)
}

fn fire(sim: &mut Sim, caster: EntityId, target: EntityId) {
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special {
        units: vec![caster], slot: 0, target: Target::Entity(target),
    }) }]);
}

fn beams(sim: &Sim) -> usize {
    sim.specials.a2.channels.len()
}

fn place(sim: &mut Sim, id: EntityId, x: i32, y: i32) {
    let u = sim.units.get_mut(id).unwrap();
    u.pos = Vec3 { x: Fixed::from_int(x), y: Fixed::from_int(y), z: Fixed::ZERO };
}

#[test]
fn the_bore_drains_while_its_beam_is_within_attack_range() {
    for profile in PROFILES {
        let (mut sim, caster, target) = sim(profile, 150);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}");
        place(&mut sim, target, 150, 0);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}: exactly attackRange keeps the beam");
    }
}

#[test]
fn a_bore_beam_longer_than_attack_range_is_destroyed_in_every_game() {
    for profile in PROFILES {
        let (mut sim, caster, target) = sim(profile, 150);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 1, "{profile:?}");
        // Still inside the weapon's range on the plane, but the beam is longer in three dimensions.
        place(&mut sim, target, 120, 100);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}: the beam ends past attackRange");
    }
}

#[test]
fn a_bore_without_attack_range_ends_at_once() {
    for profile in PROFILES {
        let (mut sim, caster, target) = sim(profile, 0);
        fire(&mut sim, caster, target);
        sim.step(&[]);
        assert_eq!(beams(&sim), 0, "{profile:?}");
    }
}
