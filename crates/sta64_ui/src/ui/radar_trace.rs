//! Opt-in campaign input diagnostics (#1464). The label describes the test
//! harness. Operating-system injection can produce ordinary pointer events.
//! What became of the commands is logged by the link (`sim_link::radar_trace`).
use bevy::diagnostic::FrameCount;
use bevy::prelude::*;

use crate::app::GameSet;
use crate::shared::camera::{CinematicCamera, Orbit};
use crate::shared::keys::{Action, KeyBindings};
use crate::shared::run::CineractiveState;
use crate::sim_link::{CommandQueue, Selection, SimLink, radar_trace::Trace};
use crate::input::camera_tactical::TacticalView;
use crate::ui::radar::RadarClick;

pub(super) fn install(app: &mut App) {
    let source = match std::env::var("STA64_RADAR_TRACE").as_deref() {
        Ok("manual") => "manual",
        Ok("automated") => "automated",
        _ => return,
    };
    app.insert_resource(Trace {
        source,
        ..default()
    })
    .add_message::<RadarClick>()
    .add_systems(
        Update,
        clicks.after(GameSet::Input).before(GameSet::SimLink),
    )
    .add_systems(Last, after_camera)
    .add_systems(OnExit(crate::app::AppState::InGame), clear);
}

fn clear(mut trace: ResMut<Trace>) {
    trace.waiting.clear();
    trace.clicked = false;
}

#[derive(bevy::ecs::system::SystemParam)]
struct CameraState<'w, 's> {
    orbit: Query<'w, 's, &'static Orbit>,
    tactical: Option<Res<'w, TacticalView>>,
    script: Option<Res<'w, CinematicCamera>>,
    movie: Option<Res<'w, CineractiveState>>,
}

impl CameraState<'_, '_> {
    fn record(&self, frame: u32, phase: &str) {
        let poses = self
            .orbit
            .iter()
            .map(|o| (o.focus, o.dist))
            .collect::<Vec<_>>();
        let tactical = self.tactical.as_ref().is_some_and(|v| v.is_active());
        let locked = self.script.as_ref().is_some_and(|s| s.locked);
        let shots = self.script.as_ref().map(|s| s.shots);
        let cutscene = self.movie.as_ref().is_some_and(|s| s.on);
        eprintln!(
            "radar frame={frame} {phase} focus_zoom={poses:?} tactical={tactical} script_locked={locked} shots={shots:?} cutscene={cutscene}"
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn clicks(
    mut trace: ResMut<Trace>,
    mut reader: MessageReader<RadarClick>,
    frame: Option<Res<FrameCount>>,
    camera: CameraState,
    link: Option<Res<SimLink>>,
    selection: Res<Selection>,
    input: (Option<Res<ButtonInput<KeyCode>>>, Option<Res<KeyBindings>>),
    queue: Res<CommandQueue>,
) {
    trace.frame = frame.map_or(0, |f| f.0);
    for click in reader.read() {
        trace.clicked = true;
        let tick = link.as_ref().map(|l| l.real_curr().tick);
        let modifiers = input
            .0
            .as_ref()
            .zip(input.1.as_ref())
            .map(|(keys, bindings)| {
                (
                    bindings.pressed(Action::AddModifier, keys),
                    bindings.pressed(Action::MoveModeModifier, keys),
                    keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]),
                )
            });
        eprintln!(
            "radar run={} frame={} tick={tick:?} click={click:?} selection={:?} queue_flip_alt={modifiers:?} pending={}",
            trace.source,
            trace.frame,
            selection.0,
            queue.0.len()
        );
        camera.record(trace.frame, "before");
    }
}

fn after_camera(mut trace: ResMut<Trace>, camera: CameraState) {
    if std::mem::take(&mut trace.clicked) {
        camera.record(trace.frame, "after");
    }
}
