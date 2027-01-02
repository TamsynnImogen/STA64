//! The player's settings, as every part of the client reads them. Written by the options screens
//! (`frontend::screens`, `ui::ingame_menu`), by `ui::settings` (the settings file) and at the launch.

use bevy::prelude::*;

/// A setting the settings screen edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKey {
    MasterVolume,
    MusicVolume,
    EffectsVolume,
    VoiceVolume,
    ButtonVolume,
    ScrollSpeed,
    MouseScrollSpeed,
    KeyboardScrollSpeed,
    Fullscreen,
    Vsync,
    ShowFps,
    LcarsUi,
    Shadows,
    Bloom,
    GraphicsDetail,
    /// The Armada II stock HUD's cinematic window (the second picture of the action camera): on shows it live.
    CinematicWindow,
    /// Ships and stations drawn as icons when zoomed far out (off by default).
    StrategicIcons,
    /// Fleet Operations 4's and Roots' team colours on ships and stations (off by default).
    TeamColors,
    /// Marks on damaged hulls where shots struck (off by default).
    HullDamage,
    /// The movies a game plays when it starts (on by default).
    Intro,
}

/// Window size to request while windowed. Automatic leaves the current size alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WindowSize {
    #[default]
    Automatic,
    R1024x768,
    R1280x720,
    R1600x900,
    R1920x1080,
    R2560x1440,
}

impl WindowSize {
    pub const ALL: [Self; 6] = [Self::Automatic, Self::R1024x768, Self::R1280x720, Self::R1600x900, Self::R1920x1080, Self::R2560x1440];

    pub const fn dimensions(self) -> Option<(u32, u32)> {
        match self {
            Self::Automatic => None,
            Self::R1024x768 => Some((1024, 768)),
            Self::R1280x720 => Some((1280, 720)),
            Self::R1600x900 => Some((1600, 900)),
            Self::R1920x1080 => Some((1920, 1080)),
            Self::R2560x1440 => Some((2560, 1440)),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::R1024x768 => "1024 x 768",
            Self::R1280x720 => "1280 x 720",
            Self::R1600x900 => "1600 x 900",
            Self::R1920x1080 => "1920 x 1080",
            Self::R2560x1440 => "2560 x 1440",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Automatic => "auto",
            Self::R1024x768 => "1024x768",
            Self::R1280x720 => "1280x720",
            Self::R1600x900 => "1600x900",
            Self::R1920x1080 => "1920x1080",
            Self::R2560x1440 => "2560x1440",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.key() == key)
    }
}

/// The highest `Settings::graphics_detail` step: five steps, 0 (lowest) to 4 (highest).
pub const GRAPHICS_DETAIL_MAX: u8 = 4;
/// The middle step, which an unset `graphics_detail` stands for.
pub const GRAPHICS_DETAIL_DEFAULT: u8 = 2;

/// The player's settings. The screen edits them; what reads them (audio, the
/// window, the camera) is each lane's to wire, by watching this resource.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct Settings {
    /// Volumes and scroll speed, `0..=100`.
    pub master: f32,
    pub music: f32,
    pub effects: f32,
    pub voice: f32,
    pub button_volume: f32,
    pub scroll_speed: f32,
    /// When absent, the stored scroll speed controls both forms of camera movement.
    pub keyboard_scroll_speed: Option<f32>,
    pub window_size: WindowSize,
    pub fullscreen: bool,
    pub display: Option<crate::engine::display::DisplayPreference>,
    pub vsync: bool,
    pub show_fps: bool,
    /// None leaves the renderer's startup choice in control.
    pub msaa: Option<u8>,
    /// None leaves the renderer's startup nebula detail in control (the middle step). Five steps,
    /// `0..=GRAPHICS_DETAIL_MAX`, lowest to highest; they select the starfield's five detail rows
    /// directly (see `render::space::star_detail_level`).
    pub graphics_detail: Option<u8>,
    pub shadows: Option<bool>,
    pub bloom: Option<bool>,
    /// The resolution the 3D view is drawn at (#1141); the HUD, text and menus keep the window's.
    pub render_scale: RenderScale,
    /// Explicit LCARS presentation override; false leaves the game/mod default in control.
    pub lcars_ui: bool,
    /// How the stock-look HUD sits on a window whose aspect differs from its sheet (ADR 0008 H7).
    pub hud_fit: HudFit,
    /// The multiplayer player name last used (UI-11).
    pub player_name: String,
    /// The relay address last used (UI-11); empty until one is entered.
    pub relay: String,
    /// A stock Armada II folder whose engine files a mod's mission conversion reads when the install's own root has
    /// none (`stock_folder` of the settings file); empty until the player names one. No picker: the file is edited by hand.
    pub stock_folder: String,
    /// The mouse cursor's size factor (UI-45; 0.5 to 3, default 1): the install's cursor art
    /// is drawn this many times its texture size.
    pub cursor_scale: f32,
    /// The Armada II stock HUD's cinematic window shows its live picture (default on). Off: the window area shows its
    /// still picture and the second render stops (read from the executable, static; the original's performance option).
    pub cinematic_window: bool,
    /// Ships and stations become map icons when the camera is far out (STA64's own addition; default off for every game
    /// and look, the stock games draw models at every zoom). Off: no icons and no Tab icon mode.
    pub strategic_icons: bool,
    /// Fleet Operations 3 and 4 and Roots only: models show their player's (in scripted missions their race's) colour. Off by default, as in the
    /// originals; the other games have no such option and keep their colours (`render::team_colour_option`).
    pub team_colors: bool,
    /// Hits leave marks on the hulls of ships and stations, in every game (STA64's own addition; off by default, the
    /// originals have none; `render::hull_damage`).
    pub hull_damage: bool,
    /// The intro movies play at the start and when a mod is loaded; `--nointro` clears it for one run.
    pub intro: bool,
    /// The level a single-player campaign mission starts on (`GameOptions::campaign_difficulty`;
    /// the settings file's `campaign_difficulty`, default normal), chosen on the front end's Game options page.
    pub campaign_difficulty: sta_content::Difficulty,
    pub deployment: DeploymentOptions,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { master: 80.0, music: 60.0, effects: 80.0, voice: 80.0, button_volume: 100.0, scroll_speed: 50.0, keyboard_scroll_speed: None, window_size: WindowSize::Automatic, fullscreen: false, display: None, vsync: true, show_fps: false, msaa: None, graphics_detail: None, shadows: None, bloom: None, render_scale: RenderScale::Automatic, lcars_ui: false, hud_fit: HudFit::Centred, player_name: String::new(), relay: String::new(), stock_folder: String::new(), cursor_scale: 1.0, cinematic_window: true, strategic_icons: false, team_colors: false, hull_damage: false, intro: true, campaign_difficulty: sta_content::Difficulty::Normal, deployment: Default::default() }
    }
}

impl Settings {
    pub fn number(&self, k: SettingKey) -> Option<f32> {
        Some(match k {
            SettingKey::MasterVolume => self.master,
            SettingKey::MusicVolume => self.music,
            SettingKey::EffectsVolume => self.effects,
            SettingKey::VoiceVolume => self.voice,
            SettingKey::ButtonVolume => self.button_volume,
            SettingKey::ScrollSpeed | SettingKey::MouseScrollSpeed => self.scroll_speed,
            SettingKey::KeyboardScrollSpeed => self.keyboard_scroll_speed.unwrap_or(self.scroll_speed),
            SettingKey::GraphicsDetail => return self.graphics_detail.map(f32::from),
            _ => return None,
        })
    }

    /// A switch by its key; `None` for a key that is no switch (for tests).
    pub fn flag(&self, k: SettingKey) -> Option<bool> {
        Some(match k {
            SettingKey::Fullscreen => self.fullscreen,
            SettingKey::Vsync => self.vsync,
            SettingKey::ShowFps => self.show_fps,
            SettingKey::LcarsUi => self.lcars_ui,
            SettingKey::CinematicWindow => self.cinematic_window,
            SettingKey::StrategicIcons => self.strategic_icons,
            SettingKey::TeamColors => self.team_colors,
            SettingKey::HullDamage => self.hull_damage,
            SettingKey::Intro => self.intro,
            SettingKey::Shadows => return self.shadows,
            SettingKey::Bloom => return self.bloom,
            _ => return None,
        })
    }

    pub fn set_number(&mut self, k: SettingKey, v: f32) {
        if !v.is_finite() { return; }
        if k == SettingKey::GraphicsDetail {
            self.graphics_detail = Some(v.round().clamp(0.0, f32::from(GRAPHICS_DETAIL_MAX)) as u8);
            return;
        }
        let v = v.clamp(0.0, 100.0);
        match k {
            SettingKey::MasterVolume => self.master = v,
            SettingKey::MusicVolume => self.music = v,
            SettingKey::EffectsVolume => self.effects = v,
            SettingKey::VoiceVolume => self.voice = v,
            SettingKey::ButtonVolume => self.button_volume = v,
            SettingKey::ScrollSpeed => self.scroll_speed = v,
            SettingKey::MouseScrollSpeed => {
                self.keyboard_scroll_speed.get_or_insert(self.scroll_speed);
                self.scroll_speed = v;
            }
            SettingKey::KeyboardScrollSpeed => self.keyboard_scroll_speed = Some(v),
            _ => {}
        }
    }

    pub fn set_flag(&mut self, k: SettingKey, on: bool) {
        match k {
            SettingKey::Fullscreen => self.fullscreen = on,
            SettingKey::Vsync => self.vsync = on,
            SettingKey::ShowFps => self.show_fps = on,
            SettingKey::LcarsUi => self.lcars_ui = on,
            SettingKey::CinematicWindow => self.cinematic_window = on,
            SettingKey::StrategicIcons => self.strategic_icons = on,
            SettingKey::TeamColors => self.team_colors = on,
            SettingKey::HullDamage => self.hull_damage = on,
            SettingKey::Intro => self.intro = on,
            SettingKey::Shadows => self.shadows = Some(on),
            SettingKey::Bloom => self.bloom = Some(on),
            _ => {}
        }
    }
}

/// The player's choice: the resolution the 3D view is drawn at. As a resource it is written by
/// `render::render_scale` (the start), `ui::graphics` (the player's setting) and `bench::perf`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderScale {
    /// The display's logical resolution on a high-density display (one 3D pixel per point, as a
    /// display at scale 1 draws), the window's own resolution otherwise.
    #[default]
    Automatic,
    /// This percentage of the window's resolution per axis (100: the window's own).
    Percent(u8),
}

impl RenderScale {
    /// The choices the options screen offers, in its order.
    pub const ALL: [RenderScale; 4] = [RenderScale::Automatic, RenderScale::Percent(100), RenderScale::Percent(75), RenderScale::Percent(50)];

    /// The settings file's value.
    pub fn key(self) -> String {
        match self {
            RenderScale::Automatic => "auto".to_owned(),
            RenderScale::Percent(p) => p.to_string(),
        }
    }

    /// The settings file's value read back: `auto` or a percentage the screen offers.
    pub fn from_key(key: &str) -> Option<RenderScale> {
        Self::ALL.into_iter().find(|s| s.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The options screen's text for the choice (translated by the caller).
    pub fn label(self) -> &'static str {
        match self {
            RenderScale::Automatic => "Automatic",
            RenderScale::Percent(100) => "Native",
            RenderScale::Percent(75) => "75%",
            RenderScale::Percent(50) => "50%",
            RenderScale::Percent(_) => "Custom",
        }
    }

    /// The fraction of the output's physical resolution (per axis) the 3D view is drawn at, for
    /// an output of this scale factor.
    pub fn factor(self, scale_factor: f32) -> f32 {
        match self {
            RenderScale::Automatic if scale_factor > 1.0 => 1.0 / scale_factor,
            RenderScale::Automatic => 1.0,
            RenderScale::Percent(p) => f32::from(p.clamp(10, 100)) / 100.0,
        }
    }

    /// The startup choice from the environment (`STA64_RENDER_SCALE=auto|100|75|50`), for runs
    /// with no settings file (the performance runs); unset or unknown: automatic.
    pub fn from_env() -> RenderScale {
        std::env::var("STA64_RENDER_SCALE").ok().and_then(|v| RenderScale::from_key(&v)).unwrap_or_default()
    }
}

/// How the stock HUD sits on a window whose aspect is not the sheet's, wider or narrower (ADR 0008 H7; the
/// player's `hud_layout` setting). Governs the stock-look HUD only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudFit {
    /// H2: one factor for both axes, centred; the sides belong to the world.
    #[default]
    Centred,
    /// The sheet's canvas scaled to the whole window per axis, as the original engines do
    /// (this changes the HUD on any window whose aspect is not the sheet's, wider or narrower).
    Stretched,
}

impl HudFit {
    pub const ALL: [Self; 2] = [Self::Centred, Self::Stretched];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Centred => "Centred",
            Self::Stretched => "Stretched",
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Centred => "centred",
            Self::Stretched => "stretched",
        }
    }

    /// Case-insensitive; `centered` is accepted as `centred`.
    pub fn from_key(key: &str) -> Option<Self> {
        let key = key.trim().to_ascii_lowercase();
        let key = if key == "centered" { "centred" } else { key.as_str() };
        Self::ALL.into_iter().find(|fit| fit.key() == key)
    }
}

/// The briefing screen's choices (`frontend::deployment`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeploymentOptions {
    pub cinematics: bool,
    pub auto_entry: bool,
    pub arrival: bool,
}

impl Default for DeploymentOptions {
    fn default() -> Self {
        Self {
            cinematics: true,
            auto_entry: false,
            arrival: true,
        }
    }
}

#[cfg(test)]
mod graphics_settings_tests {
    use super::*;

    #[test]
    fn optional_controls_start_automatic_and_numeric_detail_is_finite_and_clamped() {
        let mut settings = Settings::default();
        assert_eq!(settings.number(SettingKey::GraphicsDetail), None);
        assert_eq!(settings.flag(SettingKey::Shadows), None);
        assert_eq!(settings.flag(SettingKey::Bloom), None);
        settings.set_number(SettingKey::GraphicsDetail, f32::NAN);
        assert_eq!(settings.graphics_detail, None);
        settings.set_number(SettingKey::GraphicsDetail, 99.0);
        assert_eq!(settings.number(SettingKey::GraphicsDetail), Some(4.0));
        settings.set_number(SettingKey::GraphicsDetail, -3.0);
        assert_eq!(settings.graphics_detail, Some(0));
        settings.set_flag(SettingKey::Shadows, false);
        settings.set_flag(SettingKey::Bloom, true);
        assert_eq!(settings.flag(SettingKey::Shadows), Some(false));
        assert_eq!(settings.flag(SettingKey::Bloom), Some(true));
    }
}
