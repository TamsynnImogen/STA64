//! The screens in the bench's headless frames (`--headless --frames`), for the
//! GPU frame test: an environment switch, not a flag (`app.rs` is INT-M3's).
//!
//! - `STA64_UI_SCREEN=<name>`: draw that screen over the bench's frame, on
//!   [`ScreenData::fake`]: `main`, `single`, `setup`, `advanced`, `map`, `settings`,
//!   `graphics`, `sound`, `game`, `controls`, `mods`, `ingame-menu`, `ingame-confirm`,
//!   `save`, `load`, `save-confirm`.
//! - `STA64_UI_MAP=<stem>`: show that installed map's preview and the mounted
//!   palette on the setup frame.
//!
//! The screen's root is printed once as a `screen:` line.

use bevy::camera::RenderTarget;
use bevy::prelude::*;

use super::{MapEntry, Screen, ScreenData, ScreenRoot, ScreensConfig, ScreensPlugin};
use crate::ui::{options::OptionsPage, shell_layout::ScreensCamera};
use crate::app::{AppState, GameSet};
use crate::ui::ingame_menu::InGameMenuPlugin;
use crate::shared::run::{InGameMenu, MenuPage};
use crate::ui::save_menu::{Ask, Entry, SaveMenuPlugin, SaveMode, SaveScreen};

/// Which UI screen or overlay `STA64_UI_SCREEN` requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Frontend(Screen),
    InGameMenu(MenuPage),
    SaveScreen { mode: SaveMode, confirm: bool },
}

/// The screen or overlay `STA64_UI_SCREEN` names.
pub fn requested() -> Option<Target> {
    parse_target(std::env::var("STA64_UI_SCREEN").ok()?.trim())
}

pub fn parse(name: &str) -> Option<Screen> {
    Some(match name {
        "main" => Screen::Main,
        "single" => Screen::SinglePlayer,
        "missions" => Screen::Missions,
        "setup" => Screen::Setup,
        "advanced" => Screen::Advanced,
        "map" => Screen::MapSelect,
        "settings" => Screen::Settings,
        "graphics" => Screen::SettingsPage(OptionsPage::Graphics),
        "sound" => Screen::SettingsPage(OptionsPage::Sound),
        "game" => Screen::SettingsPage(OptionsPage::Game),
        "controls" => Screen::SettingsPage(OptionsPage::Controls),
        "mods" => Screen::ModSelect,
        _ => return None,
    })
}

pub fn parse_target(name: &str) -> Option<Target> {
    if let Some(screen) = parse(name) {
        return Some(Target::Frontend(screen));
    }
    Some(match name {
        "ingame-menu" => Target::InGameMenu(MenuPage::Main),
        "ingame-confirm" => Target::InGameMenu(MenuPage::ConfirmExit),
        "ingame-options" => Target::InGameMenu(MenuPage::Options),
        "save" => Target::SaveScreen { mode: SaveMode::Save, confirm: false },
        "load" => Target::SaveScreen { mode: SaveMode::Load, confirm: false },
        "save-confirm" => Target::SaveScreen { mode: SaveMode::Save, confirm: true },
        _ => return None,
    })
}

/// Add the screens or in-mission overlay to a frame run: a 2D camera into the capture image
/// `target`, the UI scaled to the 1080-unit screen.
pub fn add_overlay(app: &mut App, what: Target, target: Handle<Image>, frame_size: (u32, u32), cfg: &crate::app::LaunchConfig) {
    let (frame_width, frame_height) = frame_size;
    let scale = frame_height as f32 / 1080.0;
    let stock_box = super::stock::layout::fit_box(Vec2::new(frame_width as f32 / scale, frame_height as f32 / scale));
    app.insert_resource(UiScale(scale))
        .insert_resource(crate::ui::shell_layout::StockBox(stock_box))
        .insert_resource(FrameInstallRoot(cfg.install_root.clone(), cfg.active_mod.clone()))
        .add_systems(PreStartup, use_installed_preview_fixture)
        .add_systems(Startup, move |mut commands: Commands| {
            let cam = commands
                .spawn((Camera2d, Camera { order: 1, clear_color: ClearColorConfig::None, ..default() }, RenderTarget::from(target.clone()), Msaa::Off))
                .id();
            commands.insert_resource(ScreensCamera(cam));
        });
    match what {
        Target::Frontend(screen) => {
            let mut data = ScreenData::fake();
            if screen == Screen::ModSelect && let Some(root) = &cfg.install_root {
                data.mods = ScreenData::mods_in(root).0;
                data.base_name = root.file_name().map(|name| name.to_string_lossy().into_owned());
                let folder = cfg.active_mod.clone();
                let mod_row = folder.as_deref().and_then(|name| data.mods.iter().position(|m| m.folder.eq_ignore_ascii_case(name))).map_or(0, |index| index + 1);
                app.insert_resource(super::ActiveMod(folder.clone()))
                    .insert_resource(super::SelectedMod(folder))
                    .insert_resource(super::Browse { mod_row, ..default() });
            }
            app.insert_resource(data)
                .insert_resource(ScreensConfig { own_camera: false, fit_scale: false, start: screen, ..default() })
                .insert_state(AppState::FrontEnd)
                .add_plugins(ScreensPlugin)
                .add_systems(Update, announce.in_set(GameSet::Ui));
        }
        Target::InGameMenu(page) => {
            app.insert_resource(ScreenData::fake())
                .insert_state(AppState::InGame)
                .add_plugins(InGameMenuPlugin)
                .insert_resource(InGameMenu { open: true, page });
        }
        Target::SaveScreen { mode, confirm } => {
            let entries = vec![Entry {
                file_name: "sample.stasave".into(),
                path: std::path::PathBuf::from("sample.stasave"),
                header: None,
                refusal: None,
            }];
            let ask = confirm.then(|| Ask::Overwrite {
                file: "sample.stasave".into(),
                description: "Sample Save".into(),
            });
            app.insert_resource(ScreenData::fake())
                .insert_state(AppState::InGame)
                .add_plugins(SaveMenuPlugin)
                .insert_resource(SaveScreen {
                    open: true,
                    mode,
                    origin: Some(AppState::InGame),
                    entries,
                    selected: Some(0),
                    ask,
                    name: "Sample Save".into(),
                    ..default()
                });
        }
    }
}

#[derive(Resource)]
struct FrameInstallRoot(Option<std::path::PathBuf>, Option<String>);

fn use_installed_preview_fixture(
    mut commands: Commands,
    mounted: Option<Res<crate::shared::mounted::Mounted>>,
    mut data: Option<ResMut<ScreenData>>,
    install: Option<Res<FrameInstallRoot>>,
) {
    let Some(mounted) = mounted else { return };
    let profile = crate::ui::profile::resolve_profile(Some(&mounted.0), Default::default(), &Default::default());
    commands.insert_resource(crate::ui::theme::Theme::from(profile));
    commands.insert_resource(profile);
    commands.insert_resource(crate::shared::i18n::Strings::load(&mounted.0, "english"));
    let Some(data) = data.as_deref_mut() else { return };
    let game = sta_content::Profile::detect(&mounted.0);
    if data.content.profile() != game {
        let mut b = sta_content::ContentDb::builder()
            .profile(game)
            .features(data.content.features().clone());
        for w in data.content.weapons() {
            b = b.weapon(w.clone());
        }
        for u in data.content.units() {
            b = b.unit(u.clone());
        }
        if let Ok(db) = b.build() {
            data.content = std::sync::Arc::new(db);
        }
    }
    data.colours = crate::shared::team_colours::TeamColours::load(&mounted.0);
    data.base_version = ScreenData::version_in(&mounted.0);
    let cfg = sta_content::layered::cfg_h(&mounted.0, "RTS_CFG.h");
    data.single_player = ScreenData::single_player_control(game, cfg.as_ref());
    if matches!(std::env::var("STA64_UI_SCREEN").ok().as_deref(), Some("missions" | "single"))
        && let Some(install) = install.as_deref()
        && let Some((mut cs, _)) = crate::game::mission_host::load_campaigns_in(
            &mounted.0,
            install.0.as_deref(),
            install.1.as_deref(),
            |_| crate::frontend::campaign::ProgressStore::none(),
        )
    {
        if let Some(first) = cs.book.campaigns.first() {
            cs.campaign = Some(first.id.clone());
        }
        commands.insert_resource(cs);
    }
    let Ok(stem) = std::env::var("STA64_UI_MAP") else { return };
    let Some(Ok(bytes)) = mounted.0.read(&format!("bzn/{stem}.bzn")) else { return };
    let Ok(source) = sta_bzn::parse(&bytes) else { return };
    let (mut map, _) = sta_content::MapDef::from_bzn(&source, &data.content);
    map.name = stem;
    let strings = sta_content::StringTable::load(&mounted.0);
    data.maps = vec![MapEntry::localized(map, &strings)];
}

fn announce(roots: Query<&ScreenRoot, Added<ScreenRoot>>) {
    for r in &roots {
        println!("screen: {:?}", r.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_target_covers_frontend_options_and_in_mission_screens() {
        for name in [
            "main", "single", "setup", "advanced", "map", "settings",
            "graphics", "sound", "game", "controls", "mods",
            "ingame-menu", "ingame-confirm", "ingame-options", "save", "load", "save-confirm",
        ] {
            assert!(parse_target(name).is_some(), "missing frame target {name:?}");
        }
        assert!(parse_target("unknown").is_none());
    }
}
