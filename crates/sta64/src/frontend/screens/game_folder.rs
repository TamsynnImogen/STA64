//! The Game data folder screen: browse to a folder that holds an Armada game and keep it
//! as the settings file's `game_folder`. A launch with no `--install-root` and no game
//! beside the executable (on Android, in the app's own storage) loads that folder
//! ([`crate::platform::launch_install`]). The front end opens here by itself when the
//! launch found no game; the Options screens have an entry for it.
//!
//! The content a launch mounts sets up much more than the menus (profile, render
//! tables, sound), so a new folder takes effect on the next start: the desktop starts
//! itself again; Android, which cannot, closes and is opened again by the player.
//!
//! On Android the folder lies in shared storage, which needs "All files access"
//! ([`crate::platform::android_storage`]); the screen asks for it.

use std::path::{Path, PathBuf};

use bevy::ecs::spawn::SpawnWith;
use bevy::prelude::*;
use bevy::ui::UiTargetCamera;
use bevy::window::AppLifecycle;

use super::view::{ScreenRoot, bounded_list};
use super::{ListScroll, Screen, ScreensCamera, Settings};
use crate::app::AppState;
use crate::ui::i18n::tr;
use crate::ui::theme::{ButtonClicked, ListSelected, Theme, button, disabled_button, kit_panel, label};

/// Seconds between two picks of one row that open it (a double click or tap).
const DOUBLE_PICK: f64 = 0.45;

/// One row of the list: a folder to open.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    label: String,
    path: PathBuf,
}

/// What the screen shows: the folder open (`None`: the places to start from), its
/// subfolders and the pick.
#[derive(Resource, Debug, Default)]
pub struct FolderBrowser {
    dir: Option<PathBuf>,
    rows: Vec<Row>,
    selected: Option<usize>,
    /// The open folder holds a game.
    game_here: bool,
    status: String,
    /// The folder was kept: the screen offers the restart.
    saved: bool,
    /// Android: the app may read shared storage.
    access: bool,
}

/// What a button on this screen does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderAct {
    Open,
    Up,
    Places,
    Use,
    Restart,
    AllowAccess,
    Back,
}

/// The screen's list.
#[derive(Component, Debug, Clone, Copy)]
pub struct FolderList;

/// The folders to start from: the picked folder, the executable's, home and the drives
/// (on Android the shared storage and the app's own folder there).
fn places(settings: &Settings) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |label: String, path: PathBuf| {
        if path.is_dir() && !rows.iter().any(|r: &Row| r.path == path) {
            rows.push(Row { label, path });
        }
    };
    if !settings.game_folder.trim().is_empty() {
        let path = PathBuf::from(settings.game_folder.trim());
        add(format!("{}  ({})", tr("Picked folder"), path.display()), path);
    }
    #[cfg(target_os = "android")]
    {
        let shared = PathBuf::from(crate::platform::android_storage::SHARED_STORAGE);
        add(tr("Device storage"), shared);
        if let Ok(volumes) = std::fs::read_dir("/storage") {
            for v in volumes.flatten() {
                let name = v.file_name().to_string_lossy().into_owned();
                if name != "emulated" && name != "self" {
                    add(format!("{}  ({name})", tr("Storage card")), v.path());
                }
            }
        }
        if let Some(own) = bevy::android::ANDROID_APP.get().and_then(|app| app.external_data_path()) {
            let _ = std::fs::create_dir_all(&own);
            add(format!("{}  ({})", tr("STA64's own folder"), own.display()), own);
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        if let Some(exe) = crate::platform::default_install_root() {
            add(format!("{}  ({})", tr("STA64's folder"), exe.display()), exe);
        }
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            let home = PathBuf::from(home);
            add(format!("{}  ({})", tr("Home"), home.display()), home);
        }
        if cfg!(windows) {
            for letter in b'A'..=b'Z' {
                let drive = PathBuf::from(format!("{}:\\", letter as char));
                add(drive.display().to_string(), drive);
            }
        } else {
            add("/".into(), PathBuf::from("/"));
        }
    }
    rows
}

/// The subfolders of `dir`, sorted, hidden ones left out; one that holds a game is marked.
fn subfolders(dir: &Path) -> std::io::Result<Vec<Row>> {
    let mut rows: Vec<Row> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (!name.starts_with('.')).then(|| {
                let path = e.path();
                let label = if sta_vfs::game_in_folder(&path).is_some() { format!("{name}   [{}]", tr("game")) } else { name };
                Row { label, path }
            })
        })
        .collect();
    rows.sort_by_key(|r| r.label.to_lowercase());
    Ok(rows)
}

impl FolderBrowser {
    fn show(&mut self, dir: Option<PathBuf>, settings: &Settings) {
        self.access = storage_access();
        self.saved = false;
        self.selected = None;
        self.game_here = false;
        self.status.clear();
        match &dir {
            None => self.rows = places(settings),
            Some(d) => match subfolders(d) {
                Ok(rows) => {
                    self.rows = rows;
                    self.game_here = sta_vfs::game_in_folder(d).is_some();
                }
                Err(e) => {
                    self.rows = Vec::new();
                    self.status = format!("{}: {e}", tr("Cannot read this folder"));
                }
            },
        }
        if !self.rows.is_empty() {
            self.selected = Some(0);
        }
        self.dir = dir;
    }

    fn open_selected(&mut self, settings: &Settings) {
        if let Some(row) = self.selected.and_then(|i| self.rows.get(i)) {
            let path = row.path.clone();
            self.show(Some(path), settings);
        }
    }
}

fn storage_access() -> bool {
    #[cfg(target_os = "android")]
    return crate::platform::android_storage::has_access();
    #[cfg(not(target_os = "android"))]
    true
}

/// Opening the screen starts at the picked folder, else the places list.
pub(super) fn enter(mut browser: ResMut<FolderBrowser>, settings: Res<Settings>, mut scroll: ResMut<ListScroll>) {
    let picked = PathBuf::from(settings.game_folder.trim());
    let start = (!settings.game_folder.trim().is_empty() && picked.is_dir()).then_some(picked);
    browser.show(start, &settings);
    scroll.offset = 0.0;
}

/// Coming back from Android's settings page: read the access and the folder again.
pub(super) fn on_resume(mut lifecycle: MessageReader<AppLifecycle>, mut browser: ResMut<FolderBrowser>, settings: Res<Settings>) {
    if lifecycle.read().any(|m| matches!(m, AppLifecycle::WillResume | AppLifecycle::Running)) && !browser.saved {
        let dir = browser.dir.clone();
        let selected = browser.selected;
        browser.show(dir, &settings);
        browser.selected = selected.filter(|&i| i < browser.rows.len()).or(browser.selected);
    }
}

pub(super) fn on_lists(mut picks: MessageReader<ListSelected>, lists: Query<(), With<FolderList>>, mut browser: ResMut<FolderBrowser>, settings: Res<Settings>, time: Res<Time<Real>>, mut last: Local<Option<(usize, f64)>>, mut scroll: ResMut<ListScroll>) {
    for p in picks.read() {
        if !lists.contains(p.list) {
            continue;
        }
        let now = time.elapsed_secs_f64();
        if last.is_some_and(|(i, at)| i == p.index && now - at < DOUBLE_PICK) {
            *last = None;
            browser.selected = Some(p.index);
            browser.open_selected(&settings);
            scroll.offset = 0.0;
        } else {
            *last = Some((p.index, now));
            browser.selected = Some(p.index);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn on_buttons(
    mut clicks: MessageReader<ButtonClicked>,
    acts: Query<&FolderAct>,
    keys: Res<ButtonInput<KeyCode>>,
    mut browser: ResMut<FolderBrowser>,
    mut settings: ResMut<Settings>,
    mut next: ResMut<NextState<Screen>>,
    mut scroll: ResMut<ListScroll>,
    mut exit: MessageWriter<AppExit>,
) {
    let mut pressed: Vec<FolderAct> = clicks.read().filter_map(|c| acts.get(c.0).ok().copied()).collect();
    if keys.just_pressed(KeyCode::Escape) {
        pressed.push(FolderAct::Back);
    }
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        pressed.push(FolderAct::Open);
    }
    if keys.just_pressed(KeyCode::Backspace) {
        pressed.push(FolderAct::Up);
    }
    if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::ArrowUp) {
        let last = browser.rows.len().saturating_sub(1);
        let cur = browser.selected.unwrap_or(0);
        browser.selected = Some(if keys.just_pressed(KeyCode::ArrowDown) { (cur + 1).min(last) } else { cur.saturating_sub(1) });
    }
    for act in pressed {
        match act {
            FolderAct::Open => {
                browser.open_selected(&settings);
                scroll.offset = 0.0;
            }
            FolderAct::Up => {
                let up = browser.dir.as_deref().and_then(Path::parent).map(Path::to_path_buf);
                browser.show(up, &settings);
                scroll.offset = 0.0;
            }
            FolderAct::Places => {
                browser.show(None, &settings);
                scroll.offset = 0.0;
            }
            FolderAct::Use => {
                let Some(dir) = browser.dir.clone() else { continue };
                if sta_vfs::game_in_folder(&dir).is_none() {
                    browser.status = tr("No Armada game found in this folder. Open the folder that holds the game (with its Data folder or game files).");
                    continue;
                }
                settings.game_folder = dir.display().to_string();
                match save_now(&settings) {
                    Ok(()) => {
                        browser.saved = true;
                        browser.status = restart_note(&dir);
                    }
                    Err(e) => browser.status = format!("{}: {e}", tr("Cannot save the settings")),
                }
            }
            FolderAct::Restart => {
                restart();
                exit.write(AppExit::Success);
            }
            FolderAct::AllowAccess => {
                #[cfg(target_os = "android")]
                if !crate::platform::android_storage::request_access() {
                    browser.status = tr("Could not open the permission page. Allow \"All files access\" for STA64 in the system settings.");
                }
            }
            FolderAct::Back => next.set(Screen::Settings),
        }
    }
}

/// What the screen says once a folder is kept.
fn restart_note(dir: &Path) -> String {
    let beside = crate::platform::default_install_root().filter(|d| d.as_path() != dir).and_then(|d| sta_vfs::game_in_folder(&d));
    let mut note = if cfg!(target_os = "android") {
        tr("Game folder saved. Close STA64 and open it again to load it.")
    } else {
        tr("Game folder saved. Restart STA64 to load it.")
    };
    if beside.is_some() && !cfg!(target_os = "android") {
        note.push(' ');
        note.push_str(&tr("A game next to STA64 itself still comes first; this folder is used when there is none."));
    }
    note
}

/// Write the setting at once: the restart reads the file before the usual delayed save.
fn save_now(settings: &Settings) -> Result<(), String> {
    let dir = crate::platform::config_dir().ok_or_else(|| tr("No per-user config folder is available"))?;
    let file = dir.join(crate::ui::settings::FILE_NAME);
    let (mut stored, _, _) = crate::ui::settings::load(&file);
    stored.settings.game_folder.clone_from(&settings.game_folder);
    crate::ui::settings::write_atomic(&file, &stored.to_text()).map_err(|e| e.to_string())
}

/// Start STA64 again with the same arguments, less the install and mod: the new one
/// finds the kept folder. On Android the process only ends; the player opens it again.
fn restart() {
    #[cfg(not(target_os = "android"))]
    if let Ok(exe) = std::env::current_exe() {
        let mut args = std::env::args().skip(1).peekable();
        let mut kept = Vec::new();
        while let Some(a) = args.next() {
            if a == "--install-root" || a == "--mod" {
                args.next_if(|v| !v.starts_with("--"));
            } else {
                kept.push(a);
            }
        }
        if let Err(e) = std::process::Command::new(exe).args(kept).spawn() {
            warn!("cannot start STA64 again: {e}");
        }
    }
}

/// Draw the screen when it changed or when the front end's own rebuild cleared it.
#[allow(clippy::too_many_arguments)]
pub(super) fn rebuild(
    mut commands: Commands,
    roots: Query<(Entity, &ScreenRoot)>,
    browser: Res<FolderBrowser>,
    theme: Res<Theme>,
    scroll: Res<ListScroll>,
    camera: Option<Res<ScreensCamera>>,
) {
    let mine: Vec<Entity> = roots.iter().filter(|(_, r)| r.0 == Screen::GameFolder).map(|(e, _)| e).collect();
    if !browser.is_changed() && !theme.is_changed() && !mine.is_empty() {
        return;
    }
    for e in mine {
        commands.entity(e).despawn();
    }
    let t = theme.clone();
    let heading = match &browser.dir {
        None => tr("Choose where to start looking for the game folder."),
        Some(d) => d.display().to_string(),
    };
    let found = browser.dir.is_some().then(|| if browser.game_here { tr("This folder holds an Armada game.") } else { tr("No game in this folder: open the one that holds it.") });
    let rows: Vec<String> = browser.rows.iter().map(|r| r.label.clone()).collect();
    let selected = browser.selected;
    let offset = scroll.offset;
    let can_open = selected.is_some();
    let can_up = browser.dir.is_some();
    let can_use = browser.game_here && !browser.saved;
    let saved = browser.saved;
    let access = browser.access;
    let status = browser.status.clone();
    let w = 210.0;
    let body = (
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(t.gap), ..default() },
        Children::spawn(SpawnWith(move |p: &mut bevy::ecs::hierarchy::ChildSpawner| {
            if !access {
                p.spawn(label(&t, &tr("STA64 needs \"All files access\" to read a game folder on this device.")));
                p.spawn((button(&t, &tr("Allow file access"), 320.0), FolderAct::AllowAccess));
            }
            p.spawn(label(&t, &heading));
            if let Some(found) = &found {
                p.spawn(label(&t, found));
            }
            let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
            p.spawn(bounded_list(&t, &refs, selected, offset, FolderList, Val::Vh(45.0), true));
            if !status.is_empty() {
                p.spawn(label(&t, &status));
            }
            p.spawn(Node { column_gap: Val::Px(t.gap), flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(t.gap), ..default() }).with_children(|r| {
                let mut put = |on: bool, text: &str, act: FolderAct| {
                    if on {
                        r.spawn((button(&t, text, w), act));
                    } else {
                        r.spawn(disabled_button(&t, text, w));
                    }
                };
                put(can_open, &tr("Open"), FolderAct::Open);
                put(can_up, &tr("Up"), FolderAct::Up);
                put(true, &tr("Places"), FolderAct::Places);
                if saved {
                    put(true, &tr(if cfg!(target_os = "android") { "Close STA64" } else { "Restart STA64" }), FolderAct::Restart);
                } else {
                    put(can_use, &tr("Use this folder"), FolderAct::Use);
                }
                put(true, &tr("Previous menu"), FolderAct::Back);
            });
        })),
    );
    let mut root = commands.spawn((
        ScreenRoot(Screen::GameFolder),
        DespawnOnExit(AppState::FrontEnd),
        DespawnOnExit(Screen::GameFolder),
        Node { width: Val::Percent(100.0), height: Val::Percent(100.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
        children![(Node { width: Val::Px(1000.0), max_width: Val::Percent(96.0), flex_direction: FlexDirection::Column, ..default() }, children![kit_panel(&theme, &tr("Game data folder"), body)])],
    ));
    if let Some(c) = camera {
        root.insert(UiTargetCamera(c.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_lists_its_subfolders_and_marks_a_game() {
        let root = std::env::temp_dir().join(format!("sta64_game_folder_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Plain")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::create_dir_all(root.join("Game/Data")).unwrap();
        let rows = subfolders(&root).unwrap();
        let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels.len(), 2, "{labels:?}");
        assert!(labels[0].starts_with("Game") && labels[0].contains('['), "{labels:?}");
        assert_eq!(labels[1], "Plain");
        let mut browser = FolderBrowser::default();
        browser.show(Some(root.join("Game")), &Settings::default());
        assert!(browser.game_here && browser.rows.iter().any(|r| r.path.ends_with("Data")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
