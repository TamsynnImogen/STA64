//! Fields scripts write that nothing else holds: kept, saved, hashed once written and dropped with
//! their unit. Invented names and values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Profile, UnitDef};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};

use crate::command::{ColonyCounter, Edit, ScriptObjectWrite};
use crate::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use crate::{Sim, WorldSource};

fn n(v: i32) -> Fixed {
    Fixed::from_int(v)
}

#[test]
fn script_written_fields_are_kept_saved_and_hashed() {
    let mut rock = UnitDef::new("t_rock", "moon");
    rock.resource = Some(0);
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(rock).unit(UnitDef::new("t_seeder", "colony")).build().unwrap());
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let [rock, seeder]: [EntityId; 2] = ["t_rock", "t_seeder"].map(|odf| {
        let key = db.key(odf).unwrap();
        sim.spawn_def(key, PlayerId(0), Vec3::from_f32([key.0 as f32 * 900.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let write = |sim: &mut Sim, edit| sim.apply_edit(PlayerId::SCRIPT, &edit);
    let staff = |officers| ScriptObjectWrite::NodeStaff { officers, amount: n(4) };
    let before = sim.digest();
    assert!(!write(&mut sim, Edit::ScriptObject(seeder, staff(true))), "no node");
    assert!(!write(&mut sim, Edit::ColonyShip(rock, ColonyCounter::Colonists, n(1))), "no colony ship");
    assert!(write(&mut sim, Edit::ScriptObject(rock, staff(true))));
    assert!(write(&mut sim, Edit::ColonyShip(seeder, ColonyCounter::InitialPopulation, n(9))));
    assert_ne!(sim.digest(), before);
    sim.step(&[]);
    let back = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(back.digest(), sim.digest());
    let view = back.view();
    let fields = &view.mission_objects.script;
    assert_eq!(fields.staff(rock), Some([Fixed::ZERO, n(4)]));
    assert_eq!(fields.colony(seeder), Some([Fixed::ZERO, Fixed::ZERO, n(9)]));
}
