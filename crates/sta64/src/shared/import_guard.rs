//! `shared/` is the bottom of the client's modules (ADR 0016 K3, K6): it names no other one.

use std::path::{Path, PathBuf};

/// What `shared/` may name after `crate::`. `testsupport` is for its install-gated tests and goes with INT-04.
const ALLOWED: [&str; 2] = ["shared", "testsupport"];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("import_guard.rs") {
            out.push(path);
        }
    }
}

/// The modules named after `crate::` on a line of code, a group opened there (`crate::{`) as `{`.
fn named(line: &str) -> Vec<&str> {
    let code = line.split("//").next().unwrap_or_default();
    code.split("crate::")
        .skip(1)
        .map(|rest| if rest.starts_with('{') { "{" } else { rest.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default() })
        .collect()
}

/// How many modules a file is below `shared` (`shared/mod.rs` is `shared` itself: 0).
fn depth(path_in_shared: &Path) -> usize {
    path_in_shared.components().count() - usize::from(path_in_shared.ends_with("mod.rs"))
}

/// Whether a path in `src` climbs out of `shared/` with `super::`. Counted from the file's own module, so
/// a module written inside a file may climb less far than it could; it names `crate::shared::` instead.
fn climbs_out(src: &str, depth: usize) -> bool {
    let code: String = src.lines().map(|l| l.split("//").next().unwrap_or_default()).collect::<Vec<_>>().join(" ");
    let code: String = code.split_whitespace().collect();
    // Enough `super::` in a row, or in one `use` with its groups (`use super::{super::map::X}`).
    code.contains(&"super::".repeat(depth + 1))
        || code.split("usesuper::").skip(1).any(|rest| 1 + rest.split(';').next().unwrap_or_default().matches("super::").count() > depth)
}

#[test]
fn shared_names_no_other_module_of_the_client() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shared");
    let mut files = Vec::new();
    sources(&root, &mut files);
    assert!(files.len() > 3, "the scan found {files:?}");
    let mut bad = Vec::new();
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        for (i, line) in src.lines().enumerate() {
            if named(line).iter().any(|m| !ALLOWED.contains(m)) {
                bad.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
            }
        }
        if climbs_out(&src, depth(path.strip_prefix(&root).unwrap())) {
            bad.push(format!("{}: a `super::` path leaves shared/", path.display()));
        }
    }
    assert!(bad.is_empty(), "shared/ is the bottom layer (ADR 0016 K3); hand the fact in instead:\n{}", bad.join("\n"));
}

#[test]
fn the_scan_sees_paths_groups_and_skips_comments() {
    assert_eq!(named("use crate::map::MainCamera;"), ["map"]);
    assert_eq!(named("fn f(a: crate::shared::camera::Orbit, b: crate::ui::X) {"), ["shared", "ui"]);
    assert_eq!(named("use crate::{app, map};"), ["{"]);
    assert!(named("/// see [`crate::map::MainCamera`]").is_empty());
}

#[test]
fn the_scan_sees_super_paths_that_leave_the_folder() {
    assert_eq!(["mod.rs", "camera.rs", "a/mod.rs", "a/b.rs"].map(|p| depth(Path::new(p))), [0, 1, 1, 2]);
    // In `shared/mod.rs`, `super` is the client's root.
    assert!(climbs_out("pub use super::map::X;", 0));
    assert!(!climbs_out("pub mod camera; // not super::map", 0));
    // In `shared/camera.rs`, one step is `shared`.
    assert!(!climbs_out("use super::mounted::Mounted;\nmod tests {\n    use super::*;\n}", 1));
    assert!(climbs_out("fn f(x: super::super::map::X) {}", 1));
    assert!(climbs_out("use super::{\n    mounted::Mounted,\n    super::map::X,\n};", 1));
}
