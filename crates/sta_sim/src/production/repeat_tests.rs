//! Repeat build (#1681): a producer holding a switched-on reflector special with reflection ratio zero pushes each
//! finished item to the back of its queue, uncharged and refused at capacity (read from the executable, static); a
//! head the bank cannot pay waits, with no skip, drop or charge (measured on the bench, crew shortage only).
//! Authored data with invented names.
use super::*;
use crate::command::{Command, CommandKind, Edit, Order, Target};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};
use sta_content::{A1SpecialDef, A1SpecialKind, ContentDb, DefRef, Hardpoint, MapDef, Profile, UnitDef, WeaponDef, WeaponKind};
use sta_core::TeamId;
use std::sync::Arc;

const P1: PlayerId = PlayerId(1);
const COST: i32 = 100;
const TICKS: u64 = 10;
const LIMIT: u32 = 3;

fn ship(name: &str) -> UnitDef {
    let mut u = UnitDef::new(name, "craft");
    u.hull = Fixed::from_int(100);
    u.build.cost = vec![Fixed::from_int(COST)];
    u.build.ticks = TICKS;
    u
}

/// A yard whose build list is `a`, `b`, `c` and whose only weapon is a ratio-zero (or `ratio`) reflector.
fn game(ratio: Fixed) -> Sim {
    let mut switch = WeaponDef::new("repeat_switch", "test_special", WeaponKind::Projectile);
    switch.a1_special = Some(A1SpecialDef {
        duration_ticks: 8,
        reflect_beam: true,
        reflect_missile: true,
        reflect_chance: Some((ratio, Fixed::ZERO)),
        ..A1SpecialDef::new(A1SpecialKind::Reflector)
    });
    let mut yard = UnitDef::new("test_yard", "shipyard");
    yard.hull = Fixed::from_int(1000);
    yard.special_energy_max = Fixed::from_int(1000);
    yard.hardpoints = vec![Hardpoint { weapon: DefRef::new("repeat_switch"), node: "hp01".into(), arc: None }];
    yard.build.list = vec![DefRef::new("ship_a"), DefRef::new("ship_b"), DefRef::new("ship_c")];
    yard.build.queue_limit = Some(LIMIT);
    let mut features = Profile::Sta1Classic.features();
    features.pay_on_queue = false;
    yard.features = Some(features.clone());
    let db = ContentDb::builder()
        .profile(Profile::Sta1Classic)
        .features(features)
        .weapon(switch)
        .unit(yard)
        .unit(ship("ship_a"))
        .unit(ship("ship_b"))
        .unit(ship("ship_c"))
        .build()
        .unwrap();
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(db),
        players: vec![PlayerSetup { id: P1, team: TeamId(1), race: "test".into(), control: Control::Idle }],
        options: GameOptions::default(),
    })
}

fn cmd(player: PlayerId, kind: CommandKind) -> Command {
    Command { player, seq: 0, kind }
}

fn key(sim: &Sim, name: &str) -> ContentKey {
    sim.content().unwrap().key(name).unwrap()
}

fn fund(sim: &mut Sim, amount: i32) {
    sim.step(&[cmd(PlayerId::BENCH, CommandKind::Edit(Edit::Cargo(P1, 0, Fixed::from_int(amount))))]);
}

fn bank(sim: &Sim) -> Fixed {
    sim.economy.stock_of(P1).first().copied().unwrap_or(Fixed::ZERO)
}

fn switch(sim: &mut Sim, yard: EntityId) {
    sim.step(&[cmd(P1, CommandKind::Order(Order::Special { units: vec![yard], slot: 0, target: Target::None }))]);
}

/// A funded yard with `items` queued in order and the switch `on`.
fn yard(sim: &mut Sim, bank_amount: i32, items: &[&str], on: bool) -> EntityId {
    let def = key(sim, "test_yard");
    let id = sim.spawn_def(def, P1, sta_core::Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap();
    fund(sim, bank_amount);
    if on {
        switch(sim, id);
    }
    let orders: Vec<Command> = items
        .iter()
        .map(|n| cmd(P1, CommandKind::Order(Order::Build { builder: id, what: key(sim, n), at: None })))
        .collect();
    sim.step(&orders);
    id
}

fn names(sim: &Sim, id: EntityId) -> Vec<String> {
    let db = sim.content().unwrap();
    sim.production.queue(id).iter().map(|(d, _)| db.unit(*d).unwrap().odf.to_string()).collect()
}

/// Steps until the head item finishes (the queue's first entry changes or its length drops).
fn run_until_head_changes(sim: &mut Sim, id: EntityId) {
    let before = sim.production.queue(id).first().map(|h| h.0);
    let len = sim.production.queue(id).len();
    for _ in 0..(TICKS + 5) {
        sim.step(&[]);
        let now = sim.production.queue(id);
        if now.first().map(|h| h.0) != before || now.len() != len {
            return;
        }
    }
    panic!("head never finished");
}

#[test]
fn a_full_queue_shrinks_by_one_because_the_requeue_is_refused() {
    let mut sim = game(Fixed::ZERO);
    let id = yard(&mut sim, 10 * COST, &["ship_a", "ship_b", "ship_c"], true);
    assert_eq!(names(&sim, id), ["ship_a", "ship_b", "ship_c"]);
    // The queue is at its limit of three: the finished A is refused, so the queue shrinks.
    run_until_head_changes(&mut sim, id);
    assert_eq!(names(&sim, id), ["ship_b", "ship_c"], "a full queue shrinks by one");
}

#[test]
fn a_finished_item_goes_to_the_back_and_the_push_charges_nothing() {
    let mut sim = game(Fixed::ZERO);
    let id = yard(&mut sim, 10 * COST, &["ship_a", "ship_b"], true);
    assert_eq!(bank(&sim), Fixed::from_int(9 * COST), "only the head was charged");
    // Finish A: queue was [A, B]; A re-queues behind B.
    for _ in 0..TICKS {
        sim.step(&[]);
        if names(&sim, id) != ["ship_a", "ship_b"] {
            break;
        }
    }
    assert_eq!(names(&sim, id), ["ship_b", "ship_a"]);
    // B started and paid when it reached the head; the push itself charged nothing more.
    assert_eq!(bank(&sim), Fixed::from_int(8 * COST));
}

#[test]
fn with_the_switch_off_the_finished_item_is_not_requeued() {
    let mut sim = game(Fixed::ZERO);
    let id = yard(&mut sim, 10 * COST, &["ship_a", "ship_b"], false);
    run_until_head_changes(&mut sim, id);
    assert_eq!(names(&sim, id), ["ship_b"]);
    // Turning it on and off again: the next finish does not repeat.
    switch(&mut sim, id);
    switch(&mut sim, id);
    run_until_head_changes(&mut sim, id);
    assert!(names(&sim, id).is_empty());
}

#[test]
fn a_reflector_with_a_real_ratio_does_not_repeat() {
    let mut sim = game(Fixed::ONE / Fixed::from_int(2));
    let id = yard(&mut sim, 10 * COST, &["ship_a", "ship_b"], true);
    run_until_head_changes(&mut sim, id);
    assert_eq!(names(&sim, id), ["ship_b"]);
}

#[test]
fn a_head_the_bank_cannot_pay_waits_then_starts_and_pays_in_full() {
    let mut sim = game(Fixed::ZERO);
    // One item of funds: A starts and pays; B waits behind it, then the repeat of A waits too.
    let id = yard(&mut sim, COST, &["ship_a", "ship_b"], true);
    assert_eq!(bank(&sim), Fixed::ZERO);
    run_until_head_changes(&mut sim, id);
    // A finished and re-queued; B is now the head and cannot be paid.
    assert_eq!(names(&sim, id), ["ship_b", "ship_a"]);
    for _ in 0..50 {
        sim.step(&[]);
    }
    assert_eq!(names(&sim, id), ["ship_b", "ship_a"], "no skip, no drop while waiting");
    assert_eq!(bank(&sim), Fixed::ZERO, "no charge while waiting");
    assert_eq!(sim.production.queue(id)[0].1, 0, "no progress");
    // Half the price is not enough.
    fund(&mut sim, COST / 2);
    sim.step(&[]);
    assert_eq!(bank(&sim), Fixed::from_int(COST / 2));
    // The full price (the edit sets the stock): B starts and pays in full the moment the bank covers it.
    fund(&mut sim, COST);
    sim.step(&[]);
    assert_eq!(bank(&sim), Fixed::ZERO, "paid in full on start");
    assert!(sim.production.queue(id)[0].1 > 0, "the head is under way");
}
