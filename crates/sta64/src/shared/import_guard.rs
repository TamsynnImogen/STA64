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

#[test]
fn shared_names_no_other_module_of_the_client() {
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src/shared"), &mut files);
    assert!(files.len() > 3, "the scan found {files:?}");
    let mut bad = Vec::new();
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        for (i, line) in src.lines().enumerate() {
            // `super::super` leaves the folder from a file directly in it.
            if named(line).iter().any(|m| !ALLOWED.contains(m)) || line.contains("super::super::") {
                bad.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
            }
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
