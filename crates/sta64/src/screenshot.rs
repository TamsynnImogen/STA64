//! The screen-picture keys: the game window as drawn, or without the HUD, as a PNG in STA64's own user folder
//! (`<data>/sta64/screenshots`), never in an install. Only the game's own picture is taken, not the desktop.

use std::path::{Path, PathBuf};

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::PrimaryWindow;

use crate::shared::i18n::trf;
use crate::shared::keys::{Action, BuildKeys, KeyBindings};
use crate::shared::notices::{Notice, Severity};
use crate::sim_link::ContentRes;
use crate::ui::hud::hide::HideForPicture;

/// Overrides the folder (tests).
#[derive(Resource, Debug, Clone)]
pub struct ScreenshotDir(pub PathBuf);

/// A name in `dir` for a picture taken at `unix` that no file has and that is not `last` (whose file may still be
/// being written).
fn free_name(dir: &Path, unix: u64, last: Option<&Path>) -> PathBuf {
    let stamp = sta_bench::capture::stamp(unix);
    (1u32..).map(|n| dir.join(if n == 1 { format!("{stamp}.png") } else { format!("{stamp}-{n}.png") }))
        .find(|path| last != Some(path) && !path.exists()).expect("a free number")
}

#[allow(clippy::too_many_arguments)]
fn screenshot_keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<KeyBindings>,
    build: Option<Res<BuildKeys>>,
    content: Res<ContentRes>,
    dir: Option<Res<ScreenshotDir>>,
    window: Query<(), With<PrimaryWindow>>,
    hide: Option<ResMut<HideForPicture>>,
    mut notices: MessageWriter<Notice>,
    mut last: Local<Option<PathBuf>>,
) {
    let profile = content.0.profile();
    let fires = |action| bindings.game_just_pressed(action, profile, &keys) && !build.as_deref().is_some_and(|build| build.take(action, &bindings, profile));
    let (with_hud, clean) = (fires(Action::Screenshot), fires(Action::CleanScreenshot));
    if !(with_hud || clean) || window.is_empty() {
        return;
    }
    let Some(dir) = dir.map(|dir| dir.0.clone()).or_else(|| Some(crate::shared::user_dirs::data_dir()?.join("screenshots"))) else { return };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        notices.write(Notice::new(Severity::Bad, trf("The screen picture could not be saved: {0}", &[&e.to_string()])));
        return;
    }
    let path = free_name(&dir, sta_bench::capture::now_unix(), last.as_deref());
    if clean && let Some(mut hide) = hide {
        hide.0 = true;
    }
    notices.write(Notice::new(Severity::Good, trf("Screen picture: {0}", &[&path.display().to_string()])));
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone()));
    *last = Some(path);
}

pub struct ScreenshotPlugin;

impl Plugin for ScreenshotPlugin {
    fn build(&self, app: &mut App) {
        // Also over the menu, in a pause and in a cutscene: nothing in the match changes.
        app.add_message::<Notice>().add_systems(
            Update,
            screenshot_keys
                .in_set(crate::app::GameSet::Ui)
                .in_set(crate::app::UiStep::Capture)
                .run_if(resource_exists::<ContentRes>)
                .run_if(resource_exists::<KeyBindings>)
                .run_if(crate::shared::text_entry::game_input_free)
                .run_if(not(resource_exists::<crate::frontend::scene::MenuScene>)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_never_takes_another_ones_name() {
        let dir = folder("name");
        let first = free_name(&dir, 0, None);
        let second = free_name(&dir, 0, Some(&first));
        assert_ne!(first, second);
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(free_name(&dir, 0, None), second);
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sta64-screenshot-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The keys write into the folder of STA64's they are given and ask for the HUD to go only for the clean one.
    #[test]
    fn the_keys_ask_for_a_picture() {
        let dir = folder("keys");
        let mut bindings = KeyBindings::default();
        bindings.rebind(Action::Screenshot, KeyCode::KeyJ);
        bindings.rebind(Action::CleanScreenshot, KeyCode::KeyL);
        let mut app = App::new();
        app.add_message::<Notice>()
            .init_resource::<ButtonInput<KeyCode>>().init_resource::<HideForPicture>()
            .insert_resource(bindings)
            .insert_resource(ScreenshotDir(dir.join("screenshots")))
            .insert_resource(ContentRes(std::sync::Arc::new(sta_content::ContentDb::from_defs(Vec::new(), Vec::new()))))
            .add_systems(Update, screenshot_keys);
        app.world_mut().spawn(PrimaryWindow);
        for (key, pictures, clean) in [(KeyCode::KeyI, 0, false), (KeyCode::KeyJ, 1, false), (KeyCode::KeyL, 2, true)] {
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
            app.update();
            app.world_mut().resource_mut::<ButtonInput<KeyCode>>().clear();
            assert_eq!(app.world_mut().query::<&Screenshot>().iter(app.world()).count(), pictures);
            assert_eq!(app.world().resource::<HideForPicture>().0, clean);
        }
        assert!(dir.join("screenshots").is_dir());
    }
}
