//! Roots' build boost (`Specials::build_boost`): a producer whose speed boost has a negative `speedModifier`
//! builds faster by its magnitude while it is on; every other game builds in the item's own time. Content is
//! invented.

use std::sync::Arc;

use sta_content::stock_special::StockSpecial;
use sta_content::{A2Effect, A2SpecialDef, A2Target, ContentDb, DefRef, Hardpoint, MapDef, MoveStats, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Command, CommandKind, Order, Target};
use crate::event::SimEvent;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const OWNER: PlayerId = PlayerId(0);

fn boost(factor: f64) -> WeaponDef {
    let mut w = WeaponDef::new("boost", "speed_boost", WeaponKind::Beam);
    w.initial_shot_delay_modifier = Some(Fixed::ZERO); // ready at once
    w.base.special = Some(true);
    w.range = Fixed::from_int(10);
    w.energy_cost = Fixed::ONE;
    w.refire = 4;
    w.a2_special = Some(A2SpecialDef {
        effect: A2Effect::Stock(StockSpecial::SpeedBoost { multiplier: Fixed::from_f64(factor) }),
        target: A2Target::Immediate,
        duration: 0,
        flight: 1,
        max_targets: 1,
        hit_condition: 0,
        projectile: false,
    });
    w
}

fn armed(mut u: UnitDef) -> UnitDef {
    u.hardpoints = vec![Hardpoint { weapon: DefRef::new("boost"), node: "hp01".into(), arc: None }];
    u.hull = Fixed::from_int(500);
    u.crew = Fixed::from_int(40);
    u.special_energy_max = Fixed::from_int(500);
    u
}

fn content(profile: Profile, factor: f64) -> Arc<ContentDb> {
    let mut yard = armed(UnitDef::new("yard", "shipyard"));
    yard.build.list = vec![DefRef::new("frigate")];
    let mut rig = armed(UnitDef::new("rig", "constructionrig"));
    rig.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    rig.build.list = vec![DefRef::new("outpost")];
    let mut frigate = UnitDef::new("frigate", "craft");
    frigate.hull = Fixed::from_int(100);
    frigate.build.ticks = 300;
    let mut outpost = UnitDef::new("outpost", "starbase");
    outpost.hull = Fixed::from_int(100);
    outpost.build.ticks = 300;
    Arc::new(
        ContentDb::builder().profile(profile).features(profile.features())
            .unit(yard).unit(rig).unit(frigate).unit(outpost).weapon(boost(factor))
            .build().unwrap(),
    )
}

fn game(db: &Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 7,
        map: Arc::new(MapDef::empty()),
        content: Arc::clone(db),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    })
}

fn order(kind: Order) -> Command {
    Command { player: OWNER, seq: 0, kind: CommandKind::Order(kind) }
}

fn switch_on(producer: EntityId) -> Command {
    order(Order::Special { units: vec![producer], slot: 0, target: Target::None })
}

/// Ticks until `builder` reports a finished build, at most `limit`.
fn built_after(sim: &mut Sim, builder: EntityId, limit: u64) -> Option<u64> {
    (1..=limit).find(|_| sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Built { builder: b, .. } if *b == builder)))
}

fn yard_build(profile: Profile, factor: f64, boosted: bool) -> u64 {
    let db = content(profile, factor);
    let mut sim = game(&db);
    let yard = sim.spawn_def(db.key("yard").unwrap(), OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    if boosted {
        sim.step(&[switch_on(yard)]);
    }
    sim.step(&[order(Order::Build { builder: yard, what: db.key("frigate").unwrap(), at: None })]);
    built_after(&mut sim, yard, 400).expect("the yard finished the frigate")
}

#[test]
fn a_roots_yard_with_a_negative_speed_boost_on_builds_faster_by_its_magnitude() {
    let plain = yard_build(Profile::Fo4, -1.25, false);
    let boosted = yard_build(Profile::Fo4, -1.25, true);
    assert!((299..=301).contains(&plain), "plain {plain}");
    assert!((239..=241).contains(&boosted), "boosted {boosted}: 300 ticks at 1.25 per tick");
    assert!((149..=151).contains(&yard_build(Profile::Fo4, -2.0, true)));
}

#[test]
fn other_games_and_a_positive_factor_build_in_the_items_own_time() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4] {
        let built = yard_build(profile, -1.25, true);
        assert!((299..=301).contains(&built), "{profile:?}: {built}");
    }
    let built = yard_build(Profile::Fo4, 3.0, true);
    assert!((299..=301).contains(&built), "a speed factor: {built}");
}

/// The speed boost has no station test in the Armada II family: a yard switches it on.
#[test]
fn a_station_switches_its_speed_boost_on_in_the_armada_two_family() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let db = content(profile, -1.25);
        let mut sim = game(&db);
        let yard = sim.spawn_def(db.key("yard").unwrap(), OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.step(&[switch_on(yard)]);
        sim.step(&[]);
        assert_eq!(sim.specials.a2.toggles_of(yard), 1, "{profile:?}");
    }
}

/// A rig that carries the boost welds its station faster in Roots; the negative factor does not touch its speed.
#[test]
fn a_roots_rig_with_the_boost_on_welds_faster() {
    let weld = |profile: Profile| {
        let db = content(profile, -1.25);
        let mut sim = game(&db);
        let rig = sim.spawn_def(db.key("rig").unwrap(), OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
        sim.step(&[switch_on(rig)]);
        let at = Vec3 { x: Fixed::from_int(400), ..Vec3::ZERO };
        sim.step(&[order(Order::Build { builder: rig, what: db.key("outpost").unwrap(), at: Some(at) })]);
        let started = (1..=2000u64).find(|_| {
            sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::BuildStarted { builder, .. } if *builder == rig))
        });
        assert!(started.is_some(), "{profile:?}: the rig reached its site");
        built_after(&mut sim, rig, 400).expect("the station was finished")
    };
    let roots = weld(Profile::Fo4);
    assert!((239..=241).contains(&roots), "Roots {roots}");
    let evolution = weld(Profile::FleetOps4);
    assert!((299..=301).contains(&evolution), "Evolution {evolution}");
}

#[test]
fn boosted_steps_add_the_factor_over_a_run_of_ticks() {
    let factor = Some(Fixed::from_f64(1.25));
    let sum: u64 = (100..300).map(|tick| super::build_steps(factor, tick)).sum();
    assert_eq!(sum, 250);
    assert_eq!(super::build_steps(None, 7), 1);
    let sum: u64 = (5..8).map(|tick| super::build_steps(factor, tick)).sum();
    assert!((3..=4).contains(&sum), "{sum}");
}
