//! Yard repair on installed Armada data. See docs/GATED_TESTS.md.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3, TICK_HZ};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};
use sta_testkit::Kind;

#[test]
fn armada_ii_stock_shipyard_repairs_a_damaged_ship() {
    check_repair(Kind::StockSecond, Profile::Sta2Classic);
}

#[test]
fn armada_i_stock_shipyard_repairs_a_damaged_ship() {
    check_repair(Kind::FirstGame, Profile::Sta1Classic);
}

fn check_repair(kind: Kind, profile: Profile) {
    let Some(vfs) = sta_testkit::install_with_mod(kind).and_then(|install| install.mount()) else { return };
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), profile);
    let db = Arc::new(db);
    let yard_def = db.key("fyard").expect("Federation shipyard");
    let ship_def = db.key("fscout").expect("Federation scout");
    let player = PlayerId(0);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "fed".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 11,
        map: Arc::new(MapDef::empty()),
        content: db.clone(),
        players: vec![seat(0), seat(1)],
        options: GameOptions::default(),
    });
    let heading = (Fixed::ZERO, Fixed::ONE);
    let yard = sim.spawn_def(yard_def, player, Vec3::ZERO, heading).unwrap();
    let ship = sim.spawn_def(ship_def, player, Vec3 { z: Fixed::from_int(600), ..Vec3::ZERO }, heading).unwrap();
    assert!(sta_sim::context::repair_yard_for(&db, &sim.view(), player, yard));
    assert!(sta_sim::context::context_order(Some(&db), &sim.view(), player, &[ship], yard).is_none(),
        "a healthy ship never enters the repair queue");

    let max_hull = sim.view().unit(ship).unwrap().hull[1];
    let damaged = max_hull / Fixed::from_int(2);
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Hull(ship, damaged)) }]);
    let order = sta_sim::context::context_order(Some(&db), &sim.view(), player, &[ship], yard).expect("right click on a repair yard");
    assert!(matches!(order, Order::Repair { yard: Some(id), .. } if id == yard));
    let result = sim.step(&[Command { player, seq: 1, kind: CommandKind::Order(order) }]);
    assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { seq: 1, .. })));
    assert_eq!(sim.repairs().yard_of(ship), Some(yard));
    for _ in 0..120 * TICK_HZ {
        sim.step(&[]);
        if sim.repairs().yard_of(ship).is_none() { break; }
    }
    assert!(sim.repairs().yard_of(ship).is_none(), "{:?}", sim.view().unit(ship));
    assert_eq!(sim.view().unit(ship).unwrap().hull, [max_hull, max_hull]);
}
