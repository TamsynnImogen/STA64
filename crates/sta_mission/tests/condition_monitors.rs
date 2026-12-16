//! Observed condition-monitor call shapes through the public mission runtime.
//! These tests use only synthetic tick views and queued script commands.

use sta_core::{Fixed, PlayerId};
use sta_mission::runtime::MissionRuntime;
use sta_sim::WorldView;
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::Controller;

fn runtime(script: &str) -> MissionRuntime {
    let rt = MissionRuntime::from_source("conditions.lua", script, 5);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn tick(rt: &mut MissionRuntime, at: u64) -> Vec<Command> {
    let view = WorldView {
        tick: at,
        ..WorldView::default()
    };
    let mut commands = Vec::new();
    rt.think(&view, &[], &mut commands);
    commands
}

#[test]
fn initial_true_suppresses_first_true_then_edge_commits_before_callback() {
    let mut rt = runtime(
        r#"
        P = true; FIRED = 0; SEEN = {}
        m = Monitor('edge', true, nil, function(instance, arg)
            assert(instance == m and arg == nil)
            return P
        end, nil)
        m:hook('hit', MonitorHook.Type.OnTrue, nil, function(instance, arg)
            FIRED = FIRED + 1
            SEEN = {instance == m, arg.argument == nil, instance.id, instance.state, instance.hooks.hit.id}
            Player(0).resources.dilithium = 7
        end, nil)
    "#,
    );
    assert_eq!(tick(&mut rt, 0).len(), 0);
    assert_eq!(rt.eval::<u32>("return FIRED").unwrap(), 0);
    rt.eval::<()>("P=false").unwrap();
    assert!(tick(&mut rt, 1).is_empty());
    assert!(!rt.eval::<bool>("return m.state").unwrap());
    rt.eval::<()>("P=true").unwrap();
    let commands = tick(&mut rt, 2);
    assert_eq!(rt.eval::<u32>("return FIRED").unwrap(), 1);
    let seen: (bool, bool, String, bool, String) = rt.eval("return SEEN[1],SEEN[2],SEEN[3],SEEN[4],SEEN[5]").unwrap();
    assert_eq!(seen, (true, true, "edge".into(), true, "hit".into()));
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].player, PlayerId::SCRIPT);
    assert_eq!(
        commands[0].kind,
        CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(7)))
    );
    assert!(tick(&mut rt, 3).is_empty(), "level true must not refire");
    assert_eq!(rt.eval::<u32>("return FIRED").unwrap(), 1);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn cancellation_and_new_registrations_are_safe_within_a_poll_batch() {
    let mut rt = runtime(
        r#"
        P = false; LOG = {}
        local function put(x) LOG[#LOG+1] = x end
        first = Monitor('first', false, nil, function() return P end, nil)
        other = Monitor('other', false, nil, function() return P end, nil)
        first:hook('one', MonitorHook.Type.OnTrue, nil, function(instance, arg)
            assert(instance == first and arg.argument == 'caller')
            put('first')
            first:unhook('later')
            other:stop()
            late = Monitor('late', false, nil, function() return P end, nil)
            late:hook('late-hook', MonitorHook.Type.OnTrue, nil, function() put('late'); Monitor.stopAll() end, nil)
        end, 'caller')
        first:hook('later', MonitorHook.Type.OnTrue, nil, function() put('cancelled-hook') end, nil)
        other:hook('other-hook', MonitorHook.Type.OnTrue, nil, function() put('cancelled-monitor') end, nil)
    "#,
    );
    rt.eval::<()>("P=true").unwrap();
    assert!(tick(&mut rt, 0).is_empty());
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["first".to_string()]);
    assert_eq!(rt.eval::<u32>("local n=0 for _ in pairs(first.hooks) do n=n+1 end return n").unwrap(), 1);
    assert!(tick(&mut rt, 1).is_empty());
    assert_eq!(
        rt.eval::<Vec<String>>("return LOG").unwrap(),
        ["first".to_string(), "late".to_string()]
    );
    assert!(tick(&mut rt, 2).is_empty());
    assert_eq!(
        rt.eval::<Vec<String>>("return LOG").unwrap(),
        ["first".to_string(), "late".to_string()]
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn predicate_and_hook_errors_accumulate_without_stopping_healthy_monitors() {
    let mut rt = runtime(
        r#"
        P=false; BAD_CALLS=0; GOOD_CALLS=0
        bad = Monitor('bad-predicate', false, nil, function() error('predicate boom') end, nil)
        bad:hook('unused', MonitorHook.Type.OnTrue, nil, function() error('must not fire') end, nil)
        flaky = Monitor('flaky', false, nil, function() return P end, nil)
        flaky:hook('sometimes', MonitorHook.Type.OnTrue, nil, function()
            BAD_CALLS=BAD_CALLS+1
            if BAD_CALLS % 2 == 1 then error('hook boom') end
        end, nil)
        healthy = Monitor('healthy', false, nil, function() return P end, nil)
        healthy:hook('ok', MonitorHook.Type.OnTrue, nil, function() GOOD_CALLS=GOOD_CALLS+1 end, nil)
    "#,
    );
    for at in 0..20 {
        rt.eval::<()>(&format!("P={}", at % 2 == 0)).unwrap();
        assert!(tick(&mut rt, at).is_empty());
    }
    let calls: (u32, u32) = rt.eval("return BAD_CALLS, GOOD_CALLS").unwrap();
    assert_eq!(calls, (9, 10), "fifth total hook error disables only that hook");
    assert_eq!(
        rt.errors().len(),
        10,
        "five predicate and five hook errors: {:?}",
        rt.errors()
    );
    assert!(rt.errors().iter().any(|e| e.contains("predicate boom")));
    assert!(rt.errors().iter().any(|e| e.contains("hook boom")));
    assert!(rt.unsupported().is_empty());
}

#[test]
fn malformed_constructor_and_hook_calls_leave_registration_unchanged() {
    let mut rt = runtime(
        "m=Monitor('good',false,nil,function() return false end,nil); m:hook('ok',MonitorHook.Type.OnTrue,nil,function()end,nil)",
    );
    assert_eq!(rt.eval::<u32>("local n=0 for _ in pairs(m.hooks) do n=n+1 end return n").unwrap(), 1);
    for script in [
        "Monitor('missing',false,nil)",
        "Monitor(1,false,nil,function() return false end,nil)",
        "Monitor('badbool',0,nil,function() return false end,nil)",
        "m:hook(1,MonitorHook.Type.OnTrue,nil,function()end,nil)",
        "m:hook('badtype','Unsupported',nil,function()end,nil)",
        "m:hook('missing',MonitorHook.Type.OnTrue,nil,function()end)",
    ] {
        assert!(rt.eval::<()>(script).is_err(), "{script}");
        assert_eq!(rt.eval::<u32>("local n=0 for _ in pairs(m.hooks) do n=n+1 end return n").unwrap(), 1, "{script}");
        assert!(rt.take_commands().is_empty(), "{script} queued a command");
    }
    // The loader's own shapes: a repeated monitor id makes another monitor, a condition or hook
    // table is a receiver, and a repeated hook id is dropped silently (the first hook stays).
    for script in [
        "Monitor('good',false,nil,function() return false end,nil)",
        "Monitor('withtable',false,{},function() return false end,nil)",
        "m:hook('ok',MonitorHook.Type.OnTrue,nil,function()end,nil)",
        "m:hook('withtable',MonitorHook.Type.OnTrue,{},function()end,nil)",
    ] {
        assert!(rt.eval::<()>(script).is_ok(), "{script}");
        assert!(rt.take_commands().is_empty(), "{script} queued a command");
    }
    assert_eq!(rt.eval::<u32>("local n=0 for _ in pairs(m.hooks) do n=n+1 end return n").unwrap(), 2);
    assert_eq!(rt.eval::<u32>("return #Monitor.getAll()").unwrap(), 3);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn predicate_mutations_keep_old_hook_serial_out_of_the_current_edge() {
    let mut rt = runtime(
        r#"
        P=true; CHANGED=false; LOG={}
        m=Monitor('source',false,nil,function(instance)
            if not CHANGED then
                CHANGED=true
                Player(0).resources.dilithium=42
                m:unhook('swap')
                m:hook('swap',MonitorHook.Type.OnTrue,nil,function() LOG[#LOG+1]='replacement' end,nil)
                n=Monitor('new',false,nil,function() return P end,nil)
                n:hook('new-hook',MonitorHook.Type.OnTrue,nil,function() LOG[#LOG+1]='new' end,nil)
            end
            return P
        end,nil)
        m:hook('swap',MonitorHook.Type.OnTrue,nil,function() LOG[#LOG+1]='old' end,nil)
    "#,
    );
    let commands = tick(&mut rt, 0);
    assert_eq!(commands.len(), 1);
    assert_eq!(
        commands[0].kind,
        CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(42)))
    );
    assert!(rt.eval::<Vec<String>>("return LOG").unwrap().is_empty());
    assert_eq!(rt.eval::<u32>("local n=0 for _ in pairs(m.hooks) do n=n+1 end return n").unwrap(), 1);
    assert!(tick(&mut rt, 1).is_empty());
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["new".to_string()]);
    rt.eval::<()>("P=false").unwrap();
    assert!(tick(&mut rt, 2).is_empty());
    rt.eval::<()>("P=true").unwrap();
    assert!(tick(&mut rt, 3).is_empty());
    assert_eq!(
        rt.eval::<Vec<String>>("return LOG").unwrap(),
        ["new".to_string(), "replacement".to_string(), "new".to_string()]
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn stopped_predicate_error_is_logged_once_and_nonboolean_results_disable_after_five() {
    let mut rt = runtime(
        r#"
        stopped=Monitor('stopped',false,nil,function(instance)
            instance:stop()
            error('stop then fail')
        end,nil)
        nil_result=Monitor('nil-result',false,nil,function() return nil end,nil)
        string_result=Monitor('string-result',false,nil,function() return 'true' end,nil)
    "#,
    );
    for at in 0..5 {
        assert!(tick(&mut rt, at).is_empty());
    }
    assert_eq!(
        rt.errors().len(),
        11,
        "one stopped error plus five of each invalid result: {:?}",
        rt.errors()
    );
    assert!(rt.errors().iter().any(|e| e.contains("stop then fail")));
    assert_eq!(
        rt.errors()
            .iter()
            .filter(|e| e.contains("predicate must return a boolean"))
            .count(),
        10
    );
    assert!(tick(&mut rt, 5).is_empty());
    assert_eq!(rt.errors().len(), 11, "disabled predicates must not restart");
    assert!(rt.unsupported().is_empty());
}

#[test]
fn throwing_hook_does_not_charge_its_replacement_with_the_same_name() {
    let mut rt = runtime(
        r#"
        P=false; OLD=0; NEW=0
        m=Monitor('replace-on-error',false,nil,function() return P end,nil)
        m:hook('swap',MonitorHook.Type.OnTrue,nil,function(instance)
            OLD=OLD+1
            if OLD==5 then
                instance:unhook('swap')
                instance:hook('swap',MonitorHook.Type.OnTrue,nil,function()
                    NEW=NEW+1
                    error('new hook boom')
                end,nil)
            end
            error('old hook boom')
        end,nil)
    "#,
    );
    for at in 0..20 {
        rt.eval::<()>(&format!("P={}", at % 2 == 0)).unwrap();
        assert!(tick(&mut rt, at).is_empty());
    }
    let calls: (u32, u32) = rt.eval("return OLD, NEW").unwrap();
    assert_eq!(calls, (5, 5), "replacement must get its own five-error budget");
    assert_eq!(rt.eval::<u32>("local n=0 for _ in pairs(m.hooks) do n=n+1 end return n").unwrap(), 1);
    assert_eq!(
        rt.errors().len(),
        10,
        "old and new hooks each fail five times: {:?}",
        rt.errors()
    );
    assert_eq!(rt.errors().iter().filter(|e| e.contains("old hook boom")).count(), 5);
    assert_eq!(rt.errors().iter().filter(|e| e.contains("new hook boom")).count(), 5);
    rt.eval::<()>("P=true").unwrap();
    assert!(tick(&mut rt, 20).is_empty());
    assert_eq!(rt.eval::<(u32, u32)>("return OLD, NEW").unwrap(), (5, 5));
    assert_eq!(rt.errors().len(), 10, "disabled replacement must not restart");
}

#[test]
fn hooks_of_one_kind_run_in_the_order_they_were_added() {
    let mut rt = runtime(
        r#"
        P = false; LOG = {}
        local function put(x) LOG[#LOG+1] = x end
        m = Monitor('order', false, nil, function() return P end, nil)
        m:hook('b', MonitorHook.Type.OnTrue, nil, function() put('b') end, nil)
        m:hook('B', MonitorHook.Type.OnTrue, nil, function() put('B') end, nil)
        m:hook('c', MonitorHook.Type.OnTrue, nil, function() put('c') end, nil)
        m:hook('a', MonitorHook.Type.OnTrue, nil, function() put('a') end, nil)
        m:hook('z-stop', MonitorHook.Type.OnStop, nil, function() put('z-stop') end, nil)
        m:hook('y-stop', MonitorHook.Type.OnStop, nil, function() put('y-stop') end, nil)
    "#,
    );
    rt.eval::<()>("P=true").unwrap();
    assert!(tick(&mut rt, 0).is_empty());
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["b", "B", "c", "a"]);
    rt.eval::<()>("LOG = {}; m:stop()").unwrap();
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["z-stop", "y-stop"]);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

/// A runtime on `profile`, with `hooks` added as `OnTrue` hooks to monitor `m` in that order
/// (`-id` unhooks `id`), and `OnStop` hooks under the same ids.
fn hook_order(profile: sta_content::Profile, hooks: &[&str]) -> (Vec<String>, Vec<String>) {
    let db = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
    let cfg = sta_mission::api::MissionConfig { content: Some(db), ..sta_mission::api::MissionConfig::default() };
    let steps: String = hooks
        .iter()
        .map(|h| match h.strip_prefix('-') {
            Some(id) => format!("m:unhook('{id}'); s:unhook('{id}')\n"),
            None => format!("hook('{h}')\n"),
        })
        .collect();
    let script = format!(
        r#"
        P = false; LOG = {{}}
        m = Monitor('order', false, nil, function() return P end, nil)
        s = Monitor('stops', false, nil, function() return false end, nil)
        function hook(id)
            m:hook(id, MonitorHook.Type.OnTrue, nil, function() LOG[#LOG+1] = id end, nil)
            s:hook(id, MonitorHook.Type.OnStop, nil, function() LOG[#LOG+1] = id end, nil)
        end
        {steps}
    "#
    );
    let mut rt = MissionRuntime::from_source_with("order.lua", &script, 5, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>("P = true").unwrap();
    tick(&mut rt, 0);
    let polled = rt.eval::<Vec<String>>("return LOG").unwrap();
    rt.eval::<()>("LOG = {}; s:stop()").unwrap();
    let stopped = rt.eval::<Vec<String>>("return LOG").unwrap();
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    (polled, stopped)
}

fn roots(hooks: &[&str]) -> Vec<String> {
    let (polled, stopped) = hook_order(sta_content::Profile::Fo4, hooks);
    assert_eq!(polled, stopped, "a poll and stop() walk the same order");
    polled
}

#[test]
fn roots_hooks_in_a_shared_bucket_run_together() {
    // alpha and bravo share a bucket of the loader's map, charlie and delta another.
    assert_eq!(roots(&["alpha", "charlie", "bravo", "delta", "echo"]), ["alpha", "bravo", "charlie", "delta", "echo"]);
}

#[test]
fn roots_hooks_in_separate_buckets_run_in_the_order_added() {
    assert_eq!(roots(&["charlie", "alpha", "echo", "hotel"]), ["charlie", "alpha", "echo", "hotel"]);
}

#[test]
fn roots_hook_added_again_runs_in_front_of_its_bucket() {
    assert_eq!(roots(&["alpha", "charlie", "bravo", "-alpha", "alpha"]), ["bravo", "alpha", "charlie"]);
}

#[test]
fn roots_hooks_after_the_map_grows_run_in_its_regrouped_order() {
    let ids = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india"];
    assert_eq!(roots(&ids), ["bravo", "alpha", "golf", "delta", "charlie", "echo", "foxtrot", "hotel", "india"]);
}

#[test]
fn other_profiles_run_hooks_in_the_order_added() {
    let ids = ["alpha", "charlie", "bravo", "-alpha", "alpha"];
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::FleetOps4, sta_content::Profile::Native] {
        let (polled, stopped) = hook_order(profile, &ids);
        assert_eq!(polled, ["charlie", "bravo", "alpha"], "{profile:?}");
        assert_eq!(stopped, polled, "{profile:?}");
    }
}

fn roots_runtime(script: &str) -> MissionRuntime {
    profile_runtime(sta_content::Profile::Fo4, script)
}

fn profile_runtime(profile: sta_content::Profile, script: &str) -> MissionRuntime {
    let db = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
    let cfg = sta_mission::api::MissionConfig { content: Some(db), ..sta_mission::api::MissionConfig::default() };
    let rt = MissionRuntime::from_source_with("conditions.lua", script, 5, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

#[test]
fn roots_hook_unhooked_during_the_walk_still_runs() {
    // The loader walks a copy of the hook map: a hook an earlier hook of the same walk removes
    // still runs once, and is gone for the next poll.
    let mut rt = roots_runtime(
        r#"
        P = false; LOG = {}
        local function put(x) LOG[#LOG+1] = x end
        first = Monitor('first', false, nil, function() return P end, nil)
        other = Monitor('other', false, nil, function() return P end, nil)
        first:hook('one', MonitorHook.Type.OnTrue, nil, function()
            put('first')
            first:unhook('later')
            other:stop()
        end, nil)
        first:hook('later', MonitorHook.Type.OnTrue, nil, function() put('cancelled-hook') end, nil)
        other:hook('other-hook', MonitorHook.Type.OnTrue, nil, function() put('cancelled-monitor') end, nil)
    "#,
    );
    rt.eval::<()>("P=true").unwrap();
    tick(&mut rt, 0);
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["first", "cancelled-hook"]);
    rt.eval::<()>("P=false").unwrap();
    tick(&mut rt, 1);
    rt.eval::<()>("P=true").unwrap();
    tick(&mut rt, 2);
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["first", "cancelled-hook", "first"]);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn other_profiles_skip_a_hook_unhooked_during_the_walk() {
    for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::FleetOps4, sta_content::Profile::Native] {
        let mut rt = profile_runtime(
            profile,
            r#"
            P = false; LOG = {}
            first = Monitor('first', false, nil, function() return P end, nil)
            first:hook('one', MonitorHook.Type.OnTrue, nil, function() LOG[#LOG+1] = 'first'; first:unhook('later') end, nil)
            first:hook('later', MonitorHook.Type.OnTrue, nil, function() LOG[#LOG+1] = 'cancelled-hook' end, nil)
        "#,
        );
        rt.eval::<()>("P=true").unwrap();
        tick(&mut rt, 0);
        assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["first"], "{profile:?}");
        assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    }
}

#[test]
fn roots_hook_disabled_for_errors_stays_out_when_unhooked_during_the_walk() {
    // `bad` raises until STA64 disables it; when an earlier hook of a later walk then unhooks
    // it, the walk's copy must not bring it back.
    let mut rt = roots_runtime(
        r#"
        U = false; LOG = {}
        m = Monitor('errors', true, nil, function() return true end, nil)
        m:hook('one', MonitorHook.Type.WhileTrue, nil, function() if U then m:unhook('bad') end end, nil)
        m:hook('bad', MonitorHook.Type.WhileTrue, nil, function() LOG[#LOG+1] = 'bad'; error('boom') end, nil)
    "#,
    );
    for at in 0..8 {
        tick(&mut rt, at);
    }
    assert_eq!(rt.eval::<u32>("return #LOG").unwrap(), 5, "disabled after five errors");
    let errors = rt.errors().len();
    rt.eval::<()>("U = true").unwrap();
    tick(&mut rt, 8);
    assert_eq!(rt.eval::<u32>("return #LOG").unwrap(), 5, "a disabled hook must not run once unhooked");
    assert_eq!(rt.errors().len(), errors);
}

#[test]
fn roots_hook_added_by_the_condition_runs_in_the_same_poll() {
    // The loader copies the hooks after the condition has run.
    let mut rt = roots_runtime(
        r#"
        LOG = {}
        m = Monitor('adds', false, nil, function(monitor)
            monitor:hook('added', MonitorHook.Type.OnTrue, nil, function() LOG[#LOG+1] = 'added' end, nil)
            return true
        end, nil)
    "#,
    );
    tick(&mut rt, 0);
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["added"]);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn roots_hook_kind_is_read_when_the_walk_reaches_it() {
    // An earlier hook that changes a later hook's kind decides whether that one runs.
    let mut rt = roots_runtime(
        r#"
        P = false; LOG = {}
        m = Monitor('kinds', false, nil, function() return P end, nil)
        m:hook('one', MonitorHook.Type.OnTrue, nil, function(monitor)
            LOG[#LOG+1] = 'one'
            monitor.hooks.later.hookType = MonitorHook.Type.OnFalse
        end, nil)
        m:hook('later', MonitorHook.Type.OnTrue, nil, function() LOG[#LOG+1] = 'later' end, nil)
    "#,
    );
    rt.eval::<()>("P=true").unwrap();
    tick(&mut rt, 0);
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["one"]);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn roots_stop_reads_each_hook_kind_when_the_walk_reaches_it() {
    let rt = roots_runtime(
        r#"
        LOG = {}
        m = Monitor('stops', false, nil, function() return false end, nil)
        m:hook('one', MonitorHook.Type.OnStop, nil, function(monitor)
            LOG[#LOG+1] = 'one'
            monitor.hooks.later.hookType = MonitorHook.Type.OnTrue
            monitor:unhook('gone')
        end, nil)
        m:hook('later', MonitorHook.Type.OnStop, nil, function() LOG[#LOG+1] = 'later' end, nil)
        m:hook('gone', MonitorHook.Type.OnStop, nil, function() LOG[#LOG+1] = 'gone' end, nil)
        m:stop()
    "#,
    );
    assert_eq!(rt.eval::<Vec<String>>("return LOG").unwrap(), ["one", "gone"]);
}
