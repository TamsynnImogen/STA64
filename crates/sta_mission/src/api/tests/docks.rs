//! The mining and trading station, shipyard and repair ship names of MMM's loader (#2028 batch
//! R2, part 2), as the Roots loader (`mmm_loader.dll`, read from its source and binary, static)
//! gives them. Made-up names; the station rows are written into the view by hand (the sim side is
//! tested in `sta_sim`: `production::script`, `economy::trade`, `repair`).

use sta_content::{ContentDb, LaunchPoint, MapDef, Profile, UnitDef};
use sta_sim::view::ProducerRow;

use super::*;

struct Scene {
    rt: MissionRuntime,
    /// mine, market, yard, rship, hauler, boat
    ids: [EntityId; 6],
}

fn unit(name: &str, class: &str, radius: i32) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = Fixed::from_int(100);
    d.radius = Fixed::from_int(radius);
    d
}

fn scene() -> Scene {
    let mut mine = unit("d_mine", "mining", 50);
    mine.free_unit = Some("d_hauler".into());
    mine.freight_transfer = Some([5, 0, 7, 0].map(Fixed::from_int));
    mine.dock = Some(LaunchPoint {
        offset: (Fixed::ZERO, Fixed::from_int(10)),
        height: Fixed::ZERO,
        dir: (Fixed::ZERO, Fixed::ONE),
        clear: Fixed::ZERO,
        node: Some("dock".into()),
    });
    let db = Arc::new(
        ContentDb::builder()
            .profile(Profile::Fo4)
            .unit(mine)
            .unit(unit("d_market", "trading_station", 50))
            .unit(unit("d_yard", "shipyard", 100))
            .unit(unit("d_rship", "repairship", 10))
            .unit(unit("d_hauler", "freighter", 5))
            .unit(unit("d_boat", "craft", 10))
            .build()
            .unwrap(),
    );
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = ["d_mine", "d_market", "d_yard", "d_rship", "d_hauler", "d_boat"].map(|odf| {
        let at = Vec3::from_f32([db.key(odf).unwrap().0 as f32 * 500.0, 0.0, 0.0]);
        sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), at, (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let [mine, market, yard, rship, hauler, boat] = ids;
    let mut view = (*sim.view()).clone();
    view.producer_rows = vec![
        ProducerRow { id: mine, docked: Some(hauler), dock_line: vec![hauler, boat], ..ProducerRow::default() },
        ProducerRow { id: market, docked: Some(boat), dock_line: vec![boat], docking_state: 2, ferengi: Some(boat), ..ProducerRow::default() },
        ProducerRow { id: yard, repairing: Some(boat), repair_line: vec![boat, hauler], ..ProducerRow::default() },
        ProducerRow { id: rship, repair_target: Some(boat), ..ProducerRow::default() },
    ];
    view.producer_rows.sort_by_key(|r| r.id);
    let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "function U(odf) return EntityFinder(function(e) return e.odf == odf .. '.odf' end):findOne() end",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    Scene { rt, ids }
}

fn counted(rt: &MissionRuntime, name: &str) -> bool {
    rt.unsupported().iter().any(|(k, _)| k.contains(name))
}

#[test]
fn a_mining_station_reads_its_berth_and_its_class_rates() {
    let s = scene();
    let [.., hauler, _] = s.ids;
    let read: (u32, bool, bool, f64, f64, f64, f64) = s.rt.eval(
        "local m, k = U('d_mine'), U('d_market')
         local r = m.transferRates
         return m.dockedShip.id, m.isShipDocked, k.isShipDocked, r.dilithium, r.metal, r.collectiveConnections, r.crew",
    ).unwrap();
    assert_eq!(read, (hauler.0, true, true, 5.0, 7.0, 7.0, 0.0));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
    s.rt.eval::<()>("local _ = U('d_yard').dockedShip").unwrap();
    assert!(counted(&s.rt, "dockedShip"), "a shipyard has no transfer berth in the loader");
    s.rt.eval::<()>("U('d_mine').transferRates.metal = 9").unwrap();
    assert!(counted(&s.rt, "transferRates.metal"), "class data: counted");
}

#[test]
fn a_mining_queue_lists_the_line_and_its_vectors_in_the_station_frame() {
    let s = scene();
    let [.., hauler, boat] = s.ids;
    let read: (i64, u32, u32, f64, f64, f64) = s.rt.eval(
        "local q = U('d_mine').miningQueue
         return q.size, q.entries[1].id, q.entries[2].id, q.direction.z, q.offset.z, q.endOffset.z",
    ).unwrap();
    // The berth 10 ahead, moved back 25 at a time until it clears the radius of 50; the line is
    // the diameters 10 and 20 long.
    assert_eq!(read, (2, hauler.0, boat.0, 1.0, -65.0, -95.0));
}

#[test]
fn a_shipyard_reads_the_ship_it_repairs_and_its_repair_line() {
    let s = scene();
    let [.., hauler, boat] = s.ids;
    let read: (u32, i64, u32, f64, f64) = s.rt.eval(
        "local y = U('d_yard'); local q = y.repairQueue
         return y.repairingShip.id, q.size, q.entries[2].id, q.offset.z, q.endOffset.z",
    ).unwrap();
    // No repair node: 1.5 radii ahead, already clear of the radius.
    assert_eq!(read, (boat.0, 2, hauler.0, 150.0, 120.0));
    s.rt.eval::<()>("local _ = U('d_rship').repairingShip").unwrap();
    assert!(counted(&s.rt, "repairingShip"), "a repair ship has no repair berth");
}

#[test]
fn a_trading_station_reads_its_docking_phase_and_the_ferengi_it_awaits() {
    let s = scene();
    let [.., boat] = s.ids;
    let read: (i64, bool, u32) = s.rt.eval(
        "local k = U('d_market')
         return k.dockingState, k.dockingState == TradingStation.DockingState.UnloadCargo, k.dockedFerengi.id",
    ).unwrap();
    assert_eq!(read, (2, true, boat.0));
    let states: (i64, i64, i64) = s.rt.eval("local d = TradingStation.DockingState; return d.JustDocked, d.LoadCargo, d.Exit").unwrap();
    assert_eq!(states, (0, 1, 3));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
    s.rt.eval::<()>("local _ = U('d_mine').dockingState").unwrap();
    assert!(counted(&s.rt, "dockingState"), "a mining station has no docking state");
}

#[test]
fn build_freighter_answers_the_pending_freighter_or_nil() {
    let mut s = scene();
    let [mine, ..] = s.ids;
    let read: (bool, bool) = s.rt.eval("return U('d_mine'):buildFreighter() ~= nil, U('d_market'):buildFreighter() == nil").unwrap();
    assert_eq!(read, (true, true), "the market's class names no freighter");
    let edits: Vec<_> = s.rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert!(matches!(edits[..], [CommandKind::Edit(Edit::BuildFreighter { station, .. })] if station == mine), "{edits:?}");
}

#[test]
fn a_repair_target_write_on_a_craft_is_a_one_shot_repair() {
    let mut s = scene();
    let [.., rship, hauler, boat] = s.ids;
    let read: u32 = s.rt.eval(
        "local r = U('d_rship')
         r.repairTarget = U('d_hauler'); r.repairTarget = U('d_yard')
         return r.repairTarget.id",
    ).unwrap();
    assert_eq!(read, boat.0, "the order's target stays what it was");
    let edits: Vec<_> = s.rt.take_commands().into_iter().map(|c| c.kind).collect();
    assert_eq!(edits, [CommandKind::Edit(Edit::RepairTarget(rship, hauler))], "a station is no craft: nothing");
    s.rt.eval::<()>("U('d_rship').repairTarget = 3").unwrap();
    assert!(counted(&s.rt, "repairTarget"));
    let stored: f64 = s.rt.eval("local b = U('d_boat'); b.repairTarget = 4; return b.repairTarget").unwrap();
    assert_eq!(stored, 4.0, "a name the class does not have is kept on the handle");
}
