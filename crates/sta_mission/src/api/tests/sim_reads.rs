//! The Roots loader's getters that read the engine's fields (#2028 batch S1): `omega`, `hide`,
//! wormhole `link`, `expireOnClose`, `owner`, `deleteOnTransport` and `status`,
//! `player.useWormholes`, `getAmountTraded` and `UtritiumBall.owner` read the simulation, so a
//! value an Armada II call or the simulation set reads back too (read from the loader source and
//! the executables, static). Made-up names and values; the sim rows are written into the view by
//! hand (the sim side is tested in `sta_sim`: `script_reads_tests`).

use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_sim::command::WormholeEdit;
use sta_sim::mission_objects::{FieldKind, FieldRow};
use sta_sim::script_reads::{GateLinkRow, TradedRow};

use super::*;

struct Scene {
    rt: MissionRuntime,
    /// ship, gate a, gate b, lone gate, ball, stray ball
    ids: [EntityId; 6],
}

const NAMES: [&str; 6] = ["r_ship", "r_gate", "r_gate", "r_gate", "r_ball", "r_ball"];

fn unit(name: &str, class: &str) -> UnitDef {
    let mut d = UnitDef::new(name, class);
    d.hull = Fixed::from_int(100);
    d.radius = Fixed::from_int(10);
    d
}

/// A Roots database with a craft, three gates (a pair and an unpaired one) and two utritium balls;
/// `edit` writes the sim's rows into the view.
fn scene(edit: impl FnOnce(&mut WorldView, [EntityId; 6])) -> Scene {
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4)
        .unit(unit("r_ship", "craft")).unit(unit("r_gate", "wormhole_obj")).unit(unit("r_ball", "u_ball_obj"))
        .build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "zeta".into(), control: Control::Idle };
    let setup = GameSetup { seed: 3, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1), seat(2)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let ids = NAMES.map(|odf| sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap());
    let mut view = (*sim.view()).clone();
    edit(&mut view, ids);
    let cfg = MissionConfig { content: Some(db), view: Some(view), ..MissionConfig::default() };
    let rt = MissionRuntime::from_source_with(
        "missions/T.lua",
        "ALL = EntityFinder():find(); SHIP, A, B, LONE, BALL, STRAY = ALL[1], ALL[2], ALL[3], ALL[4], ALL[5], ALL[6]",
        1,
        cfg,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    Scene { rt, ids }
}

fn edits(rt: &mut MissionRuntime) -> Vec<Edit> {
    rt.take_commands().into_iter().filter_map(|c| match c.kind {
        CommandKind::Edit(e) => Some(e),
        _ => None,
    }).collect()
}

#[test]
fn omega_reads_the_turn_rate_the_sim_keeps() {
    let mut s = scene(|v, [ship, ..]| v.script_reads.turn_rates = vec![(ship, Fixed::from_f64(-0.25))]);
    // The yaw as the setter takes it; no pitch or roll rate.
    let read: (f64, f64, f64) = s.rt.eval("local w = SHIP.omega; return w.x, w.y, w.z").unwrap();
    assert_eq!(read, (0.0, 0.25, 0.0));
    assert_eq!(s.rt.eval::<f64>("return A.omega.y").unwrap(), 0.0, "a unit that does not turn");
    // A write reads back at once, its pitch and roll ignored.
    let written: (f64, f64, f64) = s.rt.eval("SHIP.omega = Vector(3, -0.5, 4); local w = SHIP.omega; return w.x, w.y, w.z").unwrap();
    assert_eq!(written, (0.0, -0.5, 0.0));
    assert_eq!(edits(&mut s.rt), [Edit::AngularVelocity(s.ids[0], Fixed::from_f64(0.5))]);
}

#[test]
fn hide_reads_the_sim_flag_whoever_set_it() {
    let s = scene(|v, [ship, ..]| v.script_reads.hidden = vec![ship]);
    // Hidden by an Armada II call, which the loader's store never saw.
    let read: (bool, bool) = s.rt.eval("return SHIP.hide, A.hide").unwrap();
    assert_eq!(read, (true, false));
    assert!(!s.rt.eval::<bool>("SHIP.hide = false; return SHIP.hide").unwrap(), "a write reads back at once");
}

#[test]
fn wormhole_fields_read_the_gate_the_sim_keeps() {
    let mut s = scene(|v, [_, a, b, lone, ..]| {
        v.script_reads.gates = vec![
            GateLinkRow { id: a, partner: Some(b), exit: true, owner: Some(PlayerId(2)), delete_on_transport: true, expire_on_close: false },
            GateLinkRow { id: b, partner: Some(a), exit: true, owner: None, delete_on_transport: false, expire_on_close: true },
            GateLinkRow { id: lone, partner: None, exit: false, owner: None, delete_on_transport: false, expire_on_close: false },
        ];
    });
    let [_, a, b, lone, ..] = s.ids;
    // Values an Armada II call set (team, switches, the map's pair) read on every handle.
    let read: (u32, u32, i64, bool, bool, bool, bool) = s.rt.eval(
        "return A.link.id, B.link.id, A.owner.number, A.deleteOnTransport, B.deleteOnTransport, A.expireOnClose, B.expireOnClose",
    ).unwrap();
    assert_eq!(read, (b.0, a.0, 2, true, false, false, true));
    assert!(s.rt.eval::<bool>("return B.owner == nil").unwrap(), "no gate team");
    // An unpaired gate answers an invalid wormhole handle, not nil.
    let lone_link: (bool, bool) = s.rt.eval("local l = LONE.link; return l ~= nil, l.valid").unwrap();
    assert_eq!(lone_link, (true, false));
    // Writes read back in the same tick, on both gates of the new pair.
    let written: (u32, u32, bool, i64, bool) = s.rt.eval(
        "LONE.link = A; LONE.expireOnClose = false; LONE.owner = Player(1); LONE.deleteOnTransport = true
         return LONE.link.id, A.link.id, LONE.expireOnClose, LONE.owner.number, LONE.deleteOnTransport",
    ).unwrap();
    assert_eq!(written, (a.0, lone.0, true, 1, true));
    assert_eq!(edits(&mut s.rt), [
        Edit::Wormhole(WormholeEdit::Link(lone, a)),
        Edit::Wormhole(WormholeEdit::ExpireOnClose(lone)),
        Edit::Wormhole(WormholeEdit::Team(lone, Some(PlayerId(1)))),
        Edit::Wormhole(WormholeEdit::DeleteOnTransport(lone, true)),
    ]);
    // A link to anything but a wormhole sets nothing.
    s.rt.eval::<()>("A.link = SHIP; A.link = 7").unwrap();
    assert!(edits(&mut s.rt).is_empty());
}

#[test]
fn a_gate_no_crossing_animated_yet_reads_closed() {
    let s = scene(|v, [_, a, ..]| {
        v.wormhole_gates = vec![sta_sim::view::GateRow { id: a, state: sta_sim::view::GateState::Opening, scale: Fixed::ONE }];
    });
    let read: (i64, i64) = s.rt.eval("return A.status, B.status").unwrap();
    assert_eq!(read, (3, 0));
}

#[test]
fn use_wormholes_reads_the_team_switch() {
    let mut s = scene(|v, _| v.script_reads.wormhole_travel = vec![(PlayerId(1), true), (PlayerId(2), false)]);
    // Switched by an Armada II call; a team never set has travel off.
    let read: (bool, bool, bool) = s.rt.eval("return Player(1).useWormholes, Player(2).useWormholes, Player(0).useWormholes").unwrap();
    assert_eq!(read, (true, false, false));
    // A write reads back on any handle of the seat at once.
    assert!(!s.rt.eval::<bool>("local p = Player(1); p.useWormholes = false; return Player(1).useWormholes").unwrap());
    assert_eq!(edits(&mut s.rt), [Edit::Wormhole(WormholeEdit::Travel(PlayerId(1), false))]);
}

#[test]
fn amount_traded_answers_crew_dilithium_and_metal_per_seat_pair() {
    let s = scene(|v, _| {
        v.script_reads.traded = vec![
            TradedRow { from: PlayerId(0), to: PlayerId(1), amounts: [3, 40, 50].map(Fixed::from_int) },
            TradedRow { from: PlayerId(0), to: PlayerId(2), amounts: [1, 0, 6].map(Fixed::from_int) },
            TradedRow { from: PlayerId(1), to: PlayerId(0), amounts: [9, 9, 9].map(Fixed::from_int) },
        ];
    });
    let to: (f64, f64, f64, f64) = s.rt.eval(
        "local p, o, T = Player(0), Player(1), Player.TradeDirection.To; local C = Container.Type
         return p:getAmountTraded(C.Crew, T, o), p:getAmountTraded(C.Dilithium, T, o), p:getAmountTraded(C.Metal, T, o),
                p:getAmountTraded(C.Officers, T, o)",
    ).unwrap();
    assert_eq!(to, (3.0, 40.0, 50.0, 0.0));
    // `From` answers the seat's own deliveries to everyone when asked about itself, else nothing.
    let from: (f64, f64, f64) = s.rt.eval(
        "local p, F = Player(0), Player.TradeDirection.From; local C = Container.Type
         return p:getAmountTraded(C.Crew, F, p), p:getAmountTraded(C.Metal, F, p), p:getAmountTraded(C.Crew, F, Player(1))",
    ).unwrap();
    assert_eq!(from, (4.0, 56.0, 0.0));
    assert!(s.rt.unsupported().is_empty(), "{:?}", s.rt.unsupported());
}

#[test]
fn a_utritium_ball_is_owned_by_the_ship_that_made_it() {
    let s = scene(|v, [ship, .., ball, stray]| {
        v.mission_objects.fields = vec![
            FieldRow { id: ball, kind: FieldKind::UtritiumBall, state: 0, time_left: Fixed::ONE, owner: Some(ship) },
            FieldRow { id: stray, kind: FieldKind::UtritiumBall, state: 0, time_left: Fixed::ONE, owner: None },
        ];
    });
    // A ship handle, not a shot; nil for a ball whose ship is gone or no weapon made.
    let read: (u32, bool, i64) = s.rt.eval("return BALL.owner.id, STRAY.owner == nil, SHIP.owner.number").unwrap();
    assert_eq!(read, (s.ids[0].0, true, 0));
}
