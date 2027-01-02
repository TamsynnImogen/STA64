//! Front-end Options pages for the stock Armada II mount.
//! The stock executable (static) supplies the heading, slider and selector
//! anchors. STA64 settings and the keyboard editor use the same design canvas.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::prelude::*;

use crate::ui::options::{controls, graphics};
use crate::frontend::shell_art::{OptionsDropdown, OptionsSlider};
use crate::ui::shell_art::ShellButton;
use crate::frontend::screens::view::Ctx;
use crate::ui::options::{SettingSlider, SettingToggle, WindowedMode};
use crate::shared::settings::{GRAPHICS_DETAIL_DEFAULT, GRAPHICS_DETAIL_MAX, SettingKey};
use crate::ui::options::OptionsPage;
use crate::sim_link::{Bus, PlaySound};
use crate::shared::i18n::{tr, trf};
use crate::ui::theme::{
    ButtonClicked, Theme, checkbox, kit_button, kit_text, label, slider_focusable,
};
use crate::shared::mounted::Mounted;

type Box<'a> = RelatedSpawnerCommands<'a, ChildOf>;

fn at(p: &mut Box<'_>, scale: f32, [x, y, width, height]: [f32; 4], content: impl Bundle) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(x * scale),
            top: Val::Px(y * scale),
            width: Val::Px(width * scale),
            height: Val::Px(height * scale),
            align_items: AlignItems::Center,
            ..default()
        },
        children![content],
    ));
}

/// A horizontal track with the standard shell dimensions. The input and
/// setting still go through the same slider used by the rest of the client.
fn slider(p: &mut Box<'_>, ctx: &Ctx, scale: f32, x: f32, y: f32, key: SettingKey) {
    let mut theme = ctx.theme.clone();
    theme.track_h = 14.0 * scale;
    let (max, step, default) = if key == SettingKey::GraphicsDetail {
        (f32::from(GRAPHICS_DETAIL_MAX), 1.0, f32::from(GRAPHICS_DETAIL_DEFAULT))
    } else {
        (100.0, 5.0, 0.0)
    };
    at(
        p,
        scale,
        [x, y, 183.0, 14.0],
        (
            slider_focusable(
                &theme,
                183.0 * scale,
                0.0,
                max,
                ctx.settings.number(key).unwrap_or(default),
                step,
            ),
            SettingSlider(key),
            OptionsSlider,
        ),
    );
}

fn sound(p: &mut Box<'_>, ctx: &Ctx, scale: f32) {
    use SettingKey::*;
    // The original places four centered labels 50 px apart, each above a
    // 183 px track. Master volume is STA64's extra mixer control.
    for (i, (label_key, fallback, key)) in [
        ("music_volume", "Music Volume", MusicVolume),
        ("voice_volume", "Voice Volume", VoiceVolume),
        ("effects_volume", "Effects Volume", EffectsVolume),
        ("button_volume", "Button Volume", ButtonVolume),
        ("master_volume", "Master Volume", MasterVolume),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 80.0 + 50.0 * i as f32;
        let caption = super::cap(ctx, label_key, fallback);
        let text = kit_text(ctx.theme, caption, ctx.theme.text_size, ctx.theme.text);
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(y * scale),
                width: Val::Percent(100.0),
                height: Val::Px(20.0 * scale),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![text],
        ));
        slider(p, ctx, scale, 308.5, y + 24.0, key);
    }
    let mut theme = ctx.theme.clone();
    theme.button_h = 29.0 * scale;
    for (i, (caption, key, bus)) in [
        ("Preview effects", "cfgSOUND_EFFECTS_SAMPLE", Bus::Sfx),
        ("Preview voices", "cfgSOUND_VOICE_SAMPLE", Bus::Voice),
        ("Preview button sound", "cfgSOUND_BUTTON_SAMPLE", Bus::Ui),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 100.0 + i as f32 * 202.0;
        at(
            p,
            scale,
            [x, 373.0, 196.0, 29.0],
            (
                kit_button(&theme, &tr(caption), 196.0 * scale),
                ShellButton::Wide,
                SoundPreview { key, bus },
            ),
        );
    }
}

/// Play the install's sample through the bus whose setting the player edits.
#[derive(Component, Clone, Copy)]
pub(in crate::frontend::screens) struct SoundPreview {
    key: &'static str,
    bus: Bus,
}

impl SoundPreview {
    pub(super) const fn new(key: &'static str, bus: Bus) -> Self {
        Self { key, bus }
    }
}

pub(in crate::frontend::screens) fn play_sound_preview(
    mut clicks: MessageReader<ButtonClicked>,
    previews: Query<&SoundPreview>,
    mount: Option<Res<Mounted>>,
    sounds: Option<ResMut<Messages<PlaySound>>>,
) {
    let (Some(mount), Some(mut sounds)) = (mount, sounds) else {
        clicks.clear();
        return;
    };
    let mut cfg = None;
    for ButtonClicked(entity) in clicks.read() {
        let Ok(preview) = previews.get(*entity) else {
            continue;
        };
        let cfg = cfg.get_or_insert_with(|| sta_content::layered::cfg_h(&mount.0, "RTS_CFG.h"));
        if let Some(name) = cfg
            .as_ref()
            .and_then(|cfg| cfg.raw(preview.key))
            .filter(|name| !name.trim().is_empty())
        {
            sounds.write(PlaySound {
                name: name.trim().to_owned(),
                at: None,
                bus: preview.bus,
                source: None,
                impact: None,
                race: None,
            });
        }
    }
}

fn game(p: &mut Box<'_>, ctx: &Ctx, scale: f32) {
    for (y, label_key, fallback, key) in [
        (
            179.0,
            "mouse_scroll_speed",
            "Mouse Scroll Speed",
            SettingKey::MouseScrollSpeed,
        ),
        (
            229.0,
            "keyboard_scroll_speed",
            "Keyboard Scroll Speed",
            SettingKey::KeyboardScrollSpeed,
        ),
    ] {
        at(
            p,
            scale,
            [175.0, y, 240.0, 20.0],
            label(ctx.theme, &super::cap(ctx, label_key, fallback)),
        );
        slider(p, ctx, scale, 208.0, y + 30.0, key);
    }
    let mut compact = ctx.theme.clone();
    compact.row_h = 24.0 * scale;
    at(p, scale, [175.0, 296.0, 330.0, 24.0], crate::ui::options::intro_switch(&compact, ctx.settings));
    compact.button_h = 30.0 * scale;
    let level = crate::ui::options::campaign_level(&compact, ctx.settings, ctx.data.content.profile(), 310.0 * scale);
    at(p, scale, [175.0, 332.0, 310.0, 30.0], (level, OptionsDropdown));
}

fn graphics(p: &mut Box<'_>, ctx: &Ctx, scale: f32) {
    use SettingKey::*;
    let t = ctx.theme;
    let s = ctx.settings;
    let fallback = graphics::GraphicsInfo::default();
    let info = ctx.graphics.unwrap_or(&fallback);
    let mut compact = t.clone();
    compact.row_h = 25.0 * scale;
    compact.button_h = 30.0 * scale;

    at(
        p,
        scale,
        [90.0, 116.0, 320.0, 22.0],
        kit_text(
            t,
            super::cap(ctx, "display_settings", "Display Settings"),
            t.heading_size,
            t.text,
        ),
    );
    at(
        p,
        scale,
        [440.0, 116.0, 265.0, 22.0],
        kit_text(
            t,
            super::cap(ctx, "performance_settings", "Performance Settings"),
            t.heading_size,
            t.text,
        ),
    );

    let selector = |y| [90.0, y, 310.0, 30.0];
    let control_width = selector(176.0)[2] * scale;
    #[cfg(not(target_os = "android"))]
    {
        at(
            p,
            scale,
            [90.0, 151.0, 310.0, 24.0],
            label(t, &tr("Windowed resolution")),
        );
        at(
            p,
            scale,
            selector(176.0),
            (
                graphics::resolution(&compact, s, control_width),
                OptionsDropdown,
            ),
        );
        at(
            p,
            scale,
            [90.0, 272.0, 310.0, 25.0],
            (
                checkbox(&compact, &tr("Windowed mode"), !s.fullscreen),
                WindowedMode,
            ),
        );
    }
    at(
        p,
        scale,
        [90.0, 201.0, 310.0, 24.0],
        label(t, &tr("Anti-aliasing")),
    );
    at(
        p,
        scale,
        selector(226.0),
        (
            graphics::anti_aliasing(&compact, s, control_width),
            OptionsDropdown,
        ),
    );
    at(
        p,
        scale,
        selector(311.0),
        (
            graphics::hud_layout(&compact, s, control_width),
            OptionsDropdown,
        ),
    );
    at(
        p,
        scale,
        selector(350.0),
        (graphics::render_scale(&compact, s, control_width), OptionsDropdown),
    );
    at(
        p,
        scale,
        [90.0, 393.0, 330.0, 21.0],
        label(t, &tr("Display device")),
    );
    at(
        p,
        scale,
        [90.0, 415.0, 330.0, 35.0],
        graphics::value(t, &info.adapter),
    );
    at(
        p,
        scale,
        [90.0, 457.0, 330.0, 24.0],
        graphics::value(t, &trf("Renderer: {0}", &[&info.renderer])),
    );
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    at(p, scale, [90.0, 483.0, 330.0, 26.0], crate::ui::display::monitor_button(&compact, &tr("Display Monitor"), 330.0 * scale));
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    at(
        p,
        scale,
        [90.0, 483.0, 330.0, 24.0],
        graphics::value(t, &trf("Game monitor: {0}", &[&info.monitor])),
    );

    for (y, name, key, checked) in [
        (154.0, "Vsync", Vsync, s.vsync),
        (184.0, "Show FPS", ShowFps, s.show_fps),
        (214.0, "Shadows", Shadows, graphics::shadows(s, info)),
        (244.0, "Bloom", Bloom, graphics::bloom(s, info)),
        (
            276.0,
            "Cinematic window",
            CinematicWindow,
            s.cinematic_window,
        ),
        (319.0, "LCARS interface", LcarsUi, s.lcars_ui),
    ] {
        // The switch of a window this game's layouts do not have.
        if key == CinematicWindow && !ctx.data.cinematic_window {
            continue;
        }
        let width = 225.0 * scale;
        let mut child = p.spawn((
            checkbox(&compact, &tr(name), checked),
            SettingToggle(key),
            ShellButton::OptionsToggle,
            BackgroundColor(t.button),
        ));
        child.insert(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(440.0 * scale),
            top: Val::Px(y * scale),
            width: Val::Px(width),
            height: Val::Px(compact.row_h),
            padding: UiRect::horizontal(Val::Px(8.0 * scale)),
            column_gap: Val::Px(compact.gap),
            align_items: AlignItems::Center,
            ..default()
        });
    }
    at(
        p,
        scale,
        [440.0, 359.0, 230.0, 20.0],
        label(t, &tr("Graphics detail (nebula)")),
    );
    slider(p, ctx, scale, 440.0, 383.0, GraphicsDetail);
    at(
        p,
        scale,
        [440.0, 401.0, 230.0, 20.0],
        label(t, &tr("Lowest / Low / Medium / High / Highest")),
    );
    if let Some(aa) = &info.post_aa {
        at(
            p,
            scale,
            [440.0, 435.0, 270.0, 20.0],
            graphics::value(t, &trf("{0} overrides MSAA", &[aa])),
        );
    }
}

pub(super) fn page(p: &mut Box<'_>, ctx: &Ctx, b: Vec2, page: OptionsPage) {
    let scale = b.y / super::layout::DESIGN.y;
    match page {
        OptionsPage::Sound => sound(p, ctx, scale),
        OptionsPage::Game => game(p, ctx, scale),
        OptionsPage::Graphics => graphics(p, ctx, scale),
        OptionsPage::Controls => {
            let width = 512.0 * scale;
            p.spawn(Node {
                position_type: PositionType::Absolute,
                left: Val::Px(144.0 * scale),
                top: Val::Px(112.0 * scale),
                width: Val::Px(width),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(12.0 * scale),
                ..default()
            })
            .with_children(|p| controls::body(p, ctx.theme, ctx.controls, width));
        }
    }
}
