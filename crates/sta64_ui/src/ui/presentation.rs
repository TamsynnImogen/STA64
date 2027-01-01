//! What a mission shows the player, and the answers it waits for (UI-30).
//!
//! A mission raises `SimEvent::Present(Presentation)` (see `sta_sim::present`); the
//! client consumes it here (text and fades), in `input/camera_cinematic.rs` (the
//! camera) and in `media/mission.rs` (movies, MED-03). Nothing in `ui/hud/` is
//! touched; the objectives list is an overlay of the UI kit, outside the HUD.
//!
//! | request | shown here | evidence |
//! |---|---|---|
//! | `Title`, `RemoveTitle`, A1 `ShowTitle` / `ShowSubtitle` placement, A2 `ShowTitle` / `ShowSubtitle` placement (x < 0 centred), A2 `UI.addTitle` / `addSubtitle` with x, y, seconds | text at a canvas position, until its seconds run out or it is removed | A2 canvas 1600x1200 and the default places (50,50) / (50,1000) from Fleet Ops Roots' Lua, A1 640x480 rect from the A1 mission DLLs; title colour: typed titles blue, subtitles white (read from the executable, static); stock A2 title font **not measured** |
//! | `Fade` | a full-screen black rectangle, alpha ramped over `seconds` | `ScreenFade` is a black rectangle in the original; the A1 argument meanings beyond seconds **not measured** |
//! | `Cineractive { skippable }` | state in [`CineractiveState`]; Space skips a skippable one ([`ScriptReply::CineractiveSkipped`]: the script's cancel), caps release it ([`ScriptReply::CineractiveReleased`]); the camera is `camera_cinematic` (UI-36 shot model) | `cineractiveCancel` (A2) / `switch_camera_shot` (A1) is Space in `Input.map`; no letterbox exists in the original's data or executables, so none is drawn |
//! | objectives and briefing (host state, not a `Presentation`) | the modal panel of [`ObjectivesView`], toggled with Alt+O | rectangles of `objectivesPanelArea` and the text areas in A2 stock `gui_glob16x12.cfg`, the A1 `gui_glob.cfg` panel; the completed-line tick **not measured** |
//! | a message box ([`MessageBox`]): A2 `MessageDisplay_Set_Text_From_File` | the same panel with an OK button, a title and a body | the original's message display reuses the objectives keys (read from the executable, static) |
//! | `Movie`, `StopMovie` | MED-03; an in-panel movie goes to the HUD's cinematic window or viewscreen (UI-39, `ui/hud/cinematic.rs`) | the Armada II call raises the cinematic view (executable, static); the Armada I clip's rectangle inside the bridge scene is read from the executable (static) |
//! | A1 `PreLoadBridgeScene`, `SetBridgeSceneRace`, `ShowBridgeScene`, `ShowBridgeOnScreen` | typed as [`BridgeScene`] and kept in [`BridgeState`]; [`super::bridge_scene`] draws the frame and layers with the cutscene or `PlayBridgeMovie` clip in its opening | race number 1 to 4 from the stock scripts; `ShowBridgeOnScreen` selects the clip's screen over the live cutscene (executable, static; measured) |
//! | `Sound`, `StopSound` | [`PlayScriptSound`] (its own stream, mixed with what plays, no queue or cut) / [`StopScriptSound`] (that stream alone; a stale id is ignored) (the audio lane resolves the name); the script's `IsAudioMessageDone` turns true when the clip's length has played ([`ScriptReply::SoundDone`], from `audio::SoundStarted`), at once if nothing plays it | clip length from the decoded file; the wait is measured for A1 only, for A2 and Fleet Ops **not measured** |
//! | `WaitForKey` | Resume the mission's Enter wait after the presentation panels close | `ScriptReply::EnterKeyDone` |
//! | `Message`, `RemoveMessage`, `TeamText` | overlay text and the HUD's team text line ([`super::script_text`]) on the GUI canvas (`cfgSCREEN_WIDTH` x `cfgSCREEN_HEIGHT`, the titles' canvas), by-line justifications aligning each line | the Roots loader's source and the executable, static |
//! | `NebulaSpin` | the tumble weights of a map nebula (by region) or of a script-made nebula unit (by unit) ([`crate::render::stock::nebula_light::ScriptNebulaSpins`]) | the loader's source and the executable, static |
//! | `ChatPrompt` | the open chat box's prompt (`cheats::input`) | executable, static |
//! | `Music` (looped), `StopMusic` | [`ScriptSounds::track`]: it takes the place of the race's play list until it is stopped (`audio::music`) | the loader's call names, not measured |
//! | `Effect`, other `Call`s | Handled in other lanes or listed once in [`Unhandled`] | |
//!
//! While a cineractive is on, the HUD and the notices are hidden and the fog layers are not drawn (the cinematic view's render list holds no HUD panel and the terrain pass draws fog and shroud only in the RTS view: Refit, read from the executable, static), and its end clears the fade.
//!
//! [`PresentationLog`] (opt in by inserting it) records every presentation request with the sim tick it was consumed on, for tests and mission timeline tools.
//!
//! The mission host stamps [`ScriptReply`] messages as player commands, so a
//! mission replay can deliver each reply at the recorded tick.

use std::collections::{BTreeMap, HashMap, VecDeque};

use bevy::prelude::*;
use bevy::time::Real;
use sta_mission::api::{Objective, ObjectiveBriefing, ObjectiveState};
use sta_sim::SimEvent;
use sta_sim::present::{Arg, Presentation};

use crate::app::{AppState, GameSet};
use crate::shared::run::Flow;
use crate::shared::movies::{MovieFinished, MovieId, MovieOutcome, MoviesPlaying, Requested};
use crate::sim_link::{FadeScriptSound, PlayScriptSound, SimLink, SimMsg, StopScriptSound};
use crate::shared::i18n::Strings;
use crate::ui::notices::{ChatRoot, NoticeRoot, feed::FeedRoot};
use crate::render::sprite_font::{SpriteTextStyle, StockRoleMark, sprite_text_styled};
use crate::render::stock_font::{HAlign, StockRole, VAlign};
use crate::ui::theme::{ButtonClicked, Theme, button_marked, font_role};
use crate::shared::widgets::UiButton;

use crate::shared::run::{CineractiveState, InGameMenu, MissionWindow, cutscene_running};

/// A1's bridge-scene calls as typed events (the sim raises them as untyped `Presentation::Call`s).
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum BridgeScene {
    /// `PreLoadBridgeScene(type)`: load a race's bridge ahead of showing it.
    Preload { race: i32 },
    /// `SetBridgeSceneRace(type)`: the race of the bridge to show.
    SetRace { race: i32 },
    /// `ShowBridgeScene(flag)`: the bridge scene is shown or hidden.
    Show(bool),
    /// `ShowBridgeOnScreen(flag)`: the viewscreen of the scene is on or off.
    OnScreen(bool),
}

impl BridgeScene {
    /// The typed form of an `A1.<bridge call>` presentation call, `None` for any other call or
    /// for arguments of the wrong kind.
    pub fn from_call(name: &str, args: &[Arg]) -> Option<Self> {
        match (name, args) {
            ("A1.PreLoadBridgeScene", [Arg::Int(n), ..]) => Some(Self::Preload { race: *n as i32 }),
            ("A1.SetBridgeSceneRace", [Arg::Int(n), ..]) => Some(Self::SetRace { race: *n as i32 }),
            ("A1.ShowBridgeScene", [Arg::Bool(b)]) => Some(Self::Show(*b)),
            ("A1.ShowBridgeOnScreen", [Arg::Bool(b)]) => Some(Self::OnScreen(*b)),
            _ => None,
        }
    }
}

/// What the bridge calls last said, drawn by [`super::bridge_scene`]; the state is for the
/// HUD and tests to read.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct BridgeState {
    pub preloaded: Option<i32>,
    pub race: Option<i32>,
    pub shown: bool,
    pub on_screen: bool,
    /// Changes on every call that restarts the bridge layers, including repeated calls.
    pub(super) layer_restart: u64,
}

pub(super) fn bridge_state(mut events: MessageReader<BridgeScene>, mut state: ResMut<BridgeState>) {
    for e in events.read() {
        match e {
            BridgeScene::Preload { race } => state.preloaded = Some(*race),
            BridgeScene::SetRace { race } => {
                state.race = Some(*race);
                state.layer_restart = state.layer_restart.wrapping_add(1);
            }
            BridgeScene::Show(b) => {
                state.shown = *b;
                state.layer_restart = state.layer_restart.wrapping_add(1);
            }
            BridgeScene::OnScreen(b) => state.on_screen = *b,
        }
    }
}

/// Global z of the script's titles, its objectives panel and its fade; the pause box and the in-game menu
/// sit above ([`super::pause_box::PAUSE_BOX_Z`], [`super::ingame_menu::MENU_Z`]), the bridge scene below
/// all of them ([`super::bridge_scene::BRIDGE_SCENE_Z`]).
pub const TITLES_Z: i32 = 900;
pub const OBJECTIVES_Z: i32 = 920;
pub const FADE_Z: i32 = 950;

/// A2's layout space (stock `screenWidth` / `screenHeight` of `gui_glob16x12.cfg`).
pub const A2_CANVAS: Vec2 = Vec2::new(1600.0, 1200.0);
/// The script title's RGB scale moves by the game's elapsed time per tick.
/// One second from clear to full colour or back (A1/A2 executables, static).
const SCRIPT_TITLE_FADE_SECS: f32 = 1.0;
/// Typed titles (`ShowTitle`, both games) are drawn in this colour, hard-coded in each
/// executable (read from the executable, static); subtitles are white. Title colour and font should
/// become profile or mod data (TODO.md).
pub const TITLE_COLOUR: [f32; 3] = [0.0, 0.5, 1.0];

/// The text colour of a title or subtitle, before any fade level.
pub fn title_colour(subtitle: bool) -> [f32; 3] {
    if subtitle { [1.0; 3] } else { TITLE_COLOUR }
}

/// Where A1's `ShowTitle(x, y, w, h)` puts the text, in 480-unit-high canvas units from the window's
/// top-left: centred in the rectangle by the width and height the default font would give it
/// (5 units a letter and one between letters, 10 high; read from the executable, static). The stock title's size and font are not measured (a screenshot suggests about twice this, unconfirmed); ours uses the theme's heading size. The
/// window's aspect does not enter: the units are fractions of its height, so a wide window shows the
/// same margins in proportion to its height, with no 4:3 box around it.
pub fn a1_title_at(rect: [f32; 4], text: &str) -> Vec2 {
    let measured: f32 = text.chars().map(|c| if c == '\'' { 2.0 } else if c == ' ' { 4.0 } else { 6.0 }).sum();
    Vec2::new(rect[0] + (rect[2] - 1.0 - measured) * 0.5, rect[1] + (rect[3] - 1.0 - 10.0) * 0.5)
}

/// A1's layout space.
pub const A1_CANVAS: Vec2 = Vec2::new(640.0, 480.0);
/// Where a title with no placement goes (Roots' `addTitle(.., 50, 50, ..)`).
pub const TITLE_AT: Vec2 = Vec2::new(50.0, 50.0);
/// Where a subtitle with no placement goes (Roots' `addSubtitle(.., 50, 1000, ..)`).
pub const SUBTITLE_AT: Vec2 = Vec2::new(50.0, 1000.0);

/// Alt+O opens and closes the objectives panel (`objectives_toggle` of `Input.map`).
pub const OBJECTIVES_KEY: KeyCode = KeyCode::KeyO;

/// Request kinds nobody consumed, each counted, the first one logged.
#[derive(Resource, Default, Debug)]
pub struct Unhandled {
    seen: BTreeMap<String, u32>,
}

impl Unhandled {
    /// Counts one request of `what`; true (and a log line) the first time.
    pub fn note(&mut self, what: &str) -> bool {
        let n = self.seen.entry(what.to_owned()).or_insert(0);
        *n += 1;
        if *n == 1 {
            warn!("mission presentation: '{what}' is not shown yet");
        }
        *n == 1
    }

    pub fn count(&self, what: &str) -> u32 {
        self.seen.get(what).copied().unwrap_or(0)
    }

    /// Every kind seen with its count, in name order.
    pub fn list(&self) -> Vec<(&str, u32)> {
        self.seen.iter().map(|(k, v)| (k.as_str(), *v)).collect()
    }
}

/// An answer for the script.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScriptReply {
    /// A movie the mission asked for is over (skipped or ended).
    MovieDone { id: MovieId, name: String },
    /// The player closed message `id` of a [`MessageBox`].
    MessageDismissed { id: u32 },
    /// The player skipped the cineractive (the skip key): the script hears
    /// `isCineractiveCancel` and ends it itself; MMM ends a skippable one with
    /// `cineractiveFinish(true)`.
    CineractiveSkipped,
    /// The cineractive is ended for the script (a cap of [`skip_cineractive`], a script fault,
    /// the mission's end): the camera is the player's again whatever the script does.
    CineractiveReleased,
    /// A message the mission started with `Presentation::Sound { id, .. }` has played to its end
    /// (the clip's length, from the audio layer) or could not be played: the script's
    /// `IsAudioMessageDone(id)` reads true from here on.
    SoundDone { id: u32 },
    /// The player pressed Enter for a script waiting on this id.
    EnterKeyDone { id: u32 },
}

impl ScriptReply {
    pub fn mission_reply(&self) -> sta_sim::present::MissionReply {
        use sta_sim::present::MissionReply;
        match *self {
            Self::MovieDone { .. } => MissionReply::MovieDone,
            Self::MessageDismissed { id } => MissionReply::MessageDismissed(id),
            Self::SoundDone { id } => MissionReply::SoundDone(id),
            Self::CineractiveSkipped => MissionReply::CineractiveSkipped,
            Self::CineractiveReleased => MissionReply::CineractiveReleased,
            Self::EnterKeyDone { id } => MissionReply::EnterKeyDone(id),
        }
    }
}

/// The mission messages (`Presentation::Sound`) that have not ended yet, oldest first. A message
/// ends when its clip has played for its length (reported by the audio layer as
/// [`crate::shared::sound::SoundStarted`]), is stopped by the script, or at once when there is no audio
/// layer or the clip does not resolve. `left` is the playing time still to run, known once the
/// audio layer has taken the request.
#[derive(Resource, Default, Debug)]
pub struct ScriptSounds {
    pending: Vec<(u32, Option<f32>)>,
    /// The sim tick last seen, to notice a restart in place (the tick going back).
    last_tick: u64,
    /// The ids of the music tracks (`A2.PlayMusic`) among the messages.
    music: Vec<u32>,
    /// Seconds left of the fade-out of the cutscene's music; the ambient music waits for it.
    fade_left: f32,
    /// The looped track (`Media:playMusic`) that plays in place of the race's play list.
    track: Option<String>,
}

/// The fade-out of a script's music track when the opening cutscene ends, in seconds. INTERIM:
/// the original's rule at that point (cut, fade or let the track finish) is not measured.
pub const CUTSCENE_MUSIC_FADE_SECS: f32 = 1.5;

impl ScriptSounds {
    /// Notes the sim's tick; true when it went back, which is a restart of the mission in place.
    fn restarted(&mut self, tick: u64) -> bool {
        let back = tick < self.last_tick;
        self.last_tick = tick;
        back
    }

    /// The cutscene ended: the script music tracks still playing are to fade out over
    /// [`CUTSCENE_MUSIC_FADE_SECS`] (the ids returned), and the ambient music waits that long.
    fn end_cutscene(&mut self) -> Vec<u32> {
        let pending = &self.pending;
        self.music.retain(|id| pending.iter().any(|p| p.0 == *id));
        let faded = std::mem::take(&mut self.music);
        if !faded.is_empty() {
            self.fade_left = CUTSCENE_MUSIC_FADE_SECS;
        }
        faded
    }

    /// Whether the cutscene's music is still fading out (the ambient music director is held meanwhile).
    pub fn music_fading(&self) -> bool {
        self.fade_left > 0.0
    }

    /// The looped track that takes the place of the race's play list, until the script stops it.
    pub fn track(&self) -> Option<&str> {
        self.track.as_deref()
    }

    /// Whether a script message or track is still playing: the event voices stay silent meanwhile
    /// (`audio` voices).
    pub fn any_playing(&self) -> bool {
        !self.pending.is_empty()
    }

    /// A message `id` playing, as a test of another module needs one without an audio layer.
    pub fn start_for_test(&mut self, id: u32) {
        self.pending.push((id, Some(60.0)));
    }

    /// The ids of the messages still playing (for tests).
    pub fn playing(&self) -> Vec<u32> {
        self.pending.iter().map(|p| p.0).collect()
    }
}

/// The [`MessageBox::id`] of the Armada II family's message window, which no script waits for.
pub const SCRIPT_MESSAGE: u32 = 0;

/// A message for the player, with an OK button. One with the id of a message that is still open replaces it.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct MessageBox {
    pub id: u32,
    pub title: String,
    pub text: String,
}

/// How long (real seconds) a cineractive the script made non-skippable holds the player before
/// Space or Esc may end it anyway. A skippable one ends at once.
pub const SKIP_GRACE_SECS: f32 = 10.0;
/// The longest a cineractive may hold the player (real seconds): then it ends by itself, so a
/// script that never ends it (a lost reply, an aborted callback, a path of speed 0) cannot leave
/// the player without camera and input for good. The longest stock intro read is A2 fed10's
/// first shot, 184 s to its end (shot model, static); Roots intros run under a minute.
pub const MAX_HOLD_SECS: f32 = sta_mission::cineractive::MAX_HOLD_SECS as f32;
/// After a skip, how long (real seconds) the script has to end the cineractive itself (A1 fed1
/// plays a 5 s zoom-out first) before it is released for it.
pub const AFTER_SKIP_SECS: f32 = 30.0;

/// How long the current cineractive has held the player.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct CineractiveClock {
    /// Real seconds a cineractive has held the player; kept across a brief gap, so a script that
    /// raises it again as soon as it ends does not earn a fresh grace and cap each time.
    pub held: f32,
    /// How long no cineractive has been on.
    off_for: f32,
    /// Real seconds since the player skipped this cineractive, if they did.
    pub skipped_for: Option<f32>,
}

/// A cineractive that has been off this long (real seconds) counts as over: the next one starts a new hold.
pub const NEW_HOLD_AFTER_SECS: f32 = 5.0;

/// A host-level record of the mission's presentation requests, in arrival order, with the sim
/// tick of the view that carried them. Opt in: insert the resource (tests, timeline tools).
#[derive(Resource, Default, Debug, Clone)]
pub struct PresentationLog(pub Vec<(u64, Presentation)>);

/// Event voice lines (unit acknowledgements and alerts, advisor lines) are dropped, not queued,
/// while a script's audio plays (any `AudioMessage` or `PlayMusic` stream), the cineractive view
/// is on, or a movie plays. Read from the Armada II executable, static: the event audio queue
/// refuses a request in each of those states. Applied to Armada I and the Fleet Operations family
/// as well: not established there. Not measured on the running original.
pub fn event_voices_silenced(cutscene: bool, sounds: Option<&ScriptSounds>, movies: Option<&MoviesPlaying>) -> bool {
    cutscene || sounds.is_some_and(ScriptSounds::any_playing) || movies.is_some_and(|m| m.busy)
}

/// Where a title goes: the canvas it is placed in and its top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub canvas: Vec2,
    pub at: Vec2,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TitleItem {
    pub id: u32,
    pub text: String,
    pub subtitle: bool,
    pub place: Place,
    /// Seconds left; `None` until removed.
    pub left: Option<f32>,
    /// An A1 title's rectangle `[x, y, w, h]` on the 640x480 canvas, and seconds shown.
    pub a1_rect: Option<[f32; 4]>,
    /// An A2 `ShowTitle` / `ShowSubtitle` with a negative x: centred across the screen at `place.at.y`.
    pub centred: bool,
    /// This title follows a stock script's show/remove fade flags.
    script_fade: bool,
    /// The fade level (RGB scale) when the title is held: 0 to 1 over [`SCRIPT_TITLE_FADE_SECS`]
    /// while it fades in (the script's flag), then held; `age` counts seconds into the fade in.
    pub age: f32,
    /// Seconds since `RemoveTitle(id, true)` began the fade out, which takes the level down at
    /// the same rate and drops the title when it reaches 0 (read from the executable, static).
    pub out: Option<f32>,
}

impl TitleItem {
    /// The fade-in level less what the fade-out has taken.
    pub fn level(&self) -> f32 {
        if !self.script_fade {
            return 1.0;
        }
        (self.age.min(SCRIPT_TITLE_FADE_SECS) / SCRIPT_TITLE_FADE_SECS - self.out.unwrap_or(0.0) / SCRIPT_TITLE_FADE_SECS).max(0.0)
    }
}

/// The titles and subtitles on screen.
#[derive(Resource, Default, Debug)]
pub struct Titles {
    pub items: Vec<TitleItem>,
    dirty: bool,
}

impl Titles {
    /// Take every title down (the layer redraws).
    pub fn clear(&mut self) {
        self.items.clear();
        self.dirty = true;
    }

    fn add(&mut self, item: TitleItem) {
        self.items.retain(|t| t.id != item.id);
        self.items.push(item);
        self.dirty = true;
    }

    /// `RemoveTitle(id, true)`: fade out, then go. A title already going stays on its course.
    fn fade_out(&mut self, id: u32) {
        if let Some(t) = self.items.iter_mut().find(|t| t.id == id && t.out.is_none()) {
            t.out = Some(0.0);
            self.dirty = true;
        }
    }

    fn remove(&mut self, id: u32) {
        let n = self.items.len();
        self.items.retain(|t| t.id != id);
        self.dirty |= n != self.items.len();
    }

    fn tick(&mut self, dt: f32) {
        let n = self.items.len();
        for t in &mut self.items {
            if let Some(l) = &mut t.left {
                *l -= dt;
            }
        }
        self.items.retain(|t| t.left.is_none_or(|l| l > 0.0));
        self.dirty |= n != self.items.len();
        for t in self.items.iter_mut().filter(|t| t.script_fade) {
            if let Some(o) = &mut t.out {
                *o += dt;
                self.dirty = true;
            } else if t.age < SCRIPT_TITLE_FADE_SECS {
                t.age += dt;
                self.dirty = true;
            }
        }
        let n = self.items.len();
        self.items.retain(|t| t.out.is_none() || t.level() > 0.0);
        self.dirty |= n != self.items.len();
    }
}

/// The screen fade: alpha of black now, and where it is going.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct FadeState {
    pub alpha: f32,
    target: f32,
    rate: f32,
    pub rgb: [u8; 3],
    /// A fade was asked for since the cineractive began.
    touched: bool,
}

impl FadeState {
    fn start(&mut self, out: bool, seconds: f32, rgb: [u8; 3]) {
        self.rgb = rgb;
        self.target = if out { 1.0 } else { 0.0 };
        if seconds <= 0.0 {
            self.alpha = self.target;
            self.rate = 0.0;
        } else {
            // Runs on from the alpha it is at, so a fade never flashes the other way first.
            self.rate = 1.0 / seconds;
        }
    }

    fn tick(&mut self, dt: f32) {
        if self.rate > 0.0 {
            let step = self.rate * dt;
            self.alpha = if self.target > self.alpha { (self.alpha + step).min(self.target) } else { (self.alpha - step).max(self.target) };
            if self.alpha == self.target {
                self.rate = 0.0;
            }
        }
    }
}

/// Movie requests of the mission not yet reported over.
#[derive(Resource, Default)]
struct PendingMovies(HashMap<MovieId, bool>);

/// The objectives panel: the host fills it from the mission and shows it.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct ObjectivesView {
    pub visible: bool,
    pub title: String,
    pub briefing: String,
    /// The file's text after its first goal (a hint), drawn under the goals.
    pub notes: String,
    pub items: Vec<ObjectiveLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectiveLine {
    pub text: String,
    pub state: ObjectiveState,
}

impl ObjectivesView {
    /// The panel's content from the mission runtime's objectives and file-backed
    /// briefing (`MissionRuntime::objectives`, `objective_briefing`); visibility kept.
    pub fn fill(&mut self, objectives: &[Objective], briefing: Option<&ObjectiveBriefing>) {
        self.title = briefing.map(|b| b.title.clone()).unwrap_or_default();
        self.briefing = briefing.map(|b| b.text.clone()).unwrap_or_default();
        self.notes = briefing.map(|b| b.notes.clone()).unwrap_or_default();
        self.items = objectives
            .iter()
            .map(|o| ObjectiveLine { text: if o.description.is_empty() { o.title.clone() } else { format!("{}: {}", o.title, o.description) }, state: o.state })
            .collect();
    }
}

/// Messages waiting for their OK; the front one is shown.
#[derive(Resource, Default)]
struct MessageQueue(VecDeque<MessageBox>);

/// The mission may queue more than one Enter wait.
#[derive(Resource, Default)]
struct EnterWaits(VecDeque<u32>);

/// A message box, the objectives panel or an Enter wait of the mission is waiting for the player's
/// Enter (or OK): what a scripted player answers (the headless mission renderer).
pub fn waits_for_enter(world: &World) -> bool {
    world.get_resource::<MessageQueue>().is_some_and(|q| !q.0.is_empty())
        || world.get_resource::<ObjectivesView>().is_some_and(|v| v.visible)
        || world.get_resource::<EnterWaits>().is_some_and(|e| !e.0.is_empty())
}

fn text_of(strings: Option<&Strings>, text: &str) -> String {
    // A string id resolves in the mounted table; anything else is shown as given.
    strings.map_or(text, |s| s.game_text(text)).to_owned()
}

fn place_of(subtitle: bool) -> Place {
    Place { canvas: A2_CANVAS, at: if subtitle { SUBTITLE_AT } else { TITLE_AT } }
}

fn num(a: &Arg) -> Option<f32> {
    match a {
        Arg::Num(n) => Some(n.to_f32()),
        Arg::Int(i) => Some(*i as f32),
        _ => None,
    }
}

/// What a mission's script sets for the whole client, one parameter of [`consume`]: the sound
/// multiplier and the view's limits.
#[derive(bevy::ecs::system::SystemParam)]
pub struct MissionSettings<'w> {
    mute: ResMut<'w, crate::shared::sound::SoundMute>,
    view: ResMut<'w, crate::render::cull::ScriptView>,
    enter: ResMut<'w, EnterWaits>,
    glows: ResMut<'w, crate::render::fx::stock_transport::TransporterSlots>,
    spins: Option<ResMut<'w, crate::render::stock::nebula_light::ScriptNebulaSpins>>,
    messages: MessageWriter<'w, MessageBox>,
}

#[allow(clippy::too_many_arguments)]
pub fn consume(
    mut events: MessageReader<SimMsg>,
    strings: Option<Res<Strings>>,
    mut titles: ResMut<Titles>,
    mut fade: ResMut<FadeState>,
    mut cineractive: ResMut<CineractiveState>,
    mut clock: ResMut<CineractiveClock>,
    mut unhandled: ResMut<Unhandled>,
    mut play: MessageWriter<PlayScriptSound>,
    mut stop: MessageWriter<StopScriptSound>,
    mut log: Option<ResMut<PresentationLog>>,
    link: Option<Res<crate::sim_link::SimLink>>,
    mut sounds: ResMut<ScriptSounds>,
    reports: Option<Res<crate::shared::sound::ReportsSoundLengths>>,
    mut replies: MessageWriter<ScriptReply>,
    mut bridge: MessageWriter<BridgeScene>,
    mut settings: MissionSettings,
) {
    let MissionSettings { mute, view, enter, glows, spins, messages } = &mut settings;
    for SimMsg(e) in events.read() {
        let SimEvent::Present(p) = e else { continue };
        if let Some(log) = log.as_mut() {
            log.0.push((link.as_deref().map_or(0, |l| l.curr().tick), p.clone()));
        }
        match p {
            Presentation::Title { id, text, subtitle, seconds } => titles.add(TitleItem {
                id: *id,
                text: text_of(strings.as_deref(), text),
                subtitle: *subtitle,
                place: place_of(*subtitle),
                left: seconds.map(|s| s.to_f32()),
                a1_rect: None,
                centred: false,
                script_fade: false,
                age: 0.0,
                out: None,
            }),
            Presentation::RemoveTitle { id } => titles.remove(*id),
            Presentation::Fade { out, seconds, rgb } => {
                // The first fade a cineractive asks for, when it is a fade in, comes up from black:
                // the stock openings call `fadeIn` at their first tick and begin black, so nothing of
                // the RTS view shows before the first shot (the original's start colour is inferred:
                // not measured; a fade in on a screen already faded out runs from there as before).
                // An instant fade in on a clear screen (a script clearing a held fade) is neither a
                // first fade nor a start from black.
                let instant_clear = !*out && seconds.to_f32() <= 0.0 && fade.alpha == 0.0;
                if !*out && cineractive.on && !fade.touched && fade.alpha == 0.0 && !instant_clear {
                    fade.alpha = 1.0;
                }
                fade.touched |= !instant_clear;
                fade.start(*out, seconds.to_f32(), *rgb);
            }
            Presentation::Cineractive { on, skippable } => {
                // A new cineractive (even one started in the frame the last one ended) can be skipped anew.
                if !(*on && cineractive.on) {
                    clock.skipped_for = None;
                }
                // The fade is the cinematic view's own (`ScreenFade` is in that view's render list
                // only, read from the executable by Refit, static): the view that comes back
                // starts clear, so a script that fades out and ends the cineractive in the same
                // breath (the Roots missions do) hands over a visible game, not a black one.
                if !*on && cineractive.on {
                    *fade = FadeState::default();
                }
                *cineractive = CineractiveState { on: *on, skippable: *on && *skippable };
            }
            // A2 `UI.addTitle(text, x, y, seconds, flag)`: the placement the typed form lacks.
            Presentation::Call { name, args } if name == "UI.addTitle" || name == "UI.addSubtitle" => {
                let subtitle = name == "UI.addSubtitle";
                if let [Arg::Int(id), Arg::Text(text), x, y, secs, _] = args.as_slice()
                    && let (Some(x), Some(y), Some(secs), Ok(id)) = (num(x), num(y), num(secs), u32::try_from(*id))
                {
                    titles.add(TitleItem { id, text: text_of(strings.as_deref(), text), subtitle, place: Place { canvas: A2_CANVAS, at: Vec2::new(x, y) }, left: (secs > 0.0).then_some(secs), a1_rect: None, centred: false, script_fade: false, age: 0.0, out: None });
                } else {
                    unhandled.note(name);
                }
            }
            // A1 `ShowTitle(x, y, w, h, text, flag)`, queued after the typed title with its id.
            Presentation::Call { name, args } if name == "A1.ShowTitle" || name == "A1.ShowSubtitle" => {
                if let [Arg::Int(id), x, y, ..] = args.as_slice()
                    && let (Some(x), Some(y), Ok(id)) = (num(x), num(y), u32::try_from(*id))
                    && let Some(t) = titles.items.iter_mut().find(|t| t.id == id)
                {
                    t.place = Place { canvas: A1_CANVAS, at: Vec2::new(x, y) };
                    if let [_, _, _, Arg::Int(w), Arg::Int(h), flag] = args.as_slice() {
                        t.a1_rect = Some([x, y, *w as f32, *h as f32]);
                        t.script_fade = true;
                        // The flag: fade in over a second (true) or show at once (false).
                        t.age = if matches!(flag, Arg::Bool(false)) { SCRIPT_TITLE_FADE_SECS } else { 0.0 };
                    }
                    titles.dirty = true;
                } else {
                    unhandled.note(name);
                }
            }
            // Native A2 shows scale RGB up from zero when the flag is true
            // and begin at full colour otherwise (OverlayText, executable, static).
            Presentation::Call { name, args } if name == "A2.ShowTitle" || name == "A2.ShowSubtitle" => {
                if let [Arg::Int(id), x, y, Arg::Bool(fade_in)] = args.as_slice()
                    && let (Some(x), Some(y), Ok(id)) = (num(x), num(y), u32::try_from(*id))
                    && let Some(t) = titles.items.iter_mut().find(|t| t.id == id)
                {
                    t.centred = x < 0.0;
                    t.place = Place { canvas: A2_CANVAS, at: Vec2::new(x.max(0.0), y) };
                    t.script_fade = true;
                    t.age = if *fade_in { 0.0 } else { SCRIPT_TITLE_FADE_SECS };
                    titles.dirty = true;
                } else {
                    unhandled.note(name);
                }
            }
            Presentation::Call { name, args } if name == "A2.RemoveTitle" || name == "A2.RemoveSubtitle" => {
                if let [Arg::Int(id), Arg::Bool(fade_out)] = args.as_slice()
                    && let Ok(id) = u32::try_from(*id)
                {
                    if *fade_out {
                        titles.fade_out(id);
                    } else {
                        titles.remove(id);
                    }
                } else {
                    unhandled.note(name);
                }
            }
            // A1 `RemoveTitle(id, true)` / `RemoveSubtitle(id, true)`: the 1 s fade out (the plain
            // form is the typed `RemoveTitle`, which goes at once).
            Presentation::Call { name, args } if name == "A1.RemoveTitleFade" => {
                if let [Arg::Int(id)] = args.as_slice() && let Ok(id) = u32::try_from(*id) {
                    titles.fade_out(id);
                } else {
                    unhandled.note(name);
                }
            }
            Presentation::Call { name, args } if name == "A2.FadeRemove" && args.is_empty() => {
                *fade = FadeState::default();
            }
            // MapPlugin swaps the background cube while leaving the point stars alone.
            Presentation::Call { name, args } if name == "A2.Starfield_Load_Background_Geometry"
                && matches!(args.as_slice(), [Arg::Text(_)]) => {}
            Presentation::Call { name, args } if name == "A2.Starfield_Load_New_Background_Geometry"
                && matches!(args.as_slice(), [Arg::Text(_), Arg::Text(_)]) => {}
            // Drawn by `script_text` (overlay messages, team text) and the chat box (`cheats::input`).
            Presentation::Message { .. } | Presentation::RemoveMessage { .. } | Presentation::TeamText { .. } | Presentation::ChatPrompt { .. } => {}
            // A map nebula's handle names its region: its drawn nebula takes the weights; a script-made nebula
            // unit's light takes them by the unit.
            Presentation::NebulaSpin { nebula, axes } => match spins.as_mut() {
                Some(spins) => spins.set(*nebula, Vec3::from(axes.map(|a| a.to_f32()))),
                None => {
                    unhandled.note("NebulaSpin");
                }
            },
            // Shown elsewhere (movies, MED-03; the camera, camera_cinematic).
            Presentation::Movie { .. } | Presentation::StopMovie | Presentation::BridgeMovie { .. } | Presentation::StopBridgeMovie
            | Presentation::Shot { .. } | Presentation::CameraOffset { .. } => {}
            Presentation::Call { name, args } if name == "A1.PlayCinematicMovie" && matches!(args.as_slice(), [Arg::Text(_), Arg::Int(_)]) => {}
            Presentation::Call { name, .. } if name == "Camera.center" => {}
            Presentation::Call { name, args } if name == "A2.ClearShroud" && args.is_empty() => {}
            // The mission runtime owns the input gate and restores it during catch-up.
            Presentation::Call { name, args } if name == "A2.DisableChat" && matches!(args.as_slice(), [Arg::Bool(_)]) => {}
            // Drawn by the minimap (`radar_ping`).
            Presentation::Call { name, .. } if matches!(name.as_str(), "A1.MinimapMessage" | "A2.MinimapMessage" | "UI.addMinimapMark") => {}
            // Armada II's `GridVisible(shown)` does nothing: the engine's script call returns at once
            // (read from the executable, static). The grid hides itself while a cineractive runs and
            // comes back with the normal view (`render::map_grid`; measured on the original).
            Presentation::Call { name, args } if name == "A2.GridVisible" && matches!(args.as_slice(), [Arg::Bool(_)]) => {}
            // Armada I's sets whether the grid is drawn (`render::map_grid`).
            Presentation::Call { name, args } if name == "A1.GridVisible" && matches!(args.as_slice(), [Arg::Bool(_)]) => {}
            // A2 `MessageDisplay_Set_Text_From_File(name)`: a title and a body in the objectives window's art
            // (read from the executable, static). The game has one such window: a new text replaces the last.
            Presentation::Call { name, args } if name == "A2.MessageDisplay_Set_Text_From_File" => {
                if let [Arg::Text(title), Arg::Text(text)] = args.as_slice() {
                    messages.write(MessageBox { id: SCRIPT_MESSAGE, title: title.clone(), text: text.clone() });
                } else {
                    unhandled.note(name);
                }
            }
            // A2 `MuteSounds(f)`: the master multiplier of everything but the script's own streams
            // (see [`crate::shared::sound::SoundMute`]).
            Presentation::Call { name, args } if name == "A2.MuteSounds" => {
                if let Some(f) = args.first().and_then(num) {
                    mute.set(f);
                } else {
                    unhandled.note(name);
                }
            }
            // A2 `SetObjectCullingDistance(d)`, `RestoreObjectCullingDistance()` and
            // `SetClippingDistance(d)`: the view's limits ([`crate::render::cull::ScriptView`]).
            Presentation::Call { name, args } if view.apply(name, args.first().and_then(num)) => {}
            Presentation::Call { name, args } if let Some(scene) = BridgeScene::from_call(name, args) => {
                bridge.write(scene);
            }
            Presentation::Call { name, .. } if matches!(name.split_once('.').map_or("", |x| x.1), "CenterCamera" | "SetCameraZoom" | "CineractiveConstantSpeed" | "CineractiveCameraOffset" | "CineractiveShot" | "CineractiveTargetOffset" | "CineractiveShotTrackLeft" | "SetPathSegmentSpeedModifier") => {}
            // A2 `PlayMusic(script, file, dont_wait)`: the engine's audio overlay numbers music and
            // voice lines from one counter, and a wait on the track ends with it (read from the
            // executable, static). STA64 plays the track as one more script sound (the A1 route),
            // so the wait ends with the clip instead of never.
            Presentation::Call { name, args } if name == "A2.PlayMusic" => {
                if let [Arg::Int(id), Arg::Text(file)] = args.as_slice() && let Ok(id) = u32::try_from(*id) {
                    start_script_sound(id, file, true, &mut play, &mut sounds, reports.is_some(), &mut replies);
                    sounds.music.push(id);
                } else {
                    unhandled.note(name);
                }
            }
            Presentation::Call { name, args } if name == "A2.AddTransporterEffect" && matches!(args.as_slice(), [Arg::Entity(_)]) => {
                if let [Arg::Entity(on)] = args.as_slice() {
                    glows.add(*on);
                }
            }
            // The removal call's integer is an object handle, the add's handle space, and it empties the
            // object's one effect slot whichever add filled it (both games read from the
            // executable, static). A handle with an empty slot changes nothing.
            Presentation::Call { name, args } if (name == "A1.RemoveBillboardEffect" || name == "A2.RemoveBillboardEffect") && matches!(args.as_slice(), [Arg::Int(_)]) => {
                if let [Arg::Int(raw)] = args.as_slice()
                    && let Ok(raw) = u32::try_from(*raw)
                {
                    glows.remove(sta_sim::EntityId(raw));
                }
            }
            // The Admiral's Log takes these two from the same events (`admirals_log::report`).
            Presentation::Call { name, .. } if name == "A2.RemoveFromAdLog" || name == "A2.AddToAdLog" => {}
            Presentation::Call { name, .. } => {
                unhandled.note(name);
            }
            // A script's voice or message sound goes to the audio layer by name (the resolver
            // finds `Data/sounds/...` by stem, events by name); the host answers the script.
            Presentation::Sound { id, name, .. } => {
                start_script_sound(*id, name, false, &mut play, &mut sounds, reports.is_some(), &mut replies);
            }
            // `StopAudioMessage(id)` stops that one stream, whatever else plays (read from the
            // executable, static: a stream per call, stopped by id). An id that is no longer
            // playing is ignored, so a stop of a finished (or never started) message cuts nothing.
            Presentation::StopSound { id } => {
                let live = sounds.pending.iter().any(|p| p.0 == *id);
                sounds.pending.retain(|p| p.0 != *id);
                if live {
                    stop.write(StopScriptSound { id: *id });
                }
            }
            Presentation::Music { name, looped: true } => sounds.track = Some(name.clone()),
            Presentation::Music { looped: false, .. } => {
                unhandled.note("Music");
            }
            Presentation::StopMusic => sounds.track = None,
            // A script's transporter effect starts the ordinary transport glow on that object (#1700; the
            // glow's own rules are in `render/fx/stock_transport.rs`). Read from the converted scripts: A1
            // sends it as an effect request, A2 as a call with the object.
            Presentation::Effect { kind, on } if kind == "transporter" => {
                glows.add(*on);
            }
            Presentation::Effect { kind, .. } => {
                unhandled.note(&format!("Effect {kind}"));
            }
            Presentation::WaitForKey { id } => enter.0.push_back(*id),
            _ => {
                unhandled.note("(a request kind newer than this client)");
            }
        }
    }
}

/// Starts a script's sound (a voice line, or an A2 `music` track) as a stream of its own; the script's wait on
/// it ends when the clip does (`sound_replies`), at once when no audio layer says how long it is.
fn start_script_sound(
    id: u32,
    name: &str,
    music: bool,
    play: &mut MessageWriter<PlayScriptSound>,
    sounds: &mut ScriptSounds,
    audio_layer: bool,
    replies: &mut MessageWriter<ScriptReply>,
) {
    // The script's own stream (not on the voice bus, which drops a line while another
    // plays): it mixes with whatever plays and is stopped by its id alone.
    play.write(PlayScriptSound { id, name: name.to_owned(), music });
    if audio_layer {
        sounds.pending.push((id, None));
    } else {
        replies.write(ScriptReply::SoundDone { id });
    }
}

/// When the cutscene ends, the script's music still playing fades out before the ambient music
/// starts (the director is held while `fade_left` runs; see `audio::music`). INTERIM, original not measured.
fn fade_cutscene_music(
    cine: Option<Res<CineractiveState>>,
    time: Res<Time<Real>>,
    mut sounds: ResMut<ScriptSounds>,
    mut fade: MessageWriter<FadeScriptSound>,
    mut was_running: Local<bool>,
) {
    let running = cutscene_running(cine);
    if std::mem::replace(&mut *was_running, running) && !running {
        for id in sounds.end_cutscene() {
            fade.write(FadeScriptSound { id, secs: CUTSCENE_MUSIC_FADE_SECS });
        }
    }
    sounds.fade_left = (sounds.fade_left - time.delta_secs()).max(0.0);
}

/// Ends the mission messages: the audio layer says how long each clip is when it takes the request
/// ([`crate::shared::sound::SoundStarted`], matched by the script's stream handle), and the message is done
/// that long after, in real time, as the player hears it. A clip that did not resolve ends at once.
fn sound_replies(
    mut started: MessageReader<crate::shared::sound::SoundStarted>,
    time: Res<Time<Real>>,
    mut sounds: ResMut<ScriptSounds>,
    mut out: MessageWriter<ScriptReply>,
) {
    // Real time, as the player hears the clip: the audio is not paused with the game, and a paused
    // sim holds the script anyway.
    let dt = time.delta_secs();
    for (_, remaining) in &mut sounds.pending {
        if let Some(left) = remaining.as_mut() {
            *left -= dt;
        }
    }
    for s in started.read() {
        if let Some(id) = s.script_id
            && let Some((_, remaining)) = sounds.pending.iter_mut().find(|(pending, left)| *pending == id && left.is_none())
        {
            *remaining = Some(s.seconds.unwrap_or(0.0));
        }
    }
    sounds.pending.retain(|(id, left)| {
        let done = left.is_some_and(|l| l <= 0.0);
        if done {
            out.write(ScriptReply::SoundDone { id: *id });
        }
        !done
    });
}

/// A restart of the mission in place (the sim's tick going back) drops the messages of the run
/// before it: their ids restart at 1, so a stale entry would end the new run's wait or stop the
/// new run's stream of the same id. What still plays is stopped, stream by stream.
fn clear_sounds_on_restart(
    link: Option<Res<crate::sim_link::SimLink>>,
    mut sounds: ResMut<ScriptSounds>,
    mut stop: MessageWriter<StopScriptSound>,
    mut mute: ResMut<crate::shared::sound::SoundMute>,
    mut view: ResMut<crate::render::cull::ScriptView>,
    spins: Option<ResMut<crate::render::stock::nebula_light::ScriptNebulaSpins>>,
    mut messages: ResMut<MessageQueue>,
) {
    let Some(link) = link else { return };
    if sounds.restarted(link.curr().tick) {
        // Nor does a message of the run before stay open.
        messages.0.clear();
        // The run before's weights go: the loader zeroes every nebula's weights at mission start, and
        // the new run's script sends its own again. The mission handle stays, so nothing re-shares them.
        if let Some(mut spins) = spins {
            spins.clear();
        }
        // The new run sets its own view limits.
        *view = default();
        // The new run's intro mutes (and un-mutes) for itself.
        *mute = default();
        sounds.track = None;
        for (id, _) in std::mem::take(&mut sounds.pending) {
            stop.write(StopScriptSound { id });
        }
    }
}

/// A skip or a release of the cineractive ends what the script was playing: its streams are cut
/// and every pending message is over for the script, so nothing plays on into the game.
fn end_messages_on_skip(
    mut replies: ParamSet<(MessageReader<ScriptReply>, MessageWriter<ScriptReply>)>,
    mut sounds: ResMut<ScriptSounds>,
    mut stop: MessageWriter<StopScriptSound>,
) {
    if !replies.p0().read().any(|r| matches!(r, ScriptReply::CineractiveSkipped | ScriptReply::CineractiveReleased)) {
        return;
    }
    for (id, _) in std::mem::take(&mut sounds.pending) {
        stop.write(StopScriptSound { id });
        replies.p1().write(ScriptReply::SoundDone { id });
    }
}

type NotificationFeed = Or<(With<NoticeRoot>, With<ChatRoot>)>;

/// Reserve the notification overlays for menus and viewers; a match shows chat and the game's own lines instead
/// ([`FeedRoot`]). A direct map launch has a simulation link and bypasses the front-end state transitions.
fn sync_notification_visibility(
    cine: Res<CineractiveState>,
    state: Option<Res<State<AppState>>>,
    flow: Option<Res<Flow>>,
    link: Option<Res<SimLink>>,
    mut roots: Query<&mut Visibility, (NotificationFeed, Without<FeedRoot>)>,
    mut feeds: Query<&mut Visibility, With<FeedRoot>>,
) {
    let in_game = state.is_some_and(|state| *state.get() == AppState::InGame) || (flow.is_none() && link.is_some());
    let want = if in_game || cine.on { Visibility::Hidden } else { Visibility::Inherited };
    for mut v in &mut roots {
        v.set_if_neq(want);
    }
    let want = if in_game && !cine.on { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut feeds {
        v.set_if_neq(want);
    }
}

fn run_clock(time: Res<Time<Real>>, mut titles: ResMut<Titles>, mut fade: ResMut<FadeState>) {
    let dt = time.delta_secs();
    if !titles.items.is_empty() {
        titles.tick(dt);
    }
    if fade.rate > 0.0 {
        fade.tick(dt);
    }
}

fn movie_replies(mut requested: MessageReader<Requested>, mut finished: MessageReader<MovieFinished>, mut pending: ResMut<PendingMovies>, mut out: MessageWriter<ScriptReply>) {
    for r in requested.read() {
        if r.bridge {
            pending.0.retain(|_, a1_movie| !*a1_movie);
        }
        pending.0.insert(r.id, r.bridge);
    }
    for f in finished.read() {
        if let Some(bridge) = pending.0.remove(&f.id)
            && (!bridge || f.outcome != MovieOutcome::Stopped)
        {
            out.write(ScriptReply::MovieDone { id: f.id, name: f.name.clone() });
        }
    }
}

/// The rules by which a cineractive ends besides the script ending it (the script's own end is
/// `Presentation::Cineractive { on: false }`, handled in `consume`):
///
/// - Space or Esc on a skippable one is the player's skip ([`ScriptReply::CineractiveSkipped`]):
///   `cineractiveCancel` / A1 `switch_camera_shot` is Space in `Input.map`, and the original only
///   sets `isCineractiveCancel` for the script, which ends the cineractive itself; if it has not
///   after [`AFTER_SKIP_SECS`], it is released;
/// - a non-skippable one (MMM `skippable = false`) is released by Space or Esc after [`SKIP_GRACE_SECS`];
/// - any one is released after [`MAX_HOLD_SECS`];
/// - the host releases it when the script faults or the mission ends.
///
/// A release is a [`ScriptReply::CineractiveReleased`], which the camera and the script hear.
fn skip_cineractive(keys: Res<ButtonInput<KeyCode>>, time: Res<Time<Real>>, mut state: ResMut<CineractiveState>, mut clock: ResMut<CineractiveClock>, mut out: MessageWriter<ScriptReply>) {
    if !state.on {
        clock.skipped_for = None;
        clock.off_for += time.delta_secs();
        if clock.off_for >= NEW_HOLD_AFTER_SECS {
            clock.held = 0.0;
        }
        return;
    }
    let dt = time.delta_secs();
    clock.off_for = 0.0;
    clock.held += dt;
    if let Some(s) = clock.skipped_for.as_mut() {
        *s += dt;
    }
    let pressed = keys.just_pressed(KeyCode::Space) || keys.just_pressed(KeyCode::Escape);
    let release = (pressed && !state.skippable && clock.held >= SKIP_GRACE_SECS) || clock.held >= MAX_HOLD_SECS || clock.skipped_for.is_some_and(|s| s >= AFTER_SKIP_SECS);
    if release {
        // `held` stays: a cineractive raised again at once is released again at once.
        *state = CineractiveState::default();
        clock.skipped_for = None;
        out.write(ScriptReply::CineractiveReleased);
    } else if pressed && state.skippable && clock.skipped_for.is_none() {
        clock.skipped_for = Some(0.0);
        out.write(ScriptReply::CineractiveSkipped);
    }
}

/// An end that came from outside (the host's fault or mission-end release) clears the state too.
pub(crate) fn apply_replies(mut replies: MessageReader<ScriptReply>, mut state: ResMut<CineractiveState>) {
    if replies.read().any(|r| *r == ScriptReply::CineractiveReleased) {
        *state = CineractiveState::default();
    }
}

fn toggle_objectives(keys: Res<ButtonInput<KeyCode>>, mut view: ResMut<ObjectivesView>) {
    let alt = keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight);
    if alt && keys.just_pressed(OBJECTIVES_KEY) {
        view.visible = !view.visible;
    }
}

fn queue_messages(mut incoming: MessageReader<MessageBox>, mut queue: ResMut<MessageQueue>) {
    for m in incoming.read() {
        match queue.0.iter_mut().find(|open| open.id == m.id) {
            Some(open) => *open = m.clone(),
            None => queue.0.push_back(m.clone()),
        }
    }
}

// --- drawing ---------------------------------------------------------------

#[derive(Component)]
struct TitleLayer;

#[derive(Component)]
struct FadeOverlay;

/// The mission window's layer: over the whole window, so that nothing behind it can be clicked. The art's pieces are
/// its direct children: a piece's edges then round to pixels from the window's own corner, and two pieces that share
/// an edge neither gap nor overlap.
#[derive(Component)]
pub(crate) struct PanelRoot;

/// The panel's group on the window, which holds its texts and button.
#[derive(Component)]
struct PanelFrame;

#[derive(Component)]
struct OkButton;

fn spawn_layers(mut commands: Commands) {
    commands.spawn((TitleLayer, Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, GlobalZIndex(TITLES_Z), Pickable::IGNORE));
    commands.spawn((
        FadeOverlay,
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
        GlobalZIndex(FADE_Z),
        Pickable::IGNORE,
    ));
}

/// A typed title takes the mission-title role of the stock font rule (the title role's font in the Armada II
/// family, a font file of its own in Armada I), a subtitle the default one (read from the executables,
/// static). Placement: the script's own.
fn title_role(subtitle: bool) -> StockRoleMark {
    StockRoleMark::new(if subtitle { StockRole::Default } else { StockRole::MissionTitle })
}

fn draw_titles(mut commands: Commands, theme: Res<Theme>, mut titles: ResMut<Titles>, layer: Query<(Entity, Option<&Children>), With<TitleLayer>>) {
    if !titles.dirty {
        return;
    }
    titles.dirty = false;
    let Ok((root, kids)) = layer.single() else { return };
    for k in kids.into_iter().flatten() {
        commands.entity(*k).despawn();
    }
    for t in &titles.items {
        let size = if t.subtitle { theme.text_size } else { theme.heading_size };
        let p = t.place;
        let [r, g, bl] = title_colour(t.subtitle).map(|c| c * t.level());
        let colour = Color::srgb(r, g, bl);
        if let Some(rect) = t.a1_rect {
            let at = a1_title_at(rect, &t.text);
            commands.entity(root).with_child((
                Node { position_type: PositionType::Absolute, left: Val::Vh(at.x / A1_CANVAS.y * 100.0), top: Val::Vh(at.y / A1_CANVAS.y * 100.0), ..default() },
                children![(title_role(t.subtitle), sprite_text_styled(t.text.clone(), size, colour, SpriteTextStyle::role(font_role(&theme, size)).wrap_to_parent()))],
            ));
            continue;
        }
        if t.centred {
            commands.entity(root).with_child((
                Node { position_type: PositionType::Absolute, left: Val::Percent(0.0), width: Val::Percent(100.0), justify_content: JustifyContent::Center, top: Val::Percent(p.at.y / p.canvas.y * 100.0), ..default() },
                // Each line of a wrapped title is centred too.
                children![(title_role(t.subtitle), sprite_text_styled(t.text.clone(), size, colour, SpriteTextStyle::role(font_role(&theme, size)).centered().wrap_to_parent()))],
            ));
            continue;
        }
        commands.entity(root).with_child((
            Node { position_type: PositionType::Absolute, left: Val::Percent(p.at.x / p.canvas.x * 100.0), top: Val::Percent(p.at.y / p.canvas.y * 100.0), max_width: Val::Percent(80.0), ..default() },
            children![(title_role(t.subtitle), sprite_text_styled(t.text.clone(), size, colour, SpriteTextStyle::role(font_role(&theme, size)).wrap_to_parent()))],
        ));
    }
}

fn draw_fade(fade: Res<FadeState>, mut q: Query<&mut BackgroundColor, With<FadeOverlay>>) {
    if !fade.is_changed() {
        return;
    }
    let [r, g, b] = fade.rgb.map(|c| f32::from(c) / 255.0);
    for mut c in &mut q {
        c.0 = Color::srgba(r, g, b, fade.alpha);
    }
}

/// What the modal panel shows now: the front message, else the objectives.
#[derive(Debug, Clone, PartialEq)]
struct PanelContent {
    message: Option<u32>,
    title: String,
    body: String,
    notes: String,
    lines: Vec<ObjectiveLine>,
}

fn panel_content(view: &ObjectivesView, queue: &MessageQueue) -> Option<PanelContent> {
    if let Some(m) = queue.0.front() {
        return Some(PanelContent { message: Some(m.id), title: m.title.clone(), body: m.text.clone(), notes: String::new(), lines: Vec::new() });
    }
    view.visible.then(|| PanelContent { message: None, title: view.title.clone(), body: view.briefing.clone(), notes: view.notes.clone(), lines: view.items.clone() })
}

fn fixed(strings: Option<&Strings>, key: &str, fallback: &str) -> String {
    strings.map(|s| s.game_text(key)).filter(|t| *t != key).unwrap_or(fallback).to_owned()
}

/// A heading as the game's string table defines it. Rule: with a game table loaded, a key the table lacks
/// means the game has no such heading and none is drawn (a game that does not define
/// `GUI_OD_BRIEFING_SUMMARY` shows no summary heading). With no game table (an empty or absent one) there is
/// nothing to say otherwise and `fallback` is used.
fn heading_text(strings: Option<&Strings>, key: &str, fallback: &str) -> Option<String> {
    match strings {
        Some(s) if s.has_game_table() => Some(s.game_text(key)).filter(|t| *t != key).map(str::to_owned),
        _ => Some(fallback.to_owned()),
    }
}

/// Whether the briefing text already closes with `heading` as a line of its own (case and a trailing colon
/// ignored), so the panel must not draw it a second time.
fn text_ends_with_heading(body: &str, heading: &str) -> bool {
    let norm = |t: &str| t.trim().trim_end_matches(':').trim_end().to_lowercase();
    let want = norm(heading);
    !want.is_empty() && body.lines().rev().find(|l| !l.trim().is_empty()).is_some_and(|l| norm(l) == want)
}

/// Where the objectives panel draws, from the race's GUI cfg (UI-48): `objectivesPanelArea`
/// on the cfg's canvas, and inside it the title, summary heading, text, objectives heading
/// and OK button rectangles with their colours, sprites and string keys. A key the cfg leaves
/// out takes A2 stock's `gui_glob16x12.cfg` value, which is what the panel drew before.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ObjectivesLayout {
    pub canvas: (f32, f32),
    pub panel: [f32; 4],
    pub title: [f32; 4],
    pub summary: [f32; 4],
    pub text: [f32; 4],
    pub header: [f32; 4],
    pub ok: [f32; 4],
    /// `objectivesBlackArea`, when the cfg has it.
    pub black: Option<[f32; 4]>,
    /// The cfg gives the title its own rectangle (`objectivesTitleInformationArea`); one that gives only a
    /// text area (Armada I's) has a single text block.
    pub separate: bool,
    pub title_colour: Option<Color>,
    pub summary_colour: Option<Color>,
    pub text_colour: Option<Color>,
    pub header_colour: Option<Color>,
    pub ok_image: Option<String>,
    pub ok_text: String,
    pub ok_tooltip: Option<String>,
    /// `objectivesOkayBorderImage`: the okay button's border picture, drawn over its face and tinted by the border
    /// colours ([`crate::ui::hud::button_border`]).
    pub ok_border: Option<String>,
}

impl ObjectivesLayout {
    pub(crate) fn from_cfg(cfg: Option<&sta_content::GuiLayout>) -> ObjectivesLayout {
        let rect = |key: &str, stock: [f32; 4]| {
            cfg.and_then(|c| c.rects.get(key)).filter(|r| r.w > 0 && r.h > 0).map_or(stock, |r| [r.x as f32, r.y as f32, r.w as f32, r.h as f32])
        };
        let colour = |key: &str| cfg.and_then(|c| c.colours.get(key)).map(|c| Color::srgba(c.r, c.g, c.b, c.a));
        let name = |key: &str| cfg.and_then(|c| c.names.get(key)).cloned();
        ObjectivesLayout {
            canvas: crate::ui::objectives_panel::canvas_of(cfg),
            // `objectivesPanelArea` is a panel key: the cfg keeps it with the panel.
            panel: crate::ui::objectives_panel::panel_area(cfg),
            title: rect("objectivesTitleInformationArea", [30.0, 50.0, 1200.0, 50.0]),
            summary: rect("objectivesSummaryInformationArea", [30.0, 120.0, 1200.0, 40.0]),
            text: rect("objectivesTextInformationArea", [50.0, 160.0, 1200.0, 485.0]),
            header: rect("objectivesHeaderInformationArea", [30.0, 392.0, 1200.0, 45.0]),
            ok: rect("objectivesOkayButtonArea", [952.0, 948.0, 252.0, 60.0]),
            black: cfg.and_then(|c| c.rects.get("objectivesBlackArea")).filter(|r| r.w > 0 && r.h > 0).map(|r| [r.x as f32, r.y as f32, r.w as f32, r.h as f32]),
            separate: cfg.is_none_or(|c| c.rects.get("objectivesTitleInformationArea").is_some_and(|r| r.w > 0 && r.h > 0)),
            title_colour: colour("objectivesTitleColor"),
            summary_colour: colour("objectivesSummaryColor"),
            text_colour: colour("objectivesTextColor"),
            header_colour: colour("objectivesHeaderColor"),
            ok_image: name("objectivesOkayButtonImage"),
            ok_text: name("objectivesOkayButtonText").unwrap_or_else(|| "GUI_POP_OBJ_BUTTON".to_owned()),
            ok_tooltip: name("objectivesOkayButtonTooltip"),
            ok_border: name("objectivesOkayBorderImage"),
        }
    }
}

/// What the stock panel was drawn on: redrawn when the picture, the window's aspect or the fit changes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct StockKey {
    art: Option<u32>,
    aspect_bits: u32,
    fit: crate::shared::settings::HudFit,
}

/// The panel on the cfg's rectangles (see [`ObjectivesLayout`]). Text blocks are placed at
/// their rectangles' tops: the title, the briefing heading, the briefing in the text area,
/// the objectives heading and the objective lines under it.
///
/// In a stock profile with the game's art ([`crate::ui::objectives_panel`]) the panel is the cfg's picture, placed as
/// one group on the window; without art, or in the STA64 profile, it is STA64's own dark panel. A group larger than
/// the canvas is made smaller until it fits ([`crate::ui::objectives_panel::group_on_canvas`]).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw_panel(
    mut commands: Commands,
    theme: Res<Theme>,
    strings: Option<Res<Strings>>,
    hud: Option<Res<crate::ui::hud::HudConfig>>,
    view: Res<ObjectivesView>,
    queue: Res<MessageQueue>,
    roots: Query<Entity, With<PanelRoot>>,
    mut shown: Local<Option<(PanelContent, ObjectivesLayout, StockKey)>>,
    profile: Option<Res<crate::shared::ui_profile::UiProfile>>,
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
    mounted: Option<Res<crate::shared::mounted::Mounted>>,
    images: Option<ResMut<Assets<Image>>>,
    (art, skin): (Option<ResMut<crate::ui::objectives_panel::ObjectivesArt>>, Option<Res<crate::render::gui_sprites::GuiSkin>>),
) {
    use crate::ui::objectives_panel as op;
    let gui = hud.as_deref().and_then(|h| h.gui.as_ref());
    let layout = ObjectivesLayout::from_cfg(gui);
    let want = panel_content(&view, &queue);
    let mut art = art;
    if want.is_none()
        && let Some(a) = art.as_mut()
    {
        // The panel is closed: let go of the picture's textures (a failure is kept, so it is not logged again).
        a.release();
    }
    let art_node = match (want.is_some() && profile.as_deref().is_some_and(|p| p.is_stock()), art, images) {
        // The picture is dropped with the mount's other caches (`game::flow::invalidate_mount_caches`).
        (true, Some(mut art), Some(mut images)) => art.get(gui, mounted.as_ref().map(|m| &m.0), crate::render::gui_sprites::skin_path(skin.as_deref()).as_deref(), &mut images).map(|a| (a, art.generation)),
        _ => None,
    };
    let fit = hud.as_deref().map_or_else(Default::default, |h| h.fit);
    let aspect = window.as_ref().filter(|w| w.height() > 0.0).map(|w| w.width() / w.height()).or_else(|| hud.as_deref().map(|h| h.aspect)).unwrap_or(4.0 / 3.0);
    let key = StockKey { art: art_node.as_ref().map(|a| a.1), aspect_bits: aspect.to_bits(), fit };
    let same = match (&want, shown.as_ref()) {
        (None, None) => true,
        (Some(w), Some((c, l, k))) => w == c && *l == layout && *k == key,
        _ => false,
    };
    if same && !theme.is_changed() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *shown = want.clone().map(|c| (c, layout.clone(), key));
    let Some(c) = want else { return };
    let stock = art_node.map(|a| a.0);
    let s = strings.as_deref();
    let l = &layout;
    let single = stock.is_some() && !l.separate;
    let stock_text = stock.is_some() && !single;
    // The Armada II family's list, heading and colour rules ([`crate::ui::objectives_panel`]); Armada I's single
    // text block and STA64's own panel keep STA64's rules.
    let a2_family = stock.is_some() && matches!(profile.as_deref(), Some(crate::shared::ui_profile::UiProfile::Armada2 | crate::shared::ui_profile::UiProfile::FleetOps));
    let a2_stock = stock_text && a2_family;
    // The group is what is drawn, panel-relative: the pieces, the black area, the text and OK rectangles; without
    // art, the pieces' extent. Placed at the panel area's corner and fitted into the canvas.
    let drawn = match &stock {
        Some(art) => {
            let mut rects: Vec<[f32; 4]> = art.pieces.iter().map(|p| p.rect).collect();
            rects.extend(art.black);
            rects.push(l.ok);
            if single {
                rects.push(art.black.unwrap_or(l.text));
            } else {
                rects.extend([l.title, l.summary, l.text, l.header]);
            }
            op::extent(rects).unwrap_or([0.0, 0.0, l.panel[2], l.panel[3]])
        }
        None => op::fallback_extent(gui),
    };
    let (group, scale) = op::group_on_canvas(l.canvas, l.panel, drawn);
    // Every child is placed as a fraction of what is drawn, so it follows the group's size.
    let frame = drawn;
    let lx = |x: f32| Val::Percent((x - frame[0]) / frame[2] * 100.0);
    let ty = |y: f32| Val::Percent((y - frame[1]) / frame[3] * 100.0);
    let wd = |w: f32| Val::Percent(w / frame[2] * 100.0);
    let ht = |h: f32| Val::Percent(h / frame[3] * 100.0);
    let at = |r: [f32; 4]| Node { position_type: PositionType::Absolute, left: lx(r[0]), top: ty(r[1]), width: wd(r[2]), flex_direction: FlexDirection::Column, ..default() };
    let rect_node = |r: [f32; 4]| Node { position_type: PositionType::Absolute, left: lx(r[0]), top: ty(r[1]), width: wd(r[2]), height: ht(r[3]), ..default() };
    // A box on a cfg rectangle, its content kept at the box's left edge and vertically centred.
    let boxed = |r: [f32; 4], justify: JustifyContent| Node { align_items: AlignItems::Center, justify_content: justify, ..rect_node(r) };
    // Text longer than its rectangle runs on in the Armada II family: the original wraps it to the rectangle's width
    // and neither clips nor scrolls it (read from the executable, static). Armada I's is not read: there the text
    // blocks stay in their rectangle and off the OK button (interim).
    let ok_top = l.ok[1];
    let clipped = |r: [f32; 4]| Node { height: ht((r[1] + r[3]).min(ok_top).max(r[1]) - r[1]), overflow: Overflow::clip(), ..at(r) };
    // The body and the list lines are the default role, flowing from the top left (the original's
    // placement of the objectives text, measured at one size); headers and the title are the title
    // role (read from the executable, static), placed in their rectangle by [`StockRoleMark`].
    let text = |t: String, size: f32, colour: Color| (StockRoleMark::new(StockRole::Default), sprite_text_styled(t, size, colour, SpriteTextStyle::role(font_role(&theme, size)).wrap_to_parent()));
    // A one-line text of the default role (a list mark).
    let mark_text = |t: &str, colour: Color| (StockRoleMark::new(StockRole::Default), sprite_text_styled(t.to_owned(), theme.text_size, colour, SpriteTextStyle::role(font_role(&theme, theme.text_size))));
    let header = |t: String, colour: Color, h: HAlign, v: VAlign, rect: [f32; 4]| (StockRoleMark::placed(StockRole::Title, h, v, rect.map(|x| x * scale), l.canvas), sprite_text_styled(t, theme.heading_size, colour, SpriteTextStyle::role(font_role(&theme, theme.heading_size)).wrap_to_parent()));
    let line = |t: String, colour: Color| (Node { margin: UiRect::bottom(Val::Px(theme.gap)), ..default() }, children![text(t, theme.text_size, colour)]);
    let summary_colour = l.summary_colour.unwrap_or(Color::srgb(0.8, 1.0, 1.0));
    let header_colour = l.header_colour.unwrap_or(summary_colour);
    let text_colour = l.text_colour.unwrap_or(theme.text);
    let ok = fixed(s, &l.ok_text, "OK");
    // The plain fallback sits where the art would: fitted to the window like the cfg's canvas, not stretched across it.
    let on_window = |on_canvas: [f32; 4]| {
        let f = op::panel_fractions(l.canvas, on_canvas, aspect, fit).map(|x| Val::Percent(x * 100.0));
        Node { position_type: PositionType::Absolute, left: f[0], top: f[1], width: f[2], height: f[3], ..default() }
    };
    // A panel-relative rectangle on the window.
    let art_node = |r: [f32; 4]| on_window([group[0] + (r[0] - drawn[0]) * scale, group[1] + (r[1] - drawn[1]) * scale, r[2] * scale, r[3] * scale]);
    let root = commands
        .spawn((PanelRoot, Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, GlobalZIndex(OBJECTIVES_Z)))
        .with_children(|p| {
            let Some(art) = &stock else { return };
            // The black area first, then the cfg's pieces in list order (a later one over an earlier one), each at
            // the panel's corner plus its own rectangle, abutting at whole canvas units.
            if let Some(b) = art.black {
                p.spawn((art_node(b), BackgroundColor(Color::BLACK)));
            }
            for piece in &art.pieces {
                // Stretched to the rectangle whatever the sprite's own shape (a square sprite on an oblong piece).
                p.spawn((art_node(op::snapped(piece.rect)), ImageNode { image: piece.image.clone(), rect: Some(piece.crop), image_mode: bevy::ui::widget::NodeImageMode::Stretch, ..default() }));
            }
        })
        .id();
    let mut panel = commands.spawn((PanelFrame, on_window(group), ChildOf(root)));
    if stock.is_none() {
        panel.insert(BackgroundColor(theme.panel.with_alpha(0.92)));
    }
    let complete_colour = |state: ObjectiveState| match state {
        ObjectiveState::Active => text_colour,
        ObjectiveState::Complete => theme.good,
        ObjectiveState::Failed => theme.bad,
    };
    panel.with_children(|p| {
        if single {
            // One text area (the cfg has no title rectangle): the file's text in order, inside the black area
            // (where it starts is not measured: interim).
            let area = stock.as_ref().and_then(|a| a.black).unwrap_or(l.text);
            let heading = fixed(s, "GUI_OD_OBJECTIVES", "OBJECTIVES:");
            p.spawn(clipped(area)).with_children(|block| {
                if !c.title.is_empty() {
                    block.spawn(line(c.title.clone(), text_colour));
                }
                if !c.body.is_empty() {
                    block.spawn(line(c.body.clone(), text_colour));
                }
                if c.message.is_none() && !c.lines.is_empty() {
                    if !text_ends_with_heading(&c.body, &heading) {
                        block.spawn(line(heading, text_colour));
                    }
                    for o in &c.lines {
                        block.spawn(line(format!("* {}", o.text), complete_colour(o.state)));
                    }
                }
                if !c.notes.is_empty() {
                    block.spawn(line(c.notes.clone(), text_colour));
                }
            });
        } else {
            if !c.title.is_empty() {
                let colour = l.title_colour.unwrap_or(theme.title);
                if stock_text {
                    // Centred in its rectangle (seen in one frame of the Armada II window).
                    p.spawn((boxed(l.title, JustifyContent::Center), children![(StockRoleMark::placed(StockRole::Title, HAlign::Centre, VAlign::Centre, l.title.map(|x| x * scale), l.canvas), sprite_text_styled(c.title.clone(), theme.heading_size, colour, SpriteTextStyle::role(font_role(&theme, theme.heading_size)).centered_in_box()))]));
                } else {
                    p.spawn((at(l.title), children![text(c.title.clone(), theme.heading_size, colour)]));
                }
            }
            // Left aligned and vertically centred in its rectangle in the stock panel (seen in one frame of the
            // Armada II window); at the rectangle's top in STA64's own.
            let heading_box = |r: [f32; 4]| if stock_text { boxed(r, JustifyContent::FlexStart) } else { at(r) };
            // The Armada II family draws both headings whenever the objectives show (read from the executable,
            // static); STA64's own panel shows the briefing heading only over a briefing text.
            if c.message.is_none()
                && (a2_stock || !c.body.is_empty())
                && let Some(h) = heading_text(s, "GUI_OD_BRIEFING_SUMMARY", "BRIEFING SUMMARY:")
            {
                p.spawn((heading_box(l.summary), children![header(h, summary_colour, HAlign::Left, VAlign::Top, l.summary)]));
            }
            if !c.body.is_empty() {
                p.spawn((if stock_text && !a2_stock { clipped(l.text) } else { at(l.text) }, children![line(c.body.clone(), text_colour)]));
            }
            if c.message.is_none() && a2_stock {
                let heading = fixed(s, "GUI_OD_OBJECTIVES", "OBJECTIVES:");
                p.spawn((heading_box(l.header), children![header(heading, header_colour, HAlign::Left, VAlign::Top, l.header)]));
                p.spawn(a2_list_node(l, &lx, &ty, &wd)).with_children(|list| {
                    // The mark column is as wide as the wider mark, whichever marks are shown: both, kept out of
                    // sight in a row of no height. One of them measures the default font's height for the spacing.
                    list.spawn((Node { grid_column: GridPlacement::start(1), grid_row: GridPlacement::start(1), height: Val::Px(0.0), flex_direction: FlexDirection::Column, ..default() }, Visibility::Hidden))
                        .with_children(|probe| {
                            probe.spawn((mark_text(op::mark(true), op::LIST_COLOUR), ListLineProbe));
                            probe.spawn(mark_text(op::mark(false), op::LIST_COLOUR));
                        });
                    let mut row = 1i16;
                    for o in &c.lines {
                        // No failed state in the original: a failed objective stays open.
                        let done = o.state == ObjectiveState::Complete;
                        let colour = if done { op::LIST_COMPLETE_COLOUR } else { op::LIST_COLOUR };
                        list.spawn((Node { grid_column: GridPlacement::start(1), grid_row: GridPlacement::start(row), ..default() }, children![mark_text(op::mark(done), op::LIST_COLOUR)]));
                        list.spawn((Node { grid_column: GridPlacement::start(3), grid_row: GridPlacement::start(row), min_width: Val::Px(0.0), flex_direction: FlexDirection::Column, ..default() }, ListEntry, children![text(o.text.clone(), theme.text_size, colour)]));
                        row += 1;
                    }
                    if !c.notes.is_empty() {
                        list.spawn((Node { grid_column: GridPlacement::start(3), grid_row: GridPlacement::start(row), min_width: Val::Px(0.0), flex_direction: FlexDirection::Column, ..default() }, ListNotes, children![text(c.notes.clone(), theme.text_size, op::LIST_COLOUR)]));
                    }
                });
            } else if c.message.is_none() && !c.lines.is_empty() {
                // Objective files may carry the heading themselves as the last line of the briefing text; then it is
                // not drawn twice. Limit: the comparison is with the table's heading, or the English fallback when
                // the table has none, so a translated game without the string but with a translated text line can
                // still show two.
                let heading = fixed(s, "GUI_OD_OBJECTIVES", "OBJECTIVES:");
                if !text_ends_with_heading(&c.body, &heading) {
                    p.spawn((heading_box(l.header), children![header(heading, header_colour, HAlign::Left, VAlign::Top, l.header)]));
                }
                let below = [l.text[0], l.header[1] + l.header[3], l.text[2], 0.0];
                let list_node = if stock_text { clipped([below[0], below[1], below[2], ok_top - below[1]]) } else { at(below) };
                p.spawn(list_node).with_children(|list| {
                    for o in &c.lines {
                        let colour = complete_colour(o.state);
                        if stock_text {
                            // A mark column and a text column, so a wrapped line hangs under its own text.
                            list.spawn((Node { margin: UiRect::bottom(Val::Px(theme.gap)), column_gap: Val::Px(theme.gap), ..default() }, children![
                                (Node { flex_shrink: 0.0, ..default() }, children![text(op::mark(o.state == ObjectiveState::Complete).to_owned(), theme.text_size, colour)]),
                                (Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, children![text(o.text.clone(), theme.text_size, colour)]),
                            ]));
                        } else {
                            list.spawn(line(format!("* {}", o.text), colour));
                        }
                    }
                    if !c.notes.is_empty() {
                        list.spawn(line(c.notes.clone(), text_colour));
                    }
                });
            }
        }
        let ok_node = if stock.is_some() {
            rect_node(l.ok)
        } else {
            Node { position_type: PositionType::Absolute, left: lx(l.ok[0]), top: ty(l.ok[1]), ..default() }
        };
        let fill = stock.is_some();
        // The label is the default role, centred both ways in the button and neither wrapped nor clipped (read from
        // the executable, static, and measured on native frames).
        let label = StockRoleMark::placed(StockRole::Default, HAlign::Centre, VAlign::Centre, l.ok.map(|x| x * scale), l.canvas);
        p.spawn(ok_node).with_children(|b| {
            let mut e = b.spawn((OkButton, button_marked(&theme, &ok, l.ok[2], label)));
            if fill {
                // The button takes the cfg rectangle at the group's scale, centred with no LCARS pill padding.
                e.entry::<Node>().and_modify(|mut n| {
                    n.width = Val::Percent(100.0);
                    n.height = Val::Percent(100.0);
                    n.padding = UiRect::ZERO;
                    n.justify_content = JustifyContent::Center;
                    n.align_items = AlignItems::Center;
                });
            }
            // The engine's own picture names stand in where the Armada II family's cfg names none.
            if let Some(img) = l.ok_image.as_deref().or(a2_family.then_some(super::pause_box::PAUSE_BUTTON)) {
                e.insert((crate::render::gui_sprites::GuiButton { names: vec![img.to_owned()], keep_label: true }, crate::ui::hud::button_face::StandardFace));
            }
            // A border name no sprite table defines draws nothing and logs nothing, as in the original (read from
            // the executable, static).
            if let Some(border) = l.ok_border.as_deref().or(a2_family.then_some(super::pause_box::PAUSE_BORDER)) {
                let id = e.id();
                crate::ui::hud::button_border::attach(&mut e.commands(), id, border.to_owned());
            }
            if let Some(tip) = &l.ok_tooltip {
                e.insert(crate::ui::notices::Tooltip::new(tip.clone()));
            }
        });
    });
}

/// The Armada II family's objective list (read from the executable, static): from the objectives heading's bottom
/// down as far as it runs, from the mark column's fixed offset to the heading's
/// right edge, as a grid of the mark column (as wide as the wider mark), the gap that puts the text column at that
/// width plus [`crate::ui::objectives_panel::LIST_TEXT_AFTER_MARK`] from the panel's left edge, and the text column.
fn a2_list_node(l: &ObjectivesLayout, lx: &dyn Fn(f32) -> Val, ty: &dyn Fn(f32) -> Val, wd: &dyn Fn(f32) -> Val) -> Node {
    use crate::ui::objectives_panel::{LIST_MARK_X, LIST_SPACE, LIST_TEXT_AFTER_MARK};
    let unit = l.canvas.0 / LIST_SPACE;
    let mark_x = LIST_MARK_X * unit;
    let top = l.header[1] + l.header[3];
    let width = (l.header[0] + l.header[2] - mark_x).max(1.0);
    let gap = (LIST_TEXT_AFTER_MARK - LIST_MARK_X) * unit;
    Node {
        position_type: PositionType::Absolute,
        left: lx(mark_x),
        top: ty(top),
        width: wd(width),
        display: Display::Grid,
        grid_template_columns: vec![GridTrack::auto(), GridTrack::percent(gap / width * 100.0), GridTrack::minmax(MinTrackSizingFunction::Px(0.0), MaxTrackSizingFunction::Fraction(1.0))],
        align_content: AlignContent::Start,
        align_items: AlignItems::Start,
        ..default()
    }
}

/// A one-line default-font text of the Armada II family's objective list whose drawn height is the default font's.
#[derive(Component)]
struct ListLineProbe;

/// An entry of the Armada II family's objective list: the next entry starts below its text plus
/// [`crate::ui::objectives_panel::LIST_SPACING_LINES`] default-font heights.
#[derive(Component)]
struct ListEntry;

/// The notes after the Armada II family's objective list: they stand one more such gap below the last entry.
#[derive(Component)]
struct ListNotes;

/// Space the list entries by the default font's height as last laid out (a frame after the list is drawn or the
/// font changes).
fn space_list_entries(mut last_height: Local<Option<f32>>, probe: Query<&ComputedNode, With<ListLineProbe>>, mut entries: Query<&mut Node, With<ListEntry>>, mut notes: Query<&mut Node, (With<ListNotes>, Without<ListEntry>)>) {
    // A freshly spawned probe reports zero until layout runs. During a resize
    // every frame can have a new probe, so keep the last logical height.
    if let Some(height) = probe.iter().map(|n| n.size().y * n.inverse_scale_factor()).find(|h| h.is_finite() && *h > 0.0) {
        *last_height = Some(height);
    }
    let Some(height) = *last_height else { return };
    let want = Val::Px(height * crate::ui::objectives_panel::LIST_SPACING_LINES);
    for mut n in &mut entries {
        if n.margin.bottom != want {
            n.margin.bottom = want;
        }
    }
    for mut n in &mut notes {
        if n.margin.top != want {
            n.margin.top = want;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn ok_pressed(
    mut clicks: MessageReader<ButtonClicked>,
    buttons: Query<(), (With<OkButton>, With<UiButton>)>,
    keys: Res<ButtonInput<KeyCode>>,
    mut view: ResMut<ObjectivesView>,
    mut queue: ResMut<MessageQueue>,
    mut enter: ResMut<EnterWaits>,
    mut out: MessageWriter<ScriptReply>,
    menu: Option<Res<InGameMenu>>,
) {
    let clicked = clicks.read().any(|c| buttons.contains(c.0));
    // Under the in-game menu the key is the menu's.
    let pressed_enter = !menu.is_some_and(|m| m.open) && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter));
    let open = !queue.0.is_empty() || view.visible;
    if !open {
        if pressed_enter && let Some(id) = enter.0.pop_front() {
            out.write(ScriptReply::EnterKeyDone { id });
        }
        return;
    }
    if !clicked && !pressed_enter {
        return;
    }
    if let Some(m) = queue.0.pop_front() {
        out.write(ScriptReply::MessageDismissed { id: m.id });
    } else {
        view.visible = false;
    }
}

/// Tell the rest of the client whether the window is over the match ([`MissionWindow`]).
fn window_open(view: Res<ObjectivesView>, queue: Res<MessageQueue>, state: Option<Res<State<AppState>>>, mut window: ResMut<MissionWindow>) {
    let playing = state.is_none_or(|s| *s.get() == AppState::InGame);
    window.set_if_neq(MissionWindow(playing && (view.visible || !queue.0.is_empty())));
}

/// The match is left: its messages go with it.
fn forget_messages(mut queue: ResMut<MessageQueue>) {
    queue.0.clear();
}

pub struct PresentationPlugin;

fn reset_bridge(mut bridge: ResMut<BridgeState>) {
    *bridge = default();
}

fn forget_transporter_slots(mut slots: ResMut<crate::render::fx::stock_transport::TransporterSlots>) {
    slots.clear();
}

/// Back at the front end (UI-34): titles, fades, queued message boxes, pending movie replies and the
/// objectives panel of the match are gone, whatever ended it (a mission's debrief, F10, the in-game menu).
#[allow(clippy::too_many_arguments)]
fn reset_presentation(
    mut titles: ResMut<Titles>,
    mut fade: ResMut<FadeState>,
    mut cine: ResMut<CineractiveState>,
    mut movies: ResMut<PendingMovies>,
    mut view: ResMut<ObjectivesView>,
    mut queue: ResMut<MessageQueue>,
    mut enter: ResMut<EnterWaits>,
    mut sounds: ResMut<ScriptSounds>,
    mut stop: MessageWriter<StopScriptSound>,
    mut mute: ResMut<crate::shared::sound::SoundMute>,
    mut slots: ResMut<crate::render::fx::stock_transport::TransporterSlots>,
) {
    slots.clear();
    // The menus are not muted by the match's script.
    *mute = default();
    // A script's stream does not play on into the menus.
    for (id, _) in std::mem::take(&mut sounds.pending) {
        stop.write(StopScriptSound { id });
    }
    sounds.last_tick = 0;
    sounds.music.clear();
    sounds.track = None;
    sounds.fade_left = 0.0;
    titles.items.clear();
    // `Titles::default()` is not dirty, so the layer would keep what it drew.
    titles.dirty = true;
    *fade = default();
    *cine = default();
    movies.0.clear();
    *view = default();
    enter.0.clear();
    queue.0.clear();
}

/// Takes note of the movies a script waits for, and tells it when one is over.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MovieReplies;

/// Systems by which a click or key shows, closes or scrolls the objectives.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ObjectivesInput;

impl Plugin for PresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Titles>()
            .init_resource::<FadeState>()
            .init_resource::<CineractiveState>()
            .init_resource::<CineractiveClock>()
            .init_resource::<Unhandled>()
            .init_resource::<crate::render::stock::nebula_light::ScriptNebulaSpins>()
            .init_resource::<crate::shared::sound::SoundMute>()
            .init_resource::<PendingMovies>()
            .init_resource::<BridgeState>()
            .add_message::<BridgeScene>()
            .init_resource::<ScriptSounds>()
            .init_resource::<crate::render::cull::ScriptView>()
            .add_message::<crate::shared::sound::SoundStarted>()
            .init_resource::<ObjectivesView>()
            .init_resource::<crate::ui::objectives_panel::ObjectivesArt>()
            .init_resource::<MessageQueue>()
            .init_resource::<MissionWindow>()
            .init_resource::<EnterWaits>()
            .init_resource::<crate::render::fx::stock_transport::TransporterSlots>()
            .add_systems(OnEnter(AppState::FrontEnd), (reset_presentation, reset_bridge))
            // A glow must not outlive its match: a unit that reuses the id would show it (#1700).
            .add_systems(OnEnter(AppState::Loading), forget_transporter_slots)
            .add_systems(OnExit(AppState::InGame), (forget_transporter_slots, forget_messages))
            .add_message::<ScriptReply>()
            .add_message::<MessageBox>()
            .add_message::<crate::shared::movies::Requested>()
            .add_message::<MovieFinished>()
            .add_message::<SimMsg>()
            .add_message::<StopScriptSound>()
            .add_message::<FadeScriptSound>()
            .add_message::<PlayScriptSound>()
            .add_message::<ButtonClicked>()
            .add_systems(Startup, spawn_layers.run_if(resource_exists::<Theme>))
            .add_systems(
                Update,
                (clear_sounds_on_restart, consume, bridge_state, sound_replies, fade_cutscene_music, sync_notification_visibility, run_clock, movie_replies.in_set(MovieReplies), (skip_cineractive, apply_replies).chain().in_set(crate::app::UiStep::CutsceneEnd), end_messages_on_skip, toggle_objectives.in_set(ObjectivesInput), queue_messages, (ok_pressed.in_set(ObjectivesInput), window_open).chain(), draw_titles.after_weak(super::profile::ProfileSync).run_if(resource_exists::<Theme>), draw_fade, draw_panel.run_if(resource_exists::<Theme>), space_list_entries).chain().in_set(GameSet::Ui),
            );
        // The script's overlay messages, `print` lines and team text.
        super::script_text::build(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim_link::Bus;
    use crate::render::sprite_font::SpriteText;
    use sta_core::Fixed;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).init_resource::<ButtonInput<KeyCode>>().add_plugins(PresentationPlugin);
        crate::app::configure_sets(&mut app);
        app
    }

    /// Time stands still between the test's own steps (`Time<Real>` advances only when a test says so).
    fn frozen(app: &mut App) {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        app.update();
    }

    fn step(app: &mut App, seconds: f32) {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(seconds)));
        app.update();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
    }

    fn send(app: &mut App, p: Presentation) {
        app.world_mut().write_message(SimMsg(SimEvent::Present(p)));
        app.update();
    }

    fn secs(s: i32) -> Fixed {
        Fixed::from_int(s)
    }

    fn replies(app: &mut App) -> Vec<ScriptReply> {
        app.world_mut().resource_mut::<Messages<ScriptReply>>().drain().collect()
    }

    fn script_glows(app: &App) -> Vec<u32> {
        app.world().resource::<crate::render::fx::stock_transport::TransporterSlots>().ids().map(|e| e.0).collect()
    }

    /// A map nebula's spin goes to its region's drawn nebula; a script-made nebula unit's to the unit.
    #[test]
    fn nebula_spins_of_map_nebulae_wait_for_their_region() {
        let mut app = app();
        let axes = [Fixed::from_f64(0.5), Fixed::ZERO, secs(2)];
        send(&mut app, Presentation::NebulaSpin { nebula: sta_sim::present::map_region_handle(3).unwrap(), axes });
        let spins = &app.world().resource::<crate::render::stock::nebula_light::ScriptNebulaSpins>().0;
        assert_eq!(spins.get(&3), Some(&Vec3::new(0.5, 0.0, 2.0)));
        assert_eq!(app.world().resource::<Unhandled>().count("NebulaSpin"), 0);
        send(&mut app, Presentation::NebulaSpin { nebula: sta_sim::EntityId(12), axes });
        assert_eq!(app.world().resource::<Unhandled>().count("NebulaSpin"), 0);
        let spins = app.world().resource::<crate::render::stock::nebula_light::ScriptNebulaSpins>();
        assert_eq!((spins.0.len(), spins.1.get(&sta_sim::EntityId(12))), (1, Some(&Vec3::new(0.5, 0.0, 2.0))));
    }

    /// A restart in place (the sim's clock going back) drops the weights of the run before.
    #[test]
    fn a_restart_in_place_drops_the_map_nebulae_spins() {
        use crate::sim_link::SimLink;
        use sta_sim::command::LocalRouter;
        use sta_sim::WorldSource;
        let link_at = |ticks: u32| {
            let mut sim = sta_sim::Sim::new(1);
            for _ in 0..ticks {
                sim.step(&[]);
            }
            SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), sta_core::PlayerId(0))
        };
        let mut app = app();
        frozen(&mut app);
        app.add_plugins(bevy::state::app::StatesPlugin).init_state::<crate::app::AppState>().insert_resource(link_at(5));
        app.update();
        send(&mut app, Presentation::NebulaSpin { nebula: sta_sim::present::map_region_handle(3).unwrap(), axes: [secs(1); 3] });
        let kept = |app: &App| app.world().resource::<crate::render::stock::nebula_light::ScriptNebulaSpins>().0.len();
        assert_eq!(kept(&app), 1);
        app.insert_resource(link_at(0));
        app.update();
        assert_eq!(kept(&app), 0);
    }

    #[test]
    fn script_transporter_requests_start_and_billboard_removals_end_the_glow() {
        let mut app = app();
        send(&mut app, Presentation::Effect { kind: "transporter".into(), on: sta_sim::EntityId(7) });
        send(&mut app, Presentation::Call { name: "A2.AddTransporterEffect".into(), args: vec![Arg::Entity(sta_sim::EntityId(9))] });
        assert_eq!(script_glows(&app), [7, 9]);
        // A removal for an object with no glow is a no-op; one with a glow ends it.
        send(&mut app, Presentation::Call { name: "A1.RemoveBillboardEffect".into(), args: vec![Arg::Int(5)] });
        assert_eq!(script_glows(&app), [7, 9]);
        send(&mut app, Presentation::Call { name: "A1.RemoveBillboardEffect".into(), args: vec![Arg::Int(7)] });
        send(&mut app, Presentation::Call { name: "A2.RemoveBillboardEffect".into(), args: vec![Arg::Int(9)] });
        assert_eq!(script_glows(&app), Vec::<u32>::new());
        assert_eq!(app.world().resource::<Unhandled>().list(), Vec::<(&str, u32)>::new());
    }

    #[test]
    fn a_second_add_changes_nothing_and_an_add_after_the_removal_works_again() {
        let mut app = app();
        let add = |app: &mut App| send(app, Presentation::Effect { kind: "transporter".into(), on: sta_sim::EntityId(7) });
        add(&mut app);
        add(&mut app);
        assert_eq!(script_glows(&app), [7]);
        send(&mut app, Presentation::Call { name: "A1.RemoveBillboardEffect".into(), args: vec![Arg::Int(7)] });
        assert_eq!(script_glows(&app), Vec::<u32>::new(), "one removal empties the one slot");
        add(&mut app);
        assert_eq!(script_glows(&app), [7]);
    }

    /// Mission end, restart, quit and save-load: the slots do not reach a unit that reuses the id.
    #[test]
    fn the_slots_are_cleared_when_the_match_ends_or_the_next_loads() {
        for (from, to) in [(AppState::InGame, AppState::FrontEnd), (AppState::InGame, AppState::Loading), (AppState::FrontEnd, AppState::Loading)] {
            let mut app = app();
            app.add_plugins(bevy::state::app::StatesPlugin).insert_state(from);
            app.update();
            send(&mut app, Presentation::Effect { kind: "transporter".into(), on: sta_sim::EntityId(7) });
            assert_eq!(script_glows(&app), [7]);
            app.world_mut().resource_mut::<NextState<AppState>>().set(to);
            app.update();
            app.update();
            assert_eq!(script_glows(&app), Vec::<u32>::new(), "{from:?} to {to:?}");
            // A new unit with the same id starts without a glow.
            send(&mut app, Presentation::Call { name: "A1.RemoveBillboardEffect".into(), args: vec![Arg::Int(7)] });
            assert_eq!(script_glows(&app), Vec::<u32>::new());
        }
    }

    #[test]
    fn a_transporter_request_inside_a_cineractive_is_taken_like_any_other() {
        let mut app = app();
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        send(&mut app, Presentation::Effect { kind: "transporter".into(), on: sta_sim::EntityId(4) });
        assert_eq!(script_glows(&app), [4]);
        send(&mut app, Presentation::Cineractive { on: false, skippable: false });
        assert_eq!(script_glows(&app), [4], "the end of the cineractive does not clear it; the removal call or the object does");
    }

    #[test]
    fn the_armada_i_minimap_message_and_grid_call_are_not_listed_as_unhandled() {
        let mut app = app();
        send(&mut app, Presentation::Call { name: "A1.MinimapMessage".into(), args: Vec::new() });
        send(&mut app, Presentation::Call { name: "A1.GridVisible".into(), args: vec![Arg::Bool(false)] });
        assert_eq!(app.world().resource::<Unhandled>().list(), Vec::<(&str, u32)>::new());
    }

    #[test]
    fn armada_ii_minimap_marks_and_grid_calls_are_taken_and_the_grid_returns_after_the_cineractive() {
        let mut app = app();
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        for name in ["A2.MinimapMessage", "UI.addMinimapMark"] {
            send(&mut app, Presentation::Call { name: name.into(), args: Vec::new() });
        }
        send(&mut app, Presentation::Call { name: "A2.GridVisible".into(), args: vec![Arg::Bool(false)] });
        assert_eq!(app.world().resource::<Unhandled>().list(), Vec::<(&str, u32)>::new());
        assert!(app.world().resource::<CineractiveState>().on, "the cineractive hides the grid");
        // The script never asks for the grid back: the end of the cineractive brings it.
        send(&mut app, Presentation::Cineractive { on: false, skippable: false });
        assert!(!app.world().resource::<CineractiveState>().on);
    }

    #[test]
    fn titles_use_the_title_colour_and_subtitles_stay_white() {
        assert_eq!(title_colour(false), TITLE_COLOUR);
        assert_eq!(title_colour(true), [1.0; 3]);
        assert_ne!(title_colour(false), title_colour(true));
    }

    #[test]
    fn an_instant_clear_on_a_clear_screen_is_not_a_cineractives_first_fade() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Fade { out: false, seconds: Fixed::ZERO, rgb: [0; 3] });
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0);
        // The first real fade in still opens from black.
        send(&mut app, Presentation::Fade { out: false, seconds: secs(2), rgb: [0; 3] });
        assert!(app.world().resource::<FadeState>().alpha > 0.99);
        // A clear of a held black does clear it.
        send(&mut app, Presentation::Fade { out: true, seconds: Fixed::ZERO, rgb: [0; 3] });
        assert_eq!(app.world().resource::<FadeState>().alpha, 1.0);
        send(&mut app, Presentation::Fade { out: false, seconds: Fixed::ZERO, rgb: [0; 3] });
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0);
    }

    #[test]
    fn an_a2_show_title_places_the_typed_title_and_centres_on_a_negative_x() {
        let mut app = app();
        send(&mut app, Presentation::Title { id: 4, text: "Caption".into(), subtitle: false, seconds: None });
        send(&mut app, Presentation::Call { name: "A2.ShowTitle".into(), args: vec![Arg::Int(4), Arg::Int(-1), Arg::Int(200), Arg::Bool(true)] });
        send(&mut app, Presentation::Title { id: 5, text: "Heading".into(), subtitle: false, seconds: None });
        send(&mut app, Presentation::Call { name: "A2.ShowTitle".into(), args: vec![Arg::Int(5), Arg::Int(100), Arg::Int(120), Arg::Bool(true)] });
        let t = app.world().resource::<Titles>();
        assert!(t.items[0].centred);
        assert_eq!(t.items[0].place, Place { canvas: A2_CANVAS, at: Vec2::new(0.0, 200.0) });
        assert!(!t.items[1].centred);
        assert_eq!(t.items[1].place.at, Vec2::new(100.0, 120.0));
        assert_eq!(app.world().resource::<Unhandled>().count("A2.ShowTitle"), 0);
    }

    #[test]
    fn native_a2_titles_fade_in_and_fade_out_when_requested() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Title { id: 1, text: "Caption".into(), subtitle: true, seconds: None });
        send(&mut app, Presentation::Call {
            name: "A2.ShowSubtitle".into(),
            args: vec![Arg::Int(1), Arg::Int(-1), Arg::Int(100), Arg::Bool(true)],
        });
        assert_eq!(app.world().resource::<Titles>().items[0].level(), 0.0);
        step(&mut app, 0.5);
        assert!((app.world().resource::<Titles>().items[0].level() - 0.5).abs() < 0.001);
        frozen(&mut app);
        send(&mut app, Presentation::Call {
            name: "A2.RemoveSubtitle".into(),
            args: vec![Arg::Int(1), Arg::Bool(true)],
        });
        assert_eq!(app.world().resource::<Titles>().items.len(), 1);
        step(&mut app, 0.25);
        assert!((app.world().resource::<Titles>().items[0].level() - 0.25).abs() < 0.001);
        step(&mut app, 0.3);
        assert!(app.world().resource::<Titles>().items.is_empty());
    }

    #[test]
    fn a2_fade_remove_clears_a_held_fade_without_leaving_the_shot() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Fade { out: true, seconds: Fixed::ZERO, rgb: [0; 3] });
        send(&mut app, Presentation::Call { name: "A2.FadeRemove".into(), args: vec![] });
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0);
        assert!(app.world().resource::<CineractiveState>().on);
    }

    #[test]
    fn titles_show_at_their_places_and_go_when_removed_or_timed_out() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Title { id: 1, text: "Hello".into(), subtitle: false, seconds: None });
        send(&mut app, Presentation::Title { id: 2, text: "Sub".into(), subtitle: true, seconds: Some(secs(2)) });
        let t = app.world().resource::<Titles>();
        assert_eq!(t.items.len(), 2);
        assert_eq!(t.items[0].place.at, TITLE_AT);
        assert_eq!(t.items[1].place.at, SUBTITLE_AT);
        // A1 places a title by its id, in its own canvas.
        send(&mut app, Presentation::Call { name: "A1.ShowTitle".into(), args: vec![Arg::Int(1), Arg::Int(0), Arg::Int(380), Arg::Int(640), Arg::Int(40), Arg::Bool(true)] });
        assert_eq!(app.world().resource::<Titles>().items[0].place, Place { canvas: A1_CANVAS, at: Vec2::new(0.0, 380.0) });
        // A2 with a placement and seconds.
        send(&mut app, Presentation::Call { name: "UI.addSubtitle".into(), args: vec![Arg::Int(3), Arg::Text("Press spacebar to skip".into()), Arg::Num(secs(50)), Arg::Num(secs(1000)), Arg::Num(secs(3)), Arg::Bool(true)] });
        let t = app.world().resource::<Titles>();
        assert_eq!(t.items[2].place.at, Vec2::new(50.0, 1000.0));
        assert!(t.items[2].left.is_some_and(|l| l > 2.9 && l <= 3.0));
        send(&mut app, Presentation::RemoveTitle { id: 1 });
        assert!(app.world().resource::<Titles>().items.iter().all(|t| t.id != 1));
        app.world_mut().resource_mut::<Titles>().tick(2.5);
        let ids: Vec<_> = app.world().resource::<Titles>().items.iter().map(|t| t.id).collect();
        assert_eq!(ids, [3]);
        assert_eq!(app.world().resource::<Unhandled>().list(), Vec::<(&str, u32)>::new());
    }

    #[test]
    fn a_script_sound_reaches_the_audio_layer_and_stop_sounds_stops_it() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        send(&mut app, Presentation::Sound { id: 1, name: "Voice.mp3".into(), at: None });
        let heard = |app: &mut App| -> Vec<(String, Bus)> { app.world_mut().resource_mut::<Messages<PlayScriptSound>>().drain().map(|m| (m.name.clone(), m.bus())).collect() };
        assert_eq!(heard(&mut app), [("Voice.mp3".to_owned(), Bus::ScriptVoice)], "at the voice volume");
        send(&mut app, a2_music(7, "Track.mp3"));
        assert_eq!(heard(&mut app), [("Track.mp3".to_owned(), Bus::ScriptMusic)], "at the music volume");
        send(&mut app, Presentation::StopSound { id: 1 });
        assert_eq!(app.world_mut().resource_mut::<Messages<StopScriptSound>>().drain().count(), 1);
        assert_eq!(app.world().resource::<Unhandled>().count("Sound"), 0);
    }

    /// Plays `name` (as `id`) through the host and tells it the clip is `length` seconds long.
    fn start(app: &mut App, p: Presentation, name: &str, length: f32) {
        use crate::shared::sound::SoundStarted;
        let script_id = match &p {
            Presentation::Sound { id, .. } => *id,
            Presentation::Call { args, .. } => match args.first() {
                Some(Arg::Int(id)) => u32::try_from(*id).unwrap(),
                _ => panic!("music call without a script handle"),
            },
            _ => panic!("expected a script audio request"),
        };
        send(app, p);
        app.world_mut().write_message(SoundStarted { name: name.into(), bus: Bus::Ui, seconds: Some(length), script_id: Some(script_id) });
        app.update();
    }

    /// `Media:playMusic` holds its track until `stopMusic`, and neither is reported as not shown.
    #[test]
    fn a_scripts_looped_track_is_held_until_it_is_stopped() {
        let mut app = app();
        send(&mut app, Presentation::Music { name: "clip_m.mp3".into(), looped: true });
        assert_eq!(app.world().resource::<ScriptSounds>().track(), Some("clip_m.mp3"));
        assert!(!app.world().resource::<ScriptSounds>().any_playing(), "event voices play over it");
        send(&mut app, Presentation::StopMusic);
        assert_eq!(app.world().resource::<ScriptSounds>().track(), None);
        assert!(app.world().resource::<Unhandled>().list().is_empty());
    }

    fn a2_music(id: i64, file: &str) -> Presentation {
        Presentation::Call { name: "A2.PlayMusic".into(), args: vec![Arg::Int(id), Arg::Text(file.into())] }
    }

    /// The ids of the streams stopped since the last call.
    fn stops(app: &mut App) -> Vec<u32> {
        app.world_mut().resource_mut::<Messages<StopScriptSound>>().drain().map(|m| m.id).collect()
    }

    fn bus_cuts(app: &mut App) -> usize {
        stops(app).len()
    }

    /// The opening cutscene ends while its music still plays: that track alone fades out (a voice
    /// line plays on), and the ambient music is held until the fade is over.
    #[test]
    fn the_cutscene_music_fades_out_when_the_cutscene_ends() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        app.world_mut().resource_mut::<CineractiveState>().on = true;
        start(&mut app, a2_music(1, "clip_t.wav"), "clip_t.wav", 60.0);
        start(&mut app, Presentation::Sound { id: 2, name: "clip_b.wav".into(), at: None }, "clip_b.wav", 60.0);
        let fades = |app: &mut App| -> Vec<(u32, f32)> { app.world_mut().resource_mut::<Messages<FadeScriptSound>>().drain().map(|m| (m.id, m.secs)).collect() };
        assert!(fades(&mut app).is_empty(), "nothing fades while the cutscene runs");
        assert!(!app.world().resource::<ScriptSounds>().music_fading());
        app.world_mut().resource_mut::<CineractiveState>().on = false;
        app.update();
        assert_eq!(fades(&mut app), [(1, CUTSCENE_MUSIC_FADE_SECS)]);
        assert!(app.world().resource::<ScriptSounds>().music_fading(), "the ambient music waits for the fade");
        step(&mut app, CUTSCENE_MUSIC_FADE_SECS + 0.1);
        assert!(!app.world().resource::<ScriptSounds>().music_fading());
        assert!(fades(&mut app).is_empty(), "faded once");
    }

    #[test]
    fn stopping_a_script_stream_stops_that_stream_alone() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        // The music is message 1, a long voice line message 2 (the A2 counter is shared).
        start(&mut app, a2_music(1, "clip_t.wav"), "clip_t.wav", 10.0);
        start(&mut app, Presentation::Sound { id: 2, name: "clip_b.wav".into(), at: None }, "clip_b.wav", 20.0);
        let _ = bus_cuts(&mut app);
        send(&mut app, Presentation::StopSound { id: 1 });
        assert_eq!(stops(&mut app), [1], "the stop names the track and nothing else");
        assert_eq!(app.world().resource::<ScriptSounds>().playing(), [2], "the voice line is still playing");
        assert!(replies(&mut app).is_empty());
        send(&mut app, Presentation::StopSound { id: 2 });
        assert_eq!(stops(&mut app), [2]);
        assert!(app.world().resource::<ScriptSounds>().playing().is_empty());
    }

    #[test]
    fn a_stopped_stream_report_cannot_complete_another_request_for_the_same_file() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        let name = "message.wav";
        for id in [1, 2] {
            send(&mut app, Presentation::Sound { id, name: name.into(), at: None });
        }
        send(&mut app, Presentation::StopSound { id: 1 });
        for (script_id, seconds) in [(None, None), (Some(1), None), (Some(2), Some(1.0))] {
            app.world_mut().write_message(SoundStarted { name: name.into(), bus: Bus::Ui, seconds, script_id });
        }
        app.update();
        assert!(replies(&mut app).is_empty());
        assert_eq!(app.world().resource::<ScriptSounds>().playing(), [2]);
        step(&mut app, 1.01);
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 2 }]);
    }

    #[test]
    fn a_skip_stops_every_pending_stream_and_ends_its_wait() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        start(&mut app, a2_music(1, "clip_t.wav"), "clip_t.wav", 10.0);
        start(&mut app, Presentation::Sound { id: 2, name: "clip_a.wav".into(), at: None }, "clip_a.wav", 20.0);
        let _ = bus_cuts(&mut app);
        let _ = replies(&mut app);
        app.world_mut().write_message(ScriptReply::CineractiveSkipped);
        app.update();
        let mut cut = stops(&mut app);
        cut.sort_unstable();
        assert_eq!(cut, [1, 2], "the skip stops the streams the script had playing");
        let done = replies(&mut app);
        assert!(done.contains(&ScriptReply::SoundDone { id: 1 }) && done.contains(&ScriptReply::SoundDone { id: 2 }), "{done:?}");
        assert!(app.world().resource::<ScriptSounds>().playing().is_empty());
        // The script then stops its current line: nothing is left to stop, nothing is cut twice.
        send(&mut app, Presentation::StopSound { id: 2 });
        assert_eq!(bus_cuts(&mut app), 0);
    }

    #[test]
    fn a_restart_in_place_drops_the_old_runs_messages() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        use crate::sim_link::SimLink;
        use sta_sim::command::LocalRouter;
        use sta_sim::WorldSource;
        let link_at = |ticks: u32| {
            let mut sim = sta_sim::Sim::new(1);
            for _ in 0..ticks {
                sim.step(&[]);
            }
            SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), sta_core::PlayerId(0))
        };
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>().insert_resource(link_at(5));
        start(&mut app, Presentation::Sound { id: 1, name: "clip_c.wav".into(), at: None }, "clip_c.wav", 20.0);
        let _ = bus_cuts(&mut app);
        let _ = replies(&mut app);
        // The mission restarts in place: the sim's clock goes back.
        app.insert_resource(link_at(0));
        app.update();
        assert!(app.world().resource::<ScriptSounds>().playing().is_empty(), "the old run's message is gone");
        assert_eq!(bus_cuts(&mut app), 1, "and what still played is cut");
        // The new run's message 1 is not ended by anything left of the old one.
        start(&mut app, Presentation::Sound { id: 1, name: "clip_d.wav".into(), at: None }, "clip_d.wav", 20.0);
        assert!(replies(&mut app).is_empty());
        assert_eq!(app.world().resource::<ScriptSounds>().playing(), [1]);
    }

    #[test]
    fn a_wait_on_a_message_ends_with_its_clip_in_real_time_even_while_the_game_is_paused() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.insert_resource(crate::clock::AnimClock::new(crate::clock::ClockMode::Wall, 0));
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        start(&mut app, Presentation::Sound { id: 4, name: "clip_a.wav".into(), at: None }, "clip_a.wav", 5.0);
        app.world_mut().resource_mut::<crate::clock::AnimClock>().set_paused(true);
        step(&mut app, 6.0);
        // The audio is not paused with the game, so the clip has ended and the wait with it (the paused sim holds the script).
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 4 }]);
    }

    #[test]
    fn stopping_a_message_that_has_ended_does_nothing() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        start(&mut app, Presentation::Sound { id: 3, name: "short.wav".into(), at: None }, "short.wav", 1.0);
        start(&mut app, Presentation::Sound { id: 4, name: "long.wav".into(), at: None }, "long.wav", 60.0);
        step(&mut app, 1.5);
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 3 }], "the short clip is over");
        let _ = bus_cuts(&mut app);
        // A skip stops the "current" message, which has ended: the engine ignores the id.
        send(&mut app, Presentation::StopSound { id: 3 });
        assert_eq!(bus_cuts(&mut app), 0);
        assert_eq!(app.world().resource::<ScriptSounds>().playing(), [4], "the other line plays on");
    }

    /// Script streams overlay: a second message or track neither queues behind nor cuts the first,
    /// and a stop of a stale id (never started, or ended) stops nothing.
    #[test]
    fn script_streams_overlay_and_only_a_live_id_can_be_stopped() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        start(&mut app, Presentation::Sound { id: 1, name: "clip_a.wav".into(), at: None }, "clip_a.wav", 30.0);
        start(&mut app, a2_music(2, "clip_m.wav"), "clip_m.wav", 60.0);
        start(&mut app, Presentation::Sound { id: 3, name: "clip_b.wav".into(), at: None }, "clip_b.wav", 5.0);
        let played: Vec<(u32, String)> = app.world_mut().resource_mut::<Messages<PlayScriptSound>>().drain().map(|m| (m.id, m.name)).collect();
        assert_eq!(played, [(1, "clip_a.wav".to_owned()), (2, "clip_m.wav".to_owned()), (3, "clip_b.wav".to_owned())], "all three start at once, none waits for another");
        assert!(stops(&mut app).is_empty(), "a new track does not stop the one before it");
        assert!(app.world().resource::<ScriptSounds>().any_playing());
        send(&mut app, Presentation::StopSound { id: 9 });
        assert!(stops(&mut app).is_empty(), "an id that never played is ignored");
        send(&mut app, Presentation::StopSound { id: 2 });
        assert_eq!(stops(&mut app), [2], "the track stops and the voice lines play on");
        assert_eq!(app.world().resource::<ScriptSounds>().playing(), [1, 3]);
    }

    /// Each condition of the event-voice suppression holds on its own.
    #[test]
    fn event_voices_are_silenced_by_a_cutscene_a_script_stream_or_a_movie_each_alone() {
        let mut busy = ScriptSounds::default();
        busy.start_for_test(5);
        let movie = MoviesPlaying { busy: true, ..default() };
        assert!(!event_voices_silenced(false, None, None));
        assert!(!event_voices_silenced(false, Some(&ScriptSounds::default()), Some(&MoviesPlaying::default())));
        assert!(event_voices_silenced(true, None, None), "the cinematic view");
        assert!(event_voices_silenced(false, Some(&busy), None), "a script stream");
        assert!(event_voices_silenced(false, None, Some(&movie)), "a movie");
    }

    /// Entering the front end stops the script's streams, so a track does not play into the menu.
    #[test]
    fn leaving_the_match_stops_the_script_streams() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.add_plugins(bevy::state::app::StatesPlugin).init_state::<crate::app::AppState>();
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        app.update();
        start(&mut app, a2_music(1, "clip_m.wav"), "clip_m.wav", 60.0);
        start(&mut app, Presentation::Sound { id: 2, name: "clip_a.wav".into(), at: None }, "clip_a.wav", 30.0);
        let _ = stops(&mut app);
        app.world_mut().resource_mut::<NextState<crate::app::AppState>>().set(crate::app::AppState::FrontEnd);
        app.update();
        let mut cut = stops(&mut app);
        cut.sort_unstable();
        assert_eq!(cut, [1, 2]);
        assert!(!app.world().resource::<ScriptSounds>().any_playing());
    }

    fn mute_call(f: Arg) -> Presentation {
        Presentation::Call { name: "A2.MuteSounds".into(), args: vec![f] }
    }

    /// `MuteSounds(f)` sets the master multiplier (held to 0..1, a non-number ignored and listed),
    /// and the match's end, the front end and a restart in place put it back to 1.
    #[test]
    fn mute_sounds_sets_the_multiplier_and_it_is_reset_when_the_match_is_left_or_restarted() {
        use crate::sim_link::SimLink;
        use sta_sim::command::LocalRouter;
        use sta_sim::WorldSource;
        let link_at = |ticks: u32| {
            let mut sim = sta_sim::Sim::new(1);
            for _ in 0..ticks {
                sim.step(&[]);
            }
            SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), sta_core::PlayerId(0))
        };
        let mut app = app();
        frozen(&mut app);
        app.add_plugins(bevy::state::app::StatesPlugin).init_state::<crate::app::AppState>().insert_resource(link_at(5));
        app.update();
        let level = |app: &App| app.world().resource::<crate::shared::sound::SoundMute>().0;
        assert_eq!(level(&app), 1.0);
        send(&mut app, mute_call(Arg::Num(Fixed::from_f64(0.37))));
        assert!((level(&app) - 0.37).abs() < 1e-6);
        send(&mut app, mute_call(Arg::Num(Fixed::from_int(7))));
        assert_eq!(level(&app), 1.0, "held to full level");
        send(&mut app, mute_call(Arg::Num(Fixed::from_f64(0.25))));
        send(&mut app, mute_call(Arg::Bool(true)));
        assert!((level(&app) - 0.25).abs() < 1e-6, "a non-number leaves it");
        assert_eq!(app.world().resource::<Unhandled>().count("A2.MuteSounds"), 1);
        // A retry starts the intro again: the sim's clock goes back and the multiplier with it.
        app.insert_resource(link_at(0));
        app.update();
        assert_eq!(level(&app), 1.0, "a restart in place un-mutes");
        send(&mut app, mute_call(Arg::Num(Fixed::from_f64(0.29))));
        app.world_mut().resource_mut::<NextState<crate::app::AppState>>().set(crate::app::AppState::FrontEnd);
        app.update();
        assert_eq!(level(&app), 1.0, "leaving the match un-mutes");
    }

    fn view_call(name: &str, args: Vec<Arg>) -> Presentation {
        Presentation::Call { name: name.into(), args }
    }

    /// The three view calls of Armada II set the client's [`ScriptView`](crate::render::cull::ScriptView)
    /// and are not listed as unhandled; Restore puts the file's distance back, a value that is not
    /// a positive number is ignored, and a restart in place clears the lot.
    #[test]
    fn the_view_calls_set_the_script_view_and_a_restart_clears_it() {
        use crate::render::cull::ScriptView;
        use crate::sim_link::SimLink;
        use sta_sim::command::LocalRouter;
        use sta_sim::WorldSource;
        let link_at = |ticks: u32| {
            let mut sim = sta_sim::Sim::new(1);
            for _ in 0..ticks {
                sim.step(&[]);
            }
            SimLink::new(Box::new(sim), Box::new(LocalRouter::new()), sta_core::PlayerId(0))
        };
        let mut app = app();
        frozen(&mut app);
        app.insert_resource(link_at(5));
        app.update();
        let view = |app: &App| *app.world().resource::<ScriptView>();
        let n = |v: i32| Arg::Num(Fixed::from_int(v));
        send(&mut app, view_call("A2.SetObjectCullingDistance", vec![n(1800)]));
        send(&mut app, view_call("A2.SetClippingDistance", vec![n(4000)]));
        assert_eq!(view(&app), ScriptView { cull: Some(1800.0), far: Some(4000.0) });
        send(&mut app, view_call("A2.SetObjectCullingDistance", vec![n(-5)]));
        send(&mut app, view_call("A2.SetObjectCullingDistance", vec![Arg::Bool(true)]));
        assert_eq!(view(&app).cull, Some(1800.0), "not a distance: ignored");
        send(&mut app, view_call("A2.RestoreObjectCullingDistance", vec![]));
        assert_eq!(view(&app), ScriptView { cull: None, far: Some(4000.0) }, "Restore is the culling distance only");
        for name in ["A2.SetObjectCullingDistance", "A2.RestoreObjectCullingDistance", "A2.SetClippingDistance"] {
            assert_eq!(app.world().resource::<Unhandled>().count(name), 0);
        }
        send(&mut app, view_call("A2.SetObjectCullingDistance", vec![n(3000)]));
        app.insert_resource(link_at(0));
        app.update();
        assert_eq!(view(&app), ScriptView::default(), "a restart in place sets its own");
    }

    #[test]
    fn an_a2_music_wait_ends_with_its_clip() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        send(&mut app, a2_music(14, "clip_t.wav"));
        let heard: Vec<String> = app.world_mut().resource_mut::<Messages<PlayScriptSound>>().drain().map(|m| m.name).collect();
        assert_eq!(heard, ["clip_t.wav"], "the track is played, not left unhandled");
        assert_eq!(app.world().resource::<Unhandled>().count("A2.PlayMusic"), 0);
        app.world_mut().write_message(SoundStarted { name: "clip_t.wav".into(), bus: Bus::Ui, seconds: Some(10.0), script_id: Some(14) });
        app.update();
        step(&mut app, 9.0);
        assert!(replies(&mut app).is_empty(), "a script that waits for its track is still waiting at 9 s");
        step(&mut app, 1.5);
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 14 }], "and is released when the clip has played");
    }

    #[test]
    fn a_cineractive_opens_black_and_its_end_clears_the_fade() {
        let mut app = app();
        // Real time would run the 2 s fade-in between the test's own updates (a slow runner loses 1 % in 20 ms).
        frozen(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        send(&mut app, Presentation::Fade { out: false, seconds: Fixed::from_int(2), rgb: [0; 3] });
        assert!(app.world().resource::<FadeState>().alpha > 0.99, "the first fade in starts from black");
        send(&mut app, Presentation::Fade { out: true, seconds: Fixed::ZERO, rgb: [0; 3] });
        assert_eq!(app.world().resource::<FadeState>().alpha, 1.0);
        send(&mut app, Presentation::Cineractive { on: false, skippable: true });
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0, "the game is not left black");
        // Outside a cineractive a fade in does not jump to black.
        send(&mut app, Presentation::Fade { out: false, seconds: Fixed::from_int(2), rgb: [0; 3] });
        assert_eq!(app.world().resource::<FadeState>().alpha, 0.0);
    }

    #[test]
    fn the_notices_are_hidden_over_a_cineractive() {
        let mut app = app();
        let root = app.world_mut().spawn((crate::ui::notices::NoticeRoot, Visibility::Inherited)).id();
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        assert_eq!(*app.world().get::<Visibility>(root).unwrap(), Visibility::Hidden);
        send(&mut app, Presentation::Cineractive { on: false, skippable: true });
        assert_eq!(*app.world().get::<Visibility>(root).unwrap(), Visibility::Inherited);
    }

    #[test]
    fn notification_overlays_are_hidden_during_play() {
        let mut app = app();
        app.add_plugins(bevy::state::app::StatesPlugin).init_state::<AppState>().insert_resource(Flow);
        let notices = app.world_mut().spawn((NoticeRoot, Visibility::Inherited)).id();
        let chat = app.world_mut().spawn((ChatRoot, Visibility::Inherited)).id();
        let tooltip = app.world_mut().spawn((crate::ui::notices::TipBox, Visibility::Inherited)).id();
        for (state, expected) in [
            (AppState::FrontEnd, Visibility::Inherited),
            (AppState::Loading, Visibility::Inherited),
            (AppState::InGame, Visibility::Hidden),
            (AppState::FrontEnd, Visibility::Inherited),
        ] {
            app.world_mut().resource_mut::<NextState<AppState>>().set(state);
            app.update();
            for root in [notices, chat] {
                assert_eq!(app.world().get::<Visibility>(root), Some(&expected), "{state:?}");
            }
            assert_eq!(app.world().get::<Visibility>(tooltip), Some(&Visibility::Inherited));
        }

        app.world_mut().remove_resource::<Flow>();
        app.insert_resource(SimLink::new(Box::new(sta_sim::Sim::new(1)), Box::new(sta_sim::command::LocalRouter::new()), sta_core::PlayerId(0)));
        app.update();
        for root in [notices, chat] {
            assert_eq!(app.world().get::<Visibility>(root), Some(&Visibility::Hidden), "direct map launch");
        }
    }

    #[test]
    fn a_fade_ramps_over_its_seconds() {
        let mut f = FadeState::default();
        f.start(true, 2.0, [0, 0, 0]);
        f.tick(1.0);
        assert!((f.alpha - 0.5).abs() < 1e-6);
        f.tick(5.0);
        assert_eq!(f.alpha, 1.0);
        f.start(false, 1.0, [0, 0, 0]);
        f.tick(0.25);
        assert!((f.alpha - 0.75).abs() < 1e-6);
        f.start(true, 0.0, [0, 0, 0]);
        assert_eq!(f.alpha, 1.0);
    }

    #[test]
    fn a_non_skippable_cineractive_yields_after_the_grace_and_ends_by_itself_in_the_end() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        let press = |app: &mut App, k: KeyCode| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(k);
            keys.clear();
            keys.press(k);
            app.update();
        };
        press(&mut app, KeyCode::Escape);
        assert!(replies(&mut app).is_empty(), "inside the grace Esc does nothing");
        app.world_mut().resource_mut::<CineractiveClock>().held = SKIP_GRACE_SECS;
        press(&mut app, KeyCode::Escape);
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveReleased]);
        assert!(!app.world().resource::<CineractiveState>().on);
        // Nothing is pressed: the hold ends at the cap.
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<CineractiveClock>().held = MAX_HOLD_SECS;
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveReleased]);
        assert!(!app.world().resource::<CineractiveState>().on);
        // A script that raises it again at once earns no new grace: it is released again at once.
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveReleased]);
        assert!(!app.world().resource::<CineractiveState>().on);
    }

    #[test]
    fn a_release_from_the_host_clears_the_state_and_a_skip_does_not() {
        let mut app = app();
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        app.world_mut().write_message(ScriptReply::CineractiveSkipped);
        app.update();
        assert!(app.world().resource::<CineractiveState>().on, "a skip leaves the end to the script");
        app.world_mut().write_message(ScriptReply::CineractiveReleased);
        app.update();
        assert!(!app.world().resource::<CineractiveState>().on);
    }

    #[test]
    fn space_skips_a_skippable_cineractive_once_and_the_script_gets_time_to_end_it() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: false });
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app.update();
        assert!(replies(&mut app).is_empty());
        assert!(app.world().resource::<CineractiveState>().on);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Space);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveSkipped]);
        assert!(app.world().resource::<CineractiveState>().on, "the script ends it");
        // A second press is not a second skip.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Space);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app.update();
        assert!(replies(&mut app).is_empty());
        // The script ends it: off.
        send(&mut app, Presentation::Cineractive { on: false, skippable: true });
        assert!(!app.world().resource::<CineractiveState>().on);
        // A script that does not end it after a skip is released for it.
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Space);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        app.world_mut().resource_mut::<CineractiveClock>().skipped_for = Some(AFTER_SKIP_SECS);
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveReleased]);
    }

    #[test]
    fn a_cineractive_started_in_the_frame_the_skipped_one_ended_can_be_skipped_again() {
        let mut app = app();
        frozen(&mut app);
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveSkipped]);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Space);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        // End and start in one frame.
        app.world_mut().write_message(SimMsg(SimEvent::Present(Presentation::Cineractive { on: false, skippable: true })));
        send(&mut app, Presentation::Cineractive { on: true, skippable: true });
        assert_eq!(app.world().resource::<CineractiveClock>().skipped_for, None);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::CineractiveSkipped]);
    }

    #[test]
    fn a_requested_movie_is_answered_when_it_finishes() {
        let mut app = app();
        let id = MovieId(7);
        app.world_mut().write_message(Requested { id, name: "intro".into(), bridge: false });
        app.world_mut().write_message(MovieFinished { id: MovieId(99), name: "other".into(), outcome: crate::shared::movies::MovieOutcome::Completed });
        app.update();
        assert!(replies(&mut app).is_empty(), "a movie the mission did not ask for");
        app.world_mut().write_message(MovieFinished { id, name: "intro".into(), outcome: crate::shared::movies::MovieOutcome::Completed });
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::MovieDone { id, name: "intro".into() }]);
    }

    #[test]
    fn an_earlier_armada_one_movie_cannot_complete_its_replacement() {
        let mut app = app();
        let old = MovieId(1);
        let new = MovieId(2);
        app.world_mut().write_message(Requested { id: old, name: "loop".into(), bridge: true });
        app.world_mut().write_message(Requested { id: new, name: "still".into(), bridge: true });
        app.world_mut().write_message(MovieFinished { id: old, name: "loop".into(), outcome: MovieOutcome::Failed("no screen".into()) });
        app.update();
        assert!(replies(&mut app).is_empty());
        app.world_mut().write_message(MovieFinished { id: new, name: "still".into(), outcome: MovieOutcome::Completed });
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::MovieDone { id: new, name: "still".into() }]);
    }

    #[test]
    fn a_message_waits_for_ok_and_the_script_hears_it() {
        let mut app = app();
        app.world_mut().write_message(MessageBox { id: 4, title: "Orders".into(), text: "Hold.".into() });
        app.update();
        assert_eq!(app.world().resource::<MessageQueue>().0.len(), 1);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::MessageDismissed { id: 4 }]);
        assert!(app.world().resource::<MessageQueue>().0.is_empty());
    }

    /// The Armada II family's `MessageDisplay_Set_Text_From_File`: one window, whose text a second call replaces.
    #[test]
    fn a_scripts_message_text_opens_one_message_that_the_next_replaces() {
        let mut app = app();
        let show = |title: &str| Presentation::Call { name: "A2.MessageDisplay_Set_Text_From_File".into(), args: vec![Arg::Text(title.into()), Arg::Text("Body.".into())] };
        send(&mut app, show("First"));
        send(&mut app, show("Second"));
        let open: Vec<_> = app.world().resource::<MessageQueue>().0.iter().map(|m| (m.title.clone(), m.text.clone())).collect();
        assert_eq!(open, [("Second".to_owned(), "Body.".to_owned())]);
        assert!(app.world().resource::<Unhandled>().list().is_empty());
        assert!(app.world().resource::<MissionWindow>().0, "it is a window over the match");
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
        app.update();
        assert!(app.world().resource::<MessageQueue>().0.is_empty() && !app.world().resource::<MissionWindow>().0);
    }

    /// [`MissionWindow`] follows the objectives; Enter under the open in-game menu is not the window's.
    #[test]
    fn the_mission_window_is_open_with_the_objectives_and_enter_under_the_menu_leaves_it() {
        let mut app = app();
        app.insert_resource(InGameMenu { open: true, ..default() });
        app.world_mut().resource_mut::<ObjectivesView>().visible = true;
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Enter);
        app.update();
        assert!(app.world().resource::<ObjectivesView>().visible && app.world().resource::<MissionWindow>().0);
        app.world_mut().resource_mut::<InGameMenu>().open = false;
        app.update();
        assert!(!app.world().resource::<ObjectivesView>().visible && !app.world().resource::<MissionWindow>().0);
    }

    #[test]
    fn enter_replies_to_one_wait_at_a_time_after_dismissing_a_message() {
        let mut app = app();
        app.world_mut().write_message(MessageBox { id: 4, title: "Orders".into(), text: "Hold.".into() });
        send(&mut app, Presentation::WaitForKey { id: 7 });
        send(&mut app, Presentation::WaitForKey { id: 8 });
        let mut press_enter = || {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset(KeyCode::Enter);
            keys.press(KeyCode::Enter);
            app.update();
            replies(&mut app)
        };
        assert_eq!(press_enter(), [ScriptReply::MessageDismissed { id: 4 }]);
        assert_eq!(press_enter(), [ScriptReply::EnterKeyDone { id: 7 }]);
        assert_eq!(press_enter(), [ScriptReply::EnterKeyDone { id: 8 }]);
        assert!(press_enter().is_empty());
    }

    #[test]
    fn the_briefing_panel_closes_on_enter_and_never_holds_a_message_back() {
        let mut app = app();
        app.world_mut().resource_mut::<ObjectivesView>().visible = true;
        app.world_mut().write_message(MessageBox { id: 9, title: "t".into(), text: "x".into() });
        app.update();
        // The message is in front; Enter dismisses it, the next Enter closes the panel.
        for want_visible in [true, false] {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::Enter);
            keys.clear();
            keys.press(KeyCode::Enter);
            app.update();
            assert_eq!(app.world().resource::<ObjectivesView>().visible, want_visible);
        }
        assert_eq!(replies(&mut app), [ScriptReply::MessageDismissed { id: 9 }]);
        // Nothing the panel shows is a camera hold: the cineractive state is independent of it.
        assert!(!app.world().resource::<CineractiveState>().on);
    }

    #[test]
    fn alt_o_toggles_the_objectives_and_requests_without_a_consumer_are_listed() {
        let mut app = app();
        {
            let mut k = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            k.press(KeyCode::AltLeft);
            k.press(OBJECTIVES_KEY);
        }
        app.update();
        assert!(app.world().resource::<ObjectivesView>().visible);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
        send(&mut app, Presentation::Music { name: "m".into(), looped: false });
        send(&mut app, Presentation::Music { name: "n".into(), looped: false });
        send(&mut app, Presentation::Call { name: "A1.StartCredits".into(), args: vec![] });
        // The Admiral's Log consumes its two calls.
        send(&mut app, Presentation::Call { name: "A2.RemoveFromAdLog".into(), args: vec![Arg::Int(3)] });
        send(&mut app, Presentation::Call { name: "A2.AddToAdLog".into(), args: vec![Arg::Entity(sta_sim::EntityId(3))] });
        assert_eq!(app.world().resource::<Unhandled>().list(), [("A1.StartCredits", 1), ("Music", 2)]);
    }

    #[test]
    fn titles_the_fade_and_the_panel_are_drawn() {
        let mut app = app();
        app.insert_resource(Theme::default());
        app.update(); // Startup: the layers
        send(&mut app, Presentation::Title { id: 1, text: "Stardate 1".into(), subtitle: false, seconds: None });
        send(&mut app, Presentation::Fade { out: true, seconds: Fixed::ZERO, rgb: [0, 0, 0] });
        let texts = |app: &mut App| app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect::<Vec<_>>();
        assert_eq!(texts(&mut app), ["Stardate 1"]);
        let alpha = app.world_mut().query_filtered::<&BackgroundColor, With<FadeOverlay>>().single(app.world()).unwrap().0.alpha();
        assert_eq!(alpha, 1.0);
        let obj = [Objective { id: 1, title: "Find".into(), description: String::new(), state: ObjectiveState::Active }];
        app.world_mut().resource_mut::<ObjectivesView>().fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.".into(), notes: String::new() }));
        app.world_mut().resource_mut::<ObjectivesView>().visible = true;
        app.update();
        let t = texts(&mut app);
        assert!(["Mission 1", "BRIEFING SUMMARY:", "Go.", "OBJECTIVES:", "* Find"].iter().all(|w| t.iter().any(|x| x == w)), "{t:?}");
        send(&mut app, Presentation::RemoveTitle { id: 1 });
        assert!(!texts(&mut app).contains(&"Stardate 1".to_string()));
        app.world_mut().resource_mut::<ObjectivesView>().visible = false;
        app.update();
        assert!(app.world_mut().query::<&PanelRoot>().iter(app.world()).next().is_none());
    }

    fn a1_title(app: &mut App) {
        send(app, Presentation::Title { id: 1, text: "'TITLE TEXT'".into(), subtitle: false, seconds: None });
        send(app, Presentation::Call { name: "A1.ShowTitle".into(), args: vec![Arg::Int(1), Arg::Int(0), Arg::Int(0), Arg::Int(200), Arg::Int(70), Arg::Bool(true)] });
    }

    /// An A1 `ShowTitle(0, 0, 200, 70, text, true)`: blue, top-left, placed in
    /// fractions of the window's height (so a 21:9 window has the same margins in proportion to its
    /// height, no 4:3 box and no bars), fading in over a second.
    #[test]
    fn an_a1_title_is_blue_top_left_anchored_to_the_height_and_fades_in() {
        let mut app = app();
        app.insert_resource(Theme::default());
        app.update();
        frozen(&mut app);
        a1_title(&mut app);
        let at = a1_title_at([0.0, 0.0, 200.0, 70.0], "'TITLE TEXT'");
        // Measured by the default font: 62 units wide, 10 high, centred in 200 x 70.
        assert_eq!((at.x, at.y), (68.5, 29.5));
        let node = |app: &mut App| {
            let (n, c) = app.world_mut().query_filtered::<(&Node, &Children), Without<TitleLayer>>().iter(app.world()).find(|(n, _)| matches!(n.left, Val::Vh(_))).map(|(n, c)| (n.clone(), c.to_vec())).expect("the title node");
            (n, c)
        };
        let (n, kids) = node(&mut app);
        // Units of the window's height, never of its width: the same on any aspect ratio.
        assert_eq!((n.left, n.top), (Val::Vh(at.x / 480.0 * 100.0), Val::Vh(at.y / 480.0 * 100.0)));
        assert!(n.max_width == Val::Auto, "no width box that would depend on the aspect");
        let colour = |app: &App, e: Entity| app.world().get::<SpriteText>(e).map(|t| t.color);
        let first = colour(&app, kids[0]);
        assert!(first.is_some_and(|c| c.to_srgba().blue < 0.1), "starts dark (fading in): {first:?}");
        app.world_mut().resource_mut::<Titles>().tick(2.0);
        app.update();
        let (_, kids) = node(&mut app);
        let c = colour(&app, kids[0]).unwrap().to_srgba();
        assert_eq!((c.red, c.green, c.blue), (0.0, 0.5, 1.0));
        assert!(app.world_mut().query::<&Node>().iter(app.world()).all(|n| !matches!((n.left, n.right), (Val::Vw(_), Val::Vw(_)))), "no bars");
    }

    fn title_colours(app: &mut App) -> Vec<Srgba> {
        app.update();
        app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.color.to_srgba()).collect()
    }

    /// `RemoveTitle(id, true)` takes the title down over a second, from the level it has, then it
    /// is gone; `RemoveTitle(id, false)` takes it down at once (read from the executable, static).
    #[test]
    fn an_a1_title_removed_with_the_flag_fades_out_over_a_second() {
        let mut app = app();
        app.insert_resource(Theme::default());
        app.update();
        frozen(&mut app);
        a1_title(&mut app);
        app.world_mut().resource_mut::<Titles>().tick(3.0);
        assert_eq!(title_colours(&mut app).first().map(|c| (c.red, c.green, c.blue)), Some((0.0, 0.5, 1.0)), "held at full level");
        send(&mut app, Presentation::Call { name: "A1.RemoveTitleFade".into(), args: vec![Arg::Int(1)] });
        assert_eq!(app.world().resource::<Titles>().items.len(), 1, "still there");
        app.world_mut().resource_mut::<Titles>().tick(0.5);
        let c = title_colours(&mut app)[0];
        assert!((c.blue - 0.5).abs() < 1e-6 && (c.green - 0.25).abs() < 1e-6, "half way down: {c:?}");
        app.world_mut().resource_mut::<Titles>().tick(0.6);
        app.update();
        assert!(app.world().resource::<Titles>().items.is_empty(), "gone after the second");
        assert!(title_colours(&mut app).is_empty());
        // A fade out begun while still fading in goes down from the level reached.
        a1_title(&mut app);
        app.world_mut().resource_mut::<Titles>().tick(0.5);
        send(&mut app, Presentation::Call { name: "A1.RemoveTitleFade".into(), args: vec![Arg::Int(1)] });
        app.world_mut().resource_mut::<Titles>().tick(0.4);
        assert!((app.world().resource::<Titles>().items[0].level() - 0.1).abs() < 1e-6);
        app.world_mut().resource_mut::<Titles>().tick(0.2);
        assert!(app.world().resource::<Titles>().items.is_empty());
        // The plain form removes at once.
        a1_title(&mut app);
        send(&mut app, Presentation::RemoveTitle { id: 1 });
        assert!(app.world().resource::<Titles>().items.is_empty());
        assert_eq!(app.world().resource::<Unhandled>().list(), Vec::<(&str, u32)>::new());
    }

    /// A1 subtitles (`ShowSubtitle(0, 380, 640, 40, ..)`) are white and centred in their rectangle
    /// on both axes by the default font's measure, like titles (read from the executable, static);
    /// a false flag shows them at full level at once.
    #[test]
    fn an_a1_subtitle_is_white_and_centred_in_its_rectangle() {
        let mut app = app();
        app.insert_resource(Theme::default());
        app.update();
        frozen(&mut app);
        send(&mut app, Presentation::Title { id: 4, text: "Hi".into(), subtitle: true, seconds: None });
        send(&mut app, Presentation::Call { name: "A1.ShowSubtitle".into(), args: vec![Arg::Int(4), Arg::Int(0), Arg::Int(380), Arg::Int(640), Arg::Int(40), Arg::Bool(false)] });
        let at = a1_title_at([0.0, 380.0, 640.0, 40.0], "Hi");
        // Two 6-unit letters: text starts at (639 - 12) / 2 and its 10 units centre on y 399.5.
        assert_eq!((at.x, at.y + 5.0), (313.5, 399.5));
        let (n, _) = app.world_mut().query_filtered::<(&Node, &Children), Without<TitleLayer>>().iter(app.world()).find(|(n, _)| matches!(n.left, Val::Vh(_))).map(|(n, c)| (n.clone(), c.to_vec())).expect("the subtitle node");
        assert_eq!((n.left, n.top), (Val::Vh(at.x / 480.0 * 100.0), Val::Vh(at.y / 480.0 * 100.0)));
        let c = title_colours(&mut app)[0];
        assert_eq!((c.red, c.green, c.blue), (1.0, 1.0, 1.0), "white, full level at once");
    }

    #[test]
    fn a_mission_message_ends_when_its_clip_has_played_and_not_before() {
        use crate::shared::sound::{ReportsSoundLengths, SoundStarted};
        let mut app = app();
        frozen(&mut app);
        app.init_resource::<ReportsSoundLengths>().add_message::<SoundStarted>();
        send(&mut app, Presentation::Sound { id: 7, name: "log.wav".into(), at: None });
        assert!(replies(&mut app).is_empty(), "not done when it starts");
        app.world_mut().write_message(SoundStarted { name: "log.wav".into(), bus: Bus::Ui, seconds: Some(0.0), script_id: Some(7) });
        app.update();
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 7 }], "a clip of no length is over at once");
        // A one-second clip: not done after 0.9 s of playing, done after 1.1 s.
        send(&mut app, Presentation::Sound { id: 8, name: "log.wav".into(), at: None });
        app.world_mut().write_message(SoundStarted { name: "log.wav".into(), bus: Bus::Ui, seconds: Some(1.0), script_id: Some(8) });
        app.update();
        step(&mut app, 0.9);
        assert!(replies(&mut app).is_empty() && app.world().resource::<ScriptSounds>().playing() == [8], "still playing at 0.9 s");
        step(&mut app, 0.2);
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 8 }], "done at 1.1 s");
        send(&mut app, Presentation::Sound { id: 9, name: "log.wav".into(), at: None });
        app.world_mut().write_message(SoundStarted { name: "log.wav".into(), bus: Bus::Ui, seconds: Some(3600.0), script_id: Some(9) });
        app.update();
        assert!(replies(&mut app).is_empty() && app.world().resource::<ScriptSounds>().playing() == [9], "a long clip is still playing");
        send(&mut app, Presentation::StopSound { id: 9 });
        assert!(app.world().resource::<ScriptSounds>().playing().is_empty(), "stopped by the script");
    }

    #[test]
    fn without_an_audio_layer_a_message_ends_at_once() {
        let mut app = app();
        send(&mut app, Presentation::Sound { id: 3, name: "x.wav".into(), at: None });
        assert_eq!(replies(&mut app), [ScriptReply::SoundDone { id: 3 }]);
    }

    #[test]
    fn an_objectives_heading_in_the_briefing_text_is_not_drawn_twice() {
        assert!(text_ends_with_heading("TITLE TEXT\n\nOBJECTIVES:\n", "OBJECTIVES:"));
        assert!(text_ends_with_heading("Go.\nobjectives", "OBJECTIVES:"));
        assert!(!text_ends_with_heading("Go.", "OBJECTIVES:"));
        assert!(!text_ends_with_heading("OBJECTIVES:\nGo.", "OBJECTIVES:"));
        assert!(!text_ends_with_heading("", "OBJECTIVES:"));

        let mut app = app();
        app.insert_resource(Theme::default());
        app.update();
        let texts = |app: &mut App| app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect::<Vec<_>>();
        let obj = [Objective { id: 1, title: "Find".into(), description: String::new(), state: ObjectiveState::Active }];
        // An A1-shaped briefing: the text ends with the heading, then the goals follow.
        app.world_mut().resource_mut::<ObjectivesView>().fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.\n\nOBJECTIVES:".into(), notes: String::new() }));
        app.world_mut().resource_mut::<ObjectivesView>().visible = true;
        app.update();
        let t = texts(&mut app);
        assert_eq!(t.iter().filter(|x| x.contains("OBJECTIVES:")).count(), 1, "{t:?}");
        assert!(t.iter().any(|x| x == "* Find"));
        // An A2-shaped briefing (no heading in the text): the panel draws it.
        app.world_mut().resource_mut::<ObjectivesView>().fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.".into(), notes: String::new() }));
        app.update();
        let t = texts(&mut app);
        assert_eq!(t.iter().filter(|x| x.contains("OBJECTIVES:")).count(), 1, "{t:?}");
    }

    #[test]
    fn the_briefing_heading_is_drawn_only_when_the_game_has_a_string_for_it() {
        let a2 = crate::shared::i18n::Strings::from_game("en", "\"GUI_OD_BRIEFING_SUMMARY\", \"SUMMARY:\",\n\"GUI_OD_OBJECTIVES\", \"GOALS:\"");
        let a1 = crate::shared::i18n::Strings::from_game("en", "\"GUI_POP_OBJ_BUTTON\", \"Close\"");
        assert_eq!(heading_text(Some(&a2), "GUI_OD_BRIEFING_SUMMARY", "X"), Some("SUMMARY:".into()));
        assert_eq!(heading_text(Some(&a1), "GUI_OD_BRIEFING_SUMMARY", "X"), None);
        assert_eq!(heading_text(None, "GUI_OD_BRIEFING_SUMMARY", "X"), Some("X".into()));
        assert_eq!(heading_text(Some(&crate::shared::i18n::Strings::default()), "GUI_OD_BRIEFING_SUMMARY", "BRIEFING SUMMARY:"), Some("BRIEFING SUMMARY:".into()), "an empty table is no table");
        let texts = |app: &mut App| app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect::<Vec<_>>();
        let obj = [Objective { id: 1, title: "Find".into(), description: String::new(), state: ObjectiveState::Active }];
        for (strings, summary) in [(a2, true), (a1, false), (crate::shared::i18n::Strings::default(), false)] {
            let strings_is_empty = !strings.has_game_table();
            let mut app = app();
            app.insert_resource(Theme::default());
            app.insert_resource(strings);
            app.update();
            app.world_mut().resource_mut::<ObjectivesView>().fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "M".into(), text: "Go.".into(), notes: String::new() }));
            app.world_mut().resource_mut::<ObjectivesView>().visible = true;
            app.update();
            let t = texts(&mut app);
            assert!(t.iter().any(|x| x == "Go."), "{t:?}");
            assert_eq!(t.iter().any(|x| x == "SUMMARY:"), summary, "{t:?}");
            // An empty table is no table: the English fallback heading shows.
            assert_eq!(t.iter().any(|x| x == "BRIEFING SUMMARY:"), strings_is_empty, "{t:?}");
        }
    }

    #[test]
    fn objectives_fill_from_the_runtime_types() {
        let mut v = ObjectivesView::default();
        let o = |id, state| Objective { id, title: format!("t{id}"), description: "d".into(), state };
        v.fill(&[o(1, ObjectiveState::Active), o(2, ObjectiveState::Complete)], Some(&ObjectiveBriefing { file: "f".into(), title: "Mission".into(), text: "Go.".into(), notes: String::new() }));
        assert_eq!((v.title.as_str(), v.items.len(), v.items[1].state), ("Mission", 2, ObjectiveState::Complete));
    }

    #[test]
    fn the_four_bridge_calls_are_typed_and_tracked_and_other_calls_are_not_taken() {
        let mut app = app();
        let call = |name: &str, args: Vec<Arg>| SimMsg(SimEvent::Present(Presentation::Call { name: name.into(), args }));
        for m in [
            call("A1.PreLoadBridgeScene", vec![Arg::Int(2)]),
            call("A1.SetBridgeSceneRace", vec![Arg::Int(3), Arg::Text("romulan".into())]),
            call("A1.ShowBridgeScene", vec![Arg::Bool(true)]),
            call("A1.ShowBridgeOnScreen", vec![Arg::Bool(true)]),
            call("A1.ShowBridgeOnScreen", vec![Arg::Bool(false)]),
        ] {
            app.world_mut().write_message(m);
        }
        step(&mut app, 0.0);
        let state = app.world().resource::<BridgeState>().clone();
        assert_eq!(state, BridgeState { preloaded: Some(2), race: Some(3), shown: true, on_screen: false, layer_restart: 2 });
        assert!(app.world().resource::<Unhandled>().list().is_empty(), "typed, so no longer listed as not shown");
        // A call that is not one of the four, or with the wrong argument kind, is still listed.
        app.world_mut().write_message(call("A1.ShowBridgeScene", vec![Arg::Int(1)]));
        step(&mut app, 0.0);
        assert_eq!(app.world().resource::<Unhandled>().count("A1.ShowBridgeScene"), 1);
        assert_eq!(BridgeScene::from_call("A1.Nothing", &[Arg::Bool(true)]), None);
    }

    #[test]
    fn the_objectives_panel_takes_its_rectangles_colours_and_button_from_the_cfg() {
        let stock = ObjectivesLayout::from_cfg(None);
        assert_eq!((stock.panel, stock.ok, stock.ok_text.as_str()), ([192.0, 80.0, 1280.0, 1024.0], [952.0, 948.0, 252.0, 60.0], "GUI_POP_OBJ_BUTTON"));
        let text = "screenWidth = 800\nscreenHeight = 600\nobjectivesPanelArea = 10 20 700 500\nobjectivesTitleInformationArea = 5 6 300 20\nobjectivesHeaderInformationArea = 0 0 0 0\nobjectivesTitleColor = 1 0 0\nobjectivesOkayButtonArea = 400 450 120 30\nobjectivesOkayButtonImage = \"ok_spr\"\nobjectivesOkayButtonText = \"MY_OK\"\n";
        let (cfg, warnings) = sta_content::GuiCfg::parse("obj.cfg", text);
        assert!(warnings.is_empty(), "{warnings:?}");
        let l = ObjectivesLayout::from_cfg(Some(&cfg.layout_auto()));
        assert_eq!(l.canvas, (800.0, 600.0));
        assert_eq!((l.panel, l.title, l.ok), ([10.0, 20.0, 700.0, 500.0], [5.0, 6.0, 300.0, 20.0], [400.0, 450.0, 120.0, 30.0]));
        assert_eq!(l.header, stock.header, "a zero rectangle keeps the stock place");
        assert_eq!(l.title_colour, Some(Color::srgba(1.0, 0.0, 0.0, 1.0)));
        assert_eq!((l.ok_image.as_deref(), l.ok_text.as_str()), (Some("ok_spr"), "MY_OK"));
        assert_eq!((stock.ok_border, l.ok_border), (None, None));
        let (cfg, _) = sta_content::GuiCfg::parse("o.cfg", &format!("{text}objectivesOkayBorderImage = \"ok_frame\"\n"));
        assert_eq!(ObjectivesLayout::from_cfg(Some(&cfg.layout_auto())).ok_border.as_deref(), Some("ok_frame"));
        assert_eq!(l.text_colour, None, "an absent colour keeps the theme's");
    }

    /// A typed title takes the title role of the stock font rule; a subtitle's role is not established.
    #[test]
    fn typed_titles_are_marked_for_the_title_role_and_subtitles_for_the_default_one() {
        let mut app = app();
        app.insert_resource(Theme::default());
        frozen(&mut app);
        send(&mut app, Presentation::Title { id: 1, text: "Hello".into(), subtitle: false, seconds: None });
        send(&mut app, Presentation::Title { id: 2, text: "Sub".into(), subtitle: true, seconds: None });
        app.update();
        let marks: Vec<(String, Option<StockRole>)> = app.world_mut().query::<(&SpriteText, &StockRoleMark)>().iter(app.world()).map(|(t, m)| (t.text.clone(), m.role)).collect();
        assert!(marks.contains(&("Hello".to_owned(), Some(crate::render::stock_font::StockRole::MissionTitle))), "{marks:?}");
        assert!(marks.contains(&("Sub".to_owned(), Some(crate::render::stock_font::StockRole::Default))), "{marks:?}");
    }

    /// The lines of a wrapped centred title are centred each; a placed title's stay on its left edge.
    #[test]
    fn a_centred_titles_lines_are_centred() {
        use crate::render::sprite_font::Align;
        for (centred, want) in [(true, Align::Center), (false, Align::Left)] {
            let mut app = app();
            app.insert_resource(Theme::default());
            frozen(&mut app);
            let place = Place { canvas: A2_CANVAS, at: Vec2::new(100.0, 100.0) };
            app.world_mut().resource_mut::<Titles>().add(TitleItem { id: 1, text: "Hello".into(), subtitle: false, place, left: None, a1_rect: None, centred, script_fade: false, age: 0.0, out: None });
            app.update();
            let style = app.world_mut().query_filtered::<&SpriteTextStyle, With<StockRoleMark>>().single(app.world()).unwrap();
            assert!(style.align == want && style.wrap_parent, "centred {centred}: {style:?}");
        }
    }

    mod stock_panel {
        use super::*;
        use crate::ui::hud::HudConfig;
        use crate::ui::objectives_panel::fixtures::{CFG, CFG_OVERSIZE, CFG_SINGLE, art_install, gui, mount};
        use crate::shared::ui_profile::UiProfile;

        fn stock_app(cfg: &str, aspect: f32, profile: UiProfile, install: Option<sta_vfs::Vfs>) -> App {
            let mut app = app();
            app.insert_resource(Theme::default())
                .insert_resource(profile)
                .insert_resource(HudConfig { gui: Some(gui(cfg)), aspect, ..default() })
                .init_resource::<Assets<Image>>();
            if let Some(vfs) = install {
                app.insert_resource(crate::shared::mounted::Mounted(vfs));
            }
            app.update();
            app
        }

        fn open(app: &mut App, notes: &str) {
            let obj = [
                Objective { id: 1, title: "Find".into(), description: String::new(), state: ObjectiveState::Active },
                Objective { id: 2, title: "Hold".into(), description: String::new(), state: ObjectiveState::Complete },
            ];
            let mut v = app.world_mut().resource_mut::<ObjectivesView>();
            v.fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.".into(), notes: notes.into() }));
            v.visible = true;
            app.update();
        }

        fn texts(app: &mut App) -> Vec<String> {
            app.world_mut().query::<&SpriteText>().iter(app.world()).map(|t| t.text.clone()).collect()
        }

        fn pieces(app: &mut App) -> usize {
            app.world_mut().query::<&ImageNode>().iter(app.world()).count()
        }

        fn root(app: &mut App) -> (Node, bool) {
            let (n, bg) = app.world_mut().query_filtered::<(&Node, Option<&BackgroundColor>), With<PanelFrame>>().single(app.world()).map(|(n, b)| (n.clone(), b.is_some_and(|b| b.0.alpha() > 0.0))).unwrap();
            (n, bg)
        }

        fn pct(v: Val) -> f32 {
            let Val::Percent(p) = v else { panic!("{v:?}") };
            p
        }

        #[test]
        fn a_stock_profile_draws_the_cfg_pieces_and_no_backdrop_of_its_own() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            open(&mut app, "HINT: hold.");
            assert_eq!(pieces(&mut app), 2, "one picture per cfg piece");
            let (n, backdrop) = root(&mut app);
            assert!(!backdrop, "the art is the panel");
            // The panel area of the cfg (100 50 400 300 on 800 x 600), as fractions of a 4:3 window.
            assert!((pct(n.left) - 12.5).abs() < 0.1 && (pct(n.top) - 50.0 / 6.0).abs() < 0.1 && (pct(n.width) - 50.0).abs() < 0.1, "{n:?}");
            let t = texts(&mut app);
            for want in ["Mission 1", "BRIEFING SUMMARY:", "Go.", "OBJECTIVES:", "[  ]", "[X]", "Find", "Hold", "HINT: hold."] {
                assert!(t.iter().any(|x| x == want), "{want}: {t:?}");
            }
            assert!(!t.iter().any(|x| x.starts_with("* ")), "the stock panel marks its lines: {t:?}");
        }

        /// The stock panel's title and headers are the title role, placed in their cfg rectangles (title centred,
        /// headers top left); the body and the list lines are the default role and flow from the top left.
        #[test]
        fn the_stock_panel_marks_its_texts_by_role() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            open(&mut app, "");
            let marks: Vec<(String, StockRoleMark)> = app.world_mut().query::<(&SpriteText, &StockRoleMark)>().iter(app.world()).map(|(t, m)| (t.text.clone(), *m)).collect();
            let mark = |text: &str| marks.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text}: {marks:?}")).1;
            assert_eq!(mark("Mission 1"), crate::render::sprite_font::StockRoleMark::placed(crate::render::stock_font::StockRole::Title, crate::render::stock_font::HAlign::Centre, crate::render::stock_font::VAlign::Centre, [20.0, 10.0, 360.0, 40.0], (800.0, 600.0)));
            assert_eq!(mark("BRIEFING SUMMARY:"), crate::render::sprite_font::StockRoleMark::placed(crate::render::stock_font::StockRole::Title, crate::render::stock_font::HAlign::Left, crate::render::stock_font::VAlign::Top, [20.0, 60.0, 360.0, 30.0], (800.0, 600.0)));
            assert_eq!(mark("OBJECTIVES:"), crate::render::sprite_font::StockRoleMark::placed(crate::render::stock_font::StockRole::Title, crate::render::stock_font::HAlign::Left, crate::render::stock_font::VAlign::Top, [20.0, 200.0, 360.0, 30.0], (800.0, 600.0)));
            for body in ["Go.", "Find", "Hold"] {
                assert_eq!(mark(body), crate::render::sprite_font::StockRoleMark::new(crate::render::stock_font::StockRole::Default), "{body}");
            }
        }

        #[test]
        fn on_a_wide_window_the_panel_keeps_its_aspect_and_is_centred_with_the_sheet() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 16.0 / 9.0, UiProfile::Armada2, Some(vfs));
            open(&mut app, "");
            let (n, _) = root(&mut app);
            // Physical shape: width fraction of a 16:9 window over its height fraction is the panel's 4:3.
            let shape = (pct(n.width) * 16.0) / (pct(n.height) * 9.0);
            assert!((shape - 400.0 / 300.0).abs() < 1e-2, "{shape}");
            // The group (a 4:3 sheet at 16:9) is centred: the panel's left edge is the margin plus 1/8 of the group.
            let margin = (1.0 - 0.75) / 2.0;
            assert!((pct(n.left) / 100.0 - (margin + 0.125 * 0.75)).abs() < 1e-2, "{n:?}");
            // A player who chose the stretched layout gets the sheet over the whole window.
            app.world_mut().resource_mut::<HudConfig>().fit = crate::shared::settings::HudFit::Stretched;
            app.update();
            let (n, _) = root(&mut app);
            assert!((pct(n.width) - 50.0).abs() < 0.1, "{n:?}");
        }

        #[test]
        fn without_art_or_in_the_sta64_profile_the_panel_keeps_its_own_look() {
            let (vfs, _t) = art_install();
            // STA64's own profile never reads the art.
            let mut own = stock_app(CFG, 4.0 / 3.0, UiProfile::Lcars, Some(vfs));
            open(&mut own, "");
            assert_eq!(pieces(&mut own), 0);
            assert!(root(&mut own).1, "the dark backdrop");
            assert!(texts(&mut own).iter().any(|x| x == "* Find"), "its own line marks");
            // A stock profile whose cfg pieces cannot be had: the same panel, the reason logged once.
            let (vfs, _t2) = art_install();
            let mut no_art = stock_app(&CFG.replace("objectives_panel", "no_such_panel"), 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            open(&mut no_art, "");
            assert_eq!(pieces(&mut no_art), 0);
            assert!(root(&mut no_art).1);
            let (empty, _t3) = mount(&[]);
            let mut no_sprites = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(empty));
            open(&mut no_sprites, "");
            assert_eq!((pieces(&mut no_sprites), root(&mut no_sprites).1), (0, true));
            // No install mounted at all: also the own panel, and the art takes over once it is there.
            let mut none = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, None);
            open(&mut none, "");
            assert_eq!(pieces(&mut none), 0);
            let (vfs, _t4) = art_install();
            none.insert_resource(crate::shared::mounted::Mounted(vfs));
            none.update();
            assert_eq!(pieces(&mut none), 2);
        }

        #[test]
        fn a_cfg_with_one_text_area_sets_the_file_in_order_inside_the_black_area() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG_SINGLE, 4.0 / 3.0, UiProfile::Armada1, Some(vfs));
            open(&mut app, "HINT: hold.");
            assert_eq!(pieces(&mut app), 2);
            let mut t = texts(&mut app);
            t.sort();
            let mut want = ["Mission 1", "Go.", "OBJECTIVES:", "* Find", "* Hold", "HINT: hold.", "OK"].map(String::from).to_vec();
            want.sort();
            assert_eq!(t, want, "one block and the OK label");
            let blacks = app.world_mut().query::<&BackgroundColor>().iter(app.world()).filter(|b| b.0 == Color::BLACK).count();
            assert_eq!(blacks, 1, "the cfg's black area");
            let orange = app.world_mut().query::<&SpriteText>().iter(app.world()).all(|t| t.text == "OK" || t.text.starts_with('*') || t.color == Color::srgb(1.0, 0.5, 0.0) || t.color == Theme::default().good);
            assert!(orange, "the cfg's text colour");
        }

        #[test]
        fn a_remount_with_no_panel_open_reloads_the_art_when_the_panel_next_opens() {
            use crate::ui::objectives_panel::{ObjectivesArt, fixtures::{SPR, mount as mount_files}};
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            app.add_systems(Update, (|mut art: ResMut<crate::ui::objectives_panel::ObjectivesArt>| *art = default()).run_if(resource_exists_and_changed::<crate::shared::mounted::Mounted>));
            let alpha = |app: &mut App| {
                let h = app.world_mut().query::<&ImageNode>().iter(app.world()).next().map(|n| n.image.clone()).expect("a piece");
                app.world().resource::<Assets<Image>>().get(&h).unwrap().data.as_ref().unwrap()[3]
            };
            open(&mut app, "");
            assert_eq!(alpha(&mut app), 128);
            assert!(app.world().resource::<ObjectivesArt>().is_loaded());
            // Closed: the textures are let go.
            app.world_mut().resource_mut::<ObjectivesView>().visible = false;
            app.update();
            assert!(!app.world().resource::<ObjectivesArt>().is_loaded(), "released with the panel");
            // A mod that replaces only the texture: another mount, no panel open.
            let mut tga = crate::ui::objectives_panel::fixtures::tga();
            tga[21] = 200;
            let (other, _t2) = mount_files(&[("sprites/gui_global.spr", SPR.to_vec()), ("textures/rgb/tile.tga", tga)]);
            app.insert_resource(crate::shared::mounted::Mounted(other));
            app.update();
            app.world_mut().resource_mut::<ObjectivesView>().visible = true;
            app.update();
            assert_eq!(alpha(&mut app), 200, "the new mount's art, not the old one");
        }

        #[test]
        fn armada_i_text_is_clipped_and_cannot_reach_the_ok_button() {
            for (cfg, profile) in [(CFG, UiProfile::Armada1), (CFG_SINGLE, UiProfile::Armada1)] {
                let (vfs, _t) = art_install();
                let mut app = stock_app(cfg, 4.0 / 3.0, profile, Some(vfs));
                let goals: Vec<Objective> = (1..=60).map(|i| Objective { id: i, title: format!("A goal that is long enough to wrap onto a second line of the panel, number {i}"), description: String::new(), state: ObjectiveState::Active }).collect();
                let mut v = app.world_mut().resource_mut::<ObjectivesView>();
                v.fill(&goals, Some(&ObjectiveBriefing { file: "f".into(), title: "T".into(), text: "Paragraph.\n\n".repeat(60), notes: "HINT. ".repeat(80) }));
                v.visible = true;
                app.update();
                // The OK button's top, as a fraction of the panel (250 or 260 of 300).
                let ok_top = 260.0 / 300.0 * 100.0;
                let clips: Vec<(f32, f32)> = app.world_mut().query::<&Node>().iter(app.world()).filter(|n| n.overflow.y == bevy::ui::OverflowAxis::Clip).filter_map(|n| match (n.top, n.height) { (Val::Percent(t), Val::Percent(h)) => Some((t, h)), _ => None }).collect();
                assert!(!clips.is_empty(), "{cfg}: text blocks are clipped");
                for (top, h) in clips {
                    assert!(top + h <= ok_top + 1e-3, "{profile:?}: a text block ends at {} past the button at {ok_top}", top + h);
                }
            }
        }

        /// The Armada II family wraps long text and lets it run on: nothing is clipped.
        #[test]
        fn armada_ii_text_longer_than_its_rectangle_is_not_clipped() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            open(&mut app, "HINT: hold.");
            let clips = app.world_mut().query::<&Node>().iter(app.world()).filter(|n| n.overflow != Overflow::visible()).count();
            assert_eq!(clips, 0);
            assert_eq!(grid_list(&mut app).height, Val::Auto, "the list is as high as its lines");
        }

        /// The layer covers the window, so no click reaches the game behind it, and holds the art's pieces itself:
        /// under a smaller parent the pixel rounding would let translucent neighbours overlap in a dark line.
        #[test]
        fn the_layer_covers_the_window_and_holds_the_pieces() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            open(&mut app, "");
            let (layer, node, pickable) = app.world_mut().query_filtered::<(Entity, &Node, Option<&Pickable>), With<PanelRoot>>().single(app.world()).map(|(e, n, p)| (e, n.clone(), p.copied())).unwrap();
            assert_eq!((node.width, node.height), (Val::Percent(100.0), Val::Percent(100.0)));
            assert!(pickable.is_none_or(|p| p.should_block_lower), "it takes the pointer");
            assert!(app.world_mut().query_filtered::<&ChildOf, With<ImageNode>>().iter(app.world()).all(|p| p.parent() == layer));
        }

        /// The okay button of the Armada II family takes the engine's own pictures where the cfg names none.
        #[test]
        fn the_ok_button_has_the_engines_face_and_border_when_the_cfg_names_none() {
            use crate::render::gui_sprites::{GuiButton, GuiImage};
            for (profile, engine) in [(UiProfile::Armada2, true), (UiProfile::FleetOps, true), (UiProfile::Armada1, false), (UiProfile::Lcars, false)] {
                let (vfs, _t) = art_install();
                let mut app = stock_app(CFG, 4.0 / 3.0, profile, Some(vfs));
                open(&mut app, "");
                let face = app.world_mut().query_filtered::<Option<&GuiButton>, With<OkButton>>().single(app.world()).unwrap().map(|b| b.names.clone());
                let border: Vec<Vec<String>> = app.world_mut().query_filtered::<&GuiImage, With<crate::ui::hud::button_border::ButtonBorder>>().iter(app.world()).map(|i| i.names.clone()).collect();
                let want = engine.then(|| (vec![crate::ui::pause_box::PAUSE_BUTTON.to_owned()], vec![crate::ui::pause_box::PAUSE_BORDER.to_owned()]));
                assert_eq!(face, want.clone().map(|w| w.0), "{profile:?}");
                assert_eq!(border, want.map(|w| vec![w.1]).unwrap_or_default(), "{profile:?}");
            }
        }

        #[test]
        fn the_ok_label_is_the_default_role_centred_in_its_button() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            open(&mut app, "");
            let mark = app.world_mut().query::<(&SpriteText, &StockRoleMark)>().iter(app.world()).find(|(t, _)| t.text == "OK").map(|(_, m)| *m);
            assert_eq!(mark, Some(StockRoleMark::placed(StockRole::Default, HAlign::Centre, VAlign::Centre, [250.0, 260.0, 120.0, 30.0], (800.0, 600.0))));
        }

        #[test]
        fn the_panel_opens_and_closes_with_its_content_and_carries_a_message() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            assert!(app.world_mut().query::<&PanelRoot>().iter(app.world()).next().is_none(), "closed");
            open(&mut app, "");
            assert_eq!(pieces(&mut app), 2);
            app.world_mut().resource_mut::<ObjectivesView>().visible = false;
            app.update();
            assert_eq!(pieces(&mut app), 0, "closed: the pictures go with it");
            app.world_mut().write_message(MessageBox { id: 2, title: "Orders".into(), text: "Hold.".into() });
            app.update();
            let t = texts(&mut app);
            assert_eq!(pieces(&mut app), 2, "a message box is the same panel");
            assert!(t.iter().any(|x| x == "Orders") && t.iter().any(|x| x == "Hold.") && !t.iter().any(|x| x == "BRIEFING SUMMARY:"), "{t:?}");
        }

        fn root_frac(app: &mut App) -> [f32; 4] {
            let (n, _) = root(app);
            [pct(n.left), pct(n.top), pct(n.width), pct(n.height)]
        }

        fn close(a: [f32; 4], b: [f32; 4]) -> bool {
            a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.05)
        }

        /// Pieces past the panel area are drawn at the panel's corner plus their own rectangles; the group is what is
        /// drawn (pieces and text rectangles wider than the panel area), moved in from the canvas's edge.
        #[test]
        fn pieces_past_the_panel_area_are_drawn_and_the_whole_group_is_on_the_canvas() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG_OVERSIZE, 4.0 / 3.0, UiProfile::FleetOps, Some(vfs));
            open(&mut app, "");
            assert_eq!(pieces(&mut app), 2, "the art is read");
            // Drawn: x 0..750 (the second piece), y 0..300; the corner (100, 50) moves to 50 on the 800-wide canvas.
            let f = root_frac(&mut app);
            assert!(close(f, [6.25, 50.0 / 6.0, 93.75, 50.0]), "{f:?}");
            let clips = app.world_mut().query::<&Node>().iter(app.world()).filter(|n| n.overflow != Overflow::visible()).count();
            assert_eq!(clips, 0, "nothing is cut");
            // The second piece starts at 50 + 350 of the canvas's 800 units; the pieces are the layer's own children.
            let lefts: Vec<f32> = app.world_mut().query_filtered::<&Node, With<ImageNode>>().iter(app.world()).map(|n| pct(n.left)).collect();
            assert!(lefts.iter().any(|l| (l - 50.0).abs() < 0.05), "{lefts:?}");
            // Each picture fills its piece's rectangle (the sprite's 1 x 1 texel crop on a 400 x 300 piece).
            let modes: Vec<bool> = app.world_mut().query::<&ImageNode>().iter(app.world()).map(|i| matches!(i.image_mode, bevy::ui::widget::NodeImageMode::Stretch)).collect();
            assert_eq!(modes, [true, true], "stretched, not kept at the sprite's shape");
        }

        /// Without the art, the plain box is the pieces' extent on the canvas, not the panel area.
        #[test]
        fn the_fallback_box_is_the_pieces_extent_on_the_canvas() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(&CFG_OVERSIZE.replace("objectives_panel", "no_such_panel"), 4.0 / 3.0, UiProfile::FleetOps, Some(vfs));
            open(&mut app, "");
            assert_eq!(pieces(&mut app), 0);
            let f = root_frac(&mut app);
            assert!(close(f, [6.25, 50.0 / 6.0, 93.75, 50.0]), "not the panel area's 500 units of height: {f:?}");
            assert!(root(&mut app).1, "the plain box");
        }

        fn grid_list(app: &mut App) -> Node {
            app.world_mut().query::<&Node>().iter(app.world()).find(|n| n.display == Display::Grid).cloned().expect("the list grid")
        }

        fn colour_of(app: &mut App, text: &str) -> Vec<Color> {
            app.world_mut().query::<&SpriteText>().iter(app.world()).filter(|t| t.text == text).map(|t| t.color).collect()
        }

        /// The list's mark column sits at a fixed offset from the panel's left edge and ends with the objectives
        /// heading; the text column follows the wider mark after a fixed gap; a completed objective's text takes the
        /// fixed colour while its mark stays white; a failed one shows as open.
        #[test]
        fn the_armada_ii_list_has_fixed_columns_fixed_colours_and_no_failed_state() {
            use crate::ui::objectives_panel::{LIST_COLOUR, LIST_COMPLETE_COLOUR};
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada2, Some(vfs));
            let obj = [
                Objective { id: 1, title: "Find".into(), description: String::new(), state: ObjectiveState::Active },
                Objective { id: 2, title: "Hold".into(), description: String::new(), state: ObjectiveState::Complete },
                Objective { id: 3, title: "Lose".into(), description: String::new(), state: ObjectiveState::Failed },
            ];
            let mut v = app.world_mut().resource_mut::<ObjectivesView>();
            v.fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.".into(), notes: "HINT: hold.".into() }));
            v.visible = true;
            app.update();
            // The panel of CFG is 400 units wide; the heading ends at 20 + 360.
            let g = grid_list(&mut app);
            // The offsets count on a canvas 1600 wide; this one is 800: 15 and 21 are 7.5 and 10.5.
            let width = 380.0 - 7.5;
            assert!((pct(g.left) - 7.5 / 400.0 * 100.0).abs() < 1e-3 && (pct(g.width) - width / 400.0 * 100.0).abs() < 1e-3, "{g:?}");
            assert!((pct(g.top) - 230.0 / 300.0 * 100.0).abs() < 1e-3, "below the heading: {g:?}");
            assert_eq!(g.grid_template_columns.len(), 3);
            assert_eq!(g.grid_template_columns[1], GridTrack::percent(3.0 / width * 100.0));
            assert_eq!(colour_of(&mut app, "Find"), [LIST_COLOUR]);
            assert_eq!(colour_of(&mut app, "Hold"), [LIST_COMPLETE_COLOUR]);
            assert_eq!(colour_of(&mut app, "Lose"), [LIST_COLOUR], "no failed state");
            assert_eq!(colour_of(&mut app, "HINT: hold."), [LIST_COLOUR]);
            assert_eq!(app.world_mut().query::<&ListNotes>().iter(app.world()).count(), 1);
            // One shown "[X]" (and the hidden measuring one), the open marks of the other two (and the hidden one).
            assert_eq!(colour_of(&mut app, "[X]"), [LIST_COLOUR; 2]);
            assert_eq!(colour_of(&mut app, "[  ]").len(), 3);
            // STA64's own panel keeps the theme's colours and its bullet lines.
            let (vfs, _t2) = art_install();
            let mut own = stock_app(CFG, 4.0 / 3.0, UiProfile::Lcars, Some(vfs));
            let mut v = own.world_mut().resource_mut::<ObjectivesView>();
            v.fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.".into(), notes: String::new() }));
            v.visible = true;
            own.update();
            assert_eq!(colour_of(&mut own, "* Hold"), [Theme::default().good]);
            assert_eq!(colour_of(&mut own, "* Lose"), [Theme::default().bad]);
        }

        #[test]
        fn armada_one_separate_layout_keeps_marks_apart_from_wrapping_text() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::Armada1, Some(vfs));
            open(&mut app, "");
            let drawn = texts(&mut app);
            for expected in ["Find", "Hold", crate::ui::objectives_panel::mark(false), crate::ui::objectives_panel::mark(true)] {
                assert!(drawn.iter().any(|line| line == expected), "{drawn:?}");
            }
        }

        #[test]
        fn redrawn_entries_keep_the_last_nonzero_logical_spacing_until_remeasured() {
            let mut app = App::new();
            app.add_systems(Update, space_list_entries);
            for (height, scale, expected) in [(0., 1., 0.), (32., 0.5, 16.), (0., 1., 16.), (0., 1., 16.), (24., 1., 24.)] {
                let probe = app.world_mut().spawn((ListLineProbe, ComputedNode { size: Vec2::new(30., height), inverse_scale_factor: scale, ..default() })).id();
                let entry = app.world_mut().spawn((Node::default(), ListEntry)).id();
                app.update();
                let margin = app.world().get::<Node>(entry).unwrap().margin.bottom;
                assert_eq!(margin, Val::Px(expected * crate::ui::objectives_panel::LIST_SPACING_LINES));
                app.world_mut().despawn(probe);
                app.world_mut().despawn(entry);
            }
        }

        #[test]
        fn list_entries_step_by_half_the_default_font_height() {
            let mut app = App::new();
            app.add_systems(Update, space_list_entries);
            app.world_mut().spawn((ListLineProbe, ComputedNode { size: Vec2::new(30.0, 20.0), inverse_scale_factor: 0.5, ..default() }));
            let entry = app.world_mut().spawn((Node::default(), ListEntry)).id();
            app.update();
            assert_eq!(app.world().get::<Node>(entry).unwrap().margin.bottom, Val::Px(20.0 * 0.5 * crate::ui::objectives_panel::LIST_SPACING_LINES));
            let notes = app.world_mut().spawn((Node::default(), ListNotes)).id();
            app.update();
            let node = app.world().get::<Node>(notes).unwrap();
            assert_eq!((node.margin.top, node.margin.bottom), (Val::Px(5.0), Val::ZERO), "the notes one more half line below the list");
        }

        /// Both headings show whenever the objectives do: with no briefing text, with no objectives, and after a text
        /// that ends with the heading itself.
        #[test]
        fn the_armada_ii_family_always_draws_both_headings() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG, 4.0 / 3.0, UiProfile::FleetOps, Some(vfs));
            let mut v = app.world_mut().resource_mut::<ObjectivesView>();
            v.fill(&[], Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: String::new(), notes: String::new() }));
            v.visible = true;
            app.update();
            let t = texts(&mut app);
            assert!(t.iter().any(|x| x == "BRIEFING SUMMARY:") && t.iter().any(|x| x == "OBJECTIVES:"), "{t:?}");
            let obj = [Objective { id: 1, title: "Find".into(), description: String::new(), state: ObjectiveState::Active }];
            app.world_mut().resource_mut::<ObjectivesView>().fill(&obj, Some(&ObjectiveBriefing { file: "f".into(), title: "Mission 1".into(), text: "Go.\n\nOBJECTIVES:".into(), notes: String::new() }));
            app.update();
            let t = texts(&mut app);
            assert_eq!(t.iter().filter(|x| x.as_str() == "OBJECTIVES:").count(), 1, "the heading, besides the text's own line: {t:?}");
            assert!(t.iter().any(|x| x.ends_with("OBJECTIVES:") && x.starts_with("Go.")), "{t:?}");
            // A message box is not the objectives display: no headings.
            app.world_mut().write_message(MessageBox { id: 2, title: "Orders".into(), text: String::new() });
            app.update();
            let t = texts(&mut app);
            assert!(!t.iter().any(|x| x == "BRIEFING SUMMARY:" || x == "OBJECTIVES:"), "{t:?}");
        }

        /// An OK border picture no sprite table defines draws nothing; the okay button with art is a standard button.
        #[test]
        fn a_missing_ok_border_picture_draws_nothing() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(&format!("{CFG}objectivesOkayBorderImage = \"no_such_border\"\nobjectivesOkayButtonImage = \"ok_face\"\n"), 4.0 / 3.0, UiProfile::FleetOps, Some(vfs));
            app.init_resource::<crate::render::gui_sprites::GuiSprites>()
                .insert_resource(crate::render::gui_sprites::GuiSkin::default())
                .add_systems(Update, crate::render::gui_sprites::paint.after(draw_panel));
            open(&mut app, "");
            app.update();
            let borders: Vec<bool> = app.world_mut().query_filtered::<Option<&ImageNode>, With<crate::ui::hud::button_border::ButtonBorder>>().iter(app.world()).map(|i| i.is_some()).collect();
            assert_eq!(borders, [false], "the border is there and shows no picture");
            let standard = app.world_mut().query_filtered::<(), (With<OkButton>, With<crate::ui::hud::button_face::StandardFace>)>().iter(app.world()).count();
            assert_eq!(standard, 1, "its face takes the shared button colours");
        }

        #[test]
        fn armada_one_ok_button_label_is_centred() {
            let (vfs, _t) = art_install();
            let mut app = stock_app(CFG_SINGLE, 4.0 / 3.0, UiProfile::Armada1, Some(vfs));
            open(&mut app, "");
            let mut q = app.world_mut().query_filtered::<&Node, With<OkButton>>();
            let node = q.single(app.world()).expect("objectives modal has an OK button");
            assert_eq!(node.justify_content, JustifyContent::Center);
            assert_eq!(node.align_items, AlignItems::Center);
            assert_eq!(node.padding, UiRect::ZERO);
        }
    }
}
