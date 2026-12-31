use std::sync::Arc;

use sta_content::MapDef;
use sta_core::{Fixed, PlayerId, TeamId};
use sta_mission::{api::MissionConfig, catch_up, runtime::MissionRuntime};
use sta_sim::{
    Sim, WorldSource,
    command::{Command, CommandKind, Edit},
    replay::Replay,
    setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup},
};

fn setup() -> GameSetup {
    GameSetup {
        seed: 43,
        map: Arc::new(MapDef::empty()),
        content: Arc::new(sta_content::fake::db()),
        players: vec![PlayerSetup { id: PlayerId(0), team: TeamId(0), race: "fx".into(), control: Control::Human }],
        options: GameOptions::default(),
    }
}

fn script(helper: &'static str) -> MissionRuntime {
    const ROOT: &str = "-- from sta_mission_convert (converter 1)
        include('helper.lua')
        local receiver = {}
        TextInput:hook('test', receiver, function(_, text)
            Player(0).resources.dilithium = amount + tonumber(text)
            Player(0):loadAIP('test.aip')
        end, nil, '^%d+$')
        local state = 0
        MMM.register(function(_)
            state = state + 1
            if state == 8 then
                Player(0).resources.dilithium = Player(0).resources.dilithium + state
            end
        end)";
    let config = MissionConfig { seat: Some(PlayerId(0)), ..MissionConfig::default() };
    let script = MissionRuntime::load_with("missions/test.lua", 43, config, move |path| match path {
        "missions/test.lua" => Some(ROOT.as_bytes().to_vec()),
        "missions/helper.lua" => Some(helper.as_bytes().to_vec()),
        _ => None,
    });
    assert!(script.errors().is_empty(), "{:?}", script.errors());
    script
}

#[test]
fn live_order_journal_restores_the_script_and_refuses_a_divergent_trace() {
    let setup = setup();
    let mut sim = Sim::from_setup(&setup);
    let mut live = script("amount = 13");
    let mut trace = catch_up::Trace::default();
    let mut journal = Replay::new(&setup);
    journal.digests.push((0, sim.digest()));
    let mut pending = Vec::new();
    for tick in 1..=8 {
        if tick == 4 {
            pending.push(Command { player: PlayerId(0), seq: 7, kind: CommandKind::MissionText { text: "27".into() } });
        }
        let result = sim.step(&pending);
        journal.log_step(tick - 1, &pending, tick, result.view.digest, 1);
        pending.clear();
        live.think(&result.view, &result.events, &mut pending);
        let requests = live.take_ai_requests();
        if tick == 4 { assert_eq!(requests.len(), 1); }
        trace.record(tick, &pending, &requests);
    }
    assert!(matches!(pending.as_slice(), [Command { kind: CommandKind::Edit(Edit::Cargo(_, 0, stock)), .. }] if *stock == Fixed::from_int(48)));
    let record = trace.save().unwrap();
    let trace = catch_up::Trace::read(record.version, &record.data).unwrap();
    let resume = |script: &mut MissionRuntime, journal: &Replay, in_flight: &[Command]| {
        catch_up::replay(Sim::from_setup(&setup), journal, &trace, in_flight, |view, events, out| {
            script.think(view, events, out);
            script.take_ai_requests()
        }, |_| {}, || true)
    };
    let mut restored = script("amount = 13");
    let mut restored_sim = resume(&mut restored, &journal, &pending).unwrap();
    assert_eq!(restored.source_identity(), live.source_identity());
    assert_eq!(restored_sim.snapshot(), sim.snapshot());
    assert_eq!(restored_sim.step(&pending).view.digest, sim.step(&pending).view.digest);

    let mut altered = script("amount = 14");
    assert_ne!(altered.source_identity(), live.source_identity());
    assert!(resume(&mut altered, &journal, &pending).err().unwrap().contains("different commands at tick 4"));
    assert!(resume(&mut script("amount = 13"), &journal, &[]).err().unwrap().contains("after tick 8"));
    let mut corrupted = journal.clone();
    corrupted.digests[5].1 ^= 1;
    assert!(resume(&mut script("amount = 13"), &corrupted, &pending).err().unwrap().contains("differs at tick 5"));
}

/// The team text reads empty after a load, and a later load of the same match goes through that load again: the
/// script here sets the stock by what it reads, so a trace without the load tick would not match.
#[test]
fn a_loaded_match_forgets_the_team_text_and_a_second_load_repeats_it() {
    let setup = setup();
    let runtime = || {
        let script = "UI.teamText = 'Alpha'
            MMM.register(function() Player(0).resources.dilithium = 10 + #UI.teamText end)";
        let config = MissionConfig { seat: Some(PlayerId(0)), ..MissionConfig::default() };
        let rt = MissionRuntime::from_source_with("missions/text.lua", script, 43, config);
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
        rt
    };
    let mut sim = Sim::from_setup(&setup);
    let mut live = runtime();
    let mut trace = catch_up::Trace::default();
    let mut journal = Replay::new(&setup);
    journal.digests.push((0, sim.digest()));
    let mut pending = Vec::new();
    for tick in 1..=6 {
        let result = sim.step(&pending);
        journal.log_step(tick - 1, &pending, tick, result.view.digest, 1);
        pending.clear();
        live.think(&result.view, &result.events, &mut pending);
        trace.record(tick, &pending, &live.take_ai_requests());
        if tick == 3 {
            assert_eq!(live.eval::<String>("return UI.teamText").unwrap(), "Alpha");
            // The match is saved here and goes on from the save.
            live.after_load();
            trace.record_load(tick);
            assert_eq!(live.eval::<String>("return UI.teamText").unwrap(), "");
        }
    }
    let record = trace.save().unwrap();
    let read = catch_up::Trace::read(record.version, &record.data).unwrap();
    assert_eq!(read, trace);
    let restored = std::cell::RefCell::new(runtime());
    let mut loads = Vec::new();
    let again = catch_up::replay(Sim::from_setup(&setup), &journal, &read, &pending, |view, events, out| {
        let mut rt = restored.borrow_mut();
        rt.think(view, events, out);
        rt.take_ai_requests()
    }, |tick| {
        restored.borrow().after_load();
        loads.push(tick);
    }, || true).unwrap();
    assert_eq!((again.digest(), loads), (sim.digest(), vec![3]));
    let mut keeps = runtime();
    let without = catch_up::replay(Sim::from_setup(&setup), &journal, &read, &pending, |view, events, out| {
        keeps.think(view, events, out);
        keeps.take_ai_requests()
    }, |_| {}, || true);
    assert!(without.is_err(), "a script that keeps the text writes other commands");
}

/// A trace is read only under the version number its layout was written with: the other layout and a number
/// this build does not know are refused, never read as something else.
#[test]
fn a_trace_under_another_version_number_is_refused() {
    let mut trace = catch_up::Trace::default();
    let plain = trace.save().unwrap();
    trace.record_load(4);
    let loaded = trace.save().unwrap();
    assert_eq!((plain.version, loaded.version), (2, 3));
    assert_eq!(catch_up::Trace::read(loaded.version, &loaded.data).unwrap(), trace);
    assert!(catch_up::Trace::read(plain.version, &loaded.data).is_err(), "a loaded match's trace as a plain one");
    assert!(catch_up::Trace::read(loaded.version, &plain.data).is_err(), "a plain trace as a loaded match's");
    assert!(catch_up::Trace::read(4, &loaded.data).unwrap_err().contains("unsupported mission trace version"));
}
