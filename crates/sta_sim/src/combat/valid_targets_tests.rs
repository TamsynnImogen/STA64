//! `validTargets` on every weapon class of the Fleet Operations hooks (`hit_roll::valid_target`): regular fire,
//! an attack order, an ordered special and the computer's special ask it; an area effect does not (read from the
//! hooks and the executable, static). Invented names and values.

use std::sync::Arc;

use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, Lookup, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const HOOKS: [Profile; 3] = [Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

/// Nothing but `listed` (and `half`, whose entry is not a full one).
fn only_listed() -> Option<Lookup> {
    Some(Lookup { base: Fixed::ZERO, rows: vec![(Arc::from("fx_listed.odf"), Fixed::ONE), (Arc::from("fx_half"), Fixed::from_f64(0.5))].into() })
}

fn gun(table: Option<Lookup>) -> WeaponDef {
    let mut w = WeaponDef::new("fx_gun", "phaser", WeaponKind::Beam);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.range = n(200);
    w.damage = n(1);
    w.refire = 10;
    w.valid_targets = table;
    w
}

fn special(target: A2Target, table: Option<Lookup>) -> WeaponDef {
    let mut w = WeaponDef::new("fx_special", "fx_special", WeaponKind::Beam);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.base.special = Some(true);
    w.range = n(200);
    w.energy_cost = n(30);
    w.shot_speed = n(1000);
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef { effect: A2Effect::SensorJammer, target, duration: 700, flight: 1, max_targets: 9, hit_condition: 0, projectile: false });
    w.valid_targets = table;
    w
}

/// A craft with `weapon` alone at the origin and an enemy of class `foe` `distance` to its east.
fn scene(profile: Profile, weapon: WeaponDef, foe: &str, distance: i32) -> (Sim, EntityId, EntityId) {
    let ship = |name: &str, mount: Option<&str>| {
        let mut u = UnitDef::new(name, "craft");
        u.race = "fx".into();
        u.hardpoints = mount.iter().map(|&m| Hardpoint { weapon: DefRef::new(m), node: "hp01".into(), arc: None }).collect();
        u.movement = MoveStats::from_f32(60.0, 60.0, 60.0, 60.0, 3.0);
        u.hull = n(100_000);
        u.crew = n(40);
        u.special_energy_max = n(200);
        u.system_hit_points = [n(100); 5];
        u.sensor = n(3000);
        u
    };
    let mount = weapon.odf.clone();
    let mut builder = ContentDb::builder().profile(profile).features(profile.features()).weapon(weapon).unit(ship("fx_shooter", Some(&mount)));
    for name in ["fx_listed", "fx_half", "fx_other", "fx_listed_refit"] {
        builder = builder.unit(ship(name, None));
    }
    let db = Arc::new(builder.build().unwrap());
    let seat = |p: u8| PlayerSetup { id: PlayerId(p), team: TeamId(p), race: "fx".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        content: Arc::clone(&db),
        map: Arc::new(MapDef::empty()),
        options: GameOptions::default(),
        players: vec![seat(0), seat(1)],
    });
    let mut spawn = |name: &str, owner, x| sim.spawn_def(db.key(name).unwrap(), PlayerId(owner), Vec3 { x: n(x), ..Vec3::ZERO }, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let (shooter, foe) = (spawn("fx_shooter", 0, 0), spawn(foe, 1, distance));
    let u = sim.units.get_mut(foe).unwrap();
    u.flags = u.flags.with(crate::view::UnitFlags::ENGINES_OFF, true);
    (sim, shooter, foe)
}

fn order(order: Order) -> Command {
    Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(order) }
}

/// Shots of `shooter` over `ticks` ticks, the first with `commands`.
fn shots(sim: &mut Sim, shooter: EntityId, commands: &[Command], ticks: usize) -> usize {
    (0..ticks).map(|t| {
        sim.step(if t == 0 { commands } else { &[] }).events.iter()
            .filter(|e| matches!(e, SimEvent::Fired { shooter: s, .. } if *s == shooter)).count()
    }).sum()
}

/// Regular fire, on its own and on an attack order: the listed class alone is shot at. A class built on the listed
/// one has its own name and is not covered, and an entry other than one refuses.
#[test]
fn a_regular_weapon_fires_only_at_the_classes_its_table_allows() {
    for profile in HOOKS {
        for (foe, fires) in [("fx_listed", true), ("fx_half", false), ("fx_other", false), ("fx_listed_refit", false)] {
            let (mut sim, shooter, _) = scene(profile, gun(only_listed()), foe, 100);
            assert_eq!(shots(&mut sim, shooter, &[], 200) > 0, fires, "{profile:?} {foe}: on its own");
            let (mut sim, shooter, target) = scene(profile, gun(only_listed()), foe, 100);
            let attack = order(Order::Attack { units: vec![shooter], target });
            assert_eq!(shots(&mut sim, shooter, &[attack], 200) > 0, fires, "{profile:?} {foe}: ordered");
        }
        // No key: everything.
        let (mut sim, shooter, _) = scene(profile, gun(None), "fx_other", 100);
        assert!(shots(&mut sim, shooter, &[], 200) > 0, "{profile:?}: no table");
    }
}

/// An attack order on a class the only weapon may not shoot is accepted; the craft closes to its range and stays
/// there without a shot.
#[test]
fn a_refused_attack_order_closes_in_and_stops_at_range() {
    for profile in HOOKS {
        let (mut sim, shooter, target) = scene(profile, gun(only_listed()), "fx_other", 900);
        let attack = order(Order::Attack { units: vec![shooter], target });
        assert_eq!(shots(&mut sim, shooter, &[attack], 1200), 0, "{profile:?}");
        let there = sim.unit(shooter).unwrap().pos.x;
        assert!(there > n(500) && there < n(900), "{profile:?}: closed in, at {there:?}");
        shots(&mut sim, shooter, &[], 300);
        let later = sim.unit(shooter).unwrap().pos.x;
        assert!((later - there).abs() < n(5), "{profile:?}: settled, {there:?} then {later:?}");
    }
}

/// An ordered special at a class its table leaves out: the order is taken and stays, nothing is spent, and a new
/// order ends it. A listed class gets the shot and the order is done.
#[test]
fn an_ordered_special_waits_on_a_target_its_table_leaves_out() {
    let full = n(200);
    for profile in HOOKS {
        for distance in [100, 600] {
            let (mut sim, shooter, target) = scene(profile, special(A2Target::Entity, only_listed()), "fx_other", distance);
            let cast = |target| order(Order::Special { units: vec![shooter], slot: 0, target: Target::Entity(target) });
            shots(&mut sim, shooter, &[cast(target)], 900);
            assert!(sim.scripted.a1_special_pending(shooter), "{profile:?} {distance}: the order stays");
            assert_eq!(sim.specials.energy_of(shooter).unwrap_or(full), full, "{profile:?} {distance}: nothing fired");
            shots(&mut sim, shooter, &[order(Order::Stop { units: vec![shooter] })], 2);
            assert!(!sim.scripted.a1_special_pending(shooter), "{profile:?} {distance}: a stop ends it");

            let (mut sim, shooter, target) = scene(profile, special(A2Target::Entity, only_listed()), "fx_listed", distance);
            let cast = order(Order::Special { units: vec![shooter], slot: 0, target: Target::Entity(target) });
            let mut spent = false;
            for t in 0..900 {
                sim.step(if t == 0 { std::slice::from_ref(&cast) } else { &[] });
                spent |= sim.specials.energy_of(shooter).unwrap_or(full) < full;
            }
            assert!(spent && !sim.scripted.a1_special_pending(shooter), "{profile:?} {distance}: the listed class is hit");
        }
    }
}

/// Short of energy in reach of a refused target, the order is not spent either: the engine asks the table before it
/// triggers the weapon.
#[test]
fn an_unready_special_keeps_its_order_at_a_refused_target() {
    for profile in HOOKS {
        for (foe, kept) in [("fx_other", true), ("fx_listed", false)] {
            let (mut sim, shooter, target) = scene(profile, special(A2Target::Entity, only_listed()), foe, 100);
            let until = sim.clock + 5000;
            sim.specials.a2.set_cooldown_for_test(shooter, 0, until);
            shots(&mut sim, shooter, &[order(Order::Special { units: vec![shooter], slot: 0, target: Target::Entity(target) })], 30);
            assert_eq!(sim.scripted.a1_special_pending(shooter), kept, "{profile:?} {foe}");
        }
    }
}

/// A special without a target reaches the units around it whatever the table says.
#[test]
fn an_area_special_is_not_limited_by_the_table() {
    for profile in HOOKS {
        let (mut sim, shooter, _) = scene(profile, special(A2Target::Immediate, only_listed()), "fx_other", 100);
        shots(&mut sim, shooter, &[order(Order::Special { units: vec![shooter], slot: 0, target: Target::None })], 3);
        assert!(sim.specials.energy_of(shooter).unwrap() < n(199), "{profile:?}: fired");
    }
}
