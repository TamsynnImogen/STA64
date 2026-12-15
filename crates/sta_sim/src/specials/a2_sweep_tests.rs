//! Special-weapon rules from the per-game sweep (Roots first): area launcher relations, the centred black
//! hole's planet test and `autoExpireTime`.

use std::sync::Arc;

use sta_content::stock_special::{ModelScale, StockSpecial};
use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, PlanetRole, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Subsystem, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn ship(name: &str, mounts: &[&str]) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hardpoints = mounts.iter().map(|&name| Hardpoint { weapon: DefRef::new(name), node: "hp01".into(), arc: None }).collect();
    u.movement = MoveStats::from_f32(100.0, 1.5, 1.6, 1.6, 0.3);
    u.hull = Fixed::from_int(200);
    u.crew = Fixed::from_int(40);
    u.special_energy_max = Fixed::from_int(500);
    u.system_hit_points = [Fixed::from_int(100); 5];
    u.sensor = Fixed::from_int(400);
    u
}

fn special(effect: A2Effect, target: A2Target) -> WeaponDef {
    let mut w = WeaponDef::new("fixture_special", "fixture_special", WeaponKind::Beam);
    w.base.special = Some(true);
    w.range = Fixed::from_int(300);
    w.a2_special = Some(A2SpecialDef { effect, target, duration: 60, flight: 100, max_targets: 20, hit_condition: 0, projectile: false });
    w
}

/// Seats 0 and 1 (enemies) and 2 (ally of 0); owner 7 is no seat, so neutral to all.
fn sim(profile: Profile, weapon: WeaponDef, units: Vec<UnitDef>) -> Sim {
    let mut builder = ContentDb::builder().profile(profile).features(profile.features())
        .unit(ship("caster", &["fixture_special"])).weapon(weapon);
    for unit in units {
        builder = builder.unit(unit);
    }
    let seat = |p, team| PlayerSetup { id: PlayerId(p), team: TeamId(team), race: "test".into(), control: Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3, content: Arc::new(builder.build().unwrap()), map: Arc::new(MapDef::empty()),
        options: GameOptions::default(), players: vec![seat(0, 0), seat(1, 1), seat(2, 0)],
    })
}

fn spawn(sim: &mut Sim, name: &str, owner: u8, x: i32) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.spawn_def(key, PlayerId(owner), Vec3 { x: Fixed::from_int(x), ..Vec3::ZERO }, (Fixed::ONE, Fixed::ZERO)).unwrap()
}

fn cast(caster: EntityId, target: Target) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target }) }
}

/// An area launcher's `hitCondition` skips one relation only (2 allies, 1 enemies, other values none) and lets
/// neutrals through (before: 1 took allies only and 2 enemies only, and neutrals were never hit).
#[test]
fn an_area_launchers_hit_condition_skips_one_relation_and_neutrals_pass() {
    for profile in A2_FAMILY {
        for (condition, enemy_hit, neutral_hit) in [(0, true, true), (1, false, true), (2, true, true)] {
            let mut weapon = special(A2Effect::Myotron, A2Target::Immediate);
            weapon.area_launcher = true;
            weapon.a2_special.as_mut().unwrap().hit_condition = condition;
            let mut sim = sim(profile, weapon, vec![ship("target", &[])]);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let enemy = spawn(&mut sim, "target", 1, 100);
            let ally = spawn(&mut sim, "target", 2, -100);
            let neutral = spawn(&mut sim, "target", 7, 150);
            sim.step(&[cast(caster, Target::None)]);
            let held = |id| sim.specials.a2_held(id, Subsystem::Weapons, sim.clock);
            assert_eq!(held(enemy), enemy_hit, "{profile:?} {condition}: enemy");
            assert_eq!(held(neutral), neutral_hit, "{profile:?} {condition}: neutral");
            assert!(!held(ally), "{profile:?} {condition}: the ally keeps the weapon masks' default");
        }
    }
}

/// Only an area launcher lets neutrals through; another immediate special keeps them out.
#[test]
fn a_plain_immediate_special_still_skips_neutrals() {
    let mut sim = sim(Profile::Fo4, special(A2Effect::Myotron, A2Target::Immediate), vec![ship("target", &[])]);
    let caster = spawn(&mut sim, "caster", 0, 0);
    let neutral = spawn(&mut sim, "target", 7, 150);
    let enemy = spawn(&mut sim, "target", 1, 100);
    sim.step(&[cast(caster, Target::None)]);
    assert!(sim.specials.a2_held(enemy, Subsystem::Weapons, sim.clock));
    assert!(!sim.specials.a2_held(neutral, Subsystem::Weapons, sim.clock));
}

/// A centred black hole opens at the caster only for a target of the planet type; a moon (or any other type)
/// that carries a planet role takes the target's position (before: keyed on the planet role).
#[test]
fn a_centred_black_hole_tests_the_planet_type_not_the_planet_role() {
    let model = ModelScale { initial: Fixed::ONE, max: Fixed::from_int(2), visual: Fixed::ONE };
    let hole = StockSpecial::Singularity {
        radius: Fixed::from_int(50), start: Fixed::from_int(10), growth: 30, shrink: 30, centred: true, model,
    };
    let body = |name: &str, class: &str| {
        let mut u = UnitDef::new(name, class);
        u.hull = Fixed::from_int(500);
        u.planet_role = Some(PlanetRole::Producer);
        u
    };
    for profile in A2_FAMILY {
        for (class, opens_at_target) in [("moon", true), ("planet", false)] {
            let mut weapon = special(A2Effect::Stock(hole), A2Target::Entity);
            weapon.base.targets.enemy_planets = Some(true);
            let mut sim = sim(profile, weapon, vec![body("body", class)]);
            let caster = spawn(&mut sim, "caster", 0, 0);
            let target = spawn(&mut sim, "body", 1, 200);
            sim.step(&[cast(caster, Target::Entity(target))]);
            let at = sim.specials.a2.shots.iter().find(|s| s.source == caster).map(|s| s.at.x);
            let wanted = Fixed::from_int(if opens_at_target { 200 } else { 0 });
            assert_eq!(at, Some(wanted), "{profile:?} {class}");
        }
    }
}

/// Under the Fleet Operations hooks a unit with a non-zero `autoExpireTime` expires when it runs out, visible
/// or not (before: only hidden helpers did).
#[test]
fn a_visible_unit_with_auto_expire_time_expires_under_the_hooks() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let mut timed = ship("timed", &[]);
        timed.life = Some(5);
        timed.auto_expire = true;
        let mut lasting = ship("lasting", &[]);
        lasting.life = Some(5);
        let mut sim = sim(profile, special(A2Effect::Myotron, A2Target::Immediate), vec![timed, lasting]);
        let timed = spawn(&mut sim, "timed", 1, 100);
        let lasting = spawn(&mut sim, "lasting", 1, 200);
        for _ in 0..4 {
            sim.step(&[]);
        }
        assert!(sim.units.contains(timed), "{profile:?}");
        for _ in 0..2 {
            sim.step(&[]);
        }
        assert!(!sim.units.contains(timed), "{profile:?}: expired");
        assert!(sim.units.contains(lasting), "{profile:?}: a lifeTimer alone does not expire a visible unit");
    }
}

/// The Armada II-family containment breach switches life support off on its first update with a target, and
/// the casualty model's life-support drain then takes crew while it is off.
#[test]
fn a_containment_breach_switches_life_support_off_and_the_crew_drains() {
    for profile in A2_FAMILY {
        let mut weapon = special(A2Effect::ContainmentBreach, A2Target::Immediate);
        weapon.area_launcher = true;
        let mut target = ship("target", &[]);
        target.casualty.life_support_loss = Fixed::from_int(10);
        let mut sim = sim(profile, weapon, vec![target]);
        let caster = spawn(&mut sim, "caster", 0, 0);
        let enemy = spawn(&mut sim, "target", 1, 100);
        let crew = |sim: &Sim| sim.unit(enemy).unwrap().crew.unwrap()[0];
        let before = crew(&sim);
        sim.step(&[cast(caster, Target::None)]);
        assert!(sim.specials.a2_held(enemy, Subsystem::LifeSupport, sim.clock), "{profile:?}: life support off at once");
        for _ in 0..30 {
            sim.step(&[]);
        }
        assert!(crew(&sim) < before, "{profile:?}: the crew drains while life support is off");
    }
}
