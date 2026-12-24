//! `overrideSubSystem` ([`super::weapon_hold`]): read from the hooks and the executable, static. Invented names and values.

use std::sync::Arc;

use sta_content::stock_special::StockSpecial;
use sta_content::{A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Tick, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, SimEvent, WorldSource};

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// Seat 0's base with a reflect weapon, a speed boost and an ordnance defence, all with the key set to `key`, and seat 1's
/// boat that fires torpedoes at it.
fn scene(profile: Profile, key: bool) -> (Sim, EntityId, EntityId) {
    let mut mirror = WeaponDef::new("fx_mirror", "reflectweapon", WeaponKind::Projectile);
    mirror.a1_special = Some(A1SpecialDef::new(A1SpecialKind::Reflector));
    let mut boost = WeaponDef::new("fx_boost", "speed_boost", WeaponKind::Beam);
    boost.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: n(2) }),
        target: A2Target::Immediate, duration: 0, projectile: false, flight: 1, max_targets: 1, hit_condition: 0,
    });
    let mut net = WeaponDef::new("fx_net", "ordnancedefenseweapon", WeaponKind::PointDefence);
    net.ordnance_defence = true;
    (net.range, net.refire, net.energy_cost) = (n(300), 1, Fixed::ONE);
    for weapon in [&mut mirror, &mut boost, &mut net] {
        weapon.base.special = Some(true);
        weapon.fleet_policy.override_subsystem = key;
    }
    let mut torpedo = WeaponDef::new("fx_tube", "torpedo", WeaponKind::Projectile);
    (torpedo.range, torpedo.shot_speed, torpedo.refire, torpedo.damage) = (n(800), n(300), 20, n(5));
    let craft = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        (u.hull, u.sensor, u.special_energy_max) = (n(100_000), n(3000), n(50_000));
        u
    };
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(mirror).weapon(boost).weapon(net).weapon(torpedo)
        .unit(craft("fx_base", &["fx_mirror", "fx_boost", "fx_net"])).unit(craft("fx_boat", &["fx_tube"])).build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    });
    let mut spawn = |name: &str, owner, z| sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), Vec3 { x: Fixed::ZERO, y: Fixed::ZERO, z: n(z) }, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let (base, boat) = (spawn("fx_base", 0, 0), spawn("fx_boat", 1, 600));
    (sim, base, boat)
}

/// Press all three buttons in one tick.
fn press(sim: &mut Sim, base: EntityId) {
    let commands: Vec<Command> = (0..3).map(|slot| Command {
        player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![base], slot, target: Target::None }),
    }).collect();
    sim.step(&commands);
}

/// Which of the reflect weapon, the boost and the ordnance defence are on.
fn on(sim: &Sim, base: EntityId) -> [bool; 3] {
    [super::a1_special_active(&sim.view(), base, 0), sim.specials.a2.toggles_of(base) == 1, sim.weapons.pd_on(base, 2)]
}

fn weapons(sim: &mut Sim, base: EntityId, off: bool) {
    let unit = sim.units.get_mut(base).unwrap();
    unit.flags = unit.flags.with(UnitFlags::WEAPONS_OFF, off);
}

fn idle(sim: &mut Sim, ticks: usize) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

/// The weapons go down: every running weapon goes off once. Pressed again it comes on and stays on, until the weapons have
/// come back and go down anew.
#[test]
fn a_weapon_with_the_key_goes_off_once_with_the_weapons_and_can_be_switched_on_again() {
    for profile in HOOKS {
        // STA64 does not switch the ordnance defence in the 3.x profile: it always works there.
        let all = [true, true, profile != Profile::Fo3];
        let (mut sim, base, _) = scene(profile, true);
        press(&mut sim, base);
        assert_eq!(on(&sim, base), all, "{profile:?}: on");
        weapons(&mut sim, base, true);
        idle(&mut sim, 1);
        assert_eq!(on(&sim, base), [false; 3], "{profile:?}: off with the weapons");
        press(&mut sim, base);
        idle(&mut sim, 40);
        assert_eq!(on(&sim, base), all, "{profile:?}: on again and left alone");
        weapons(&mut sim, base, false);
        idle(&mut sim, 2);
        assert_eq!(on(&sim, base), all, "{profile:?}: the weapons' return changes nothing");
        weapons(&mut sim, base, true);
        idle(&mut sim, 1);
        assert_eq!(on(&sim, base), [false; 3], "{profile:?}: the next outage");
    }
}

/// Without the key the reflect weapon and the boost go off and stay off while the weapons are down.
#[test]
fn a_weapon_without_the_key_stays_off_while_the_weapons_are_down() {
    for profile in HOOKS {
        let (mut sim, base, _) = scene(profile, false);
        press(&mut sim, base);
        weapons(&mut sim, base, true);
        idle(&mut sim, 1);
        press(&mut sim, base);
        idle(&mut sim, 1);
        assert_eq!(on(&sim, base)[..2], [false; 2], "{profile:?}");
        assert!(sim.specials.weapons_dropped.is_empty(), "{profile:?}: nothing to remember");
    }
}

/// A timed hold of the weapons is an outage like a destroyed or switched-off system.
#[test]
fn a_timed_hold_of_the_weapons_counts_as_an_outage() {
    let (mut sim, base, _) = scene(Profile::Fo4, true);
    press(&mut sim, base);
    let until: Tick = sim.clock + 60;
    sim.specials.hold_effect_for_test(base, "weapons", until);
    idle(&mut sim, 1);
    assert_eq!(on(&sim, base), [false; 3], "off with the hold");
    press(&mut sim, base);
    idle(&mut sim, 20);
    assert_eq!(on(&sim, base), [true; 3], "on again under the hold");
}

/// The ordnance defence shoots while the weapons are down only with the key.
#[test]
fn ordnance_defence_with_the_key_works_while_the_weapons_are_down() {
    for profile in HOOKS {
        for key in [true, false] {
            let (mut sim, base, boat) = scene(profile, key);
            weapons(&mut sim, base, true);
            idle(&mut sim, 1);
            press(&mut sim, base);
            sim.step(&[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![boat], target: base }) }]);
            let mut taken = false;
            for _ in 0..200 {
                taken |= sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Fired { shooter, .. } if *shooter == base));
            }
            assert_eq!(taken, key, "{profile:?}");
        }
    }
}

/// A save made while the weapons are down keeps the switched-on weapons on after loading.
#[test]
fn a_save_during_an_outage_keeps_the_weapons_switched_on_again() {
    let (mut sim, base, _) = scene(Profile::Fo4, true);
    press(&mut sim, base);
    weapons(&mut sim, base, true);
    idle(&mut sim, 1);
    press(&mut sim, base);
    let mut back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).expect("loads");
    assert_eq!(back.digest(), sim.digest());
    idle(&mut sim, 5);
    idle(&mut back, 5);
    assert_eq!(on(&back, base), [true; 3]);
    assert_eq!(back.digest(), sim.digest());
    // The record counts in the digest, and a list out of order is refused.
    let digest = sim.digest();
    let kept = std::mem::take(&mut sim.specials.weapons_dropped);
    assert_ne!(sim.digest(), digest);
    assert_eq!(kept, [base]);
    assert!(sim.restore_weapons_dropped(vec![base, base]).is_none());
}
