//! Engine fields missions write that no STA64 rule reads yet (#2028 batch R3 part 2): kept,
//! saved, hashed once written and dropped with their unit. Invented names and values.

use sta_content::{ContentDb, MapDef, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use std::sync::Arc;

use crate::command::{Command, CommandKind, Edit, ScriptObjectWrite};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn sim() -> (Sim, [EntityId; 4]) {
    let mut ring = UnitDef::new("t_ring", "p_mining");
    ring.orbit_time = Some(Fixed::from_int(60));
    let mut b = ContentDb::builder();
    for d in [UnitDef::new("t_gate", "Wormhole_Obj"), UnitDef::new("t_cloud", "nebula_obj"), ring, UnitDef::new("t_rock", "moon")] {
        b = b.unit(d);
    }
    let db = Arc::new(b.build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let ids = ["t_gate", "t_cloud", "t_ring", "t_rock"].map(|odf| {
        let key = db.key(odf).unwrap();
        sim.spawn_def(key, PlayerId(0), Vec3::from_f32([key.0 as f32 * 900.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    (sim, ids)
}

fn write(sim: &mut Sim, from: PlayerId, id: EntityId, w: ScriptObjectWrite) -> bool {
    sim.apply_edit(from, &Edit::ScriptObject(id, w))
}

fn reload(sim: &Sim) -> Sim {
    let back = Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).unwrap();
    assert_eq!(back.digest(), sim.digest());
    back
}

#[test]
fn script_written_objects_are_kept_saved_and_hashed() {
    let (mut sim, [gate, cloud, ring, rock]) = sim();
    let before = sim.digest();
    assert!(!write(&mut sim, PlayerId(0), gate, ScriptObjectWrite::GateName("Far".into())), "scripts and the bench only");
    assert!(!write(&mut sim, PlayerId::SCRIPT, rock, ScriptObjectWrite::GateName("Far".into())), "no wormhole");
    assert!(!write(&mut sim, PlayerId::SCRIPT, rock, ScriptObjectWrite::HoldingBeams(2)), "no orbital station");
    assert!(!write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::AllowConstruction(true)), "no nebula");
    assert_eq!(sim.digest(), before, "nothing written, nothing hashed");
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName("é".repeat(70))));
    assert!(write(&mut sim, PlayerId::SCRIPT, ring, ScriptObjectWrite::HoldingBeams(3)));
    assert!(write(&mut sim, PlayerId::BENCH, cloud, ScriptObjectWrite::AllowConstruction(true)));
    assert_ne!(sim.digest(), before);
    sim.step(&[]);
    let sim = reload(&sim);
    let view = sim.view();
    let o = &view.mission_objects;
    // Two-byte characters: 63 of them fit in the engine's 127 bytes.
    assert_eq!(o.gate_name(gate), Some("é".repeat(63).as_str()));
    assert_eq!((o.holding_beams(ring), o.nebula_build(cloud), o.nebula_build(gate)), (3, Some(true), None));
}

#[test]
fn a_removed_unit_takes_what_a_script_wrote_with_it() {
    let (mut sim, [gate, ..]) = sim();
    let before = sim.digest();
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName("Far".into())));
    sim.step(&[Command { player: PlayerId::BENCH, seq: 1, kind: CommandKind::Edit(Edit::Remove(gate)) }]);
    assert!(sim.view().mission_objects.gate_names.is_empty());
    assert!(sim.script_objects.is_empty());
    reload(&sim);
    let _ = before;
}

#[test]
fn a_snapshot_with_a_row_of_a_unit_that_is_gone_is_refused() {
    let (mut sim, [gate, ..]) = sim();
    assert!(write(&mut sim, PlayerId::SCRIPT, gate, ScriptObjectWrite::GateName("Far".into())));
    sim.script_objects.gate_names.insert(EntityId(9999), "Gone".into());
    assert!(Sim::from_snapshot(&sim.snapshot(), sim.content.clone()).is_err());
}
