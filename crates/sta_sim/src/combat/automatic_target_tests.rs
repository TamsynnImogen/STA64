//! What a unit's own target picks leave out: derelicts, and units inside a hiding nebula. Invented values.

use std::sync::Arc;

use sta_content::map::{Region, RegionKind, RegionShape};
use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::event::{SimEvent, Target};
use crate::movement::approach_tests;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::view::UnitFlags;
use crate::{Sim, WorldSource};

const ARMADA_TWO: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: Fixed::from_int(x), y: Fixed::ZERO, z: Fixed::from_int(z) }
}

/// The approach scene's units, a shooter of the exempt race, an armed station, and a nebula that hides its contents.
fn db(profile: Profile) -> Arc<ContentDb> {
    let base = approach_tests::db(profile, Some(1100));
    let mut builder = ContentDb::builder().profile(profile).features(base.features().clone());
    for def in base.weapons() {
        builder = builder.weapon(def.clone());
    }
    for def in base.units() {
        builder = builder.unit(def.clone());
    }
    let mut exempt = base.unit(base.key("st_destroy").unwrap()).unwrap().clone();
    exempt.odf = "st_exempt".into();
    exempt.race = "Species8472".into();
    let ship = base.unit(base.key("st_destroy").unwrap()).unwrap();
    let mut station = UnitDef::new("st_station", "starbase");
    (station.race, station.radius, station.sensor, station.hull) = (ship.race.clone(), ship.radius, ship.sensor, ship.hull);
    station.hardpoints = ship.hardpoints.clone();
    let text = "classLabel = \"nebula_obj\"\nunitName = \"st_hide\"\ncraft_speed_coefficient = 1\nhideContents = 1\n";
    let (nebula, _) = sta_content::odf::load_with(Default::default(), &Default::default(), &["st_hide".to_owned()], &mut |_, version| (version == 0).then(|| text.to_owned())).unwrap();
    let nebula: UnitDef = nebula.units().next().unwrap().clone();
    Arc::new(builder.unit(exempt).unit(station).unit(nebula).build().unwrap().with_rules(base.rules().clone()))
}

fn game(profile: Profile, control: Control, nebula: bool) -> Sim {
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { x: Fixed::from_int(-4000), y: Fixed::from_int(-500), z: Fixed::from_int(-4000) }, Vec3 { x: Fixed::from_int(4000), y: Fixed::from_int(500), z: Fixed::from_int(4000) });
    if nebula {
        map.regions = vec![Region { kind: RegionKind::Nebula, odf: "st_hide".into(), shape: RegionShape::Sphere { centre: v(0, 300), radius: Fixed::from_int(150) } }];
    }
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control };
    Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(map), content: db(profile), players: vec![seat(1, control), seat(2, Control::Remote)], options: GameOptions::default() })
}

fn put(sim: &mut Sim, odf: &str, owner: PlayerId, at: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    let id = sim.spawn_def(key, owner, at, AHEAD).unwrap();
    let unit = sim.units.get_mut(id).unwrap();
    unit.flags = unit.flags.with(UnitFlags::ENGINES_OFF, true);
    id
}

fn order(sim: &mut Sim, order: Order) {
    WorldSource::step(sim, &[Command { player: PlayerId(1), seq: 0, kind: CommandKind::Order(order) }]);
}

/// Does `shooter` fire at `target` within three seconds?
fn fires(sim: &mut Sim, shooter: EntityId, target: EntityId) -> bool {
    (0..90).any(|_| WorldSource::step(sim, &[]).events.iter().any(|e| {
        matches!(e, SimEvent::Fired { shooter: s, target: Target::Entity(t), .. } if *s == shooter && *t == target)
    }))
}

/// A shooter of `odf` for `control`, and an enemy derelict in its reach.
fn beside_a_derelict(profile: Profile, control: &Control, odf: &str) -> (Sim, EntityId, EntityId) {
    let mut sim = game(profile, control.clone(), false);
    let derelict = put(&mut sim, "st_target", PlayerId(2), v(0, 250));
    sim.subsystems.edit(derelict, |r| r.derelict = true);
    let shooter = put(&mut sim, odf, PlayerId(1), v(0, 0));
    (sim, shooter, derelict)
}

/// An idle craft, a computer's too, leaves a derelict alone and fires at the crewed enemy beside it; an order
/// still fires at the derelict, and so does search and destroy (measured in Roots; the family read from the
/// executable, static).
#[test]
fn the_armada_two_family_leaves_derelicts_alone_without_an_order() {
    for profile in ARMADA_TWO {
        for control in &[Control::Human, Control::Idle] {
            let (mut sim, shooter, derelict) = beside_a_derelict(profile, control, "st_destroy");
            assert!(!fires(&mut sim, shooter, derelict), "{profile:?} {control:?}: idle");
            order(&mut sim, Order::AttackAny { units: vec![shooter] });
            assert_eq!(sim.weapons.attack_of(shooter), None, "{profile:?} {control:?}: attack without a target");
            order(&mut sim, Order::SearchAndDestroy { units: vec![shooter] });
            assert!(fires(&mut sim, shooter, derelict), "{profile:?} {control:?}: search and destroy");

            let (mut sim, shooter, derelict) = beside_a_derelict(profile, control, "st_destroy");
            let crewed = put(&mut sim, "st_target", PlayerId(2), v(100, 300));
            assert!(fires(&mut sim, shooter, crewed), "{profile:?} {control:?}: the crewed one");
            order(&mut sim, Order::Attack { units: vec![shooter], target: derelict });
            assert!(fires(&mut sim, shooter, derelict), "{profile:?} {control:?}: ordered");
        }
    }
}

/// An attack without a target (a computer player's free attack, a script's) and an ordered one: when the target
/// loses its crew, a computer's unit stays on it until a living enemy is in reach, and a human's stops (read from
/// the executable, static).
#[test]
fn a_computers_attack_stays_on_its_new_derelict_until_a_living_enemy_is_in_reach() {
    for profile in ARMADA_TWO {
        for (control, computer) in [(Control::Ai("any".into()), true), (Control::Human, false), (Control::Idle, false)] {
            for ordered in [false, true] {
                let what = format!("{profile:?} {control:?} ordered {ordered}");
                let mut sim = game(profile, control.clone(), false);
                let target = put(&mut sim, "st_target", PlayerId(2), v(0, 250));
                sim.units.get_mut(target).unwrap().crew = Some([Fixed::from_int(50); 2]);
                let shooter = put(&mut sim, "st_destroy", PlayerId(1), v(0, 0));
                let units = vec![shooter];
                order(&mut sim, if ordered { Order::Attack { units, target } } else { Order::AttackAny { units } });
                assert_eq!(sim.weapons.attack_of(shooter), Some(target), "{what}: before");
                WorldSource::step(&mut sim, &[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(target, Fixed::ZERO)) }]);
                for _ in 0..10 {
                    WorldSource::step(&mut sim, &[]);
                }
                assert_eq!(sim.weapons.attack_of(shooter), computer.then_some(target), "{what}: after");
                if computer {
                    let crewed = put(&mut sim, "st_target", PlayerId(2), v(100, 300));
                    for _ in 0..10 {
                        WorldSource::step(&mut sim, &[]);
                    }
                    assert_eq!(sim.weapons.attack_of(shooter), Some(crewed), "{what}: a living enemy");
                }
            }
        }
    }
}

/// A computer's armed station under a script's attack order does as a craft does (read from the executable,
/// static), and the match can be saved and loaded at every point of it.
#[test]
fn a_computers_station_stays_on_its_new_derelict_and_the_match_saves() {
    for profile in ARMADA_TWO {
        for (control, computer) in [(Control::Ai("any".into()), true), (Control::Human, false)] {
            let what = format!("{profile:?} {control:?}");
            let mut sim = game(profile, control, false);
            let target = put(&mut sim, "st_target", PlayerId(2), v(0, 250));
            sim.units.get_mut(target).unwrap().crew = Some([Fixed::from_int(50); 2]);
            let station = put(&mut sim, "st_station", PlayerId(1), v(0, 0));
            assert_eq!(sim.units.get(station).unwrap().kind, crate::world::EntityKind::Station, "{what}");
            let loads = |sim: &Sim, when: &str| {
                let loaded = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(sim.content().unwrap())));
                let loaded = loaded.unwrap_or_else(|why| panic!("{what}: {when}: {why:?}"));
                assert_eq!(loaded.digest(), sim.digest(), "{what}: {when}");
                assert_eq!(loaded.weapons.attack_of(station), sim.weapons.attack_of(station), "{what}: {when}");
            };
            let attack = CommandKind::Order(Order::Attack { units: vec![station], target });
            WorldSource::step(&mut sim, &[Command { player: PlayerId::SCRIPT, seq: 0, kind: attack }]);
            assert_eq!(sim.weapons.attack_of(station), Some(target), "{what}: before");
            WorldSource::step(&mut sim, &[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(target, Fixed::ZERO)) }]);
            loads(&sim, "as the crew goes");
            for _ in 0..10 {
                WorldSource::step(&mut sim, &[]);
            }
            assert_eq!(sim.weapons.attack_of(station), computer.then_some(target), "{what}: after");
            loads(&sim, "on the derelict");
            if computer {
                let crewed = put(&mut sim, "st_target", PlayerId(2), v(100, 300));
                for _ in 0..10 {
                    WorldSource::step(&mut sim, &[]);
                }
                assert_eq!(sim.weapons.attack_of(station), Some(crewed), "{what}: a living enemy");
                loads(&sim, "on the living enemy");
            }
        }
    }
}

/// The attack of a unit on search and destroy, and that of the exempt race, outlasts the crew of its target on a
/// human's seat too (read from the executable, static).
#[test]
fn the_exempt_attacks_outlast_the_targets_crew_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        for (odf, searching, goes_on) in [("st_destroy", false, false), ("st_destroy", true, true), ("st_exempt", false, true)] {
            let mut sim = game(profile, Control::Human, false);
            let target = put(&mut sim, "st_target", PlayerId(2), v(0, 250));
            sim.units.get_mut(target).unwrap().crew = Some([Fixed::from_int(50); 2]);
            let shooter = put(&mut sim, odf, PlayerId(1), v(0, 0));
            let units = vec![shooter];
            order(&mut sim, if searching { Order::SearchAndDestroy { units } } else { Order::Attack { units, target } });
            assert_eq!(sim.weapons.attack_of(shooter), Some(target), "{profile:?} {odf} {searching}");
            WorldSource::step(&mut sim, &[Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitCrew(target, Fixed::ZERO)) }]);
            assert!(sim.subsystems.get(target).is_some_and(|r| r.derelict), "{profile:?} {odf}: derelict");
            assert_eq!(sim.weapons.attack_of(shooter), goes_on.then_some(target), "{profile:?} {odf} {searching}: after");
        }
    }
}

/// One race's units take derelicts all the same, by definition or by a mission script's change of race (read
/// from the executable, static).
#[test]
fn the_exempt_race_picks_derelicts_in_the_armada_two_family() {
    for profile in ARMADA_TWO {
        let (mut sim, shooter, derelict) = beside_a_derelict(profile, &Control::Human, "st_exempt");
        assert!(fires(&mut sim, shooter, derelict), "{profile:?}");

        let (mut sim, shooter, derelict) = beside_a_derelict(profile, &Control::Human, "st_destroy");
        assert!(!fires(&mut sim, shooter, derelict), "{profile:?}: before the script");
        let race = Command { player: PlayerId::SCRIPT, seq: 0, kind: CommandKind::Edit(Edit::UnitRace(shooter, "Species8472".into())) };
        WorldSource::step(&mut sim, &[race]);
        assert!(fires(&mut sim, shooter, derelict), "{profile:?}: race changed by a script");
    }
}

/// A guard of the Armada II family leaves a derelict beside its ward alone and takes a crewed enemy there.
#[test]
fn a_guard_leaves_derelicts_alone() {
    for profile in ARMADA_TWO {
        for derelict in [true, false] {
            let (mut sim, guard, enemy) = beside_a_derelict(profile, &Control::Human, "st_destroy");
            sim.subsystems.edit(enemy, |r| r.derelict = derelict);
            let ward = put(&mut sim, "st_target", PlayerId(1), v(100, 0));
            order(&mut sim, Order::Guard { units: vec![guard], ward });
            let expected = if derelict { vec![] } else { vec![(guard, enemy)] };
            assert_eq!(sim.scripted.guard_tick.fire, expected, "{profile:?} derelict {derelict}");
        }
    }
}

/// Armada I: a human's craft leaves them, a computer's does not. Native has no such rule.
#[test]
fn armada_one_and_native_keep_their_own_derelict_rule() {
    for (profile, control, expected) in [
        (Profile::Sta1Classic, Control::Human, false), (Profile::Sta1Classic, Control::Idle, true),
        (Profile::Native, Control::Human, true), (Profile::Native, Control::Idle, true),
    ] {
        let (mut sim, shooter, derelict) = beside_a_derelict(profile, &control, "st_destroy");
        assert_eq!(fires(&mut sim, shooter, derelict), expected, "{profile:?} {control:?}");
    }
}

/// Armada II family: attack without a target, search and destroy, the assist and the guard leave out an enemy
/// inside a hiding nebula the craft is outside of, although a friend in there sees it (read from the
/// executable, static).
#[test]
fn no_pick_takes_an_enemy_inside_a_hiding_nebula() {
    for profile in ARMADA_TWO {
        for nebula in [true, false] {
            let scene = || {
                let mut sim = game(profile, Control::Human, nebula);
                let shooter = put(&mut sim, "st_destroy", PlayerId(1), v(0, 0));
                let friend = put(&mut sim, "st_target", PlayerId(1), v(60, 300));
                let enemy = put(&mut sim, "st_target", PlayerId(2), v(0, 300));
                (sim, shooter, friend, enemy)
            };
            for (name, give) in [
                ("attack without a target", (|s| Order::AttackAny { units: vec![s] }) as fn(EntityId) -> Order),
                ("search and destroy", |s| Order::SearchAndDestroy { units: vec![s] }),
            ] {
                let (mut sim, shooter, _, enemy) = scene();
                order(&mut sim, give(shooter));
                assert_eq!(sim.weapons.attack_of(shooter), (!nebula).then_some(enemy), "{profile:?} nebula {nebula}: {name}");
            }
            let (mut sim, shooter, friend, enemy) = scene();
            order(&mut sim, Order::Guard { units: vec![shooter], ward: friend });
            let expected = if nebula { vec![] } else { vec![(shooter, enemy)] };
            assert_eq!(sim.scripted.guard_tick.fire, expected, "{profile:?} nebula {nebula}: guard");
            let (mut sim, shooter, friend, enemy) = scene();
            order(&mut sim, Order::Alert { units: vec![shooter], level: crate::command::AlertState::Red });
            sim.weapons.stop_attack(&sim.units, PlayerId::SCRIPT, &[shooter]);
            let level = crate::command::AutonomyLevel::High;
            order(&mut sim, Order::Autonomy { units: vec![shooter], kind: crate::command::AutonomyKind::Movement, level });
            sim.weapons.stop_attack(&sim.units, PlayerId::SCRIPT, &[shooter]);
            let hit = SimEvent::Hit { target: friend, by: enemy, weapon: sta_content::ContentKey::NONE, facing: 0, shield: Fixed::ZERO, hull: Fixed::ONE, at: Vec3::ZERO };
            let content = sim.content.clone();
            sim.engagement.record(content.as_deref(), sim.clock, &[hit]);
            sim.assist_idle();
            assert_eq!(sim.weapons.attack_of(shooter), (!nebula).then_some(enemy), "{profile:?} nebula {nebula}: assist");
        }
    }
}

/// The first tick of a game and the first after a load know what the nebula hides: a computer's craft on
/// red alert pursues no enemy in there, and the loaded game goes on, and shows its view, as the saved one does.
#[test]
fn a_loaded_game_knows_what_a_nebula_hides() {
    for profile in ARMADA_TWO {
        for nebula in [true, false] {
            let mut sim = game(profile, Control::Ai("skirmish".into()), nebula);
            let shooter = put(&mut sim, "st_destroy", PlayerId(1), v(0, 0));
            put(&mut sim, "st_target", PlayerId(1), v(60, 300));
            let enemy = put(&mut sim, "st_target", PlayerId(2), v(0, 300));
            WorldSource::step(&mut sim, &[]);
            assert_eq!(sim.weapons.attack_of(shooter), (!nebula).then_some(enemy), "{profile:?} nebula {nebula}: first tick");

            let mut loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
            assert_eq!(loaded.view().target_tests.nebula_hidden, sim.view().target_tests.nebula_hidden, "{profile:?} nebula {nebula}: view");
            for tick in 0..30 {
                WorldSource::step(&mut sim, &[]);
                WorldSource::step(&mut loaded, &[]);
                assert!(loaded.snapshot() == sim.snapshot(), "{profile:?} nebula {nebula}: tick {tick} after the load");
            }
            assert_eq!(loaded.weapons.attack_of(shooter), (!nebula).then_some(enemy), "{profile:?} nebula {nebula}: loaded");
        }
    }
}
