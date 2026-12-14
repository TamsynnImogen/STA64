# PR #2017: Force-load other development builds' files for debugging; test code out of the sim fingerprint

Evidence grade: not measured (STA64's own file formats and tooling; no original-game behaviour involved).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Loading another development build's file | all | Refused by sim fingerprint (#2016), no way round it | Still refused by default; `--allow-other-build` on `sta64` and `sta-bench` (or `STA64_ALLOW_OTHER_BUILD=1`) loads it with a warning naming both fingerprints, if it parses with this build's format | Debugging a capture or save on a nearby build |
| Sim fingerprint inputs | all | Every `.rs` file under the three crates' `src/` | Test-only files and inline `#[cfg(test)] mod` blocks left out | Editing a test refused every earlier development file |
| Lobby handshake build of a local build | all | `dev` for every build without `STA64_GIT_COMMIT`, so local builds with different sims matched | `dev-<sim fingerprint>`: local builds match only with the same sim sources | Mismatched sims desynced after joining |
