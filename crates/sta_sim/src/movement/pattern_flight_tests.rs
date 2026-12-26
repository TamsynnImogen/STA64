//! Ships flying an ordered attack pattern keep flying it (#2873). Invented classes and numbers.

use std::sync::Arc;

use sta_content::{BorgFlight, BorgLinear, ContentDb, FlightControl, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TICK_HZ, TeamId, Vec3};

use super::approach_tests::db;
use crate::command::{AttackMode, Command, CommandKind, Order};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

const PROFILES: [Profile; 4] = [Profile::Sta2Classic, Profile::Fo3, Profile::FleetOps4, Profile::Fo4];
const MODES: [AttackMode; 3] = [AttackMode::FlyBy, AttackMode::Circle, AttackMode::Cloverleaf];
const AHEAD: (Fixed, Fixed) = (Fixed::ZERO, Fixed::ONE);
/// Half the width of the map.
const EDGE: i32 = 3000;

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

fn v(x: i32, z: i32) -> Vec3 {
    Vec3 { x: n(x), y: Fixed::ZERO, z: n(z) }
}

/// [`db`] with attackers whose `tooCloseToTurn` is wider than the way to the next point of the
/// curve round the small target, one of them with Borg flight, and a station.
fn stage(profile: Profile) -> Arc<ContentDb> {
    let base = db(profile, Some(1100));
    let mut b = ContentDb::builder().profile(profile).features(base.features().clone());
    for w in base.weapons() {
        b = b.weapon(w.clone());
    }
    for u in base.units() {
        let mut u = u.clone();
        if u.odf == "st_seer" {
            u.movement.too_close_to_turn = n(120);
            let mut borg = u.clone();
            borg.odf = "st_borg".into();
            borg.movement.control = FlightControl::Borg;
            let linear = BorgLinear { braccel_control_stiffness: n(4), front_back_inertia: n(5), too_slow_to_turn: n(4) };
            borg.movement.borg = Some(BorgFlight {
                sets: [linear, linear],
                max_rotation_speed: Fixed::from_f64(0.6),
                rotation_acceleration: Fixed::from_f64(2.5),
                rotation_stiffness: Fixed::from_f64(1.5),
            });
            b = b.unit(borg);
        }
        b = b.unit(u);
    }
    let mut dock = UnitDef::new("st_dock", "starbase");
    dock.radius = n(120);
    dock.hull = n(100_000);
    Arc::new(b.unit(dock).build().expect("consistent").with_rules(base.rules().clone()))
}

struct Scene {
    foe: &'static str,
    ship: &'static str,
    ships: i32,
    at: Vec3,
    target: Vec3,
    dock: Option<Vec3>,
    search: bool,
}

/// An open stage with a single ship on a manual attack.
fn open(ship: &'static str) -> Scene {
    Scene { foe: "st_target", ship, ships: 1, at: v(0, 0), target: v(60, 300), dock: None, search: false }
}

/// The longest any ship stood still, in ticks, in the minute after its first 15 seconds.
fn longest_stand(profile: Profile, mode: Option<AttackMode>, scene: &Scene) -> u32 {
    let db = stage(profile);
    let seat = |id| PlayerSetup { id: PlayerId(id), team: TeamId(id), race: "st".into(), control: Control::Idle };
    let map = MapDef { bounds: (v(-EDGE, -EDGE), v(EDGE, EDGE)), ..MapDef::empty() };
    let mut sim = Sim::from_setup(&GameSetup { seed: 5, map: Arc::new(map), content: db.clone(), players: vec![seat(1), seat(2)], options: GameOptions::default() });
    let mut spawn = |odf: &str, owner, at| sim.spawn_def(db.key(odf).unwrap(), PlayerId(owner), at, AHEAD).unwrap();
    let units: Vec<EntityId> = (0..scene.ships).map(|k| spawn(scene.ship, 1, Vec3 { x: scene.at.x + n(60 * k), ..scene.at })).collect();
    let target = spawn(scene.foe, 2, scene.target);
    if let Some(at) = scene.dock {
        spawn("st_dock", 1, at);
    }
    let attack = if scene.search { Order::SearchAndDestroy { units: units.clone() } } else { Order::Attack { units: units.clone(), target } };
    let orders: Vec<Command> = mode.map(|mode| Order::AttackMode { units: units.clone(), mode }).into_iter().chain([attack])
        .enumerate().map(|(seq, order)| Command { player: PlayerId(1), seq: seq as u32, kind: CommandKind::Order(order) }).collect();
    sim.step(&orders);
    let (mut still, mut longest) = (vec![0u32; units.len()], 0);
    for tick in 0..75 * TICK_HZ {
        let before: Vec<Vec3> = units.iter().map(|&id| sim.unit(id).unwrap().pos).collect();
        sim.step(&[]);
        for (k, &id) in units.iter().enumerate() {
            let at = sim.unit(id).unwrap().pos;
            let moved = (at.x - before[k].x).abs() + (at.z - before[k].z).abs();
            still[k] = if moved < Fixed::from_f64(0.05) && tick >= 15 * TICK_HZ { still[k] + 1 } else { 0 };
            longest = longest.max(still[k]);
        }
        assert_eq!(sim.weapons.attack_of(units[0]), Some(target), "{profile:?} {mode:?}: the attack goes on");
    }
    longest
}

fn flies_on(scene: &Scene, modes: &[AttackMode]) {
    for profile in PROFILES {
        for &mode in modes {
            let stood = longest_stand(profile, Some(mode), scene);
            assert!(stood < 2 * TICK_HZ, "{profile:?} {mode:?} {}: stood {stood} ticks", scene.ship);
        }
    }
}

/// The next point of the curve lies nearer than `tooCloseToTurn`: the ship steers at it and does
/// not arrive there, whether ordered to attack or to search and destroy.
#[test]
fn a_circle_or_cloverleaf_round_a_small_target_never_arrives() {
    for search in [false, true] {
        flies_on(&Scene { search, ..open("st_seer") }, &[AttackMode::Circle, AttackMode::Cloverleaf]);
        flies_on(&Scene { search, ..open("st_borg") }, &[AttackMode::Circle, AttackMode::Cloverleaf]);
    }
}

/// Where the map ends inside the pattern, the ship goes on with a point farther along it.
#[test]
fn a_pattern_in_a_map_corner_flies_on() {
    let corner = Scene { at: v(EDGE - 160, EDGE - 550), target: v(EDGE - 100, EDGE - 100), ..open("st_seer") };
    flies_on(&corner, &MODES);
}

/// A station inside the circle is flown round.
#[test]
fn a_circle_beside_a_station_flies_on() {
    flies_on(&Scene { dock: Some(v(200, 330)), ..open("st_seer") }, &[AttackMode::Circle, AttackMode::Cloverleaf]);
}

#[test]
fn a_group_with_a_pattern_flies_on() {
    flies_on(&Scene { ships: 4, ..open("st_seer") }, &MODES);
}

/// Without an ordered pattern a ship in range still stands and fires.
#[test]
fn a_ship_without_a_pattern_stands_and_fires() {
    for profile in PROFILES {
        for search in [false, true] {
            assert_eq!(longest_stand(profile, None, &Scene { search, ..open("st_seer") }), 60 * TICK_HZ, "{profile:?}");
        }
    }
}

/// A target as wide as a station, or one with a station right beside it, leaves no open point inside
/// the circle: the ship flies along the edge.
#[test]
fn a_pattern_round_a_station_flies_on() {
    flies_on(&Scene { foe: "st_dock", target: v(0, 420), ..open("st_seer") }, &MODES);
}

/// A fly-by run ends where the ship came to a stand on it, at whatever speed it pushes, and only
/// there: not before it left its anchor, nor while it moves.
#[test]
fn a_flyby_run_ends_where_the_ship_stands() {
    use super::approach::FlyByRun;
    let run = FlyByRun { target: EntityId(9), anchor: v(0, 0), side: true, last: v(0, 400) };
    assert_eq!(run.after_a_stand(v(0, 400)), FlyByRun { anchor: v(0, 400), side: false, ..run });
    assert_eq!(run.after_a_stand(v(0, 401)), FlyByRun { last: v(0, 401), ..run }, "still moving");
    let started = FlyByRun { last: v(0, 20), ..run };
    assert_eq!(started.after_a_stand(v(0, 20)), started, "not under way yet");
}
