//! A hook's completed XML entries gate live and replayed build orders alike.
use std::{fs, sync::Arc};

use sta_content::{ContentDb, MapDef, Profile};
use sta_core::{Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit, Order};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};

#[test]
fn interrupted_object_keeps_the_same_build_gate_after_reload_and_replay() {
    let dir = std::env::temp_dir().join(format!("sta_tech_replay_{}", std::process::id()));
    fs::create_dir_all(dir.join("techtree")).unwrap();
    let before = "<object ODF='fx_yard'/><object ODF='fx_frigate'/>";
    let after = "<object ODF='fx_cruiser'/>";
    let broken = "<object ODF='unfinished>\n<requirement race='fx'/></object>";
    for (name, body) in [
        ("cut", format!("{before}{broken}{after}")),
        ("prefix", before.to_string()),
        ("full", format!("{before}{after}")),
    ] {
        fs::write(dir.join(format!("techtree/{name}.xml")), format!("<techtree>{body}</techtree>")).unwrap();
    }
    let mut vfs = sta_vfs::Vfs::default();
    vfs.push_dir("fixture".into(), dir.clone()).unwrap();
    let fake = sta_content::fake::db();
    let mut b = ContentDb::builder().profile(Profile::Fo4);
    for w in fake.weapons() { b = b.weapon(w.clone()); }
    for u in fake.units() { b = b.unit(u.clone()); }
    let base = b.build().unwrap();
    let read = |name| Arc::new(base.with_map_tech_tree(&vfs, name).0.expect("a usable tree"));
    let cut = read("cut.xml");
    let prefix = read("prefix.xml");
    let full = read("full.xml");
    fs::remove_dir_all(&dir).unwrap();

    let setup = GameSetup {
        seed: 3,
        content: cut.clone(),
        map: Arc::new(MapDef::empty()),
        players: vec![
            PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human },
            PlayerSetup { id: PlayerId(1), team: TeamId(1), race: "fx".into(), control: Control::Ai("idle".into()) },
        ],
        options: GameOptions::default(),
    };
    let mut rec = Recorder::with_interval(&setup, 1);
    for id in 0..2 {
        let player = PlayerId(id);
        rec.step(&[Command {
            player: PlayerId::BENCH, seq: u32::from(id),
            kind: CommandKind::Edit(Edit::Spawn {
                odf: cut.key("fx_yard").unwrap(), player,
                pos: Vec3::from_f32([f32::from(id) * 3000.0, 0.0, 0.0]),
                heading: (Fixed::ZERO, Fixed::ONE),
            }),
        }]);
        let builder = rec.sim().view().units.iter().find(|u| u.owner == player).unwrap().id;
        for (seq, name, blocked) in [(0, "fx_cruiser", true), (1, "fx_frigate", false)] {
            let out = rec.step(&[Command {
                player, seq, kind: CommandKind::Order(Order::Build {
                    builder, what: cut.key(name).unwrap(), at: None,
                }),
            }]);
            assert_eq!(out.events.iter().any(|e| matches!(e, SimEvent::Rejected { .. })), blocked, "{name}, {player:?}");
        }
        let view = rec.sim().view();
        assert_eq!(view.producer(builder).unwrap().queue, [cut.key("fx_frigate").unwrap()]);
    }
    let digest = rec.sim().digest();
    let bytes = rec.sim().snapshot();
    let replay = Replay::decode(&rec.finish().encode()).unwrap();
    assert_eq!(Sim::from_snapshot(&bytes, Some(prefix.clone())).unwrap().digest(), digest);
    assert_eq!(replay.play(prefix).unwrap().digest(), digest);
    assert!(Sim::from_snapshot(&bytes, Some(full.clone())).is_err());
    assert!(replay.play(full).is_err());
}
