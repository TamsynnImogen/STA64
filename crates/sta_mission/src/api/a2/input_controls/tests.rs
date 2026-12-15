//! `GetInputControlPointer` and `MonitorInputControls` keep per-client input out of the
//! lockstep script. Asset-free.

use sta_sim::setup::Controller;
use sta_sim::view::WorldView;

use crate::runtime::MissionRuntime;

fn int(rt: &MissionRuntime, chunk: &str) -> i64 {
    rt.eval::<i64>(&format!("return {chunk}")).unwrap_or_else(|e| panic!("{chunk}: {e}"))
}

#[test]
fn a_monitor_is_accepted_and_never_called() {
    let mut rt = MissionRuntime::from_source(
        "input.lua",
        "calls = 0\nfire = A2.GetInputControlPointer('fire')\n\
         A2.MonitorInputControls(function() calls = calls + 1; return true end)",
        1,
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    for tick in 0..5 {
        rt.think(&WorldView { tick, ..WorldView::default() }, &[], &mut Vec::new());
    }
    assert_eq!((int(&rt, "calls"), int(&rt, "fire()")), (0, 0));
    assert!(rt.unsupported().iter().all(|(k, _)| !k.contains("MonitorInputControls")), "{:?}", rt.unsupported());
    rt.eval::<()>("A2.MonitorInputControls(nil)").unwrap();
    assert!(rt.eval::<()>("A2.MonitorInputControls(1)").is_err());
    assert!(rt.eval::<()>("A2.MonitorInputControls()").is_err());
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}
