//! Packaged desktop bridge. No supervisor dependency in Android or bench runs.
use crate::{app::{AppState, LaunchConfig}, frontend::screens::{ActiveMod, Screen, ScreenData}, game::flow::ActiveMatch};
use crate::shared::{settings::Settings, run::InGameMenu};
use bevy::prelude::*;
use serde_json::json;
use std::{
    env,
    fs::{self, File},
    path::PathBuf,
    process::Command,
};

fn helper() -> Option<PathBuf> {
    Some(
        env::current_exe()
            .ok()?
            .with_file_name(format!("sta64-maintenance{}", env::consts::EXE_SUFFIX)),
    )
}
fn interactive(c: &LaunchConfig) -> bool {
    !(c.help
        || c.headless
        || c.sim_only
        || c.scene.is_some()
        || c.control.is_some()
        || c.ticks.is_some()
        || c.mission_report
        || c.mission_render.is_some()
        || c.perf.is_some()
        || c.mcp_endpoint.is_some()
        || c.mcp_seat.is_some()
        || c.frame_dir.is_some()
        || !c.frames.is_empty()
        || c.ui_gallery
        || c.footage_log.is_some()
        || c.unknown
            .iter()
            .any(|a| matches!(a.as_str(), "--server" | "--dedicated" | "--benchmark"))
        || [
            "CI",
            "GITHUB_ACTIONS",
            "STA64_AUTOMATED",
            "STA64_MENU_SCENE",
            "STA64_BENCH",
            "STA64_HEADLESS",
        ]
        .iter()
        .any(|k| env::var_os(k).is_some())
        || cfg!(target_os = "linux")
            && env::var_os("DISPLAY").is_none()
            && env::var_os("WAYLAND_DISPLAY").is_none())
}
fn session() -> Option<PathBuf> {
    env::var_os("STA64_SESSION").map(PathBuf::from)
}
pub fn launch(cfg: &LaunchConfig) -> Option<File> {
    if !interactive(cfg) {
        return None;
    }
    if let Some(dir) = session() {
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("child"))
            .ok()?;
        file.try_lock().ok()?;
        return Some(file);
    }
    let program = helper()?;
    let root = crate::shared::user_dirs::data_dir()?.join("maintenance");
    if !program.is_file() || fs::create_dir_all(&root).is_err() {
        return None;
    }
    let mut cmd = Command::new(&program);
    cmd.env("STA64_BOOTSTRAP", &program)
        .arg("run")
        .args(env::args_os().skip(1))
        .env("STA64_MAINTENANCE", root);
    if let Some(dir) = &cfg.install_root {
        cmd.env("STA64_CONTENT_ROOT", dir);
    }
    if let Ok(status) = cmd.status() {
        std::process::exit(status.code().unwrap_or(1))
    }
    None
}

pub fn crash(body: &str) {
    if let Some(dir) = session() {
        let _ = fs::write(
            dir.join("crash.txt"),
            body.chars().take(65536).collect::<String>(),
        );
    }
}

#[derive(Resource)]
struct Session {
    dir: PathBuf,
    install: Option<PathBuf>,
    active: Option<String>,
    map: Option<String>,
    mode: String,
    needs_menu: bool,
}
pub fn add(app: &mut App, cfg: &LaunchConfig) {
    if let Some(dir) = session()
        && interactive(cfg)
    {
        app.insert_resource(Session {
            dir,
            install: cfg.install_root.clone(),
            active: cfg.active_mod.clone(),
            map: cfg.map.clone(),
            mode: format!("{:?}", cfg.mode()),
            needs_menu: cfg.mode() == crate::app::Mode::FrontEnd,
        })
        .add_systems(Update, (record, toolbar));
    }
}
#[derive(Default)]
struct Samples {
    frames: u64,
    last: f64,
    ready: bool,
    match_info: serde_json::Value,
}
#[allow(clippy::too_many_arguments)] // Bevy injects the optional desktop resources.
fn record(
    session: Res<Session>,
    time: Res<Time<Real>>,
    mut sample: Local<Samples>,
    data: Option<Res<ScreenData>>,
    current: Option<Res<ActiveMod>>,
    game: Option<Res<ActiveMatch>>,
    settings: Option<Res<Settings>>,
    gpu: Option<Res<bevy::render::renderer::RenderAdapterInfo>>,
    state: Option<Res<State<AppState>>>,
    screens: Query<&crate::frontend::screens::ScreenRoot>,
) {
    sample.frames += 1;
    // The splash and loading screen can render for many frames before a
    // content failure. Keep the previous pair until a usable menu exists.
    if !sample.ready
        && sample.frames >= 3
        && gpu.is_some()
        && (!session.needs_menu
            || (data.is_some()
                && settings.is_some()
                && state
                    .as_ref()
                    .is_some_and(|s| *s.get() == AppState::FrontEnd)
                && screens.iter().any(|s| s.0 == Screen::Main)))
    {
        let marker = json!({
            "version": option_env!("STA64_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
            "commit": option_env!("STA64_GIT_COMMIT"),
            "menu":session.needs_menu
        });
        let tmp = session.dir.join("ready.tmp");
        sample.ready = fs::write(&tmp, marker.to_string())
            .and_then(|_| fs::rename(tmp, session.dir.join("ready")))
            .is_ok();
    }
    let elapsed = time.elapsed_secs_f64();
    if sample.frames != 3 && (sample.frames < 3 || elapsed - sample.last < 3.) {
        return;
    }
    sample.last = elapsed;
    let active = current
        .as_ref()
        .map(|r| r.0.as_deref())
        .unwrap_or(session.active.as_deref());
    let mut chain = Vec::new();
    let mut next = active;
    if let Some(data) = &data {
        for _ in 0..data.mods.len() {
            let Some(entry) = data
                .mods
                .iter()
                .find(|m| next.is_some_and(|n| n.eq_ignore_ascii_case(&m.folder)))
            else {
                break;
            };
            chain.push(json!({"name":entry.name,"version":entry.version,"asset_version":entry.asset_version}));
            next = entry.parent.as_deref();
        }
    }
    if let Some(m) = game {
        sample.match_info = json!({
            "map": m.setup.map.name,
            "faction": m.setup.players.iter().find(|p|Some(p.id)==m.local).map(|p|&p.race),
            "speed": format!("{:?}",m.speed)
        });
    }
    let context = json!({
        "profile": {
            "lineage": data.as_ref().map(|d|d.content.profile().name()),
            "legacy_version": data.as_ref().and_then(|d|d.base_version.as_deref()),
            "mode": session.mode,
            "launch_map": session.map,
            "last_match": sample.match_info
        },
        "mods": chain,
        "config": settings.map(|s| json!({
            "fullscreen": s.fullscreen,
            "vsync": s.vsync,
            "msaa": s.msaa,
            "detail": s.graphics_detail,
            "shadows": s.shadows,
            "features": data.as_ref().map(|d|sta_content::FEATURE_NAMES.iter()
                .filter(|k|d.content.features().get(k)==Some(true)).collect::<Vec<_>>())
        })),
        "graphics": gpu.map(|g| json!({
            "adapter": g.name,
            "driver": g.driver,
            "info": g.driver_info,
            "backend": format!("{:?}",g.backend)
        })),
        "performance": {"frames":sample.frames,"mean_fps":sample.frames as f64/elapsed.max(0.001)}
    });
    for (name, value) in [
        ("context.json", context),
        (
            "private.json",
            json!({"install":session.install,"active":active}),
        ),
    ] {
        let path = session.dir.join(name);
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, value.to_string()).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
}

#[derive(Component)]
struct Tool(&'static str);
#[derive(Component)]
struct Strip;

// The bundled menu font lacks the helper's arrow and middle dot. Translate
// only those prefixes here, including status cached by an older helper.
fn version_label(version: &str, status: Option<&str>) -> String {
    let text = status.unwrap_or("Updates");
    if let Some(next) = text.strip_prefix("→ ") {
        format!("STA64 v{version} - Update to {next}")
    } else {
        format!(
            "STA64 v{version} - {}",
            text.strip_prefix("· ").unwrap_or(text)
        )
    }
}

fn toolbar(
    mut commands: Commands,
    screen: Option<Res<State<Screen>>>,
    state: Option<Res<State<AppState>>>,
    pause: Option<Res<InGameMenu>>,
    mut previous: Local<(String, f32)>,
    time: Res<Time>,
    strips: Query<Entity, With<Strip>>,
) {
    let menu = state.is_some_and(|s| *s.get() == AppState::FrontEnd);
    let tab = if menu {
        match screen.as_deref().map(State::get) {
            Some(Screen::Main) => "engine",
            Some(Screen::Settings | Screen::SettingsPage(_)) => "settings",
            Some(Screen::ModSelect) => "mods",
            _ => "",
        }
    } else if pause.is_some_and(|p| p.open) {
        "report"
    } else {
        ""
    };
    if previous.0.starts_with(&format!("{tab}|"))
        && (tab != "engine" || time.elapsed_secs() - previous.1 < 2.)
    {
        return;
    }
    previous.1 = time.elapsed_secs();
    let mut label = match tab {
        "settings" => "Maintenance settings",
        "mods" => "Mod updates",
        _ => "",
    }
    .to_owned();
    let mut color = Color::srgb(0.75, 0.91, 1.);
    if tab == "engine" {
        let version = option_env!("STA64_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        let status = env::var_os("STA64_UPDATE_DIR")
            .and_then(|p| fs::read(PathBuf::from(p).join("status.json")).ok())
            .and_then(|v| serde_json::from_slice::<serde_json::Value>(&v).ok())
            .unwrap_or_default();
        label = version_label(version, status["label"].as_str());
        color = match status["state"].as_str() {
            Some("available") => Color::srgb(1., 0.77, 0.33),
            Some("preparing") => Color::srgb(0.42, 0.77, 1.),
            Some("installed") => Color::srgb(0.55, 0.94, 0.62),
            Some("failed") => Color::srgb(1., 0.52, 0.5),
            Some("offline") => Color::srgb(0.68, 0.7, 0.76),
            _ => color,
        };
    }
    let key = format!("{tab}|{label}");
    if key == previous.0 {
        return;
    }
    previous.0 = key;
    for e in &strips {
        commands.entity(e).despawn();
    }
    if tab.is_empty() {
        return;
    }
    commands
        .spawn((
            Strip,
            GlobalZIndex(200),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(6),
                left: px(8),
                column_gap: px(6),
                ..default()
            },
        ))
        .with_children(|bar| {
            for (tool, text) in [(tab, label.as_str()), ("report", "Report a Bug")] {
                if text.is_empty() {
                    continue;
                }
                bar.spawn((
                    Tool(tool),
                    Node {
                        padding: UiRect::axes(px(10), px(5)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.02, 0.06, 0.11, 0.94)),
                ))
                .with_child((
                    Text::new(text),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(16.),
                        ..default()
                    },
                    TextColor(if tool == "report" {
                        Color::WHITE
                    } else {
                        color
                    }),
                ))
                .observe(click);
            }
        });
}
fn click(event: On<bevy::picking::events::PointerClick>, tools: Query<&Tool>) {
    if let Ok(tool) = tools.get(event.entity)
        && let Some(program) = helper()
    {
        let action = tool.0;
        std::thread::spawn(move || {
            if let Err(e) = Command::new(program).arg(action).status() {
                warn!("Maintenance unavailable: {e}")
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_version_uses_readable_separators_for_cached_and_fresh_status() {
        for (status, expected) in [
            (None, "Updates"),
            (Some("· Current"), "Current"),
            (Some("· Update failed"), "Update failed"),
            (Some("→ v2.0.0-beta.12"), "Update to v2.0.0-beta.12"),
            (Some("Preparing"), "Preparing"),
        ] {
            assert_eq!(
                version_label("1.0.0", status),
                format!("STA64 v1.0.0 - {expected}")
            );
        }
    }

    #[test]
    fn noninteractive_paths_skip_supervision() {
        for arg in [
            "--headless",
            "--sim-only",
            "--help",
            "--mission-report",
            "--dedicated",
            "--server",
        ] {
            assert!(
                !interactive(&LaunchConfig::parse([arg.to_owned()])),
                "{arg}"
            );
        }
    }
}
