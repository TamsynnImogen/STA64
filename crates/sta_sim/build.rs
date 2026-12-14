//! Takes the sim fingerprint (`SIM_FINGERPRINT` in `src/lib.rs`): a digest of the source files the
//! simulation's rules are written in, the `.rs` files under `src/` of `sta_core`, `sta_content` and
//! this crate, without their test code. Until the first alpha the replay and snapshot format numbers
//! are frozen (`replay::FORMAT_VERSION`, `snapshot::FORMAT_VERSION`); a file in that format carries
//! the fingerprint of the build that wrote it, and a build with another fingerprint refuses it
//! (unless forced, `fingerprint::allow_other_build`). Any edit to code a game build compiles under
//! those directories is a new fingerprint, without anyone raising a number and without git; an edit
//! to a test is not (`build/fingerprint.rs` says which code counts as a test).
//!
//! The fingerprint must be the same on every platform for the same sources (a replay recorded on
//! Linux plays on Windows): FNV-1a over the paths relative to each crate, `/`-separated and sorted
//! as strings, and the file bytes with every CRLF read as LF (a Windows checkout may convert line
//! endings). It does not enter `Sim::digest`, so bench digests do not move with it.

#[path = "build/fingerprint.rs"]
mod sources;

use std::fs;
use std::path::PathBuf;

/// The crates whose sources decide what the simulation does with a command log, by name and
/// relative to this manifest. `sta_content` is here because its code derives the rules the content
/// digest does not see (a flag read from a profile, a default).
const CRATES: [(&str, &str); 3] = [("sta_core", "../sta_core"), ("sta_content", "../sta_content"), ("sta_sim", ".")];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build/fingerprint.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let crates: Vec<(&str, PathBuf)> = CRATES.iter().map(|(name, dir)| (*name, manifest.join(dir).join("src"))).collect();
    for (_, src) in &crates {
        println!("cargo:rerun-if-changed={}", src.display());
    }
    let h = sources::fingerprint_dirs(&crates);
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("out dir")).join("sim_fingerprint.rs");
    let text = format!("0x{h:016x}u64\n");
    // Unchanged after a test edit: leave the file alone, so the crate is not rebuilt for it.
    if fs::read_to_string(&out).ok().as_deref() != Some(text.as_str()) {
        fs::write(out, text).expect("write the sim fingerprint");
    }
}
