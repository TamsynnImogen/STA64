use sta_core::Fixed;
use sta_sim::command::{CommandKind, Edit};
use sta_sim::present::{Arg, Presentation};

use crate::runtime::MissionRuntime;

fn presented(rt: &mut MissionRuntime) -> Vec<Presentation> {
    rt.take_commands()
        .into_iter()
        .filter_map(|c| match c.kind {
            CommandKind::Edit(Edit::Present(p)) => Some(p),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mark_queues_its_position_radius_step_and_colour_and_counts_as_supported() {
    let mut rt = MissionRuntime::from_source("mark.lua", "", 1);
    rt.eval::<()>("UI:addMinimapMark(Vector(100, 5, -200), 6.9, 0.25, Color(1, 0.5, 2))").unwrap();
    let n = |v: f64| Arg::Num(Fixed::from_f64(v));
    assert_eq!(
        presented(&mut rt),
        vec![Presentation::Call {
            name: "UI.addMinimapMark".into(),
            args: vec![n(100.0), n(5.0), n(-200.0), Arg::Int(6), n(0.25), n(1.0), n(0.5), n(1.0)],
        }],
        "the radius is cut to a whole number; a channel above full draws full"
    );
    assert!(rt.unsupported().iter().all(|(k, _)| !k.contains("addMinimapMark")), "{:?}", rt.unsupported());
}

#[test]
fn a_mark_without_its_four_arguments_raises_and_queues_nothing() {
    let mut rt = MissionRuntime::from_source("mark.lua", "", 1);
    for bad in [
        "UI:addMinimapMark(Vector(0, 0, 0), 5, 0.2)",
        "UI:addMinimapMark(5, 5, 0.2, Color(1, 1, 1))",
        "UI:addMinimapMark(Vector(0, 0, 0), 'five', 0.2, Color(1, 1, 1))",
    ] {
        assert!(rt.eval::<()>(bad).is_err(), "{bad}");
    }
    assert!(presented(&mut rt).is_empty());
}
