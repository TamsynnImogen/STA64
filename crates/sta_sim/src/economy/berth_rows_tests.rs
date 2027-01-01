//! The berth and trade parts of the mission rows (#2028 batch R2): who holds a transfer berth,
//! its line, the trade docking phase and the awaited Ferengi trader. Made-up names; the dock
//! state is written by hand (the docking itself is tested with the economy).

use std::collections::BTreeMap;

use sta_core::{Fixed, PlayerId, Vec3};

use super::super::{Miner, Phase as MinerPhase};
use super::*;
use crate::view::ProducerRow;
use crate::world::Entity;

fn units<const N: usize>() -> (Entities, [EntityId; N]) {
    let mut units = Entities::default();
    let def = sta_content::UnitDef::new("b_any", "freighter");
    let features = sta_content::Profile::Sta2Classic.features();
    let ids = std::array::from_fn(|i| {
        let at = Vec3::from_f32([i as f32 * 100.0, 0.0, 0.0]);
        units.spawn(Entity::from_def(&def, &features, PlayerId(0), at, (Fixed::ZERO, Fixed::ONE)))
    });
    (units, ids)
}

fn miner(phase: MinerPhase) -> Miner {
    Miner { node: EntityId(99), res: 0, cargo: Fixed::ZERO, unloaded: Fixed::ZERO, phase }
}

fn rows(eco: &Economy, units: &Entities) -> BTreeMap<EntityId, ProducerRow> {
    let mut rows = BTreeMap::new();
    eco.fill_berth_rows(units, &mut rows);
    rows
}

#[test]
fn the_craft_at_the_berth_comes_first_then_the_line_by_the_tick_it_joined() {
    let (units, [station, a, b, c, d]) = units();
    let mut eco = Economy::default();
    for (id, phase, joined) in [(b, MinerPhase::ToDock, Some(3)), (a, MinerPhase::Unloading, Some(5)), (c, MinerPhase::ToDock, None)] {
        eco.miners.insert(id, miner(phase));
        eco.docks.insert(id, dock::Ticket { station, joined, motion: None });
    }
    eco.traders.insert(d, Merchant { dock: Some(Dock { station, joined: Some(4), phase: None }), ..Merchant::default() });
    let rows = rows(&eco, &units);
    let row = &rows[&station];
    assert_eq!(row.docked, Some(a), "the unloading freighter holds the berth");
    assert_eq!(row.dock_line, [a, b, d], "then by join tick; one still on its way is not in line");
    assert_eq!(row.docking_state, 0, "no trader at the berth");
}

#[test]
fn a_trade_berth_reports_its_phase_and_the_ferengi_it_awaits() {
    let (units, [station, trader, ferengi]) = units();
    for (phase, state) in [(Phase::Load, 1), (Phase::Unload, 2)] {
        let mut eco = Economy::default();
        eco.traders.insert(trader, Merchant { route: Some(Route::Goods), dock: Some(Dock { station, joined: Some(1), phase: Some(phase) }), ..Merchant::default() });
        eco.traders.insert(ferengi, Merchant { destination: Some(station), route: Some(Route::Visiting), ..Merchant::default() });
        let rows = rows(&eco, &units);
        let row = &rows[&station];
        assert_eq!((row.docked, row.docking_state, row.ferengi), (Some(trader), state, Some(ferengi)), "{phase:?}");
    }
}

/// The visit's end shows for one update; then the berth reads empty while the trader still drives
/// clear of it.
#[test]
fn a_finished_trade_visit_reads_exit_once_and_then_an_empty_berth() {
    let (units, [station, trader]) = units();
    let mut eco = Economy::default();
    let leaving = Dock { station, joined: Some(1), phase: Some(Phase::Depart(Vec3::ZERO)) };
    eco.traders.insert(trader, Merchant { dock: Some(leaving), ..Merchant::default() });
    eco.trade_exits = vec![(station, trader)];
    let ended = rows(&eco, &units);
    let row = &ended[&station];
    assert_eq!((row.docked, row.docking_state, &row.dock_line[..]), (Some(trader), 3, &[trader][..]));
    eco.trade_exits.clear();
    assert!(rows(&eco, &units).get(&station).is_none_or(|row| row.docked.is_none() && row.docking_state == 0 && row.dock_line.is_empty()));
}
