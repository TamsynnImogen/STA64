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
    let mut yard = UnitDef::new("q_yard", "shipyard");
    yard.race = "fx".into();
    yard.hull = Fixed::from_int(100);
    yard.build.list = vec![DefRef::new("q_boat")];
    Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).features(Profile::Sta2Classic.features()).unit(boat).unit(yard).build().unwrap())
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

#[test]
fn pop_and_clear_keep_the_build_in_progress_and_refund_nothing() {
    let (mut sim, yard, boat) = game();
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Push(boat)); 4]);
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Pop)]);
    assert_eq!(row(&sim, yard).unwrap().queue.len(), 3, "the entry behind the head went");
    assert!(row(&sim, yard).unwrap().building.is_some(), "the head still builds");
    step(&mut sim, vec![Edit::BuildQueue(yard, BuildQueueEdit::Clear)]);
    assert_eq!(row(&sim, yard).unwrap().queue, [boat], "only the build in progress is left");
    assert_eq!(stock(&sim), Fixed::from_int(90), "nothing refunded, nothing more charged");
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
