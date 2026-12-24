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
fn push_queues_through_the_yard_and_the_row_shows_queue_and_timer() {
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
    let (mut sim, ..) = game();
    let (rig, egg) = (spawn(&mut sim, "q_rig"), spawn(&mut sim, "q_egg"));
    // `step` asserts that nothing was rejected.
    step(&mut sim, vec![
        Edit::BuildQueue(rig, BuildQueueEdit::Pop),
        Edit::BuildQueue(rig, BuildQueueEdit::Complete),
        Edit::BuildQueue(egg, BuildQueueEdit::Clear),
        Edit::BuildQueue(egg, BuildQueueEdit::Remove(0)),
    ]);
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
    assert_eq!(row(&sim, yard), None);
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
