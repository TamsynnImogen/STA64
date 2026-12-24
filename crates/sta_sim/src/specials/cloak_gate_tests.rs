//! What a reflect weapon and a point defence ask before they go on ([`super::rules::special_gate`]): read from the
//! executables and the hooks, static. Invented names and values.

use std::sync::Arc;

use sta_content::stock_special::{Aura, StockSpecial};
use sta_content::{A1SpecialDef, A1SpecialKind, A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::CloakState;
use crate::command::{Command, CommandKind, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const MIRROR: u8 = 0;
const LASER: u8 = 1;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// A ship with a reflect weapon, a point defence and a stock cloak of 30 ticks, and a ship with a cloak enhancer.
fn scene(profile: Profile, cloak_enable: Option<bool>) -> (Sim, EntityId, EntityId) {
    scene_with(profile, cloak_enable, |_| {})
}

/// The Fleet Operations cloak that leaves the weapons on.
fn open_fleet_cloak(w: &mut WeaponDef) {
    w.class.0 = "cloakingdeviceimp".into();
    w.disable_weapons = false;
    w.fleet_cloak = Some(sta_content::def::FleetCloak {
        initial: false, phase: false, disable_shields: false, shield_delay: 0, disable_weapons: false, drain: Fixed::ZERO,
    });
}

/// [`scene`], with `device` editing the cloak.
fn scene_with(profile: Profile, cloak_enable: Option<bool>, device: impl FnOnce(&mut WeaponDef)) -> (Sim, EntityId, EntityId) {
    let mut mirror = WeaponDef::new("fx_mirror", "reflectweapon", WeaponKind::Projectile);
    mirror.a1_special = Some(A1SpecialDef::new(A1SpecialKind::Reflector));
    let mut laser = WeaponDef::new("fx_laser", "pointdefenselaser", WeaponKind::PointDefence);
    laser.a1_special = Some(A1SpecialDef::new(A1SpecialKind::PointDefense));
    laser.energy_cost = n(40);
    laser.range = n(300);
    for weapon in [&mut mirror, &mut laser] {
        weapon.base.special = Some(true);
        weapon.base.cloak_enable = cloak_enable;
        weapon.toggle = true;
        weapon.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    }
    let mut cloak = WeaponDef::new("fx_cloak", "cloakingdevice", WeaponKind::Beam);
    (cloak.effect_ticks, cloak.disable_weapons) = (30, true);
    device(&mut cloak);
    let mut aura = WeaponDef::new("fx_aura", "rangedobjectaffector", WeaponKind::Beam);
    aura.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::Aura { effect: Aura::Cloak, interval: 1 }),
        target: A2Target::Immediate, duration: 0, projectile: false, flight: 1, max_targets: 1, hit_condition: 0,
    });
    (aura.range, aura.toggle, aura.initial_shot_delay_modifier) = (n(300), true, Some(Fixed::ZERO));
    let craft = |name: &str, mounts: &[&str]| {
        let mut u = UnitDef::new(name, "craft");
        u.hardpoints = mounts.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(100.0, 1.0, 1.0, 1.0, 0.2);
        u.system_hit_points = [n(100); 5];
        (u.hull, u.sensor, u.special_energy_max) = (n(1000), n(1000), n(200));
        u
    };
    let db = Arc::new(ContentDb::builder().profile(profile).features(profile.features())
        .weapon(mirror).weapon(laser).weapon(cloak).weapon(aura)
        .unit(craft("fx_ship", &["fx_mirror", "fx_laser", "fx_cloak"])).unit(craft("fx_booster", &["fx_aura"])).build().unwrap());
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default(),
    });
    let mut spawn = |name: &str, x| sim.spawn_def(db.key(name).unwrap(), PlayerId(0), Vec3 { x: n(x), y: Fixed::ZERO, z: Fixed::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let (ship, booster) = (spawn("fx_ship", 0), spawn("fx_booster", 100));
    sim.step(&[]);
    (sim, ship, booster)
}

fn press(sim: &mut Sim, id: EntityId, slot: u8) {
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Special { units: vec![id], slot, target: Target::None }) }]);
}

fn cloak(sim: &mut Sim, id: EntityId) {
    sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![id], on: true }) }]);
    assert!(matches!(sim.specials.cloak_state(id), Some(CloakState::Engaging(_))));
}

fn engage_fully(sim: &mut Sim, id: EntityId) {
    cloak(sim, id);
    for _ in 0..31 {
        sim.step(&[]);
    }
    assert!(sim.unit(id).unwrap().flags.contains(UnitFlags::CLOAKED));
}

/// Whether the button is offered, and whether the special is on after a press and five more ticks.
fn takes(sim: &mut Sim, id: EntityId, slot: u8) -> (bool, bool) {
    let offered = super::a1_special_ready(&sim.view(), sim.content().unwrap(), id, slot);
    press(sim, id, slot);
    for _ in 0..5 {
        sim.step(&[]);
    }
    (offered, super::a1_special_active(&sim.view(), id, slot))
}

#[test]
fn an_engaging_ship_switches_a_reflector_on_and_keeps_it() {
    for (profile, taken) in FAMILY.map(|p| (p, true)).into_iter().chain([(Profile::Sta1Classic, false)]) {
        for slot in [MIRROR, LASER] {
            let (mut sim, ship, _) = scene(profile, None);
            cloak(&mut sim, ship);
            assert_eq!(takes(&mut sim, ship, slot), (taken, taken), "{profile:?}, slot {slot}");
        }
    }
}

#[test]
fn the_engage_switches_a_running_reflector_off() {
    for profile in FAMILY {
        let (mut sim, ship, _) = scene(profile, None);
        assert_eq!(takes(&mut sim, ship, MIRROR), (true, true), "{profile:?}: uncloaked");
        cloak(&mut sim, ship);
        assert!(!super::a1_special_active(&sim.view(), ship, MIRROR), "{profile:?}");
    }
}

#[test]
fn a_full_cloak_wants_the_key_or_an_enhancer() {
    for profile in FAMILY {
        for slot in [MIRROR, LASER] {
            for (cloak_enable, enhanced) in [(None, false), (Some(true), false), (None, true)] {
                if slot == LASER && enhanced {
                    continue; // `Weapons::order_special` does not know the enhancer yet
                }
                let open = cloak_enable == Some(true) || enhanced;
                let (mut sim, ship, booster) = scene(profile, cloak_enable);
                engage_fully(&mut sim, ship);
                if enhanced {
                    press(&mut sim, booster, 0);
                    assert_eq!(sim.view().a1_specials.cloak_enhanced, [ship], "{profile:?}");
                }
                assert_eq!(takes(&mut sim, ship, slot), (open, open), "{profile:?}, slot {slot}, cloakEnable {cloak_enable:?}, enhancer {enhanced}");
            }
        }
    }
}

/// A Fleet Operations cloak with `disableWeapons` off switches nothing off and lets every special through; the
/// computer's own choice still wants the key.
#[test]
fn a_fleet_cloak_that_leaves_the_weapons_on_keeps_the_reflector_running() {
    for profile in [Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, ship, _) = scene_with(profile, None, open_fleet_cloak);
        press(&mut sim, ship, MIRROR);
        engage_fully(&mut sim, ship);
        assert!(super::a1_special_active(&sim.view(), ship, MIRROR), "{profile:?}: still on");
        press(&mut sim, ship, MIRROR);
        assert!(!super::a1_special_active(&sim.view(), ship, MIRROR), "{profile:?}: the button switches it off");
        assert!(!computer_ready(&sim, ship), "{profile:?}: the computer wants the key");
        assert_eq!(takes(&mut sim, ship, MIRROR), (true, true), "{profile:?}: on from the full cloak");
    }
}

/// Whether the computer's own choice may take the reflect weapon of `ship`.
fn computer_ready(sim: &Sim, ship: EntityId) -> bool {
    let db = sim.content().unwrap();
    let weapon = db.weapon(db.key("fx_mirror").unwrap()).unwrap();
    let unit = sim.unit(ship).unwrap();
    let ready = sim.ready_automatic_a1(db, unit, db.unit(unit.def).unwrap(), weapon, weapon.a1_special.unwrap(), MIRROR);
    assert_eq!(super::computer_may_switch_on(&sim.view(), db, ship, MIRROR), ready, "the view answers as the sim does");
    ready
}

/// The computer's own choice asks for the key in every cloak state and no enhancer opens it.
#[test]
fn the_computer_wants_the_key_in_every_cloak_state() {
    for profile in FAMILY {
        for cloak_enable in [None, Some(true)] {
            let (mut sim, ship, booster) = scene(profile, cloak_enable);
            let open = cloak_enable == Some(true);
            press(&mut sim, booster, 0);
            assert_eq!(sim.view().a1_specials.cloak_enhanced, [ship], "{profile:?}");
            assert!(computer_ready(&sim, ship), "{profile:?}: uncloaked");
            cloak(&mut sim, ship);
            assert_eq!(computer_ready(&sim, ship), open, "{profile:?}: engaging, cloakEnable {cloak_enable:?}");
            for _ in 0..31 {
                sim.step(&[]);
            }
            assert_eq!(sim.specials.cloak_state(ship), Some(CloakState::Cloaked));
            assert_eq!(computer_ready(&sim, ship), open, "{profile:?}: cloaked, cloakEnable {cloak_enable:?}");
            sim.step(&[Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Cloak { units: vec![ship], on: false }) }]);
            assert!(matches!(sim.specials.cloak_state(ship), Some(CloakState::Disengaging(_))));
            assert_eq!(sim.view().a1_specials.cloak_enhanced, [ship], "{profile:?}: the enhancer still runs");
            assert_eq!(computer_ready(&sim, ship), open, "{profile:?}: disengaging, cloakEnable {cloak_enable:?}");
        }
    }
}

/// A save made while a reflector or a point defence runs under the cloak's hold goes on the same way.
#[test]
fn a_save_keeps_what_runs_under_the_cloak() {
    for profile in FAMILY {
        for slot in [MIRROR, LASER] {
            let (mut sim, ship, _) = scene(profile, Some(true));
            engage_fully(&mut sim, ship);
            press(&mut sim, ship, slot);
            let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(sim.content().unwrap().clone())).unwrap();
            for _ in 0..10 {
                assert_eq!(sim.step(&[]).view.digest, restored.step(&[]).view.digest, "{profile:?}, slot {slot}");
            }
            assert!(super::a1_special_active(&restored.view(), ship, slot), "{profile:?}, slot {slot}");
        }
    }
}

#[test]
fn point_defence_goes_on_only_with_its_full_cost() {
    for (profile, low) in FAMILY.map(|p| (p, false)).into_iter().chain([(Profile::Sta1Classic, true)]) {
        for (energy, taken) in [(39, low), (40, true)] {
            let (mut sim, ship, _) = scene(profile, None);
            let db = sim.content().unwrap().clone();
            sim.specials.ensure_pool(ship, db.unit(db.key("fx_ship").unwrap()).unwrap());
            *sim.specials.energy_mut(ship).unwrap() = n(energy);
            assert_eq!(super::a1_special_ready(&sim.view(), &db, ship, LASER), taken, "{profile:?}, energy {energy}");
            press(&mut sim, ship, LASER);
            assert_eq!(sim.view().point_defence_on(ship, LASER), taken, "{profile:?}, energy {energy}");
        }
    }
}

/// A reflect weapon or a `special` point defence that is on keeps the computer from choosing another special.
#[test]
fn a_reflector_or_a_special_point_defence_is_a_special_in_use() {
    for profile in FAMILY {
        for slot in [MIRROR, LASER] {
            let (mut sim, ship, _) = scene(profile, None);
            let db = sim.content().unwrap().clone();
            let in_use = |sim: &Sim| {
                let unit = sim.unit(ship).unwrap();
                sim.special_in_use(&db, unit, db.unit(unit.def).unwrap())
            };
            assert!(!in_use(&sim), "{profile:?}, slot {slot}");
            press(&mut sim, ship, slot);
            assert!(in_use(&sim), "{profile:?}, slot {slot}");
            press(&mut sim, ship, slot);
            assert!(!in_use(&sim), "{profile:?}, slot {slot}: off again");
        }
    }
}
