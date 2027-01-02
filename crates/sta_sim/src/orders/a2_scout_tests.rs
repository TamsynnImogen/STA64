//! The Armada II family's roaming computer scouts and fleeing scouts (`orders::a2_scout`), on
//! invented content: the SIM-36 stand-in ships, a yard and two refuge nebulae.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, Region, RegionKind, RegionShape, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{AlertState, Command, CommandKind, Order, ScoutPlan};
use crate::movement::approach_tests;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
const HALF: i32 = 4000;
const EDGE: i32 = 300;
const ARMADA_TWO_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

fn refuge(name: &str, kind: i32) -> UnitDef {
    let mut neb = UnitDef::new(name, "nebula_obj");
    neb.nebula_effects = Some(sta_content::NebulaEffects {
        disable_weapons: false,
        disable_shields: false,
        disable_crew: false,
        disable_sensors: false,
        clear_effects: false,
        disable_cloak: false,
        hide_contents: false,
        damage: Fixed::ZERO,
        damage_variance: Fixed::ZERO,
        crew_loss: sta_content::OrdnanceCrewLoss::default(),
        regen: Fixed::ZERO,
        repair: Fixed::ZERO,
        speed_coefficient: Fixed::ONE,
        speed_limit: None,
        max_speed_fraction: None,
        kind,
        expiry: None,
    });
    neb
}

/// Seat 1 a computer player, seat 2 a person; a map of half-size [`HALF`] with a
/// `MAP_EDGE_BUFFER` of [`EDGE`]; a plain nebula, then a far refuge, then a near one.
fn game(profile: Profile) -> (Sim, Arc<ContentDb>) {
    let base = approach_tests::db(profile, Some(1100));
    let mut builder = ContentDb::builder().profile(profile).features(profile.features());
    for w in base.weapons() {
        builder = builder.weapon(w.clone());
    }
    for u in base.units() {
        builder = builder.unit(u.clone());
    }
    let mut yard = UnitDef::new("st_yard", "shipyard");
    yard.race = "st".into();
    // Its class radius is not its hull circle, and its shape's middle lies ahead of its origin.
    yard.radius = n(60);
    yard.build_radius = n(100);
    yard.shield_geometry = Some(sta_content::def::ShieldGeometry { centre: v(0, 40), axes: v(80, 100) });
    yard.hull = n(10_000);
    builder = builder.unit(yard).unit(refuge("st_haven", 4)).unit(refuge("st_cloud", 0));
    let mut rules = base.rules().clone();
    rules.cfg.map_edge_buffer = Some(n(EDGE));
    let db = Arc::new(builder.build().unwrap().with_rules(rules));
    let mut map = MapDef::empty();
    map.bounds = (Vec3 { y: n(-200), ..v(-HALF, -HALF) }, Vec3 { y: n(200), ..v(HALF, HALF) });
    let nebula = |odf: &str, at: Vec3| Region { kind: RegionKind::Nebula, odf: odf.into(), shape: RegionShape::Sphere { centre: at, radius: n(150) } };
    map.regions = vec![nebula("st_cloud", v(-500, 0)), nebula("st_haven", v(3000, 3000)), nebula("st_haven", v(400, 0))];
    let seat = |id, control| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control };
    let sim = Sim::from_setup(&GameSetup {
        seed: 5,
        map: Arc::new(map),
        content: Arc::clone(&db),
        players: vec![seat(1, Control::Ai("test".into())), seat(2, Control::Idle)],
        options: GameOptions::default(),
    });
    (sim, db)
}

fn plan(player: u8, seq: u32, roam: Fixed) -> Command {
    Command { player: PlayerId(player), seq, kind: CommandKind::ScoutPlan(ScoutPlan { roam }) }
}

fn order(player: u8, seq: u32, o: Order) -> Command {
    Command { player: PlayerId(player), seq, kind: CommandKind::Order(o) }
}

fn run(sim: &mut Sim, first: Vec<Command>, ticks: u32) {
    for i in 0..ticks {
        let cmds = if i == 0 { first.clone() } else { Vec::new() };
        WorldSource::step(sim, &cmds);
    }
}

fn flat(a: Vec3, b: Vec3) -> Fixed {
    let (dx, dz) = (a.x - b.x, a.z - b.z);
    (dx * dx + dz * dz).sqrt()
}

/// The scout job's point and whether it is fleeing.
fn job(sim: &Sim, id: EntityId) -> (Option<Vec3>, bool) {
    match sim.scripted.job(id) {
        Some(super::Job::Scout { dest, watch, .. }) => (*dest, watch.fleeing),
        other => panic!("{id:?} is not scouting: {other:?}"),
    }
}

fn ship(sim: &mut Sim, db: &ContentDb, owner: u8, at: Vec3) -> EntityId {
    sim.spawn_def(db.key("st_seer").unwrap(), PlayerId(owner), at, AHEAD).unwrap()
}

#[test]
fn a_computer_scout_with_no_chance_stays_where_it_was_ordered() {
    for profile in ARMADA_TWO_FAMILY {
        let (mut sim, db) = game(profile);
        let s = ship(&mut sim, &db, 1, v(0, 0));
        run(&mut sim, vec![plan(1, 0, Fixed::ZERO), order(1, 1, Order::Scout { units: vec![s] })], 30 * TICK_HZ);
        let at = sim.unit(s).unwrap().pos;
        assert!(flat(at, v(0, 0)) < n(5), "{profile:?}: left its point for {at:?}");
        assert_eq!(job(&sim, s), (Some(v(0, 0)), false), "{profile:?}");
    }
}

#[test]
fn a_computer_scout_with_a_whole_chance_roams_the_map_inside_the_edge_buffer() {
    for profile in ARMADA_TWO_FAMILY {
        let (mut sim, db) = game(profile);
        let s = ship(&mut sim, &db, 1, v(0, 0));
        run(&mut sim, vec![plan(1, 0, Fixed::ONE), order(1, 1, Order::Scout { units: vec![s] })], 2);
        let mut points = Vec::new();
        for _ in 0..240 {
            run(&mut sim, Vec::new(), TICK_HZ);
            let aim = job(&sim, s).0.expect("always has a point");
            if points.last() != Some(&aim) {
                points.push(aim);
            }
        }
        assert!(points.len() >= 3, "{profile:?}: took only {points:?}");
        let limit = n(HALF - EDGE);
        for p in &points {
            assert!(p.x.abs() <= limit && p.z.abs() <= limit, "{profile:?}: {p:?} inside the edge buffer");
            assert!(p.y.abs() <= n(100), "{profile:?}: {p:?} outside the middle half of the height");
        }
        assert!(points.iter().any(|p| flat(*p, v(0, 0)) > n(1500)), "{profile:?}: only near points {points:?}");
    }
}

#[test]
fn a_half_chance_takes_a_new_point_within_a_few_steps_of_arriving() {
    let (mut sim, db) = game(Profile::Sta2Classic);
    let s = ship(&mut sim, &db, 1, v(0, 0));
    run(&mut sim, vec![plan(1, 0, Fixed::from_bits(1 << 31)), order(1, 1, Order::Scout { units: vec![s] })], TICK_HZ);
    let first = job(&sim, s).0;
    assert_ne!(first, Some(v(0, 0)), "at its point, a draw in two wins within a second of steps");
}

#[test]
fn players_scouts_and_seats_without_a_plan_keep_the_search_near_their_start() {
    let (mut sim, db) = game(Profile::Sta2Classic);
    let mine = ship(&mut sim, &db, 2, v(0, 0));
    let computer = ship(&mut sim, &db, 1, v(100, 0));
    run(&mut sim, vec![
        order(2, 0, Order::Scout { units: vec![mine] }),
        order(1, 0, Order::Scout { units: vec![computer] }),
    ], 60 * TICK_HZ);
    for (s, from) in [(mine, v(0, 0)), (computer, v(100, 0))] {
        let at = sim.unit(s).unwrap().pos;
        assert!(flat(at, from) > n(20) && flat(at, from) < n(1500), "{s:?} searched near its start: {at:?}");
    }
}

#[test]
fn only_a_computer_player_may_send_a_scouting_plan_and_only_from_zero_to_one() {
    let (mut sim, _) = game(Profile::Sta2Classic);
    assert!(!sim.apply(&plan(2, 0, Fixed::ONE)), "a person's seat");
    assert!(!sim.apply(&plan(1, 0, n(2))), "above one");
    assert!(!sim.apply(&plan(1, 0, -Fixed::ONE)), "below zero");
    assert!(sim.apply(&plan(1, 0, Fixed::ONE)));
    assert_eq!(sim.scout_plans.roam(PlayerId(1)), Some(Fixed::ONE));
    assert_eq!(sim.scout_plans.roam(PlayerId(2)), None);
}

#[test]
fn armada_one_scouts_ignore_the_plan() {
    let (mut sim, db) = game(Profile::Sta1Classic);
    let s = ship(&mut sim, &db, 1, v(0, 0));
    run(&mut sim, vec![plan(1, 0, Fixed::ZERO), order(1, 1, Order::Scout { units: vec![s] })], 30 * TICK_HZ);
    assert!(flat(sim.unit(s).unwrap().pos, v(0, 0)) > n(20), "Armada I's own scout order still explores");
}

/// The engine's flee point beside a yard: on the line from the yard to the scout, the two class radii
/// times 1.2 from the yard's centre.
fn beside_yard(yard: Vec3, scout: Vec3, reach: Fixed) -> Vec3 {
    let (dx, dz) = (scout.x - yard.x, scout.z - yard.z);
    let length = (dx * dx + dz * dz).sqrt();
    Vec3 { x: yard.x + dx * reach / length, y: Fixed::ZERO, z: yard.z + dz * reach / length }
}

fn hit_now(sim: &mut Sim, id: EntityId) {
    let clock = sim.clock;
    sim.alerts.stamp(id, clock);
}

#[test]
fn a_scout_not_at_red_flees_beside_its_yard_when_hit_and_a_computer_scout_into_the_first_refuge() {
    for profile in ARMADA_TWO_FAMILY {
        let (mut sim, db) = game(profile);
        let yard_at = v(-2000, 0);
        sim.spawn_def(db.key("st_yard").unwrap(), PlayerId(2), yard_at, AHEAD).unwrap();
        sim.spawn_def(db.key("st_yard").unwrap(), PlayerId(1), yard_at, AHEAD).unwrap();
        let mine = ship(&mut sim, &db, 2, v(0, 0));
        let computer = ship(&mut sim, &db, 1, v(0, 100));
        run(&mut sim, vec![
            order(2, 0, Order::Scout { units: vec![mine] }),
            order(2, 1, Order::Alert { units: vec![mine], level: AlertState::Yellow }),
            plan(1, 0, Fixed::ZERO),
            order(1, 1, Order::Scout { units: vec![computer] }),
            order(1, 2, Order::Alert { units: vec![computer], level: AlertState::Green }),
        ], 2);
        let (mine_at, computer_at) = (sim.unit(mine).unwrap().pos, sim.unit(computer).unwrap().pos);
        hit_now(&mut sim, mine);
        hit_now(&mut sim, computer);
        run(&mut sim, Vec::new(), 1);
        let reach = (n(100) + n(12)) * Fixed::from_f64(1.2);
        let expected = beside_yard(v(-2000, 40), mine_at, reach);
        let (aim, fleeing) = job(&sim, mine);
        assert!(fleeing && flat(aim.unwrap(), expected) < n(2), "{profile:?}: {aim:?} is not beside the yard ({expected:?})");
        // The far refuge is listed first and wins, though the near one and the yard are nearer.
        assert_eq!(job(&sim, computer), (Some(v(3000, 3000)), true), "{profile:?} from {computer_at:?}");
        assert_eq!(sim.unit(computer).unwrap().target, Some(v(3000, 3000)), "{profile:?}");
        // Fleeing once: a second hit on the way changes nothing.
        hit_now(&mut sim, computer);
        run(&mut sim, Vec::new(), 1);
        assert_eq!(job(&sim, computer), (Some(v(3000, 3000)), true), "{profile:?}");
    }
}

/// A later refuge strictly within one unit of the computer scout replaces the first listed;
/// one a unit away or more does not (read from the executable, static).
#[test]
fn a_computer_scout_takes_a_later_refuge_only_within_one_unit() {
    for (offset, near_wins) in [(Fixed::ZERO, true), (Fixed::from_f64(0.5), true), (Fixed::ONE, false)] {
        let (mut sim, db) = game(Profile::Fo4);
        let computer = ship(&mut sim, &db, 1, v(0, 100));
        run(&mut sim, vec![
            plan(1, 0, Fixed::ZERO),
            order(1, 1, Order::Scout { units: vec![computer] }),
            order(1, 2, Order::Alert { units: vec![computer], level: AlertState::Green }),
        ], 2);
        let at = sim.unit(computer).unwrap().pos;
        let near = Vec3 { x: at.x + offset, ..at };
        sim.regions.push(Region { kind: RegionKind::Nebula, odf: "st_haven".into(), shape: RegionShape::Sphere { centre: near, radius: n(150) } });
        hit_now(&mut sim, computer);
        run(&mut sim, Vec::new(), 1);
        let expected = if near_wins { near } else { v(3000, 3000) };
        assert_eq!(job(&sim, computer).0, Some(expected), "offset {offset:?}");
    }
}

#[test]
fn a_scout_at_red_or_hit_long_ago_does_not_flee() {
    let (mut sim, db) = game(Profile::Sta2Classic);
    let red = ship(&mut sim, &db, 1, v(0, 0));
    let late = ship(&mut sim, &db, 1, v(0, 100));
    run(&mut sim, vec![
        plan(1, 0, Fixed::ZERO),
        order(1, 1, Order::Scout { units: vec![red, late] }),
        order(1, 2, Order::Alert { units: vec![late], level: AlertState::Yellow }),
    ], 2 * TICK_HZ);
    hit_now(&mut sim, red);
    let clock = sim.clock;
    sim.alerts.stamp(late, clock - u64::from(TICK_HZ));
    run(&mut sim, Vec::new(), 1);
    assert_eq!(job(&sim, red), (Some(v(0, 0)), false), "red alert never flees");
    assert_eq!(job(&sim, late), (Some(v(0, 100)), false), "a hit a second old is too old");
}

#[test]
fn without_a_yard_or_refuge_a_players_scout_stays_where_it_was_hit() {
    let (mut sim, db) = game(Profile::Fo4);
    let s = ship(&mut sim, &db, 2, v(0, 0));
    run(&mut sim, vec![
        order(2, 0, Order::Scout { units: vec![s] }),
        order(2, 1, Order::Alert { units: vec![s], level: AlertState::Green }),
    ], 2);
    let at = sim.unit(s).unwrap().pos;
    hit_now(&mut sim, s);
    run(&mut sim, Vec::new(), 1);
    assert_eq!(job(&sim, s), (Some(at), true));
}

#[test]
fn roaming_and_flight_replay_and_survive_a_snapshot() {
    let make = || {
        let (mut sim, db) = game(Profile::Fo3);
        let a = ship(&mut sim, &db, 1, v(0, 0));
        let b = ship(&mut sim, &db, 1, v(200, 0));
        run(&mut sim, vec![
            plan(1, 0, Fixed::from_bits(1 << 30)),
            order(1, 1, Order::Scout { units: vec![a, b] }),
            order(1, 2, Order::Alert { units: vec![b], level: AlertState::Yellow }),
        ], 10 * TICK_HZ);
        hit_now(&mut sim, b);
        run(&mut sim, Vec::new(), 5);
        (sim, db)
    };
    let (mut x, db) = make();
    let (mut y, _) = make();
    assert_eq!(x.digest(), y.digest());
    let mut z = Sim::from_snapshot(&x.snapshot(), Some(db)).unwrap();
    assert_eq!(z.digest(), x.digest());
    for tick in 0..20 * TICK_HZ {
        let (a, b, c) = (x.step(&[]), y.step(&[]), z.step(&[]));
        assert_eq!(a.view.digest, b.view.digest, "tick {tick}");
        assert_eq!(a.view.digest, c.view.digest, "tick {tick}");
    }
}

/// Armada II family: a scout not at red alert also flees from an armed enemy within the larger of its scan and weapon
/// ranges, before any hit; an unarmed one does not trouble it.
#[test]
fn a_scout_flees_from_an_armed_enemy_near_it() {
    let flees = |profile: Profile, enemy: &str, distance: i32, level: AlertState| {
        let (mut sim, db) = game(profile);
        let mine = ship(&mut sim, &db, 2, v(0, 0));
        sim.spawn_def(db.key(enemy).unwrap(), PlayerId(1), v(0, distance), AHEAD).unwrap();
        run(&mut sim, vec![order(2, 0, Order::Alert { units: vec![mine], level }), order(2, 1, Order::Scout { units: vec![mine] })], 2);
        job(&sim, mine).1
    };
    for profile in ARMADA_TWO_FAMILY {
        assert!(flees(profile, "st_seer", 1500, AlertState::Yellow), "{profile:?}");
        assert!(!flees(profile, "st_target", 1500, AlertState::Yellow), "{profile:?}: unarmed");
        assert!(!flees(profile, "st_seer", 1500, AlertState::Red), "{profile:?}: at red alert");
    }
    assert!(!flees(Profile::Native, "st_seer", 1500, AlertState::Yellow), "STA64's own profile keeps the hit alone");
}

/// Armada II family: a person's scout never heads for a point in a nebula that does damage or switches shields off, a
/// computer player's does.
#[test]
fn a_persons_scout_leaves_harmful_nebulae_out() {
    let heads_in = |profile: Profile, seat: u8, damage: Fixed, shields: bool| {
        let (mut sim, db) = game(profile);
        // The cloud covers a good part of the ground near the start.
        let mut cloud = refuge("st_cloud", 0);
        let effects = cloud.nebula_effects.as_mut().unwrap();
        (effects.damage, effects.disable_shields) = (damage, shields);
        let mut builder = ContentDb::builder().profile(profile).features(profile.features());
        for w in db.weapons() {
            builder = builder.weapon(w.clone());
        }
        for u in db.units().filter(|u| u.odf != "st_cloud") {
            builder = builder.unit(u.clone());
        }
        sim.content = Some(Arc::new(builder.unit(cloud).build().unwrap().with_rules(db.rules().clone())));
        let db = Arc::clone(sim.content.as_ref().unwrap());
        sim.regions = vec![Region { kind: RegionKind::Nebula, odf: "st_cloud".into(), shape: RegionShape::Sphere { centre: v(300, 0), radius: n(480) } }];
        let scout = ship(&mut sim, &db, seat, v(0, 0));
        (0..80).any(|i| {
            run(&mut sim, vec![order(seat, i, Order::Scout { units: vec![scout] })], 1);
            job(&sim, scout).0.is_some_and(|at| flat(at, v(300, 0)) < n(300))
        })
    };
    for profile in ARMADA_TWO_FAMILY {
        assert!(!heads_in(profile, 2, Fixed::ONE, false), "{profile:?}: damage");
        assert!(!heads_in(profile, 2, Fixed::ZERO, true), "{profile:?}: shields off");
        assert!(heads_in(profile, 2, Fixed::ZERO, false), "{profile:?}: a harmless one");
        assert!(heads_in(profile, 1, Fixed::ONE, true), "{profile:?}: a computer player's scout");
    }
}
