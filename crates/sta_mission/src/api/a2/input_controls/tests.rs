//! `A2.inputControls` and `MonitorInputControls` fed by the host's frames. Asset-free.

use crate::runtime::MissionRuntime;

fn rt(source: &str) -> MissionRuntime {
    let rt = MissionRuntime::from_source("input.lua", source, 1);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn int(rt: &MissionRuntime, chunk: &str) -> i64 {
    rt.eval::<i64>(&format!("return {chunk}")).unwrap_or_else(|e| panic!("{chunk}: {e}"))
}

fn held(names: &[&str]) -> Vec<(String, i64)> {
    names.iter().map(|n| ((*n).to_owned(), 1)).collect()
}

#[test]
fn each_frame_replaces_the_controls_a_pointer_reads() {
    let mut rt = rt("fire = A2.GetInputControlPointer('FIRE'); stop = A2.GetInputControlPointer('stop')");
    assert_eq!(int(&rt, "fire()"), 0, "nothing published yet");
    rt.input_frame(&[("Fire".to_owned(), 1), ("stop".to_owned(), 0)]);
    assert_eq!((int(&rt, "fire()"), int(&rt, "stop()")), (1, 0), "names match in any case");
    rt.input_frame(&held(&["stop"]));
    assert_eq!((int(&rt, "fire()"), int(&rt, "stop()")), (0, 1), "a control the frame leaves out reads 0");
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn a_monitor_runs_each_frame_until_it_returns_false() {
    let mut rt = rt("calls = 0\nA2.MonitorInputControls(function() calls = calls + 1; return calls < 3 end)");
    for _ in 0..5 {
        rt.input_frame(&[]);
    }
    assert_eq!(int(&rt, "calls"), 3, "the false return unregisters it (the original crashes next frame)");
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn the_monitor_sees_this_frames_controls() {
    let mut rt = rt("seen = {}\nlocal fire = A2.GetInputControlPointer('fire')\n\
        A2.MonitorInputControls(function() seen[#seen + 1] = fire(); return true end)");
    rt.input_frame(&held(&["fire"]));
    rt.input_frame(&[]);
    assert_eq!((int(&rt, "seen[1]"), int(&rt, "seen[2]"), int(&rt, "#seen")), (1, 0, 2));
}

#[test]
fn each_registration_runs_the_latest_function_and_nil_unregisters() {
    let mut rt = rt("a, b = 0, 0\nA2.MonitorInputControls(function() a = a + 1; return true end)\n\
        A2.MonitorInputControls(function() b = b + 1; return true end)");
    rt.input_frame(&[]);
    assert_eq!((int(&rt, "a"), int(&rt, "b")), (0, 2), "two registrations, one stored function");
    rt.eval::<()>("A2.MonitorInputControls(nil)").unwrap();
    rt.input_frame(&[]);
    assert_eq!(int(&rt, "b"), 2);
    assert!(rt.eval::<()>("A2.MonitorInputControls(1)").is_err());
    assert!(rt.eval::<()>("A2.MonitorInputControls()").is_err());
}

#[test]
fn a_failing_monitor_is_logged_and_unregistered() {
    let mut rt = rt("calls = 0\nA2.MonitorInputControls(function() calls = calls + 1; error('boom') end)");
    rt.input_frame(&[]);
    rt.input_frame(&[]);
    assert_eq!(int(&rt, "calls"), 1);
    assert_eq!(rt.errors().len(), 1, "{:?}", rt.errors());
    assert!(rt.errors()[0].contains("boom"));
}
