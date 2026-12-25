//! Movies, as the parts of the client that show or wait for them see them. `media` plays them.

use bevy::prelude::*;

/// Names one request, chosen by whoever asks (`media::MovieIds` hands them out).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MovieId(pub u64);

/// A request is over. Written by `media`.
#[derive(Message, Debug, Clone)]
pub struct MovieFinished {
    pub id: MovieId,
    pub name: String,
    pub outcome: MovieOutcome,
}

/// How a request ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MovieOutcome {
    /// Played to its end.
    Completed,
    /// The player skipped it.
    Skipped,
    /// Stopped by a `media::StopMovie`.
    Stopped,
    /// Could not be played (or broke off); the reason was logged.
    Failed(String),
}

impl MovieOutcome {
    /// Whatever the reason, the request is over: a script waiting for it goes on.
    pub fn is_done(&self) -> bool {
        true
    }
}

/// A movie a mission asked for: its request id and the name the script used. Written by `media::mission`.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct Requested {
    pub id: MovieId,
    pub name: String,
    /// Armada I clears its movie state immediately when the script calls StopMovie.
    pub bridge: bool,
}

/// Which HUD panel a [`PanelScreen`] feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelKind {
    /// The stock HUD's cinematic window (`cinematic*Area` of the gui cfg).
    Cinematic,
    /// The viewscreen panel of the generic (LCARS) HUD.
    Viewscreen,
}

/// The image a mission's in-panel movie is written to, and the kind of panel that shows it.
/// The HUD panel that shows it inserts this resource (and removes it when it has no panel
/// rectangle); without one, a mission's in-panel movie plays full screen.
#[derive(Resource, Clone)]
pub struct PanelScreen {
    pub image: Handle<Image>,
    pub kind: PanelKind,
}

/// The image an Armada I mission's bridge movie (`PlayBridgeMovie`) is written to. The bridge
/// scene's overlay (`ui::bridge_scene`) inserts it while an Armada I game runs and shows
/// the picture inside the bridge frame. `PlayCinematicMovie` uses [`PanelScreen`].
#[derive(Resource, Clone)]
pub struct BridgeScreen {
    pub image: Handle<Image>,
}

/// Whether the intro plays. `--nointro` clears it; a settings screen can too.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntroSettings {
    pub enabled: bool,
}

impl Default for IntroSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// What `media` plays or has waiting. Written by `media` after it took this frame's requests.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MoviesPlaying {
    /// A movie is on screen or waiting for the screen.
    pub busy: bool,
    /// The images of the panels a movie plays in or waits for.
    pub panels: Vec<AssetId<Image>>,
}

impl MoviesPlaying {
    /// A movie is playing in the panel that shows `image`, or waits for it.
    pub fn panel_busy_for(&self, image: &Handle<Image>) -> bool {
        self.panels.contains(&image.id())
    }
}
