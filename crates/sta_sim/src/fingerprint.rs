//! The build fingerprint trailer of the development replay and snapshot formats.
//!
//! Until the first alpha the replay and snapshot format numbers are frozen
//! ([`crate::replay::DEV_FORMAT`], [`crate::snapshot::DEV_FORMAT`]). A file in one of those
//! formats ends with [`MARKER`] and the [`SIM_FINGERPRINT`] of the build that wrote it (`u64`,
//! little-endian), and a build reads it only when the fingerprint is its own: a file another
//! development build made is refused as such, not decoded with rules it was not made with. The
//! marker tells a cut or extended file (damaged) from one of another build.
//!
//! A developer may force such a file open to debug it ([`allow_other_build`]: the tools' flag
//! [`ALLOW_FLAG`] or [`ALLOW_ENV`]`=1`). Only the fingerprint check is waived: the file must still be
//! in this build's format and parse with it, and the load logs both fingerprints, since the rules it
//! was made with may differ and the game may diverge from what was recorded.

use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::SIM_FINGERPRINT;

/// The command-line flag with which a tool that opens replays, snapshots or saves loads one another
/// development build made.
pub const ALLOW_FLAG: &str = "--allow-other-build";
/// The environment variable that does the same for tooling, when `1`.
pub const ALLOW_ENV: &str = "STA64_ALLOW_OTHER_BUILD";

static ALLOWED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// This thread's choice, overriding [`ALLOWED`] ([`with_other_build_allowed`]).
    static SCOPED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Whether this process loads replays, snapshots and saves another development build made, with a
/// warning, instead of refusing them. Off unless a tool's [`ALLOW_FLAG`] or [`ALLOW_ENV`] turns it
/// on at start ([`allow_other_build_from`]); the in-game load list keeps refusing by default.
pub fn allow_other_build(on: bool) {
    ALLOWED.store(on, Ordering::Relaxed);
}

/// Turns [`allow_other_build`] on when `flag` (the tool saw [`ALLOW_FLAG`]) or [`ALLOW_ENV`] is `1`,
/// and returns whether it is on.
pub fn allow_other_build_from(flag: bool) -> bool {
    let on = flag || std::env::var(ALLOW_ENV).is_ok_and(|v| v.trim() == "1");
    if on {
        allow_other_build(true);
    }
    on
}

/// Whether another build's files load on this thread now.
pub fn other_build_allowed() -> bool {
    SCOPED.with(Cell::get).unwrap_or_else(|| ALLOWED.load(Ordering::Relaxed))
}

/// Runs `f` with this thread's choice set to `allow`, whatever the process's is (tests; a tool that
/// forces one file).
pub fn with_other_build_allowed<R>(allow: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<bool>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPED.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(SCOPED.with(|s| s.replace(Some(allow))));
    f()
}

/// Whether a `what` (replay, snapshot, save) with another build's fingerprint `found` loads anyway:
/// only when forced, and then with a warning naming both fingerprints (once per fingerprint).
pub fn waive(found: u64, what: &str) -> bool {
    if !other_build_allowed() {
        return false;
    }
    static WARNED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let mut warned = WARNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !warned.contains(&found) {
        warned.push(found);
        eprintln!(
            "warning: loading a {what} made by a different development build of STA64 (sim fingerprint {found:016x}, this build {SIM_FINGERPRINT:016x}) because {ALLOW_FLAG} or {ALLOW_ENV}=1 forces it. Its rules may differ: the game may diverge from what was recorded."
        );
    }
    true
}

/// The four bytes before the fingerprint.
pub const MARKER: [u8; 4] = *b"SIMF";
/// Length of the trailer: [`MARKER`] and the fingerprint.
pub const LEN: usize = MARKER.len() + 8;

/// Why [`strip`] found no trailer of this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trailer {
    /// The file does not end with [`MARKER`] and a fingerprint: cut, extended or garbled.
    Missing,
    /// It ends with another build's fingerprint.
    Other(u64),
}

/// Appends this build's trailer.
pub fn append(out: &mut Vec<u8>) {
    out.extend_from_slice(&MARKER);
    out.extend_from_slice(&SIM_FINGERPRINT.to_le_bytes());
}

/// `bytes` without its trailer, when it is this build's, or another's and [`waive`]d. `header` is
/// the length of the fixed header the trailer may not reach into; `what` names the file for the
/// warning.
pub fn strip<'a>(bytes: &'a [u8], header: usize, what: &str) -> Result<&'a [u8], Trailer> {
    let body_end = bytes.len().checked_sub(LEN).filter(|&end| end >= header).ok_or(Trailer::Missing)?;
    let (body, trailer) = bytes.split_at(body_end);
    if trailer[..MARKER.len()] != MARKER {
        return Err(Trailer::Missing);
    }
    let found = u64::from_le_bytes(trailer[MARKER.len()..].try_into().expect("eight bytes"));
    if found == SIM_FINGERPRINT || waive(found, what) { Ok(body) } else { Err(Trailer::Other(found)) }
}

/// `bytes` (ending with a trailer) with another build's fingerprint, for tests of the refusal.
#[doc(hidden)]
pub fn forge_other_build(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let at = out.len() - 8;
    let other = SIM_FINGERPRINT ^ 0x5a5a_5a5a_5a5a_5a5a;
    out[at..].copy_from_slice(&other.to_le_bytes());
    out
}
