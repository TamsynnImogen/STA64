# Replay and snapshot formats frozen until alpha (#2016)

## Follow-ups

- [x] Formats frozen until alpha (#2016): restore per-change format numbers at the first alpha (`DEV_FORMAT` in `sta_sim::replay` and `sta_sim::snapshot`), and decide then whether released builds still refuse each other's files by `SIM_FINGERPRINT` or only by number. (accepted: Format numbers frozen until alpha; deliberate and tracked for alpha)
- [x] Formats frozen until alpha (#2016): the fingerprint covers the sources of `sta_core`, `sta_content` and `sta_sim` only. A dependency update (`Cargo.lock`, for example `postcard`) or a sim-affecting change in another crate does not move it; such a change still needs a format thought. (accepted: Fingerprint covers three crates only; known limitation)
- [x] Formats frozen until alpha (#2016): the lobby handshake compared `EngineId`, whose `build` was `STA64_GIT_COMMIT` or `dev` for every local build, so two local development builds with different sim sources passed it. A local build's `build` is now `dev-<SIM_FINGERPRINT>`.
- [x] Formats frozen until alpha (#2016): test-only files under `src/` (`tests.rs`, `*_tests.rs`, `tests/` folders, `#![cfg(test)]` files, `#[cfg(test)] mod name;` files) and inline `#[cfg(test)] mod … { … }` blocks are left out of the fingerprint (`crates/sta_sim/build/fingerprint.rs`).
- [x] Formats frozen until alpha (#2016): a playtest capture (`sta-bench capture check`) reproduces only on the exact sim sources it was taken with; `--allow-other-build` (or `STA64_ALLOW_OTHER_BUILD=1`) now loads it on a nearby build with a warning naming both fingerprints. A fix agent still checks out the commit in `capture.json` first for an exact replay.
