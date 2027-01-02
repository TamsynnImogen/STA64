//! Graphics options shared by the front-end and the in-game options panel.
//! The values in `GraphicsInfo` describe the active renderer; only controls
//! backed by `Settings` are editable.

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::prelude::*;

#[cfg(not(target_os = "android"))]
use crate::shared::settings::WindowSize;
use super::{HudFitSelect, MsaaSelect, RenderScaleSelect, SettingSlider, SettingToggle};
#[cfg(not(target_os = "android"))]
use super::{WindowSizeSelect, WindowedMode};
use crate::shared::settings::{GRAPHICS_DETAIL_DEFAULT, GRAPHICS_DETAIL_MAX, SettingKey, Settings};
use crate::shared::i18n::{tr, trf};
use crate::ui::theme::{Theme, checkbox, dropdown, slider_focusable};
use crate::render::sprite_font::{FontRole, SpriteTextStyle, sprite_text};

/// Live renderer information supplied by the options screen.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct GraphicsInfo {
    pub adapter: String,
    pub renderer: String,
    pub monitor: String,
    pub msaa: u8,
    pub quality_active: bool,
    pub post_active: bool,
    pub shadows: bool,
    pub bloom: bool,
    pub post_aa: Option<String>,
    /// The mounted game has the Team Colors option (`render::team_colour_option::offered`).
    pub team_colors: bool,
    /// The mounted game shows the live cinematic window the switch is for (`hud::stock::has_cinematic_switch`).
    pub cinematic_window: bool,
}

impl Default for GraphicsInfo {
    fn default() -> Self {
        Self {
            adapter: tr("Unknown display device"),
            renderer: tr("Unknown renderer"),
            monitor: tr("Current display"),
            msaa: 4,
            quality_active: false,
            post_active: false,
            shadows: true,
            bloom: false,
            post_aa: None,
            team_colors: false,
            cinematic_window: false,
        }
    }
}

/// Major regions, useful to inspect the same layout in both menu contexts.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsPart {
    Body,
    DisplayDevice,
    Resolution,
    AntiAliasing,
    HudLayout,
    RenderScale,
    Renderer,
    Monitor,
    Toggles,
    Detail,
    Gamma,
    Footer,
}

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

fn caption(t: &Theme, text: &str) -> impl Bundle {
    (sprite_text(text, t.small_size, t.text_dim), SpriteTextStyle::role(FontRole::Small).wrap_to_parent().with_scalable(t.scalable_text), Node { width: Val::Percent(100.0), min_width: Val::Px(0.0), ..default() })
}

pub fn value(t: &Theme, text: &str) -> impl Bundle {
    (sprite_text(text, t.small_size, t.text), SpriteTextStyle::role(FontRole::Small).wrap_to_parent().with_scalable(t.scalable_text), Node { width: Val::Percent(100.0), min_width: Val::Px(0.0), ..default() })
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(gap),
        flex_grow: 1.0,
        flex_basis: Val::Px(0.0),
        min_width: Val::Px(0.0),
        ..default()
    }
}

fn info_row(c: &mut Box_, t: &Theme, part: GraphicsPart, name: &str, shown: &str) {
    c.spawn((
        part,
        Node {
            width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            min_height: Val::Px(t.list_row_h),
            align_items: AlignItems::Center,
            column_gap: Val::Px(t.gap),
            padding: UiRect::horizontal(Val::Px(t.pad)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(t.track),
        BorderColor::all(t.accent2),
    ))
    .with_children(|r| {
        r.spawn((
            Node {
                width: Val::Percent(28.0),
                min_width: Val::Px(0.0),
                ..default()
            },
            children![caption(t, name)],
        ));
        r.spawn((
            Node {
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                ..default()
            },
            children![value(t, shown)],
        ));
    });
}

#[cfg(not(target_os = "android"))]
pub fn resolution(t: &Theme, s: &Settings, width: f32) -> impl Bundle {
    let sizes = WindowSize::ALL.map(|size| tr(size.label()));
    let refs: Vec<_> = sizes.iter().map(String::as_str).collect();
    let picked = WindowSize::ALL.iter().position(|&size| size == s.window_size).unwrap_or(0);
    (dropdown(t, &refs, picked, width), WindowSizeSelect)
}

pub fn anti_aliasing(t: &Theme, s: &Settings, width: f32) -> impl Bundle {
    let picked = match s.msaa {
        Some(1) => 1,
        Some(2) => 2,
        Some(4) => 3,
        _ => 0,
    };
    let choices = [tr("Automatic"), tr("Off"), tr("MSAA 2x"), tr("MSAA 4x")];
    let refs: Vec<_> = choices.iter().map(String::as_str).collect();
    (dropdown(t, &refs, picked, width), MsaaSelect)
}

pub fn hud_layout(t: &Theme, s: &Settings, width: f32) -> impl Bundle {
    let fits = crate::shared::settings::HudFit::ALL.map(|fit| trf("HUD layout: {0}", &[&tr(fit.label())]));
    let refs: Vec<_> = fits.iter().map(String::as_str).collect();
    let picked = crate::shared::settings::HudFit::ALL.iter().position(|&fit| fit == s.hud_fit).unwrap_or(0);
    (dropdown(t, &refs, picked, width), HudFitSelect)
}

pub fn render_scale(t: &Theme, s: &Settings, width: f32) -> impl Bundle {
    use crate::shared::settings::RenderScale;
    let scales = RenderScale::ALL.map(|scale| trf("3D scale: {0}", &[&tr(scale.label())]));
    let refs: Vec<_> = scales.iter().map(String::as_str).collect();
    let picked = RenderScale::ALL.iter().position(|&scale| scale == s.render_scale).unwrap_or(0);
    (dropdown(t, &refs, picked, width), RenderScaleSelect)
}

pub fn shadows(s: &Settings, info: &GraphicsInfo) -> bool {
    if info.quality_active { info.shadows } else { s.shadows.unwrap_or(info.shadows) }
}

pub fn bloom(s: &Settings, info: &GraphicsInfo) -> bool {
    if info.post_active { info.bloom } else { s.bloom.unwrap_or(info.bloom) }
}

/// Populate a Graphics tab. The caller owns its tabs and outer panel.
pub fn body(c: &mut Box_, t: &Theme, s: &Settings, info: &GraphicsInfo, width: f32) {
    // At the minimum window size the in-game panel has 600 logical pixels
    // between its margins. Keep the two columns readable above the Back button.
    let compact;
    let t = if width <= 640.0 {
        compact = Theme {
            text_size: t.text_size.min(15.0),
            small_size: t.small_size.min(13.0),
            row_h: t.row_h.min(25.0),
            button_h: t.button_h.min(32.0),
            list_row_h: t.list_row_h.min(21.0),
            gap: t.gap.min(6.0),
            ..t.clone()
        };
        &compact
    } else {
        t
    };
    let half = ((width - t.gap).max(0.0) / 2.0).max(1.0);
    let wide = width >= 900.0;
    #[cfg(not(target_os = "android"))]
    let selector_w = if wide {
        ((width - 2.0 * t.gap) / 4.0).max(1.0)
    } else {
        half
    };
    #[cfg(target_os = "android")]
    let selector_w = half;
    #[cfg(not(target_os = "android"))]
    let device_w = (width - 2.0 * t.gap - 2.0 * selector_w).max(1.0);
    #[cfg(target_os = "android")]
    let device_w = (width - t.gap - selector_w).max(1.0);

    c.spawn((
        GraphicsPart::Body,
        Node {
            width: Val::Percent(100.0),
            min_height: Val::Px(0.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(if wide { (width / 70.0).clamp(t.gap, 24.0) } else { t.gap * 0.5 }),
            ..default()
        },
    ))
    .with_children(|c| {
        if !wide {
            info_row(c, t, GraphicsPart::DisplayDevice, &tr("Display device"), &info.adapter);
        }
        c.spawn(Node {
            width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            column_gap: Val::Px(t.gap),
            ..default()
        })
        .with_children(|r| {
            if wide {
                r.spawn((
                    GraphicsPart::DisplayDevice,
                    Node { width: Val::Px(device_w), min_width: Val::Px(0.0), flex_direction: FlexDirection::Column, ..default() },
                ))
                .with_children(|f| {
                    f.spawn(caption(t, &tr("Display device")));
                    f.spawn((
                        Node { min_height: Val::Px(t.button_h), align_items: AlignItems::Center, min_width: Val::Px(0.0), padding: UiRect::horizontal(Val::Px(t.pad)), border: UiRect::all(Val::Px(1.0)), ..default() },
                        BackgroundColor(t.track),
                        BorderColor::all(t.accent2),
                        children![value(t, &info.adapter)],
                    ));
                });
            }
            #[cfg(not(target_os = "android"))]
            r.spawn((
                GraphicsPart::Resolution,
                Node {
                    width: Val::Px(selector_w),
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|f| {
                f.spawn(caption(t, &tr("Resolution")));
                f.spawn(resolution(t, s, selector_w));
            });
            r.spawn((
                GraphicsPart::AntiAliasing,
                Node {
                    width: Val::Px(selector_w),
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|f| {
                f.spawn(caption(t, &tr("Anti-aliasing")));
                f.spawn(anti_aliasing(t, s, selector_w));
            });
        });

        #[cfg(not(target_os = "android"))]
        c.spawn(caption(t, &tr("Windowed resolution")));
        if let Some(post_aa) = &info.post_aa {
            c.spawn(caption(t, &trf("{0} post-processing AA overrides MSAA.", &[post_aa])));
        }
        // One row: the label is part of each choice ("HUD layout: Centred", "3D scale: Automatic"); the note
        // beside the first (where there is room) says it has no effect on the LCARS interface.
        c.spawn((
            GraphicsPart::HudLayout,
            Node { width: Val::Percent(100.0), min_width: Val::Px(0.0), align_items: AlignItems::Center, column_gap: Val::Px(t.gap), ..default() },
        ))
        .with_children(|f| {
            f.spawn((Node { width: Val::Px(selector_w), flex_shrink: 0.0, ..default() }, children![hud_layout(t, s, selector_w)]));
            if wide {
                f.spawn(caption(t, &tr("Stock HUD only")));
            }
            f.spawn((
                GraphicsPart::RenderScale,
                Node { width: Val::Px(selector_w), flex_shrink: 0.0, ..default() },
                children![render_scale(t, s, selector_w)],
            ));
        });
        info_row(c, t, GraphicsPart::Renderer, &tr("Renderer"), &info.renderer);
        #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
        c.spawn((GraphicsPart::Monitor,crate::ui::display::monitor_button(t, &tr("Display Monitor"), half)));
        #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
        info_row(c, t, GraphicsPart::Monitor, &tr("Game monitor"), &info.monitor);

        c.spawn((
            GraphicsPart::Toggles,
            Node {
                width: Val::Percent(100.0),
                min_width: Val::Px(0.0),
                column_gap: Val::Px(t.gap),
                ..default()
            },
        ))
        .with_children(|r| {
            r.spawn(column(if wide { t.gap } else { 0.0 })).with_children(|col| {
                #[cfg(not(target_os = "android"))]
                col.spawn((
                    checkbox(t, &tr("Windowed mode"), !s.fullscreen),
                    WindowedMode,
                ));
                col.spawn((
                    checkbox(t, &tr("Vsync"), s.vsync),
                    SettingToggle(SettingKey::Vsync),
                ));
                col.spawn((
                    checkbox(t, &tr("Show FPS"), s.show_fps),
                    SettingToggle(SettingKey::ShowFps),
                ));
                col.spawn((
                    checkbox(t, &tr("Bloom"), bloom(s, info)),
                    SettingToggle(SettingKey::Bloom),
                ));
                col.spawn((
                    checkbox(t, &tr("Hull damage"), s.hull_damage),
                    SettingToggle(SettingKey::HullDamage),
                ));
            });
            r.spawn(column(if wide { t.gap } else { 0.0 })).with_children(|col| {
                col.spawn((
                    checkbox(t, &tr("Shadows"), shadows(s, info)),
                    SettingToggle(SettingKey::Shadows),
                ));
                col.spawn((
                    checkbox(t, &tr("LCARS interface"), s.lcars_ui),
                    SettingToggle(SettingKey::LcarsUi),
                ));
                // The Armada II stock HUD's window (a performance option there): off shows its still picture.
                if info.cinematic_window {
                    col.spawn((
                        checkbox(t, &tr("Cinematic window"), s.cinematic_window),
                        SettingToggle(SettingKey::CinematicWindow),
                    ));
                }
                col.spawn((
                    checkbox(t, &tr("Strategic icons when zoomed out"), s.strategic_icons),
                    SettingToggle(SettingKey::StrategicIcons),
                ));
                if info.team_colors {
                    col.spawn((checkbox(t, &tr("Team Colors"), s.team_colors), SettingToggle(SettingKey::TeamColors)));
                }
            });
        });

        c.spawn(Node {
            width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            column_gap: Val::Px(t.gap),
            ..default()
        })
        .with_children(|r| {
            r.spawn((
                GraphicsPart::Detail,
                Node {
                    width: Val::Px(half),
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|col| {
                col.spawn(caption(t, &tr("Graphics detail (nebula)")));
                col.spawn((
                    slider_focusable(
                        t,
                        half,
                        0.0,
                        f32::from(GRAPHICS_DETAIL_MAX),
                        f32::from(s.graphics_detail.unwrap_or(GRAPHICS_DETAIL_DEFAULT)),
                        1.0,
                    ),
                    SettingSlider(SettingKey::GraphicsDetail),
                ));
                col.spawn(caption(t, &tr("Lowest / Low / Medium / High / Highest")));
            });
            r.spawn((
                GraphicsPart::Gamma,
                Node {
                    width: Val::Px(half),
                    min_width: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
            ))
            .with_children(|col| {
                col.spawn(caption(t, &tr("Gamma correction")));
                col.spawn(value(t, &tr("Uses system display settings")));
            });
        });
        c.spawn((
            GraphicsPart::Footer,
            caption(t, &tr("Changes save and apply automatically.")),
        ));
    });
}
