# Replay and snapshot formats frozen until alpha (#2016)

## Follow-ups

- [ ] Formats frozen until alpha (#2016): restore per-change format numbers at the first alpha (`DEV_FORMAT` in `sta_sim::replay` and `sta_sim::snapshot`), and decide then whether released builds still refuse each other's files by `SIM_FINGERPRINT` or only by number.
- [ ] Formats frozen until alpha (#2016): the fingerprint covers the sources of `sta_core`, `sta_content` and `sta_sim` only. A dependency update (`Cargo.lock`, for example `postcard`) or a sim-affecting change in another crate does not move it; such a change still needs a format thought.
- [ ] Formats frozen until alpha (#2016): the lobby handshake compares `EngineId`, whose `build` is `STA64_GIT_COMMIT` or `dev` for every local build, so two local development builds with different sim sources still pass it and only desync later; the resync offer compares the snapshot format number only (peers now fail the snapshot load with "different development build"). Put `SIM_FINGERPRINT` into `EngineId.build`'s fallback or the handshake (NET).
- [ ] Formats frozen until alpha (#2016): the fingerprint also covers test-only files under `src/` (`tests.rs`, `*_tests.rs`), so an edit to a test refuses every development replay, snapshot, save and playtest capture made before it; consider leaving test modules out.
- [ ] Formats frozen until alpha (#2016): a playtest capture (`sta-bench capture check`) now reproduces only on the exact sim sources it was taken with, not on a later build whose format number happened to match; a fix agent checks out the commit in `capture.json` first.
