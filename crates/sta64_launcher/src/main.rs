#![cfg_attr(windows, windows_subsystem = "windows")]
mod icons;
mod library;
mod releases;
mod space;
mod ui;

use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

struct Launcher {
    root: PathBuf,
    folders: Vec<PathBuf>,
    hidden: std::collections::BTreeSet<PathBuf>,
    games: Vec<library::Game>,
    releases: Vec<releases::Release>,
    local: Option<PathBuf>,
}
impl Launcher {
    fn new() -> Result<Self> {
        let root = env::var_os("STA64_LAUNCHER_HOME")
            .map(PathBuf::from)
            .unwrap_or(
                env::home_dir()
                    .ok_or("Missing home folder")?
                    .join(".sta64-launcher"),
            );
        let folders = fs::read(root.join("folders.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let local = env::var_os("STA64_BIN")
            .map(PathBuf::from)
            .unwrap_or(releases::binary(
                env::current_exe()?
                    .parent()
                    .ok_or("Missing executable folder")?,
            ))
            .canonicalize()
            .ok()
            .filter(|p| p.is_file());
        let hidden = match fs::read(root.join("hidden.json")) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            hidden,
            root,
            folders,
            games: vec![],
            releases: vec![],
            local,
        })
    }
    fn select_bundled(&self) -> Result<()> {
        if !self.local.as_ref().is_some_and(|path| path.is_file()) {
            return Err("The bundled engine is no longer available.".into());
        }
        match fs::remove_file(self.root.join("active")) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    fn engine(&self) -> Option<(String, PathBuf)> {
        if let Ok(v) = fs::read_to_string(self.root.join("active"))
            && let Some(path) = releases::managed(&self.root, &v)
        {
            return Some((v, path));
        }
        let path = self.local.clone()?;
        let version = env::var("STA64_BIN_VERSION")
            .ok()
            .or_else(|| {
                let folder = path.parent()?.file_name()?.to_str()?;
                let v = folder
                    .strip_prefix("sta64-")?
                    .strip_suffix(&format!("-{}", releases::platform()))?;
                semver::Version::parse(v).ok().map(|v| v.to_string())
            })
            .unwrap_or_else(|| sta_vfs::build::version().into());
        Some((version, path))
    }
}

fn native_options(wayland: bool) -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([940., 790.])
            .with_min_inner_size([660., 460.]),
        ..Default::default()
    };
    // A fullscreen game can suppress Wayland frame callbacks indefinitely.
    // Waiting for one in EGL swap_buffers also blocks compositor pings.
    // egui already schedules redraws on demand.
    if wayland {
        options.glow_options.vsync = false;
    }
    options
}

fn main() -> eframe::Result {
    let wayland = cfg!(target_os = "linux")
        && (env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
            || env::var_os("WAYLAND_SOCKET").is_some());
    let options = native_options(wayland);
    eframe::run_native(
        "STA64 Launcher",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, Launcher::new()?)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_wayland_opts_out_of_blocking_frame_waits() {
        assert!(!native_options(true).glow_options.vsync);
        assert_eq!(
            native_options(false).glow_options.vsync,
            eframe::NativeOptions::default().glow_options.vsync
        );
    }
}
