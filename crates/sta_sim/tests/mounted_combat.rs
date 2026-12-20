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
    Sim::from_setup(&match_setup(db))
}

fn match_setup(db: Arc<ContentDb>) -> GameSetup {
    GameSetup {
        seed: 3,
        map: Arc::new(MapDef::empty()),
        content: db,
        players: [0, 1].map(|seat| PlayerSetup {
            id: PlayerId(seat), team: TeamId(seat), race: String::new(), control: Control::Human,
        }).to_vec(),
        options: Default::default(),
    }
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
fn mounted_gltf_shots_leave_the_posed_muzzles_and_replay() {
    use sta_sim::{combat::muzzle, command::Target, replay::{Recorder, Replay, ReplayError}};
    use std::{fs, path::PathBuf};

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let fixture = Fixture(std::env::temp_dir().join(format!("sta64-gltf-muzzles-{}", std::process::id())));
    let root = fixture.0.join("Data/Mods/MuzzleTest");
    fs::create_dir_all(root.join("odf")).unwrap();
    fs::create_dir_all(root.join("sod")).unwrap();
    fs::write(root.join("info.ini"), "[Mod]\nName=Muzzle test\nProfile=native\n[Features]\nturrets=1\nordnance_flight=1\nstart_fire_hold=0").unwrap();
    let ship = format!(r#"{SHIP}
ScaleSOD = 2
weapon1 = "beam_gun"
weaponHardpoints1 = "hp_fixed"
turret0 = "fore"
turretHardpoint0 = "hp_forward"
turret1 = "aft"
turretHardpoint1 = "hp_aft"
"#);
    let fore = format!("{MOUNT}\nturretYawMin = 0\nturretYawMax = 90");
    let aft = format!("{MOUNT}\nturretYawMin = -170\nturretYawMax = -100");
    for (name, doc) in [
        ("ship", ship.as_str()), ("fore", fore.as_str()), ("aft", aft.as_str()),
        ("gun", GUN), ("beam", BEAM), ("target", TARGET),
        ("beam_gun", "classLabel = \"cannon\"\nordName = \"pulse\"\nrange = 700\nshotDelay = 10"),
        ("pulse", "classLabel = \"phaser\"\ndamageBase = 1"),
    ] {
        fs::write(root.join("odf").join(format!("{name}.odf")), doc).unwrap();
    }
    let model = r#"{
      "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
      "nodes": [
        {"name": "chassis", "translation": [3, 2, -4], "children": [1, 5, 7]},
        {"name": "HP_FORWARD", "translation": [10, 0, 0], "children": [2]},
        {"name": "hp_forward_pitch", "translation": [0, 1, -2], "children": [3]},
        {"name": "barrel", "translation": [0, 0, -5], "children": [4]},
        {"name": "hp_forward_muzzle", "translation": [0, 0, -7]},
        {"name": "hp_aft", "translation": [-10, 0, 0], "children": [6]},
        {"name": "hp_aft_muzzle", "translation": [0, 0, -12]},
        {"name": "hp_fixed", "translation": [0, 0, -20]}
      ]
    }"#;
    let model_path = root.join("sod/ship.gltf");
    fs::write(&model_path, model).unwrap();
    let load = || {
        let vfs = sta_vfs::Vfs::mount_install(&fixture.0, Some("MuzzleTest")).unwrap();
        let (index, _) = sta_content::OdfIndex::build(&vfs);
        Arc::new(ContentDb::load(&vfs, &index).unwrap().0)
    };
    let db = load();
    assert_eq!(db.profile(), Profile::Native);
    let setup = match_setup(Arc::clone(&db));
    let close = |pos: Vec3, expected: [f32; 3]| {
        for (a, b) in pos.to_f32().into_iter().zip(expected) {
            assert!((a - b).abs() <= 0.8, "actual {pos:?}, expected {expected:?}");
        }
    };
    for heading in [(Fixed::ZERO, Fixed::ONE), (Fixed::ONE, Fixed::ZERO)] {
        let origin = [1600.0, 0.0, 1600.0];
        let rotate = |[x, y, z]: [f32; 3]| {
            if heading.0 == Fixed::ONE { [origin[0] + z, y, origin[2] - x] }
            else { [origin[0] + x, y, origin[2] + z] }
        };
        let mut replay = Recorder::with_interval(&setup, 1);
        let shooter = EntityId(1);
        replay.step(&[
            edit(Edit::Spawn { odf: db.key("ship").unwrap(), player: PlayerId(0), pos: Vec3::from_f32(origin), heading }),
            spawn(&db, "target", 1, rotate([120.0, 169.7056, 120.0])),
            spawn(&db, "target", 1, rotate([-120.0, 0.0, -120.0])),
        ]);
        for _ in 0..5 { replay.step(&[]); }
        let view = replay.sim().view();
        assert!(view.appearance.turret_angles[0].1[1] > Fixed::ZERO);
        close(muzzle::in_view(&db, &view, shooter, 0).unwrap(), rotate([6.0, 4.0, 48.0]));
        let mut restored = Sim::from_snapshot(&replay.sim().snapshot(), Some(Arc::clone(&db))).unwrap();
        let mut fired = [false; 2];
        for _ in 0..120 {
            let out = replay.step(&[]);
            let resumed = restored.step(&[]);
            assert_eq!(out.events, resumed.events);
            assert_eq!(out.view.digest, resumed.view.digest);
            for event in out.events.iter() {
                let SimEvent::Fired { shooter: EntityId(1), hardpoint: slot @ (1 | 2), target: Target::Entity(target), .. } = *event else { continue };
                let shot = out.view.shot_rows.iter().find(|s| s.shooter == shooter && s.target == target).unwrap();
                assert_eq!(shot.pos, muzzle::in_view(&db, &out.view, shooter, slot).unwrap());
                let expected = if slot == 1 {
                    assert_eq!(target, EntityId(2));
                    rotate([40.8284, 22.9706, 22.8284])
                } else {
                    assert_eq!(target, EntityId(3));
                    rotate([-30.9706, 4.0, -8.9706])
                };
                close(shot.pos, expected);
                fired[usize::from(slot - 1)] = true;
            }
        }
        assert_eq!(fired, [true, true]);
        let expected = replay.sim().digest();
        let decoded = Replay::decode(&replay.finish().encode()).unwrap();
        assert_eq!(decoded.play(Arc::clone(&db)).unwrap().digest(), expected);
        // Muzzle geometry is gameplay data, so changed geometry cannot play the recording.
        fs::write(&model_path, model.replace("[0, 0, -7]", "[0, 0, -8]")).unwrap();
        assert!(matches!(decoded.play(load()), Err(ReplayError::ContentMismatch { .. })));
        fs::write(&model_path, model).unwrap();
    }
    // A missing muzzle falls back to its yaw pivot. If neither node is present,
    // there is no baked position and the weapon keeps the centre-origin path.
    let missing = model.replace("hp_forward_muzzle", "unused_fore")
        .replace("hp_aft_muzzle", "unused_aft").replace("hp_aft", "unused_yaw");
    fs::write(model_path, missing).unwrap();
    let db = load();
    let mut sim = match_sim(Arc::clone(&db));
    let out = sim.step(&[spawn(&db, "ship", 0, [1600.0, 0.0, 1600.0])]);
    assert_eq!(muzzle::in_view(&db, &out.view, EntityId(1), 1), Some(Vec3::from_f32([1626.0, 4.0, 1608.0])));
    assert!(muzzle::in_view(&db, &out.view, EntityId(1), 2).is_none());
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

#[test]
fn sector_hits_keep_their_angle_through_restore_and_only_overflow_the_struck_pool() {
    let attacker = format!("{TARGET}\nrangeScan = 900\nweapon1 = \"gun\"");
    for (mode, x, z, side) in [
        (1, 150., 100., 3), (2, 150., 100., 0), (2, -150., -100., 2),
        (3, 150., -100., 1), (3, 150., 100., 3), (4, -150., 30., 0),
        (4, 150., -30., 1), (5, -30., 150., 2), (5, 30., -150., 3),
    ] {
        let ship = format!("{TARGET}\nmaxShields = 60\ndirectionalShields = {mode}\nshieldRate = 0");
        let db = load(&[("ship", &ship), ("target", &attacker), ("gun", GUN), ("beam", BEAM)]);
        let mut sim = match_sim(db.clone());
        sim.step(&[spawn(&db, "ship", 0, [1600., 0., 1600.])]);
        let before = sim.view().units[0].shields;
        let mut copy = Sim::from_snapshot(&sim.snapshot(), Some(db.clone())).unwrap();
        let mut commands = vec![spawn(&db, "target", 1, [1600. + x, 0., 1600. + z])];
        let hit = (0..180).find_map(|_| {
            let output = sim.step(&commands);
            copy.step(&commands);
            commands.clear();
            assert_eq!(sim.digest(), copy.digest());
            output.events.into_iter().find_map(|event| match event {
                SimEvent::Hit { target: EntityId(1), facing, shield, hull, .. } => Some((facing, shield, hull)),
                _ => None,
            })
        });
        let capacity = before[side][1];
        assert!(capacity > Fixed::ZERO);
        assert_eq!(hit, Some((side as u8, capacity, Fixed::from_int(42) - capacity)), "mode {mode}");
        let mut expected = before;
        expected[side][0] = Fixed::ZERO;
        assert_eq!(sim.view().units[0].shields, expected);
    }
}
