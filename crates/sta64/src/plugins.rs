//! Which plugins run in which mode (docs/WORKPLAN.md S10).
//!
//! Append-only: each package adds one `app.add_plugins(...)` line at the end
//! of its lane's block. On a rebase conflict, keep both lines. Render, UI and
//! audio plugins only run when the mode has a window; `--sim-only` adds none
//! of them.
//!
//! The map view and the model viewer are added here by mode; `main.rs` inserts
//! the resources they read first.

use bevy::prelude::*;

use crate::app::{LaunchConfig, configure_sets};
use crate::clock::AnimClock;
use crate::input::InputPlugin;
use crate::map::MapPlugin;
use crate::render::units::UnitsRenderPlugin;
use crate::sim_link::SimLinkPlugin;
use crate::viewer::ViewerPlugin;

/// Add every lane's plugins for the launch mode, and order the sets.
pub fn add_plugins(app: &mut App, cfg: &LaunchConfig) {
    configure_sets(app);
    // Steps the sim once something inserts a `SimLink`; idle until then.
    app.insert_resource(AnimClock::new(cfg.clock_mode(), 0)).add_plugins(SimLinkPlugin);

    // The map view or the model viewer, chosen by the flags as before the bench
    // flags existed (they do nothing yet): `--map --headless` still opens the map.
    // The front end (INT-M4) runs the map view behind its loading screen: a match
    // is a skirmish the setup screen asked for.
    let front_end = cfg.mode() == crate::app::Mode::FrontEnd;
    if front_end {
        app.add_plugins(crate::game::flow::FlowPlugin);
    }
    // A windowed `--scene` match (docs/TESTBENCH.md "Scenes") plays like a skirmish:
    // the map view, its HUD, input and the match flow, not the headless bench's.
    let map_view = cfg.map.is_some() || front_end || cfg.windowed_scene();
    if map_view {
        app.add_plugins(MapPlugin);
        // The map's ships; the map view is always windowed, so not gated below.
        app.add_plugins(UnitsRenderPlugin);
        app.add_plugins(crate::render::overlays::OverlaysPlugin);
        // The F11 debug mode's path overlay; idle while the debug mode is off.
        app.add_plugins(crate::render::path_debug::PathDebugPlugin);
        app.add_plugins(crate::render::fx::FxMaterialsPlugin);
        app.add_plugins(crate::render::fx::weapons::WeaponFxPlugin);
        app.add_plugins(crate::render::fx::specials::SpecialsFxPlugin);
        app.add_plugins(crate::render::fx::impacts::ImpactFxPlugin);
        // Inert until a `FogBounds` and a `LocalPlayer` exist.
        app.add_plugins(crate::render::fog::FogPlugin);
        // The original's map grid (#1033); both looks draw it.
        app.add_plugins(crate::render::map_grid::MapGridPlugin);
        app.add_plugins(crate::render::fx::persistent_shields::PersistentShieldsPlugin);
        app.add_plugins(crate::render::build_visuals::BuildVisualsPlugin);
        // The Armada I stock HUD's action camera; idle until the HUD shows its picture.
        app.add_plugins(crate::render::action_camera::ActionCameraPlugin);
    } else if cfg.ui_gallery {
        app.add_plugins(crate::ui::theme::GalleryPlugin);
    } else {
        app.add_plugins(ViewerPlugin);
    }

    // input — one line per package, append inside your lane's block
    if map_view {
        app.add_plugins(InputPlugin);
        app.add_plugins(crate::cheats::CheatsPlugin);
    }

    // UI-30: scripted camera shots from mission presentation requests
    if map_view {
        app.add_plugins(crate::input::camera_cinematic::CinematicCameraPlugin);
    }

    // bench —
    // TOOL-14 playtest capture (Ctrl+F12 in a match)
    if map_view {
        app.add_plugins(crate::capture::CapturePlugin);
        app.add_plugins(crate::screenshot::ScreenshotPlugin);
        // UI-55 save and load path
        app.add_plugins(crate::save::SavePlugin);
    }

    // game — the match flow (INT-M3)
    if cfg.skirmish || front_end || cfg.windowed_scene() {
        app.add_plugins(crate::game::GamePlugin);
    }

    if cfg.mode().has_window() {
        // render —
        app.add_plugins((crate::render::hulls::HullPlugin, crate::render::appearance::AppearancePlugin, crate::render::decals::DecalsPlugin));
        // RND-15: the Key's shadow map for the nebulae's gas and the hulls
        app.add_plugins(crate::render::shadows::ShadowPlugin);
        app.add_plugins(crate::render::post::PostFxPlugin::from_cfg(cfg));
        // RND-07 cull distances and marks, RND-22 render profile, RND-28 developer shader shadowing
        app.add_plugins((crate::render::cull::CullPlugin, crate::render::profile::ProfilePlugin, crate::render::shader_shadow::ShaderShadowPlugin));

        // `--wireframe`: models as lines (debug and promo renders); nothing is added without it.
        if let Some(view) = crate::render::wireframe::WireframeView::from_cfg(cfg) {
            app.add_plugins(crate::render::wireframe::WireframeViewPlugin(view));
        }

        // ui —
        app.add_plugins(crate::ui::theme::ThemePlugin);
        // P12-D: the button borders' colours from the install's shared button ODF, and their tint by state.
        app.add_plugins(crate::ui::hud::button_border::ButtonBorderPlugin);
        // The standard buttons' face colours from the same file, by state.
        app.add_plugins(crate::ui::hud::button_face::ButtonFacePlugin);
        if map_view {
            app.add_plugins(crate::editor::EditorPlugin);
        }
        app.insert_resource(crate::ui::profile::UiPreference { lcars: cfg.lcars_ui })
            .add_plugins(crate::ui::profile::UiProfilePlugin);
        app.add_plugins(crate::ui::notices::NoticePlugin);
        // UI-43: the install's own mouse cursors in place of the OS cursor.
        app.add_plugins(crate::ui::cursor::CursorPlugin);
        // UI-30: titles, fades, the objectives panel and the replies for mission presentation.
        app.add_plugins(crate::ui::presentation::PresentationPlugin);
        // Armada I: a mission's bridge movie plays in the bridge scene (the cineractive view has no HUD).
        app.add_plugins(crate::ui::bridge_scene::BridgeScenePlugin);
        if front_end {
            // INT-M4: the front end's screens over the menu scene, the loading screen.
            app.add_plugins(crate::frontend::scene::MenuScenePlugin);
            app.add_plugins(crate::frontend::screens::ScreensPlugin);
            app.world_mut().resource_mut::<crate::shared::settings::Settings>().lcars_ui = cfg.lcars_ui;
            app.add_plugins((crate::frontend::loading::LoadingPlugin, crate::frontend::deployment::DeploymentPlugin));
        }
        if cfg.skirmish || front_end || cfg.windowed_scene() {
            // INT-M3: the HUD (with the radar) for the local seat's race (`game::apply_race`
            // sets its layout), and the match's result.
            app.add_plugins(crate::ui::hud::HudPlugin);
            // UI-34: Esc opens the in-game menu over the match (Resume, Options, Exit, Quit).
            app.add_plugins(crate::ui::ingame_menu::InGameMenuPlugin);
            // UI-56: the Save and Load screens (in-game menu entries; the front end's Load game).
            app.add_plugins(crate::ui::save_menu::SaveMenuPlugin);
            app.add_plugins(crate::ui::admirals_log::AdmiralsLogPlugin);
        }

        // audio —
        app.add_plugins(crate::audio::AudioPlugin { mode: cfg.mode() });
        // CON-10: real sounds in place of the stub resolver.
        if let Some(r) = cfg.install_root.as_deref().and_then(|root| crate::audio::BankResolver::mount(root, cfg.active_mod.as_deref())) {
            app.insert_resource(r.ui_sounds());
            app.insert_resource(crate::audio::Resolver(Box::new(r)));
        }
        // MED-03 movie playback; MED-05 the intro movies before the front end.
        app.add_plugins(crate::media::MediaPlugin);
        if front_end {
            app.world_mut().resource_mut::<crate::shared::settings::Settings>().intro = !cfg.nointro;
            app.add_plugins(crate::media::IntroPlugin);
        }
        // UI-29: the player's saved settings, over the resources above (after them).
        app.add_plugins(crate::ui::settings::SettingsPlugin::from_cfg(cfg));
        app.add_plugins(crate::ui::display::DisplayPlugin);
        app.add_plugins(crate::ui::graphics::GraphicsPlugin);
        if cfg.skirmish || cfg.windowed_scene() {
            // A match: calm and battle music of the local race (set by `game::apply_race`),
            // not the viewer's silence.
            app.insert_resource(crate::audio::MusicContext::Game);
        }
        // The footage event log (docs/FOOTAGE_LOG.md): a read-only observer, only when asked for.
        if let Some(spec) = crate::footage::requested(cfg) {
            app.add_plugins(crate::footage::FootagePlugin::from_cfg(spec, cfg));
        }
    }
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
