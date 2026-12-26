//! Which install an install-gated test runs on (issue #1352).
//!
//! An install-gated test reads a game the repository cannot ship. Each test names the *kind* of install it needs
//! ([`Kind`]); the kind has one environment variable, and a test whose variable is unset, or whose install is not of
//! that kind, skips with one line, `SKIP: set <NAME> (needs <kind>)`, instead of failing or returning silently.
//!
//! Also [`gpu_serial`], the lock the client's GPU tests take while they draw. No `sta_content` and no Bevy here: the
//! content crate's own tests use this crate.
//!
//! Nothing here writes to disk or starts a game.
//!
//! **This crate must never become a dependency of a non-test target.** Crates list it under
//! `[dev-dependencies]` only; it exists for tests that read a player's own install.

use std::path::PathBuf;

use sta_vfs::Vfs;

/// The kind of install a test needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Armada I, the first game.
    FirstGame,
    /// Stock Armada II, the second game, without mods.
    StockSecond,
    /// The mod family (the Roots lineage), with or without a named mod.
    ModFamily,
    /// Fleet Operations 3.x.
    Fo327,
    /// The Dominion War mod of the second game (Fleet Operations 3.x engine).
    DominionWar,
    /// The Evolution mod of the second game.
    Evolution,
    /// A test that reads any game's data and asserts only structure: the first of the specific variables that is set,
    /// in the order of [`Kind::ANY`].
    Any,
}

impl Kind {
    /// The kinds [`Kind::Any`] tries, in this order.
    pub const ANY: [Kind; 6] = [Kind::ModFamily, Kind::StockSecond, Kind::FirstGame, Kind::Fo327, Kind::DominionWar, Kind::Evolution];

    /// The variable of the kind's install root.
    pub fn variable(self) -> &'static str {
        match self {
            Kind::FirstGame => "STA64_TEST_A1_INSTALL",
            Kind::StockSecond => "STA64_TEST_A2_STOCK_INSTALL",
            Kind::ModFamily | Kind::Any => "STA64_TEST_ROOTS_INSTALL",
            Kind::Fo327 => "STA64_TEST_FO327_INSTALL",
            Kind::DominionWar => "STA64_TEST_DW_INSTALL",
            Kind::Evolution => "STA64_TEST_EVOLUTION_INSTALL",
        }
    }

    /// The variable of the mod to activate, for the kinds that take one.
    pub fn mod_variable(self) -> Option<&'static str> {
        match self {
            Kind::ModFamily | Kind::Any => Some("STA64_TEST_ROOTS_MOD"),
            _ => None,
        }
    }

    /// What the kind is, for the skip line.
    pub fn needs(self) -> &'static str {
        match self {
            Kind::FirstGame => "an Armada I install",
            Kind::StockSecond => "a stock Armada II install",
            Kind::ModFamily => "a mod-family (Roots) install",
            Kind::Fo327 => "a Fleet Operations 3.2.7 install",
            Kind::DominionWar => "a Dominion War install",
            Kind::Evolution => "an Evolution install",
            Kind::Any => "an install of any game",
        }
    }

}

/// An install a test runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub root: PathBuf,
    /// The mod to activate, when the kind's mod variable names one.
    pub active_mod: Option<String>,
}

impl Found {
    /// The root as text, for the tests that pass it on as a string.
    pub fn root_string(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    /// The mod as text, empty for none (the shape the older tests used).
    pub fn mod_string(&self) -> String {
        self.active_mod.clone().unwrap_or_default()
    }

    /// The mounted virtual file system of the install with its mod, read-only; `None` when it does not mount.
    pub fn mount(&self) -> Option<Vfs> {
        Vfs::mount_install(&self.root, self.active_mod.as_deref()).ok()
    }
}

/// The text of a variable: set and not empty.
pub fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

/// The old general variable that is set although the tests of `package` no longer read it: the client's crates. Other
/// crates still have tests that do.
fn old_variable(package: &str, set: impl Fn(&str) -> bool) -> Option<&'static str> {
    ["STA64_TEST_INSTALL", "STA64_TEST_MOD"].into_iter().find(|v| package.starts_with("sta64") && set(v))
}

/// The install of `kind`, if the machine has one: the kind's variable. Prints nothing; [`install_with_mod`] and
/// [`install`] print the skip line. Fails in a client's test when an old general variable is set, so that nobody
/// takes the skip for a pass.
pub fn find(kind: Kind) -> Option<Found> {
    // Cargo gives a test the name of its package.
    let package = var("CARGO_PKG_NAME").unwrap_or_default();
    if let Some(old) = old_variable(&package, |v| var(v).is_some()) {
        panic!("{old} is not read by the client's tests any more: unset it and set {} (docs/GATED_TESTS.md)", kind.variable());
    }
    if kind == Kind::Any {
        return Kind::ANY.iter().find_map(|k| find(*k));
    }
    if let Some(root) = var(kind.variable()) {
        let active_mod = kind.mod_variable().and_then(var);
        return Some(Found { root: PathBuf::from(root), active_mod });
    }
    None
}

/// The root of the install of `kind`, or `None` after the one-line skip message.
pub fn install(kind: Kind) -> Option<PathBuf> {
    install_with_mod(kind).map(|f| f.root)
}

/// The install of `kind` with its mod, or `None` after the one-line skip message.
pub fn install_with_mod(kind: Kind) -> Option<Found> {
    let found = find(kind);
    if found.is_none() {
        skip(&format!("set {} (needs {})", kind.variable(), kind.needs()));
    }
    found
}

/// The kind a game folder title stands for, for the tests that name the games they check by title.
fn kind_of_title(title: &str) -> Option<Kind> {
    Some(match title {
        "Star Trek Armada" => Kind::FirstGame,
        "Star Trek Armada II" | "Star Trek Armada II (Stock)" => Kind::StockSecond,
        "Star Trek Armada II Fleet Operations Roots" => Kind::ModFamily,
        "Star Trek Armada II Fleet Operations" => Kind::Fo327,
        "Star Trek Armada II Dominion War" => Kind::DominionWar,
        "Star Trek Armada II Evolution" => Kind::Evolution,
        _ => return None,
    })
}

/// The install root of the game with this title, when its kind's variable is set.
pub fn game(title: &str) -> Option<PathBuf> {
    find(kind_of_title(title)?).map(|f| f.root)
}

/// [`game`], or, when the kind's variable is not set, the one-line skip message and a path that does not exist and
/// names the variable, so that the older tests, which skip an absent install on their own, keep doing so (and the
/// runner counts them as skipped). No default location is ever guessed.
pub fn game_root(title: &str) -> PathBuf {
    game(title).unwrap_or_else(|| {
        let kind = kind_of_title(title);
        skip(&format!("set {} (needs {})", kind.map_or("a known game's install variable", Kind::variable), kind.map_or("a known game", Kind::needs)));
        PathBuf::from(format!("not-configured/{}", kind.map_or("unknown-game", Kind::variable)))
    })
}

/// The one lock every GPU test of a crate takes while it draws: they run in parallel by default, and a
/// frame captured after a fixed number of updates is load-sensitive. A test that panicked while holding it
/// does not poison the others.
pub fn gpu_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the GPU tests are switched on (`STA64_GPU_TESTS=1`, the one switch for all of them); else prints the skip line.
pub fn gpu_tests() -> bool {
    let on = var("STA64_GPU_TESTS").as_deref() == Some("1");
    if !on {
        skip("set STA64_GPU_TESTS=1 (the GPU opt-in)");
    }
    on
}

/// The one-line skip message of a test, on the standard error stream.
pub fn skip(why: &str) {
    eprintln!("SKIP: {why}");
}

/// A skirmish map `vfs` has, by its file stem: `STA64_TEST_MAP` when the install has it, else one of the usual
/// skirmish maps when present, else the first map file in name order; `None` (after the skip line) when the install
/// has no map file at all.
pub fn a_map(vfs: &Vfs) -> Option<String> {
    let stems: Vec<String> = vfs
        .list("bzn")
        .iter()
        .filter_map(|p| p.rsplit('/').next())
        .filter_map(|f| f.rsplit_once('.').filter(|(_, ext)| ext.eq_ignore_ascii_case("bzn")).map(|(stem, _)| stem.to_owned()))
        .collect();
    let has = |name: &str| stems.iter().find(|s| s.eq_ignore_ascii_case(name)).cloned();
    let chosen = var("STA64_TEST_MAP")
        .and_then(|m| has(&m))
        .or_else(|| ["blueamber", "adapt", "boobytrap", "4alliance", "fed1"].iter().find_map(|n| has(n)))
        .or_else(|| stems.first().cloned());
    if chosen.is_none() {
        skip("the install has no map file (needs a map under bzn/)");
    }
    chosen
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    /// The patterns of a person's home directory and of one machine's games folder, split so this file does not match.
    fn forbidden() -> Vec<String> {
        vec![format!("/{}/{}", "home", "cedric"), format!("Games/{}", "Heroic"), format!("/{}/{}", "Users", "cedric")]
    }

    fn scan(dir: &Path, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                // npm installs third-party sources under this ignored directory.
                // Continue checking handbook sources, scripts and the lockfile.
                if path.ends_with("docs/handbook/node_modules") {
                    continue;
                }
                if !matches!(name.as_str(), "target" | ".git" | "__pycache__" | "vendor") {
                    scan(&path, found);
                }
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                for (n, line) in text.lines().enumerate() {
                    // The placeholder users are removed before looking, so a line with a real path next to one is flagged.
                    let rest = line.replace("/home/example", "").replace("/home/user", "");
                    let home = rest.contains("/home/") && !line.contains("assertNotIn(");
                    if forbidden().iter().any(|f| line.contains(f)) || home {
                        found.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_handbooks_installed_dependencies_are_excluded() {
        let root = std::env::temp_dir().join(format!("sta_testkit_handbook_{}", std::process::id()));
        let handbook = root.join("docs").join("handbook");
        let modules = handbook.join("node_modules");
        let source = handbook.join("src").join("node_modules");
        let path = format!("/{}/fixture/sample", "home");
        for dir in [&modules, &source] {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("example.md"), &path).unwrap();
        }
        let mut found = Vec::new();
        scan(&root, &mut found);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, [format!("{}:1", source.join("example.md").display())]);
    }

    /// No home directory of a person, and no games folder of one machine, appears under `crates/`, `tools/` or `docs/`
    /// (a placeholder user such as `/home/example` is allowed in a document). `tools/gated.local` is git-ignored and
    /// skipped.
    #[test]
    fn no_home_directory_literal_is_in_the_tree() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        for dir in ["crates", "tools", "docs"] {
            scan(&root.join(dir), &mut found);
        }
        found.retain(|f| !f.contains("gated.local"));
        assert!(found.is_empty(), "a path of someone's machine is in the repository: {found:?}");
    }

    fn manifests(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                if e.file_name() != "target" {
                    manifests(&path, found);
                }
            } else if e.file_name() == "Cargo.toml" {
                found.push(path);
            }
        }
    }

    /// The kit is for tests only: no manifest lists it outside `[dev-dependencies]` (and the workspace's own table of
    /// path dependencies), so it can never get into the build of the sim or the client.
    #[test]
    fn the_kit_is_a_dev_dependency_only() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        manifests(&root.join("crates"), &mut found);
        found.push(root.join("Cargo.toml"));
        let mut bad = Vec::new();
        for path in found {
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let mut section = String::new();
            for (n, line) in text.lines().enumerate() {
                let t = line.trim();
                if t.starts_with('[') {
                    section = t.to_owned();
                } else if t.starts_with("sta_testkit") && section != "[dev-dependencies]" && section != "[workspace.dependencies]" {
                    bad.push(format!("{}:{} under {section}", path.display(), n + 1));
                }
            }
        }
        assert!(bad.is_empty(), "sta_testkit must only be a dev-dependency: {bad:?}");
    }

    #[test]
    fn each_kind_has_its_own_variable_and_only_the_mod_family_takes_a_mod() {
        let all = [Kind::FirstGame, Kind::StockSecond, Kind::ModFamily, Kind::Fo327, Kind::DominionWar, Kind::Evolution];
        let names: std::collections::BTreeSet<_> = all.iter().map(|k| k.variable()).collect();
        assert_eq!(names.len(), all.len());
        assert!(all.iter().all(|k| k.mod_variable().is_some() == (*k == Kind::ModFamily)));
        assert!(all.iter().all(|k| k.needs().contains("install")));
    }

    #[test]
    fn a_kind_with_no_variable_finds_nothing_and_a_set_variable_is_taken_as_it_is() {
        if var(Kind::Evolution.variable()).is_none() {
            assert_eq!(find(Kind::Evolution), None);
            assert_eq!(install(Kind::Evolution), None);
        }
    }

    #[test]
    fn an_old_general_variable_is_reported_for_the_client_only() {
        assert_eq!(old_variable("sta64", |v| v == "STA64_TEST_INSTALL"), Some("STA64_TEST_INSTALL"));
        assert_eq!(old_variable("sta64_render", |v| v == "STA64_TEST_MOD"), Some("STA64_TEST_MOD"));
        assert_eq!(old_variable("sta64", |_| false), None);
        assert_eq!(old_variable("sta_content", |_| true), None);
    }

    #[test]
    fn a_map_stem_comes_from_the_listing_and_an_install_without_maps_has_none() {
        let dir = std::env::temp_dir().join(format!("sta_testkit_{}", std::process::id()));
        let data = dir.join("Data");
        std::fs::create_dir_all(data.join("bzn")).unwrap();
        std::fs::write(data.join("bzn").join("Zeta.bzn"), b"x").unwrap();
        std::fs::write(data.join("bzn").join("alpha.bzn"), b"x").unwrap();
        let vfs = Vfs::mount_install(&dir, None).unwrap();
        let first = a_map(&vfs).expect("a map");
        assert!(["Zeta", "alpha"].contains(&first.as_str()), "{first}");
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir_all(data.join("bzn")).unwrap();
        let empty = Vfs::mount_install(&dir, None).unwrap();
        assert_eq!(a_map(&empty), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
