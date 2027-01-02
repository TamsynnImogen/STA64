//! The rows mission scripts read back (#2028 batch S1): what the sim keeps, whoever set it.
//! Invented names and values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{Edit, WormholeEdit};
use crate::script_reads::GateLinkRow;
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

/// A Roots match with a craft and three gates.
fn sim() -> (Sim, [EntityId; 4]) {
    let mut ship = UnitDef::new("t_ship", "craft");
    ship.hull = Fixed::from_int(100);
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(ship).unit(UnitDef::new("t_gate", "wormhole_obj")).build().unwrap());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() });
    let ids = ["t_ship", "t_gate", "t_gate", "t_gate"].map(|odf| {
        sim.spawn_def(db.key(odf).unwrap(), PlayerId(0), Vec3::ZERO, (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    (sim, ids)
}

fn edit(sim: &mut Sim, e: Edit) {
    assert!(sim.apply_edit(PlayerId::SCRIPT, &e), "{e:?}");
}

#[test]
fn turn_rate_and_hidden_flag_read_what_the_sim_keeps() {
    let (mut sim, [ship, gate, ..]) = sim();
    assert!(sim.view().script_reads.turn_rates.is_empty());
    // A spin is kept with the engines off.
    edit(&mut sim, Edit::Engines(ship, false));
    edit(&mut sim, Edit::AngularVelocity(ship, Fixed::from_f64(0.5)));
    edit(&mut sim, Edit::Hidden(ship, true));
    let reads = sim.view().script_reads.clone();
    assert_eq!((reads.turn_rate(ship), reads.turn_rate(gate)), (Fixed::from_f64(0.5), Fixed::ZERO));
    assert_eq!((reads.is_hidden(ship), reads.is_hidden(gate)), (true, false));
    edit(&mut sim, Edit::Hidden(ship, false));
    assert!(sim.view().script_reads.hidden.is_empty());
}

#[test]
fn gate_rows_carry_the_partner_team_and_switches() {
    let (mut sim, [_, a, b, lone]) = sim();
    let rows = |sim: &Sim| sim.view().script_reads.gates.clone();
    let row = |id, partner, owner, delete_on_transport, expire_on_close| GateLinkRow { id, partner, exit: Option::is_some(&partner), owner, delete_on_transport, expire_on_close };
    // Spawned gates have no map pair: unpaired.
    assert_eq!(rows(&sim), [row(a, None, None, false, false), row(b, None, None, false, false), row(lone, None, None, false, false)]);
    edit(&mut sim, Edit::Wormhole(WormholeEdit::Link(a, b)));
    edit(&mut sim, Edit::Wormhole(WormholeEdit::Team(a, Some(PlayerId(1)))));
    edit(&mut sim, Edit::Wormhole(WormholeEdit::DeleteOnTransport(b, true)));
    edit(&mut sim, Edit::Wormhole(WormholeEdit::ExpireOnClose(lone)));
    edit(&mut sim, Edit::Wormhole(WormholeEdit::Travel(PlayerId(1), true)));
    edit(&mut sim, Edit::Wormhole(WormholeEdit::Travel(PlayerId(0), false)));
    assert_eq!(rows(&sim), [
        row(a, Some(b), Some(PlayerId(1)), false, false),
        row(b, Some(a), None, true, false),
        row(lone, None, None, false, true),
    ]);
    let reads = sim.view().script_reads.clone();
    assert_eq!((reads.wormhole_travel(PlayerId(1)), reads.wormhole_travel(PlayerId(0))), (true, false));
    // A partner carried off the map is no way out.
    let (at, off) = (sim.units.get(b).unwrap().pos, Fixed::from_int(-10_000));
    sim.bounds = Some((Vec3 { x: off + Fixed::ONE, y: Fixed::ZERO, z: off + Fixed::ONE }, Vec3 { x: Fixed::from_int(10_000), y: Fixed::ZERO, z: Fixed::from_int(10_000) }));
    sim.units.get_mut(b).unwrap().pos = Vec3 { x: off, y: Fixed::ZERO, z: off };
    assert_eq!(rows(&sim).iter().map(|r| r.exit).collect::<Vec<_>>(), [false, true, false]);
    sim.units.get_mut(b).unwrap().pos = at;
    // Relinking leaves the old partner unpaired.
    edit(&mut sim, Edit::Wormhole(WormholeEdit::Link(a, lone)));
    let partners: Vec<_> = rows(&sim).iter().map(|r| r.partner).collect();
    assert_eq!(partners, [Some(lone), None, Some(a)]);
}
