//! Authored wreckage is a neutral world object. Removal and destruction
//! use different paths even when a script requests them on the same tick.
use std::sync::Arc;
use sta_content::{ContentDb, MapDef, MapObject, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::{Sim, WorldSource, world::NEUTRAL};

fn load(profile: Profile, fields: &str, other: &str) -> Arc<ContentDb> {
    let ship = format!("#include \"template.odf\"\n{fields}\n");
    let wreck = format!("classLabel = craft\nmaxHealth = 12\n{other}\n");
    let files = [
        ("template", "classLabel = craft\nmaxHealth = 200\nwreckage = \"Hulk.odf\"\n"),
        ("ship", ship.as_str()),
        ("hulk", wreck.as_str()),
    ];
    let (db, _) = sta_content::odf::load_with(profile, &Default::default(), &["ship".into(), "hulk".into()], &mut |path, layer| {
        files.iter().find(|(key, _)| layer == 0 && *key == path.trim_end_matches(".odf")).map(|(_, text)| {
            if profile == Profile::Sta1Classic { text.replace("classLabel = craft", "classLabel = wingman") } else { text.to_string() }
        })
    }).unwrap();
    Arc::new(db)
}

fn battle(db: Arc<ContentDb>, count: i32) -> GameSetup {
    let mut map = MapDef::empty();
    for i in 0..count {
        map.objects.push(MapObject {
            odf: "ship".into(), owner: Some(0), pos: Vec3::from_f32([400.0 * (i + 1) as f32, 0.0, 800.0]),
            heading: (Fixed::ONE, Fixed::ZERO), label: None, initial: None,
        });
    }
    GameSetup {
        seed: 513, map: Arc::new(map), content: db,
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "test".into(), control: Control::Idle }],
        options: Default::default(),
    }
}

#[test]
fn inherited_wreck_is_neutral_and_preserves_pose_only_on_destruction() {
    for profile in Profile::ALL {
        let db = load(profile, "", "");
        let mut sim = Sim::from_setup(&battle(db.clone(), 2));
        let before = sim.view();
        let [first, second] = &before.units[..] else { panic!("missing ships on {profile:?}") };
        let mut rng = sim.rng.clone();
        assert!(sim.despawn_removed(first.id));
        assert!(sim.despawn(second.id, None));
        assert!(!sim.despawn(second.id, None));
        assert_eq!(rng.next_u64(), sim.rng.clone().next_u64());
        let after = sim.view();
        if profile == Profile::Sta1Classic {
            assert!(after.units.is_empty());
            continue;
        }
        assert_eq!(after.units.len(), 1, "{profile:?}");
        let wreck = &after.units[0];
        assert_eq!(wreck.def, db.key("hulk").unwrap());
        assert_eq!(wreck.owner, NEUTRAL);
        assert_eq!((wreck.pos, wreck.heading), (second.pos, second.heading));
    }
}

#[test]
fn disabled_invalid_or_cyclic_rules_cannot_create_objects() {
    for (field, other) in [
        ("wreckage = \"\"", ""), ("wreckage = absent", ""), ("wreckage = ship", ""),
        ("wreckageChance = 0", ""), ("wreckageChance = -1", ""), ("wreckageChance = 100.1", ""),
        ("wreckageChance = NaN", ""), ("wreckageChance = 25x", ""), ("Feature_wreckage = 0", ""),
        ("", "wreckage = ship"),
    ] {
        let db = load(Profile::Fo4, field, other);
        let mut sim = Sim::from_setup(&battle(db, 1));
        let id = sim.view().units[0].id;
        assert!(sim.despawn(id, None));
        assert!(sim.view().units.is_empty(), "{field} {other}");
    }
}

#[test]
fn simultaneous_losses_use_independent_rolls_and_replay_after_restore() {
    let profile = Profile::FleetOps4;
    let full = load(profile, "", "");
    assert_eq!(full.digest(), load(profile, "wreckageChance = 100", "").digest());
    let db = load(profile, "wreckageChance = 49.5", "");
    assert_ne!(full.digest(), db.digest());
    let setup = battle(db.clone(), 24);
    let mut game = Recorder::with_interval(&setup, 1);
    game.step(&[]);
    let mut restored = Sim::from_snapshot(&game.sim().snapshot(), Some(db.clone())).unwrap();
    let losses = game.sim().view().units.iter().enumerate().map(|(i, unit)| Command {
        player: PlayerId::SCRIPT, seq: i as u32, kind: CommandKind::Edit(Edit::Kill(unit.id)),
    }).collect::<Vec<_>>();
    let out = game.step(&losses);
    assert!((1..24).contains(&out.view.units.len()));
    assert!(out.view.units.iter().all(|unit| unit.owner == NEUTRAL));
    assert_eq!(restored.step(&losses).view.digest, out.view.digest);
    let replay = Replay::decode(&game.finish().encode()).unwrap();
    assert_eq!(replay.play(db.clone()).unwrap().digest(), out.view.digest);
    assert_eq!(Sim::from_snapshot(&restored.snapshot(), Some(db)).unwrap().digest(), out.view.digest);
}
