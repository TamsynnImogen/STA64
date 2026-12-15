//! Exact native A2 camera requests are typed, ordered presentation commands.

use std::sync::Arc;

use sta_content::{MapDef, MapObject};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::present::{Arg, Presentation};
use sta_sim::replay::{Recorder, Replay};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::UnitFlags;
use sta_sim::{Sim, SimEvent, WorldSource};

use crate::api::MissionConfig;
use crate::runtime::MissionRuntime;

fn scene() -> (GameSetup, Sim, EntityId, EntityId) {
    let content = Arc::new(sta_content::fake::db());
    let mut map = MapDef::empty();
    map.objects = [("fx_cruiser", 0, 0), ("fx_frigate", 1, 3000)]
        .into_iter()
        .map(|(odf, owner, x)| MapObject {
            odf: odf.into(),
            owner: Some(owner),
            pos: Vec3::from_f32([x as f32, 0.0, 0.0]),
            heading: (Fixed::ZERO, Fixed::ONE),
            label: None,
            initial: None,
        })
        .collect();
    let setup = GameSetup {
        seed: 71,
        map: Arc::new(map),
        content,
        players: [0, 1]
            .map(|id| PlayerSetup {
                id: PlayerId(id),
                team: TeamId(id),
                race: "fx".into(),
                control: Control::Idle,
            })
            .to_vec(),
        options: GameOptions::default(),
    };
    let sim = Sim::from_setup(&setup);
    let first = sim.view().units.iter().find(|u| u.owner == PlayerId(0)).unwrap().id;
    let second = sim.view().units.iter().find(|u| u.owner == PlayerId(1)).unwrap().id;
    (setup, sim, first, second)
}

fn runtime(sim: &Sim, setup: &GameSetup) -> MissionRuntime {
    let rt = MissionRuntime::from_source_with(
        "camera-requests.lua",
        "",
        71,
        MissionConfig {
            content: Some(setup.content.clone()),
            view: Some((*sim.view()).clone()),
            ..MissionConfig::default()
        },
    );
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt
}

fn call(name: &str, args: Vec<Arg>) -> Presentation {
    Presentation::Call {
        name: format!("A2.{name}"),
        args,
    }
}

fn payloads(first: EntityId, second: EntityId) -> Vec<Presentation> {
    vec![
        call("CenterCamera", vec![Arg::Entity(first)]),
        call("SetCameraZoom", vec![Arg::Num(Fixed::from_f64(-0.5))]),
        call("CineractiveConstantSpeed", vec![Arg::Bool(false)]),
        call(
            "CineractiveCameraOffset",
            vec![
                Arg::Num(Fixed::ONE),
                Arg::Num(Fixed::from_int(-2)),
                Arg::Num(Fixed::ZERO),
                Arg::Bool(true),
            ],
        ),
        call(
            "CineractiveCameraOffset",
            vec![
                Arg::Text("CamPath".into()),
                Arg::Num(Fixed::from_f64(-3.5)),
                Arg::Bool(false),
            ],
        ),
        call("CineractiveShot", vec![Arg::Entity(first), Arg::Entity(second)]),
        call(
            "CineractiveShot",
            vec![Arg::Text("CamPath".into()), Arg::Int(0), Arg::Entity(second)],
        ),
        call(
            "CineractiveShot",
            vec![Arg::Text(String::new()), Arg::Num(Fixed::ZERO), Arg::Entity(second)],
        ),
    ]
}

fn requests(rt: &mut MissionRuntime, first: EntityId, second: EntityId) -> Vec<Command> {
    rt.eval::<()>(&format!(
        "A2.CenterCamera({}); A2.SetCameraZoom(-0.5); A2.CineractiveConstantSpeed(false); \
         A2.CineractiveCameraOffset(1,-2,0,true); A2.CineractiveCameraOffset('CamPath',-3.5,false); \
         A2.CineractiveShot({},{}); A2.CineractiveShot('CamPath',0,{}); A2.CineractiveShot('',0.0,{})",
        first.0, first.0, second.0, second.0, second.0
    ))
    .unwrap();
    rt.take_commands()
}

#[test]
fn eight_signatures_keep_exact_typed_payloads_and_script_sequence() {
    let (setup, sim, first, second) = scene();
    let mut rt = runtime(&sim, &setup);
    let commands = requests(&mut rt, first, second);
    let expected = payloads(first, second);
    assert_eq!(commands.len(), expected.len());
    for (i, (command, presentation)) in commands.iter().zip(&expected).enumerate() {
        assert_eq!(command.player, PlayerId::SCRIPT);
        assert_eq!(command.seq, i as u32 + 1);
        assert_eq!(command.kind, CommandKind::Edit(Edit::Present(presentation.clone())));
    }
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn sim_delivers_requests_without_world_digest_change_and_replay_repeats_events() {
    let (setup, mut sim, first, second) = scene();
    let mut control = sim.clone();
    let mut rt = runtime(&sim, &setup);
    let commands = requests(&mut rt, first, second);
    let out = sim.step(&commands);
    let quiet = control.step(&[]);
    assert_eq!(out.view.digest, quiet.view.digest);
    assert_eq!(sim.digest(), control.digest());
    let presented: Vec<_> = out
        .events
        .iter()
        .filter(|e| matches!(e, SimEvent::Present(_)))
        .cloned()
        .collect();
    assert_eq!(
        presented,
        payloads(first, second)
            .into_iter()
            .map(SimEvent::Present)
            .collect::<Vec<_>>()
    );
    let other: Vec<_> = out
        .events
        .iter()
        .filter(|e| !matches!(e, SimEvent::Present(_)))
        .cloned()
        .collect();
    assert_eq!(other, quiet.events);

    let mut recorder = Recorder::with_interval(&setup, 1);
    let replay_out = recorder.step(&commands);
    assert_eq!(replay_out.events, out.events);
    assert_eq!(replay_out.view.digest, out.view.digest);
    let final_digest = recorder.sim().digest();
    let replay = recorder.finish();
    let decoded = Replay::decode(&replay.encode()).unwrap();
    assert_eq!(decoded.play(setup.content.clone()).unwrap().digest(), final_digest);
    assert_eq!(decoded.commands.len(), commands.len());
    for (logged, command) in decoded.commands.iter().zip(commands) {
        assert_eq!(logged.command, command);
    }
}

#[test]
fn numeric_categories_and_boolean_values_are_not_reinterpreted() {
    let (setup, sim, _, second) = scene();
    let mut rt = runtime(&sim, &setup);
    rt.eval::<()>(&format!(
        "A2.SetCameraZoom(0); A2.CineractiveConstantSpeed(true); A2.CineractiveCameraOffset(0,-1,2,false); \
         A2.CineractiveShot('p',0,{}); A2.CineractiveShot('p',0.0,{})",
        second.0, second.0
    ))
    .unwrap();
    let presentations: Vec<_> = rt
        .take_commands()
        .into_iter()
        .map(|c| match c.kind {
            CommandKind::Edit(Edit::Present(p)) => p,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(
        presentations,
        vec![
            call("SetCameraZoom", vec![Arg::Num(Fixed::ZERO)]),
            call("CineractiveConstantSpeed", vec![Arg::Bool(true)]),
            call(
                "CineractiveCameraOffset",
                vec![
                    Arg::Num(Fixed::ZERO),
                    Arg::Num(Fixed::from_int(-1)),
                    Arg::Num(Fixed::from_int(2)),
                    Arg::Bool(false)
                ]
            ),
            call(
                "CineractiveShot",
                vec![Arg::Text("p".into()), Arg::Int(0), Arg::Entity(second)]
            ),
            call(
                "CineractiveShot",
                vec![Arg::Text("p".into()), Arg::Num(Fixed::ZERO), Arg::Entity(second)]
            ),
        ]
    );
}

#[test]
fn invalid_arity_types_range_strings_and_handles_queue_nothing() {
    let (setup, sim, first, _) = scene();
    let mut rt = runtime(&sim, &setup);
    let bad = [
        "A2.CenterCamera()".to_owned(),
        format!("A2.CenterCamera({},1)", first.0),
        "A2.CenterCamera('P', -1)".to_owned(),
        "A2.CenterCamera('P', 1.5)".to_owned(),
        "A2.CenterCamera(1, 2, 3)".to_owned(),
        "A2.CenterCamera(-1.5)".to_owned(),
        "A2.CenterCamera('1')".to_owned(),
        "A2.CenterCamera(4294967296)".to_owned(),
        "A2.CenterCamera(-2147483649)".to_owned(),
        "A2.SetCameraZoom()".to_owned(),
        "A2.SetCameraZoom(2147483648)".to_owned(),
        "A2.SetCameraZoom(-2147483649)".to_owned(),
        "A2.SetCameraZoom(1/0)".to_owned(),
        "A2.SetCameraZoom('1')".to_owned(),
        "A2.CineractiveConstantSpeed(1)".to_owned(),
        "A2.CineractiveConstantSpeed(true,false)".to_owned(),
        "A2.CineractiveCameraOffset(1,2,3)".to_owned(),
        "A2.CineractiveCameraOffset(1,2,3,1)".to_owned(),
        "A2.CineractiveCameraOffset('p',1,0)".to_owned(),
        "A2.CineractiveCameraOffset(string.char(0),1,true)".to_owned(),
        "A2.CineractiveCameraOffset(string.char(255),1,true)".to_owned(),
        format!("A2.CineractiveShot({}, {})", first.0, "'missing'"),
        format!("A2.CineractiveShot('p',-1,{})", first.0),
        format!("A2.CineractiveShot('p',2147483648,{})", first.0),
        format!("A2.CineractiveShot('p',string.char(0),{})", first.0),
        format!("A2.CineractiveShot(string.char(0),0,{})", first.0),
        format!("A2.CineractiveShot(string.char(255),0,{})", first.0),
    ];
    for script in bad {
        assert!(rt.eval::<()>(&script).is_err(), "{script}");
        assert!(rt.take_commands().is_empty(), "partial command from {script}");
    }
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
}

#[test]
fn dying_entity_validation_uses_the_current_view() {
    let (setup, mut sim, first, second) = scene();
    let mut rt = runtime(&sim, &setup);
    sim.units.get_mut(second).unwrap().flags = UnitFlags::DYING;
    let out = sim.step(&[]);
    rt.think(&out.view, &out.events, &mut Vec::new());
    rt.eval::<()>(&format!("A2.CenterCamera({}); A2.CenterCamera(-1); A2.CenterCamera(999999)", second.0)).unwrap();
    assert!(rt.take_commands().is_empty());
    // A shot may frame a dying object.
    rt.eval::<()>(&format!("A2.CineractiveShot({}, {})", first.0, second.0)).unwrap();
    let commands = rt.take_commands();
    assert!(matches!(
        &commands[..],
        [c] if matches!(&c.kind, CommandKind::Edit(Edit::Present(p))
            if *p == call("CineractiveShot", vec![Arg::Entity(first), Arg::Entity(second)]))
    ));
}

#[test]
fn a_shot_of_an_object_that_is_gone_is_skipped_without_an_error() {
    let (setup, sim, first, _) = scene();
    let mut rt = runtime(&sim, &setup);
    for script in [
        format!("A2.CineractiveShot({}, 999999)", first.0),
        "A2.CineractiveShot(0, false)".to_owned(),
        "A2.CineractiveShot(-1, false)".to_owned(),
        "A2.CineractiveShot('p',0,999999)".to_owned(),
        "A2.CineractiveShot(999999,'p',0)".to_owned(),
        "A2.CineractiveShot(nil, nil)".to_owned(),
        "A2.CineractiveShot('p',0,nil)".to_owned(),
    ] {
        rt.eval::<()>(&script).unwrap_or_else(|e| panic!("{script}: {e}"));
        let commands = rt.take_commands();
        assert!(matches!(
            &commands[..],
            [c] if matches!(&c.kind, CommandKind::Edit(Edit::Present(p))
                if *p == call("CineractiveShot", vec![Arg::Entity(EntityId::NONE)]))
        ), "{script}");
    }
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert!(rt.eval::<()>("A2.CineractiveShot(999999, {})").is_err());
    assert!(rt.eval::<()>("A2.CineractiveShot(0x40000000, false)").is_err());
}

#[test]
fn a_new_unit_reaches_the_camera_before_the_following_camera_calls() {
    let (setup, mut sim, first, _) = scene();
    let mut rt = runtime(&sim, &setup);
    rt.eval::<()>(&format!(
        "Cineractive.active = true; A2.paths.Q = {{{{x=40,y=0,z=0}}}}; \
         local h = A2.BuildObject('fx_cruiser', 0, 'Q', 0); A2.CenterCamera(h); \
         A2.CineractiveShot(h, {}); A2.CineractiveConstantSpeed(true); A2.CineractiveEnd()", first.0
    )).unwrap();
    let before = rt.take_commands();
    assert!(!before.iter().any(|c| matches!(c.kind, CommandKind::Edit(Edit::Present(Presentation::Call { .. })))));
    let out = sim.step(&before);
    let new = out.events.iter().find_map(|e| match e {
        SimEvent::ScriptSpawned { id, .. } => Some(*id),
        _ => None,
    }).expect("scripted spawn receipt");
    let mut commands = Vec::new();
    rt.think(&out.view, &out.events, &mut commands);
    let presentations: Vec<_> = commands.into_iter().filter_map(|c| match c.kind {
        CommandKind::Edit(Edit::Present(p)) => Some(p),
        _ => None,
    }).collect();
    assert!(matches!(&presentations[..], [centre, shot, speed, Presentation::Cineractive { on: false, .. }]
        if *centre == call("CenterCamera", vec![Arg::Entity(new)])
            && *shot == call("CineractiveShot", vec![Arg::Entity(new), Arg::Entity(first)])
            && *speed == call("CineractiveConstantSpeed", vec![Arg::Bool(true)])), "{presentations:?}");
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}

#[test]
fn center_camera_on_a_path_point_keeps_the_path_name_and_point() {
    let (setup, sim, _, _) = scene();
    let mut rt = runtime(&sim, &setup);
    rt.eval::<()>("A2.CenterCamera('Camera_1', 0)").unwrap();
    let commands = rt.take_commands();
    assert_eq!(commands.len(), 1);
    assert!(matches!(
        &commands[0].kind,
        CommandKind::Edit(Edit::Present(p)) if *p == call("CenterCamera", vec![Arg::Text("Camera_1".into()), Arg::Int(0)])
    ));
}

#[test]
fn target_offset_track_left_and_segment_modifiers_are_bound() {
    let (setup, sim, first, _) = scene();
    let mut rt = runtime(&sim, &setup);
    rt.eval::<()>(&format!(
        "A2.CineractiveTargetOffset(0, 10, 0, false); A2.CineractiveTargetOffset('CamPath', 0.5, true); \
         A2.CineractiveShotTrackLeft('Eye', 0, 'Aim', 2, {}); A2.CineractiveShotTrackLeft('Eye', 0, 'Aim', 2, 999999); \
         A2.SetPathSegmentSpeedModifier(-1, 2)",
        first.0
    ))
    .unwrap();
    let got: Vec<Presentation> = rt
        .take_commands()
        .into_iter()
        .map(|c| match c.kind {
            CommandKind::Edit(Edit::Present(p)) => p,
            other => panic!("{other:?}"),
        })
        .collect();
    let num = |x: f64| Arg::Num(Fixed::from_f64(x));
    assert_eq!(
        got,
        vec![
            call("CineractiveTargetOffset", vec![num(0.0), num(10.0), num(0.0), Arg::Bool(false)]),
            call("CineractiveTargetOffset", vec![Arg::Text("CamPath".into()), num(0.5), Arg::Bool(true)]),
            call("CineractiveShotTrackLeft", vec![Arg::Text("Eye".into()), Arg::Int(0), Arg::Text("Aim".into()), Arg::Int(2), Arg::Entity(first)]),
            // An object that no longer resolves: Done resets, the tracks stay.
            call("CineractiveShotTrackLeft", vec![Arg::Entity(EntityId::NONE)]),
            call("SetPathSegmentSpeedModifier", vec![Arg::Int(-1), num(2.0)]),
        ]
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
    assert!(rt.eval::<()>("A2.CineractiveShotTrackLeft('Eye', -1, 'Aim', 2, 1)").is_err());
    assert!(rt.eval::<()>("A2.SetPathSegmentSpeedModifier(1.5, 2)").is_err());
}
