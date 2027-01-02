//! The settings file (UI-29): the player's UI and input choices, kept between runs.
//!
//! One plain-text file of `name = value` lines in the platform config folder
//! ([`user_dirs::config_dir`]): `<config>/settings.cfg`. It holds
//!
//! - the key bindings, as `action = Key, Key` lines in [`KeyBindings::to_text`]'s own
//!   format (`select_type = KeyY`), and `shift_queues_orders = true | false` (default false: Shift lifts the
//!   order point; true: Shift queues orders, the legacy STA64 rule);
//! - `max_selection`, Refit's `MaxSelection` with its range ([`MaxSelection`], 17..=120);
//! - `ui_profile = lcars | stock` ([`UiPreference`]);
//! - the options screen's volumes (`master`, `music`, `effects`, `voice`, `0..=100`),
//!   `scroll_speed`, `window_size`, `fullscreen`, `vsync`, `show_fps`, `cinematic_window` ([`Settings`]);
//! - `strategic_icons = true | false`, ships and stations as map icons when zoomed far out (default off);
//! - `team_colors = true | false`, the Team Colors option of Fleet Operations 3 and 4 and Roots (default off; no other game
//!   reads it; `roots_team_colors`, its first name, is still read);
//! - `hull_damage = true | false`, marks on the hulls where shots struck, in every game (default off);
//! - optional graphics choices (`msaa`, `graphics_detail`, `shadows`, `bloom`);
//! - `render_scale = auto | 100 | 75 | 50`, the resolution of the 3D view ([`crate::shared::settings::RenderScale`]);
//! - `cursor_scale = 0.5 ..= 3` (UI-45), the mouse cursor's size factor; out-of-range values clamp;
//! - `hud_layout = centred | stretched`, how the stock-look HUD sits on a window that is not its sheet's aspect
//!   (ADR 0008 H7; case-insensitive, `centered` accepted; unknown or missing: centred);
//! - `player_name` and `relay`, the multiplayer name and relay address last used (UI-11);
//! - `stock_folder`, a stock Armada II folder whose engine files a mod's mission conversion reads when the
//!   install's own root has none (set by hand; no picker; empty or absent: none);
//! - `campaign_difficulty = easy | normal | hard | hardcore`, the level single-player campaign missions start
//!   on (the front end's Game options page; absent: normal);
//! - `tooltip_mode = pointer | framed | off`, what the stock HUD's help button last chose ([`TooltipMode`]);
//! - `intro = true | false`, the movies a game plays when it starts;
//! - `version = 2` (version 1 had a three-step `graphics_detail`; see [`Stored::parse`]).
//!
//! **Loading** happens once, when the plugin is built: the file's values replace the
//! resources' defaults. A missing file, a file from an older version (keys it lacks
//! keep their defaults) and a file with lines this version does not know never fail:
//! what cannot be read is skipped with a `warn!`. Bytes that are not UTF-8 are ignored
//! (the lines that are text still read). Command-line flags win over the file
//! (`--lcars-ui`, `--nointro`) and are not written back unless the player changes that
//! setting too. With no file, `RefitPlayer.ini` of the install (`[QOL.QOL]`
//! `MaxSelection`, the choice the Refit screen wrote) seeds the selection cap; the
//! originals' own `ARMADA.PRF` is an unlabelled number list and is not read.
//!
//! **Saving** follows change: when any watched resource differs from what is on disk,
//! the file is written after [`SAVE_DELAY`] seconds without further change (a slider
//! drag is one write) and when the app exits. The write is atomic (a temporary file in
//! the same folder, synced, renamed over the target), and a failure warns and is
//! retried at the next change; it never panics.
//!
//! Nothing here touches `ui/hud/`. Tests give the plugin a temporary path.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use bevy::app::AppExit;
use bevy::prelude::*;

use crate::shared::keys::{Action, KeyBindings};
use crate::input::select::MaxSelection;
use crate::shared::user_dirs;
use crate::ui::profile::UiPreference;
use crate::ui::tooltip_frame::TooltipMode;

/// The file's name inside the config folder.
pub const FILE_NAME: &str = "settings.cfg";
/// Format version written to the file. A newer file is read as far as it is understood.
pub const VERSION: u32 = 2;
/// Seconds without a change before the file is written.
pub const SAVE_DELAY: f32 = 0.5;

/// What the file holds, in the types the game reads.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stored {
    pub bindings: KeyBindings,
    pub max_selection: MaxSelection,
    pub lcars: bool,
    pub settings: crate::shared::settings::Settings,
    pub tooltip_mode: TooltipMode,
}

const NUMBERS: [&str; 7] = ["master", "music", "effects", "voice", "button_volume", "scroll_speed", "keyboard_scroll_speed"];
const FLAGS: [&str; 8] = ["fullscreen", "vsync", "show_fps", "cinematic_window", "strategic_icons", "team_colors", "hull_damage", "intro"];

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

impl Stored {
    /// Read a file's text over the defaults. Returns what it could understand and one
    /// message per line that it could not; never fails.
    pub fn parse(text: &str) -> (Stored, Vec<String>) {
        let mut s = Stored::default();
        let mut warnings = Vec::new();
        // A file without a version line is as old as it gets: version 1.
        let mut file_version = 1u32;
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let at = n + 1;
            let Some((name, value)) = line.split_once('=') else {
                warnings.push(format!("line {at}: not 'name = value', skipped"));
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            if let Some(a) = Action::from_name(name) {
                if let Err(e) = s.bindings.bind_from_text(a, value) {
                    warnings.push(format!("line {at}: {e}"));
                }
                continue;
            }
            let ok = match name {
                "version" => {
                    match value.parse::<u32>() {
                        Ok(v) if v > VERSION => {
                            file_version = v;
                            warnings.push(format!("written by a newer version ({v}); reading what is understood"));
                        }
                        Ok(v) => file_version = v,
                        Err(_) => warnings.push(format!("line {at}: version '{value}' is not a number")),
                    }
                    true
                }
                crate::shared::keys::SHIFT_QUEUES_SETTING => match parse_bool(value) {
                    Some(on) => {
                        s.bindings.shift_queues = on;
                        true
                    }
                    None => false,
                },
                "max_selection" => match value.parse::<i64>() {
                    Ok(v) => {
                        s.max_selection = MaxSelection::new(v.clamp(0, 100_000) as usize);
                        if s.max_selection.get() as i64 != v {
                            warnings.push(format!("line {at}: max_selection {v} is outside 17..=120, using {}", s.max_selection.get()));
                        }
                        true
                    }
                    Err(_) => false,
                },
                "ui_profile" => match value.to_ascii_lowercase().as_str() {
                    "lcars" => {
                        s.lcars = true;
                        true
                    }
                    "stock" => {
                        s.lcars = false;
                        true
                    }
                    _ => false,
                },
                "roots_team_colors" => parse_bool(value).map(|b| s.settings.team_colors = b).is_some(),
                "deployment_cinematics" => parse_bool(value).map(|b| s.settings.deployment.cinematics = b).is_some(),
                "deployment_auto_entry" => parse_bool(value).map(|b| s.settings.deployment.auto_entry = b).is_some(),
                "deployment_arrival" => parse_bool(value).map(|b| s.settings.deployment.arrival = b).is_some(),
                "tooltip_mode" => TooltipMode::from_key(value).map(|mode| s.tooltip_mode = mode).is_some(),
                "player_name" => {
                    s.settings.player_name = value.chars().filter(|c| !c.is_control()).take(24).collect();
                    true
                }
                "relay" => {
                    s.settings.relay = value.chars().filter(|c| !c.is_control()).take(80).collect();
                    true
                }
                "stock_folder" => {
                    s.settings.stock_folder = value.chars().filter(|c| !c.is_control()).take(400).collect();
                    true
                }
                "campaign_difficulty" => sta_content::Difficulty::from_key(value)
                    .map(|level| s.settings.campaign_difficulty = level).is_some(),
                "display_monitor" => sta64_shared::engine::display::DisplayPreference::decode(value)
                    .map(|p| s.settings.display = Some(p)).is_some(),
                "window_size" => crate::shared::settings::WindowSize::from_key(value)
                    .map(|size| s.settings.window_size = size).is_some(),
                "hud_layout" => crate::shared::settings::HudFit::from_key(value)
                    .map(|fit| s.settings.hud_fit = fit).is_some(),
                "cursor_scale" => value.parse::<f32>().ok().filter(|v| v.is_finite())
                    .map(|v| s.settings.cursor_scale = v.clamp(0.5, 3.0)).is_some(),
                "msaa" => match value {
                    "auto" => { s.settings.msaa = None; true }
                    "1" | "2" | "4" => { s.settings.msaa = value.parse().ok(); true }
                    _ => false,
                },
                "graphics_detail" => match value {
                    "auto" => { s.settings.graphics_detail = None; true }
                    "0" | "1" | "2" | "3" | "4" => { s.settings.graphics_detail = value.parse().ok(); true }
                    _ => false,
                },
                "render_scale" => crate::shared::settings::RenderScale::from_key(value).map(|r| s.settings.render_scale = r).is_some(),
                "shadows" | "bloom" => {
                    let parsed = if value == "auto" { Some(None) } else { parse_bool(value).map(Some) };
                    if let Some(choice) = parsed {
                        if name == "shadows" { s.settings.shadows = choice; } else { s.settings.bloom = choice; }
                        true
                    } else { false }
                }
                n if NUMBERS.contains(&n) => match value.parse::<f32>() {
                    Ok(v) if v.is_finite() => {
                        let key = number_key(n);
                        s.settings.set_number(key, v);
                        if s.settings.number(key) != Some(v) {
                            warnings.push(format!("line {at}: {n} {v} is outside 0..=100, clamped"));
                        }
                        true
                    }
                    _ => false,
                },
                n if FLAGS.contains(&n) => parse_bool(value).map(|b| s.settings.set_flag(flag_key(n), b)).is_some(),
                _ => {
                    warnings.push(format!("line {at}: unknown setting '{name}', ignored"));
                    continue;
                }
            };
            if !ok {
                warnings.push(format!("line {at}: bad value '{value}' for '{name}', default kept"));
            }
        }
        // Version 1 stored `graphics_detail` on a three-step scale (0 low, 1 default, 2 high);
        // the five steps keep the same rows: 0 -> 0, 1 -> 2, 2 -> 4
        // (3 and 4 were invalid in version 1: default kept).
        if file_version < 2 {
            s.settings.graphics_detail = s.settings.graphics_detail.and_then(|v| (v <= 2).then_some(v * 2));
        }
        s.settings.lcars_ui = s.lcars;
        warnings.extend(s.bindings.restore_conflicting_defaults());
        (s, warnings)
    }

    /// The file's text.
    pub fn to_text(&self) -> String {
        use crate::shared::settings::SettingKey as K;
        let mut t = format!("# STA64 settings. Written by the game; edit while it is not running.\nversion = {VERSION}\n");
        let st = &self.settings;
        let _ = writeln!(t, "ui_profile = {}", if self.lcars { "lcars" } else { "stock" });
        let _ = writeln!(t, "max_selection = {}", self.max_selection.get());
        let _ = writeln!(t, "intro = {}", st.intro);
        let _ = writeln!(t, "tooltip_mode = {}", self.tooltip_mode.key());
        for (name, key) in [("master", K::MasterVolume), ("music", K::MusicVolume), ("effects", K::EffectsVolume), ("voice", K::VoiceVolume), ("button_volume", K::ButtonVolume), ("scroll_speed", K::ScrollSpeed)] {
            let _ = writeln!(t, "{name} = {}", st.number(key).unwrap_or(0.0));
        }
        if let Some(speed) = st.keyboard_scroll_speed {
            let _ = writeln!(t, "keyboard_scroll_speed = {speed}");
        }
        for (name, v) in [("fullscreen", st.fullscreen), ("vsync", st.vsync), ("show_fps", st.show_fps), ("cinematic_window", st.cinematic_window), ("strategic_icons", st.strategic_icons), ("team_colors", st.team_colors), ("hull_damage", st.hull_damage)] {
            let _ = writeln!(t, "{name} = {v}");
        }
        let _ = writeln!(t, "deployment_cinematics = {}", st.deployment.cinematics);
        let _ = writeln!(t, "deployment_auto_entry = {}", st.deployment.auto_entry);
        let _ = writeln!(t, "deployment_arrival = {}", st.deployment.arrival);
        let _ = writeln!(t, "msaa = {}", st.msaa.map_or("auto".to_owned(), |v| v.to_string()));
        let _ = writeln!(t, "graphics_detail = {}", st.graphics_detail.map_or("auto".to_owned(), |v| v.to_string()));
        let _ = writeln!(t, "shadows = {}", st.shadows.map_or("auto".to_owned(), |v| v.to_string()));
        let _ = writeln!(t, "bloom = {}", st.bloom.map_or("auto".to_owned(), |v| v.to_string()));
        let _ = writeln!(t, "render_scale = {}", st.render_scale.key());
        if let Some(display) = &st.display { let _ = writeln!(t, "display_monitor = {}", display.encode()); }
        let _ = writeln!(t, "window_size = {}", st.window_size.key());
        let _ = writeln!(t, "hud_layout = {}", st.hud_fit.key());
        let _ = writeln!(t, "cursor_scale = {}", st.cursor_scale);
        if !st.player_name.is_empty() {
            let _ = writeln!(t, "player_name = {}", st.player_name);
        }
        if !st.relay.is_empty() {
            let _ = writeln!(t, "relay = {}", st.relay);
        }
        if !st.stock_folder.is_empty() {
            let _ = writeln!(t, "stock_folder = {}", st.stock_folder);
        }
        if st.campaign_difficulty != sta_content::Difficulty::default() {
            let _ = writeln!(t, "campaign_difficulty = {}", st.campaign_difficulty.key());
        }
        t += &self.bindings.to_text();
        t
    }
}

fn number_key(name: &str) -> crate::shared::settings::SettingKey {
    use crate::shared::settings::SettingKey as K;
    match name {
        "master" => K::MasterVolume,
        "music" => K::MusicVolume,
        "effects" => K::EffectsVolume,
        "voice" => K::VoiceVolume,
        "button_volume" => K::ButtonVolume,
        "keyboard_scroll_speed" => K::KeyboardScrollSpeed,
        _ => K::ScrollSpeed,
    }
}

fn flag_key(name: &str) -> crate::shared::settings::SettingKey {
    use crate::shared::settings::SettingKey as K;
    match name {
        "fullscreen" => K::Fullscreen,
        "vsync" => K::Vsync,
        "cinematic_window" => K::CinematicWindow,
        "strategic_icons" => K::StrategicIcons,
        "team_colors" => K::TeamColors,
        "hull_damage" => K::HullDamage,
        "intro" => K::Intro,
        _ => K::ShowFps,
    }
}

/// Reads the file at `path`: what it holds plus the warnings to show, and whether a
/// file was there at all. A missing file is not a warning; an unreadable one is.
pub fn load(path: &Path) -> (Stored, Vec<String>, bool) {
    match std::fs::read(path) {
        Ok(bytes) => {
            // Not-UTF-8 bytes (a Latin-1 comment, say) become U+FFFD: the lines that are
            // text still read, the others warn. A leading byte order mark is dropped.
            let text = String::from_utf8_lossy(&bytes);
            let (s, mut w) = Stored::parse(text.strip_prefix('\u{feff}').unwrap_or(&text));
            if matches!(text, std::borrow::Cow::Owned(_)) {
                w.insert(0, format!("{} is not valid UTF-8; unreadable bytes ignored", path.display()));
            }
            (s, w, true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Stored::default(), Vec::new(), false),
        Err(e) => (Stored::default(), vec![format!("cannot read {}: {e}; using defaults", path.display())], true),
    }
}

/// Writes `text` to `path` without ever leaving a half-written file: a temporary file
/// beside it, synced, then renamed over it (an existing file is replaced on every
/// platform).
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// `[QOL.QOL] MaxSelection` of the install's `RefitPlayer.ini` (the Refit screen's
/// choice; the key name is Refit's, read from data), when it is a number.
pub fn seed_max_selection(install_root: &Path) -> Option<MaxSelection> {
    let text = std::fs::read_to_string(install_root.join("RefitPlayer.ini")).ok()?;
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(sec) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = sec.trim().eq_ignore_ascii_case("QOL.QOL");
        } else if in_section
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case("MaxSelection")
        {
            return v.trim().parse::<usize>().ok().map(MaxSelection::new);
        }
    }
    None
}

/// A setting given on the command line: the file's value stays what is written
/// until the player changes that setting.
#[derive(Debug, Clone, Copy, Default)]
struct Pinned {
    forced: bool,
    file: bool,
    start: bool,
    touched: bool,
}

impl Pinned {
    fn new(forced: bool, file: bool, start: bool) -> Self {
        Pinned { forced, file, start, touched: false }
    }

    /// What to write for the live value `now`.
    fn write(&mut self, now: bool) -> bool {
        if self.forced {
            self.touched |= now != self.start;
            if !self.touched {
                return self.file;
            }
        }
        now
    }
}

/// The plugin's state: where the file is, what is on disk and what waits to be written.
#[derive(Resource)]
pub struct SettingsStore {
    path: Option<PathBuf>,
    /// The text on disk (or that was read, or that failed to write).
    on_disk: String,
    /// The last values written or read, for resources that are absent.
    stored: Stored,
    lcars: Pinned,
    intro: Pinned,
    /// Seconds the current change has waited since it last changed.
    waiting: Option<f32>,
    /// The text of the last change seen while waiting, to restart the wait on a newer one.
    pending: String,
    /// The text a write failed on.
    failed: Option<String>,
    /// Seconds to wait; tests set it to 0.
    pub delay: f32,
}

/// Loads the file at startup and saves on change. Add it after the plugins whose
/// resources it carries.
pub struct SettingsPlugin {
    /// The settings file; `None` neither reads nor writes.
    pub path: Option<PathBuf>,
    /// The install that may seed a first run (see the module docs).
    pub install_root: Option<PathBuf>,
    /// `--lcars-ui` was given.
    pub lcars_forced: bool,
    /// `--nointro` was given.
    pub intro_forced: bool,
}

impl SettingsPlugin {
    /// The game's own: at the platform path, in the windowed modes only (a bench run
    /// or a headless test never reads or writes the player's file).
    pub fn from_cfg(cfg: &crate::app::LaunchConfig) -> Self {
        let persists = cfg.mode().has_window() && !matches!(cfg.mode(), crate::app::Mode::Bench { .. }) && cfg.mission_render.is_none();
        SettingsPlugin {
            path: persists.then(user_dirs::config_dir).flatten().map(|d| d.join(FILE_NAME)),
            install_root: cfg.install_root.clone(),
            lcars_forced: cfg.lcars_ui,
            intro_forced: cfg.nointro,
        }
    }
}

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        let mut file_values = Stored::default();
        if let Some(path) = &self.path {
            let (mut s, warnings, existed) = load(path);
            for w in &warnings {
                warn!("settings: {w}");
            }
            if !existed && let Some(m) = self.install_root.as_deref().and_then(seed_max_selection) {
                info!("settings: no settings file; MaxSelection {} from the install's RefitPlayer.ini", m.get());
                s.max_selection = m;
            }
            file_values = s;
        }
        // What counts as "already saved": what was read (or the defaults); only a
        // difference from it is written, so a start that changes nothing writes nothing.
        let on_disk = file_values.to_text();
        let mut applied = file_values.clone();
        let world = app.world_mut();
        if let Some(mut r) = world.get_resource_mut::<KeyBindings>() {
            *r = applied.bindings.clone();
        }
        if let Some(mut r) = world.get_resource_mut::<MaxSelection>() {
            *r = applied.max_selection;
        }
        // Inserted, not only updated: the plugin that owns it keeps a mode that is already there.
        world.insert_resource(applied.tooltip_mode);
        if self.lcars_forced {
            applied.lcars = true;
        }
        if let Some(mut r) = world.get_resource_mut::<UiPreference>() {
            r.lcars = applied.lcars;
        }
        if self.intro_forced {
            applied.settings.intro = false;
        }
        if let Some(mut r) = world.get_resource_mut::<crate::shared::settings::Settings>() {
            *r = applied.settings.clone();
            r.lcars_ui = applied.lcars;
        }
        app.insert_resource(SettingsStore {
            path: self.path.clone(),
            on_disk,
            stored: file_values.clone(),
            lcars: Pinned::new(self.lcars_forced, file_values.lcars, applied.lcars),
            intro: Pinned::new(self.intro_forced, file_values.settings.intro, applied.settings.intro),
            waiting: None,
            pending: String::new(),
            failed: None,
            delay: SAVE_DELAY,
        });
        app.add_systems(Last, (save_on_change, save_on_exit).chain());
    }
}

/// The values the resources hold now (absent resources keep what was stored).
fn current(store: &mut SettingsStore, world: &World) -> Stored {
    let mut s = store.stored.clone();
    if let Some(r) = world.get_resource::<KeyBindings>() {
        s.bindings = r.clone();
    }
    if let Some(r) = world.get_resource::<MaxSelection>() {
        s.max_selection = *r;
    }
    if let Some(r) = world.get_resource::<TooltipMode>() {
        s.tooltip_mode = *r;
    }
    let mut lcars = world.get_resource::<UiPreference>().map(|p| p.lcars);
    if let Some(r) = world.get_resource::<crate::shared::settings::Settings>() {
        s.settings = r.clone();
        s.settings.intro = store.intro.write(r.intro);
        lcars = lcars.or(Some(r.lcars_ui));
    }
    if let Some(l) = lcars {
        s.lcars = store.lcars.write(l);
    }
    s.settings.lcars_ui = s.lcars;
    s
}

fn flush(store: &mut SettingsStore, now: &Stored) {
    let Some(path) = store.path.clone() else { return };
    let text = now.to_text();
    if text == store.on_disk {
        store.waiting = None;
        return;
    }
    match write_atomic(&path, &text) {
        Ok(()) => {
            store.failed = None;
            store.on_disk = text;
            store.stored = now.clone();
            store.waiting = None;
        }
        Err(e) => {
            warn!("settings: cannot write {}: {e}", path.display());
            // Not retried every frame: the next change tries again, and so does exit.
            store.failed = Some(text);
            store.waiting = None;
        }
    }
}

fn save_on_change(world: &mut World) {
    let Some(mut store) = world.remove_resource::<SettingsStore>() else { return };
    if store.path.is_some() {
        let dt = world.get_resource::<Time<Real>>().map_or(0.0, |t| t.delta_secs());
        let now = current(&mut store, world);
        let text = now.to_text();
        if text == store.on_disk {
            store.waiting = None;
        } else if store.failed.as_deref() != Some(text.as_str()) {
            // The wait runs from the last change: a drag is one write, when it stops.
            if text != store.pending {
                store.pending = text;
                store.waiting = Some(0.0);
            }
            let waited = store.waiting.unwrap_or(0.0) + dt;
            store.waiting = Some(waited);
            if waited >= store.delay {
                flush(&mut store, &now);
            }
        }
    }
    world.insert_resource(store);
}

fn save_on_exit(world: &mut World) {
    let exiting = world.get_resource::<Messages<AppExit>>().is_some_and(|m| !m.is_empty());
    if !exiting {
        return;
    }
    let Some(mut store) = world.remove_resource::<SettingsStore>() else { return };
    let now = current(&mut store, world);
    flush(&mut store, &now);
    world.insert_resource(store);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::settings::{SettingKey, Settings, WindowSize};
    use crate::shared::user_dirs::{ConfigOs, config_dir_in};
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("sta64-settings-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A headless app with the resources the plugin carries, loading `path`.
    fn app(path: &Path, lcars_forced: bool, intro_forced: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<KeyBindings>()
            .init_resource::<MaxSelection>()
            .init_resource::<UiPreference>()
            .init_resource::<Settings>()
            .add_plugins(SettingsPlugin { path: Some(path.to_path_buf()), install_root: None, lcars_forced, intro_forced });
        app.world_mut().resource_mut::<SettingsStore>().delay = 0.0;
        app
    }

    #[test]
    fn hull_damage_defaults_off_and_round_trips() {
        assert!(!Stored::default().settings.hull_damage);
        assert!(!Stored::parse("vsync = true\n").0.settings.hull_damage, "a file of an older version");
        let (on, warnings) = Stored::parse("hull_damage = on\n");
        assert!(on.settings.hull_damage && warnings.is_empty(), "{warnings:?}");
        assert!(Stored::parse(&on.to_text()).0.settings.hull_damage);
    }

    #[test]
    fn strategic_icons_default_off_and_round_trip() {
        assert!(!Stored::default().settings.strategic_icons);
        let (on, warnings) = Stored::parse("strategic_icons = on\n");
        assert!(on.settings.strategic_icons && warnings.is_empty(), "{warnings:?}");
        assert!(on.to_text().contains("strategic_icons = true"));
        assert!(Stored::parse(&on.to_text()).0.settings.strategic_icons);
        assert!(!Stored::parse("strategic_icons = maybe\n").0.settings.strategic_icons);
    }

    /// Team Colors of Fleet Operations 3 and 4 and Roots: off without a file and in a file from before it existed; written,
    /// read back, and never touching another game's colours.
    #[test]
    fn monitor_preference_round_trips_without_affecting_older_settings() {
        use sta64_shared::engine::display::{DisplayPreference, Mode, MonitorId};
        let (mut old, _) = Stored::parse("version = 2\nvsync = false\n");
        assert!(old.settings.display.is_none() && !old.settings.vsync);
        let (malformed, warnings) = Stored::parse("display_monitor = {}\nvsync = false\n");
        assert!(malformed.settings.display.is_none() && !malformed.settings.vsync);
        assert!(warnings.iter().any(|w| w.contains("display_monitor")));
        let preference = DisplayPreference {
            monitor: MonitorId { device: Some("path#A=B".into()), name: "Panel".into(), origin: [-1920, 0], size: [1920, 1080], ordinal: 2 },
            exclusive: Some(Mode { width: 1280, height: 720, millihertz: 59940 }),
        };
        old.settings.display = Some(preference.clone());
        let (restored, warnings) = Stored::parse(&old.to_text());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(restored.settings.display, Some(preference));
    }

    #[test]
    fn team_colors_default_off_and_round_trip() {
        use crate::render::team_colour_option::hidden;
        use sta_content::Profile;
        let hides = |s: &Stored, profile| {
            let content = crate::sim_link::ContentRes(std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap()));
            hidden(Some(&content), Some(&s.settings))
        };
        let older = Stored::parse("version = 2\nvsync = false\n").0;
        let (on, warnings) = Stored::parse("team_colors = on\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let back = Stored::parse(&on.to_text()).0;
        let off = Stored::parse("team_colors = false\n").0;
        // A choice stored under the option's first name is kept, and written under the new one.
        let (kept, warnings) = Stored::parse("roots_team_colors = true\n");
        assert!(warnings.is_empty(), "{warnings:?}");
        let kept_text = kept.to_text();
        assert!(kept_text.contains("\nteam_colors = true\n") && !kept_text.contains("roots_team_colors"), "{kept_text}");
        assert!(back.settings.team_colors && on.to_text().contains("team_colors = true"));
        for (s, hidden) in [(&Stored::default(), true), (&older, true), (&off, true), (&back, false), (&kept, false)] {
            assert_eq!([Profile::Fo3, Profile::FleetOps4, Profile::Fo4].map(|p| hides(s, p)), [hidden; 3]);
            for other in [Profile::Sta1Classic, Profile::Sta2Classic, Profile::Native] {
                assert!(!hides(s, other), "{other:?}");
            }
        }
        let dir = temp_dir("teamcolors");
        let file = dir.join("settings.cfg");
        let mut a = app(&file, false, false);
        a.world_mut().resource_mut::<Settings>().set_flag(SettingKey::TeamColors, true);
        a.update();
        drop(a);
        assert_eq!(app(&file, false, false).world().resource::<Settings>().flag(SettingKey::TeamColors), Some(true));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The Armada II window's switch is on by default, is read and written as `cinematic_window`, and a bad value keeps
    /// the default.
    #[test]
    fn the_cinematic_window_switch_is_stored_and_defaults_on() {
        assert!(Stored::default().settings.cinematic_window);
        let (off, warnings) = Stored::parse("cinematic_window = off\n");
        assert!(!off.settings.cinematic_window && warnings.is_empty(), "{warnings:?}");
        assert!(off.to_text().contains("cinematic_window = false"));
        let (back, _) = Stored::parse(&off.to_text());
        assert!(!back.settings.cinematic_window);
        let (bad, warnings) = Stored::parse("cinematic_window = maybe\n");
        assert!(bad.settings.cinematic_window && warnings.iter().any(|w| w.contains("cinematic_window")), "{warnings:?}");
        let mut s = Settings::default();
        s.set_flag(SettingKey::CinematicWindow, false);
        assert_eq!(s.flag(SettingKey::CinematicWindow), Some(false));
    }

    /// The help button's choice is kept for the next start; a file without it, or with a word that is none,
    /// starts at the pointer.
    #[test]
    fn the_tooltip_mode_survives_a_restart() {
        assert_eq!(Stored::parse("version = 2\n").0.tooltip_mode, TooltipMode::Pointer);
        let (bad, warnings) = Stored::parse("tooltip_mode = loud\n");
        assert_eq!(bad.tooltip_mode, TooltipMode::Pointer);
        assert!(warnings.iter().any(|w| w.contains("tooltip_mode")), "{warnings:?}");
        let dir = temp_dir("tooltipmode");
        let file = dir.join("settings.cfg");
        for mode in [TooltipMode::Framed, TooltipMode::Off, TooltipMode::Pointer] {
            let mut a = app(&file, false, false);
            a.insert_resource(mode);
            a.update();
            drop(a);
            assert_eq!(*app(&file, false, false).world().resource::<TooltipMode>(), mode);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn changes_survive_a_restart() {
        let dir = temp_dir("restart");
        let file = dir.join("config/settings.cfg");
        let mut a = app(&file, false, false);
        a.world_mut().resource_mut::<KeyBindings>().rebind(crate::shared::keys::Action::SelectType, KeyCode::KeyL);
        a.world_mut().resource_mut::<KeyBindings>().rebind(crate::shared::keys::Action::RevealModifier, KeyCode::AltRight);
        a.world_mut().resource_mut::<KeyBindings>().rebind(crate::shared::keys::Action::RevealFog, KeyCode::KeyJ);
        a.world_mut().resource_mut::<KeyBindings>().rebind(crate::shared::keys::Action::RevealShroud, KeyCode::KeyI);
        *a.world_mut().resource_mut::<MaxSelection>() = MaxSelection::new(75);
        a.world_mut().resource_mut::<UiPreference>().lcars = true;
        a.world_mut().resource_mut::<Settings>().set_number(SettingKey::MusicVolume, 33.0);
        a.world_mut().resource_mut::<Settings>().window_size = WindowSize::R1280x720;
        a.update();
        assert!(file.is_file(), "written after a change, folder created");
        drop(a);

        let b = app(&file, false, false);
        assert_eq!(b.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::SelectType), [KeyCode::KeyL]);
        assert_eq!(b.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::Stop), [KeyCode::KeyS, KeyCode::Space]);
        assert_eq!(b.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::RevealModifier), [KeyCode::AltRight]);
        assert_eq!(b.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::RevealFog), [KeyCode::KeyJ]);
        assert_eq!(b.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::RevealShroud), [KeyCode::KeyI]);
        assert_eq!(b.world().resource::<MaxSelection>().get(), 75);
        assert!(b.world().resource::<UiPreference>().lcars);
        assert!(b.world().resource::<Settings>().lcars_ui);
        assert_eq!(b.world().resource::<Settings>().music, 33.0);
        assert_eq!(b.world().resource::<Settings>().window_size, WindowSize::R1280x720);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn untouched_defaults_write_nothing() {
        let dir = temp_dir("quiet");
        let file = dir.join("settings.cfg");
        let mut a = app(&file, false, false);
        a.update();
        a.update();
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_older_and_corrupt_files_fall_back() {
        let dir = temp_dir("bad");
        let file = dir.join("settings.cfg");
        // Missing: defaults.
        let a = app(&file, false, false);
        assert_eq!(a.world().resource::<MaxSelection>().get(), 40);
        drop(a);
        // Older: no version, one key; the rest default.
        std::fs::write(&file, "select_type = KeyL\n").unwrap();
        let a = app(&file, false, false);
        assert_eq!(a.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::SelectType), [KeyCode::KeyL]);
        assert_eq!(a.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::RevealModifier), [KeyCode::AltLeft, KeyCode::AltRight]);
        assert_eq!(a.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::RevealFog), [KeyCode::KeyF]);
        assert_eq!(a.world().resource::<KeyBindings>().keys(crate::shared::keys::Action::RevealShroud), [KeyCode::KeyV]);
        assert_eq!(a.world().resource::<Settings>().master, Settings::default().master);
        drop(a);
        // Garbled text: bad lines skipped with warnings, good lines kept.
        let (s, w) = Stored::parse("max_selection = lots\nnonsense\nmusic = 12\nfuture_key = 1\nstop = KeyNope\nversion = 9\n");
        assert_eq!(s.max_selection.get(), 40);
        assert_eq!(s.settings.music, 12.0);
        assert_eq!(s.bindings, crate::shared::keys::KeyBindings::default());
        assert_eq!(w.len(), 5, "{w:?}");
        // Out of range is clamped, with a warning.
        let (s, w) = Stored::parse("max_selection = 9999\nmaster = 400\n");
        assert_eq!((s.max_selection.get(), s.settings.master), (120, 100.0));
        assert_eq!(w.len(), 2, "{w:?}");
        // Not text at all: defaults, the app starts, the file is left alone.
        std::fs::write(&file, [0xff, 0xfe, 0x00, 0x9f]).unwrap();
        let a = app(&file, false, false);
        assert_eq!(*a.world().resource::<KeyBindings>(), crate::shared::keys::KeyBindings::default());
        assert!(file.is_file());
        // A Latin-1 byte in a comment and a byte order mark lose nothing.
        std::fs::write(&file, b"\xef\xbb\xbfmax_selection = 90\n# caf\xe9\nmusic = 11\n").unwrap();
        let (s, w, _) = load(&file);
        assert_eq!((s.max_selection.get(), s.settings.music), (90, 11.0));
        assert_eq!(w.len(), 1, "{w:?}");
        // A directory where the file should be: unreadable, defaults, no panic.
        let blocked = dir.join("blocked.cfg");
        std::fs::create_dir(&blocked).unwrap();
        let (s, w, _) = load(&blocked);
        assert_eq!(s, Stored::default());
        assert_eq!(w.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_write_warns_and_the_app_goes_on() {
        let dir = temp_dir("fail");
        // The "folder" is a file, so the settings folder cannot be made.
        std::fs::write(dir.join("config"), "x").unwrap();
        let file = dir.join("config/settings.cfg");
        let mut a = app(&file, false, false);
        a.world_mut().resource_mut::<MaxSelection>().clone_from(&MaxSelection::new(90));
        a.update();
        a.update();
        assert!(!file.exists());
        // The folder becomes writable: exit tries again and the change is saved.
        std::fs::remove_file(dir.join("config")).unwrap();
        a.world_mut().write_message(AppExit::Success);
        a.update();
        assert_eq!(load(&file).0.max_selection.get(), 90);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn writes_are_atomic_and_leave_no_temporary_files() {
        let dir = temp_dir("atomic");
        let file = dir.join("settings.cfg");
        write_atomic(&file, "a = 1\n").unwrap();
        write_atomic(&file, "a = 2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a = 2\n");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn command_line_flags_win_and_are_not_made_permanent() {
        let dir = temp_dir("flags");
        let file = dir.join("settings.cfg");
        write_atomic(&file, &Stored::default().to_text()).unwrap();
        let mut a = app(&file, true, true);
        assert!(a.world().resource::<UiPreference>().lcars);
        assert!(!a.world().resource::<Settings>().intro);
        *a.world_mut().resource_mut::<MaxSelection>() = MaxSelection::new(60);
        a.update();
        let (s, w, _) = load(&file);
        assert!(w.is_empty());
        assert!(!s.lcars && s.settings.intro, "the flags were not written");
        assert_eq!(s.max_selection.get(), 60);
        // The player switching it off and on again is a choice and is written.
        a.world_mut().resource_mut::<UiPreference>().lcars = false;
        a.update();
        a.world_mut().resource_mut::<UiPreference>().lcars = true;
        a.update();
        assert!(load(&file).0.lcars);
        // The same for the intro box: on and off again is a choice.
        for on in [true, false] {
            a.world_mut().resource_mut::<Settings>().intro = on;
            a.update();
            assert_eq!(load(&file).0.settings.intro, on);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_cap_is_seeded_from_the_installs_refit_choice_when_there_is_no_file() {
        let dir = temp_dir("seed");
        std::fs::write(dir.join("RefitPlayer.ini"), "; c\n[Other]\nMaxSelection=5\n[QOL.QOL]\nMaxSelection=120\nBarKeys=0\n").unwrap();
        assert_eq!(seed_max_selection(&dir).map(|m| m.get()), Some(120));
        assert_eq!(seed_max_selection(&dir.join("none")), None);
        let file = dir.join("cfg/settings.cfg");
        let mut a = App::new();
        a.add_plugins(MinimalPlugins).init_resource::<MaxSelection>().add_plugins(SettingsPlugin {
            path: Some(file.clone()),
            install_root: Some(dir.clone()),
            lcars_forced: false,
            intro_forced: false,
        });
        assert_eq!(a.world().resource::<MaxSelection>().get(), 120);
        // A file wins over the seed.
        write_atomic(&file, "max_selection = 30\n").unwrap();
        let mut b = App::new();
        b.add_plugins(MinimalPlugins).init_resource::<MaxSelection>().add_plugins(SettingsPlugin { path: Some(file), install_root: Some(dir.clone()), lcars_forced: false, intro_forced: false });
        assert_eq!(b.world().resource::<MaxSelection>().get(), 30);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exit_flushes_a_pending_change() {
        let dir = temp_dir("exit");
        let file = dir.join("settings.cfg");
        let mut a = app(&file, false, false);
        a.world_mut().resource_mut::<SettingsStore>().delay = 3600.0;
        *a.world_mut().resource_mut::<MaxSelection>() = MaxSelection::new(100);
        a.update();
        assert!(!file.exists(), "still waiting");
        a.world_mut().write_message(AppExit::Success);
        a.update();
        assert_eq!(load(&file).0.max_selection.get(), 100);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_text_round_trips() {
        let mut s = Stored::default();
        s.bindings.rebind(crate::shared::keys::Action::Stop, KeyCode::KeyJ);
        s.max_selection = MaxSelection::new(120);
        s.lcars = true;
        s.settings.fullscreen = true;
        s.settings.window_size = WindowSize::R1920x1080;
        s.settings.master = 12.5;
        s.settings.lcars_ui = true;
        s.settings.stock_folder = "/stock/folder with spaces".into();
        s.settings.campaign_difficulty = sta_content::Difficulty::Hardcore;
        s.settings.intro = false;
        let (back, w) = Stored::parse(&s.to_text());
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(back, s);
    }

    #[test]
    fn campaign_difficulty_defaults_to_normal_and_reads_every_level() {
        use sta_content::Difficulty;
        assert_eq!(Stored::default().settings.campaign_difficulty, Difficulty::Normal);
        assert!(!Stored::default().to_text().contains("campaign_difficulty"), "the default is not written");
        for level in Difficulty::ALL {
            let (stored, warnings) = Stored::parse(&format!("campaign_difficulty = {}\n", level.key()));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(stored.settings.campaign_difficulty, level);
        }
        let (bad, warnings) = Stored::parse("campaign_difficulty = brutal\n");
        assert_eq!((bad.settings.campaign_difficulty, warnings.len()), (Difficulty::Normal, 1));
    }

    #[test]
    fn window_size_defaults_and_rejects_unknown_keys() {
        let (old, warnings) = Stored::parse("fullscreen = true\n");
        assert!(warnings.is_empty());
        assert_eq!(old.settings.window_size, WindowSize::Automatic);
        let (invalid, warnings) = Stored::parse("window_size = 9999x9999\n");
        assert_eq!(invalid.settings.window_size, WindowSize::Automatic);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("bad value"));
        for size in WindowSize::ALL {
            assert_eq!(WindowSize::from_key(size.key()), Some(size));
            let (stored, warnings) = Stored::parse(&format!("window_size = {}\n", size.key()));
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(stored.settings.window_size, size);
        }
    }

    #[test]
    fn armada_ii_options_read_legacy_scroll_and_persist_separate_levels() {
        use crate::shared::settings::SettingKey;
        let (mut stored, warnings) = Stored::parse("scroll_speed = 62\n");
        assert!(warnings.is_empty());
        assert_eq!(stored.settings.number(SettingKey::KeyboardScrollSpeed), Some(62.0));
        stored.settings.set_number(SettingKey::MouseScrollSpeed, 32.0);
        stored.settings.set_number(SettingKey::ButtonVolume, 75.0);
        let (restored, warnings) = Stored::parse(&stored.to_text());
        assert!(warnings.is_empty());
        assert_eq!(restored.settings.number(SettingKey::MouseScrollSpeed), Some(32.0));
        assert_eq!(restored.settings.number(SettingKey::KeyboardScrollSpeed), Some(62.0));
        assert_eq!(restored.settings.number(SettingKey::ButtonVolume), Some(75.0));
    }

    #[test]
    fn old_three_step_graphics_detail_keeps_its_row_and_new_values_are_not_migrated() {
        for (old, new) in [(0, 0), (1, 2), (2, 4)] {
            // Version 1 file, or no version line at all.
            for head in ["version = 1\n", ""] {
                let (s, w) = Stored::parse(&format!("{head}graphics_detail = {old}\n"));
                assert!(w.is_empty(), "{w:?}");
                assert_eq!(s.settings.graphics_detail, Some(new), "old {old}");
            }
            // A version 2 file is read as written, whatever the line order.
            let (s, _) = Stored::parse(&format!("graphics_detail = {old}\nversion = 2\n"));
            assert_eq!(s.settings.graphics_detail, Some(old));
        }
        let (s, _) = Stored::parse("version = 2\ngraphics_detail = 3\n");
        assert_eq!(s.settings.graphics_detail, Some(3));
        // A newer file is not migrated either.
        let (s, w) = Stored::parse("version = 9\ngraphics_detail = 3\n");
        assert_eq!((s.settings.graphics_detail, w.len()), (Some(3), 1));
        // 3 and 4 were never valid in version 1.
        let (s, w) = Stored::parse("version = 1\ngraphics_detail = 3\n");
        assert_eq!((s.settings.graphics_detail, w.len()), (None, 0));
        let (s, _) = Stored::parse("version = 1\ngraphics_detail = auto\n");
        assert_eq!(s.settings.graphics_detail, None);
        // A file this build writes round-trips every step.
        for step in 0..=4 {
            let mut st = Stored::default();
            st.settings.graphics_detail = Some(step);
            assert_eq!(Stored::parse(&st.to_text()).0.settings.graphics_detail, Some(step));
        }
    }

    #[test]
    fn graphics_choices_round_trip_and_invalid_values_keep_automatic() {
        let (mut old, warnings) = Stored::parse("fullscreen = true\n");
        assert!(warnings.is_empty());
        assert_eq!((old.settings.msaa, old.settings.graphics_detail, old.settings.shadows, old.settings.bloom), (None, None, None, None));
        old.settings.msaa = Some(2);
        old.settings.graphics_detail = Some(0);
        old.settings.shadows = Some(false);
        old.settings.bloom = Some(true);
        let (back, warnings) = Stored::parse(&old.to_text());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(back, old);
        let (invalid, warnings) = Stored::parse("msaa = 8\nversion = 2\ngraphics_detail = 5\nshadows = perhaps\nbloom = maybe\n");
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert_eq!((invalid.settings.msaa, invalid.settings.graphics_detail, invalid.settings.shadows, invalid.settings.bloom), (None, None, None, None));
    }

    /// The 3D render scale (#1141): automatic until chosen, every offered choice survives the file, an unknown
    /// percentage keeps automatic with a warning.
    #[test]
    fn render_scale_round_trips_and_unknown_values_keep_automatic() {
        use crate::shared::settings::RenderScale;
        let (s, w) = Stored::parse("fullscreen = true\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.settings.render_scale, RenderScale::Automatic);
        assert!(s.to_text().contains("render_scale = auto\n"));
        for choice in RenderScale::ALL {
            let mut s = Stored::default();
            s.settings.render_scale = choice;
            let (back, w) = Stored::parse(&s.to_text());
            assert!(w.is_empty(), "{w:?}");
            assert_eq!(back.settings.render_scale, choice);
        }
        let (bad, w) = Stored::parse("render_scale = 33\n");
        assert_eq!(bad.settings.render_scale, RenderScale::Automatic);
        assert_eq!(w.len(), 1, "{w:?}");
    }

    #[test]
    fn cursor_scale_round_trips_and_clamps() {
        let (s, w) = Stored::parse("cursor_scale = 1.5\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(s.settings.cursor_scale, 1.5);
        assert!(s.to_text().contains("cursor_scale = 1.5"));
        assert_eq!(Stored::parse("cursor_scale = 9\n").0.settings.cursor_scale, 3.0);
        assert_eq!(Stored::parse("cursor_scale = 0.1\n").0.settings.cursor_scale, 0.5);
        assert_eq!(Stored::parse("").0.settings.cursor_scale, 1.0, "missing: the texture size");
    }

    #[test]
    fn hud_layout_round_trips_ignores_case_and_unknown_or_missing_is_centred() {
        use crate::shared::settings::HudFit;
        let (old, warnings) = Stored::parse("fullscreen = true\n");
        assert!(warnings.is_empty());
        assert_eq!(old.settings.hud_fit, HudFit::Centred);
        assert!(old.to_text().contains("hud_layout = centred"));
        for fit in HudFit::ALL {
            let mut s = Stored::default();
            s.settings.hud_fit = fit;
            let (back, warnings) = Stored::parse(&s.to_text());
            assert!(warnings.is_empty(), "{warnings:?}");
            assert_eq!(back.settings.hud_fit, fit);
        }
        let (bad, warnings) = Stored::parse("hud_layout = anchored\n");
        assert_eq!(bad.settings.hud_fit, HudFit::Centred);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("bad value"));
        for (text, want) in [("STRETCHED", HudFit::Stretched), ("Centered", HudFit::Centred), (" centred ", HudFit::Centred)] {
            let (parsed, warnings) = Stored::parse(&format!("hud_layout = {text}\n"));
            assert!(warnings.is_empty(), "{text}: {warnings:?}");
            assert_eq!(parsed.settings.hud_fit, want, "{text}");
        }
    }

    #[test]
    fn config_folders_follow_each_platforms_convention() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| PathBuf::from(v));
        let p = |parts: &[&str]| parts.iter().collect::<PathBuf>();
        assert_eq!(config_dir_in(ConfigOs::Linux, env(&[("HOME", "/h")])), Some(p(&["/h", ".config", "sta64"])));
        assert_eq!(config_dir_in(ConfigOs::Linux, env(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x")])), Some(p(&["/x", "sta64"])));
        assert_eq!(config_dir_in(ConfigOs::Windows, env(&[("APPDATA", "C:\\Users\\a\\AppData\\Roaming")])), Some(PathBuf::from("C:\\Users\\a\\AppData\\Roaming").join("sta64")));
        assert_eq!(config_dir_in(ConfigOs::Windows, env(&[("USERPROFILE", "C:\\u")])), Some(PathBuf::from("C:\\u").join("AppData/Roaming/sta64")));
        assert_eq!(config_dir_in(ConfigOs::MacOs, env(&[("HOME", "/Users/a")])), Some(p(&["/Users/a", "Library/Application Support", "sta64"])));
        assert_eq!(config_dir_in(ConfigOs::Linux, env(&[("STA64_CONFIG_DIR", "/c"), ("HOME", "/h")])), Some(p(&["/c"])));
        assert_eq!(config_dir_in(ConfigOs::Linux, env(&[("HOME", "")])), None);
    }
}
