//! The drop-off station a freighter remembers from a Mine order aimed at it (`remembered`).
//! Authored numbers and invented names only.

use super::node_choice_tests::{AI, HUMAN, content, game, loaded, n};
use super::tests::{spawn, v};
use super::*;
use crate::command::{Command, CommandKind, Order};
use crate::view::UnitFlags;
use crate::world::NEUTRAL;
use crate::{Sim, WorldSource};
use sta_content::Profile;

fn order(sim: &mut Sim, player: PlayerId, o: Order) {
    sim.step(&[Command { player, seq: 1, kind: CommandKind::Order(o) }]);
}

fn mine(sim: &mut Sim, player: PlayerId, f: EntityId, target: EntityId) {
    order(sim, player, Order::Mine { units: vec![f], node: target });
}

fn full_load(sim: &Sim, f: EntityId) -> i32 {
    let db = sim.content().unwrap();
    let def = sim.unit(f).unwrap().def;
    let cap = capacity_for(db, def, 0, cfg_of(db, def).unwrap().capacity);
    (cap.to_bits() >> 32) as i32
}

/// A freighter of `owner` with `cargo` dilithium at x 2000, an own station near it (x 2400) and
/// one far off (x -2000), no node. Returns (sim, freighter, near, far).
fn two_stations(profile: Profile, owner: PlayerId, cargo: i32) -> (Sim, EntityId, EntityId, EntityId) {
    let mut sim = game(content(profile, |_| {}));
    let near = spawn(&mut sim, "fx_station", owner, v(2400, 0));
    let far = spawn(&mut sim, "fx_station", owner, v(-2000, 0));
    let f = spawn(&mut sim, "fx_miner", owner, v(2000, 0));
    let cargo = if cargo < 0 { full_load(&sim, f) } else { cargo };
    loaded(&mut sim, f, cargo);
    (sim, f, near, far)
}

/// Step until `f` unloads somewhere or `steps` pass; the station it unloaded at.
fn unloads_at(sim: &mut Sim, f: EntityId, steps: u32) -> Option<EntityId> {
    for _ in 0..steps {
        sim.step(&[]);
        if sim.economy.miners.get(f).is_some_and(|m| m.phase == Phase::Unloading) {
            return sim.economy.docks.get(f).map(|t| t.station);
        }
    }
    None
}

/// The station `f` is headed for (or unloading at) after a step, if any.
fn heading_for(sim: &mut Sim, f: EntityId) -> Option<EntityId> {
    sim.step(&[]);
    sim.economy.miners.get(f).filter(|m| matches!(m.phase, Phase::ToDock | Phase::Unloading)).and_then(|_| sim.economy.docks.get(f)).map(|t| t.station)
}

#[test]
fn a_mine_order_on_a_station_is_remembered_and_takes_the_load_there_over_the_nearest() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, f, near, far) = two_stations(profile, HUMAN, 40);
        mine(&mut sim, HUMAN, f, far);
        assert_eq!(sim.economy.remembered_of(f), Some(far), "{profile:?}");
        assert_eq!(unloads_at(&mut sim, f, 20_000), Some(far), "{profile:?}: not the nearest ({near:?})");
    }
}

#[test]
fn another_mine_order_without_a_node_or_a_stop_while_mining_forgets_it_a_move_does_not() {
    let (mut sim, f, _, far) = two_stations(Profile::Sta2Classic, HUMAN, 40);
    mine(&mut sim, HUMAN, f, far);
    order(&mut sim, HUMAN, Order::Move { units: vec![f], to: v(0, 500), queue: false, mode: None });
    assert_eq!(sim.economy.remembered_of(f), Some(far), "a move keeps it");
    mine(&mut sim, HUMAN, f, far);
    order(&mut sim, HUMAN, Order::Stop { units: vec![f] });
    assert_eq!(sim.economy.remembered_of(f), None, "a stop while mining forgets it");
    mine(&mut sim, HUMAN, f, far);
    mine(&mut sim, HUMAN, f, EntityId::NONE);
    assert_eq!(sim.economy.remembered_of(f), None, "Mine without a node forgets it");
}

#[test]
fn a_mine_order_on_a_node_keeps_it_and_the_full_hold_goes_there() {
    let (mut sim, f, near, far) = two_stations(Profile::Sta2Classic, HUMAN, 40);
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(2200, 300));
    mine(&mut sim, HUMAN, f, far);
    mine(&mut sim, HUMAN, f, moon);
    assert_eq!(sim.economy.remembered_of(f), Some(far));
    // The load goes to the remembered station, then the freighter keeps its node and comes back.
    assert_eq!(unloads_at(&mut sim, f, 20_000), Some(far), "not the nearest ({near:?})");
}

#[test]
fn a_human_freighter_drops_its_node_a_computer_players_keeps_it() {
    let (mut sim, f, _, far) = two_stations(Profile::Sta2Classic, HUMAN, 40);
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(2200, 300));
    mine(&mut sim, HUMAN, f, moon);
    mine(&mut sim, HUMAN, f, far);
    assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(EntityId::NONE));

    let (mut sim, f, _, far) = two_stations(Profile::Sta2Classic, AI, 40);
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(2200, 300));
    mine(&mut sim, AI, f, moon);
    mine(&mut sim, AI, f, far);
    assert_eq!(sim.economy.miners.get(f).map(|m| m.node), Some(moon));
    assert_eq!(sim.economy.remembered_of(f), Some(far));
}

#[test]
fn an_empty_freighter_with_no_node_forgets_it_at_once() {
    let (mut sim, f, _, far) = two_stations(Profile::Sta2Classic, HUMAN, 0);
    mine(&mut sim, HUMAN, f, far);
    sim.step(&[]);
    assert_eq!(sim.economy.remembered_of(f), None);
}

/// The remembered station passes to the computer seat: alive, but no longer a drop-off for it.
fn hand_over(sim: &mut Sim, station: EntityId) {
    sim.units.get_mut(station).unwrap().owner = AI;
}

#[test]
fn an_invalid_station_is_forgotten_stock_takes_the_nearest_roots_only_with_a_full_hold() {
    // Stock: a part load goes to the nearest station.
    let (mut sim, f, near, far) = two_stations(Profile::Sta2Classic, HUMAN, 40);
    mine(&mut sim, HUMAN, f, far);
    hand_over(&mut sim, far);
    assert_eq!(heading_for(&mut sim, f), Some(near));
    assert_eq!(sim.economy.remembered_of(f), None);
    // Roots: a full hold goes to the nearest station.
    let (mut sim, f, near, far) = two_stations(Profile::Fo4, HUMAN, -1);
    mine(&mut sim, HUMAN, f, far);
    hand_over(&mut sim, far);
    assert_eq!(heading_for(&mut sim, f), Some(near));
    assert_eq!(sim.economy.remembered_of(f), None);
    // Roots: a part load does not look for one; it keeps the load.
    let (mut sim, f, _, far) = two_stations(Profile::Fo4, HUMAN, 40);
    mine(&mut sim, HUMAN, f, far);
    hand_over(&mut sim, far);
    assert_eq!(heading_for(&mut sim, f), None);
    assert_eq!(sim.economy.remembered_of(f), None);
    assert_eq!(sim.economy.miners.get(f).map(|m| m.cargo), Some(n(40)));
}

#[test]
fn roots_heads_a_full_hold_for_a_dying_remembered_station_stock_takes_the_nearest() {
    for (profile, cargo, expect_far) in [(Profile::Fo4, -1, true), (Profile::Fo4, 40, false), (Profile::Sta2Classic, -1, false)] {
        let (mut sim, f, near, far) = two_stations(profile, HUMAN, cargo);
        mine(&mut sim, HUMAN, f, far);
        let s = sim.units.get_mut(far).unwrap();
        s.flags = s.flags.with(UnitFlags::DYING, true);
        let to = heading_for(&mut sim, f);
        if expect_far {
            assert_eq!(to, Some(far), "{profile:?} {cargo}");
        } else {
            assert_ne!(to, Some(far), "{profile:?} {cargo}");
        }
        if profile == Profile::Sta2Classic {
            assert_eq!(to, Some(near));
        }
        assert_eq!(sim.economy.remembered_of(f), Some(far), "{profile:?} {cargo}: not forgotten while dying");
    }
}

#[test]
fn the_remembered_station_survives_a_snapshot_and_is_in_the_digest() {
    let (mut sim, f, _, far) = two_stations(Profile::Fo4, HUMAN, 40);
    mine(&mut sim, HUMAN, f, far);
    let bytes = sim.snapshot();
    let back = Sim::from_snapshot(&bytes, sim.content.clone()).expect("loads");
    assert_eq!(back.economy.remembered_of(f), Some(far));
    assert_eq!((back.digest(), back.snapshot()), (sim.digest(), bytes));
    let mut plain = sim.economy.clone();
    plain.remembered.clear();
    let mut h1 = crate::world::Fnv::new();
    let mut h2 = crate::world::Fnv::new();
    sim.economy.hash_remembered(&mut h1);
    plain.hash_remembered(&mut h2);
    assert_ne!(h1.0, h2.0);
}

#[test]
fn restored_rows_must_name_a_freighter_and_a_transfer_station_in_order() {
    let (sim, f, near, far) = two_stations(Profile::Sta2Classic, HUMAN, 0);
    let db = sim.content.clone();
    let mut e = Economy::default();
    assert!(e.restore_remembered(vec![(f, far)], &sim.units, db.as_deref()).is_some());
    assert!(e.restore_remembered(vec![(f, f)], &sim.units, db.as_deref()).is_none());
    assert!(e.restore_remembered(vec![(near, far)], &sim.units, db.as_deref()).is_none(), "not a freighter");
    assert!(e.restore_remembered(vec![(f, EntityId(9999))], &sim.units, db.as_deref()).is_none(), "no such station");
    let mut sim = sim;
    let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(0, 900));
    assert!(e.restore_remembered(vec![(f, moon)], &sim.units, db.as_deref()).is_none(), "not a transfer class");
    let a1 = game(content(Profile::Sta1Classic, |_| {}));
    assert!(e.restore_remembered(vec![(f, far)], &sim.units, a1.content.as_deref()).is_none(), "outside the Armada II family");
}

#[test]
fn a_removed_station_or_freighter_takes_its_rows_along() {
    let (mut sim, f, _, far) = two_stations(Profile::Sta2Classic, HUMAN, 40);
    mine(&mut sim, HUMAN, f, far);
    sim.economy.forget_removed(far);
    assert_eq!(sim.economy.remembered_of(f), None);
}

#[test]
fn outside_the_armada_ii_family_a_mine_order_on_a_station_does_nothing() {
    for profile in [Profile::Sta1Classic, Profile::Native] {
        let (mut sim, f, _, far) = two_stations(profile, HUMAN, 40);
        mine(&mut sim, HUMAN, f, far);
        assert_eq!(sim.economy.remembered_of(f), None, "{profile:?}");
        assert!(sim.economy.miners.get(f).is_none_or(|m| m.phase == Phase::Idle), "{profile:?}");
    }
}

#[test]
fn the_loader_station_field_reads_the_remembered_station() {
    let (mut sim, f, _, far) = two_stations(Profile::Fo4, HUMAN, 40);
    let db = sim.content.clone().unwrap();
    let row = |sim: &Sim| sim.economy.freighter_rows(&db, &sim.units).into_iter().find(|r| r.id == f).unwrap();
    assert_eq!(row(&sim).station, None);
    mine(&mut sim, HUMAN, f, far);
    assert_eq!(row(&sim).station, Some(far));
}

#[test]
fn a_right_click_on_an_own_finished_station_that_takes_the_cargo_is_the_mine_order() {
    for (profile, votes) in [(Profile::Sta2Classic, true), (Profile::Fo4, true), (Profile::Sta1Classic, false), (Profile::Native, false)] {
        let (mut sim, f, _, far) = two_stations(profile, HUMAN, 0);
        let theirs = spawn(&mut sim, "fx_station", AI, v(0, 2000));
        let db = std::sync::Arc::clone(sim.content.as_ref().unwrap());
        let view = sim.view();
        let order = crate::context::context_order(Some(&db), &view, HUMAN, &[f], far);
        assert_eq!(order == Some(Order::Mine { units: vec![f], node: far }), votes, "{profile:?}: {order:?}");
        let order = crate::context::context_order(Some(&db), &view, HUMAN, &[f], theirs);
        assert!(!matches!(order, Some(Order::Mine { .. })), "{profile:?}: another seat's station");
        let takers = crate::context::takers(Some(&db), &view, &Order::Mine { units: vec![f], node: far });
        assert_eq!(takers == [f], votes, "{profile:?}");
    }
    // A station that takes no dilithium is no drop-off for a dilithium freighter.
    let mut sim = game(content(Profile::Sta2Classic, |u| {
        if u.odf == "fx_station" {
            u.freight_transfer = Some([Fixed::ZERO, n(10), Fixed::ZERO, Fixed::ZERO]);
        }
    }));
    let station = spawn(&mut sim, "fx_station", HUMAN, v(2400, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
    let db = std::sync::Arc::clone(sim.content.as_ref().unwrap());
    assert_eq!(crate::context::context_order(Some(&db), &sim.view(), HUMAN, &[f], station), None);
}

/// Step until `f` unloads (the station) or waits without a node (`None`), at most `steps`.
fn outcome(sim: &mut Sim, f: EntityId, steps: u32) -> Option<EntityId> {
    for _ in 0..steps {
        sim.step(&[]);
        match sim.economy.miners.get(f).map(|m| (m.phase, m.node)) {
            Some((Phase::Unloading, _)) => return sim.economy.docks.get(f).map(|t| t.station),
            Some((Phase::ToNode, node)) if node == EntityId::NONE => return None,
            None => return None,
            _ => {}
        }
    }
    panic!("neither docked nor waiting");
}

#[test]
fn roots_after_an_invalid_station_decides_again_every_step() {
    // No node: the nearest station is sought for one step only, then the freighter waits with
    // its full load (the engine forgets the station and its next step picks a node or waits).
    let (mut sim, f, _, far) = two_stations(Profile::Fo4, HUMAN, -1);
    mine(&mut sim, HUMAN, f, far);
    hand_over(&mut sim, far);
    let load = sim.economy.miners.get(f).unwrap().cargo;
    assert_eq!(outcome(&mut sim, f, 20_000), None);
    assert_eq!(sim.economy.miners.get(f).map(|m| m.cargo), Some(load), "the load stays aboard");
    // A node of the carried resource: it is picked, and the full hold unloads at the nearest.
    let (mut sim, f, near, far) = two_stations(Profile::Fo4, HUMAN, -1);
    spawn(&mut sim, "fx_moon", NEUTRAL, v(1800, 0));
    mine(&mut sim, HUMAN, f, far);
    hand_over(&mut sim, far);
    assert_eq!(outcome(&mut sim, f, 20_000), Some(near));
}

#[test]
fn a_damaged_freighter_on_an_own_starbase_that_repairs_votes_mine() {
    let mut sim = game(content(Profile::Sta2Classic, |u| {
        if u.odf == "fx_station" {
            u.repair.repair_facility = Some(true);
        }
    }));
    let station = spawn(&mut sim, "fx_station", HUMAN, v(2400, 0));
    let f = spawn(&mut sim, "fx_miner", HUMAN, v(2000, 0));
    let u = sim.units.get_mut(f).unwrap();
    u.hull[0] = u.hull[1] / Fixed::from_int(2);
    let db = std::sync::Arc::clone(sim.content.as_ref().unwrap());
    // The freighter's own action on a drop-off comes first, as the engine's does.
    assert_eq!(crate::context::context_order(Some(&db), &sim.view(), HUMAN, &[f], station), Some(Order::Mine { units: vec![f], node: station }));
}

/// The station unloads a freighter in its own update: one held by a temporal weapon takes nothing in meanwhile.
#[test]
fn a_paused_station_does_not_unload() {
    for profile in [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4] {
        let (mut sim, f, near, _) = two_stations(profile, HUMAN, 40);
        mine(&mut sim, HUMAN, f, near);
        assert_eq!(unloads_at(&mut sim, f, 3000), Some(near), "{profile:?}");
        let load = sim.economy.cargo(f);
        let run = |sim: &mut Sim| for _ in 0..5 { sim.step(&[]); };
        let mut free = sim.clone();
        run(&mut free);
        assert_ne!(free.economy.cargo(f), load, "{profile:?}: unloads when free");
        sim.specials.hold_stasis_for_test(near, sim.clock + 5);
        run(&mut sim);
        assert_eq!(sim.economy.cargo(f), load, "{profile:?}");
        run(&mut sim);
        assert_ne!(sim.economy.cargo(f), load, "{profile:?}: goes on afterwards");
    }
}

/// A station that becomes a derelict or is decommissioned while a freighter flies to it sends that one to the other.
#[test]
fn a_station_closed_to_freight_is_passed_over() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        for recycled in [false, true] {
            let (mut sim, f, near, far) = two_stations(profile, HUMAN, -1);
            let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(1900, 0));
            mine(&mut sim, HUMAN, f, moon);
            sim.step(&[]);
            assert_eq!(sim.economy.docks.get(f).map(|t| t.station), Some(near), "{profile:?}");
            if recycled {
                assert!(sim.apply_decommission(HUMAN, &[near], None), "{profile:?}");
            } else {
                sim.subsystems.edit(near, |r| r.derelict = true);
            }
            sim.step(&[]);
            assert!(sim.units.contains(near), "{profile:?}");
            assert_eq!(sim.economy.docks.get(f).map(|t| t.station), Some(far), "{profile:?}, recycled {recycled}");
        }
    }
}

#[test]
fn a_station_that_becomes_a_derelict_stops_unloading() {
    for profile in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4, Profile::Native] {
        let (mut sim, f, near, far) = two_stations(profile, HUMAN, -1);
        let moon = spawn(&mut sim, "fx_moon", NEUTRAL, v(1900, 0));
        mine(&mut sim, HUMAN, f, moon);
        assert_eq!(unloads_at(&mut sim, f, 20_000), Some(near), "{profile:?}");
        sim.subsystems.edit(near, |r| r.derelict = true);
        sim.step(&[]);
        assert_eq!(sim.economy.docks.get(f).map(|t| t.station), Some(far), "{profile:?}");
    }
}
