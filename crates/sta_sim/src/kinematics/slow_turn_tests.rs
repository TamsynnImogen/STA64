//! Ships whose `pathLeadDistance` is short beside their turning circle carry out their move orders.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, UnitDef};
use sta_core::{Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use crate::command::{Command, CommandKind, Edit, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// The lead of a physics file without the key, about.
const SHORT: f64 = 5.5;

/// Seconds until a ship at rest, nose along +z, ends its order to `to`, and how far from it; `None` after a minute.
fn flight(profile: Profile, radius: i32, turn: f32, lead: f64, to: (i32, i32)) -> Option<(u32, f32)> {
    let mut def = UnitDef::new("fx_ship", "craft");
    def.race = "fx".into();
    def.hull = Fixed::from_int(100);
    def.radius = Fixed::from_int(radius);
    def.movement = MoveStats {
        path_lead: Fixed::from_f64(lead),
        too_close_to_turn: Fixed::from_int(12),
        ..MoveStats::from_f32(80.0, 1.0, turn, 1.0, 1.0)
    };
    let db = ContentDb::builder().profile(profile).features(profile.features()).unit(def).build().unwrap();
    let key = db.key("fx_ship").unwrap();
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human };
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(db),
        players: vec![seat],
        options: GameOptions::default(),
    });
    let id = sim.units.next_id();
    let spawn = Edit::Spawn { odf: key, player: PlayerId(0), pos: Vec3::ZERO, heading: (Fixed::ZERO, Fixed::ONE) };
    sim.step(&[Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(spawn) }]);
    let to = Vec3 { x: Fixed::from_int(to.0), y: Fixed::ZERO, z: Fixed::from_int(to.1) };
    let order = Order::Move { units: vec![id], to, queue: false, mode: None };
    sim.step(&[Command { player: PlayerId(0), seq: 1, kind: CommandKind::Order(order) }]);
    for tick in 0..60 * TICK_HZ {
        sim.step(&[]);
        let u = sim.unit(id).unwrap();
        if u.target.is_none() {
            let (dx, dz) = (to.x - u.pos.x, to.z - u.pos.z);
            return Some((tick / TICK_HZ, (dx * dx + dz * dz).sqrt().to_f32()));
        }
    }
    None
}

const FAMILY: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const GOALS: [(i32, i32); 6] = [(0, 600), (600, 0), (-600, 0), (425, -425), (0, -600), (130, 0)];

/// The bounding radius and ten units count where the lead is shorter: such a ship flies as one with that lead.
#[test]
fn a_ship_without_a_lead_steers_its_radius_and_ten_ahead() {
    for profile in FAMILY {
        for to in GOALS {
            let short = flight(profile, 40, 1.0, SHORT, to);
            assert_eq!(short, flight(profile, 40, 1.0, 50.0, to), "{profile:?} to {to:?}");
            assert!(short.is_some_and(|(_, left)| left < 13.0), "{profile:?} to {to:?}: {short:?}");
        }
    }
}

/// A turning circle wider than lead and radius: without STA64's floor the ship stands before every goal beside or
/// behind it.
#[test]
fn a_ship_with_a_wide_turning_circle_sets_off() {
    for profile in FAMILY {
        for turn in [0.1, 0.3] {
            for to in GOALS {
                let end = flight(profile, 5, turn, SHORT, to);
                assert!(end.is_some_and(|(_, left)| left < 13.0), "{profile:?}, turn {turn}, to {to:?}: {end:?}");
            }
        }
    }
}
