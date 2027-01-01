//! The team crew a build takes in the Armada II family: the built class's whole `crewCost`,
//! tested and taken when the build is paid, given back on a refund with the team crew add's
//! capacity rule (read from the executables and hooks, static). Native takes none. Invented
//! numbers on the fake content.

use super::*;
use sta_content::{CrewRules, Profile, Rules};

const A2_FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];

/// The fake content under `profile`, its frigate costing `crew` crew, with a team crew capacity.
fn crew_content(profile: Profile, pay_on_queue: bool, crew: i32, capacity: i64) -> Arc<ContentDb> {
    let fake = content(pay_on_queue);
    let mut b = ContentDb::builder().profile(profile).features(fake.features().clone());
    for w in fake.weapons() {
        b = b.weapon(w.clone());
    }
    for u in fake.units() {
        let mut u = u.clone();
        if u.odf == "fx_frigate" {
            u.crew = Fixed::from_int(crew);
        }
        b = b.unit(u);
    }
    let rules = Rules::default().with_crew(CrewRules { starting_capacity: Some(capacity), max_crew: None, clamps_stock: false, races: Vec::new() });
    Arc::new(b.build().unwrap().with_rules(rules))
}

fn crew_game(profile: Profile, pay_on_queue: bool, frigate_crew: i32, capacity: i64, pool: i32) -> (Sim, EntityId) {
    let mut sim = game_with_content(crew_content(profile, pay_on_queue, frigate_crew, capacity));
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));
    fund(&mut sim, 10_000);
    sim.economy.set_personnel(P0, Some(Fixed::from_int(pool)), None);
    (sim, yard)
}

fn crew(sim: &Sim) -> Fixed {
    sim.economy.crew_of(P0).expect("a crew pool")
}

fn stop(sim: &mut Sim, yard: EntityId) {
    sim.step(&[cmd(P0, 9, CommandKind::Order(Order::Stop { units: vec![yard] }))]);
}

#[test]
fn an_armada_two_build_takes_its_crew_cost_as_it_starts_and_a_cancel_gives_it_back() {
    for profile in A2_FAMILY {
        let (mut sim, yard) = crew_game(profile, false, 80, 1_000, 100);
        assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
        assert_eq!(crew(&sim), Fixed::from_int(20), "{profile:?}: taken at the start");
        // The next frigate waits at the head: 80 crew are more than the 20 left.
        assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
        let mut log = Vec::new();
        run(&mut sim, 500, &mut log);
        assert_eq!(built(&log).len(), 1, "{profile:?}");
        assert_eq!(crew(&sim), Fixed::from_int(20), "{profile:?}");
        assert_eq!(sim.production.queue(yard).len(), 1, "{profile:?}: waiting for crew");
        // Enough crew starts it; a cancel of the started build gives the crew back.
        sim.economy.set_personnel(P0, Some(Fixed::from_int(90)), None);
        run(&mut sim, 1, &mut log);
        assert_eq!(crew(&sim), Fixed::from_int(10), "{profile:?}");
        stop(&mut sim, yard);
        assert_eq!(crew(&sim), Fixed::from_int(90), "{profile:?}: refunded");
    }
    // Native keeps its own rule: no team crew for a build.
    let (mut sim, yard) = crew_game(Profile::Native, false, 80, 1_000, 100);
    assert!(build(&mut sim, yard, "fx_frigate", None));
    assert_eq!(crew(&sim), Fixed::from_int(100));
}

#[test]
fn a_build_paid_on_queueing_takes_its_crew_then() {
    for profile in A2_FAMILY {
        let (mut sim, yard) = crew_game(profile, true, 80, 1_000, 100);
        assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
        assert_eq!(crew(&sim), Fixed::from_int(20), "{profile:?}");
        assert!(!build(&mut sim, yard, "fx_frigate", None), "{profile:?}: refused without the crew");
        assert_eq!(crew(&sim), Fixed::from_int(20), "{profile:?}");
    }
}

/// The refund is a team crew add: over the capacity it is dropped, else clamped to it.
#[test]
fn a_crew_refund_keeps_to_the_team_capacity() {
    for profile in A2_FAMILY {
        // 200 crew over a capacity of 50: the start takes 80, the cancel gives nothing back.
        let (mut sim, yard) = crew_game(profile, false, 80, 50, 200);
        assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
        assert_eq!(crew(&sim), Fixed::from_int(120), "{profile:?}");
        stop(&mut sim, yard);
        assert_eq!(crew(&sim), Fixed::from_int(120), "{profile:?}: dropped above the capacity");
        // 100 crew under a capacity of 150: the cancel stops at the capacity.
        let (mut sim, yard) = crew_game(profile, false, 80, 150, 100);
        assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
        sim.economy.set_personnel(P0, Some(Fixed::from_int(100)), None);
        stop(&mut sim, yard);
        assert_eq!(crew(&sim), Fixed::from_int(150), "{profile:?}: clamped to the capacity");
    }
}

/// The start tests the cost against the crew even when the cost is zero, so a team whose crew is
/// below zero starts nothing.
#[test]
fn a_team_below_zero_crew_starts_no_build() {
    for profile in A2_FAMILY {
        let (mut sim, yard) = crew_game(profile, false, 0, 1_000, -5);
        assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
        assert_eq!(sim.production.queue(yard), vec![(key(&sim, "fx_frigate"), 0)], "{profile:?}");
        assert!(!sim.production.queues.get(yard).unwrap()[0].started, "{profile:?}");
        sim.economy.set_personnel(P0, Some(Fixed::ZERO), None);
        let mut log = Vec::new();
        run(&mut sim, 1, &mut log);
        assert!(sim.production.queues.get(yard).unwrap()[0].started, "{profile:?}");
    }
}

/// A construction rig pays as it deploys (or on queueing, for a rig that charges then): without
/// the station's crew the deploy is dropped (or the order refused); with it the deploy takes it.
#[test]
fn a_rig_deploy_needs_and_takes_the_station_crew() {
    for profile in A2_FAMILY {
        let station_crew = |sim: &Sim| sim.content().unwrap().unit(key(sim, "fx_station")).unwrap().crew;
        // Charged on deploy: the order is taken, the deploy dropped on arrival.
        let mut sim = game_with_content(crew_content(profile, false, 80, 100_000));
        let rig = spawn(&mut sim, "fx_rig", v(0, 0));
        fund(&mut sim, 10_000);
        let short = Fixed::from_bits(station_crew(&sim).to_bits() - Fixed::ONE.to_bits());
        sim.economy.set_personnel(P0, Some(short), None);
        assert!(build(&mut sim, rig, "fx_station", Some(v(400, 0))), "{profile:?}");
        let mut log = Vec::new();
        run(&mut sim, 600, &mut log);
        assert!(sim.production.to_rec().welds.is_empty(), "{profile:?}: no weld");
        assert!(!sim.production.is_deploying(rig), "{profile:?}: deploy dropped");
        assert_eq!(crew(&sim), short, "{profile:?}");
        // With the crew the deploy goes up and takes it.
        sim.economy.set_personnel(P0, Some(station_crew(&sim)), None);
        assert!(build(&mut sim, rig, "fx_station", Some(v(400, 0))), "{profile:?}");
        run(&mut sim, 600, &mut log);
        assert_eq!(sim.production.to_rec().welds.len(), 1, "{profile:?}: welding");
        assert_eq!(crew(&sim), Fixed::ZERO, "{profile:?}");
        // Charged on queueing: the order itself is refused.
        let mut sim = game_with_content(crew_content(profile, true, 80, 100_000));
        let rig = spawn(&mut sim, "fx_rig", v(0, 0));
        fund(&mut sim, 10_000);
        sim.economy.set_personnel(P0, Some(short), None);
        assert!(!build(&mut sim, rig, "fx_station", Some(v(400, 0))), "{profile:?}");
        assert_eq!(crew(&sim), short, "{profile:?}");
    }
}

/// Armada II family: what a destroyed producer had been paid is lost, unless it is paid as a job is queued. In the
/// Armada I and Native profiles it always comes back.
#[test]
fn a_destroyed_yard_gives_its_jobs_back_only_if_it_is_paid_as_they_are_queued() {
    for profile in Profile::ALL {
        for paid_on_queueing in [false, true] {
            let (mut sim, yard) = crew_game(profile, paid_on_queueing, 80, 1_000, 500);
            // Armada I counts its officer limit from the stations that give officers; this fleet has none.
            assert!(sim.economy.edit_officer_limit(P0, Fixed::from_int(1000)));
            // Its owner stays in the match without the yard.
            spawn(&mut sim, "fx_cruiser", v(2000, 0));
            let before = (dilithium(&sim), crew(&sim));
            for _ in 0..2 {
                assert!(build(&mut sim, yard, "fx_frigate", None), "{profile:?}");
            }
            let paid = (dilithium(&sim), crew(&sim));
            assert!(paid.0 < before.0, "{profile:?}: the running job is paid");
            assert!(sim.despawn(yard, None), "{profile:?}");
            sim.step(&[]);
            assert!(sim.production.queue(yard).is_empty(), "{profile:?}");
            let expected = if paid_on_queueing || !profile.is_armada2() { before } else { paid };
            assert_eq!((dilithium(&sim), crew(&sim)), expected, "{profile:?}, paid on queueing: {paid_on_queueing}");
        }
    }
}

/// Armada I's officer quarters give their crew back up to the team's capacity and their dilithium up to the team's
/// maximum, on a cancel and on a capture. A team above its capacity is cut down to it.
#[test]
fn armada_one_quarters_give_back_no_more_than_the_team_can_have() {
    let base = crew_content(Profile::Sta1Classic, false, 80, 150);
    let mut b = ContentDb::builder().profile(Profile::Sta1Classic).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "fx_frigate" {
            u.a1_officer_upgrade_gain = Some(5);
            u.build.cost = vec![Fixed::from_int(400)];
        }
        b = b.unit(u);
    }
    let crew_rules = base.rules().crew().unwrap().clone();
    let rules = Rules::from_header("int cfgMaxDilithium = 900;\n").0.with_crew(crew_rules);
    let db = Arc::new(b.build().unwrap().with_rules(rules));
    let quarters = db.key("fx_frigate").unwrap();
    let mut sim = game_with_content(db.clone());
    let yard = spawn(&mut sim, "fx_yard", v(0, 0));

    let have = |sim: &mut Sim, dilithium: i32, crew: i32| {
        sim.economy.set_stock(P0, [dilithium, 0, 0, 0].map(Fixed::from_int));
        sim.economy.set_personnel(P0, Some(Fixed::from_int(crew)), None);
    };
    let got = |sim: &Sim| (sim.economy.stock_of(P0)[0].to_bits() >> 32, crew(sim).to_bits() >> 32);

    for ((dilithium, pool), after) in [((100, 20), (500, 100)), ((700, 100), (900, 150)), ((900, 170), (900, 150))] {
        have(&mut sim, dilithium, pool);
        refund(&mut sim.economy, &db, &sim.units, P0, quarters);
        assert_eq!(got(&sim), after, "a cancel with {dilithium} dilithium and {pool} crew");
    }

    have(&mut sim, 700, 100);
    let paid = Item { id: BuildQueueId(1), def: quarters, owner: P0, done: 0, started: false, paid: true, ticks: None };
    sim.production.queues.insert(yard, vec![paid]);
    let unit = sim.units.get(yard).unwrap().clone();
    let plan = sim.production.prepare_transfer(Some(&db), &sim.economy, &sim.units, yard, &unit).expect("a plan");
    sim.production.finish_transfer(&mut sim.economy, plan);
    assert_eq!(got(&sim), (900, 150), "a capture");
}
