//! Player text goes through real Sim validation before reaching Lua hooks.
use sta_core::{PlayerId, TeamId};
use sta_mission::api::MissionConfig;
use sta_mission::runtime::MissionRuntime;
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::{Sim, SimEvent, WorldSource};
use std::sync::Arc;

#[test]
fn recorded_presentation_replies_release_only_the_host_seats_waits() {
    use sta_sim::present::MissionReply;
    use sta_sim::replay::{Recorder, Replay};

    let setup = GameSetup {
        seed: 23,
        content: Arc::new(sta_content::fake::db()),
        map: Arc::new(sta_content::MapDef::empty()),
        players: (0..2).map(|id| PlayerSetup {
            id: PlayerId(id), team: TeamId(id), race: "fx".into(), control: Control::Idle,
        }).collect(),
        options: GameOptions::default(),
    };
    let mut recording = Recorder::new(&setup);
    let script_source = r#"
        script = {}
        A2.WaitForEnterKey(script)
        A2.PlayCinematicMovie(script, 'clip', 1, false)
    "#;
    let new_runtime = || MissionRuntime::from_source_with("replies.lua", script_source, 23, MissionConfig::default());
    let mut runtime = new_runtime();
    assert!(runtime.errors().is_empty(), "{:?}", runtime.errors());
    let waits = |runtime: &MissionRuntime| runtime.eval::<i64>("return A2.ScriptWaits(script)").unwrap();
    let reply = |player, seq, reply| Command { player, seq, kind: CommandKind::MissionReply(reply) };
    let host = PlayerId(0);
    let remote = reply(PlayerId(1), 1, MissionReply::MovieDone);
    let enter = reply(host, 2, MissionReply::EnterKeyDone(1));
    let script = reply(PlayerId::SCRIPT, 3, MissionReply::MovieDone);
    let movie = reply(host, 4, MissionReply::MovieDone);
    assert_eq!(waits(&runtime), 2);
    let first = recording.step(&[remote.clone(), enter.clone(), script.clone()]);
    assert!(first.events.contains(&SimEvent::Rejected { player: PlayerId::SCRIPT, seq: 3 }));
    runtime.think(&first.view, &first.events, &mut Vec::new());
    assert_eq!(waits(&runtime), 1);
    let second = recording.step(std::slice::from_ref(&movie));
    runtime.think(&second.view, &second.events, &mut Vec::new());
    assert_eq!(waits(&runtime), 0);

    let tape = Replay::decode(&recording.finish().encode()).unwrap();
    assert_eq!(tape.commands.iter().map(|log| &log.command).collect::<Vec<_>>(), [&enter, &remote, &script, &movie]);
    let mut sim = Sim::from_setup(&setup);
    let mut replayed = new_runtime();
    for tick in 0..tape.end_tick {
        let commands: Vec<_> = tape.commands.iter().filter(|log| log.tick == tick).map(|log| log.command.clone()).collect();
        let frame = sim.step(&commands);
        replayed.think(&frame.view, &frame.events, &mut Vec::new());
    }
    assert_eq!(waits(&replayed), 0);
    assert_eq!(sim.digest(), second.view.digest);
}

#[test]
fn accepted_seat_text_runs_before_monitor_and_queues_replayable_presentation() {
    let setup = GameSetup {
        seed: 17,
        content: Arc::new(sta_content::fake::db()),
        map: Arc::new(sta_content::MapDef::empty()),
        players: (0..2)
            .map(|id| PlayerSetup {
                id: PlayerId(id),
                team: TeamId(id),
                race: "fx".into(),
                control: Control::Idle,
            })
            .collect(),
        options: GameOptions::default(),
    };
    let mut sim = Sim::from_setup(&setup);
    let mut runtime = MissionRuntime::from_source_with(
        "text-input-sim.lua",
        r#"
        owner = { count = 0 }
        TextInput:hook('next', owner, function(self, text, arg)
            assert(arg.argument == nil)
            self.count = self.count + 1
            UI:addSubtitle(text, 1, 2, 3, false)
        end, nil, '^[Nn][Ee][Xx][Tt]$')
        m = Monitor('input-before-monitors', false, nil, function() return owner.count > 0 end, nil)
        m:hook('finish', MonitorHook.Type.OnTrue, nil, function() Mission:finish(true) end, nil)
    "#,
        17,
        MissionConfig {
            view: Some((*sim.view()).clone()),
            ..MissionConfig::default()
        },
    );
    assert!(runtime.errors().is_empty(), "{:?}", runtime.errors());
    let commands = [
        Command {
            player: PlayerId(1),
            seq: 0,
            kind: CommandKind::MissionText {
                text: "NEXT".into(),
            },
        },
        Command {
            player: PlayerId(0),
            seq: 0,
            kind: CommandKind::MissionText {
                text: "nExT".into(),
            },
        },
        Command {
            player: PlayerId::SCRIPT,
            seq: 0,
            kind: CommandKind::MissionText {
                text: "NEXT".into(),
            },
        },
    ];
    let tick = sim.step(&commands);
    assert_eq!(
        tick.events
            .iter()
            .filter(|e| matches!(e, SimEvent::MissionText { .. }))
            .count(),
        2
    );
    assert!(tick.events.contains(&SimEvent::Rejected {
        player: PlayerId::SCRIPT,
        seq: 0
    }));
    let mut out = Vec::new();
    runtime.think(&tick.view, &tick.events, &mut out);
    assert_eq!(runtime.eval::<u32>("return owner.count").unwrap(), 1);
    assert!(
        runtime.finished(),
        "text callback must precede condition-monitor poll"
    );
    assert!(!out.is_empty());
    assert!(
        out.iter().all(|c| c.player == PlayerId::SCRIPT
            && matches!(c.kind, CommandKind::Edit(Edit::Present(_))))
    );
    assert!(
        !sim.step(&out)
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::Rejected { .. }))
    );
    assert!(runtime.errors().is_empty(), "{:?}", runtime.errors());
}
