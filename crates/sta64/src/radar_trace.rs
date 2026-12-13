//! Opt-in campaign input diagnostics (#1464). The label describes the test
//! harness. Operating-system injection can produce ordinary pointer events.
use super::*;
use crate::input::camera_cinematic::CinematicCamera;
use crate::input::camera_tactical::TacticalView;
use crate::input::keys::{Action, KeyBindings};
use crate::ui::presentation::CineractiveState;
use crate::ui::radar::RadarClick;
use crate::viewer::Orbit;
use bevy::diagnostic::FrameCount;

#[derive(Resource, Default)]
pub(super) struct Trace {
    source: &'static str,
    frame: u32,
    clicked: bool,
    waiting: BTreeMap<EntityId, (PlayerId, u32, u64)>,
}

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

impl Trace {
    pub(super) fn commands(&mut self, link: &mut SimLink, batch: &[Command]) {
        for command in batch.iter().filter(|c| c.player == link.player) {
            let CommandKind::Order(order) = &command.kind else {
                continue;
            };
            let (Order::Move {
                units, queue, to, ..
            }
            | Order::MoveWarp { units, queue, to }) = order
            else {
                continue;
            };
            for &id in units {
                let plan = link.source.get().movement_plan(id);
                let tick = link.curr.tick + 1;
                let seq = command.seq;
                let warp = matches!(order, Order::MoveWarp { .. });
                eprintln!(
                    "radar run={} frame={} command_tick={tick} seq={seq} unit={id:?} destination={to:?} warp={warp} queued={queue} previous_target_legs={plan:?}",
                    self.source, self.frame
                );
                self.waiting.insert(id, (command.player, seq, tick));
            }
        }
    }

    pub(super) fn observe(&mut self, before: &WorldView, after: &WorldView, events: &[SimEvent]) {
        self.waiting.retain(|&id, &mut (player, seq, tick)| {
            let status = if events.contains(&SimEvent::Rejected { player, seq }) {
                "rejected"
            } else {
                match (before.unit(id), after.unit(id)) {
                    (Some(old), Some(new)) if old.pos == new.pos => return true,
                    (Some(_), Some(_)) => "first_displacement",
                    _ => "missing",
                }
            };
            eprintln!(
                "radar frame={} tick={} clock={} unit={id:?} command_tick={tick} seq={seq} {status}",
                self.frame, after.tick, after.clock
            );
            false
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sta_sim::{Fixed, MoveStats, Sim, command::LocalRouter};

    #[test]
    fn a_queued_move_reports_the_existing_leg_and_first_change_without_affecting_the_sim() {
        let run = |enabled: bool| {
            let mut sim = Sim::new(7);
            let id = sim.spawn(
                0,
                SimVec3::ZERO,
                (Fixed::ZERO, Fixed::ONE),
                MoveStats::from_f32(140., 100., 1., 1., 1.),
            );
            let mut link = SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), PlayerId(0));
            let mut trace = Trace::default();
            let a = SimVec3::from_f32([0., 0., 800.]);
            let b = SimVec3::from_f32([100., 0., 800.]);
            for (to, queue) in [(a, false), (b, true)] {
                link.submit(CommandKind::Order(Order::Move {
                    units: vec![id],
                    to,
                    queue,
                    mode: None,
                }));
                link.tick_traced(enabled.then_some(&mut trace)).unwrap();
                let (target, legs) = link.source.get().movement_plan(id).unwrap();
                assert_eq!(target, Some(a));
                assert_eq!(legs, if queue { std::slice::from_ref(&b) } else { &[] });
            }
            for _ in 0..10 {
                link.tick_traced(enabled.then_some(&mut trace)).unwrap();
            }
            assert_ne!(link.curr.unit(id).unwrap().pos, SimVec3::ZERO);
            assert!(trace.waiting.is_empty());
            link.curr.digest
        };
        assert_eq!(run(false), run(true));
    }
}
