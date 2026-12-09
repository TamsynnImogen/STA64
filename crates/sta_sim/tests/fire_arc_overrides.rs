use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Overrides, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

fn content(default: bool, ship: &str, weapon: &str) -> Arc<ContentDb> {
    let ship = format!(r#"classLabel = "craft"
maxHealth = 500
rangeScan = 1200
weapon1 = "inner"
weapon2 = "outer"
{ship}"#);
    let launcher = r#"classLabel = "cannon"
range = 650
restrictFireArc = 1
fireArc = 1.5707963267948966
shotDelay = 4
ordName = "round"
"#;
    let outer = format!("{launcher}\n{weapon}");
    let files = [
        ("ship", ship.as_str()),
        ("inner", launcher),
        ("outer", outer.as_str()),
        ("round", "classLabel = \"photontorpedo\"\ndamageBase = 1\n"),
        ("target", "classLabel = \"craft\"\nmaxHealth = 1000\n"),
    ];
    let names = files.iter().map(|(stem, _)| stem.to_string()).collect::<Vec<_>>();
    let mut global = Overrides::default();
    global.insert("fire_arcs", default);
    let (db, warnings) = sta_content::odf::load_with(Profile::Native, &global, &names, &mut |name, level| {
        let stem = name.strip_suffix(".odf")?;
        if level != 0 {
            return None;
        }
        files.iter().find(|(file, _)| *file == stem).map(|(_, content)| content.to_string())
    }).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    Arc::new(db)
}

fn firing_slots(db: Arc<ContentDb>, target: [f32; 3], direction: (Fixed, Fixed)) -> Vec<u8> {
    let seats = [0, 1].map(|id| PlayerSetup {
        id: PlayerId(id), team: TeamId(id), race: "test".into(), control: Control::Human,
    });
    let mut sim = Sim::from_setup(&GameSetup {
        seed: 17, content: db.clone(), map: Arc::new(MapDef::empty()),
        players: seats.into(), options: Default::default(),
    });
    let shooter = sim.spawn_def(
        db.key("ship").unwrap(), PlayerId(0), Vec3::from_f32([1500.0, 0.0, 1500.0]), direction,
    ).unwrap();
    let target = sim.spawn_def(db.key("target").unwrap(), PlayerId(1), Vec3::from_f32(target), direction).unwrap();
    let stop = Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(Edit::Engines(shooter, false)) };
    let attack = Command {
        player: PlayerId(0), seq: 0, kind: CommandKind::Order(Order::Attack { units: vec![shooter], target }),
    };
    let result = sim.step(&[stop, attack]);
    assert_eq!(result.view.unit(shooter).unwrap().heading, direction);
    result.events.iter().filter_map(|event| match event {
        SimEvent::Fired { shooter: id, hardpoint, .. } if *id == shooter => Some(*hardpoint),
        _ => None,
    }).collect()
}

#[test]
fn legacy_arcs_follow_weapon_then_ship_then_default() {
    let ahead = (Fixed::ZERO, Fixed::ONE);
    let behind = [1500.0, 0.0, 1150.0];
    let default_on = content(true, "", "");
    assert!(firing_slots(default_on, behind, ahead).is_empty());
    assert_eq!(firing_slots(content(false, "", ""), behind, ahead), [0, 1]);

    let ship_off = "Feature_fire_arcs = off";
    let outer_on = "Feature_fire_arcs = on";
    let mixed = content(true, ship_off, outer_on);
    assert_ne!(mixed.hash(), content(true, ship_off, "").hash());
    assert_eq!(firing_slots(mixed.clone(), behind, ahead), [0]);
    assert_eq!(firing_slots(mixed.clone(), [1850.0, 0.0, 1500.0], ahead), [0, 1]);
    assert_eq!(firing_slots(mixed.clone(), [1850.0, 0.0, 1499.0], ahead), [0]);
    assert_eq!(firing_slots(mixed, [1850.0, 0.0, 1499.0], (Fixed::ONE, Fixed::ZERO)), [0, 1]);

    let opposite = content(false, "Feature_fire_arcs = on", "Feature_fire_arcs = off");
    assert_eq!(firing_slots(opposite, behind, ahead), [1]);
}
