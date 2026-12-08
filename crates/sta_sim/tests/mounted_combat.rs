use std::sync::Arc;

use sta_content::{ContentDb, MapDef, Overrides, Profile};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Subsystem};
use sta_sim::event::SimEvent;
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource};

const SHIP: &str = r#"
classLabel = "craft"
maxHealth = 800
rangeScan = 900
maxShields = 240
directionalShields = 1
forwardShieldStrength = 90
aftShieldStrength = 30
shieldRate = 15
"#;
const MOUNT: &str = r#"
classLabel = "turret"
turretYawRate = 60
turretPitchRate = 40
weapon1 = "gun"
"#;
const GUN: &str = r#"
classLabel = "cannon"
range = 700
shotDelay = 9
ordName = "beam"
"#;
const BEAM: &str = "classLabel = \"photontorpedo\"\ndamageBase = 42\nshotSpeed = 650\nlifespan = 2";
const TARGET: &str = "classLabel = \"craft\"
maxHealth = 800";

fn load(documents: &[(&str, &str)]) -> Arc<ContentDb> {
    let names = documents.iter().map(|(stem, _)| stem.to_string()).collect::<Vec<_>>();
    let (db, warnings) = sta_content::odf::load_with(
        Profile::Native, &Overrides::default(), &names, &mut |name, level| {
            if level != 0 {
                return None;
            }
            let name = name.trim_end_matches(".odf");
            documents.iter().find(|(stem, _)| *stem == name).map(|(_, text)| (*text).to_owned())
        },
    ).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    Arc::new(db)
}

fn spawn(db: &ContentDb, name: &str, player: u8, pos: [f32; 3]) -> Command {
    edit(Edit::Spawn {
        odf: db.key(name).unwrap(),
        player: PlayerId(player),
        pos: Vec3::from_f32(pos),
        heading: (Fixed::ZERO, Fixed::ONE),
    })
}

fn edit(operation: Edit) -> Command {
    Command { player: PlayerId::BENCH, seq: 0, kind: CommandKind::Edit(operation) }
}

fn match_sim(db: Arc<ContentDb>) -> Sim {
    Sim::from_setup(&GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db,
        players: [0, 1].map(|seat| PlayerSetup {
            id: PlayerId(seat), team: TeamId(seat), race: String::new(), control: Control::Human,
        }).to_vec(),
        options: Default::default(),
    })
}

#[test]
fn sparse_turrets_track_separate_targets_and_resume_mid_traverse() {
    let ship = format!(r#"{SHIP}
turret0 = "mount.odf"
turretHardpoint0 = "hp_forward"
turret64 = "other"
turretHardpoint64 = "hp_aft"
"#);
    let fore = format!("{MOUNT}\nturretYawMin = -45\nturretYawMax = 80");
    let aft = format!("{MOUNT}\nturretYawMin = -175\nturretYawMax = -100\nturretRestYaw = -175");
    let documents = [
        ("ship", ship.as_str()), ("mount", fore.as_str()), ("other", aft.as_str()),
        ("gun", GUN), ("beam", BEAM), ("target", TARGET),
    ];
    let db = load(&documents);
    let ship = db.unit(db.key("ship").unwrap()).unwrap();
    assert_eq!(ship.hardpoints.len(), 2);
    assert_eq!(ship.hardpoints[1].node, "hp_aft_muzzle");
    let mut sim = match_sim(Arc::clone(&db));
    let first = sim.step(&[
        spawn(&db, "ship", 0, [1600., 0., 1600.]),
        spawn(&db, "target", 1, [1840., 45., 1840.]),
        spawn(&db, "target", 1, [1320., 0., 1320.]),
    ]);
    assert!(first.events.iter().all(|event| !matches!(event, SimEvent::Fired { .. })));
    for _ in 0..6 {
        sim.step(&[]);
    }
    let pose = &sim.view().appearance.turret_angles;
    assert_eq!(pose.len(), 2);
    assert!(pose[0].1[0] > Fixed::ZERO && pose[0].1[1] > Fixed::ZERO);
    let mut restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(pose, &restored.view().appearance.turret_angles);
    let mut shots = Vec::new();
    for _ in 0..90 {
        let original = sim.step(&[]);
        let resumed = restored.step(&[]);
        assert_eq!(original.view.digest, resumed.view.digest);
        assert_eq!(original.events, resumed.events);
        for event in original.events {
            if let SimEvent::Fired { shooter: EntityId(1), hardpoint, target, .. } = event {
                shots.push((hardpoint, target));
            }
        }
    }
    assert_eq!(shots, [
        (1, sta_sim::command::Target::Entity(EntityId(3))),
        (0, sta_sim::command::Target::Entity(EntityId(2))),
    ]);
}

#[test]
fn directional_armour_drains_only_the_struck_facing_and_ignores_shield_shutdown() {
    let armoured = format!("{SHIP}\nSTA64_shieldsAsArmour = 1");
    let attacker = format!("{TARGET}\nrangeScan = 900\nweapon1 = \"gun\"");
    let db = load(&[
        ("ship", &armoured), ("target", &attacker), ("gun", GUN), ("beam", BEAM),
    ]);
    let mut sim = match_sim(Arc::clone(&db));
    let defended = EntityId(1);
    sim.step(&[spawn(&db, "ship", 0, [1600., 0., 1600.])]);
    let plates = [90, 30, 60, 60].map(Fixed::from_int);
    assert_eq!(sim.view().unit(defended).unwrap().shields.map(|pool| pool[1]), plates);
    sim.step(&[edit(Edit::Subsystem(defended, Subsystem::Shields, false))]);
    assert_eq!(sim.view().unit(defended).unwrap().shields.map(|pool| pool[0]), plates);
    let mut out = sim.step(&[spawn(&db, "target", 1, [1600., 0., 1380.])]);
    let hit = (0..180).find_map(|_| {
        let hit = out.events.iter().find_map(|event| match event {
            SimEvent::Hit { target, facing, shield, hull, .. } if *target == defended => Some((*facing, *shield, *hull)),
            _ => None,
        });
        if hit.is_none() {
            out = sim.step(&[]);
        }
        hit
    });
    assert_eq!(hit, Some((1, Fixed::from_int(30), Fixed::from_int(12))));
    sim.step(&[edit(Edit::Kill(EntityId(2)))]);
    for _ in 0..45 {
        sim.step(&[]);
    }
    let view = sim.view();
    let unit = view.unit(defended).unwrap();
    assert_eq!(unit.shields.map(|pool| pool[0]), [90, 0, 60, 60].map(Fixed::from_int));
    assert_eq!(unit.hull[0], Fixed::from_int(788));
    let restored = Sim::from_snapshot(&sim.snapshot(), Some(db)).unwrap();
    assert_eq!(restored.view().unit(defended).unwrap().shields, unit.shields);
}
