//! Front-end Options hub and pages for the Fleet Operations shell (`UiProfile::FleetOps`).
//! Positions come from the Fleet Operations hook VCL form definitions (1200x900 native canvas
//! on Roots, 800x600 at 2/3 scale on FO 3.x / FO 4 — identical normalized 4:3 fractions;
//! evidence: read from the executable, static + measured on bench).

use bevy::ecs::relationship::RelatedSpawnerCommands;
use bevy::math::Vec2;
use bevy::prelude::*;

use super::a2_options::SoundPreview;
use crate::ui::options::{controls, graphics};
use crate::frontend::screens::view::Ctx;
use crate::ui::options::{SettingSlider, SettingToggle, WindowedMode};
use crate::frontend::screens::{Act, Screen};
use crate::shared::settings::{GRAPHICS_DETAIL_DEFAULT, GRAPHICS_DETAIL_MAX, SettingKey};
use crate::ui::options::OptionsPage;
use crate::frontend::shell_art::{OptionsSlider, ShellFallbackFrame};
use crate::ui::shell_art::ShellButton;
use crate::sim_link::Bus;
use crate::shared::i18n::tr;
use crate::ui::theme::{checkbox, kit_button, kit_text, label, slider_focusable};

use super::layout::Slot;
use super::screens::Placed;

/// Fleet Operations shell design space (Roots 1200x900; FO 3.x / FO 4 are 2/3 of every coordinate).
pub const FO_DESIGN: Vec2 = Vec2::new(1200.0, 900.0);

/// Bottom-left `Previous Menu` rectangle in FO design space (executable, static).
pub const BACK_RECT: [f32; 4] = [21.0, 852.0, 152.0, 22.0];
/// Top-left screen heading rectangle in FO design space (measured).
pub const TITLE_RECT: [f32; 4] = [45.0, 34.0, 420.0, 42.0];

type Box_<'a> = RelatedSpawnerCommands<'a, ChildOf>;

fn at(p: &mut Box_<'_>, scale: Vec2, [x, y, w, h]: [f32; 4], content: impl Bundle) {
    p.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(x * scale.x),
            top: Val::Px(y * scale.y),
            width: Val::Px(w * scale.x),
            height: Val::Px(h * scale.y),
            align_items: AlignItems::Center,
            ..default()
        },
        children![content],
    ));
}

fn at_slot(p: &mut Box_<'_>, scale: Vec2, slot: Slot, [x, y, w, h]: [f32; 4], content: impl Bundle) {
    p.spawn((
        Placed(slot),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(x * scale.x),
            top: Val::Px(y * scale.y),
            width: Val::Px(w * scale.x),
            height: Val::Px(h * scale.y),
            align_items: AlignItems::Center,
            ..default()
        },
        children![content],
    ));
}

fn scaled_button_theme(ctx: &Ctx, h_px: f32) -> crate::ui::theme::Theme {
    let mut t = ctx.theme.clone();
    t.button_h = h_px;
    t.text_size = (h_px * 0.62).clamp(11.0, ctx.theme.text_size);
    t.pad = (h_px * 0.25).min(ctx.theme.pad);
    t
}

fn heading(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2, slot: Slot, title: &str) {
    let t = ctx.theme;
    let size = (34.0 * scale.y).clamp(16.0, 40.0);
    // Dedicated Fleet Ops backdrop PNGs bake their top-left screen title into the art;
    // ShellFallbackFrame hides this node when the backdrop is mounted and keeps it as fallback.
    p.spawn((
        Placed(slot),
        ShellFallbackFrame,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(TITLE_RECT[0] * scale.x),
            top: Val::Px(TITLE_RECT[1] * scale.y),
            width: Val::Px(TITLE_RECT[2] * scale.x),
            height: Val::Px(TITLE_RECT[3] * scale.y),
            align_items: AlignItems::Center,
            ..default()
        },
        children![kit_text(t, title, size, t.title)],
    ));
}

fn back_button(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2, target: Screen) {
    let [_, _, w, h] = BACK_RECT;
    let theme = scaled_button_theme(ctx, h * scale.y);
    let text = super::cap(ctx, "previous_menu", "Previous Menu");
    at_slot(
        p,
        scale,
        Slot::OptionsBack,
        BACK_RECT,
        (kit_button(&theme, &text, w * scale.x), ShellButton::OptionsBack, Act::Goto(target)),
    );
}

fn slider(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2, [x, y, w, h]: [f32; 4], key: SettingKey) {
    let mut theme = ctx.theme.clone();
    theme.track_h = (h * 0.55 * scale.y).max(6.0);
    let (max, step, default) = if key == SettingKey::GraphicsDetail {
        (f32::from(GRAPHICS_DETAIL_MAX), 1.0, f32::from(GRAPHICS_DETAIL_DEFAULT))
    } else {
        (100.0, 5.0, 0.0)
    };
    at(
        p,
        scale,
        [x, y, w, h],
        (
            slider_focusable(
                &theme,
                w * scale.x,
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

/// Front-end Options hub (`TOptionsMenuForm`, 4:3 art-aligned).
pub(super) fn hub(p: &mut Box_<'_>, ctx: &Ctx, b: Vec2) {
    let scale = b / FO_DESIGN;
    heading(p, ctx, scale, Slot::OptionsTitle, &super::cap(ctx, "options", "Options"));

    // Centered column of 241x30 pill buttons matching the Options form's inner frame (executable, static).
    let entries: [(String, Act); 5] = [
        (super::cap(ctx, "graphics", "Graphics Settings"), Act::Goto(Screen::SettingsPage(OptionsPage::Graphics))),
        (super::cap(ctx, "sound", "Sound Settings"), Act::Goto(Screen::SettingsPage(OptionsPage::Sound))),
        (super::cap(ctx, "game", "Game Settings"), Act::Goto(Screen::SettingsPage(OptionsPage::Game))),
        (super::cap(ctx, "mod_manager", "Mod Loader"), Act::PickMod),
        (OptionsPage::Controls.title(), Act::Goto(Screen::SettingsPage(OptionsPage::Controls))),
    ];
    let btn_w = 241.0;
    let btn_h = 30.0;
    let btn_x = (FO_DESIGN.x - btn_w) * 0.5;
    let first_y = 330.0;
    let pitch = 42.0;
    let theme = scaled_button_theme(ctx, btn_h * scale.y);
    for (i, (caption, act)) in entries.into_iter().enumerate() {
        at_slot(
            p,
            scale,
            Slot::OptionsEntry(i),
            [btn_x, first_y + pitch * i as f32, btn_w, btn_h],
            (kit_button(&theme, &caption, btn_w * scale.x), ShellButton::Main, act),
        );
    }

    back_button(p, ctx, scale, Screen::Main);
}

/// One Options sub-page under `UiProfile::FleetOps`.
pub(super) fn page(p: &mut Box_<'_>, ctx: &Ctx, b: Vec2, page: OptionsPage) {
    let scale = b / FO_DESIGN;
    let title = match page {
        OptionsPage::Graphics => super::cap(ctx, "graphics", "Graphic Settings"),
        OptionsPage::Sound => super::cap(ctx, "sound", "Sound Settings"),
        OptionsPage::Game => super::cap(ctx, "game", "Game Settings"),
        OptionsPage::Controls => page.title(),
    };
    heading(p, ctx, scale, Slot::OptionsPageTitle, &title);

    match page {
        OptionsPage::Graphics => graphics_page(p, ctx, scale),
        OptionsPage::Sound => sound_page(p, ctx, scale),
        OptionsPage::Game => game_page(p, ctx, scale),
        OptionsPage::Controls => controls_page(p, ctx, scale),
    }

    back_button(p, ctx, scale, Screen::Settings);
}

fn graphics_page(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2) {
    use SettingKey::*;
    let t = ctx.theme;
    let s = ctx.settings;
    let fallback = graphics::GraphicsInfo::default();
    let info = ctx.graphics.unwrap_or(&fallback);

    let mut compact = t.clone();
    compact.row_h = (28.0 * scale.y).max(18.0);
    compact.button_h = (28.0 * scale.y).max(18.0);
    compact.text_size = (15.0 * scale.y).clamp(11.0, t.text_size);
    compact.small_size = (14.0 * scale.y).clamp(10.0, t.small_size);

    // Top row: Display Driver (288,127/153), Resolution (720,127/153), Anti-Aliasing (900,127/153).
    at(p, scale, [288.0, 127.0, 408.0, 22.0], label(&compact, &tr("Display Driver")));
    at(
        p,
        scale,
        [288.0, 153.0, 408.0, 30.0],
        (
            graphics::GraphicsPart::DisplayDevice,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(Val::Px(8.0 * scale.x)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(Color::srgb_u8(4, 7, 14)),
            BorderColor::all(t.accent2),
            children![kit_text(&compact, info.adapter.clone(), compact.small_size, t.text)],
        ),
    );

    #[cfg(not(target_os = "android"))]
    {
        at(p, scale, [720.0, 127.0, 155.0, 22.0], label(&compact, &tr("Resolution")));
        at(
            p,
            scale,
            [720.0, 153.0, 155.0, 30.0],
            (graphics::GraphicsPart::Resolution, graphics::resolution(&compact, s, 155.0 * scale.x)),
        );
    }

    at(p, scale, [900.0, 127.0, 130.0, 22.0], label(&compact, &tr("Anti-Aliasing")));
    at(
        p,
        scale,
        [900.0, 153.0, 130.0, 30.0],
        (graphics::GraphicsPart::AntiAliasing, graphics::anti_aliasing(&compact, s, 130.0 * scale.x)),
    );

    // Secondary row (DFM y = 201): STA64's HUD layout and 3D render scale selectors.
    at(
        p,
        scale,
        [288.0, 206.0, 310.0, 28.0],
        (graphics::GraphicsPart::HudLayout, graphics::hud_layout(&compact, s, 310.0 * scale.x)),
    );
    at(
        p,
        scale,
        [620.0, 206.0, 255.0, 28.0],
        (graphics::GraphicsPart::RenderScale, graphics::render_scale(&compact, s, 255.0 * scale.x)),
    );

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    at(p,scale,[288.0,252.0,310.0,28.0],crate::ui::display::monitor_button(&compact, &tr("Display Monitor"), 310.0*scale.x));

    // Two checkbox columns matching TGraphicOptionsForm (left x=372, right x=660, y=324/360/396/432).
    #[cfg(not(target_os = "android"))]
    at(
        p,
        scale,
        [372.0, 360.0, 250.0, 24.0],
        (checkbox(&compact, &tr("Windowed Mode"), !s.fullscreen), WindowedMode),
    );
    // Roots shows its Team Colors box at (372, 396) (the form definition, static); STA64's Shadows moves up for it.
    // Fleet Operations 3 and 4 hide their box; STA64 shows it in the same place.
    let team_colors = crate::render::team_colour_option::offered(ctx.data.content.profile());
    if team_colors {
        at(
            p,
            scale,
            [372.0, 396.0, 250.0, 24.0],
            (checkbox(&compact, &tr("Team Colors"), s.team_colors), SettingToggle(TeamColors)),
        );
    }
    at(
        p,
        scale,
        [372.0, if team_colors { 324.0 } else { 396.0 }, 250.0, 24.0],
        (checkbox(&compact, &tr("Shadows"), graphics::shadows(s, info)), SettingToggle(Shadows)),
    );
    // Not where the mounted game has no such window: its rules switch it off, or its layouts give it no panel.
    if ctx.data.cinematic_window {
        at(
            p,
            scale,
            [372.0, 432.0, 250.0, 24.0],
            (checkbox(&compact, &tr("Cinematic Window"), s.cinematic_window), SettingToggle(CinematicWindow)),
        );
    }

    at(
        p,
        scale,
        [660.0, 324.0, 300.0, 24.0],
        (checkbox(&compact, &tr("VSync"), s.vsync), SettingToggle(Vsync)),
    );
    at(
        p,
        scale,
        [660.0, 360.0, 300.0, 24.0],
        (checkbox(&compact, &tr("Bloom"), graphics::bloom(s, info)), SettingToggle(Bloom)),
    );
    at(
        p,
        scale,
        [660.0, 396.0, 300.0, 24.0],
        (checkbox(&compact, &tr("Show FPS"), s.show_fps), SettingToggle(ShowFps)),
    );
    at(
        p,
        scale,
        [660.0, 432.0, 300.0, 24.0],
        (checkbox(&compact, &tr("LCARS UI"), s.lcars_ui), SettingToggle(LcarsUi)),
    );

    // STA64's own, below the form's boxes.
    at(
        p,
        scale,
        [660.0, 468.0, 300.0, 24.0],
        (checkbox(&compact, &tr("Hull Damage"), s.hull_damage), SettingToggle(HullDamage)),
    );

    // Bottom slider matching TGraphicOptionsForm (y = 504 label, y = 540 track, w = 225).
    at(p, scale, [372.0, 504.0, 225.0, 22.0], label(&compact, &tr("Graphics Detail")));
    slider(p, ctx, scale, [360.0, 540.0, 225.0, 28.0], GraphicsDetail);
}

fn sound_page(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2) {
    use SettingKey::*;
    let mut compact = ctx.theme.clone();
    compact.text_size = (16.0 * scale.y).clamp(11.0, ctx.theme.text_size);

    // Vertical slider column inside SoundOptionsBackgroundScreen's centered inner frame
    // (TSoundSettingsForm: labels at x=408, sliders at x=420, width 270; keeps the speaker art clear).
    for (y, key_name, fallback, setting) in [
        (103.0, "music_volume", "Music Volume", MusicVolume),
        (219.0, "voice_volume", "Voice Volume", VoiceVolume),
        (318.0, "effects_volume", "Effects Volume", EffectsVolume),
        (417.0, "button_volume", "Button Volume", ButtonVolume),
        (516.0, "master_volume", "Master Volume", MasterVolume),
    ] {
        let caption = super::cap(ctx, key_name, fallback);
        at(p, scale, [408.0, y, 290.0, 22.0], label(&compact, &caption));
        slider(p, ctx, scale, [420.0, y + 26.0, 270.0, 28.0], setting);
    }

    // Audio sample previews tucked cleanly inside the bottom of the inner frame.
    let btn_theme = scaled_button_theme(ctx, 24.0 * scale.y);
    for (i, (caption, cfg_key, bus)) in [
        ("Effects", "cfgSOUND_EFFECTS_SAMPLE", Bus::Sfx),
        ("Voices", "cfgSOUND_VOICE_SAMPLE", Bus::Voice),
        ("Buttons", "cfgSOUND_BUTTON_SAMPLE", Bus::Ui),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 408.0 + i as f32 * 102.0;
        at(
            p,
            scale,
            [x, 632.0, 96.0, 24.0],
            (
                kit_button(&btn_theme, &tr(caption), 96.0 * scale.x),
                ShellButton::OptionsBack,
                SoundPreview::new(cfg_key, bus),
            ),
        );
    }
}

fn game_page(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2) {
    let mut compact = ctx.theme.clone();
    compact.text_size = (16.0 * scale.y).clamp(11.0, ctx.theme.text_size);

    for (y, key_name, fallback, setting) in [
        (240.0, "mouse_scroll_speed", "Mouse Scroll Speed", SettingKey::MouseScrollSpeed),
        (340.0, "keyboard_scroll_speed", "Keyboard Scroll Speed", SettingKey::KeyboardScrollSpeed),
    ] {
        let caption = super::cap(ctx, key_name, fallback);
        at(p, scale, [408.0, y, 360.0, 24.0], label(&compact, &caption));
        slider(p, ctx, scale, [420.0, y + 32.0, 320.0, 28.0], setting);
    }
    at(p, scale, [420.0, 440.0, 320.0, 24.0], crate::ui::options::intro_switch(&compact, ctx.settings));
    compact.button_h = 30.0 * scale.y;
    let level = crate::ui::options::campaign_level(&compact, ctx.settings, ctx.data.content.profile(), 320.0 * scale.x);
    at(p, scale, [420.0, 480.0, 320.0, 30.0], level);
}

fn controls_page(p: &mut Box_<'_>, ctx: &Ctx, scale: Vec2) {
    let rect = [220.0, 120.0, 760.0, 600.0];
    p.spawn((
        Placed(Slot::OptionsBody),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(rect[0] * scale.x),
            top: Val::Px(rect[1] * scale.y),
            width: Val::Px(rect[2] * scale.x),
            height: Val::Px(rect[3] * scale.y),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(ctx.theme.gap),
            overflow: Overflow::clip(),
            ..default()
        },
    ))
    .with_children(|body| {
        controls::body(body, ctx.theme, ctx.controls, rect[2] * scale.x);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::screens::stock::layout::art_box;
    use crate::frontend::screens::view::ModList;
    use crate::frontend::screens::{ActiveMod, Browse, ListScroll, ScreenData, SelectedMod, SetupDraft};
    use crate::shared::settings::Settings;
    use crate::shared::ui_profile::UiProfile;

    fn test_app(profile: sta_content::Profile, screen: Screen, window: Vec2) -> App {
        test_app_with(profile, screen, window, |_| {})
    }

    fn test_app_with(profile: sta_content::Profile, screen: Screen, window: Vec2, change: impl FnOnce(&mut ScreenData)) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut data = ScreenData::fake();
        let db = sta_content::ContentDb::builder()
            .profile(profile)
            .features(data.content.features().clone())
            .build()
            .unwrap();
        data.content = std::sync::Arc::new(db);
        change(&mut data);
        let theme = crate::ui::theme::Theme::from(UiProfile::from_game(profile));
        let draft = SetupDraft::new(&data);
        let browse = Browse::default();
        let settings = Settings::default();
        let controls = crate::ui::options::controls::ControlsDraft::default();
        let selected = SelectedMod::default();
        let active_mod = ActiveMod::default();
        let scroll = ListScroll::default();
        let ctx = Ctx {
            theme: &theme,
            data: &data,
            strings: None,
            draft: &draft,
            browse: &browse,
            settings: &settings,
            controls: &controls,
            selected: &selected,
            active_mod: &active_mod,
            scroll: &scroll,
            layout: super::super::ScreenLayout::Stock,
            stock_box: super::super::layout::fit_box(window),
            campaigns: None,
            graphics: None,
            editor_maps: &[],
            editor_map_selected: 0,
            admirals_log: false,
        };
        let mut commands = app.world_mut().commands();
        if screen == Screen::ModSelect {
            crate::frontend::screens::mod_manager::spawn(&mut commands, &ctx, None);
        } else {
            super::super::spawn(&mut commands, screen, &ctx, None);
        }
        app.world_mut().flush();
        app
    }

    #[test]
    fn fleet_ops_options_hub_places_five_entries_and_back_inside_4x3_box() {
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            for window in [Vec2::new(1200.0, 900.0), Vec2::new(1920.0, 1080.0), Vec2::new(2560.0, 1080.0)] {
                let mut app = test_app(profile, Screen::Settings, window);
                let box_size = art_box(super::super::layout::fit_box(window));
                let mut placed = app.world_mut().query::<(&Placed, &Node)>();
                let slots: Vec<(Slot, Rect)> = placed
                    .iter(app.world())
                    .map(|(p, n)| {
                        let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) = (n.left, n.top, n.width, n.height) else {
                            panic!("expected Px rect for {:?}", p.0);
                        };
                        (p.0, Rect::new(x, y, x + w, y + h))
                    })
                    .collect();
                assert!(slots.iter().any(|(s, _)| *s == Slot::OptionsTitle), "{profile:?} {window:?}");
                assert!(slots.iter().any(|(s, _)| *s == Slot::OptionsBack), "{profile:?} {window:?}");
                for i in 0..5 {
                    assert!(slots.iter().any(|(s, _)| *s == Slot::OptionsEntry(i)), "missing entry {i}");
                }
                for (slot, r) in &slots {
                    assert!(
                        r.min.x >= -0.5 && r.min.y >= -0.5 && r.max.x <= box_size.x + 0.5 && r.max.y <= box_size.y + 0.5,
                        "{profile:?} {window:?} {slot:?} out of box {box_size:?}: {r:?}"
                    );
                }
                // Entries are stacked vertically with no overlap.
                let mut entries: Vec<Rect> = (0..5)
                    .map(|i| slots.iter().find(|(s, _)| *s == Slot::OptionsEntry(i)).unwrap().1)
                    .collect();
                entries.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
                assert!(entries.windows(2).all(|w| w[0].max.y <= w[1].min.y + 0.5));
            }
        }
    }

    /// Fleet Operations 3 and 4 and Roots show the Team Colors box, unticked by default, and no two boxes share a place.
    #[test]
    fn fleet_operations_and_roots_offer_team_colors() {
        for profile in [sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let mut app = test_app(profile, Screen::SettingsPage(crate::ui::options::OptionsPage::Graphics), Vec2::new(1200.0, 900.0));
            let boxes: Vec<(SettingKey, bool, Entity)> = app.world_mut().query::<(&SettingToggle, &crate::ui::theme::Checkbox, &ChildOf)>()
                .iter(app.world()).map(|(k, c, p)| (k.0, c.on, p.parent())).collect();
            let team: Vec<bool> = boxes.iter().filter(|b| b.0 == crate::shared::settings::SettingKey::TeamColors).map(|b| b.1).collect();
            assert_eq!(team, [false], "{profile:?}");
            let places: Vec<(Val, Val)> = boxes.iter().map(|b| app.world().get::<Node>(b.2).map(|n| (n.left, n.top)).unwrap()).collect();
            for (i, p) in places.iter().enumerate() {
                assert!(!places[..i].contains(p), "{profile:?}: {:?} shares its place", boxes[i].0);
            }
        }
    }

    /// The page shared with the in-game menu and the LCARS interface offers the box in the same games only.
    #[test]
    fn the_shared_graphics_page_offers_team_colors_in_the_same_games() {
        for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
            let mut app = App::new();
            let mut data = ScreenData::fake();
            data.content = std::sync::Arc::new(sta_content::ContentDb::builder().profile(profile).build().unwrap());
            app.insert_resource(data).init_resource::<crate::ui::options::graphics::GraphicsInfo>().add_systems(Update, (super::super::offer_graphics_switches, crate::ui::options::read_graphics_info).chain());
            app.update();
            let info = app.world().resource::<crate::ui::options::graphics::GraphicsInfo>().clone();
            let theme = crate::ui::theme::Theme::from(UiProfile::from_game(profile));
            app.world_mut().commands().spawn(Node::default()).with_children(|p| crate::ui::options::graphics::body(p, &theme, &Settings::default(), &info, 900.0));
            app.world_mut().flush();
            let offered = app.world_mut().query::<&SettingToggle>().iter(app.world()).filter(|k| k.0 == crate::shared::settings::SettingKey::TeamColors).count();
            assert_eq!(offered, usize::from(profile != sta_content::Profile::Sta2Classic), "{profile:?}");
        }
    }

    /// The cinematic window's switch shows only where the mounted game has the window, on every Graphics page; the
    /// Game page has the intro's box in every game.
    #[test]
    fn the_cinematic_window_switch_shows_only_where_the_game_has_the_window() {
        use crate::shared::settings::SettingKey as Key;
        use crate::ui::options::graphics::{GraphicsInfo, body};
        let count = |app: &mut App, key: Key| app.world_mut().query::<&SettingToggle>().iter(app.world()).filter(|k| k.0 == key).count();
        for has in [false, true] {
            for profile in [sta_content::Profile::Sta2Classic, sta_content::Profile::Fo3, sta_content::Profile::FleetOps4, sta_content::Profile::Fo4] {
                let page = |page| test_app_with(profile, Screen::SettingsPage(page), Vec2::new(1200.0, 900.0), |d| d.cinematic_window = has);
                let mut app = page(crate::ui::options::OptionsPage::Graphics);
                assert_eq!(count(&mut app, Key::CinematicWindow), usize::from(has), "{profile:?}");
                let mut app = page(crate::ui::options::OptionsPage::Game);
                assert_eq!(count(&mut app, Key::Intro), 1, "{profile:?}");
            }
            let mut app = App::new();
            let info = GraphicsInfo { cinematic_window: has, ..default() };
            let theme = crate::ui::theme::Theme::from(UiProfile::Armada2);
            app.world_mut().commands().spawn(Node::default()).with_children(|p| body(p, &theme, &Settings::default(), &info, 900.0));
            app.world_mut().flush();
            assert_eq!(count(&mut app, Key::CinematicWindow), usize::from(has));
        }
    }

    #[test]
    fn fleet_ops_options_pages_and_mod_loader_spawn_their_controls() {
        let mut gfx = test_app(sta_content::Profile::Fo4, Screen::SettingsPage(crate::ui::options::OptionsPage::Graphics), Vec2::new(1200.0, 900.0));
        let parts: Vec<crate::ui::options::graphics::GraphicsPart> = gfx.world_mut().query::<&crate::ui::options::graphics::GraphicsPart>().iter(gfx.world()).copied().collect();
        assert!(parts.contains(&crate::ui::options::graphics::GraphicsPart::DisplayDevice));
        assert!(parts.contains(&crate::ui::options::graphics::GraphicsPart::AntiAliasing));
        assert!(parts.contains(&crate::ui::options::graphics::GraphicsPart::HudLayout));
        assert!(parts.contains(&crate::ui::options::graphics::GraphicsPart::RenderScale));

        let mut snd = test_app(sta_content::Profile::Fo4, Screen::SettingsPage(crate::ui::options::OptionsPage::Sound), Vec2::new(1200.0, 900.0));
        let sliders: Vec<SettingKey> = snd.world_mut().query::<&SettingSlider>().iter(snd.world()).map(|s| s.0).collect();
        assert!(sliders.contains(&crate::shared::settings::SettingKey::MusicVolume));
        assert!(sliders.contains(&crate::shared::settings::SettingKey::VoiceVolume));
        assert!(sliders.contains(&crate::shared::settings::SettingKey::EffectsVolume));
        assert!(sliders.contains(&crate::shared::settings::SettingKey::ButtonVolume));
        assert!(sliders.contains(&crate::shared::settings::SettingKey::MasterVolume));

        let mut game = test_app(sta_content::Profile::Fo4, Screen::SettingsPage(crate::ui::options::OptionsPage::Game), Vec2::new(1200.0, 900.0));
        let gsliders: Vec<SettingKey> = game.world_mut().query::<&SettingSlider>().iter(game.world()).map(|s| s.0).collect();
        assert!(gsliders.contains(&crate::shared::settings::SettingKey::MouseScrollSpeed));
        assert!(gsliders.contains(&crate::shared::settings::SettingKey::KeyboardScrollSpeed));

        let mut mods = test_app(sta_content::Profile::Fo4, Screen::ModSelect, Vec2::new(1200.0, 900.0));
        assert!(mods.world_mut().query::<&super::super::StockBoxNode>().iter(mods.world()).next().is_some());
        assert!(mods.world_mut().query::<&ModList>().iter(mods.world()).next().is_some());
        assert!(mods.world_mut().query::<&Act>().iter(mods.world()).any(|a| *a == Act::Goto(Screen::Settings)));
    }
}
