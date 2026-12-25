//! App modes, states, system sets and the command line (docs/WORKPLAN.md
//! S10). Owned by R0 and the INT packages; other packages never edit it.
//!
//! - Each package ships one plugin, registers its systems only in its
//!   [`GameSet`], gates them on [`AppState`], and reads seams, not other
//!   packages' internals.
//! - The sets run in a fixed order each frame: bench, input, sim link,
//!   interpolate, then render, UI and audio.

use std::path::PathBuf;

use bevy::prelude::*;

use crate::clock::ClockMode;

/// What the executable was launched to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// The model viewer (`--view`, and the default).
    Viewer,
    /// A map to fly around in (`--map`).
    Map,
    /// A match from a game setup.
    Game,
    /// The front end (menus).
    FrontEnd,
    /// A bench scene (`--scene`); `headless`: no window; `sim_only`: no
    /// renderer at all.
    Bench { headless: bool, sim_only: bool },
}

impl Mode {
    /// Whether render, UI and audio plugins belong in this mode.
    pub fn has_window(self) -> bool {
        !matches!(self, Mode::Bench { headless: true, .. } | Mode::Bench { sim_only: true, .. })
    }
}

/// Where the app is. Packages gate their systems on it.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Boot,
    FrontEnd,
    Loading,
    InGame,
    Viewer,
}

/// Every package's systems go in one of these.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameSet {
    /// Bench command channel: commands in, answers out.
    Bench,
    /// Input to [`CommandQueue`](crate::sim_link::CommandQueue) and selection.
    Input,
    /// Steps the sim (only the sim link).
    SimLink,
    /// Places things between the last two ticks.
    Interpolate,
    Render,
    Ui,
    Audio,
}

/// The order inside [`GameSet::Input`] of systems of several modules that share data.
///
/// Like [`UiStep`] and [`AudioStep`] it is a weak chain: Bevy orders only the systems in it that really share data.
/// Bevy also applies queued commands after a system that queues some and before the next step, so a system that
/// queues commands joins a step only where the next step is meant to see them at once.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputStep {
    /// A cutscene that starts drops the drag and the armed placement before anything uses them.
    DropOnCutscene,
    /// The right mouse button's drag, before the menu can drop it and the orders use it.
    Drag,
    /// A cheat acts on the match before this frame's clicks and keys do.
    Cheats,
    /// The editor opens or closes: it lifts the fog and drops the drag before the fog cheat and the menu key look at them.
    EditorKey,
    Reveal,
    /// A menu opened this frame drops the drag and the laid waypoints before a click can use them.
    MenuKey,
    /// Selection and orders.
    Orders,
}

/// The order inside [`GameSet::Ui`] of systems of several modules that share data (see [`InputStep`]).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiStep {
    /// A capture holds the match as this frame shows it.
    Capture,
    /// Leaving the match by key or menu, before a mission script can ask for it.
    MatchLeave,
    /// A click on Save or Load, which [`SavePath`](UiStep::SavePath) carries out in the same frame.
    SaveMenu,
    /// The Admiral's Log reads the match before a loaded one replaces it.
    MatchLog,
    /// The mission script's turn, before a save takes the match.
    Mission,
    NetMatch,
    Notices,
    /// A cutscene ends after the notices: those of its last frame stay unshown.
    CutsceneEnd,
    /// Saves, and puts a loaded match in place of the running one.
    SavePath,
}

/// The order inside [`GameSet::Audio`] of systems that share the mixer (see [`InputStep`]).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioStep {
    Music,
    /// The interface's own sounds, asked for before the match's.
    ButtonSounds,
    /// The seat's race chooses the voices before one is played.
    Race,
    Ambient,
    /// Voices, volumes and everything played or stopped this frame.
    Play,
}

/// Order the sets in `Update`.
pub fn configure_sets(app: &mut App) {
    app.configure_sets(
        Update,
        (InputStep::DropOnCutscene, InputStep::Drag, InputStep::Cheats, InputStep::EditorKey, InputStep::Reveal, InputStep::MenuKey, InputStep::Orders).chain_weak(),
    )
    .configure_sets(
        Update,
        (
            UiStep::Capture, UiStep::MatchLeave, UiStep::SaveMenu, UiStep::MatchLog, UiStep::Mission, UiStep::NetMatch,
            UiStep::Notices, UiStep::CutsceneEnd, UiStep::SavePath,
        )
            .chain_weak(),
    )
    .configure_sets(Update, (AudioStep::Music, AudioStep::ButtonSounds, AudioStep::Race, AudioStep::Ambient, AudioStep::Play).chain_weak());
    app.configure_sets(
        Update,
        (GameSet::Bench, GameSet::Input, GameSet::SimLink, GameSet::Interpolate, GameSet::Render, GameSet::Ui, GameSet::Audio).chain(),
    );
}

/// The bench's command channel (`--control`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Stdio,
    Socket,
}

/// The frame camera of an install-content frame run (`--frame-camera`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameCamera {
    /// The scene's pose, with the nebula report.
    Still,
    /// The scene's pose moved along a fixed path on the anim clock, with the nebula report.
    Fly,
}

/// Who runs the opponent's seat in a skirmish (`--opponent`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Opponent {
    /// `sta_ai`'s skirmish controller (AI-02).
    #[default]
    Skirmish,
    /// Nobody: the seat has its units and never sends a command (AI-01).
    Idle,
}

/// The command line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LaunchConfig {
    pub install_root: Option<PathBuf>,
    pub active_mod: Option<String>,
    /// Optional install supplying artwork for Instant Action and Options.
    pub shell_art_root: Option<PathBuf>,
    pub view: Option<String>,
    /// `--view` was given (with or without a model): the model viewer instead of the front end.
    pub viewer: bool,
    /// `Some("")`: `--map` without a name (the map browser).
    pub map: Option<String>,
    pub mission_report: bool,
    /// `--where <asset>` (repeatable): print which mount layer and file each
    /// asset resolves from, with the detected profile, then exit (#2213).
    pub where_assets: Vec<String>,
    /// `--nointro` (the executables' own argument): skip the intro movies (MED-05).
    pub nointro: bool,
    /// Skip local skirmish AI, leaving its slots idle.
    pub noai: bool,
    /// `--skirmish [<map>]`: play a match on the map (the map view with a seat,
    /// starting forces, an opponent, the HUD and audio); `map` holds its name.
    pub skirmish: bool,
    /// `--opponent skirmish|idle`.
    pub opponent: Opponent,
    /// `--race <name>`: the local player's race (default: the first playable).
    pub race: Option<String>,
    /// `--opponent-race <name>`.
    pub opponent_race: Option<String>,
    /// `--seat <n>`: play seat `n` in the map view (the link speaks for it, its fog is drawn).
    pub seat: Option<u8>,
    /// An explicitly authorized player seat for the local MCP bridge.
    pub mcp_seat: Option<u8>,
    /// Where to write the private MCP connection descriptor.
    pub mcp_endpoint: Option<PathBuf>,
    pub help: bool,
    /// `--allow-other-build`: load replays, snapshots and saves another development build made (a
    /// debugging aid; `STA64_ALLOW_OTHER_BUILD=1` does the same). Off, they are refused.
    pub allow_other_build: bool,
    /// Bench scene file (`--scene <ini>`).
    pub scene: Option<PathBuf>,
    pub headless: bool,
    pub sim_only: bool,
    /// `--clock wall|bench`; `None`: the mode's default.
    pub clock: Option<ClockMode>,
    /// Run this many ticks, then exit.
    pub ticks: Option<u64>,
    pub control: Option<Control>,
    /// `--ui-gallery`: show the widget gallery instead of the viewer.
    pub ui_gallery: bool,
    /// Explicitly use the LCARS interface instead of the game/mod stock profile.
    pub lcars_ui: bool,
    /// `--frames 0,100`: save a frame at each of these ticks (needs `--headless`).
    pub frames: Vec<u64>,
    /// `--frame-dir <dir>`: where frames go (default `frames`).
    pub frame_dir: Option<PathBuf>,
    /// `--frame-size WxH`.
    pub frame_size: Option<(u32, u32)>,
    /// `--frame-camera still|fly`: with `--install-content` frames, report the billboard nebulae
    /// around the eye at each frame's tick and, for `fly`, move the camera along a fixed path
    /// (`bench::pair_view::fly_pose`).
    pub frame_camera: Option<FrameCamera>,
    /// `--postfx bloom,smaa`: opt-in post effects (render/post.rs).
    pub postfx: Vec<String>,
    /// `--wireframe [overlay|lines|only]`: draw the models as wireframe (render/wireframe.rs).
    pub wireframe: Option<crate::render::wireframe::WireframeMode>,
    /// `--wireframe-color RRGGBB` (sRGB; default white).
    pub wireframe_color: Option<[u8; 3]>,
    /// `--wireframe-width <pixels>` (default 1).
    pub wireframe_width: Option<f32>,
    /// `--install-content`: with `--headless --frames`, build the scene on the install's
    /// content and draw it with the map view's renderers (TOOL-17).
    pub install_content: bool,
    /// `--perf <out.json>` and the `--perf-*` options: a performance run of the install's
    /// map view (TOOL-18, docs/TESTBENCH.md "Performance runs").
    pub perf: Option<crate::bench::perf::PerfOpts>,
    /// `--reveal fog,shroud,all` (UI-46): start with the fog and/or the shroud lifted: `(fog, shroud)`.
    pub reveal: (bool, bool),
    /// `--footage-log [<path>]`: write the footage event log (docs/FOOTAGE_LOG.md); `Some("")`: no path
    /// given (the default place). `STA64_FOOTAGE_LOG` asks for it too.
    pub footage_log: Option<String>,
    /// `--mission-render <map>` and its options: a campaign mission played through the whole client,
    /// drawn offscreen, with frames and presentation state dumped on triggers (`bench::mission_render`).
    pub mission_render: Option<crate::bench::mission_render::Opts>,
    /// Arguments not understood, kept for the warning.
    pub unknown: Vec<String>,
}

pub const USAGE: &str = "\
Usage: sta64 [options]

  --install-root <path>    Armada II / Fleet Operations install (default: next to the executable)
  --mod <name>             mod to mount on top of the install
  --shell-art-root <path>  use another Armada II install's artwork for Instant Action and Options
  --view [<model>]         model viewer (without any mode flag, the front end opens)
  --map [<map>]            fly around a map; without a name, the map browser
  --seat <n>               with --map: play seat n (orders for its units only, its fog and shroud drawn)
  --skirmish [<map>]       play a match: you (seat 0, or --seat n) against an opponent on a multiplayer
                           map, each with its race's starting forces; HUD, fog, music, sfx and voices;
                           a notice and a log line when one side is eliminated. Without a name, the map
                           browser (Left/Right change the map)
  --opponent skirmish|idle with --skirmish: the AI (default) or an opponent that never sends a command
  --race <name>            with --skirmish: your race, e.g. federation (default: the first playable)
  --opponent-race <name>   with --skirmish: the opponent's race (default: the next playable one)
  --mission-report         print which mission script every map would run, then exit
  --where <asset>          print the detected profile and which mount layer and file
                           an asset path or name resolves from, then exit (repeatable)
  --nointro                skip the logo and title movies at start
  --noai                   leave local skirmish AI slots idle
  --mcp-seat <n>          allow MCP takeover of zero-based seat n in local Instant Action or skirmish
  --mcp-endpoint <path>   override the private descriptor path for an MCP slot or --mcp-seat
  --reveal <what>          start a single-player game with the fog and/or shroud lifted (fog, shroud, all; comma
                           separated; testing aid, drawing only; Alt+F and Alt+V toggle them in the game)

Test bench (docs/TESTBENCH.md):
  --scene <ini>            load a bench scene; without --headless, a normal windowed match with the
                           player's HUD, the scene's Map= and its objects, playing the lowest Team=
  --headless               no window
  --sim-only               no renderer at all
  --clock wall|bench       animation clock (bench: fixed frame step)
  --ticks <n>              run n ticks, then exit
  --control stdio|socket   bench command channel
  --frames <t,t,..>        save a PNG frame at each of these ticks (headless, needs a GPU adapter)
  --frame-dir <dir>        where frames go (default: frames)
  --frame-size <WxH>       frame size (default: 640x360)
  --frame-camera still|fly with --install-content frames: print the billboard nebulae around the eye at each
                           frame's tick; fly also moves the camera along a fixed path on the anim clock
  --wireframe[=<mode>]     draw ship, station and object models as wireframe (debug and promo renders; needs a GPU with
                           POLYGON_MODE_LINE): overlay (default: lines over the filled models), lines (no fill, usual
                           background), only (lines on black, all else hidden); also --wireframe-color <RRGGBB>
                           (default ffffff) and --wireframe-width <pixels> (default 1; wider lines break close to the camera)
  --install-content        with --headless --frames: the install's own content (--install-root, --mod): the
                           scene's Map=, its units' models, sky, nebulae, planets and effects (no window, no audio)
  --perf <out.json>        with --headless --install-content: a performance run of the scene's map (docs/TESTBENCH.md,
                           Performance runs; --perf-frames, --perf-warmup, --perf-reps, --perf-variants, --perf-camera)
  --postfx <a,b,..>        opt-in post effects: bloom smaa fxaa vignette chromatic exposure aces reinhard cinematic (F8 cycles)

  --mission-render <map>   play a campaign mission (the converted missions of the user data) through the whole client,
                           drawn offscreen at --frame-size, and dump PNG frames and presentation state (docs/TESTBENCH.md,
                           Mission frames); --plan <plan.lua> (the scripted player, as tools/mission_playthrough.py),
                           --dump-on shot,cineractive,bridge,movie,fade,title|all, --dump-at <secs,..>, --dump-every <n>,
                           --fast-until <secs>, --stop-at <secs>, --frame-dir <dir> (default: the user data dir);
                           test aid, not play: --keep-alive <label,..> makes those map units immortal

  --footage-log [<path>]   write a timestamped JSONL event log for cutting footage (file, folder, or the default place under
                           the user data dir; STA64_FOOTAGE_LOG=<path>|1 does the same; docs/FOOTAGE_LOG.md)

  --lcars-ui               use the LCARS interface instead of the game/mod stock profile
  --ui-gallery             show every UI widget (LCARS kit)

  --allow-other-build      debugging: load replays, snapshots and saves another development build made (other sim
                           fingerprint) with a warning naming both; the game may diverge. They must still be in this
                           build's format. STA64_ALLOW_OTHER_BUILD=1 does the same; without either they are refused

  --help                   this text
";

/// `RRGGBB` or `#RRGGBB`.
fn parse_rgb(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([c(0)?, c(2)?, c(4)?])
}

/// Bench step per frame when `--clock bench` gives none: 60 frames a second.
const BENCH_STEP: f64 = 1.0 / 60.0;

impl LaunchConfig {
    /// The process's own arguments, with the install root defaulting to the
    /// executable's directory, like the original game.
    pub fn from_env() -> LaunchConfig {
        let mut cfg = LaunchConfig::parse(std::env::args().skip(1));
        if cfg.install_root.is_none() {
            cfg.install_root = crate::platform::default_install_root();
        }
        cfg
    }

    /// Parse arguments (without the program name).
    pub fn parse(args: impl IntoIterator<Item = String>) -> LaunchConfig {
        let mut cfg = LaunchConfig::default();
        /// A flag's value: the next argument unless it is another flag.
        fn value(args: &mut std::iter::Peekable<impl Iterator<Item = String>>) -> Option<String> {
            args.next_if(|a| !a.starts_with("--"))
        }
        let mut args = args.into_iter().peekable();
        while let Some(a) = args.next() {
            match a.as_str() {
                "--install-root" => cfg.install_root = value(&mut args).map(PathBuf::from),
                "--mod" => cfg.active_mod = value(&mut args),
                "--shell-art-root" => match value(&mut args) {
                    Some(path) => cfg.shell_art_root = Some(PathBuf::from(path)),
                    None => cfg.unknown.push("--shell-art-root (needs an install path)".into()),
                },
                "--view" => {
                    cfg.viewer = true;
                    cfg.view = value(&mut args);
                }
                "--map" => cfg.map = Some(value(&mut args).unwrap_or_default()),
                "--skirmish" => {
                    cfg.skirmish = true;
                    cfg.map = Some(value(&mut args).unwrap_or_default());
                }
                "--opponent" => match value(&mut args).as_deref() {
                    Some("skirmish") => cfg.opponent = Opponent::Skirmish,
                    Some("idle") => cfg.opponent = Opponent::Idle,
                    other => cfg.unknown.push(format!("--opponent {} (skirmish or idle)", other.unwrap_or(""))),
                },
                "--race" => cfg.race = value(&mut args),
                "--opponent-race" => cfg.opponent_race = value(&mut args),
                "--seat" => match value(&mut args).and_then(|v| v.parse().ok()) {
                    Some(n) => cfg.seat = Some(n),
                    None => cfg.unknown.push("--seat (needs a seat number)".into()),
                },
                "--mcp-seat" => match value(&mut args).and_then(|v| v.parse::<u8>().ok()) {
                    Some(n) if sta_sim::PlayerId(n).is_player() => cfg.mcp_seat = Some(n),
                    _ => cfg.unknown.push("--mcp-seat (needs a player seat from 0 to 7)".into()),
                },
                "--mcp-endpoint" => match value(&mut args) {
                    Some(path) => cfg.mcp_endpoint = Some(PathBuf::from(path)),
                    None => cfg.unknown.push("--mcp-endpoint (needs a path)".into()),
                },
                "--ui-gallery" => cfg.ui_gallery = true,
                "--lcars-ui" => cfg.lcars_ui = true,
                "--mission-report" => cfg.mission_report = true,
                "--where" => match value(&mut args) {
                    Some(asset) => cfg.where_assets.push(asset),
                    None => cfg.unknown.push("--where (needs an asset path or name)".into()),
                },
                "--nointro" | "-nointro" => cfg.nointro = true,
                "--noai" | "-noai" => cfg.noai = true,
                "--reveal" => match value(&mut args).as_deref().and_then(crate::render::reveal::parse_reveal) {
                    Some((f, s)) => cfg.reveal = (cfg.reveal.0 | f, cfg.reveal.1 | s),
                    None => cfg.unknown.push("--reveal (needs fog, shroud or all, comma separated)".into()),
                },
                // A path never starts with `-`: `--footage-log -nointro` is two flags.
                "--footage-log" => cfg.footage_log = Some(args.next_if(|a| !a.starts_with('-')).unwrap_or_default()),
                "--help" | "-h" => cfg.help = true,
                "--scene" => cfg.scene = value(&mut args).map(PathBuf::from),
                "--headless" => cfg.headless = true,
                "--sim-only" => cfg.sim_only = true,
                "--allow-other-build" => cfg.allow_other_build = true,
                "--clock" => match value(&mut args).as_deref() {
                    Some("wall") => cfg.clock = Some(ClockMode::Wall),
                    Some("bench") => cfg.clock = Some(ClockMode::Bench { step: BENCH_STEP }),
                    other => cfg.unknown.push(format!("--clock {}", other.unwrap_or(""))),
                },
                "--ticks" => match value(&mut args).and_then(|v| v.parse().ok()) {
                    Some(n) => cfg.ticks = Some(n),
                    None => cfg.unknown.push("--ticks (needs a number)".into()),
                },
                "--control" => match value(&mut args).as_deref() {
                    Some("stdio") => cfg.control = Some(Control::Stdio),
                    Some("socket") => cfg.control = Some(Control::Socket),
                    other => cfg.unknown.push(format!("--control {}", other.unwrap_or(""))),
                },
                "--frames" => match value(&mut args).map(|v| v.split(',').map(|t| t.trim().parse().ok()).collect::<Option<Vec<u64>>>()) {
                    Some(Some(t)) => cfg.frames = t,
                    _ => cfg.unknown.push("--frames (needs ticks like 0,100)".into()),
                },
                "--postfx" => cfg.postfx.extend(value(&mut args)),
                "--install-content" => cfg.install_content = true,
                w if w == "--wireframe" || w.starts_with("--wireframe=") => {
                    use crate::render::wireframe::WireframeMode;
                    let given = w.strip_prefix("--wireframe=").map(str::to_owned).or_else(|| args.next_if(|a| WireframeMode::parse(a).is_some()));
                    match given.as_deref().map_or(Some(WireframeMode::Overlay), WireframeMode::parse) {
                        Some(m) => cfg.wireframe = Some(m),
                        None => cfg.unknown.push(format!("{w} (overlay, lines or only)")),
                    }
                }
                "--wireframe-color" => match value(&mut args).and_then(|v| parse_rgb(&v)) {
                    Some(c) => cfg.wireframe_color = Some(c),
                    None => cfg.unknown.push("--wireframe-color (needs RRGGBB)".into()),
                },
                "--wireframe-width" => match value(&mut args).and_then(|v| v.parse::<f32>().ok()).filter(|w| *w > 0.0 && w.is_finite()) {
                    Some(w) => cfg.wireframe_width = Some(w),
                    None => cfg.unknown.push("--wireframe-width (needs a width in pixels)".into()),
                },
                "--perf" | "--perf-frames" | "--perf-warmup" | "--perf-reps" | "--perf-variants" | "--perf-camera" | "--perf-systems" | "--perf-no-sync" => {
                    let v = if a == "--perf-systems" || a == "--perf-no-sync" { None } else { value(&mut args) };
                    if let Err(e) = cfg.perf.get_or_insert_with(Default::default).set(&a, v.as_deref()) {
                        cfg.unknown.push(e);
                    }
                }
                f if crate::bench::mission_render::FLAGS.contains(&f) => {
                    let v = value(&mut args);
                    if let Err(e) = cfg.mission_render.get_or_insert_with(Default::default).set(f, v.as_deref()) {
                        cfg.unknown.push(e);
                    }
                }
                "--frame-dir" => cfg.frame_dir = value(&mut args).map(PathBuf::from),
                "--frame-camera" => match value(&mut args).as_deref() {
                    Some("still") => cfg.frame_camera = Some(FrameCamera::Still),
                    Some("fly") => cfg.frame_camera = Some(FrameCamera::Fly),
                    _ => cfg.unknown.push("--frame-camera (still or fly)".into()),
                },
                "--frame-size" => match value(&mut args).and_then(|v| v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))) {
                    Some(wh) => cfg.frame_size = Some(wh),
                    None => cfg.unknown.push("--frame-size (needs WxH)".into()),
                },
                _ => cfg.unknown.push(a),
            }
        }
        cfg
    }

    /// `--scene <ini>` without `--headless`: a normal windowed match built from a bench
    /// scene (TOOL-??), through the same match-start path a skirmish uses
    /// (`map::build_scene_sim`), not the headless bench's `Mode::Bench { headless: true }`.
    pub fn windowed_scene(&self) -> bool {
        self.scene.is_some() && !self.headless
    }

    pub fn mode(&self) -> Mode {
        if self.scene.is_some() || self.sim_only || self.headless {
            Mode::Bench { headless: self.headless || self.sim_only, sim_only: self.sim_only }
        } else if self.skirmish {
            Mode::Game
        } else if self.map.is_some() {
            Mode::Map
        } else if self.viewer || self.ui_gallery {
            Mode::Viewer
        } else {
            // No flags that pick a mode: the front end (INT-M4).
            Mode::FrontEnd
        }
    }

    /// The animation clock mode: as given, else bench for bench runs (a windowed
    /// `--scene` match plays at the wall clock like any other match: the bench's fixed
    /// frame step is for headless reproducibility, not a player's screen).
    pub fn clock_mode(&self) -> ClockMode {
        self.clock.unwrap_or(match self.mode() {
            Mode::Bench { headless: false, .. } => ClockMode::Wall,
            Mode::Bench { .. } => ClockMode::Bench { step: BENCH_STEP },
            _ => ClockMode::Wall,
        })
    }

    /// Flags that were given but do nothing yet, for `unsupported: <flag>`
    /// lines. Each disappears when its package (TOOL-03) lands.
    pub fn unsupported(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let flags = [
            (self.control == Some(Control::Socket), "--control socket"),
            (self.headless && self.scene.is_none() && !self.sim_only, "--headless without --scene"),
        ];
        for (given, flag) in flags {
            if given {
                out.push(flag);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lcars_interface_is_an_explicit_presentation_option() {
        assert!(!LaunchConfig::default().lcars_ui);
        let cfg = LaunchConfig::parse(["--lcars-ui".to_owned()]);
        assert!(cfg.lcars_ui && cfg.unknown.is_empty());
    }

    fn parse(s: &str) -> LaunchConfig {
        LaunchConfig::parse(s.split_whitespace().map(String::from))
    }

    #[test]
    fn existing_launches_parse_as_before() {
        let c = parse("--install-root /games/a2 --mod Fleet-Ops --map a2_borg01");
        assert_eq!(c.install_root, Some(PathBuf::from("/games/a2")));
        assert_eq!(c.active_mod.as_deref(), Some("Fleet-Ops"));
        assert_eq!(c.map.as_deref(), Some("a2_borg01"));
        assert_eq!(c.mode(), Mode::Map);
        assert!(c.unsupported().is_empty() && c.unknown.is_empty());

        assert_eq!(parse("--map").map.as_deref(), Some(""));
        assert_eq!(parse("--map x --seat 2").seat, Some(2));
        assert_eq!(parse("--map x").seat, None);
        assert_eq!(parse("--view fdefiant").view.as_deref(), Some("fdefiant"));
        assert_eq!(parse("--view fdefiant").mode(), Mode::Viewer);
        assert!(parse("--mission-report").mission_report);
        assert_eq!(parse("--where sod/cruiser.sod --where hullplate").where_assets, ["sod/cruiser.sod", "hullplate"]);
        assert_eq!(parse("--view").mode(), Mode::Viewer);
        assert_eq!(parse("--ui-gallery").mode(), Mode::Viewer);
        assert_eq!(parse("").mode(), Mode::FrontEnd);
        assert_eq!(parse("--install-root /g --mod FO").mode(), Mode::FrontEnd);
        assert_eq!(parse("").clock_mode(), ClockMode::Wall);
    }

    #[test]
    fn frame_camera_takes_still_or_fly() {
        assert_eq!(parse("").frame_camera, None);
        assert_eq!(parse("--frame-camera still").frame_camera, Some(FrameCamera::Still));
        let c = parse("--headless --frame-camera fly --frames 10");
        assert_eq!((c.frame_camera, c.frames.as_slice(), c.unknown.is_empty()), (Some(FrameCamera::Fly), &[10][..], true));
        assert_eq!(parse("--frame-camera spin").unknown.len(), 1);
        assert!(USAGE.contains("--frame-camera"));
    }

    #[test]
    fn wireframe_takes_an_optional_mode_a_colour_and_a_width() {
        use crate::render::wireframe::WireframeMode::*;
        assert_eq!(parse("").wireframe, None);
        assert_eq!(parse("--wireframe").wireframe, Some(Overlay));
        assert_eq!(parse("--wireframe only").wireframe, Some(Only));
        assert_eq!(parse("--wireframe=lines").wireframe, Some(Lines));
        let c = parse("--wireframe --scene s.ini --wireframe-color #F0A44B --wireframe-width 2.5");
        assert_eq!((c.wireframe, c.wireframe_color, c.wireframe_width), (Some(Overlay), Some([0xf0, 0xa4, 0x4b]), Some(2.5)));
        assert_eq!(c.scene, Some(PathBuf::from("s.ini")));
        assert!(c.unknown.is_empty());
        assert_eq!(parse("--wireframe=fill").unknown.len(), 1);
        assert_eq!(parse("--wireframe-color red").unknown.len(), 1);
        assert_eq!(parse("--wireframe-width 0").unknown.len(), 1);
        assert!(USAGE.contains("--wireframe"));
    }

    #[test]
    fn footage_log_takes_an_optional_path() {
        assert_eq!(parse("").footage_log, None);
        assert_eq!(parse("--footage-log").footage_log.as_deref(), Some(""));
        assert_eq!(parse("--footage-log /tmp/f.jsonl --skirmish x").footage_log.as_deref(), Some("/tmp/f.jsonl"));
        let c = parse("--footage-log --skirmish x");
        assert_eq!((c.footage_log.as_deref(), c.map.as_deref(), c.unknown.is_empty()), (Some(""), Some("x"), true));
        let c = parse("--footage-log -nointro");
        assert_eq!((c.footage_log.as_deref(), c.nointro, c.unknown.is_empty()), (Some(""), true, true));
        assert!(USAGE.contains("--footage-log"));
    }

    #[test]
    fn noai_is_a_local_skirmish_launch_option() {
        for flag in ["--noai", "-noai"] {
            let cfg = parse(flag);
            assert!(cfg.noai && cfg.unknown.is_empty());
            assert_eq!(crate::game::SkirmishCfg::from_launch(&cfg).opponent, Opponent::Idle);
        }
    }

    #[test]
    fn nointro_is_the_executables_own_flag() {
        assert!(!parse("").nointro);
        for a in ["--nointro", "-nointro"] {
            let c = parse(a);
            assert!(c.nointro && c.unknown.is_empty(), "{a}");
            assert_eq!(c.mode(), Mode::FrontEnd);
        }
    }

    #[test]
    fn skirmish_flags_parse() {
        let c = parse("--install-root /g --mod FO --skirmish blueamber --seat 1 --opponent idle --race klingon --opponent-race borg");
        assert!(c.skirmish);
        assert_eq!(c.map.as_deref(), Some("blueamber"));
        assert_eq!((c.seat, c.opponent), (Some(1), Opponent::Idle));
        assert_eq!((c.race.as_deref(), c.opponent_race.as_deref()), (Some("klingon"), Some("borg")));
        assert_eq!(c.mode(), Mode::Game);
        assert!(c.unknown.is_empty());
        let d = parse("--skirmish");
        assert_eq!((d.map.as_deref(), d.opponent, d.seat), (Some(""), Opponent::Skirmish, None));
        assert!(!parse("--map x").skirmish);
        assert_eq!(parse("--map x").mode(), Mode::Map);
        assert_eq!(parse("--skirmish x --opponent robots").unknown.len(), 1);
    }

    #[test]
    fn a_flag_after_map_is_not_its_name() {
        let c = parse("--map --mod FO");
        assert_eq!(c.map.as_deref(), Some(""));
        assert_eq!(c.active_mod.as_deref(), Some("FO"));
    }

    #[test]
    fn bench_flags_parse_and_report_unsupported() {
        let c = parse("--sim-only --scene bench/scenes/synthetic.ini --clock bench --ticks 300 --control stdio");
        assert_eq!(c.scene, Some(PathBuf::from("bench/scenes/synthetic.ini")));
        assert_eq!(c.ticks, Some(300));
        assert_eq!(c.control, Some(Control::Stdio));
        assert_eq!(c.mode(), Mode::Bench { headless: true, sim_only: true });
        assert!(!c.mode().has_window());
        assert_eq!(c.clock_mode(), ClockMode::Bench { step: BENCH_STEP });
        assert!(c.unsupported().is_empty());
        assert_eq!(parse("--control socket").unsupported(), ["--control socket"]);
        assert!(!c.allow_other_build, "other builds' files are refused by default");
        let c = parse("--scene s.ini --allow-other-build --sim-only");
        assert!(c.allow_other_build && c.unknown.is_empty() && c.sim_only);
        assert!(USAGE.contains("--allow-other-build") && USAGE.contains("STA64_ALLOW_OTHER_BUILD"));

        let c = parse("--scene s.ini --headless");
        assert_eq!(c.mode(), Mode::Bench { headless: true, sim_only: false });
        assert_eq!(c.clock_mode(), ClockMode::Bench { step: BENCH_STEP });
        assert!(!c.windowed_scene());
    }

    #[test]
    fn a_scene_without_headless_is_a_windowed_match_at_the_wall_clock() {
        let c = parse("--scene s.ini --install-root /inst");
        assert_eq!(c.mode(), Mode::Bench { headless: false, sim_only: false });
        assert!(c.mode().has_window());
        assert!(c.windowed_scene());
        assert_eq!(c.clock_mode(), ClockMode::Wall);

        assert!(!parse("--install-root /inst").windowed_scene(), "no --scene: not a windowed scene match");
        assert!(!parse("--scene s.ini --headless --install-root /inst").windowed_scene(), "--headless: the bench scene, not this");
    }

    #[test]
    fn bad_values_are_reported() {
        let c = parse("--clock sometimes --ticks many --control pigeon --frobnicate");
        assert_eq!(c.unknown, ["--clock sometimes", "--ticks (needs a number)", "--control pigeon", "--frobnicate"]);
        assert_eq!(LaunchConfig::parse(["--reveal".to_owned(), "fog".to_owned()]).reveal, (true, false));
        assert_eq!(LaunchConfig::parse(["--reveal".to_owned(), "all".to_owned()]).reveal, (true, true));
        assert_eq!(LaunchConfig::parse(["--reveal".to_owned(), "moon".to_owned()]).unknown.len(), 1);
        assert!(parse("--help").help);
    }
}
