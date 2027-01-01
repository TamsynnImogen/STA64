use std::sync::Arc;

use sta_content::{ContentDb, MapDef, MoveStats, Profile, UnitDef};
use sta_core::{PlayerId, TeamId, Vec3};

use super::*;
use crate::command::{Command, CommandKind, Edit};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn sim() -> (Sim, EntityId) {
    let mut def = UnitDef::new("subject", "craft");
    def.hull = Fixed::from_int(100);
    def.movement = MoveStats::from_f32(120.0, 2.0, 2.0, 2.0, 1.0);
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 1,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(ContentDb::builder().profile(Profile::Sta2Classic).unit(def).build().unwrap()),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "x".into(), control: Control::Idle }],
        options: GameOptions::default(),
    });
    let key = sim.content().unwrap().key("subject").unwrap();
    let id = sim.spawn_def(key, PlayerId(0), Vec3::ZERO, (Fixed::ZERO, Fixed::ONE)).unwrap();
    (sim, id)
}

fn engines(sim: &mut Sim, id: EntityId, off: bool) {
    let u = sim.units.get_mut(id).unwrap();
    u.flags = u.flags.with(UnitFlags::ENGINES_OFF, off);
}

fn spin(id: EntityId, rates: [f64; 3]) -> Command {
    Command { player: PlayerId::SCRIPT, seq: 1, kind: CommandKind::Edit(Edit::Spin(id, rates.map(Fixed::from_f64))) }
}

fn shown(sim: &Sim, id: EntityId) -> Option<[Fixed; 2]> {
    sim.appearance_view().attitudes.iter().find(|row| row.0 == id).map(|row| row.1)
}

#[test]
fn a_craft_with_its_engines_off_turns_about_all_three_axes_without_decay() {
    let (mut sim, id) = sim();
    engines(&mut sim, id, true);
    WorldSource::step(&mut sim, &[spin(id, [0.5, 0.25, -1.0])]);
    let after_one = sim.unit(id).unwrap().tumble.unwrap();
    for _ in 0..(sta_core::TICK_HZ - 1) {
        WorldSource::step(&mut sim, &[]);
    }
    let u = sim.unit(id).unwrap();
    let t = u.tumble.unwrap();
    // One second at the rates given: half a radian of pitch, one of roll the other way.
    let near = |a: Fixed, b: f64| (a.to_f32() as f64 - b).abs() < 0.01;
    assert!(near(t.pitch, 0.5) && near(t.roll, -1.0), "{t:?}");
    assert_eq!((t.pitch_rate, t.roll_rate), (after_one.pitch_rate, after_one.roll_rate), "no decay");
    assert_eq!(u.omega, Fixed::from_f64(0.25), "the yaw is the engines-off turn rate");
    assert!(u.heading != (Fixed::ZERO, Fixed::ONE), "it yaws too");
    assert_eq!(shown(&sim, id), Some([t.pitch, t.roll]), "the picture gets the pitch and the roll");
}

#[test]
fn a_craft_under_power_takes_no_spin_and_a_spinning_one_stops_when_its_engines_return() {
    let (mut sim, id) = sim();
    WorldSource::step(&mut sim, &[spin(id, [0.5, 0.5, 0.5])]);
    assert!(sim.unit(id).unwrap().tumble.is_none(), "engines on: its steering has the rates");
    assert_eq!(sim.unit(id).unwrap().heading, (Fixed::ZERO, Fixed::ONE));
    engines(&mut sim, id, true);
    WorldSource::step(&mut sim, &[spin(id, [0.5, 0.0, 0.5])]);
    assert!(sim.unit(id).unwrap().tumble.is_some());
    engines(&mut sim, id, false);
    WorldSource::step(&mut sim, &[]);
    assert!(sim.unit(id).unwrap().tumble.is_none());
    assert_eq!(shown(&sim, id), None, "level again");
}

#[test]
fn a_derelict_with_engines_turns_by_the_spin_too() {
    let (mut sim, id) = sim();
    sim.subsystems.edit(id, |r| r.derelict = true);
    WorldSource::step(&mut sim, &[spin(id, [0.0, 1.0, 0.0])]);
    let first = sim.unit(id).unwrap().heading;
    assert!(first != (Fixed::ZERO, Fixed::ONE), "{first:?}");
    WorldSource::step(&mut sim, &[]);
    assert!(sim.unit(id).unwrap().heading != first, "and goes on turning");
}

#[test]
fn a_spin_survives_a_snapshot_and_is_in_the_digest() {
    let (mut sim, id) = sim();
    engines(&mut sim, id, true);
    let still = sim.digest();
    WorldSource::step(&mut sim, &[spin(id, [0.5, 0.0, 0.25])]);
    assert!(sim.digest() != still);
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.unit(id).unwrap().tumble, sim.unit(id).unwrap().tumble);
    assert_eq!(back.digest(), sim.digest());
}
