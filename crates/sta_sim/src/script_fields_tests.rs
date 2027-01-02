//! Fields scripts write that nothing else holds: kept, saved, hashed once written and dropped with
//! their unit. Invented names and values.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, PopulationRules, Profile, Rules, UnitDef};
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
    let mut globe = UnitDef::new("t_world", "planet");
    globe.planet_role = Some(sta_content::PlanetRole::Producer);
    globe.planet_max_population = 2;
    globe.hull = n(100);
    let db = Arc::new(ContentDb::builder().profile(Profile::Fo4).unit(rock).unit(globe).unit(UnitDef::new("t_seeder", "colony")).build().unwrap()
        .with_rules(Rules::default().with_population(PopulationRules { levels: [n(100), n(200), n(300), n(400)], civilian_rate_modifier: Fixed::ONE })));
    let seat = PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "t".into(), control: Control::Idle };
    let mut sim = Sim::from_setup(&GameSetup { seed: 1, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat], options: GameOptions::default() });
    let [rock, world, seeder]: [EntityId; 3] = ["t_rock", "t_world", "t_seeder"].map(|odf| {
        let key = db.key(odf).unwrap();
        sim.spawn_def(key, PlayerId(0), Vec3::from_f32([key.0 as f32 * 900.0, 0.0, 0.0]), (Fixed::ONE, Fixed::ZERO)).unwrap()
    });
    let write = |sim: &mut Sim, edit| sim.apply_edit(PlayerId::SCRIPT, &edit);
    let staff = |officers| ScriptObjectWrite::NodeStaff { officers, amount: n(4) };
    let before = sim.digest();
    assert!(!write(&mut sim, Edit::ScriptObject(rock, ScriptObjectWrite::PlanetShields(true))), "no planet");
    assert!(!write(&mut sim, Edit::ColonyShip(rock, ColonyCounter::Colonists, n(1))), "no colony ship");
    assert!(write(&mut sim, Edit::ScriptObject(rock, staff(true))));
    assert!(write(&mut sim, Edit::ScriptObject(world, ScriptObjectWrite::PlanetShields(true))));
    assert!(write(&mut sim, Edit::ColonyShip(seeder, ColonyCounter::InitialPopulation, n(9))));
    assert_ne!(sim.digest(), before);
    sim.step(&[]);
    let back = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(back.digest(), sim.digest());
    let view = back.view();
    let fields = &view.mission_objects.script;
    assert_eq!(fields.staff(rock), Some([Fixed::ZERO, n(4)]));
    assert!(fields.shields(world));
    assert_eq!(fields.colony(seeder), Some([Fixed::ZERO, Fixed::ZERO, n(9)]));
    // A planet that had people and loses them loses the flag.
    let people = |sim: &mut Sim, v| {
        assert!(sim.apply_edit(PlayerId::SCRIPT, &Edit::PlanetPopulation(world, v)));
        sim.step(&[]);
    };
    people(&mut sim, n(50));
    assert!(sim.view().mission_objects.script.shields(world));
    people(&mut sim, Fixed::ZERO);
    assert!(!sim.view().mission_objects.script.shields(world));
}
