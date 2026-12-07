//! Mission movie events to playback (MED-03).
//!
//! A mission raises `Presentation::Movie { name, in_panel, skippable }` for
//! `Media:playMovie` (MMM, full screen), `PlayCinematicMovie` (Armada II, the HUD's
//! cinematic panel, `in_panel`). Armada I uses `BridgeMovie` for the bridge
//! scene's [`BridgeScreen`] and `PlayCinematicMovie` for the HUD's [`PanelScreen`].
//! They and the matching stop events arrive as `SimMsg`;
//! this system turns them into [`PlayMovie`] / [`StopMovie`] messages. The
//! report that a movie is over is the [`MovieFinished`](super::MovieFinished)
//! message with the id returned in [`Requested`]; the client side that answers
//! the script with it is UI-30's, which reads [`Requested`] and `MovieFinished`.

use bevy::prelude::*;
use sta_sim::SimEvent;
use sta_sim::present::{Arg, Presentation};

use super::{BridgeScreen, MovieFinished, MovieId, MovieIds, MovieOutcome, MovieTarget, PanelScreen, PlayMovie, StopMovie};
use crate::sim_link::SimMsg;

/// A movie a mission asked for: its request id and the name the script used.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct Requested {
    pub id: MovieId,
    pub name: String,
    /// Armada I clears its movie state immediately when the script calls StopMovie.
    pub bridge: bool,
}

/// Place a generic panel movie or an Armada I bridge clip. Armada I HUD
/// clips use the cinematic panel explicitly.
pub(crate) fn target_for(in_panel: bool, bridge: Option<&BridgeScreen>, panel: Option<&PanelScreen>) -> MovieTarget {
    match (in_panel, bridge, panel) {
        (true, Some(b), _) => MovieTarget::Panel(b.image.clone()),
        (true, None, Some(p)) => MovieTarget::Panel(p.image.clone()),
        // No panel to show it on yet (the HUD has no cinematic panel): the whole screen stands in for it.
        _ => MovieTarget::Fullscreen,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn bridge(
    mut events: MessageReader<SimMsg>,
    mut finished: MessageReader<MovieFinished>,
    mut active_a1_movie: Local<Option<MovieId>>,
    mut ids: ResMut<MovieIds>,
    panel: Option<Res<PanelScreen>>,
    bridge: Option<Res<BridgeScreen>>,
    mut play: MessageWriter<PlayMovie>,
    mut stop: MessageWriter<StopMovie>,
    mut requested: MessageWriter<Requested>,
    mut commands: Commands,
) {
    for f in finished.read() {
        if Some(f.id) == *active_a1_movie {
            *active_a1_movie = None;
        }
    }
    for SimMsg(e) in events.read() {
        let SimEvent::Present(p) = e else { continue };
        match p {
            Presentation::Movie { name, in_panel, skippable } => {
                let target = target_for(*in_panel, bridge.as_deref(), panel.as_deref());
                let id = ids.next();
                requested.write(Requested { id, name: name.clone(), bridge: false });
                play.write(PlayMovie { id, name: name.clone(), target, skippable: *skippable, plays: 1 });
            }
            Presentation::BridgeMovie { name, plays } => {
                let target = target_for(true, bridge.as_deref(), panel.as_deref());
                let id = ids.next();
                *active_a1_movie = Some(id);
                requested.write(Requested { id, name: name.clone(), bridge: true });
                play.write(PlayMovie { id, name: name.clone(), target, skippable: false, plays: *plays });
            }
            Presentation::Call { name, args } if name == "A1.PlayCinematicMovie" => {
                let [Arg::Text(name), Arg::Int(plays)] = args.as_slice() else { continue };
                let Ok(plays) = i32::try_from(*plays) else { continue };
                let id = ids.next();
                requested.write(Requested { id, name: name.clone(), bridge: true });
                if let Some(panel) = panel.as_deref() {
                    *active_a1_movie = Some(id);
                    play.write(PlayMovie { id, name: name.clone(), target: MovieTarget::Panel(panel.image.clone()), skippable: false, plays });
                } else {
                    commands.write_message(MovieFinished {
                        id, name: name.clone(), outcome: MovieOutcome::Failed("cinematic panel unavailable".into()),
                    });
                }
            }
            Presentation::StopBridgeMovie => {
                if let Some(id) = active_a1_movie.take() {
                    stop.write(StopMovie(Some(id)));
                }
            }
            Presentation::StopMovie => {
                stop.write(StopMovie(None));
            }
            _ => {}
        }
    }
}
