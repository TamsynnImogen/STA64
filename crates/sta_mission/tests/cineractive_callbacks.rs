//! Observed mission-object cinematic callbacks through the public runtime.
//! The tick and callback order follow MMM's loader (`mmm_loader.dll`, static).

use sta_core::{Fixed, PlayerId};
use sta_mission::runtime::MissionRuntime;
use sta_sim::WorldView;
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::setup::Controller;

fn runtime(script: &str) -> MissionRuntime {
    let rt = MissionRuntime::from_source("cinematic.lua", script, 7);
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
fn cineractive_update_runs_instead_of_update_while_active() {
    let mut rt = runtime(
        r#"
        LOG={}; U=0; CU=0
        object={
            setup=function(self) LOG[#LOG+1]='setup' end,
            update=function(self)
                U=U+1; LOG[#LOG+1]='u'
                Player(0).resources.dilithium=U
                if U==1 then Cineractive.active=true end
            end,
            cineractiveUpdate=function(self)
                CU=CU+1; LOG[#LOG+1]='cu'
                if CU==2 then Cineractive.active=false end
            end,
        }
        MMM.register(object)
    "#,
    );
    let first = tick(&mut rt, 0);
    assert!(first.iter().any(|c| c.player == PlayerId::SCRIPT
        && c.kind == CommandKind::Edit(Edit::Cargo(PlayerId(0), 0, Fixed::from_int(1)))));
    for at in 1..4 {
        tick(&mut rt, at);
    }
    // MMM's tick: `cineractiveUpdate` while the flag is set, `update` otherwise, never both.
    assert_eq!(
        rt.eval::<String>("return table.concat(LOG, ',')").unwrap(),
        "setup,u,cu,cu,u"
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn finish_runs_inside_active_false_while_the_cineractive_still_reads_active() {
    let mut rt = runtime(
        r#"
        LOG={}
        MMM.register({
            setup=function()
                Cineractive.active=true
                Cineractive.active=false
                LOG[#LOG+1]='after:'..tostring(Cineractive.active)
                -- A redundant end calls the finish again (MMM checks no edge).
                Cineractive.active=false
            end,
            update=function() end,
            cineractiveFinish=function(_, forced)
                LOG[#LOG+1]='f:'..tostring(forced)..':'..tostring(Cineractive.active)
            end,
        })
    "#,
    );
    tick(&mut rt, 0);
    assert_eq!(
        rt.eval::<String>("return table.concat(LOG, ',')").unwrap(),
        "f:false:true,after:false,f:false:false"
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn a_start_from_inside_the_finish_keeps_running() {
    let mut rt = runtime(
        r#"
        N=0
        MMM.register({
            setup=function() Cineractive.active=true; Cineractive.active=false end,
            update=function() end,
            cineractiveFinish=function()
                N=N+1
                if N==1 then Cineractive.active=true end
                -- An end from inside the finish does not call it again.
                if N==2 then Cineractive.active=false end
            end,
        })
    "#,
    );
    tick(&mut rt, 0);
    assert!(rt.eval::<bool>("return N==1 and Cineractive.active").unwrap());
    rt.eval::<()>("Cineractive.active=false").unwrap();
    assert!(rt.eval::<bool>("return N==2 and not Cineractive.active").unwrap());
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn the_skip_finishes_with_forced_true() {
    let mut rt = runtime(
        r#"
        LOG={}
        MMM.register({
            setup=function() Cineractive.active=true end,
            update=function() LOG[#LOG+1]='u' end,
            cineractiveUpdate=function() LOG[#LOG+1]='cu' end,
            cineractiveFinish=function(_, forced) LOG[#LOG+1]='f:'..tostring(forced)..':'..tostring(Cineractive.active) end,
        })
    "#,
    );
    tick(&mut rt, 0);
    rt.skip_cineractive();
    tick(&mut rt, 1);
    assert_eq!(
        rt.eval::<String>("return table.concat(LOG, ',')").unwrap(),
        "cu,f:true:true,u"
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn cinematic_update_errors_share_five_error_budget_but_healthy_callbacks_continue() {
    let mut rt = runtime(
        r#"
        U=0; CU=0; HEALTHY=0
        MMM.register({
            setup=function() Cineractive.active=true end,
            update=function() U=U+1 end,
            cineractiveUpdate=function() CU=CU+1; error('cinematic update boom') end,
        })
        MMM.register(function() HEALTHY=HEALTHY+1 end)
    "#,
    );
    for at in 0..7 {
        tick(&mut rt, at);
    }
    let counts: (u32, u32, u32) = rt.eval("return U, CU, HEALTHY").unwrap();
    assert_eq!(counts, (0, 5, 7));
    assert_eq!(rt.errors().len(), 5, "{:?}", rt.errors());
    assert!(rt.errors().iter().all(|e| e.contains("cinematic update boom")));
}

#[test]
fn throwing_finish_is_logged_and_the_ending_script_goes_on() {
    let mut rt = runtime(
        r#"
        U=0; HEALTHY=0; REACHED=0
        MMM.register({
            setup=function() Cineractive.active=true end,
            update=function() U=U+1 end,
            cineractiveUpdate=function() Cineractive.active=false; REACHED=REACHED+1 end,
            cineractiveFinish=function() error('finish boom') end,
        })
        MMM.register(function() HEALTHY=HEALTHY+1 end)
    "#,
    );
    for at in 0..4 {
        tick(&mut rt, at);
    }
    assert_eq!(rt.eval::<(u32, u32, u32)>("return U, HEALTHY, REACHED").unwrap(), (3, 4, 1));
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert_eq!(rt.log().iter().filter(|l| l.starts_with("cineractiveFinish callback failed") && l.contains("finish boom")).count(), 1, "{:?}", rt.log());
}

#[test]
fn invalid_optional_methods_do_not_consume_callback_ids() {
    let mut rt = runtime(
        r#"
        local valid=function() end
        BAD_CU=pcall(function() MMM.register({setup=valid,cineractiveUpdate=7}) end)
        BAD_CF=pcall(function() MMM.register({update=valid,cineractiveFinish='wrong'}) end)
        BAD_ONLY=pcall(function() MMM.register({cineractiveUpdate=valid}) end)
        GOOD_ID=MMM.register(function() end)
    "#,
    );
    let observed: (bool, bool, bool, u64) = rt.eval("return BAD_CU, BAD_CF, BAD_ONLY, GOOD_ID").unwrap();
    assert_eq!(observed, (false, false, false, 1));
    tick(&mut rt, 0);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn begin_runs_inside_each_active_true_and_sees_it_active() {
    let mut rt = runtime(
        r#"
        LOG={}
        MMM.register({
            setup=function()
                Cineractive.active=true
                LOG[#LOG+1]='after-set'
                Cineractive.active=false
            end,
            update=function() end,
            cineractiveBegin=function(self)
                LOG[#LOG+1]='begin:'..tostring(Cineractive.active)..':'..tostring(Cineractive.skippable)
            end,
        })
        -- A function callback has no begin; an unregistered object gets none.
        local gone = MMM.register({ update=function() end, cineractiveBegin=function() LOG[#LOG+1]='gone' end })
        MMM.unregister(gone)
    "#,
    );
    tick(&mut rt, 0);
    assert_eq!(
        rt.eval::<String>("return table.concat(LOG, ',')").unwrap(),
        "begin:true:true,after-set"
    );
    rt.eval::<()>("Cineractive.active=true; Cineractive.active=true").unwrap();
    assert_eq!(
        rt.eval::<String>("return table.concat(LOG, ',')").unwrap(),
        "begin:true:true,after-set,begin:true:true,begin:true:true"
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn begin_error_is_logged_and_the_setting_script_goes_on() {
    let mut rt = runtime(
        r#"
        REACHED=false
        MMM.register({
            setup=function() Cineractive.active=true; REACHED=true end,
            cineractiveBegin=function() error('begin boom') end,
        })
    "#,
    );
    tick(&mut rt, 0);
    assert!(rt.eval::<bool>("return REACHED and Cineractive.active").unwrap());
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(rt.log().iter().any(|l| l.starts_with("cineractiveBegin callback failed") && l.contains("begin boom")), "{:?}", rt.log());
}

#[test]
fn begin_must_be_a_function_or_nil() {
    let rt = runtime(
        r#"
        BAD=pcall(function() MMM.register({ setup=function() end, cineractiveBegin=3 }) end)
    "#,
    );
    assert!(!rt.eval::<bool>("return BAD").unwrap());
}
