//! Takes the sim fingerprint (`SIM_FINGERPRINT` in `src/lib.rs`): a digest of the source files the
//! simulation's rules are written in, the `.rs` files under `src/` of `sta_core`, `sta_content` and this crate. Until
//! the first alpha the replay and snapshot format numbers are frozen (`replay::FORMAT_VERSION`,
//! `snapshot::FORMAT_VERSION`); a file in that format carries the fingerprint of the build that
//! wrote it, and a build with another fingerprint refuses it. Any edit under those directories is a
//! new fingerprint, without anyone raising a number and without git.
//!
//! The fingerprint must be the same on every platform for the same sources (a replay recorded on
//! Linux plays on Windows): FNV-1a over the paths relative to each crate, `/`-separated and sorted
//! as strings, and the file bytes with every CRLF read as LF (a Windows checkout may convert line
//! endings). It does not enter `Sim::digest`, so bench digests do not move with it.

use std::fs;
use std::path::{Path, PathBuf};

/// The crates whose sources decide what the simulation does with a command log, relative to this
/// manifest. `sta_content` is here because its code derives the rules the content digest does not
/// see (a flag read from a profile, a default).
const CRATES: [&str; 3] = ["../sta_core", "../sta_content", "."];

/// The `.rs` files under `dir`. Only Rust sources count: a file the compiler never reads (an
/// editor's swap or backup file, a merge's `.orig`, macOS's `.DS_Store`, a README) would otherwise
/// give the same commit another fingerprint on one machine or platform.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs")
            && !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'))
        {
            out.push(p);
        }
    }
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// `data` with every CRLF pair read as LF.
fn lf(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (i, &b) in data.iter().enumerate() {
        if b == b'\r' && data.get(i + 1) == Some(&b'\n') {
            continue;
        }
        out.push(b);
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for krate in CRATES {
        let src = manifest.join(krate).join("src");
        println!("cargo:rerun-if-changed={}", src.display());
        let mut files = Vec::new();
        walk(&src, &mut files);
        let mut files: Vec<(String, PathBuf)> = files
            .into_iter()
            .map(|f| (f.strip_prefix(&src).unwrap_or(&f).to_string_lossy().replace('\\', "/"), f))
            .collect();
        files.sort();
        // The crate's name, not its path: the same sources in another checkout are the same build.
        let name = if krate == "." { "sta_sim" } else { krate.trim_start_matches("../") };
        fnv(&mut h, name.as_bytes());
        fnv(&mut h, &[0]);
        for (rel, f) in &files {
            let data = lf(&fs::read(f).unwrap_or_else(|e| panic!("{}: {e}", f.display())));
            fnv(&mut h, rel.as_bytes());
            fnv(&mut h, &[0]);
            fnv(&mut h, &(data.len() as u64).to_le_bytes());
            fnv(&mut h, &data);
        }
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("out dir")).join("sim_fingerprint.rs");
    fs::write(out, format!("0x{h:016x}u64\n")).expect("write the sim fingerprint");
}
