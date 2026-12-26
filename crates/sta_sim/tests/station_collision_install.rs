//! Station clearance on installed game data. See docs/GATED_TESTS.md.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, OdfIndex};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Order};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};
use sta_testkit::Kind;

#[test]
fn ships_clear_friendly_stations_in_armada_and_fleet_operations() {
    for kind in [Kind::FirstGame, Kind::StockSecond, Kind::ModFamily] {
        let Some(vfs) = sta_testkit::install_with_mod(kind).and_then(|install| install.mount()) else {
            continue;
        };
        let (index, _) = OdfIndex::build(&vfs);
        let (content, _) = ContentDb::load(&vfs, &index).unwrap();
        let profile = content.profile();
        let (station, ship) = match profile {
            sta_content::Profile::Sta1Classic | sta_content::Profile::Sta2Classic => ("fbase", "fscout"),
            sta_content::Profile::Fo4 | sta_content::Profile::FleetOps4 => ("fed_outposty", "fed_venture"),
            _ => continue,
        };
        // An install without its mod has the profile but not the mod's craft.
        let (Some(station_def), Some(ship_def)) = (content.key(station), content.key(ship)) else {
            println!("SKIP: {profile:?} without the station or the ship of this test");
            continue;
        };
        let radius = |id| content.unit(id).unwrap().radius;
        let clearance = (radius(station_def) + radius(ship_def)) * Fixed::from_f64(0.75);
        assert!(clearance > Fixed::ZERO, "{profile:?} has model bounds");
        let start = Vec3 { z: Fixed::from_int(-1500), ..Vec3::ZERO };
        let end = Vec3 { z: -start.z, ..start };
        let heading = (Fixed::ZERO, Fixed::ONE);
        let player = PlayerId(1);
        let players = vec![PlayerSetup {
            id: player,
            team: TeamId(1),
            race: "fed".into(),
            control: Control::Human,
        }];
        let mut sim = Sim::from_setup(&GameSetup {
            seed: 11,
            map: Arc::new(MapDef::empty()),
            content: Arc::new(content),
            players,
            options: GameOptions::default(),
        });
        let station = sim.spawn_def(station_def, player, Vec3::ZERO, heading).unwrap();
        let ship = sim.spawn_def(ship_def, player, start, heading).unwrap();
        let result = sim.step(&[Command {
            player,
            seq: 1,
            kind: CommandKind::Order(Order::Move { units: vec![ship], to: end, queue: false, mode: None }),
        }]);
        assert!(!result.events.iter().any(|event| matches!(event, SimEvent::Rejected { .. })));

        let distance = |a: Vec3, b: Vec3| {
            let (x, z) = (a.x - b.x, a.z - b.z);
            (x * x + z * z).sqrt()
        };
        let mut closest = distance(start, Vec3::ZERO);
        for _ in 0..3600 {
            sim.step(&[]);
            let pos = sim.unit(ship).unwrap().pos;
            closest = closest.min(distance(pos, Vec3::ZERO));
            if sim.unit(ship).unwrap().target.is_none() {
                break;
            }
        }
        assert_eq!(sim.unit(station).unwrap().pos, Vec3::ZERO);
        assert!(closest >= clearance - Fixed::ONE, "{profile:?}: clearance {clearance:?}, closest {closest:?}");
        let ship = sim.unit(ship).unwrap();
        let arrival = ship.stats.too_close_to_turn.max(Fixed::from_int(80));
        assert!(ship.target.is_none() && distance(ship.pos, end) <= arrival,
            "{profile:?}: stopped at {:?} with target {:?}", ship.pos, ship.target);
    }
}
