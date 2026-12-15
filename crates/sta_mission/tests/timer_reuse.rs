//! Timer ids (LUA-42), against authored scripts: every `Timer(id, ...)` is a new, independent
//! timer, as in MMM's loader (`mmm_loader.dll`, static), whatever other timers carry the id; a
//! script error raised in a hook that began a non-skippable cineractive is reported, and a later
//! end of the mission is still reachable.

use sta_mission::runtime::MissionRuntime;
use sta_sim::setup::Controller;
use sta_sim::view::WorldView;

fn step(rt: &mut MissionRuntime, tick: u64) {
    let view = WorldView { tick, ..WorldView::default() };
    rt.think(&view, &[], &mut Vec::new());
}

fn run(rt: &mut MissionRuntime, from: u64, to: u64) {
    for t in from..=to {
        step(rt, t);
    }
}

#[test]
fn an_expired_id_is_reusable_and_fires_its_new_hook_only() {
    let mut rt = MissionRuntime::from_source(
        "authored-reuse-expiry.lua",
        r#"
        log = {}
        a = Timer('shared', 0.1, Timer.State.Started)
        a:hook('first', nil, function() log[#log + 1] = 'old' end, nil)
        "#,
        3,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    run(&mut rt, 0, 5);
    assert_eq!(rt.eval::<String>("return table.concat(log, ',')").unwrap(), "old");
    // The id has expired: a new timer of the same id is allowed and carries only its own hook.
    rt.eval::<()>("b = Timer('shared', 0.1, Timer.State.Started); b:hook('first', nil, function() log[#log + 1] = 'new' end, nil)")
        .unwrap();
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    run(&mut rt, 6, 12);
    assert_eq!(rt.eval::<String>("return table.concat(log, ',')").unwrap(), "old,new");
    assert_eq!(rt.eval::<i64>("return #Timer.getAll()").unwrap(), 2);
}

#[test]
fn a_stopped_id_is_reusable_and_the_old_deadline_is_gone() {
    let mut rt = MissionRuntime::from_source(
        "authored-reuse-stop.lua",
        r#"
        log = {}
        a = Timer('held', 0.2, Timer.State.Started)
        a:hook('h', nil, function() log[#log + 1] = 'old' end, nil)
        a:stop()
        b = Timer('held', 0.1, Timer.State.Started)
        b:hook('h', nil, function() log[#log + 1] = 'new' end, nil)
        "#,
        3,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    run(&mut rt, 0, 20);
    assert_eq!(rt.eval::<String>("return table.concat(log, ',')").unwrap(), "new");
    // `stopAll` frees every id too.
    rt.eval::<()>("c = Timer('long', 100, Timer.State.Started); Timer.stopAll(); d = Timer('long', 1, Timer.State.Stopped)")
        .unwrap();
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn a_running_id_gives_a_second_independent_timer() {
    let mut rt = MissionRuntime::from_source(
        "authored-reuse-running.lua",
        r#"
        log = {}
        a = Timer('busy', 0.1, Timer.State.Started)
        a:hook('h', nil, function() log[#log + 1] = 'a' end, nil)
        b = Timer('busy', 0.2, Timer.State.Started)
        b:hook('h', nil, function() log[#log + 1] = 'b' end, nil)
        c = Timer('busy', 0.3, Timer.State.Started)
        c:hook('h', nil, function() log[#log + 1] = 'c' end, nil)
        FIRST = Timer.find('busy').interval == a.interval and a.interval < b.interval and b.interval < c.interval
        c:stop()
        "#,
        3,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(rt.eval::<bool>("return FIRST").unwrap());
    run(&mut rt, 0, 10);
    // `c:stop()` stopped `c` only.
    assert_eq!(rt.eval::<String>("return table.concat(log, ',')").unwrap(), "a,b");
    assert_eq!(rt.eval::<(String, String)>("return a.state, b.state").unwrap(), ("Stopped".into(), "Stopped".into()));
}

/// Fix test: a hook that begins a non-skippable cineractive and then builds timers under ids of expired
/// timers reaches `Mission:finish`.
#[test]
fn a_late_end_sequence_reusing_ids_still_ends_the_mission() {
    let mut rt = MissionRuntime::from_source(
        "authored-late-end.lua",
        r#"
        early = Timer('fade', 0.1, Timer.State.Started)
        early:hook('h', nil, function() fired_early = true end, nil)
        function finish_sequence()
            Cineractive.active = true
            Cineractive.skippable = false
            local t = Timer('fade', 0.2, Timer.State.Started)
            t:hook('h', nil, function() Cineractive.active = false; Mission:finish(true, 0) end, nil)
        end
        "#,
        3,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    run(&mut rt, 0, 10);
    assert!(rt.eval::<bool>("return fired_early == true").unwrap());
    rt.eval::<()>("finish_sequence()").unwrap();
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    run(&mut rt, 11, 30);
    assert!(rt.finished(), "the late sequence did not reach Mission:finish");
}

/// Regression guard (passes with and without the fix): a raised hook error is never silent: the runtime
/// lists it (the client shows a notice and logs it, `mission_host::run_mission`).
#[test]
fn a_hook_error_after_a_non_skippable_cineractive_is_reported() {
    let mut rt = MissionRuntime::from_source(
        "authored-hook-error-monitor.lua",
        r#"
        t = Timer('x', 100, Timer.State.Started)
        m = Monitor('m', false, nil, function() return true end, nil)
        m:hook('h', MonitorHook.Type.OnTrue, nil, function()
            Cineractive.active = true
            Cineractive.skippable = false
            error('hook boom')
        end, nil)
        "#,
        3,
    );
    run(&mut rt, 0, 3);
    assert!(
        rt.errors().iter().any(|e| e.contains("hook boom")),
        "the hook error was not listed: {:?}",
        rt.errors()
    );
}
