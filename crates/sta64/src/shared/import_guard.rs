//! `app`, `clock`, `engine`, `shared` and `sim_link` are the bottom of the client's modules (ADR 0016 K3, K6):
//! they name each other, and nothing above them. `render` stands on them alone.

use std::path::{Path, PathBuf};

/// The modules at the bottom.
const BOTTOM: [&str; 5] = ["app", "clock", "engine", "shared", "sim_link"];
/// Files of `sim_link` that lie beside it (`#[path]`).
const BESIDE_SIM_LINK: [&str; 4] = ["radar_trace.rs", "sim_link_dying_tests.rs", "sim_link_production_tests.rs", "sim_link_warp_tests.rs"];

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn sources(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).unwrap() {
            sources(&entry.unwrap().path(), out);
        }
    } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("import_guard.rs") {
        out.push(path.to_owned());
    }
}

/// The client's modules that are not in `allowed`, by the files and folders in `src/`.
fn above(allowed: &[&str]) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(src())
        .unwrap()
        .map(|e| e.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned())
        .filter(|n| !allowed.contains(&n.as_str()) && !BESIDE_SIM_LINK.iter().any(|f| f.strip_suffix(".rs") == Some(n)))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The modules named after `crate::` on a line of code, a group opened there (`crate::{`) as `{`.
fn named(line: &str) -> Vec<&str> {
    let code = line.split("//").next().unwrap_or_default();
    code.split("crate::")
        .skip(1)
        .map(|rest| if rest.starts_with('{') { "{" } else { rest.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default() })
        .collect()
}

/// How many `super::` lead from a file's own module to the client's root.
fn depth(path_in_src: &Path) -> usize {
    path_in_src.components().count() - usize::from(path_in_src.ends_with("mod.rs"))
}

/// Whether `code` names one of `above` where a path or a group of a `use` goes on after `super::`.
fn names_one(code: &str, above: &[String]) -> bool {
    ["super::", "{", ","].iter().any(|before| {
        code.match_indices(before).any(|(i, _)| {
            let rest = &code[i + before.len()..];
            above.iter().any(|m| rest.strip_prefix(m.as_str()).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_')))
        })
    })
}

/// Whether a path in `src` climbs to the client's root with `super::` and names a module above from there.
/// Counted from the file's own module (a module written inside it has one step more to go), so the scan is
/// strict where the two meet: write `crate::` there.
fn climbs_out(src: &str, depth: usize, above: &[String]) -> bool {
    let code: String = src.lines().map(|l| l.split("//").next().unwrap_or_default()).collect::<Vec<_>>().join(" ");
    let code: String = code.split_whitespace().collect();
    let steps = "super::".repeat(depth);
    // Enough `super::` in a row, or in one `use` with its groups (`use super::{super::map::X}`).
    code.match_indices(&steps).any(|(i, _)| {
        let rest = code[i + steps.len()..].trim_start_matches("super::");
        above.iter().any(|m| rest.strip_prefix(m.as_str()).is_some_and(|r| r.starts_with("::")))
    }) || code.split("usesuper::").skip(1).any(|rest| {
        let path = format!("super::{}", rest.split(';').next().unwrap_or_default());
        path.contains('{') && path.matches("super::").count() >= depth && names_one(&path, above)
    })
}

/// The lines of `parts` (files and folders in `src/`) that name a module outside `allowed`.
fn reads_above(parts: &[&str], allowed: &[&str]) -> Vec<String> {
    let (root, above) = (src(), above(allowed));
    assert!(above.iter().any(|m| m == "map") && above.iter().any(|m| m == "ui"), "{above:?}");
    let mut files = Vec::new();
    for name in parts {
        let path = root.join(name);
        assert!(path.exists(), "{name} moved: the scan must follow it");
        sources(&path, &mut files);
    }
    let mut bad = Vec::new();
    for path in files {
        let src = std::fs::read_to_string(&path).unwrap();
        for (i, line) in src.lines().enumerate() {
            if named(line).iter().any(|m| !allowed.contains(m)) {
                bad.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
            }
        }
        if climbs_out(&src, depth(path.strip_prefix(&root).unwrap()), &above) {
            bad.push(format!("{}: a `super::` path names a module above", path.display()));
        }
    }
    bad
}

#[test]
fn the_bottom_modules_name_none_above_them() {
    let parts: Vec<&str> = ["app.rs", "clock.rs", "engine", "shared", "sim_link.rs"].into_iter().chain(BESIDE_SIM_LINK).collect();
    let bad = reads_above(&parts, &BOTTOM);
    assert!(bad.is_empty(), "the bottom layer (ADR 0016 K3) reads a module above it; hand the fact in instead:\n{}", bad.join("\n"));
}

/// Its tests included: they go into the crate `sta64_render` with it.
#[test]
fn render_names_only_the_bottom_modules() {
    let allowed: Vec<&str> = BOTTOM.into_iter().chain(["render"]).collect();
    let bad = reads_above(&["render"], &allowed);
    assert!(bad.is_empty(), "`render` (ADR 0016 K3) reads a module above it; hand the fact in instead:\n{}", bad.join("\n"));
}

#[test]
fn the_scan_sees_paths_groups_and_skips_comments() {
    assert_eq!(named("use crate::map::MainCamera;"), ["map"]);
    assert_eq!(named("fn f(a: crate::shared::camera::Orbit, b: crate::ui::X) {"), ["shared", "ui"]);
    assert_eq!(named("use crate::{app, map};"), ["{"]);
    assert!(named("/// see [`crate::map::MainCamera`]").is_empty());
}

#[test]
fn the_scan_sees_super_paths_that_leave_the_layer() {
    assert_eq!(["app.rs", "shared/mod.rs", "shared/camera.rs", "shared/a/b.rs"].map(|p| depth(Path::new(p))), [1, 1, 2, 3]);
    let above = ["audio".to_owned(), "map".to_owned()];
    // In `app.rs` and `shared/mod.rs`, `super` is the client's root.
    assert!(climbs_out("pub use super::map::X;", 1, &above));
    assert!(climbs_out("use super::{clock::Y, map::X};", 1, &above));
    assert!(!climbs_out("pub mod camera; // not super::map", 1, &above));
    assert!(!climbs_out("mod tests {\n    use super::*;\n    use super::mapped::X;\n}", 1, &above));
    // In `engine/pace.rs`, one step is `engine`, which has an `audio` of its own.
    assert!(!climbs_out("use super::audio::Cue;", 2, &above));
    assert!(climbs_out("fn f(x: super::super::map::X) {}", 2, &above));
    assert!(climbs_out("use super::{\n    audio::Cue,\n    super::map::X,\n};", 2, &above));
}
