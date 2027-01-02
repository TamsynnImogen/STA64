//! `Edit::BuildQueue` and `WorldView::producer_rows` (#2028 batch R2). Made-up names.

use std::sync::Arc;

use sta_content::{ContentDb, DefRef, MapDef, Profile, UnitDef};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};

use super::*;
use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, SimEvent, WorldSource};

const OWNER: PlayerId = PlayerId(0);

fn content() -> Arc<ContentDb> {
    let mut boat = UnitDef::new("q_boat", "craft");
    boat.race = "fx".into();
    boat.hull = Fixed::from_int(100);
    boat.build.cost = vec![Fixed::from_int(10)];
    boat.build.ticks = 40;
    let mut skiff = boat.clone();
    skiff.odf = "q_skiff".into();
    let mut liner = boat.clone();
    liner.odf = "q_liner".into();
    liner.build.cost = vec![Fixed::from_int(1000)];
    let mut yard = UnitDef::new("q_yard", "shipyard");
    yard.race = "fx".into();
    yard.hull = Fixed::from_int(100);
    yard.build.list = vec![DefRef::new("q_boat"), DefRef::new("q_skiff"), DefRef::new("q_liner")];
    let mut mine = UnitDef::new("q_mine", "mining");
    mine.race = "fx".into();
    mine.hull = Fixed::from_int(100);
    mine.crew = Fixed::from_int(200);
    mine.maximum_crew = Some(Fixed::from_int(200));
    mine.free_unit = Some("q_hauler".into());
    let mut market = mine.clone();
    market.odf = "q_market".into();
    market.class = sta_content::ClassLabel::new("trading_station");
    let mut hauler = UnitDef::new("q_hauler", "freighter");
    hauler.race = "fx".into();
    hauler.stats.label = Some("q_hauler_tag".into());
    hauler.hull = Fixed::from_int(100);
    hauler.crew = Fixed::from_int(50);
    hauler.maximum_crew = Some(Fixed::from_int(50));
    // No engine hit points: it starts with its engines offline, however it is made.
    hauler.systems_absent = 1;
    let mut rig = UnitDef::new("q_rig", "constructionrig");
    rig.race = "fx".into();
    rig.hull = Fixed::from_int(100);
    let mut egg = UnitDef::new("q_egg", "evolver");
    egg.race = "fx".into();
    egg.hull = Fixed::from_int(100);
    let units = [boat, skiff, liner, yard, mine, market, hauler, rig, egg];
    Arc::new(units.into_iter().fold(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()), |b, u| b.unit(u)).build().unwrap())
}

fn game() -> (Sim, EntityId, sta_core::ContentKey) {
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 4,
        map: Arc::new(MapDef::empty()),
        content: content(),
        players: vec![PlayerSetup { id: OWNER, team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    });
    let db = sim.content().unwrap();
    let (yard, boat) = (db.key("q_yard").unwrap(), db.key("q_boat").unwrap());
    let yard = sim.spawn_def(yard, OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    step(&mut sim, vec![Edit::Cargo(OWNER, 0, Fixed::from_int(100))]);
    (sim, yard, boat)
}

fn step(sim: &mut Sim, edits: Vec<Edit>) -> Vec<SimEvent> {
    let commands: Vec<_> = edits.into_iter().zip(1..).map(|(e, seq)| Command { player: PlayerId::SCRIPT, seq, kind: CommandKind::Edit(e) }).collect();
    let out = sim.step(&commands);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "{:?}", out.events);
    out.events
}

fn stock(sim: &Sim) -> Fixed {
    sim.economy.stock_of(OWNER)[0]
}

fn row(sim: &Sim, id: EntityId) -> Option<crate::view::ProducerRow> {
    sim.view().producer(id).cloned()
}

#[test]
fn a_pushed_item_pays_as_it_starts_and_the_row_shows_queue_and_timer() {
    let (mut sim, yard, boat) = game();
    assert_eq!(row(&sim, yard), None, "an idle yard has no row");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat)); 2]);
    assert_eq!(stock(&sim), Fixed::from_int(90), "the head started and paid; the second waits unpaid");
    step(&mut sim, vec![]);
    let r = row(&sim, yard).unwrap();
    assert_eq!(r.queue, [boat, boat]);
    assert_eq!(r.building, Some([1, 40]), "one tick into a 40-tick build");
}

fn key(sim: &Sim, odf: &str) -> sta_core::ContentKey {
    sim.content().unwrap().key(odf).unwrap()
}

fn spawn(sim: &mut Sim, odf: &str) -> EntityId {
    let k = key(sim, odf);
    sim.spawn_def(k, OWNER, Vec3::from_f32([300.0, 0.0, 0.0]), (Fixed::ZERO, Fixed::ONE)).unwrap()
}

#[test]
fn pop_and_clear_keep_the_build_in_progress_and_refund_nothing() {
    let (mut sim, yard, boat) = game();
    let skiff = key(&sim, "q_skiff");
    let push = |k| Edit::BuildQueue(yard, BuildQueueEdit::Push(k));
    step(&mut sim, vec![push(boat), push(skiff), push(boat), push(boat)]);
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Pop)]);
    assert_eq!(row(&sim, yard).unwrap().queue, [boat, boat, boat], "the entry behind the started head went, not the head");
    assert!(row(&sim, yard).unwrap().building.is_some(), "the head still builds");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Clear)]);
    assert_eq!(row(&sim, yard).unwrap().queue, [boat], "only the build in progress is left");
    assert_eq!(stock(&sim), Fixed::from_int(90), "nothing refunded, nothing more charged");
}

#[test]
fn pop_takes_a_head_that_has_not_started() {
    let (mut sim, yard, boat) = game();
    let liner = key(&sim, "q_liner");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(liner)), Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
    assert_eq!(row(&sim, yard).unwrap().building, None, "the head cannot be paid for, so it waits");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Pop)]);
    assert_eq!(row(&sim, yard).unwrap().queue, [boat]);
}

#[test]
fn an_idle_rig_and_an_evolver_take_queue_edits_quietly() {
    let (mut sim, _, boat) = game();
    let (rig, egg) = (spawn(&mut sim, "q_rig"), spawn(&mut sim, "q_egg"));
    // `step` asserts that nothing was rejected.
    step(&mut sim, vec![
        Edit::BuildQueue(rig, BuildQueueEdit::Pop),
        Edit::BuildQueue(rig, BuildQueueEdit::Complete),
        Edit::BuildQueue(egg, BuildQueueEdit::Clear),
        Edit::BuildQueue(egg, BuildQueueEdit::Remove(0)),
        Edit::BuildQueue(rig, BuildQueueEdit::Push(boat)),
        Edit::BuildQueue(egg, BuildQueueEdit::Push(boat)),
    ]);
    assert_eq!((row(&sim, rig), row(&sim, egg)), (None, None), "neither takes a pushed class yet");
}

#[test]
fn build_freighter_makes_the_free_freighter_now_at_no_cost() {
    let (mut sim, yard, _) = game();
    let (mine, market) = (spawn(&mut sim, "q_mine"), spawn(&mut sim, "q_market"));
    let events = step(&mut sim, vec![Edit::BuildFreighter { request: 7, station: mine }, Edit::BuildFreighter { request: 8, station: market }]);
    let made: Vec<_> = events.iter().filter_map(|e| match e { SimEvent::ScriptSpawned { request, id } => Some((*request, *id)), _ => None }).collect();
    assert_eq!(made.len(), 2, "{events:?}");
    let hauler = key(&sim, "q_hauler");
    for (_, id) in &made {
        let u = sim.units.get(*id).unwrap();
        assert_eq!((u.def, u.owner), (hauler, OWNER));
        assert!(u.flags.contains(crate::view::UnitFlags::ENGINES_OFF), "a system with no hit points starts offline");
        // Like every constructed object it takes its class `label` (read from the executables, static).
        assert_eq!(sim.labels.get(*id).map(String::as_str), Some("q_hauler_tag"));
    }
    assert_eq!(sim.units.get(mine).unwrap().crew.unwrap()[0], Fixed::from_int(150), "its crew came from the station");
    assert_eq!(stock(&sim), Fixed::from_int(100), "no charge");
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 9, kind: CommandKind::Edit(Edit::BuildFreighter { request: 9, station: yard }) }]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "a yard has no freighter to build");
}

#[test]
fn remove_cancels_like_the_player_and_refunds_a_paid_head() {
    let (mut sim, yard, boat) = game();
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
    assert_eq!(stock(&sim), Fixed::from_int(90));
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Remove(0))]);
    assert!(row(&sim, yard).unwrap().queue.is_empty());
    assert_eq!(stock(&sim), Fixed::from_int(100));
}

#[test]
fn complete_finishes_the_build_in_progress_at_the_next_update() {
    let (mut sim, yard, boat) = game();
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
    let mut events = step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Complete)]);
    events.extend(step(&mut sim, vec![]));
    assert!(events.iter().any(|e| matches!(e, SimEvent::Built { builder, .. } if *builder == yard)), "a 40-tick build done in two: {events:?}");
}

#[test]
fn a_rally_point_shows_in_the_row_and_a_non_producer_is_rejected() {
    let (mut sim, yard, boat) = game();
    let at = Vec3::from_f32([100.0, 0.0, 50.0]);
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Order(Order::Rally { builders: vec![yard], at: Target::Point(at) }) }]);
    assert!(!out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
    assert_eq!(row(&sim, yard).unwrap().rally, Some(at));
    let craft = sim.spawn_def(boat, OWNER, Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    let out = sim.step(&[Command { player: PlayerId::SCRIPT, seq: 2, kind: CommandKind::Edit(Edit::BuildQueue(craft, BuildQueueEdit::Clear)) }]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })));
}

/// `allowBuildQueuePop = 0` refuses the player's cancel (hooks, static), not a mission script's
/// removal, which drops the item as a script's stop does.
#[test]
fn remove_takes_an_item_whose_class_refuses_the_players_cancel() {
    let (mut sim, yard, boat) = game();
    let base = content();
    let db = base.units().fold(ContentDb::builder().profile(Profile::Fo4).features(Profile::Fo4.features()), |b, u| {
        let mut u = u.clone();
        u.fleet_policy.lock_queue = u.odf == "q_boat";
        b.unit(u)
    }).build().unwrap();
    assert_eq!(db.key("q_boat"), Some(boat));
    sim.content = Some(Arc::new(db));
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat)); 2]);
    let job = sim.production_view()[0].jobs[1].queue_id.unwrap();
    let out = sim.step(&[Command { player: OWNER, seq: 1, kind: CommandKind::Order(Order::CancelBuild { builder: yard, slot: 1, job }) }]);
    assert!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), "the player's cancel");
    for left in [1, 0] {
        step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Remove(left))]);
        assert_eq!(row(&sim, yard).map_or(0, |r| r.queue.len()), left as usize);
    }
}

/// The same item by a script's push and by the player's order, where queueing charges: the push is
/// free, its cap is the list's own, and a clear gives back the cost of every waiting entry, once.
#[test]
fn a_script_push_asks_only_the_cap_and_charges_nothing() {
    let (mut sim, yard, _) = game();
    let base = content();
    let mut features = Profile::Sta2Classic.features();
    features.pay_on_queue = true;
    let db = base.units().fold(ContentDb::builder().profile(Profile::Sta2Classic).features(features), |b, u| {
        let mut u = u.clone();
        if u.odf == "q_yard" {
            u.build.queue_limit = Some(3);
        }
        b.unit(u)
    }).build().unwrap();
    sim.content = Some(Arc::new(db));
    let (liner, hauler, boat) = (key(&sim, "q_liner"), key(&sim, "q_hauler"), key(&sim, "q_boat"));
    let order = |sim: &mut Sim, what| {
        let kind = CommandKind::Order(Order::Build { builder: yard, what, at: None });
        !sim.step(&[Command { player: OWNER, seq: 1, kind }]).events.iter().any(|e| matches!(e, SimEvent::Rejected { .. }))
    };
    assert!(!order(&mut sim, liner), "the player cannot pay for it");
    assert!(!order(&mut sim, hauler), "nor order what the yard does not list");
    let push = |k| Edit::BuildQueue(yard, BuildQueueEdit::Push(k));
    let pushed = [vec![liner, hauler, liner], vec![boat; 7]].concat();
    step(&mut sim, pushed.iter().chain([&boat]).map(|&k| push(k)).collect());
    assert_eq!(row(&sim, yard).unwrap().queue, pushed, "the eleventh meets the cap, not the class's fourth");
    step(&mut sim, vec![]);
    assert!(row(&sim, yard).unwrap().building.is_some(), "the head starts without paying");
    assert_eq!(stock(&sim), Fixed::from_int(100), "nothing charged");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Pop)]);
    assert_eq!(stock(&sim), Fixed::from_int(100), "a pop gives nothing back");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Clear)]);
    assert_eq!(row(&sim, yard).unwrap().queue, [liner], "the build in progress goes on");
    assert_eq!(stock(&sim), Fixed::from_int(1170), "a liner and seven boats");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Clear)]);
    assert_eq!(stock(&sim), Fixed::from_int(1170), "nothing twice");
    assert!(order(&mut sim, boat) && order(&mut sim, boat));
    assert_eq!(stock(&sim), Fixed::from_int(1150), "the player's two orders pay as they are queued");
}

/// A producer's last unit and the time a stopped build had left: kept by the simulation, so also
/// from before a script asks, and the same after a load.
#[test]
fn a_producer_remembers_its_last_unit_and_a_stopped_builds_time() {
    let (mut sim, yard, boat) = game();
    let reload = |sim: &Sim| {
        let loaded = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
        assert_eq!((row(&loaded, yard), loaded.digest()), (row(sim, yard), sim.digest()));
        loaded
    };
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
    assert_eq!(row(&sim, yard).unwrap().last_built, None, "none finished yet");
    let made = (0..60).find_map(|_| step(&mut sim, vec![]).iter().find_map(|e| match e {
        SimEvent::Built { builder, id } if *builder == yard => Some(*id),
        _ => None,
    })).unwrap();
    let r = row(&sim, yard).unwrap();
    assert_eq!((r.last_built, r.time_left, r.building), (Some(made), 0, None), "a finished build leaves no time");
    sim = reload(&sim);

    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
    for _ in 0..10 {
        step(&mut sim, vec![]);
    }
    let [done, total] = row(&sim, yard).unwrap().building.unwrap();
    assert_eq!(row(&sim, yard).unwrap().time_left, 0, "a running build has its own time");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Remove(0))]);
    let r = row(&sim, yard).unwrap();
    assert_eq!((r.time_left, r.building), (total - done, None), "a stopped one leaves what it had");
    sim = reload(&sim);
    let liner = key(&sim, "q_liner");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(liner))]);
    assert_eq!(row(&sim, yard).unwrap().time_left, total - done, "also while the next only waits");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Pop), Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
    assert_eq!(row(&sim, yard).unwrap().time_left, 0, "until the next one starts");

    assert!(sim.despawn(made, None));
    assert_eq!(row(&sim, yard).unwrap().last_built, None, "the unit is gone");
}

/// Yards and trading stations tell where their craft go while no rally point is set, by the rule
/// that sends them there.
#[test]
fn a_yard_without_a_rally_point_tells_its_default() {
    for profile in Profile::ALL {
        for always in [false, true] {
            let (mut sim, yard, boat) = game();
            let base = content();
            let db = base.units().fold(ContentDb::builder().profile(profile).features(Profile::Sta2Classic.features()), |b, u| {
                let mut u = u.clone();
                u.build.officers = Fixed::ZERO;
                if u.odf == "q_boat" {
                    u.movement = sta_content::MoveStats::from_f32(80.0, 1.0, 1.0, 1.0, 1.0);
                }
                if u.odf == "q_yard" {
                    u.radius = Fixed::from_int(100);
                    u.always_recompute_rally = always;
                }
                b.unit(u)
            }).build().unwrap();
            assert_eq!(db.key("q_boat"), Some(boat));
            sim.content = Some(Arc::new(db));
            let ahead = profile.is_armada2().then(|| Vec3::from_f32([0.0, 0.0, 300.0]));
            assert_eq!(row(&sim, yard).and_then(|r| r.default_rally), ahead, "{profile:?}");
            let set = Vec3::from_f32([200.0, 0.0, 0.0]);
            let rally = Order::Rally { builders: vec![yard], at: Target::Point(set) };
            sim.step(&[Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Order(rally) }]);
            assert_eq!(row(&sim, yard).unwrap().rally, Some(set), "{profile:?}: a set one holds until a ship leaves");
            step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat))]);
            let made = (0..60).find_map(|_| step(&mut sim, vec![]).iter().find_map(|e| match e {
                SimEvent::Built { id, .. } => Some(*id),
                _ => None,
            })).unwrap();
            // The field is set by hand here; only the Armada II family reads the key.
            assert_eq!(row(&sim, yard).unwrap().rally, (!always).then_some(set), "{profile:?} {always}");
            if profile.is_armada2() {
                assert_eq!(sim.units.get(made).unwrap().target, if always { ahead } else { Some(set) }, "{profile:?} {always}");
            }
        }
    }
}

/// A yard keeps the default rally point it took when it was placed, wherever it turns or moves.
#[test]
fn a_yard_that_moves_keeps_the_default_rally_point_it_took() {
    let (mut sim, yard, _) = game();
    // The default point lies three class radii off the yard.
    let db = content().units().fold(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()), |b, u| {
        let mut u = u.clone();
        if u.odf == "q_yard" {
            u.radius = Fixed::from_int(50);
        }
        b.unit(u)
    }).build().unwrap();
    sim.content = Some(Arc::new(db));
    sim.step(&[]);
    let taken = row(&sim, yard).unwrap().default_rally;
    assert!(taken.is_some());
    let before = sim.digest();
    sim.units.get_mut(yard).unwrap().pos = Vec3::from_f32([900.0, 0.0, 0.0]);
    sim.step(&[]);
    assert_eq!(row(&sim, yard).unwrap().default_rally, taken);
    assert_ne!(sim.digest(), before);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    assert_eq!(row(&back, yard).unwrap().default_rally, taken);
}

/// So does a trading station, whose loaded cargo ships go there.
#[test]
fn a_trading_station_keeps_its_default_rally_point() {
    let (mut sim, ..) = game();
    let mut def = content().units().find(|u| u.odf == "q_market").unwrap().clone();
    def.radius = Fixed::from_int(100);
    sim.content = Some(Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(def).build().unwrap()));
    let market = spawn(&mut sim, "q_market");
    sim.step(&[]);
    let taken = row(&sim, market).unwrap().default_rally;
    assert!(taken.is_some());
    sim.units.get_mut(market).unwrap().pos = Vec3::from_f32([900.0, 0.0, 0.0]);
    sim.step(&[]);
    assert_eq!(row(&sim, market).unwrap().default_rally, taken);
    let station = sim.units.get(market).unwrap();
    let sent = sim.production.trade_rally(sim.content.as_deref().unwrap(), &sim.units, station, station.heading, sim.bounds);
    assert_eq!(sent, taken, "where its ships are sent");
}

#[test]
fn a_scripts_pop_and_clear_tell_which_jobs_left_the_queue() {
    let (mut sim, yard, boat) = game();
    let skiff = key(&sim, "q_skiff");
    step(&mut sim, [boat, skiff, boat].map(|k| Edit::BuildQueue(yard, BuildQueueEdit::Push(k))).to_vec());
    let gone = |events: Vec<SimEvent>| -> Vec<sta_core::ContentKey> {
        events.into_iter().filter_map(|e| match e { SimEvent::ScriptDequeued { builder, what } if builder == yard => Some(what), _ => None }).collect()
    };
    assert_eq!(gone(step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Pop)])), [skiff]);
    let before = stock(&sim);
    assert_eq!(gone(step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Clear)])), [boat]);
    assert_eq!(stock(&sim), before, "what waits has not paid where a build pays as it starts");
}
