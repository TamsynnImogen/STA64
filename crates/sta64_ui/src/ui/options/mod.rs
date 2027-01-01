//! The options page: its tabs, their controls and what a change of one does. The in-game menu shows it as a
//! tabbed panel ([`options_body`]); the front end's options screens put the same controls on their own pages.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::ecs::schedule::SystemCondition;
use bevy::math::Rect;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::app::{AppState, GameSet};
use crate::shared::settings::{SettingKey, Settings, WindowSize};
use crate::ui::graphics::GraphicsEdited;
use crate::shared::i18n::{tr, trf};
use crate::ui::theme::{CheckboxChanged, DropdownChanged, SliderChanged, Theme, ToggleChanged, dropdown, label, slider_focusable, tab_bar, tab_panel};

pub mod controls;
pub mod graphics;

pub use graphics::{GraphicsInfo, GraphicsPart};

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

/// The pages opened from frontend Options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptionsPage {
    Sound,
    Game,
    Graphics,
    Controls,
}

impl OptionsPage {
    pub const ALL: [Self; 4] = [Self::Sound, Self::Game, Self::Graphics, Self::Controls];

    pub fn title(self) -> String {
        crate::shared::i18n::tr(match self {
            Self::Sound => "Sound",
            Self::Game => "Game",
            Self::Graphics => "Graphics",
            Self::Controls => "Controls",
        })
    }
}

/// The in-game options panel's selected tab, kept across rebuilds.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct OptionsTab(pub usize);

/// The slider of a setting.
#[derive(Component, Debug, Clone, Copy)]
pub struct SettingSlider(pub SettingKey);

/// The toggle of a setting.
#[derive(Component, Debug, Clone, Copy)]
pub struct SettingToggle(pub SettingKey);

/// The Graphics tab's windowed size dropdown.
#[derive(Component, Debug, Clone, Copy)]
pub struct WindowSizeSelect;

/// The Graphics tab's multisampling choice.
#[derive(Component, Debug, Clone, Copy)]
pub struct MsaaSelect;

/// The Graphics tab's 3D render scale choice (#1141).
#[derive(Component, Debug, Clone, Copy)]
pub struct RenderScaleSelect;

/// The Graphics tab's stock HUD layout choice (centred or stretched).
#[derive(Component, Debug, Clone, Copy)]
pub struct HudFitSelect;

/// The Game page's choice of the level the next campaign mission starts on.
#[derive(Component, Debug, Clone, Copy)]
pub struct CampaignLevelSelect;

/// Windowed mode is the inverse of the stored fullscreen preference.
#[derive(Component, Debug, Clone, Copy)]
pub struct WindowedMode;

const SOUND_SLIDERS: [(&str, SettingKey); 4] = [
    ("Master volume", SettingKey::MasterVolume),
    ("Music", SettingKey::MusicVolume),
    ("Effects", SettingKey::EffectsVolume),
    ("Voices", SettingKey::VoiceVolume),
];

const GAME_SLIDER: (&str, SettingKey) = ("Scroll speed", SettingKey::ScrollSpeed);

/// STA64's own check box: the movies a game plays when it starts. The originals have a command-line argument for it.
pub fn intro_switch<'a>(t: &'a Theme, s: &Settings) -> impl Bundle + use<'a> {
    (crate::ui::theme::checkbox(t, &tr("Play the intro movies"), s.intro), SettingToggle(SettingKey::Intro))
}

/// The level a campaign mission starts on, one of `profile`'s; a stored level the game does not have shows as its
/// highest. Only the front end's Game pages have it: a running mission keeps its level.
pub fn campaign_level<'a>(t: &'a Theme, s: &Settings, profile: sta_content::Profile, width: f32) -> impl Bundle + use<'a> {
    use sta_content::Difficulty;
    let offered = Difficulty::offered(profile);
    let names: Vec<String> = offered
        .iter()
        .map(|level| {
            let name = match level {
                Difficulty::Easy => "Easy",
                Difficulty::Normal => "Normal",
                Difficulty::Hard => "Hard",
                Difficulty::Hardcore => "Hardcore",
            };
            trf("Campaign difficulty: {0}", &[&tr(name)])
        })
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let picked = offered.iter().position(|&level| level == s.campaign_difficulty).unwrap_or(offered.len() - 1);
    (dropdown(t, &refs, picked, width), CampaignLevelSelect)
}

pub fn options_node(theme: &Theme, body: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(body.min.x), top: Val::Px(body.min.y),
        width: Val::Px(body.width()), height: Val::Px(body.height()),
        flex_direction: FlexDirection::Column, row_gap: Val::Px(theme.gap),
        ..default()
    }
}

/// The settings controls are shared with the tabbed panel in the in-game menu.
pub fn options_page(
    p: &mut Box_,
    t: &Theme,
    s: &Settings,
    controls: &controls::ControlsDraft,
    info: Option<&GraphicsInfo>,
    width: f32,
    page: OptionsPage,
) {
    let mut slider = |name: &str, key: SettingKey| {
        p.spawn(Node { column_gap: Val::Px(t.gap), align_items: AlignItems::Center, ..default() }).with_children(|r| {
            r.spawn((Node { width: Val::Px(width * 0.35), ..default() }, children![label(t, &tr(name))]));
            r.spawn((slider_focusable(t, width * 0.5, 0.0, 100.0, s.number(key).unwrap_or(0.0), 5.0), SettingSlider(key)));
        });
    };
    match page {
        OptionsPage::Sound => {
            for (name, key) in SOUND_SLIDERS {
                slider(name, key);
            }
        }
        OptionsPage::Game => {
            slider(GAME_SLIDER.0, GAME_SLIDER.1);
            p.spawn(intro_switch(t, s));
        }
        OptionsPage::Graphics => graphics::body(p, t, s, &info.cloned().unwrap_or_default(), width),
        OptionsPage::Controls => controls::body(p, t, controls, width),
    }
}

/// The tabbed options panel used in the in-game menu.
#[allow(clippy::too_many_arguments)]
pub fn options_body(p: &mut Box_, t: &Theme, settings: &Settings, controls: &controls::ControlsDraft, tab: usize, info: Option<&GraphicsInfo>, body: Rect, mark: impl Bundle) {
    let titles = OptionsPage::ALL.map(OptionsPage::title);
    let refs = titles.each_ref().map(String::as_str);
    p.spawn((mark, options_node(t, body))).with_children(|p| {
        let tab = tab.min(refs.len() - 1);
        let bar = p.spawn(tab_bar(t, &refs, tab)).id();
        for (index, page) in OptionsPage::ALL.into_iter().enumerate() {
            p.spawn(tab_panel(bar, index)).insert(Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(t.gap),
                display: if index == tab { Display::Flex } else { Display::None },
                ..default()
            }).with_children(|p| {
                options_page(p, t, settings, controls, info, body.width(), page);
            });
        }
    });
}

pub(crate) fn track_tab(mut changes: MessageReader<crate::ui::theme::TabChanged>, mut tab: ResMut<OptionsTab>) {
    for c in changes.read() {
        if tab.0 != c.index {
            tab.0 = c.index;
        }
    }
}

/// Live display information. Device and backend selection belongs to renderer startup.
/// `team_colors` and `cinematic_window` are the front end's to set, which knows the mounted game.
#[allow(clippy::too_many_arguments)]
pub fn read_graphics_info(
    adapter: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    windows: Query<&bevy::window::OnMonitor, With<PrimaryWindow>>,
    monitors: Query<&bevy::window::Monitor>,
    quality: Option<Res<crate::render::quality::RenderQuality>>,
    post: Option<Res<crate::render::post::PostFx>>,
    mut info: ResMut<GraphicsInfo>,
) {
    let mut next = GraphicsInfo { team_colors: info.team_colors, cinematic_window: info.cinematic_window, ..default() };
    if let Some(adapter) = adapter {
        next.adapter = adapter.name.clone();
        next.renderer = format!("{:?}", adapter.backend);
    }
    if let Ok(on_monitor) = windows.single()
        && let Ok(monitor) = monitors.get(on_monitor.0)
    {
            next.monitor = format!("{} - {} x {}", monitor.name.as_deref().unwrap_or("Current display"), monitor.physical_width, monitor.physical_height);
    }
    if let Some(q) = quality {
        next.quality_active = true;
        next.msaa = q.msaa;
        next.shadows = q.shadows;
    }
    if let Some(fx) = post {
        next.post_active = true;
        next.bloom = fx.bloom;
        next.post_aa = match fx.aa {
            crate::render::post::Aa::Off => None,
            crate::render::post::Aa::Fxaa => Some("FXAA".to_owned()),
            crate::render::post::Aa::Smaa => Some("SMAA".to_owned()),
        };
    }
    if *info != next { *info = next; }
}

/// The reference uses checkbox marks over the scene, without filled button rows.
#[allow(clippy::type_complexity)]
pub(crate) fn paint_graphics_checks(mut checks: Query<&mut BackgroundColor, (With<crate::ui::theme::Checkbox>, Or<(With<SettingToggle>, With<WindowedMode>)>)>) {
    for mut background in &mut checks { background.0 = Color::NONE; }
}

/// Shared by the front end and a directly launched match's Options panel.
pub struct SettingsControlsPlugin;

impl Plugin for SettingsControlsPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
        crate::ui::display::register_panel(app);
        app.init_resource::<Settings>()
            .init_resource::<crate::shared::keys::KeyBindings>()
            .init_resource::<controls::ControlsDraft>()
            .init_resource::<controls::ControlsRender>()
            .init_resource::<crate::ui::profile::UiPreference>()
            .init_resource::<GraphicsInfo>()
            .add_message::<GraphicsEdited>()
            .add_systems(Update, read_graphics_info.before(on_settings))
            .add_systems(Update, controls::update.in_set(GameSet::Ui).before(on_settings))
            .add_systems(Update, paint_graphics_checks.after(crate::ui::theme::WidgetPaint))
            .add_systems(Update, on_settings.in_set(GameSet::Ui)
                // A volume moved in this frame is heard from the next one.
                .after_weak(crate::ui::ingame_menu::apply_volumes)
                // A dragged slider sets its value in the same frame.
                .after_weak(crate::ui::theme::drive_sliders)
                .before(crate::ui::profile::ProfileSync)
                .run_if(in_state(AppState::FrontEnd).xor(in_state(AppState::InGame))));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn on_settings(
    mut sliders: MessageReader<SliderChanged>,
    mut toggles: MessageReader<ToggleChanged>,
    mut dropdowns: MessageReader<DropdownChanged>,
    mut checks: MessageReader<CheckboxChanged>,
    mut graphics_edits: MessageWriter<GraphicsEdited>,
    slider_keys: Query<&SettingSlider>,
    toggle_keys: Query<&SettingToggle>,
    window_size_fields: Query<(), With<WindowSizeSelect>>,
    msaa_fields: Query<(), With<MsaaSelect>>,
    hud_fit_fields: Query<(), With<HudFitSelect>>,
    campaign_level_fields: Query<(), With<CampaignLevelSelect>>,
    render_scale_fields: Query<(), With<RenderScaleSelect>>,
    windowed_fields: Query<(), With<WindowedMode>>,
    mut settings: ResMut<Settings>,
    mut ui_preference: ResMut<crate::ui::profile::UiPreference>,
) {
    for c in sliders.read() {
        if let Ok(k) = slider_keys.get(c.entity) {
            settings.set_number(k.0, c.value);
        }
    }
    for c in toggles.read() {
        if let Ok(k) = toggle_keys.get(c.entity) {
            settings.set_flag(k.0, c.on);
            graphics_edits.write(GraphicsEdited(k.0));
            if k.0 == SettingKey::LcarsUi {
                ui_preference.lcars = c.on;
            }
        }
    }
    for c in checks.read() {
        if windowed_fields.contains(c.entity) {
            settings.fullscreen = !c.on;
        } else if let Ok(k) = toggle_keys.get(c.entity) {
            settings.set_flag(k.0, c.on);
            graphics_edits.write(GraphicsEdited(k.0));
            if k.0 == SettingKey::LcarsUi {
                ui_preference.lcars = c.on;
            }
        }
    }
    for c in dropdowns.read() {
        if msaa_fields.contains(c.entity) && let Some(choice) = [None, Some(1), Some(2), Some(4)].get(c.index) {
            settings.msaa = *choice;
        }
        if hud_fit_fields.contains(c.entity) && let Some(&fit) = crate::shared::settings::HudFit::ALL.get(c.index) {
            settings.hud_fit = fit;
        }
        // Every game's levels are the first ones of `ALL`.
        if campaign_level_fields.contains(c.entity) && let Some(&level) = sta_content::Difficulty::ALL.get(c.index) {
            settings.campaign_difficulty = level;
        }
        if render_scale_fields.contains(c.entity) && let Some(&scale) = crate::shared::settings::RenderScale::ALL.get(c.index) {
            settings.render_scale = scale;
        }
        if window_size_fields.get(c.entity).is_ok()
            && let Some(&size) = WindowSize::ALL.get(c.index)
        {
            settings.window_size = size;
        }
    }
}
