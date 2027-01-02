//! SIM-30: colonization and planet population, against authored definitions.

use std::sync::Arc;

use sta_content::{ColonizePodDef, ContentDb, CrewRules, DefRef, Hardpoint, MapDef, MoveStats, PlanetRole, PopulationRules, Rules, UnitDef, WeaponDef, WeaponKind};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::world::NEUTRAL;
use crate::{Sim, SimEvent, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn at(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn planet(odf: &str, level: u8, civ: f64, colonizable: bool, crew_gain: i32) -> UnitDef {
    let mut p = UnitDef::new(odf, "planet");
    p.planet_role = Some(PlanetRole::Producer);
    p.planet_colonizable = colonizable;
    p.planet_max_population = level;
    p.planet_civilian_population_modifier = Fixed::from_f64(civ);
    p.planet_crew_gain = crew_gain;
    p.hull = n(10_000);
    p.radius = n(100);
    p
}

fn ship(odf: &str, weapon: &str) -> UnitDef {
    let mut s = UnitDef::new(odf, "colony");
    s.race = "fx".into();
    s.movement = MoveStats::from_f32(140.0, 1.0, 1.0, 1.0, 0.2);
    s.hull = n(250);
    s.radius = n(10);
    s.hardpoints = vec![Hardpoint { weapon: DefRef::new(weapon), node: "hp01".into(), arc: None }];
    s
}

fn content(with_rules: bool) -> Arc<ContentDb> {
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(fake.profile()).features(fake.features().clone());
    for w in fake.weapons().cloned() {
        b = b.weapon(w);
    }
    for u in fake.units().cloned() {
        b = b.unit(u);
    }
    let mut pod = WeaponDef::new("fx_pod", "colonizerpod", WeaponKind::Projectile);
    pod.refire = 150;
    pod.colonize = Some(ColonizePodDef { party_size: n(100), orbit_range: n(150) });
    let mut beam = WeaponDef::new("fx_colbeam", "colonybm", WeaponKind::Beam);
    beam.refire = 150;
    let mut base = UnitDef::new("fx_starbase", "starbase");
    base.race = "fx".into();
    base.hull = n(500);
    // A second race the crew rules give no accumulation rate (a seat can be re-raced to it).
    let mut other = UnitDef::new("fx_zz_base", "starbase");
    other.race = "zz".into();
    other.hull = n(500);
    let mut rules = Rules::default();
    if with_rules {
        rules = rules
            .with_population(PopulationRules { levels: [n(1000), n(2000), n(3000), n(5000)], civilian_rate_modifier: Fixed::from_f64(0.2) })
            .with_crew(CrewRules { starting_capacity: Some(250), max_crew: None, clamps_stock: false, races: vec![("fx".into(), n(4))] });
    }
    let db = b
        .weapon(pod)
        .weapon(beam)
        .unit(planet("fx_pl_d", 0, 1.0, false, 0))
        .unit(planet("fx_pl_h", 1, 1.0, true, 1000))
        .unit(planet("fx_pl_k", 2, 0.5, true, 2000))
        .unit(planet("fx_pl_m", 4, 1.5, true, 5000))
        .unit(ship("fx_colony", "fx_pod"))
        .unit(ship("fx_borg_colony", "fx_colbeam"))
        .unit(base)
        .unit(other)
        .build()
        .unwrap();
    Arc::new(db.with_rules(rules))
}

fn game(db: Arc<ContentDb>) -> Sim {
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(MapDef::empty()),
        content: db,
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    sim.economy.set_personnel(PlayerId(0), Some(n(750)), None);
    sim.economy.set_personnel(PlayerId(1), Some(n(750)), None);
    sim
}

fn bench(sim: &mut Sim, kind: CommandKind) -> bool {
    run_cmd(sim, PlayerId::BENCH, kind)
}

fn run_cmd(sim: &mut Sim, player: PlayerId, kind: CommandKind) -> bool {
    let out = sim.step(&[Command { player, seq: 0, kind }]);
    !out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
}

fn spawn(sim: &mut Sim, odf: &str, owner: PlayerId, pos: Vec3) -> EntityId {
    let key = sim.content().unwrap().key(odf).unwrap();
    assert!(bench(sim, CommandKind::Edit(Edit::Spawn { odf: key, player: owner, pos, heading: (Fixed::ZERO, Fixed::ONE) })));
    sim.units.iter().map(|u| u.id).max().unwrap()
}

fn run(sim: &mut Sim, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

fn colonize(sim: &mut Sim, player: u8, ship: EntityId, planet: EntityId) -> bool {
    run_cmd(sim, PlayerId(player), CommandKind::Order(Order::Colonize { units: vec![ship], planet }))
}

fn set_pop(sim: &mut Sim, planet: EntityId, people: i32) {
    assert!(run_cmd(sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlanetPopulation(planet, n(people)))));
}

fn pop(sim: &Sim, planet: EntityId) -> Fixed {
    sim.planet_population(planet).unwrap()
}

fn owner(sim: &Sim, id: EntityId) -> PlayerId {
    sim.unit(id).unwrap().owner
}

/// The colonizing beam runs in the whole Armada II family: the Fleet Operations engines keep the stock colony
/// routines (before: stock Armada II only).
#[test]
fn borg_beam_cleanses_then_transfers_pop_and_keeps_the_ship() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        borg_beam_run(profile);
    }
}

/// [`content`] with a beam colony ship that cleanses, holds 50 special energy and has a crew of `crew`.
fn beam_content(profile: sta_content::Profile, crew: i32) -> Arc<ContentDb> {
    use sta_content::def::ColonizeBeamDef;

    let fixture = content(true);
    let mut builder = ContentDb::builder().profile(profile);
    for mut weapon in fixture.weapons().cloned() {
        if weapon.odf == "fx_colbeam" {
            weapon.colonize_beam = Some(ColonizeBeamDef { amount: 1000, transfer_ticks: 15, duration: 20, energy_cost: n(10) });
        }
        builder = builder.weapon(weapon);
    }
    let mut ion = WeaponDef::new("fx_ion", "phaser", WeaponKind::Beam);
    ion.range = n(600);
    ion.damage = n(3000);
    ion.refire = 20;
    ion.duration = 3;
    builder = builder.weapon(ion);
    for mut unit in fixture.units().cloned() {
        if unit.odf == "fx_borg_colony" {
            unit.cleansing_weapon = Some("fx_ion".into());
            unit.special_energy_max = n(50);
            unit.crew = n(crew);
            unit.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_ion"), node: "hp02".into(), arc: None });
        }
        builder = builder.unit(unit);
    }
    Arc::new(builder.build().unwrap().with_rules(fixture.rules().clone()))
}

fn borg_beam_run(profile: sta_content::Profile) {
    let db = beam_content(profile, 0);
    let mut sim = game(Arc::clone(&db));
    let borg = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2000));
    let planet = spawn(&mut sim, "fx_pl_h", PlayerId(1), at(2000, 2200));
    set_pop(&mut sim, planet, 200);
    assert!(colonize(&mut sim, 0, borg, planet), "{profile:?}");
    run(&mut sim, 20);
    assert_eq!(owner(&sim, planet), NEUTRAL, "{profile:?}");
    for _ in 0..100 {
        run(&mut sim, 1);
        if pop(&sim, planet) > Fixed::ZERO { break; }
    }
    assert!((Fixed::ONE..n(1000)).contains(&pop(&sim, planet)));
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(sim.digest(), restored.digest());
    run(&mut sim, 40);
    run(&mut restored, 40);
    assert_eq!(sim.digest(), restored.digest());
    assert_eq!(owner(&sim, planet), PlayerId(0));
    assert_eq!(pop(&sim, planet), n(1000));
    assert!(sim.unit(borg).is_some());
}

/// A beam colony ship starts only with its crew above `crewRedStatus` (0.25 without the key) and full special energy,
/// and the vote of a right click asks the same.
#[test]
fn a_beam_ship_needs_its_crew_and_full_energy_to_start() {
    let mut sim = game(beam_content(sta_content::Profile::Sta2Classic, 100));
    let ship = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2000));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(2000, 2200));
    let db = sim.content().cloned().unwrap();
    let may = |sim: &Sim| crate::context::may_colonize(&db, &sim.view(), ship, planet);
    let crew = |sim: &mut Sim, now: i32| sim.units.get_mut(ship).unwrap().crew = Some([n(now), n(100)]);
    crew(&mut sim, 25);
    assert!(!may(&sim));
    assert!(!colonize(&mut sim, 0, ship, planet), "at the red share, not above it");
    crew(&mut sim, 60);
    let def = db.unit(sim.unit(ship).unwrap().def).unwrap();
    sim.specials.pay_energy(ship, def, n(20));
    assert!(!may(&sim));
    assert!(!colonize(&mut sim, 0, ship, planet), "energy short");
    sim.specials.pay_energy(ship, def, n(-20));
    assert!(may(&sim));
    assert!(colonize(&mut sim, 0, ship, planet));
}

/// At the end the crew above the red share goes down to the planet, rounded up, and the ship stays.
#[test]
fn a_beam_ship_leaves_its_crew_above_the_red_share_on_the_planet() {
    let mut sim = game(beam_content(sta_content::Profile::Sta2Classic, 100));
    let ship = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2000));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(2000, 2200));
    sim.units.get_mut(ship).unwrap().crew = Some([Fixed::from_f64(60.5), n(100)]);
    assert!(colonize(&mut sim, 0, ship, planet));
    for _ in 0..600 {
        if owner(&sim, planet) == PlayerId(0) { break; }
        run(&mut sim, 1);
    }
    assert_eq!(owner(&sim, planet), PlayerId(0));
    assert_eq!(sim.unit(planet).unwrap().crew, Some([n(36), n(1000)]));
    assert_eq!(sim.unit(ship).unwrap().crew, Some([Fixed::from_f64(24.5), n(100)]));
}

/// Beam ships of one player work on one planet together; another player's is kept out.
#[test]
fn beam_ships_of_one_player_share_a_planet() {
    let mut sim = game(beam_content(sta_content::Profile::Sta2Classic, 0));
    let a = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2000));
    let b = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2400));
    let theirs = spawn(&mut sim, "fx_borg_colony", PlayerId(1), at(2200, 2200));
    let planet = spawn(&mut sim, "fx_pl_m", NEUTRAL, at(2000, 2200));
    assert!(colonize(&mut sim, 0, a, planet));
    assert!(colonize(&mut sim, 0, b, planet), "beside the first");
    assert!(!colonize(&mut sim, 1, theirs, planet), "another player's ship");
    run(&mut sim, 2);
    assert!([a, b].iter().all(|&s| sim.colonies().process(s).is_some_and(|p| p.active)));
    let db = sim.content().cloned();
    assert_eq!(Sim::from_snapshot(&sim.snapshot(), db).unwrap().digest(), sim.digest());
    // The first ship stops: the second goes on and is the colonizer.
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![a] })));
    run(&mut sim, 1);
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, Some(b));
    for _ in 0..600 {
        if owner(&sim, planet) == PlayerId(0) { break; }
        run(&mut sim, 1);
    }
    assert_eq!(owner(&sim, planet), PlayerId(0));
}

/// The first of two beam ships finishes: the planet is the player's and the other ship goes on.
#[test]
fn the_second_beam_ship_goes_on_when_the_first_is_done() {
    let mut sim = game(beam_content(sta_content::Profile::Sta2Classic, 0));
    let a = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2000));
    let b = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2400));
    let planet = spawn(&mut sim, "fx_pl_m", NEUTRAL, at(2000, 2200));
    assert!(colonize(&mut sim, 0, a, planet));
    assert!(colonize(&mut sim, 0, b, planet));
    run(&mut sim, 2);
    sim.colonies.ships.get_mut(&a).unwrap().colonists_left = Fixed::ZERO;
    sim.colonies.beams.remove(&a);
    run(&mut sim, 1);
    assert!(sim.colonies().process(a).is_none(), "done");
    assert_eq!(owner(&sim, planet), PlayerId(0));
    let row = sim.colonies().row(planet).expect("the row stays");
    assert_ne!(row.colonizer, Some(a));
    let people = row.population;
    run(&mut sim, 3);
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, Some(b));
    assert!(pop(&sim, planet) > people, "the second still lands people");
}

/// Two beam ships stop: each takes back what it landed, but none goes below what the planet held when it was ordered.
#[test]
fn two_stopping_beam_ships_each_keep_what_they_found() {
    let mut sim = game(beam_content(sta_content::Profile::Sta2Classic, 0));
    let a = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2000));
    let b = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(2000, 2400));
    let planet = spawn(&mut sim, "fx_pl_m", NEUTRAL, at(2000, 2200));
    assert!(colonize(&mut sim, 0, a, planet));
    run(&mut sim, 5);
    let found = pop(&sim, planet);
    assert!(found > Fixed::ZERO);
    assert!(colonize(&mut sim, 0, b, planet));
    run(&mut sim, 5);
    assert!(pop(&sim, planet) > found);
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![a, b] })));
    assert_eq!(sim.colonies().row(planet).map(|row| (row.population, row.colonizer)), Some((found, None)));
}

fn close(a: Fixed, b: f64, tolerance: f64) {
    let got = a.to_bits() as f64 / (1u64 << 32) as f64;
    assert!((got - b).abs() <= tolerance, "{got} vs {b}");
}

// ---- the small rules ----

#[test]
fn the_range_counts_the_planet_radius_twice() {
    // 150 + 2 x 100 + 10 - 15 = 345
    assert!(in_colonize_range(n(345), n(150), n(100), n(10)));
    assert!(!in_colonize_range(n(346), n(150), n(100), n(10)));
    let p = approach_point(at(0, 0), at(1000, 0), (Fixed::ONE, Fixed::ZERO), n(100), n(10), n(150));
    // 2 x 100 + 10 + 150 - 100 = 260 from the planet centre, toward the ship.
    assert_eq!((p.x, p.z), (n(260), Fixed::ZERO));
}

#[test]
fn payload_growth_crew_and_cancel_numbers() {
    assert_eq!(pod_payload(n(1000), n(100)), n(100));
    assert_eq!(pod_payload(n(40), n(100)), n(40));
    // (4 x 1000 / 5000 + 1) x 4 x 1.5 x 0.2 x 0.2 = 0.432 per second
    close(growth_per_second(n(1000), n(5000), n(4), Fixed::from_f64(1.5), Fixed::from_f64(0.2)), 0.432, 1e-6);
    close(growth_per_second(n(5000), n(5000), n(4), Fixed::from_f64(1.5), Fixed::from_f64(0.2)), 1.2, 1e-6);
    assert_eq!(growth_per_second(n(500), Fixed::ZERO, n(4), Fixed::ONE, Fixed::ONE), Fixed::ZERO);
    // 1000 / 5000 x 4 x 4 = 3.2 crew per second; 5000 people give 16.
    close(crew_per_second(n(1000), n(5000), n(4)), 3.2, 1e-6);
    close(crew_per_second(n(5000), n(5000), n(4)), 16.0, 1e-6);
    assert_eq!(cancelled_population(n(300), n(700), n(400)), n(300));
    assert_eq!(cancelled_population(n(0), n(700), n(300)), n(400));
}

// ---- the order ----

#[test]
fn a_full_run_takes_ten_pods_over_forty_five_seconds_and_consumes_the_ship() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    // The first pod left on the tick of the order; 4 pods later 400 people.
    assert_eq!(pop(&sim, planet), n(100));
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, Some(s));
    run(&mut sim, 150 * 3);
    assert_eq!(pop(&sim, planet), n(400));
    run(&mut sim, 150 * 6 - 1);
    assert_eq!(pop(&sim, planet), n(900));
    assert!(sim.unit(s).is_some());
    assert_eq!(owner(&sim, planet), NEUTRAL, "unowned until the last pod");
    run(&mut sim, 1);
    assert_eq!(pop(&sim, planet), n(1000));
    assert_eq!(owner(&sim, planet), PlayerId(0));
    assert!(sim.unit(s).is_none(), "consumed");
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, None);
    assert!(sim.colonies().process(s).is_none());
    // The view shows it.
    let view = sim.step(&[]).view;
    let c = view.colonies.iter().find(|c| c.id == planet).unwrap();
    assert_eq!((c.population, c.max_population, c.colonizer), (n(1000), n(1000), None));
}

#[test]
fn a_ship_out_of_range_travels_there_first() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(3000, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    assert!(sim.colonies().row(planet).is_none(), "not a colonizer yet");
    run(&mut sim, 30 * 10);
    assert!(sim.unit(s).unwrap().pos.x < n(3000));
    // A colony ship aims itself: move-goal displacement leaves its approach alone.
    assert!(!sim.on_plain_move(sim.unit(s).unwrap()));
    run(&mut sim, 30 * 60);
    assert!(sim.colonies().row(planet).is_some());
    run(&mut sim, 30 * 50);
    assert_eq!(owner(&sim, planet), PlayerId(0));
    assert_eq!(pop(&sim, planet), n(1000));
    assert!(sim.unit(s).is_none());
}

#[test]
fn colonize_is_rejected_for_the_wrong_ship_planet_or_owner() {
    let mut sim = game(content(true));
    let sparse = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let dead = spawn(&mut sim, "fx_pl_d", NEUTRAL, at(2000, 0));
    let theirs = spawn(&mut sim, "fx_pl_k", PlayerId(1), at(-2000, 0));
    let mine = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 100));
    let other = spawn(&mut sim, "fx_colony", PlayerId(1), at(300, -100));
    let borg = spawn(&mut sim, "fx_borg_colony", PlayerId(0), at(300, 200));
    let cruiser = spawn(&mut sim, "fx_cruiser", PlayerId(0), at(300, 300));
    assert!(!colonize(&mut sim, 0, mine, dead), "not colonizable");
    assert!(!colonize(&mut sim, 0, mine, theirs), "owned by another player");
    assert!(!colonize(&mut sim, 0, other, sparse), "another player's ship");
    assert!(!colonize(&mut sim, 0, borg, sparse), "Borg beam ships are not implemented");
    assert!(!colonize(&mut sim, 0, cruiser, sparse), "not a colony ship");
    assert!(!colonize(&mut sim, 0, mine, mine), "not a planet");
    assert!(!run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Colonize { units: vec![mine], planet: EntityId(9999) })));
    assert!(colonize(&mut sim, 0, mine, sparse));
    assert!(!colonize(&mut sim, 1, other, sparse), "the planet is already being colonized");
    assert!(sim.colonies().process(other).is_none());
    // Without the population rules nothing colonizes.
    let mut off = game(content(false));
    let p = spawn(&mut off, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut off, "fx_colony", PlayerId(0), at(300, 0));
    assert!(!colonize(&mut off, 0, s, p));
}

#[test]
fn a_ship_may_colonize_its_own_planet_but_a_script_needs_the_special_forces_flag() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_k", PlayerId(0), at(0, 0));
    set_pop(&mut sim, planet, 500);
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    let script = |sim: &mut Sim| run_cmd(sim, PlayerId::SCRIPT, CommandKind::Order(Order::Colonize { units: vec![s], planet }));
    assert!(!script(&mut sim), "no special-forces flag");
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::SpecialForces(s, true))));
    assert!(script(&mut sim));
    run(&mut sim, 150 * 5);
    // Light cap 2000: 500 + 6 pods of 100 so far.
    close(pop(&sim, planet), 1100.0, 2.0);
    assert_eq!(owner(&sim, planet), PlayerId(0));
}

#[test]
fn a_second_ship_in_range_is_stopped_by_the_first() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let a = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 100));
    let b = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, -100));
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Colonize { units: vec![a, b], planet })));
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, Some(a));
    assert!(sim.colonies().process(b).is_none());
    assert!(sim.unit(b).is_some());
}

// ---- interrupts ----

#[test]
fn stop_takes_back_the_colonists_launched_but_not_below_the_start() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    set_pop(&mut sim, planet, 300);
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 150 * 3);
    assert_eq!(pop(&sim, planet), n(700));
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![s] })));
    assert_eq!(pop(&sim, planet), n(300));
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, None);
    assert!(sim.colonies().process(s).is_none());
    assert!(sim.unit(s).is_some());
    run(&mut sim, 150 * 3);
    assert_eq!(pop(&sim, planet), n(300), "no more pods");
    assert_eq!(owner(&sim, planet), NEUTRAL);
}

#[test]
fn stop_with_a_low_start_keeps_what_the_pods_cannot_explain() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 150 * 2);
    // A script adds 250 people while the pods run: 300 + 250 - 300 launched.
    set_pop(&mut sim, planet, 550);
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![s] })));
    assert_eq!(pop(&sim, planet), n(250));
}

#[test]
fn another_order_leaves_the_landed_colonists_and_frees_the_planet() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 150 * 3);
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Move { units: vec![s], to: at(2000, 2000), queue: false, mode: None })));
    assert_eq!(pop(&sim, planet), n(400));
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, None);
    assert!(sim.colonies().process(s).is_none());
    // A queued move does not replace the colonization.
    let t = spawn(&mut sim, "fx_colony", PlayerId(1), at(-300, 0));
    assert!(colonize(&mut sim, 1, t, planet));
    assert!(run_cmd(&mut sim, PlayerId(1), CommandKind::Order(Order::Move { units: vec![t], to: at(-2000, 0), queue: true, mode: None })));
    assert!(sim.colonies().process(t).is_some());
}

/// [`content`] with a colony ship that is recycled where it stands, over many ticks.
fn recycling_content() -> Arc<ContentDb> {
    let base = content(true);
    let mut b = ContentDb::builder().profile(base.profile()).features(base.features().clone());
    for w in base.weapons().cloned() {
        b = b.weapon(w);
    }
    for mut u in base.units().cloned() {
        if u.odf == "fx_colony" {
            u.repair.recycles_in_place = Some(true);
            u.build.ticks = 3000;
        }
        b = b.unit(u);
    }
    Arc::new(b.build().unwrap().with_rules(base.rules().clone()))
}

/// An order to be recycled replaces the colonising like any other order: the landed colonists stay and the planet is
/// free. Before: the ship went on sending pods while it was taken apart.
#[test]
fn a_decommission_ends_the_colonising() {
    let mut sim = game(recycling_content());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 150 * 3);
    assert!(sim.colonies().process(s).is_some());
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Decommission { units: vec![s], yard: None })));
    assert!(sim.recycles.job_of(s).is_some(), "it is being recycled");
    assert!(sim.colonies().process(s).is_none());
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, None);
    assert_eq!(pop(&sim, planet), n(400));
}

#[test]
fn a_dying_ship_clears_the_colonizer_without_rolling_back() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 150 * 2);
    assert!(bench(&mut sim, CommandKind::Edit(Edit::Kill(s))));
    assert_eq!(pop(&sim, planet), n(300));
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, None);
    assert!(sim.colonies().process(s).is_none());
    assert_eq!(owner(&sim, planet), NEUTRAL);
    // Another ship may now finish it.
    let t = spawn(&mut sim, "fx_colony", PlayerId(1), at(-300, 0));
    assert!(colonize(&mut sim, 1, t, planet));
    run(&mut sim, 150 * 8);
    assert_eq!((owner(&sim, planet), pop(&sim, planet)), (PlayerId(1), n(1000)));
}

// ---- growth, crew, neutralisation ----

#[test]
fn a_heavy_planet_grows_by_the_law() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    set_pop(&mut sim, planet, 1000);
    let start = pop(&sim, planet);
    run(&mut sim, 30 * 60);
    // dP/dt = (4P/5000 + 1) x 4 x 1.5 x 0.2 x 0.2 = 0.24 + 0.000192 P, per tick (1/30 s) Euler.
    let mut p = 1000.0f64;
    for _ in 0..30 * 60 + 1 {
        p += (4.0 * p / 5000.0 + 1.0) * 4.0 * 1.5 * 0.2 * 0.2 / 30.0;
    }
    close(pop(&sim, planet), p, 0.01);
    assert!(pop(&sim, planet) > start);
}

#[test]
fn growth_stops_at_the_cap_and_cuts_a_script_value_above_it() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    set_pop(&mut sim, planet, 4999);
    run(&mut sim, 30 * 10);
    assert_eq!(pop(&sim, planet), n(5000));
    set_pop(&mut sim, planet, 9000);
    assert_eq!(pop(&sim, planet), n(5000), "cut on the tick");
    let k = spawn(&mut sim, "fx_pl_k", PlayerId(0), at(5000, 0));
    set_pop(&mut sim, k, 3000);
    assert_eq!(pop(&sim, k), n(2000));
    let d = spawn(&mut sim, "fx_pl_d", PlayerId(0), at(-5000, 0));
    set_pop(&mut sim, d, 800);
    run(&mut sim, 30);
    assert_eq!(pop(&sim, d), Fixed::ZERO, "a class that holds nobody");
}

#[test]
fn a_planet_below_the_sparse_level_or_without_an_owner_does_not_grow() {
    let mut sim = game(content(true));
    let low = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    let free = spawn(&mut sim, "fx_pl_m", NEUTRAL, at(4000, 0));
    set_pop(&mut sim, low, 999);
    set_pop(&mut sim, free, 3000);
    run(&mut sim, 30 * 30);
    assert_eq!(pop(&sim, low), n(999));
    assert_eq!(pop(&sim, free), n(3000));
}

#[test]
fn people_give_crew_at_the_heavy_proportion() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    set_pop(&mut sim, planet, 1000);
    let before = sim.economy.crew_of(PlayerId(0)).unwrap();
    run(&mut sim, 30 * 10);
    let gained = sim.economy.crew_of(PlayerId(0)).unwrap() - before;
    // 1000 / 5000 x 4 x 4 = 3.2 per second (the people grow by about 4 meanwhile).
    close(gained, 32.0, 0.3);
    assert_eq!(sim.economy.crew_of(PlayerId(1)).unwrap(), n(750), "another seat gains nothing");
    // A planet nobody owns feeds nobody.
    let free = spawn(&mut sim, "fx_pl_m", NEUTRAL, at(4000, 0));
    set_pop(&mut sim, free, 5000);
    let before = sim.economy.crew_of(PlayerId(1)).unwrap();
    run(&mut sim, 30 * 5);
    assert_eq!(sim.economy.crew_of(PlayerId(1)).unwrap(), before);
}

/// #659: a colony keeps its people when the planet changes hands, and growth and
/// crew income follow the owner and the owner's (possibly re-raced) seat race.
#[test]
fn a_colony_follows_its_new_owner_and_a_re_raced_seat() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    set_pop(&mut sim, planet, 2000);
    let (a0, b0) = (sim.economy.crew_of(PlayerId(0)).unwrap(), sim.economy.crew_of(PlayerId(1)).unwrap());
    run(&mut sim, 30 * 5);
    let (a1, b1) = (sim.economy.crew_of(PlayerId(0)).unwrap(), sim.economy.crew_of(PlayerId(1)).unwrap());
    assert!(a1 > a0 && b1 == b0, "the owner is paid");
    // The planet changes hands: the people stay, the income goes to the new owner.
    let people = pop(&sim, planet);
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::Team(planet, PlayerId(1)))));
    assert_eq!(owner(&sim, planet), PlayerId(1));
    assert!(pop(&sim, planet) >= people);
    run(&mut sim, 30 * 5);
    let (a2, b2) = (sim.economy.crew_of(PlayerId(0)).unwrap(), sim.economy.crew_of(PlayerId(1)).unwrap());
    assert!(b2 > b1, "the new owner is paid");
    assert!(a2 - a1 <= Fixed::ZERO || a2 == a1, "the old owner is not");
    // The new owner is re-raced to a race without an accumulation rate: no income, no growth.
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlayerRace(PlayerId(1), "zz".into()))));
    let (people, before) = (pop(&sim, planet), sim.economy.crew_of(PlayerId(1)).unwrap());
    run(&mut sim, 30 * 5);
    assert_eq!(sim.economy.crew_of(PlayerId(1)).unwrap(), before);
    assert_eq!(pop(&sim, planet), people);
}

#[test]
fn an_owned_planet_without_people_goes_neutral_and_keeps_its_row() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    let bare = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(4000, 0));
    run(&mut sim, 5);
    assert_eq!(owner(&sim, bare), PlayerId(0), "no row: population 0 but not neutralised");
    set_pop(&mut sim, planet, 0);
    run(&mut sim, 2);
    assert_eq!(owner(&sim, planet), NEUTRAL);
    assert_eq!(pop(&sim, planet), Fixed::ZERO);
    // A negative value is stored raw, then floored by the next tick.
    let other = spawn(&mut sim, "fx_pl_m", PlayerId(1), at(-4000, 0));
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlanetPopulation(other, n(-5)))));
    run(&mut sim, 2);
    assert_eq!((owner(&sim, other), pop(&sim, other)), (NEUTRAL, Fixed::ZERO));
}

#[test]
fn planet_population_edit_takes_producer_planets_from_scripts_and_the_bench_only() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    let cruiser = spawn(&mut sim, "fx_cruiser", PlayerId(0), at(900, 0));
    assert!(!run_cmd(&mut sim, PlayerId(0), CommandKind::Edit(Edit::PlanetPopulation(planet, n(10)))), "a player may not");
    assert!(!run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlanetPopulation(s, n(10)))));
    assert!(!run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlanetPopulation(cruiser, n(10)))));
    assert!(!run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlanetPopulation(EntityId(777), n(10)))));
    assert!(sim.colonies().row(planet).is_none());
    assert!(run_cmd(&mut sim, PlayerId::BENCH, CommandKind::Edit(Edit::PlanetPopulation(planet, n(1234)))));
    assert_eq!(pop(&sim, planet), n(1234));
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::PlanetPopulation(planet, Fixed::from_int(i32::MAX)))));
    assert_eq!(pop(&sim, planet), n(5000), "clamped to 1e9, then cut to the cap");
}

#[test]
fn weapon_damage_costs_people_and_spares_the_hull_of_a_planet_with_a_row() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(1), at(0, 0));
    let bare = spawn(&mut sim, "fx_pl_k", PlayerId(1), at(4000, 0));
    set_pop(&mut sim, planet, 1000);
    let hit = |target| SimEvent::Hit {
        target,
        by: EntityId(999),
        weapon: sta_core::ContentKey(0),
        facing: 0,
        shield: Fixed::ZERO,
        hull: n(200),
        at: Vec3::ZERO,
    };
    sim.events.push(hit(planet));
    sim.events.push(hit(bare));
    let killed = apply_hits(&mut sim, 0);
    assert!(killed.is_empty());
    close(pop(&sim, planet), 980.0, 0.05);
    assert_eq!(sim.unit(planet).unwrap().hull[0], n(10_000), "hull untouched");
    assert_eq!(sim.unit(bare).unwrap().hull[0], n(9_800), "a planet without a row takes hull damage as before");
}

/// Run the tick's hit pass over the events queued from `from`, as `Sim::step` does.
fn apply_hits(sim: &mut Sim, from: usize) -> Vec<(EntityId, Option<EntityId>)> {
    let db = sim.content().cloned().unwrap();
    let mut ctx = crate::combat::casualty::Ctx { upgrades: &Default::default(), subsystems: &mut sim.subsystems, rng: &mut sim.rng, switches: &sim.switches, colonies: &mut sim.colonies, holds: None };
    crate::combat::damage::apply(&mut sim.units, &db, &mut sim.events, from, &mut ctx, &mut sim.zero_shield_holds, sim.tick, &sim.specials, &[])
}

/// The review finding of this package: several hits in one tick each cost people
/// in full (the planet's hull used to cap the total), and the hull is never spent.
#[test]
fn many_hits_in_one_tick_each_cost_people_in_full_and_never_kill_the_planet() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(1), at(0, 0));
    set_pop(&mut sim, planet, 2000);
    // 100 hits of 200 = 20 000 damage, twice the planet's 10 000 hull.
    for _ in 0..100 {
        sim.events.push(SimEvent::Hit { target: planet, by: EntityId(999), weapon: sta_core::ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: n(200), at: Vec3::ZERO });
    }
    let killed = apply_hits(&mut sim, 0);
    assert!(killed.is_empty());
    close(pop(&sim, planet), 0.0, 0.05);
    assert_eq!(sim.unit(planet).unwrap().hull[0], n(10_000), "hull untouched");
    // 50 hits of 20 = 1 000 damage -> 100 people, not capped by anything.
    set_pop(&mut sim, planet, 2000);
    sim.events.clear();
    for _ in 0..50 {
        sim.events.push(SimEvent::Hit { target: planet, by: EntityId(999), weapon: sta_core::ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: n(20), at: Vec3::ZERO });
    }
    apply_hits(&mut sim, 0);
    close(pop(&sim, planet), 1900.0, 0.05);
    let hits = sim.events.iter().filter(|e| matches!(e, SimEvent::Hit { hull, .. } if *hull == Fixed::ZERO)).count();
    assert_eq!(hits, 50, "every hit reports what the hull took: nothing");
}

fn round_trips(sim: &Sim, db: &Arc<ContentDb>) {
    let copy = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(db))).unwrap();
    assert_eq!(copy.digest(), sim.digest());
    assert_eq!(copy.colonies(), sim.colonies());
}

/// Format review: a colonization stopped before anyone stays leaves no 0-people
/// row, so the planet takes hull damage as before; the snapshot round-trips at
/// every step.
#[test]
fn a_stopped_colonization_that_made_the_row_removes_it_and_the_hull_can_be_damaged() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    assert!(sim.colonies().process(s).unwrap().made_row);
    round_trips(&sim, &db);
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![s] })));
    assert!(sim.colonies().row(planet).is_none(), "the order's own 0-people row is gone");
    assert!(sim.colonies().is_empty());
    round_trips(&sim, &db);
    run(&mut sim, 40);
    round_trips(&sim, &db);
    sim.events.push(SimEvent::Hit { target: planet, by: EntityId(999), weapon: sta_core::ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: n(200), at: Vec3::ZERO });
    apply_hits(&mut sim, 0);
    assert_eq!(sim.unit(planet).unwrap().hull[0], n(9_800), "hull damage as without colonies");
}

/// A planet the map owns (no row) is not neutralised by a stopped colonization,
/// and a row that existed before the order stays.
#[test]
fn a_stopped_colonization_neither_neutralises_a_map_planet_nor_drops_an_older_row() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let owned = spawn(&mut sim, "fx_pl_h", PlayerId(0), at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, owned));
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![s] })));
    run(&mut sim, 5);
    assert_eq!(owner(&sim, owned), PlayerId(0));
    assert!(sim.colonies().row(owned).is_none());
    let old = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(4000, 0));
    set_pop(&mut sim, old, 0);
    let s2 = spawn(&mut sim, "fx_colony", PlayerId(0), at(4300, 0));
    assert!(colonize(&mut sim, 0, s2, old));
    assert!(!sim.colonies().process(s2).unwrap().made_row);
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![s2] })));
    assert!(sim.colonies().row(old).is_some(), "a script-set row stays");
    round_trips(&sim, &db);
}

/// A killed ship leaves the colonists that landed (a row with people), which the
/// damage rule then applies to.
#[test]
fn a_killed_colony_ship_keeps_the_landed_people() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 150);
    assert!(bench(&mut sim, CommandKind::Edit(Edit::Kill(s))));
    run(&mut sim, 5);
    assert_eq!(sim.colonies().row(planet).unwrap().colonizer, None);
    assert!(pop(&sim, planet) > Fixed::ZERO);
    round_trips(&sim, &db);
}

#[test]
fn the_exact_constants_equal_the_values_from_f64_gave() {
    assert_eq!(GROWTH_FACTOR, Fixed::from_f64(0.2));
    assert_eq!(HIT_PEOPLE_FRACTION, Fixed::from_f64(0.1));
}

// ---- persistence ----

#[test]
fn snapshot_round_trip_mid_colonization_continues_identically() {
    let db = content(true);
    let mut live = game(Arc::clone(&db));
    let planet = spawn(&mut live, "fx_pl_h", NEUTRAL, at(0, 0));
    let other = spawn(&mut live, "fx_pl_m", PlayerId(1), at(4000, 0));
    set_pop(&mut live, other, 2500);
    let s = spawn(&mut live, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut live, 0, s, planet));
    run(&mut live, 77 + 150 * 2);
    let mut copy = Sim::from_snapshot(&live.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(copy.digest(), live.digest());
    assert_eq!(copy.colonies(), live.colonies());
    for _ in 0..200 {
        live.step(&[]);
        copy.step(&[]);
        assert_eq!(copy.digest(), live.digest());
    }
    assert_eq!(pop(&copy, planet), pop(&live, planet));
    assert!(pop(&live, planet) > n(300));
    assert!(copy.snapshot() == live.snapshot());
}

fn stock_pod_content() -> Arc<ContentDb> {
    stock_pod_content_in(sta_content::Profile::Sta2Classic)
}

fn stock_pod_content_in(profile: sta_content::Profile) -> Arc<ContentDb> {
    stock_pod_content_with(profile, None)
}

fn stock_pod_content_with(profile: sta_content::Profile, ignore_shield: Option<bool>) -> Arc<ContentDb> {
    let fixture = content(true);
    let mut builder = ContentDb::builder().profile(profile);
    for mut weapon in fixture.weapons().cloned() {
        if weapon.odf == "fx_pod" {
            weapon.shot_speed = n(105);
            weapon.base.ignore_shield = ignore_shield;
        }
        builder = builder.weapon(weapon);
    }
    for mut unit in fixture.units().cloned() {
        if unit.odf == "fx_colony" {
            unit.crew = n(200);
        }
        builder = builder.unit(unit);
    }
    Arc::new(builder.build().unwrap().with_rules(fixture.rules().clone()))
}

#[test]
fn stock_pods_deliver_in_flight_and_the_ship_descends_after_ownership_changes() {
    let db = stock_pod_content();
    let mut sim = game(db.clone());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, ship, planet));
    assert_eq!(sim.colonies.process(ship).unwrap().colonists_left, n(900));
    assert!(!sim.flies_a_move(ship), "the colonize order aims it");
    assert_eq!(pop(&sim, planet), Fixed::ZERO, "the launched pod is still in space");
    run(&mut sim, 30);
    assert_eq!(pop(&sim, planet), Fixed::ZERO);

    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    for _ in 0..3000 {
        if owner(&sim, planet) == PlayerId(0) { break; }
        run(&mut sim, 1);
        run(&mut restored, 1);
        assert_eq!(sim.digest(), restored.digest());
    }
    assert_eq!(owner(&sim, planet), PlayerId(0));
    assert_eq!(sim.unit(planet).unwrap().crew, Some([n(200), n(1000)]));
    assert!(sim.colonies.flights.is_landing(ship));
    assert!(sim.unit(ship).is_some(), "ownership changes while the ship still has to reach the surface");
    assert_eq!(sim.snapshot(), restored.snapshot());

    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    for _ in 0..6000 {
        if sim.unit(ship).is_none() { break; }
        run(&mut sim, 1);
        run(&mut restored, 1);
        assert_eq!(sim.digest(), restored.digest());
    }
    assert!(sim.unit(ship).is_none(), "descent finishes");
    assert_eq!(pop(&sim, planet), n(1000));
    assert_eq!(restored.snapshot(), sim.snapshot());
}

#[test]
fn stock_pods_stop_rolls_back_only_the_people_who_already_landed() {
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_h", PlayerId(0), at(0, 0));
    set_pop(&mut sim, planet, 200);
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, ship, planet));
    for _ in 0..300 {
        if pop(&sim, planet) > n(200) && sim.colonies.process(ship).is_some_and(|p| p.colonists_left < n(900)) { break; }
        run(&mut sim, 1);
    }
    assert_eq!(pop(&sim, planet), n(300));
    assert!(sim.colonies.process(ship).unwrap().colonists_left < n(900));
    assert!(!sim.colonies.flights.is_empty());
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![ship] })));
    assert_eq!(pop(&sim, planet), n(200));
    assert!(sim.colonies.flights.is_empty());
    run(&mut sim, 300);
    assert_eq!(pop(&sim, planet), n(200));
}

#[test]
fn a_snapshot_with_a_dangling_colony_row_is_refused() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    set_pop(&mut sim, planet, 10);
    let mut bad = sim.colonies().to_rec();
    bad.planets[0].0 = EntityId(4000);
    let bytes = crate::snapshot::chain_with_colonies(&sim.snapshot(), &bad);
    assert!(Sim::from_snapshot(&bytes, Some(db)).is_err());
}

#[test]
fn two_runs_agree_and_colony_state_reaches_the_digest() {
    let run_once = || {
        let mut sim = game(content(true));
        let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
        let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
        assert!(colonize(&mut sim, 0, s, planet));
        run(&mut sim, 500);
        sim
    };
    let (a, b) = (run_once(), run_once());
    assert_eq!(a.digest(), b.digest());
    let mut c = run_once();
    let planet = *a.colonies().planets.keys().next().unwrap();
    set_pop(&mut c, planet, 1);
    assert_ne!(a.digest(), c.digest());
    // Same tick, same everything else: only the colony state differs.
    let mut d = a.clone();
    assert_eq!(a.digest(), d.digest());
    d.colonies.planets.get_mut(&planet).unwrap().population = n(1);
    assert_ne!(a.digest(), d.digest(), "colony state is in the full digest");
    // No colony state, no change to the digest of the same world.
    let plain = game(content(true));
    assert!(plain.colonies().is_empty());
}

#[test]
fn distances_across_the_whole_map_do_not_wrap() {
    // 60 000 units apart: the squared sum overflows a 32.32 product (review of #669).
    let d = flat(at(-30_000, 0), at(30_000, 0));
    close(d, 60_000.0, 0.01);
    let d = flat(at(-40_000, -40_000), at(40_000, 40_000));
    close(d, 113_137.08, 0.1);
    let p = approach_point(at(0, 0), at(60_000, 0), (Fixed::ONE, Fixed::ZERO), n(100), n(10), n(150));
    // 2 x 100 + 10 + 150 - 100 = 260 from the planet, on the line toward the ship.
    close(p.x, 260.0, 0.01);
    assert!(p.x > Fixed::ZERO && p.x < n(1000));
}

#[test]
fn a_colonizable_planet_with_no_population_cap_is_refused_and_the_ship_kept() {
    let mut data = content(true);
    let mut sim = game(Arc::clone(&data));
    let _ = &mut data;
    let dead = spawn(&mut sim, "fx_pl_d", NEUTRAL, at(500, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(!colonize(&mut sim, 0, s, dead));
    assert!(sim.units.get(s).is_some());
}

#[test]
fn a_snapshot_row_with_a_forged_population_is_refused() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    set_pop(&mut sim, planet, 10);
    let mut bad = sim.colonies().to_rec();
    bad.planets[0].1 = i64::MAX;
    let bytes = crate::snapshot::chain_with_colonies(&sim.snapshot(), &bad);
    assert!(Sim::from_snapshot(&bytes, Some(db)).is_err());
}

/// Format review 3: pods landed, then damage took the people to 0 before the order
/// ended. The row stays (people did leave the ship), so an owned planet is
/// neutralised by the existing rule instead of staying owned with no row.
#[test]
fn landed_pods_then_damage_to_zero_then_the_order_ends_keeps_the_row_and_neutralises() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", PlayerId(0), at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    assert!(sim.colonies().process(s).unwrap().made_row);
    run(&mut sim, 150);
    round_trips(&sim, &db);
    let from = sim.events.len();
    sim.events.push(SimEvent::Hit { target: planet, by: EntityId(999), weapon: sta_core::ContentKey(0), facing: 0, shield: Fixed::ZERO, hull: n(10_000), at: Vec3::ZERO });
    apply_hits(&mut sim, from);
    assert_eq!(pop(&sim, planet), Fixed::ZERO);
    round_trips(&sim, &db);
    assert!(run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Move { units: vec![s], to: at(900, 0), queue: false, mode: None })));
    assert!(sim.colonies().process(s).is_none());
    assert_eq!(sim.colonies().row(planet).map(|r| r.population), Some(Fixed::ZERO), "the row stays");
    round_trips(&sim, &db);
    run(&mut sim, 2);
    assert_eq!(owner(&sim, planet), NEUTRAL, "neutralised by the rule");
    assert!(sim.colonies().row(planet).is_some());
    round_trips(&sim, &db);
}

/// A completed order never removes the row it made, whatever the people count.
#[test]
fn a_completed_colonization_never_removes_its_row() {
    let mut c = Colonies::default();
    let (ship, planet) = (EntityId(2), EntityId(1));
    c.planets.insert(planet, PlanetRow { population: Fixed::ZERO, colonizer: Some(ship) });
    let proc = ShipProc { planet, active: true, colonists_left: Fixed::ZERO, colonists_at_start: n(1000), population_at_start: Fixed::ZERO, next_launch: 0, made_row: true };
    c.ships.insert(ship, proc);
    c.end_process_keeping(ship, false, true);
    assert!(c.row(planet).is_some());
    // Even with nothing launched (a zero payload), completion keeps it.
    let mut d = Colonies::default();
    d.planets.insert(planet, PlanetRow { population: Fixed::ZERO, colonizer: Some(ship) });
    d.ships.insert(ship, ShipProc { colonists_left: n(1000), ..proc });
    d.end_process_keeping(ship, false, true);
    assert!(d.row(planet).is_some());
    // The same state ended by a non-completing order with nobody landed removes it.
    let mut e = Colonies::default();
    e.planets.insert(planet, PlanetRow { population: Fixed::ZERO, colonizer: Some(ship) });
    e.ships.insert(ship, ShipProc { colonists_left: n(1000), ..proc });
    e.end_process(ship, false);
    assert!(e.row(planet).is_none());
}

/// Format review 2: despawning a planet without a row while a ship is on its way
/// ends the ship's order at once, so a snapshot of the same tick loads.
#[test]
fn despawning_a_row_less_planet_ends_the_orders_aimed_at_it() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", PlayerId(0), at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(3000, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    assert!(sim.colonies().row(planet).is_none());
    assert!(!sim.colonies().process(s).unwrap().active, "still on its way");
    assert!(sim.despawn(planet, None));
    assert!(sim.colonies().process(s).is_none(), "ended as on a stop");
    let copy = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).expect("the snapshot of the same tick loads");
    assert_eq!(copy.digest(), sim.digest());
    assert!(copy.colonies().process(s).is_none());
}

/// Format review 3: `made_row` goes with an active order only.
#[test]
fn a_snapshot_row_with_made_row_but_not_active_is_refused() {
    let db = content(true);
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(3000, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    let mut rec = sim.colonies().to_rec();
    assert!(!rec.ships[0].2 && !rec.ships[0].7);
    rec.ships[0].7 = true;
    let bytes = crate::snapshot::chain_with_colonies(&sim.snapshot(), &rec);
    assert!(Sim::from_snapshot(&bytes, Some(db)).is_err());
}

// ---- the orbit ----

#[test]
fn the_orbit_point_is_on_the_circle_ahead_clockwise_at_the_planet_height() {
    let planet = Vec3 { x: n(10), y: n(7), z: n(-20) };
    let ship = Vec3 { x: n(10) + n(500), y: n(99), z: n(-20) };
    let p = orbit_point(planet, ship, n(250), Fixed::ZERO).unwrap();
    // 30 degrees ahead of the ship's bearing, towards negative z for a ship on +x (clockwise seen from above):
    // cos 30 = 0.8660254, sin 30 = 0.5.
    close(p.x - planet.x, 250.0 * 0.866_025_403_784, 0.01);
    close(p.z - planet.z, -125.0, 0.01);
    assert_eq!(p.y, n(7));
    // On top of the centre there is no bearing.
    assert!(orbit_point(planet, planet, n(250), Fixed::ZERO).is_none());
    // A point nearer than tooCloseToTurn + margin is pushed out along the ship-to-point line:
    // the ship is 250 out on +x, the point 129.9 away, so it moves to 310 away.
    let near = orbit_point(planet, Vec3 { x: n(10) + n(250), y: n(0), z: n(-20) }, n(250), n(300)).unwrap();
    let (dx, dz) = (near.x - (planet.x + n(250)), near.z - planet.z);
    close(dx * dx + dz * dz, 310.0 * 310.0, 1.0);
}

#[test]
fn a_ship_launching_pods_circles_the_planet_clockwise_while_it_fires() {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, s, planet));
    run(&mut sim, 60);
    assert!(sim.colonies().process(s).is_some_and(|p| p.active), "launching");
    // Clockwise seen from above: the bearing's cross product with the step is negative (x * dz - z * dx < 0).
    let (mut turned, mut last) = (Fixed::ZERO, None::<Vec3>);
    for _ in 0..240 {
        sim.step(&[]);
        let u = sim.unit(s).expect("still colonizing");
        let r2 = u.pos.x * u.pos.x + u.pos.z * u.pos.z;
        // Orbit radius orbitRange + planet radius = 250; the path may differ from the circle but stays near it.
        assert!(r2 > n(150 * 150) && r2 < n(350 * 350), "radius squared {r2:?}");
        assert_eq!(u.pos.y, Fixed::ZERO, "planet height");
        if let Some(l) = last {
            turned = turned + (l.x * (u.pos.z - l.z) - l.z * (u.pos.x - l.x));
        }
        last = Some(u.pos);
    }
    assert!(turned < Fixed::ZERO, "clockwise, got {turned:?}");
}

/// A planet of player 1 with `people`, and player 0's warship within range of it.
fn siege(people: i32) -> (Sim, EntityId, EntityId) {
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(1), at(0, 0));
    set_pop(&mut sim, planet, people);
    let ship = spawn(&mut sim, "fx_frigate", PlayerId(0), at(0, -200));
    (sim, planet, ship)
}

fn order_attack(sim: &mut Sim, ship: EntityId, target: EntityId) -> bool {
    run_cmd(sim, PlayerId(0), CommandKind::Order(Order::Attack { units: vec![ship], target }))
}

/// Whether anything hits `target` in the next `ticks`.
fn hit_within(sim: &mut Sim, target: EntityId, ticks: u32) -> bool {
    (0..ticks).fold(false, |hit, _| {
        hit | sim.step(&[]).events.iter().any(|e| matches!(e, SimEvent::Hit { target: t, .. } if *t == target))
    })
}

/// Runs until the planet is neutral, then lets shots already under way land.
fn empty_out(sim: &mut Sim, planet: EntityId) {
    for _ in 0..20_000 {
        if owner(sim, planet) == NEUTRAL {
            run(sim, 300);
            return;
        }
        sim.step(&[]);
    }
    panic!("the planet kept its people: {:?}", sim.planet_population(planet));
}

#[test]
fn an_emptied_planet_is_neutral_to_everyone_and_no_longer_chosen() {
    let (mut sim, planet, _) = siege(20);
    empty_out(&mut sim, planet);
    assert_eq!((pop(&sim, planet), sim.perceived_owner(planet)), (Fixed::ZERO, Some(NEUTRAL)));
    assert!(!hit_within(&mut sim, planet, 600));
}

#[test]
fn an_attack_order_ends_when_the_planet_empties_and_a_new_one_does_not_fire() {
    let (mut sim, planet, ship) = siege(20);
    assert!(order_attack(&mut sim, ship, planet));
    empty_out(&mut sim, planet);
    assert_eq!(sim.weapons.attack_of(ship), None);
    assert!(!hit_within(&mut sim, planet, 600));

    let bytes = sim.snapshot();
    let mut loaded = Sim::from_snapshot(&bytes, sim.content().cloned()).unwrap();
    assert_eq!((loaded.digest(), owner(&loaded, planet), pop(&loaded, planet)), (sim.digest(), NEUTRAL, Fixed::ZERO));
    for _ in 0..90 {
        sim.step(&[]);
        loaded.step(&[]);
        assert_eq!(sim.digest(), loaded.digest());
    }

    assert!(order_attack(&mut sim, ship, planet));
    assert!(!hit_within(&mut sim, planet, 600));
    assert_eq!(sim.weapons.attack_of(ship), Some(planet));
}

#[test]
fn armada_two_family_scripts_can_set_a_producer_planets_garrison_and_race() {
    use sta_content::Profile;
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        a_script_crews_a_planet(profile);
    }
}

fn a_script_crews_a_planet(profile: sta_content::Profile) {
    let mut producer = planet("producer", 1, 1.0, true, 300);
    producer.maximum_crew = Some(n(300));
    let mut station = UnitDef::new("station", "research");
    station.race = "borg".into();
    station.hull = n(500);
    let db = Arc::new(ContentDb::builder().profile(profile)
        .features(profile.features())
        .unit(producer).unit(station).build().unwrap());
    let mut sim = game(Arc::clone(&db));
    let planet = spawn(&mut sim, "producer", NEUTRAL, at(0, 0));
    let station = spawn(&mut sim, "station", PlayerId(1), at(300, 0));
    for edit in [Edit::UnitCrew(planet, n(20)), Edit::DerelictAllowed(station, true)] {
        assert!(run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(edit)));
    }
    let race = run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::UnitRace(planet, "BORG".into())));
    assert_eq!(race, profile == sta_content::Profile::Sta2Classic, "{profile:?}: the race is not established elsewhere");

    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(restored.digest(), sim.digest());
    assert_eq!(restored.view().unit(planet).unwrap().crew, Some([n(20), n(300)]));
    assert_eq!(restored.attrs.race(planet), race.then_some("borg"));
    assert!(restored.switches(station).unwrap().derelict_ok);
    assert_eq!(restored.planet_population(planet), sim.planet_population(planet));

    assert!(run_cmd(&mut restored, PlayerId::SCRIPT, CommandKind::Edit(Edit::UnitCrew(planet, Fixed::ZERO))));
    assert!(restored.subsystems.get(planet).is_some_and(|row| row.derelict));
    let empty = Sim::from_snapshot(&restored.snapshot(), Some(Arc::clone(&db))).unwrap();
    assert_eq!(empty.digest(), restored.digest());

    // A save with a race that no script could have written is refused.
    restored.attrs.set_race(planet, "borg");
    assert_eq!(Sim::from_snapshot(&restored.snapshot(), Some(db)).is_ok(), race, "{profile:?}");
}

#[test]
fn a_script_gives_no_crew_to_a_planet_without_one_outside_the_armada_two_family() {
    for profile in [sta_content::Profile::Sta1Classic, sta_content::Profile::Native] {
        let mut producer = planet("producer", 1, 1.0, true, 300);
        producer.maximum_crew = Some(n(300));
        let db = Arc::new(ContentDb::builder().profile(profile).unit(producer).build().unwrap());
        let mut sim = game(db);
        let planet = spawn(&mut sim, "producer", NEUTRAL, at(0, 0));
        assert!(sim.unit(planet).unwrap().crew.is_none(), "{profile:?}");
        assert!(!run_cmd(&mut sim, PlayerId::SCRIPT, CommandKind::Edit(Edit::UnitCrew(planet, n(20)))), "{profile:?}");
    }
}

#[test]
fn a_script_colonists_write_changes_what_the_pods_take() {
    use crate::command::ColonyCounter;
    let mut sim = game(content(true));
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let s = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    let idle = spawn(&mut sim, "fx_colony", PlayerId(0), at(600, 0));
    let edit = |id, c, v| CommandKind::Edit(Edit::ColonyShip(id, c, n(v)));
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, edit(idle, ColonyCounter::Colonists, 5)), "a ship with no order keeps its own counter");
    assert!(colonize(&mut sim, 0, s, planet));
    let row = sim.step(&[]).view.mission_cargo.colony_ship(s).copied().unwrap();
    assert_eq!((row.planet, row.colonists, row.initial_colonists, row.initial_population), (planet, n(900), n(1000), Fixed::ZERO));
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, edit(s, ColonyCounter::Colonists, 50)));
    assert!(run_cmd(&mut sim, PlayerId::SCRIPT, edit(s, ColonyCounter::InitialPopulation, 30)));
    let row = sim.step(&[]).view.mission_cargo.colony_ship(s).copied().unwrap();
    assert_eq!((row.colonists, row.initial_population), (n(50), n(30)));
    run(&mut sim, 150);
    assert_eq!(pop(&sim, planet), n(150), "the next pod takes the 50 left");
    assert_eq!(owner(&sim, planet), PlayerId(0), "fewer than one colonist left: done");
}

/// The Fleet Operations engines keep the stock colonize routine, so their pods fly at the weapon's shot speed
/// too (before: they arrived at once outside stock Armada II).
#[test]
fn fleet_operations_pods_fly_at_the_shot_speed() {
    for profile in [sta_content::Profile::Fo3, sta_content::Profile::Fo4] {
        let db = stock_pod_content_in(profile);
        let colony = db.unit(db.key("fx_colony").unwrap()).unwrap();
        assert_eq!(super::pod_of(&db, colony).unwrap().speed, n(105), "{profile:?}");
        let mut sim = game(db.clone());
        let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
        let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
        assert!(colonize(&mut sim, 0, ship, planet), "{profile:?}");
        assert_eq!(pop(&sim, planet), Fixed::ZERO, "{profile:?}: the launched pod is still in space");
    }
}

/// Raised shields never keep a pod from landing, whatever its `ignoreShield` says.
#[test]
fn pods_land_through_raised_shields() {
    for ignores in [None, Some(false), Some(true)] {
        let mut sim = game(stock_pod_content_with(sta_content::Profile::Sta2Classic, ignores));
        let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
        let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
        sim.units.get_mut(planet).unwrap().shields = crate::world::Shields::full(n(500), false);
        assert!(colonize(&mut sim, 0, ship, planet));
        run(&mut sim, 300);
        assert!(pop(&sim, planet) > Fixed::ZERO, "ignoreShield {ignores:?}");
    }
}

/// The view carries every pod in flight, for its model.
#[test]
fn the_view_shows_the_pods_on_their_way() {
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(sim.view().appearance.colony_pods.is_empty());
    assert!(colonize(&mut sim, 0, ship, planet));
    run(&mut sim, 1);
    let first = sim.view().appearance.colony_pods.clone();
    assert_eq!(first.len(), 1);
    assert_eq!((first[0].ship, first[0].owner, first[0].toward, first[0].scale), (ship, PlayerId(0), at(0, 0), Fixed::ONE));
    let mut smallest = Fixed::ONE;
    while pop(&sim, planet) == Fixed::ZERO {
        run(&mut sim, 1);
        smallest = sim.view().appearance.colony_pods.first().map_or(smallest, |pod| pod.scale.min(smallest));
        assert!(sim.tick < 1000, "the pod lands");
    }
    assert!(smallest < Fixed::ONE / n(2), "it shrinks over the planet: {smallest:?}");
}

#[test]
fn a_derelict_takes_no_colonize_order_and_stops_colonizing() {
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, ship, planet));
    sim.units.get_mut(ship).unwrap().crew = Some([Fixed::ZERO, n(200)]);
    sim.subsystems.edit(ship, |r| r.derelict = true);
    run(&mut sim, 1);
    assert!(sim.colonies().process(ship).is_none());
    assert!(!crate::context::may_colonize(&stock_pod_content(), &sim.view(), ship, planet), "nor does a click");
    assert!(!colonize(&mut sim, 0, ship, planet));
}

#[test]
fn a_landing_ship_takes_no_order_and_the_others_do() {
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    let other = spawn(&mut sim, "fx_colony", PlayerId(0), at(3000, 0));
    assert!(colonize(&mut sim, 0, ship, planet));
    for _ in 0..3000 {
        if sim.colonies.is_landing(ship) { break; }
        run(&mut sim, 1);
    }
    assert!(sim.colonies.is_landing(ship));
    let db = stock_pod_content();
    assert!(!crate::context::may_colonize(&db, &sim.view(), ship, planet), "landing");
    assert!(crate::context::may_colonize(&db, &sim.view(), other, planet));
    let go = |units: Vec<EntityId>| CommandKind::Order(Order::Move { units, to: at(3000, 3000), queue: false, mode: None });
    assert!(!run_cmd(&mut sim, PlayerId(0), go(vec![ship])));
    assert!(!run_cmd(&mut sim, PlayerId(0), CommandKind::Order(Order::Stop { units: vec![ship] })));
    assert!(run_cmd(&mut sim, PlayerId(0), go(vec![ship, other])));
    assert!(sim.colonies.is_landing(ship));
    assert_eq!(sim.unit(other).unwrap().target, Some(at(3000, 3000)));
}

/// A planet's maximum crew follows its population: it rises with a higher band, and a lower one cuts the crew.
#[test]
fn a_planets_crew_limit_follows_its_population() {
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(0, 0));
    let bare = spawn(&mut sim, "fx_pl_m", PlayerId(0), at(4000, 0));
    set_pop(&mut sim, planet, 1999);
    set_pop(&mut sim, bare, 1999);
    sim.units.get_mut(planet).unwrap().crew = Some([n(900), n(1000)]);
    // 0.6 people a second.
    run(&mut sim, 90);
    assert_eq!(sim.unit(planet).unwrap().crew, Some([n(900), n(2000)]), "grown past 2000 people");
    set_pop(&mut sim, planet, 3500);
    assert_eq!(sim.unit(planet).unwrap().crew, Some([n(900), n(3000)]));
    sim.units.get_mut(planet).unwrap().crew = Some([n(2500), n(3000)]);
    sim.colonies.lose_population(planet, n(20_000));
    run(&mut sim, 1);
    assert_eq!(sim.unit(planet).unwrap().crew, Some([n(1000), n(1000)]));
    assert_eq!(sim.unit(bare).unwrap().crew, None, "a planet without crew gets none");
}

/// The people a hit costs are reported right after it.
#[test]
fn a_hit_on_a_populated_planet_reports_the_people_lost() {
    let (mut sim, planet, ship) = siege(500);
    assert!(order_attack(&mut sim, ship, planet));
    let mut lost = Fixed::ZERO;
    for _ in 0..600 {
        let before = pop(&sim, planet);
        let events = sim.step(&[]).events;
        let people = events.windows(2).filter_map(|pair| match (&pair[0], &pair[1]) {
            (SimEvent::Hit { target, .. }, SimEvent::PeopleLost { planet: p, by, people }) if target == p => {
                assert_eq!((*p, *by), (planet, ship));
                Some(*people)
            }
            _ => None,
        }).fold(Fixed::ZERO, |sum, people| sum + people);
        if people > Fixed::ZERO {
            assert_eq!(before - pop(&sim, planet), people);
            lost = lost + people;
        }
    }
    assert!(lost > Fixed::ZERO, "the frigate hit it");
}

/// A landing colony ship is drawn smaller as it descends: the view carries its scale, at most 1 and falling with the
/// clearance left, and only for that ship; the row goes when the ship does.
#[test]
fn a_landing_colony_ship_shrinks_in_the_view() {
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, ship, planet));
    for _ in 0..3000 {
        if sim.colonies.flights.is_landing(ship) { break; }
        assert_eq!(sim.view().appearance.landing_scale(ship), None, "no scale before the descent");
        run(&mut sim, 1);
    }
    assert!(sim.colonies.flights.is_landing(ship));
    let mut last = Fixed::ONE;
    let mut seen = 0;
    while sim.unit(ship).is_some() && seen < 6000 {
        let view = sim.view();
        assert_eq!(view.appearance.landing_scales.len(), 1, "only the landing ship has a row");
        let s = view.appearance.landing_scale(ship).expect("a landing ship has a scale");
        assert!(s <= last && s > Fixed::ZERO, "the scale falls and stays above zero: {s:?} after {last:?}");
        last = s;
        seen += 1;
        run(&mut sim, 1);
    }
    assert!(sim.unit(ship).is_none(), "descent finishes");
    assert!(last < Fixed::ONE / Fixed::from_int(2), "near the surface the ship is drawn much smaller: {last:?}");
    assert!(sim.view().appearance.landing_scales.is_empty());
}

/// A colony ship whose pods fly, one that lands, or the planet changes sides.
#[test]
fn a_colonizing_ship_or_its_planet_changes_sides() {
    use crate::snapshot::hand_over::Scene;
    let mut sim = game(stock_pod_content());
    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
    let ship = spawn(&mut sim, "fx_colony", PlayerId(0), at(300, 0));
    assert!(colonize(&mut sim, 0, ship, planet));
    let pods = |s: &Sim| s.colonies.process(ship).is_some_and(|p| p.active);
    Scene { what: "pods", units: &[ship, planet], state: &pods, ticks: [100, 60], after: 3 }.hand_over(sim.clone());
    let landing = |s: &Sim| s.colonies.flights.is_landing(ship);
    Scene { what: "landing", units: &[ship, planet], state: &landing, ticks: [3000, 40], after: 3 }.hand_over(sim);
}

/// The Armada II family colonizes by the class radii of the planet and the ship, by pods in flight and by beam; Armada I
/// and Native by the hull circles. From every side the ship stops in range and the planet is taken.
#[test]
fn a_planet_is_colonized_by_its_class_radius_from_every_side() {
    use sta_content::Profile;
    for profile in [Profile::Native, Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let family = !matches!(profile, Profile::Native | Profile::Sta1Classic);
        for (planet_class, ship_class) in [(160, 40), (70, 6)] {
            // Only the content of the Armada II family sets a class radius.
            let (planet_class, ship_class) = if family { (planet_class, ship_class) } else { (0, 0) };
            let fixture = stock_pod_content_in(profile);
            let mut builder = ContentDb::builder().profile(profile);
            for mut weapon in fixture.weapons().cloned() {
                if weapon.odf == "fx_colbeam" {
                    weapon.colonize_beam = Some(sta_content::def::ColonizeBeamDef { amount: 1000, transfer_ticks: 15, duration: 20, energy_cost: n(10) });
                }
                builder = builder.weapon(weapon);
            }
            let mut ion = WeaponDef::new("fx_ion", "phaser", WeaponKind::Beam);
            ion.range = n(600);
            builder = builder.weapon(ion);
            for mut unit in fixture.units().cloned() {
                match unit.odf.as_str() {
                    "fx_pl_h" => unit.build_radius = n(planet_class),
                    "fx_colony" => unit.build_radius = n(ship_class),
                    "fx_borg_colony" => {
                        unit.build_radius = n(ship_class);
                        unit.cleansing_weapon = Some("fx_ion".into());
                        unit.special_energy_max = n(50);
                        unit.hardpoints.push(Hardpoint { weapon: DefRef::new("fx_ion"), node: "hp02".into(), arc: None });
                    }
                    _ => {}
                }
                builder = builder.unit(unit);
            }
            let db = Arc::new(builder.build().unwrap().with_rules(fixture.rules().clone()));
            let or = |class, hull| if class > 0 { class } else { hull };
            // The pod's range is in the fixture, the beam's in the rule.
            let reach = |range| (range + 2 * or(planet_class, 100) + or(ship_class, 10) - 15) as f32;
            // Only the family colonizes by beam.
            for &odf in if family { ["fx_colony", "fx_borg_colony"].as_slice() } else { &["fx_colony"] } {
                let reach = reach(if odf == "fx_colony" { 150 } else { 200 });
                for (x, z) in [(0, 1), (1, 1), (1, 0), (1, -1), (0, -1), (-1, -1), (-1, 0), (-1, 1)] {
                    let what = format!("{profile:?}, {odf}, class radii {planet_class} and {ship_class}, from ({x}, {z})");
                    let mut sim = game(db.clone());
                    let planet = spawn(&mut sim, "fx_pl_h", NEUTRAL, at(0, 0));
                    let ship = spawn(&mut sim, odf, PlayerId(0), at(1500 * x, 1500 * z));
                    assert!(colonize(&mut sim, 0, ship, planet), "{what}");
                    let mut started = None;
                    for _ in 0..6000 {
                        run(&mut sim, 1);
                        if started.is_none() && sim.colonies().row(planet).is_some_and(|r| r.colonizer == Some(ship)) {
                            started = Some(flat(sim.unit(ship).unwrap().pos, sim.unit(planet).unwrap().pos).to_f32());
                        }
                        if owner(&sim, planet) == PlayerId(0) { break; }
                    }
                    let started = started.unwrap_or_else(|| panic!("{what}: never in range"));
                    assert!(started <= reach + 5.0 && started > reach - 25.0, "{what}: starts at {started}, reach {reach}");
                    assert_eq!(owner(&sim, planet), PlayerId(0), "{what}");
                }
            }
        }
    }
}
