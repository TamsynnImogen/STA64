//! Runtime coverage for technology rules that change a recorded build order.
use std::sync::Arc;

use sta_content::{MapDef, TechTree};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::{Recorder, Replay, ReplayError};
use sta_sim::setup::{Control, GameSetup, PlayerSetup};
use sta_sim::snapshot::SnapshotError;
use sta_sim::{Sim, SimEvent, WorldSource};

const LOCAL: PlayerId = PlayerId(0);

fn setup(first_group: &str) -> GameSetup {
    let xml = format!(r#"<techtree>
        <capacitylist name="first" maxCapValue="1">
            <obj>fx_station</obj><obj>fx_frigate</obj>
        </capacitylist>
        <capacitylist name="final" maxCapValue="1">
            <obj>fx_miner</obj><obj>fx_frigate</obj>
        </capacitylist>
        {first_group}
        <object ODF="fx_frigate"><requirement><capList>final</capList></requirement></object>
        </techtree>"#);
    let (tree, _) = TechTree::parse("tech1.xml", &xml);
    GameSetup {
        seed: 17,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(sta_content::fake::db().with_tech_tree(tree)),
        players: vec![PlayerSetup {
            id: LOCAL, team: TeamId(0), race: "fx".into(), control: Control::Human,
        }],
        options: Default::default(),
    }
}

fn edit(seq: u32, kind: Edit) -> Command {
    Command { player: PlayerId::BENCH, seq, kind: CommandKind::Edit(kind) }
}

fn find(sim: &Sim, name: &str) -> EntityId {
    let key = sim.content().unwrap().key(name).unwrap();
    sim.view().units.iter().find(|unit| unit.owner == LOCAL && unit.def == key).unwrap().id
}

fn record_at_capacity(setup: &GameSetup, expected_after_removal: bool) -> (Vec<u8>, Replay, u64) {
    let mut rec = Recorder::with_interval(setup, 1);
    let spawn = |seq, name, x| edit(seq, Edit::Spawn {
        odf: setup.content.key(name).unwrap(), player: LOCAL,
        pos: Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE),
    });
    rec.step(&[
        spawn(0, "fx_yard", 500.0),
        spawn(1, "fx_station", 1500.0),
        spawn(2, "fx_miner", 2500.0),
        edit(3, Edit::Cargo(LOCAL, 0, Fixed::from_int(1000))),
    ]);
    let yard = find(rec.sim(), "fx_yard");
    let station = find(rec.sim(), "fx_station");
    let what = setup.content.key("fx_frigate").unwrap();
    let build = |seq| Command {
        player: LOCAL, seq, kind: CommandKind::Order(Order::Build { builder: yard, what, at: None }),
    };
    let first = rec.step(&[build(0)]);
    assert!(first.events.iter().any(|event| matches!(event, SimEvent::Rejected { player: LOCAL, seq: 0 })));

    rec.step(&[edit(4, Edit::Remove(station))]);
    let resumed = rec.step(&[build(1)]);
    assert_eq!(
        resumed.events.iter().any(|event| matches!(event, SimEvent::BuildStarted { builder, what: item } if *builder == yard && *item == what)),
        expected_after_removal, "{:?}", resumed.events,
    );
    assert_eq!(
        resumed.events.iter().any(|event| matches!(event, SimEvent::Rejected { player: LOCAL, seq: 1 })),
        !expected_after_removal, "{:?}", resumed.events,
    );

    (rec.sim().snapshot(), rec.finish(), resumed.view.digest)
}

#[test]
fn a_repeated_xml_gate_reopens_in_game_and_recordings_keep_their_rules() {
    let recorded = setup("");
    let corrected = setup(r#"<object ODF="FX_FRIGATE.odf"><requirement><capList>first</capList></requirement></object>"#);
    let (snapshot, replay, digest) = record_at_capacity(&recorded, false);
    let replay = Replay::decode(&replay.encode()).unwrap();
    assert_eq!(Sim::from_snapshot(&snapshot, Some(recorded.content.clone())).unwrap().view().digest, digest);
    assert_eq!(replay.play(recorded.content).unwrap().view().digest, digest);

    let (snapshot_new, replay_new, digest_new) = record_at_capacity(&corrected, true);
    assert_ne!(digest_new, digest);
    let error = Sim::from_snapshot(&snapshot, Some(corrected.content.clone())).expect_err("different snapshot rules refused");
    assert!(matches!(error, SnapshotError::ContentMismatch { .. }));
    assert!(error.to_string().contains("Use the STA64 build, installation and mods used when saving"));
    let error = replay.play(corrected.content.clone()).expect_err("different replay rules refused");
    assert!(matches!(error, ReplayError::ContentMismatch { .. }));
    let diagnostic = error.to_string();
    assert!(diagnostic.contains(&format!("replay expects content rules {:#018x}", replay.content_hash)), "{diagnostic}");
    assert!(diagnostic.contains(&format!("mounted rules have digest {:#018x}", corrected.content.hash())), "{diagnostic}");
    assert!(diagnostic.contains("Use the STA64 build, installation and mods used when recording"));
    let mut restored = Sim::from_snapshot(&snapshot_new, Some(corrected.content.clone())).unwrap();
    let mut replayed = Replay::decode(&replay_new.encode()).unwrap().play(corrected.content).unwrap();
    assert_eq!(restored.view().digest, digest_new);
    assert_eq!(replayed.view().digest, digest_new);
    for _ in 0..120 {
        let restored = restored.step(&[]);
        let replayed = replayed.step(&[]);
        assert_eq!(restored.events, replayed.events);
        assert_eq!(restored.view.digest, replayed.view.digest);
    }
}
