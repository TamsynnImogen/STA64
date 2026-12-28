use super::*;
use sta_vfs::{install_data_dir, mods::list_mods};

pub struct Game {
    pub icon: Option<eframe::egui::TextureHandle>,
    pub path: PathBuf,
    pub name: String,
    pub mods: Vec<Mod>,
}

pub struct Mod {
    pub icon: Option<eframe::egui::TextureHandle>,
    pub icon_name: Option<String>,
    pub standalone: bool,
    pub path: PathBuf,
    pub folder: String,
    pub name: String,
    pub version: Option<String>,
}

fn entries(path: &Path) -> Vec<fs::DirEntry> {
    fs::read_dir(path).into_iter().flatten().flatten().collect()
}

fn discover(root: &Path, depth: usize, games: &mut Vec<Game>) {
    let children = entries(root);
    let has = |name: &str| {
        children
            .iter()
            .any(|e| e.file_name().eq_ignore_ascii_case(name))
    };
    let data = install_data_dir(root);
    let host = data.as_ref().is_some_and(|p| {
        entries(p).iter().any(|e| {
            ["packages.ini", "info.ini", "Mods"]
                .iter()
                .any(|n| e.file_name().eq_ignore_ascii_case(n))
        })
    });
    let flat = (has("odf") && has("bzn") && (has("armada2.exe") || has("game_cfg.h")))
        || children.iter().any(|e| {
            e.path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("zfs"))
        });
    if host || flat {
        let Ok(path) = root.canonicalize() else {
            return;
        };
        let Some(name) = path.file_name() else { return };
        let mods = data
            .and_then(|d| list_mods(&d).ok())
            .map(|(items, _)| {
                items
                    .into_iter()
                    .map(|m| Mod {
                        icon: None,
                        icon_name: m.icon,
                        path: m.path,
                        standalone: m.standalone,
                        name: if m.name.is_empty() {
                            m.folder.clone()
                        } else {
                            m.name
                        },
                        folder: m.folder,
                        version: m.version,
                    })
                    .collect()
            })
            .unwrap_or_default();
        games.push(Game {
            icon: None,
            name: name.to_string_lossy().into_owned(),
            path,
            mods,
        });
    } else if depth > 0 {
        for entry in children {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                discover(&entry.path(), depth - 1, games);
            }
        }
    }
}

pub fn scan(extra: &[PathBuf]) -> Vec<Game> {
    let mut games = vec![];
    if let Some(home) = env::home_dir() {
        for sub in [
            "Games",
            "GOG Games",
            ".local/share/Steam/steamapps/common",
            "Library/Application Support/Steam/steamapps/common",
        ] {
            discover(&home.join(sub), 2, &mut games);
        }
    }
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = env::var_os(key) {
            for sub in ["Steam/steamapps/common", "GOG Galaxy/Games", "Activision"] {
                discover(&PathBuf::from(&root).join(sub), 1, &mut games);
            }
        }
    }
    for root in extra {
        discover(root, 2, &mut games);
    }
    games.sort_by_key(|game| (std::cmp::Reverse(game.mods.len()), game.path.clone()));
    games.dedup_by(|a, b| a.path == b.path);
    games
}

pub fn add(path: &Path, extra: &mut Vec<PathBuf>, dir: &Path) -> Result<()> {
    let path = path.canonicalize()?;
    let mut found = vec![];
    discover(&path, 2, &mut found);
    if found.is_empty() {
        return Err("No games found in that folder.".into());
    }
    if !extra.contains(&path) {
        let mut next = extra.clone();
        next.push(path);
        fs::create_dir_all(dir)?;
        fs::write(dir.join("folders.json"), serde_json::to_vec(&next)?)?;
        *extra = next;
    }
    Ok(())
}

impl Launcher {
    pub fn update_hidden(
        &mut self,
        edit: impl FnOnce(&mut std::collections::BTreeSet<PathBuf>),
    ) -> Result<()> {
        let mut hidden = self.hidden.clone();
        edit(&mut hidden);
        if hidden != self.hidden {
            fs::create_dir_all(&self.root)?;
            let mut file = tempfile::NamedTempFile::new_in(&self.root)?;
            serde_json::to_writer(&mut file, &hidden)?;
            file.persist(self.root.join("hidden.json"))?;
            self.hidden = hidden;
        }
        Ok(())
    }

    pub fn filter_library(&mut self) {
        self.games.retain(|g| !self.hidden.contains(&g.path));
        for g in &mut self.games {
            g.mods.retain(|m| !self.hidden.contains(&m.path));
        }
    }
}

// Matches the desktop engine's platform::diagnostics_dir.
pub fn logs_dir() -> PathBuf {
    let var = |k| env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("STA64_DATA_DIR")
        .unwrap_or_else(|| {
            var("XDG_DATA_HOME")
                .or_else(|| {
                    if cfg!(windows) {
                        var("LOCALAPPDATA")
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    var("HOME").or_else(|| var("USERPROFILE")).map(|h| {
                        h.join(if cfg!(windows) {
                            "AppData/Local"
                        } else if cfg!(target_os = "macos") {
                            "Library/Application Support"
                        } else {
                            ".local/share"
                        })
                    })
                })
                .unwrap_or_else(env::temp_dir)
                .join("sta64")
        })
        .join("logs")
}

pub fn open_folder(path: &Path) -> Result<()> {
    if !path.is_dir() {
        return Err(format!("Folder unavailable: {}", path.display()).into());
    }
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let status = Command::new(opener).arg(path).status()?;
    if !cfg!(windows) && !status.success() {
        return Err(format!("Could not open {}", path.display()).into());
    }
    Ok(())
}

pub fn command(engine: &Path, game: &Game, selected: Option<usize>) -> Result<Command> {
    let mut cmd = Command::new(engine);
    cmd.current_dir(engine.parent().ok_or("Missing executable directory")?)
        .arg("--install-root")
        .arg(&game.path);
    if let Some(i) = selected {
        cmd.arg("--mod")
            .arg(&game.mods.get(i).ok_or("Mod no longer available")?.folder);
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_and_launch_use_folder_identity() {
        let dir = tempfile::tempdir().unwrap();
        let host = dir.path().join("Test game");
        let layer = host.join("Data/Mods/Example folder");
        fs::create_dir_all(&layer).unwrap();
        fs::write(layer.join("info.ini"), "[mod]\nName=Example\n").unwrap();
        let mut games = vec![];
        discover(dir.path(), 2, &mut games);
        assert_eq!(games.len(), 1);
        let cmd = command(&host.join("sta64"), &games[0], Some(0)).unwrap();
        assert_eq!(cmd.get_args().last().unwrap(), "Example folder");
        assert_eq!(
            command(&host.join("sta64"), &games[0], None)
                .unwrap()
                .get_args()
                .count(),
            2
        );
        assert!(command(&host.join("sta64"), &games[0], Some(1)).is_err());
    }
}
