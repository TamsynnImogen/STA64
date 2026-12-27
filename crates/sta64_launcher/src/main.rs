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
        Ok(Self {
            root,
            folders,
            games: vec![],
            releases: vec![],
            local,
        })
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

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([940., 790.])
            .with_min_inner_size([660., 460.]),
        ..Default::default()
    };
    eframe::run_native(
        "STA64 Launcher",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx, Launcher::new()?)))),
    )
}
