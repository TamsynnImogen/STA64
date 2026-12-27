//! Install-gated (`STA64_TEST_A2_STOCK_INSTALL`): every stock Armada II smooth craft whose physics
//! file sets the pitch keys and which has engines climbs to a point above it by its pitch servo, banks in the turn,
//! arrives at the point's height, and flies the same across a snapshot. Nothing from the install
//! is pinned here. Craft explicitly authored without engines must remain still.

use std::{path::Path, sync::Arc};

use sta_content::{ContentDb, MapDef, OdfIndex, Profile};
use sta_core::{Fixed, PlayerId, TICK_HZ, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

#[test]
fn stock_smooth_craft_pitch_bank_and_arrive_at_height() {
    let Ok(root) = std::env::var("STA64_TEST_A2_STOCK_INSTALL") else { return };
    let vfs = sta_vfs::Vfs::mount_install(Path::new(&root), None).unwrap();
    let (index, _) = OdfIndex::build(&vfs);
    let (db, _) = ContentDb::load_as(&vfs, Profile::Sta2Classic, &index).unwrap();
    let db = Arc::new(db);
    let pitched: Vec<_> = db.units()
        .filter(|d| d.class.0 == "craft" && d.movement.max_speed > Fixed::ZERO)
        .filter(|d| d.movement.attitude.is_some_and(|a| a.pitch.is_some()))
        .map(|d| d.key)
        .collect();
    assert!(!pitched.is_empty(), "stock smooth craft set the pitch keys");
    let mut powered = 0;
    for key in pitched {
        let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "test".into(), control: Control::Human };
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default(),
        });
        let start = Vec3::from_f32([4000.0, 0.0, 4000.0]);
        let ship = sim.spawn_def(key, PlayerId(0), start, (Fixed::ZERO, Fixed::ONE)).unwrap();
        let goal = Vec3::from_f32([3000.0, 150.0, 5500.0]);
        let order = Command { player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Move { units: vec![ship], to: goal, queue: false, mode: None }) };
        sim.step(&[order]);
        let (mut climbed, mut banked) = (false, false);
        let mut twin = None;
        for t in 0..(90 * TICK_HZ) {
            WorldSource::step(&mut sim, &[]);
            if let Some([pitch, bank]) = sim.view().appearance.attitude(ship) {
                climbed |= pitch > Fixed::ZERO;
                banked |= bank != Fixed::ZERO;
            }
            if t == 2 * TICK_HZ {
                twin = Some(Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap());
            }
            if let Some(twin) = &mut twin && t > 2 * TICK_HZ {
                twin.step(&[]);
                assert_eq!(twin.digest(), sim.digest(), "{}: tick {t}", db.unit(key).unwrap().odf);
            }
        }
        let name = &db.unit(key).unwrap().odf;
        let u = sim.unit(ship).unwrap();
        if db.unit(key).unwrap().systems_absent & 1 != 0 {
            assert_eq!(sim.subsystem_state(ship, sta_sim::command::Subsystem::Engines).map(|s| s.0), Some(false), "{name}: absent engines stay offline");
            assert_eq!(u.pos, start, "{name}: an engineless craft must stay at its starting position");
            assert!(!climbed && !banked, "{name}: an engineless craft must stay level");
            continue;
        }
        powered += 1;
        assert!(climbed, "{name}: pitched up");
        let turns = db.unit(key).unwrap().movement.attitude.unwrap().roll_coupling != Fixed::ZERO;
        assert_eq!(banked, turns, "{name}: banks only with a coupling");
        assert!((u.pos.y - goal.y).abs() < Fixed::from_int(10), "{name}: at height {}", u.pos.y.to_f32());
    }
    assert!(powered > 0, "the install exercised powered smooth flight");
}
