//! Yard repair on installed Armada data. See docs/GATED_TESTS.md.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3, TICK_HZ};
use sta_sim::command::{Command, CommandKind, Edit, Order, Target};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};
use sta_testkit::Kind;

#[test]
fn armada_ii_stock_shipyard_repairs_a_damaged_ship() {
    let Some(db) = installed(Kind::StockSecond, Profile::Sta2Classic) else { return };
    assert!(db.unit(db.key("fyard").unwrap()).unwrap().animates_repair(db.profile()));
    assert!(!db.unit(db.key("byard").unwrap()).unwrap().animates_repair(db.profile()));
    for yard in ["fyard", "fyard2", "cyard", "cyard2", "byard", "byard2", "kyard", "kyard2", "ryard", "ryard2"] {
        check_repair(db.clone(), yard);
    }
}

#[test]
fn armada_i_stock_shipyard_repairs_a_damaged_ship() {
    let Some(db) = installed(Kind::FirstGame, Profile::Sta1Classic) else { return };
    check_repair(db, "fyard");
}

fn installed(kind: Kind, profile: Profile) -> Option<Arc<ContentDb>> {
    let vfs = sta_testkit::install_with_mod(kind)?.mount()?;
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load(&vfs, &index).unwrap();
    assert_eq!(db.profile(), profile);
    Some(Arc::new(db))
}

fn check_repair(db: Arc<ContentDb>, yard_name: &str) {
    let yard_def = db.key(yard_name).expect("stock shipyard");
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
    let heading = (Fixed::ONE, Fixed::ZERO);
    let yard = sim.spawn_def(yard_def, player, Vec3::ZERO, heading).unwrap();
    let ship = sim.spawn_def(ship_def, player, Vec3 { x: Fixed::from_int(-600), ..Vec3::ZERO }, heading).unwrap();
    assert!(sta_sim::context::repair_yard_for(&db, &sim.view(), player, yard));
    assert!(sta_sim::context::context_order(Some(&db), &sim.view(), player, &[ship], yard).is_none(),
        "a healthy ship never enters the repair queue");

    let max_hull = sim.view().unit(ship).unwrap().hull[1];
    let damaged = max_hull / Fixed::from_int(2);
    let rally = Vec3 { x: Fixed::from_int(450), z: Fixed::from_int(350), ..Vec3::ZERO };
    let a2 = db.profile() == Profile::Sta2Classic;
    if a2 {
        let result = sim.step(&[Command { player, seq: 20, kind: CommandKind::Order(Order::Rally { builders: vec![yard], at: Target::Point(rally) }) }]);
        assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { seq: 20, .. })), "{yard_name} rally");
    }
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Hull(ship, damaged)) }]);
    // Passive hull regeneration continues en route. Step the identical
    // damaged craft without an order to isolate the yard's contribution.
    let mut passive = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
    passive.step(&[]);
    let order = sta_sim::context::context_order(Some(&db), &sim.view(), player, &[ship], yard).expect("right click on a repair yard");
    assert!(matches!(order, Order::Repair { yard: Some(id), .. } if id == yard));
    let result = sim.step(&[Command { player, seq: 1, kind: CommandKind::Order(order) }]);
    assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { seq: 1, .. })));
    assert_eq!(sim.repairs().yard_of(ship), Some(yard));
    let mut saw_docked = false;
    let mut saved = None;
    for _ in 0..120 * TICK_HZ {
        sim.step(&[]);
        let view = sim.view();
        let docked = view.unit(yard).unwrap().flags.contains(sta_sim::view::UnitFlags::DOCKED);
        passive.step(&[]);
        if !saw_docked {
            assert_eq!(view.unit(ship).unwrap().hull, passive.view().unit(ship).unwrap().hull,
                "{yard_name}: service starts after alignment");
        }
        if a2 && docked && !saw_docked {
            let unit = view.unit(ship).unwrap();
            let station = db.unit(yard_def).unwrap();
            let craft = db.unit(ship_def).unwrap();
            let attachment = station.repair_attachment.expect("installed repair node");
            let bounds = craft.repair_bounds.expect("installed hull bounds");
            let scaled = sta_content::repair_geometry::scale_position;
            let offset = sta_sim::repair::a2_dock_offset(sta_sim::repair::repair_side(db.profile(), station), attachment.axes[2],
                sta_sim::repair::DockBounds { min: scaled(bounds.min, craft.scale), max: scaled(bounds.max, craft.scale) },
                craft.radius, false).unwrap();
            let root = scaled(attachment.origin, station.scale);
            // The yard is facing world +X: local (x, y, z) maps to (z, y, -x).
            assert_eq!(unit.pos, Vec3 { x: root.z + offset.z, y: root.y + offset.y, z: -(root.x + offset.x) }, "{yard_name}");
            let forward = attachment.axes[2];
            let magnitude = (forward.z * forward.z + forward.x * forward.x).sqrt();
            assert!((unit.heading.0 - forward.z / magnitude).abs() < Fixed::from_f64(0.0001), "{yard_name}");
            assert!((unit.heading.1 + forward.x / magnitude).abs() < Fixed::from_f64(0.0001), "{yard_name}");
        }
        if docked && !saw_docked {
            saved = Some(Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap());
        } else if let Some(loaded) = &mut saved {
            loaded.step(&[]);
            assert_eq!(sim.digest(), loaded.digest(), "{yard_name} after saving at the dock");
        }
        saw_docked |= docked;
        // The queue releases the ship before the controlled departure ends.
        if sim.repairs().is_empty() && sim.unit(ship).unwrap().target.is_none() { break; }
    }
    assert!(sim.repairs().is_empty(), "{yard_name}: {:?}", sim.view().unit(ship));
    let unit = sim.view().unit(ship).unwrap().clone();
    assert_eq!(unit.hull, [max_hull, max_hull]);
    assert!(passive.view().unit(ship).unwrap().hull[0] < max_hull, "{yard_name}: yard beat passive repair");
    assert!(saw_docked, "{yard_name}: reached the repair attachment");
    assert!(!sim.view().unit(yard).unwrap().flags.contains(sta_sim::view::UnitFlags::DOCKED));
    if a2 {
        assert!((unit.pos.x - rally.x).abs() < Fixed::from_int(60) && (unit.pos.z - rally.z).abs() < Fixed::from_int(60),
            "{yard_name}: reached the rally {rally:?} from {unit:?}");
    }
}
