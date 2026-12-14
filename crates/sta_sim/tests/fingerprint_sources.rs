//! What moves the sim fingerprint (`build/fingerprint.rs`, which `build.rs` takes
//! `SIM_FINGERPRINT` with): an edit to code a game build compiles does, an edit to test code does
//! not.

#[allow(dead_code)]
#[path = "../build/fingerprint.rs"]
mod sources;

use std::path::PathBuf;

/// The fingerprint of one crate `t` with the files `(path under src/, text)`.
fn print(files: &[(&str, &str)]) -> u64 {
    let mut h = sources::OFFSET;
    sources::add_crate(&mut h, "t", files.iter().map(|(p, t)| (p.to_string(), sources::lf(t.as_bytes()))).collect());
    h
}

const LIB: &str = "\
//! A crate.
pub mod rules;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
#[path = \"rules/chain.rs\"]
pub(crate) mod chain;
#[cfg(test)]
mod helper;

pub fn speed() -> u32 {
    3
}

#[cfg(test)]
mod tests {
    // A brace in a comment: }
    /* and in a block comment: } /* nested } */ */
    const A: char = '}';
    const B: &str = \"} \\\" }\";
    const C: &str = r#\"} \" }\"#;
    fn life<'a>(x: &'a str) -> &'a str { x }
    #[test]
    fn t() { assert_eq!(super::speed(), 3); }
}

pub fn after() -> u32 {
    4
}
";

fn tree(lib: &str, rules: &str, test_file: &str) -> u64 {
    print(&[
        ("lib.rs", lib),
        ("rules.rs", rules),
        ("rules_tests.rs", test_file),
        ("tests.rs", test_file),
        ("rules/chain.rs", test_file),
        ("helper.rs", test_file),
        ("tests/fixture.rs", test_file),
        ("gated.rs", &format!("//! Only in tests.\n#![cfg(test)]\n{test_file}")),
    ])
}

#[test]
fn editing_test_code_does_not_move_the_fingerprint() {
    let base = tree(LIB, "pub fn r() -> u32 { 1 }\n", "fn x() {}\n");
    // Every test-only file at once: by name, in a tests/ folder, `#![cfg(test)]`, and declared
    // `#[cfg(test)] mod …;` with and without `#[path]`.
    assert_eq!(tree(LIB, "pub fn r() -> u32 { 1 }\n", "fn y() { let _ = 2; }\n"), base);
    // The inline test module.
    let edited = LIB.replace("assert_eq!(super::speed(), 3);", "assert_eq!(super::speed(), 3); let _ = '{';");
    assert_ne!(edited, LIB);
    assert_eq!(tree(&edited, "pub fn r() -> u32 { 1 }\n", "fn x() {}\n"), base);
    // CRLF reads as LF.
    assert_eq!(tree(&LIB.replace('\n', "\r\n"), "pub fn r() -> u32 { 1 }\r\n", "fn x() {}\n"), base);
}

#[test]
fn editing_sim_code_moves_the_fingerprint() {
    let base = tree(LIB, "pub fn r() -> u32 { 1 }\n", "fn x() {}\n");
    assert_ne!(tree(LIB, "pub fn r() -> u32 { 2 }\n", "fn x() {}\n"), base, "another module");
    assert_ne!(tree(&LIB.replace("    3\n", "    5\n"), "pub fn r() -> u32 { 1 }\n", "fn x() {}\n"), base, "before the test module");
    assert_ne!(tree(&LIB.replace("    4\n", "    6\n"), "pub fn r() -> u32 { 1 }\n", "fn x() {}\n"), base, "after it");
}

#[test]
fn only_modules_are_cut_and_an_unbalanced_file_counts_whole() {
    // A `#[cfg(test)]` field or statement stays in: a change to it moves the fingerprint.
    let field = |n: u32| print(&[("lib.rs", &format!("pub struct S {{\n    #[cfg(test)]\n    pub n: [u8; {n}],\n}}\n"))]);
    assert_ne!(field(1), field(2));
    // An inner `#![cfg(test)]` inside an inline module does not make the file test-only.
    let inner = |n: u32| print(&[("lib.rs", &format!("mod m {{\n    #![cfg(test)]\n}}\npub fn f() -> u32 {{ {n} }}\n"))]);
    assert_ne!(inner(1), inner(2));
    // A test module that never closes: the file is hashed whole, so every edit moves it.
    let open = |n: u32| print(&[("lib.rs", &format!("pub fn f() -> u32 {{ {n} }}\n#[cfg(test)]\nmod tests {{\n"))]);
    assert_ne!(open(1), open(2));
    let open_test = |n: u32| print(&[("lib.rs", &format!("pub fn f() -> u32 {{ 1 }}\n#[cfg(test)]\nmod tests {{ const N: u32 = {n};\n"))]);
    assert_ne!(open_test(1), open_test(2));
}

#[test]
fn the_build_script_and_this_walk_agree() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let crates = [("sta_core", "../sta_core"), ("sta_content", "../sta_content"), ("sta_sim", ".")]
        .map(|(name, dir)| (name, manifest.join(dir).join("src")));
    assert_eq!(sources::fingerprint_dirs(&crates), sta_sim::SIM_FINGERPRINT);
}

#[test]
fn the_real_test_files_are_left_out() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    sources::walk(&src, &mut paths);
    let files: Vec<(String, Vec<u8>)> = paths
        .iter()
        .map(|f| (f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/"), sources::lf(&std::fs::read(f).unwrap())))
        .collect();
    let kept: Vec<String> = sources::sim_sources(files.clone()).into_iter().map(|(rel, _)| rel).collect();
    for rel in ["orders/tests.rs", "specials/tests.rs", "snapshot/chain.rs", "context_tests.rs"] {
        assert!(files.iter().any(|(r, _)| r == rel), "{rel} exists");
        assert!(!kept.iter().any(|r| r == rel), "{rel} is test code");
    }
    for rel in ["lib.rs", "snapshot.rs", "replay.rs", "fingerprint.rs"] {
        assert!(kept.iter().any(|r| r == rel), "{rel} counts");
    }
    assert!(kept.iter().all(|r| !sources::is_test_name(r)));
    // Every file balances, so no inline test module is hashed by the whole-file fallback, and the
    // inline test modules are cut.
    for (rel, data) in &files {
        let scan = sources::scan(data).unwrap_or_else(|| panic!("{rel} does not balance"));
        if rel == "snapshot.rs" {
            assert!(scan.kept.len() < data.len(), "snapshot.rs's inline tests are cut");
        }
    }
    for dir in ["../sta_core/src", "../sta_content/src"] {
        let mut paths = Vec::new();
        sources::walk(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir), &mut paths);
        for f in paths {
            assert!(sources::scan(&sources::lf(&std::fs::read(&f).unwrap())).is_some(), "{} does not balance", f.display());
        }
    }
}
