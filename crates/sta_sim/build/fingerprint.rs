//! The sim fingerprint's walk over the sources, shared by `build.rs` (which takes
//! `SIM_FINGERPRINT` with it) and `tests/fingerprint_sources.rs` (which checks what moves it).
//!
//! Only code a game build compiles counts. Test code is left out, so that editing a test does not
//! refuse every development replay, snapshot and save made before it:
//! - test-only files: `tests.rs`, `*_tests.rs`, anything in a `tests/` folder under `src/`, a file
//!   whose first attributes include `#![cfg(test)]`, and the file of a module declared
//!   `#[cfg(test)] mod name;` (with or without `#[path = "…"]`);
//! - inline test modules: a `#[cfg(test)]` attribute whose item (after further attributes and a
//!   visibility) is `mod name { … }` is cut out up to its matching brace. Other `#[cfg(test)]` items
//!   (a field, a statement, a helper function) stay in: they are few, and cutting them needs a parser.
//!
//! The scan knows comments, string, raw string and character literals, so a brace or an attribute
//! inside one is not taken for code. A file it cannot balance is hashed whole, which errs towards
//! moving the fingerprint. Everything works on `/`-separated relative paths and LF line endings, so
//! the same sources give the same value on every platform.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// FNV-1a's offset basis.
pub const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

pub fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// `data` with every CRLF pair read as LF.
pub fn lf(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (i, &b) in data.iter().enumerate() {
        if b == b'\r' && data.get(i + 1) == Some(&b'\n') {
            continue;
        }
        out.push(b);
    }
    out
}

/// The `.rs` files under `dir`. Only Rust sources count: a file the compiler never reads (an
/// editor's swap or backup file, a merge's `.orig`, macOS's `.DS_Store`, a README) would otherwise
/// give the same commit another fingerprint on one machine or platform.
pub fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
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

/// The fingerprint of the crates `(name, src directory)`, in this order.
pub fn fingerprint_dirs(crates: &[(&str, PathBuf)]) -> u64 {
    let mut h = OFFSET;
    for (name, src) in crates {
        let mut paths = Vec::new();
        walk(src, &mut paths);
        let files = paths
            .into_iter()
            .map(|f| {
                let rel = f.strip_prefix(src).unwrap_or(&f).to_string_lossy().replace('\\', "/");
                let data = lf(&fs::read(&f).unwrap_or_else(|e| panic!("{}: {e}", f.display())));
                (rel, data)
            })
            .collect();
        add_crate(&mut h, name, files);
    }
    h
}

/// Adds one crate: its name (not its path: the same sources in another checkout are the same
/// build) and its sim sources, `files` being `(path relative to src/, contents with LF)`.
pub fn add_crate(h: &mut u64, name: &str, files: Vec<(String, Vec<u8>)>) {
    fnv(h, name.as_bytes());
    fnv(h, &[0]);
    for (rel, data) in sim_sources(files) {
        fnv(h, rel.as_bytes());
        fnv(h, &[0]);
        fnv(h, &(data.len() as u64).to_le_bytes());
        fnv(h, &data);
    }
}

/// The files that count, sorted by path, with their inline test modules cut out.
pub fn sim_sources(mut files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    files.sort();
    let mut test_only = BTreeSet::new();
    let mut kept = Vec::with_capacity(files.len());
    for (rel, data) in files {
        match scan(&data) {
            Some(s) => {
                if s.whole_test {
                    test_only.insert(rel.clone());
                }
                for m in &s.test_mods {
                    test_only.extend(module_files(&rel, m));
                }
                kept.push((rel, s.kept));
            }
            None => kept.push((rel, data)),
        }
    }
    kept.retain(|(rel, _)| !is_test_name(rel) && !test_only.contains(rel));
    kept
}

/// `tests.rs`, `*_tests.rs` or a file in a `tests/` folder.
pub fn is_test_name(rel: &str) -> bool {
    let mut parts: Vec<&str> = rel.split('/').collect();
    let file = parts.pop().unwrap_or_default();
    file == "tests.rs" || file.ends_with("_tests.rs") || parts.contains(&"tests")
}

/// A module declared `#[cfg(test)] mod name;`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModDecl {
    pub name: String,
    /// Its `#[path = "…"]`, if any.
    pub path: Option<String>,
}

/// The files `decl` in the file `rel` may live in.
pub fn module_files(rel: &str, decl: &ModDecl) -> Vec<String> {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    if let Some(p) = &decl.path {
        return vec![normalize(&join(dir, p))];
    }
    let base = if matches!(file, "mod.rs" | "lib.rs" | "main.rs") { dir.to_string() } else { join(dir, file.trim_end_matches(".rs")) };
    vec![normalize(&join(&base, &format!("{}.rs", decl.name))), normalize(&join(&base, &format!("{}/mod.rs", decl.name)))]
}

fn join(dir: &str, rest: &str) -> String {
    if dir.is_empty() { rest.to_string() } else { format!("{dir}/{rest}") }
}

fn normalize(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            p => out.push(p),
        }
    }
    out.join("/")
}

/// A file with its inline test modules cut out.
#[derive(Debug, Default)]
pub struct Scan {
    pub kept: Vec<u8>,
    /// The file is `#![cfg(test)]`.
    pub whole_test: bool,
    /// The modules it declares under `#[cfg(test)]` in files of their own.
    pub test_mods: Vec<ModDecl>,
}

const CFG_TEST: &[u8] = b"#[cfg(test)]";
const INNER_CFG_TEST: &[u8] = b"#![cfg(test)]";

/// Cuts the inline test modules out of `src`; `None` when it does not balance.
pub fn scan(src: &[u8]) -> Option<Scan> {
    let mut out = Scan::default();
    // Whether an item began: inner attributes after one belong to an inline module, not the file.
    let mut item_seen = false;
    let mut i = 0;
    while i < src.len() {
        if !item_seen && src[i..].starts_with(b"#![") {
            let end = group_end(src, i + 2)?;
            out.whole_test |= &src[i..end] == INNER_CFG_TEST;
            out.kept.extend_from_slice(&src[i..end]);
            i = end;
            continue;
        }
        if let Some(end) = token_end(src, i)? {
            item_seen |= src[i] != b'/';
            out.kept.extend_from_slice(&src[i..end]);
            i = end;
            continue;
        }
        item_seen |= !src[i].is_ascii_whitespace();
        if src[i..].starts_with(CFG_TEST)
            && let Some((end, decl)) = test_mod(src, i + CFG_TEST.len())?
        {
            out.test_mods.extend(decl);
            i = end;
            continue;
        }
        out.kept.push(src[i]);
        i += 1;
    }
    Some(out)
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// The end of the comment, literal or identifier starting at `i`; `Some(None)` when none starts
/// there, `None` when one never ends.
fn token_end(src: &[u8], i: usize) -> Option<Option<usize>> {
    let at = |k: usize| src.get(k).copied();
    match src[i] {
        b'/' if at(i + 1) == Some(b'/') => Some(Some(src[i..].iter().position(|&b| b == b'\n').map_or(src.len(), |p| i + p))),
        b'/' if at(i + 1) == Some(b'*') => {
            let (mut depth, mut k) = (1, i + 2);
            while depth > 0 {
                match (at(k)?, at(k + 1)) {
                    (b'/', Some(b'*')) => (depth, k) = (depth + 1, k + 2),
                    (b'*', Some(b'/')) => (depth, k) = (depth - 1, k + 2),
                    _ => k += 1,
                }
            }
            Some(Some(k))
        }
        b'"' => string_end(src, i + 1).map(Some),
        b'\'' => {
            // A character literal, or a lifetime or label (left as it is).
            if at(i + 1) == Some(b'\\') {
                let close = src.get(i + 3..)?.iter().position(|&b| b == b'\'')?;
                return Some(Some(i + 3 + close + 1));
            }
            let len = match at(i + 1)? {
                b if b < 0x80 => 1,
                b if b >= 0xf0 => 4,
                b if b >= 0xe0 => 3,
                _ => 2,
            };
            Some((at(i + 1 + len) == Some(b'\'')).then_some(i + 2 + len))
        }
        b if is_ident(b) => {
            if i > 0 && is_ident(src[i - 1]) {
                return Some(None);
            }
            // Literal prefixes: b"", b'', c"", r"", br"", cr"", with any number of `#`.
            let mut k = i;
            if matches!(src[k], b'b' | b'c') && matches!(at(k + 1), Some(b'r' | b'"' | b'\'')) {
                k += 1;
            }
            if src[k] == b'r' {
                let hashes = src[k + 1..].iter().take_while(|&&b| b == b'#').count();
                if at(k + 1 + hashes) == Some(b'"') {
                    let mut close = vec![b'#'; hashes + 1];
                    close[0] = b'"';
                    let body = k + 2 + hashes;
                    let p = src[body..].windows(close.len()).position(|w| w == close.as_slice())?;
                    return Some(Some(body + p + close.len()));
                }
            } else if k > i && matches!(src[k], b'"' | b'\'') {
                return token_end(src, k);
            }
            Some(Some(i + src[i..].iter().take_while(|&&b| is_ident(b)).count()))
        }
        _ => Some(None),
    }
}

/// The end of a string whose body starts at `k` (after the opening quote).
fn string_end(src: &[u8], mut k: usize) -> Option<usize> {
    loop {
        match *src.get(k)? {
            b'\\' => k += 2,
            b'"' => return Some(k + 1),
            _ => k += 1,
        }
    }
}

fn skip_space(src: &[u8], mut k: usize) -> Option<usize> {
    loop {
        match src.get(k) {
            Some(b) if b.is_ascii_whitespace() => k += 1,
            Some(b'/') if matches!(src.get(k + 1), Some(b'/' | b'*')) => k = token_end(src, k)??,
            _ => return Some(k),
        }
    }
}

/// The index after the group opening at `k` (`(`, `[` or `{`).
fn group_end(src: &[u8], k: usize) -> Option<usize> {
    let (open, close) = (src[k], match src[k] {
        b'(' => b')',
        b'[' => b']',
        _ => b'}',
    });
    let (mut depth, mut j) = (0usize, k);
    while j < src.len() {
        if let Some(end) = token_end(src, j)? {
            j = end;
            continue;
        }
        if src[j] == open {
            depth += 1;
        } else if src[j] == close {
            depth -= 1;
            if depth == 0 {
                return Some(j + 1);
            }
        }
        j += 1;
    }
    None
}

/// `#[path = "…"]`'s path, from the attribute's text.
fn path_attr(attr: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(attr).ok()?;
    let inner = text.strip_prefix("#[")?.strip_suffix(']')?.trim();
    let value = inner.strip_prefix("path")?.trim_start().strip_prefix('=')?.trim();
    Some(value.strip_prefix('"')?.strip_suffix('"')?.to_string())
}

/// The test module after a `#[cfg(test)]` that ends at `k`: `Some(Some((end, declaration)))` when
/// the item is a module, `Some(None)` when it is something else (kept), `None` when it does not
/// balance.
fn test_mod(src: &[u8], k: usize) -> Option<Option<(usize, Option<ModDecl>)>> {
    let mut k = skip_space(src, k)?;
    let mut path = None;
    // Further attributes.
    while src[k..].starts_with(b"#[") {
        let end = group_end(src, k + 1)?;
        if let Some(p) = path_attr(&src[k..end]) {
            path = Some(p);
        }
        k = skip_space(src, end)?;
    }
    // A visibility.
    if src[k..].starts_with(b"pub") && !src.get(k + 3).copied().is_some_and(is_ident) {
        k = skip_space(src, k + 3)?;
        if src.get(k) == Some(&b'(') {
            k = skip_space(src, group_end(src, k)?)?;
        }
    }
    if !(src[k..].starts_with(b"mod") && src.get(k + 3).is_some_and(|b| b.is_ascii_whitespace())) {
        return Some(None);
    }
    let name_at = skip_space(src, k + 3)?;
    let name_len = src[name_at..].iter().take_while(|&&b| is_ident(b)).count();
    let name = String::from_utf8_lossy(&src[name_at..name_at + name_len]).into_owned();
    let after = skip_space(src, name_at + name_len)?;
    match src.get(after) {
        Some(b';') => Some(Some((after + 1, Some(ModDecl { name, path })))),
        Some(b'{') => Some(Some((group_end(src, after)?, None))),
        _ => Some(None),
    }
}
