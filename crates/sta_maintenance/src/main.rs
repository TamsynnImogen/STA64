//! `sta64-maintenance`, the desktop supervisor that sits beside the game executable.
//! Nothing in this process initialises a renderer, so it still works when the game's
//! graphics cannot start.
//!
//! The first argument picks the job:
//!
//! - `run`: start through the updater, which may stage, trial and roll back a new build
//!   ([`update`]).
//! - `managed`: launch `sta64` as a child, keep its log, classify how it ended and offer
//!   a bug report after a crash ([`session`]).
//! - `sessions`, `resume`, `export`: list, reopen or export saved report drafts
//!   ([`draft`]).
//! - anything else: open the local report page for the session named by
//!   `STA64_SESSION` ([`web`], [`report`]); skipped in automated runs.
//!
//! State lives under the user data directory's `maintenance` folder (`STA64_MAINTENANCE`
//! overrides it), one `session-*` folder per launch. A bug report is sent or saved only
//! when the player chooses to, and its text and log excerpts pass through [`report::clean`]
//! first (the contact field the player types is the one thing left as written). The
//! updater's own network use is described in [`update`].
mod draft;
mod mods;
mod report;
mod session;
mod update;
mod web;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
fn nonce() -> String {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).expect("OS randomness");
    format!("{:032x}", u128::from_le_bytes(bytes))
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn sibling(name: &str) -> Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name(format!("{name}{}", env::consts::EXE_SUFFIX)))
}
fn read(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn save(path: &Path, data: impl Serialize) -> Result<()> {
    let tmp = path.with_extension(nonce());
    let mut f = File::create_new(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(&data)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)?;
    #[cfg(unix)]
    File::open(path.parent().unwrap())?.sync_all()?;
    Ok(())
}
fn version() -> &'static str {
    option_env!("STA64_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}
fn channel() -> &'static str {
    option_env!("STA64_CHANNEL").unwrap_or_else(|| {
        if version().contains("-beta") {
            "beta"
        } else if version().contains("-nightly") {
            "nightly"
        } else if version().contains("-alpha") || option_env!("STA64_RELEASE_VERSION").is_none() {
            "alpha"
        } else {
            "stable"
        }
    })
}
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Always,
    Unexpected,
    Manual,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    mode: Option<Mode>,
    logs: bool,
    hardware: bool,
    config: bool,
    zip: bool,
    offer: bool,
    retain: u8,
    draft_days: u8,
    check: bool,
    download: bool,
    install: bool,
    channel: String,
    keep: u8,
    pin: bool,
    mod_check: bool,
    mod_download: bool,
    mod_install: bool,
    mod_keep: u8,
    pins: Vec<String>,
    ignore: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: None,
            logs: false,
            hardware: false,
            config: false,
            zip: channel() == "alpha",
            offer: true,
            retain: 5,
            draft_days: 7,
            check: true,
            download: false,
            install: false,
            channel: channel().into(),
            keep: 1,
            pin: false,
            mod_check: true,
            mod_download: false,
            mod_install: false,
            mod_keep: 1,
            pins: vec![],
            ignore: vec![],
        }
    }
}
impl Settings {
    fn mode(&self) -> Mode {
        self.mode.clone().unwrap_or_else(|| {
            if matches!(channel(), "stable") {
                Mode::Unexpected
            } else {
                Mode::Always
            }
        })
    }
    fn load(root: &Path) -> Self {
        let path = root.join("settings.json");
        if !path.exists() {
            return Self::default();
        }
        serde_json::from_value(read(&path)).unwrap_or_else(|_| Self {
            mode: Some(Mode::Manual),
            check: false,
            mod_check: false,
            ..Self::default()
        })
    }
    fn store(&self, root: &Path) -> Result<()> {
        if !["stable", "beta", "alpha", "nightly"].contains(&self.channel.as_str())
            || self.retain > 30
            || self.draft_days > 30
            || !(1..=5).contains(&self.keep)
            || !(1..=5).contains(&self.mod_keep)
        {
            return Err("Invalid channel or retention count".into());
        }
        save(&root.join("settings.json"), self)
    }
}
/// Whether this run has no player to ask: CI, a bench or headless run, or a Linux
/// session with no display. Automated runs never open the report page.
fn automated() -> bool {
    [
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
            && env::var_os("WAYLAND_DISPLAY").is_none()
}

/// The default state folder: `<user data dir>/sta64/maintenance`, from `STA64_DATA_DIR`,
/// `XDG_DATA_HOME`, `LOCALAPPDATA` or the home folder, in that order.
fn local_root() -> Option<PathBuf> {
    let get = |key: &str| {
        env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    get("STA64_DATA_DIR")
        .or_else(|| {
            get("XDG_DATA_HOME")
                .or_else(|| {
                    if cfg!(windows) {
                        get("LOCALAPPDATA")
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    get("HOME").or_else(|| get("USERPROFILE")).map(|p| {
                        p.join(if cfg!(windows) {
                            "AppData/Local"
                        } else {
                            ".local/share"
                        })
                    })
                })
                .map(|p| p.join("sta64"))
        })
        .map(|p| p.join("maintenance"))
}
fn run() -> Result<i32> {
    let mut args = env::args_os().skip(1);
    let action = args
        .next()
        .ok_or("Launch sta64 or select Report a Bug in the game")?;
    if action == "--version" {
        println!("{}", version());
        return Ok(0);
    }
    let root = env::var_os("STA64_MAINTENANCE")
        .map(PathBuf::from)
        .or_else(local_root)
        .ok_or("Missing STA64 data directory")?;
    if let Some(command @ ("sessions" | "resume" | "export")) = action.to_str() {
        draft::cli(
            command,
            &root,
            args.map(|v| v.to_string_lossy().into_owned()).collect(),
        )?;
        return Ok(0);
    }
    fs::create_dir_all(&root)?;
    if action == "run" {
        return update::boot(&root, args.collect());
    }
    if action == "managed" {
        return session::supervise(&root, args.collect());
    }
    let dir = PathBuf::from(env::var_os("STA64_SESSION").ok_or("No session")?);
    if !automated() {
        web::show(&root, &dir, action.to_str().unwrap_or("report"))?
    }
    Ok(0)
}
fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("STA64 maintenance: {e}");
            std::process::exit(1)
        }
    }
}

#[cfg(test)]
struct Fixture(PathBuf);
#[cfg(test)]
impl Fixture {
    fn new() -> Self {
        let root = env::temp_dir().join(format!("maintenance-{}", nonce()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
#[cfg(test)]
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[cfg(test)]
#[test]
fn explicit_preferences_survive_channel_changes() {
    let dir = Fixture::new();
    let mut s = Settings {
        mode: Some(Mode::Manual),
        channel: "alpha".into(),
        pin: true,
        ..Settings::default()
    };
    s.store(&dir.0).unwrap();
    s = Settings::load(&dir.0);
    s.channel = "stable".into();
    s.store(&dir.0).unwrap();
    assert_eq!(Settings::load(&dir.0).mode(), Mode::Manual);
    assert!(Settings::load(&dir.0).pin);
    assert!(!Settings::default().install);
    assert!(!Settings::default().mod_install);
}
