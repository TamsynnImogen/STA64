//! #2028 C1: Armada I fades and camera shots (rules read from the executable, static).
//! Fixtures are authored here (fake content, two players); no installed game data.

use std::sync::Arc;

use sta_content::{ContentDb, MapDef, fake};
use sta_core::{EntityId, Fixed, PlayerId, TeamId, Vec3};
use sta_sim::command::{Command, CommandKind, Edit};
use sta_sim::present::{Arg, Presentation};
use sta_sim::setup::{Control, Controller, GameOptions, GameSetup, PlayerSetup};
use sta_sim::view::WorldView;
use sta_sim::{Sim, WorldSource};

use crate::api::MissionConfig;
use crate::cineractive::Track;
use crate::runtime::MissionRuntime;

/// A player-0 cruiser `a` and a player-1 cruiser `b`.
fn scene() -> (WorldView, Arc<ContentDb>, [EntityId; 2]) {
    let db = Arc::new(fake::db());
    let seat = |n| PlayerSetup { id: PlayerId(n), team: TeamId(n), race: "fx".into(), control: Control::Idle };
    let setup = GameSetup { seed: 5, map: Arc::new(MapDef::empty()), content: db.clone(), players: vec![seat(0), seat(1)], options: GameOptions::default() };
    let mut sim = Sim::from_setup(&setup);
    let spawn = |seq, player, x: f32| Command {
        player: PlayerId::SCRIPT,
        seq,
        kind: CommandKind::Edit(Edit::Spawn { odf: db.key("fx_cruiser").unwrap(), player: PlayerId(player), pos: Vec3::from_f32([x, 0.0, 0.0]), heading: (Fixed::ZERO, Fixed::ONE) }),
    };
    let view = (*sim.step(&[spawn(1, 0, 0.0), spawn(2, 1, 100.0)]).view).clone();
    let at = |x: f32| view.units.iter().find(|u| u.pos == Vec3::from_f32([x, 0.0, 0.0])).unwrap().id;
    let ids = [at(0.0), at(100.0)];
    (view, db, ids)
}

fn runtime(view: &WorldView, db: &Arc<ContentDb>, ids: [EntityId; 2]) -> MissionRuntime {
    let cfg = MissionConfig { content: Some(db.clone()), view: Some(view.clone()), ..MissionConfig::default() };
    let mut rt = MissionRuntime::from_source_with("c1_a1.lua", "", 5, cfg);
    assert!(rt.errors().is_empty(), "{:?}", rt.errors());
    rt.eval::<()>(&format!("a, b = {}, {}; A1.paths.P = {{ {{x=10,y=0,z=0}}, {{x=20,y=0,z=0}}, {{x=30,y=0,z=0}} }}", ids[0].0, ids[1].0)).unwrap();
    rt.take_commands();
    rt
}

fn presented(rt: &mut MissionRuntime) -> Vec<Presentation> {
    rt.take_commands()
        .into_iter()
        .map(|c| match c.kind {
            CommandKind::Edit(Edit::Present(p)) => p,
            other => panic!("not a presentation: {other:?}"),
        })
        .collect()
}

fn fades(p: &[Presentation]) -> Vec<Presentation> {
    p.iter().filter(|p| matches!(p, Presentation::Fade { .. })).cloned().collect()
}

fn call(name: &str, args: Vec<Arg>) -> Presentation {
    Presentation::Call { name: format!("A1.{name}"), args }
}

fn num(x: f64) -> Arg {
    Arg::Num(Fixed::from_f64(x))
}

#[test]
fn a_fade_takes_its_colour_and_starts_from_its_own_level() {
    let (view, db, ids) = scene();
    let mut rt = runtime(&view, &db, ids);
    const WHITE: [u8; 3] = [255; 3];
    // A colour other than 0 is white; a fade out begins on a clear screen.
    rt.eval::<()>("A1.FadeOut(1, 0, 1)").unwrap();
    assert_eq!(
        fades(&presented(&mut rt)),
        vec![
            Presentation::Fade { out: false, seconds: Fixed::ZERO, rgb: WHITE },
            Presentation::Fade { out: true, seconds: Fixed::ONE, rgb: WHITE },
        ]
    );
    // A delayed fade in covers the screen (black) at once and holds it through the delay.
    rt.eval::<()>("A1.FadeIn(1, 2, 0)").unwrap();
    assert_eq!(fades(&presented(&mut rt)), vec![Presentation::Fade { out: true, seconds: Fixed::ZERO, rgb: [0; 3] }]);
    let mut v = view.clone();
    let start = v.tick;
    let mut at = |secs: u64, rt: &mut MissionRuntime| {
        v.tick = start + secs * u64::from(sta_core::TICK_HZ);
        let mut out = Vec::new();
        rt.think(&v, &[], &mut out);
        out.into_iter()
            .filter_map(|c| match c.kind {
                CommandKind::Edit(Edit::Present(p @ Presentation::Fade { .. })) => Some(p),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert!(at(1, &mut rt).is_empty());
    assert_eq!(at(2, &mut rt), vec![Presentation::Fade { out: false, seconds: Fixed::ONE, rgb: [0; 3] }]);
}

#[test]
fn every_shot_form_is_taken_and_the_number_subtype_picks_point_or_speed() {
    let (view, db, [a, b]) = scene();
    let mut rt = runtime(&view, &db, [a, b]);
    // The three forms the stock missions never call: an object eye on a path target, and the
    // two no-target forms.
    rt.eval::<()>("A1.CineractiveShot(a, 'P', 1); A1.CineractiveShot(a, true); A1.CineractiveShot('P', 0.5, false)").unwrap();
    assert_eq!(
        presented(&mut rt),
        vec![
            call("CineractiveShot", vec![Arg::Entity(a), Arg::Text("P".into()), Arg::Int(1)]),
            call("CineractiveShot", vec![Arg::Entity(a), Arg::Bool(true)]),
            call("CineractiveShot", vec![Arg::Text("P".into()), num(0.5), Arg::Bool(false)]),
        ]
    );
    // In a cineractive the shot model takes them: an object eye looking along the offset track.
    rt.eval::<()>("A1.CineractiveStart(); A1.CineractiveShot(b, true)").unwrap();
    let cine = rt.cineractive();
    let shot = cine.shot.as_ref().unwrap();
    assert_eq!((shot.eye.what.clone(), shot.target.is_none(), shot.along_offset), (Track::Object(b), true, true));
}

#[test]
fn the_target_offset_and_the_track_left_shot_are_bound() {
    let (view, db, [a, b]) = scene();
    let mut rt = runtime(&view, &db, [a, b]);
    rt.eval::<()>(
        "A1.CineractiveTargetOffset(0, 10, 0, false); A1.CineractiveTargetOffset('P', 1, true); \
         A1.CineractiveShotTrackLeft('P', 0, 'P', 2, b); A1.CineractiveShotTrackLeft('P', 0, 'P', 2, 99999)",
    )
    .unwrap();
    assert_eq!(
        presented(&mut rt),
        vec![
            call("CineractiveTargetOffset", vec![num(0.0), num(10.0), num(0.0), Arg::Bool(false)]),
            call("CineractiveTargetOffset", vec![Arg::Text("P".into()), num(1.0), Arg::Bool(true)]),
            call("CineractiveShotTrackLeft", vec![Arg::Text("P".into()), Arg::Int(0), Arg::Text("P".into()), Arg::Int(2), Arg::Entity(b)]),
            // An object that is gone: the call still resets Done and changes no track.
            call("CineractiveShotTrackLeft", vec![Arg::Entity(EntityId::NONE)]),
        ]
    );
    assert!(rt.unsupported().is_empty(), "{:?}", rt.unsupported());
}
