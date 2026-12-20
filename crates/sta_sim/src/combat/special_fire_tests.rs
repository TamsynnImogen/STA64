//! The regular weapons' target while a commanded special is held (`Sim::special_fire_targets`):
//! a beneficial special never turns them on the unit it helps, except, in stock Armada II, on a
//! computer player's craft; a special that is not beneficial turns them on its target (read from
//! the executable and the three Fleet Operations hooks, static). Invented values.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::event::{SimEvent, Target as Aim};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// A short-reach special on the caster, `beneficial` as asked; shield restoring (an ally's
/// special) or a sensor jammer (an enemy's).
fn special(effect: A2Effect, beneficial: bool) -> WeaponDef {
    let mut w = WeaponDef::new("fx_help", "fx_help", WeaponKind::Beam);
    w.base.special = Some(true);
    w.base.beneficial = Some(beneficial);
    w.range = n(60);
    w.energy_cost = n(30);
    w.shot_speed = n(1000);
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef { effect, target: A2Target::Entity, duration: 7, flight: 100, max_targets: 1, hit_condition: 0, projectile: false });
    w
}

/// `allied_gun`: the regular weapon has `targetAlliedCraft` on, so it may fire at a friendly unit.
fn db(profile: Profile, help: WeaponDef, allied_gun: bool) -> ContentDb {
    let mut gun = WeaponDef::new("fx_gun", "phaser", WeaponKind::Beam);
    gun.base.targets.allied_craft = allied_gun.then_some(true);
    gun.range = n(500);
    gun.damage = n(1);
    gun.refire = 10;
    gun.duration = 2;
    let ship = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.race = "fx".into();
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        // Slow, so the held special stays out of reach for the whole test.
        u.movement = MoveStats::from_f32(5.0, 1.5, 1.6, 1.6, 0.3);
        u.hull = n(100_000);
        u.crew = n(40);
        u.special_energy_max = n(200);
        u.system_hit_points = [n(100); 5];
        u.sensor = n(2000);
        u
    };
    let mut planet = UnitDef::new("fx_world", "planet");
    planet.planet_role = Some(sta_content::PlanetRole::Producer);
    planet.radius = n(25);
    ContentDb::builder().profile(profile).features(profile.features())
        .weapon(gun).weapon(help).unit(planet)
        .unit(ship("fx_caster", &["fx_gun", "fx_help"])).unit(ship("fx_other", &[]))
        .build().unwrap()
}

fn sim(db: ContentDb, computer: bool) -> Sim {
    let seat = |p: u8, control| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control };
    let first = if computer { Control::Ai("test".into()) } else { Control::Idle };
    Sim::from_setup(&GameSetup {
        seed: 3,
        content: Arc::new(db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0, first), seat(1, Control::Idle)],
    })
}

/// Caster (player 0) at the origin, its own unit `friend` 300 ahead, an enemy 300 to the side and,
/// when asked, a second enemy nearer; the special ordered at `aim` ("friend" or "enemy"). Whom the
/// caster's regular weapons fired at in five seconds, while the special is still held.
fn regular_targets(profile: Profile, help: WeaponDef, computer: bool, allied_gun: bool, aim: &str) -> (Vec<EntityId>, [EntityId; 3]) {
    regular_targets_at(profile, help, computer, allied_gun, aim, false, false)
}

/// [`regular_targets`], the caster first set to green alert when `green`, a planet across the
/// line to the enemy when `planet`.
fn regular_targets_at(profile: Profile, help: WeaponDef, computer: bool, allied_gun: bool, aim: &str, green: bool, planet: bool) -> (Vec<EntityId>, [EntityId; 3]) {
    let mut sim = sim(db(profile, help, allied_gun), computer);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (caster_def, other) = (db.key("fx_caster").unwrap(), db.key("fx_other").unwrap());
    let caster = sim.spawn_def(caster_def, PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let friend = sim.spawn_def(other, PlayerId(0), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let enemy = sim.spawn_def(other, PlayerId(1), at(300, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    // A second enemy, nearer and with no shields: the best-scoring pick of the idle rule.
    let bait = sim.spawn_def(other, PlayerId(1), at(-200, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    for id in [friend, enemy, bait] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    sim.units.get_mut(enemy).unwrap().shields.now[0] = n(50);
    if planet {
        sim.spawn_def(db.key("fx_world").unwrap(), crate::world::NEUTRAL, at(150, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    }
    if green {
        let alert = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Alert { units: vec![caster], level: crate::command::AlertState::Green }) };
        WorldSource::step(&mut sim, &[alert]);
        assert!(!sim.opportunity_fire_allowed(caster), "{profile:?}: green holds fire");
    }
    let target = if aim == "friend" { friend } else { enemy };
    let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::Entity(target) }) };
    let mut fired = Vec::new();
    for i in 0..30 * 5 {
        let cmds = if i == 0 { vec![order.clone()] } else { Vec::new() };
        for e in WorldSource::step(&mut sim, &cmds).events {
            if let SimEvent::Fired { shooter, target: Aim::Entity(t), .. } = e
                && shooter == caster
                && !fired.contains(&t)
            {
                fired.push(t);
            }
        }
    }
    assert!(sim.scripted.a1_special_pending(caster), "{profile:?}: the special is still held");
    (fired, [friend, enemy, bait])
}

fn restore() -> A2Effect {
    A2Effect::RestoreShields(n(50))
}

/// A player's craft holding a beneficial special on its own unit fires its regular weapons at
/// the enemy the idle rule picks, never at the unit it helps, in every Armada II profile.
#[test]
fn a_beneficial_special_never_turns_a_players_regular_weapons_on_the_unit_it_helps() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for allied_gun in [false, true] {
            let (fired, [friend, _, bait]) = regular_targets(profile, special(restore(), true), false, allied_gun, "friend");
            assert!(!fired.contains(&friend), "{profile:?}: {fired:?}");
            assert_eq!(fired.first(), Some(&bait), "{profile:?}: the idle rule's pick");
        }
    }
}

/// Stock Armada II gives a computer player's craft its special's target as the regular weapons'
/// target even when the special is beneficial: a regular weapon that may fire at allies fires at
/// it, one that may not fires at nothing. The Fleet Operations hooks remove that case.
#[test]
fn a_stock_computer_players_craft_fires_at_its_special_target_fleet_ops_never() {
    let (fired, [friend, ..]) = regular_targets(Profile::Sta2Classic, special(restore(), true), true, true, "friend");
    assert_eq!(fired, [friend], "stock: the computer player's case");
    let (fired, _) = regular_targets(Profile::Sta2Classic, special(restore(), true), true, false, "friend");
    assert!(fired.is_empty(), "stock: on the friendly unit, which this weapon may not shoot: {fired:?}");
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for allied_gun in [false, true] {
            let (fired, [friend, _, bait]) = regular_targets(profile, special(restore(), true), true, allied_gun, "friend");
            assert!(!fired.contains(&friend), "{profile:?}: {fired:?}");
            assert_eq!(fired.first(), Some(&bait), "{profile:?}");
        }
    }
}

/// A special that is not beneficial makes its visible target the regular weapons' target, over a
/// better-scoring enemy nearer by, for a player's and a computer player's craft alike.
#[test]
fn a_special_that_is_not_beneficial_turns_the_regular_weapons_on_its_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        for computer in [false, true] {
            let (fired, [_, enemy, _]) = regular_targets(profile, special(A2Effect::SensorJammer, false), computer, false, "enemy");
            assert_eq!(fired, [enemy], "{profile:?}, computer {computer}");
        }
    }
}

/// A craft that holds its fire (green alert) does not fire its regular weapons at its held
/// special's target either (STA64's choice; not traced in the original).
#[test]
fn a_craft_holding_fire_does_not_fire_at_its_special_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo4] {
        let (fired, _) = regular_targets_at(profile, special(A2Effect::SensorJammer, false), false, false, "enemy", true, false);
        assert!(fired.is_empty(), "{profile:?}: {fired:?}");
    }
}

/// A planet across the line from the caster to its special's target keeps the regular weapons
/// off that target: they pick as an idle craft does (the engine's blocked-path test in the
/// commanded-special target rule; read from the executable, static). Without the test, the
/// stock and both Fleet Operations 3.x and Evolution profiles fire at the special's target or at
/// nothing; Roots, which keeps firing at other enemies while closing in, reaches the idle pick
/// through that fallback either way.
#[test]
fn a_planet_across_the_line_keeps_the_regular_weapons_off_the_special_target() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (fired, [_, enemy, bait]) = regular_targets_at(profile, special(A2Effect::SensorJammer, false), false, false, "enemy", false, true);
        assert!(!fired.contains(&enemy), "{profile:?}: {fired:?}");
        assert_eq!(fired.first(), Some(&bait), "{profile:?}: the idle rule's pick");
    }
}

/// Caster (player 0, a computer player when `computer`) first ordered to use its special (on
/// its own unit 300 ahead, or on an enemy), then to attack an enemy beyond its guns' reach,
/// with a second enemy in reach. Whom its regular weapons fired at in five seconds after.
fn attack_after_special(profile: Profile, beneficial: bool, computer: bool) -> (Vec<EntityId>, Sim, [EntityId; 3]) {
    attack_after_special_flagged(profile, beneficial, computer, false)
}

/// [`attack_after_special`], the caster's flag set by hand after the special when `flag` (as a
/// mission script's order on a computer player's craft would).
fn attack_after_special_flagged(profile: Profile, beneficial: bool, computer: bool, flag: bool) -> (Vec<EntityId>, Sim, [EntityId; 3]) {
    let effect = if beneficial { restore() } else { A2Effect::SensorJammer };
    let mut sim = sim(db(profile, special(effect, beneficial), false), computer);
    let db = Arc::clone(sim.content.as_ref().unwrap());
    let (caster_def, other) = (db.key("fx_caster").unwrap(), db.key("fx_other").unwrap());
    let caster = sim.spawn_def(caster_def, PlayerId(0), at(0, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let friend = sim.spawn_def(other, PlayerId(0), at(0, 300), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let far = sim.spawn_def(other, PlayerId(1), at(900, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    let bait = sim.spawn_def(other, PlayerId(1), at(-200, 0), (Fixed::ZERO, Fixed::ONE)).unwrap();
    for id in [friend, far, bait] {
        let u = sim.units.get_mut(id).unwrap();
        u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    }
    let aim = if beneficial { friend } else { far };
    let special = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![caster], slot: 0, target: Target::Entity(aim) }) };
    WorldSource::step(&mut sim, &[special]);
    if flag {
        sim.last_special_beneficial.set(caster, true);
    }
    let attack = Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(Order::Attack { units: vec![caster], target: far }) };
    let mut fired = Vec::new();
    for i in 0..30 * 5 {
        let cmds = if i == 0 { vec![attack.clone()] } else { Vec::new() };
        for e in WorldSource::step(&mut sim, &cmds).events {
            if let SimEvent::Fired { shooter, target: Aim::Entity(t), .. } = e
                && shooter == caster
                && !fired.contains(&t)
            {
                fired.push(t);
            }
        }
    }
    (fired, sim, [caster, far, bait])
}

/// After a beneficial commanded special, a later attack order's target fails the engine's
/// commanded-target test (the flag only the next commanded special overwrites): out of reach,
/// the craft's regular weapons pick as an idle craft does. After a special that is not
/// beneficial they hold for the ordered target (stock and Fleet Operations 3.x and Evolution;
/// Roots fires at other enemies in reach either way). Read from the executable, static.
#[test]
fn after_a_beneficial_special_an_attack_order_out_of_reach_fires_at_the_idle_pick() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (fired, _, [_, far, bait]) = attack_after_special(profile, true, false);
        assert!(!fired.contains(&far), "{profile:?}: {fired:?}");
        assert_eq!(fired.first(), Some(&bait), "{profile:?}: the idle rule's pick");
    }
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (fired, _, _) = attack_after_special(profile, false, false);
        assert!(fired.is_empty(), "{profile:?}: holds for the ordered target: {fired:?}");
    }
}

/// A computer player fires its specials directly, never through a commanded special order, so
/// its special orders set no flag: its attack order holds for the ordered target as before.
#[test]
fn a_computer_players_special_order_sets_no_flag() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let (fired, sim, [caster, ..]) = attack_after_special(profile, true, true);
        assert!(!sim.last_special_beneficial.contains(caster), "{profile:?}");
        assert!(fired.is_empty(), "{profile:?}: {fired:?}");
    }
}

/// Stock Armada II keeps a computer player's craft on its ordered target whatever the flag;
/// the Fleet Operations hooks remove that case.
#[test]
fn a_flagged_stock_computer_players_craft_keeps_its_ordered_target_fleet_ops_does_not() {
    let (fired, _, _) = attack_after_special_flagged(Profile::Sta2Classic, true, true, true);
    assert!(fired.is_empty(), "stock computer player: {fired:?}");
    for profile in [Profile::Fo3, Profile::FleetOps4] {
        let (fired, _, [_, _, bait]) = attack_after_special_flagged(profile, true, true, true);
        assert_eq!(fired.first(), Some(&bait), "{profile:?}");
    }
}

/// The flag survives a snapshot and is in the digest; Native and Armada I set none.
#[test]
fn the_last_special_flag_is_saved_and_only_the_armada_two_family_sets_it() {
    let (_, sim, [caster, ..]) = attack_after_special(Profile::Fo4, true, false);
    assert!(sim.last_special_beneficial.contains(caster));
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert!(back.last_special_beneficial.contains(caster));
    assert_eq!(back.digest(), sim.digest());
    let (_, sim, [caster, ..]) = attack_after_special(Profile::Fo4, false, false);
    assert!(!sim.last_special_beneficial.contains(caster), "a special that is not beneficial clears it");
    for profile in [Profile::Native, Profile::Sta1Classic] {
        let (_, sim, _) = attack_after_special(profile, true, false);
        assert!(sim.last_special_beneficial.is_empty(), "{profile:?}");
    }
}
