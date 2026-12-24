# Decisions of 2026-12-24: ADR approvals, updates from GitHub Releases, players who leave (#PRNUM)

## Follow-ups

- [ ] ADR 0014, both answers to its open question 1: decide where the helper finds the newest version. With signing, an update list as a release asset under a fixed tag works with the helper as it is; without, `crates/sta_maintenance/src/update.rs` has to read GitHub's list of releases and its checksums. GitHub's "latest release" address skips pre-releases and cannot be used.
- [ ] ADR 0014: set the update address (and the public key, if signing stays) as build variables for release builds, and say in the release notes that older builds have to be replaced by hand once.
- [ ] ADR 0014: add a release step that writes the update list (version, platform, size, checksum, address of each package), has it signed if signing stays, and uploads it after the release is published.
- [ ] ADR 0014: the release script proposed in #2512 removes the update packages when it publishes; it has to keep them once updates are enabled.
- [ ] ADR 0014: macOS has no update package; build one or say in the menu that macOS updates are installed by hand.
- [ ] ADR 0014, if its open question 2 is answered with "no relay": add a button that opens a pre-filled GitHub issue, and remove the relay (`tools/maintenance/relay.py`, its tests and the submit path in `crates/sta_maintenance/src/web.rs`).
- [ ] ADR 0014, once accepted: update `docs/MAINTENANCE.md` ("Engine distribution") to GitHub Releases as the source.
- [ ] ADR 0003, once the 2026-12-24 amendment is accepted: add the same sentence to AGENTS.md ("Research and game files" and the clean-room line of "Modder's handbook"). AGENTS.md is followed where the two differ, so the amendment has no effect before that.
- [ ] NET.md questions 5 and 9: on a final leave the host schedules the drop with AI takeover and starts a computer player for the seat (`crates/sta64/src/game/net_match.rs` records an elimination without effect today); remove the unused vote message at the next protocol change. Continues the two INT-M5 lines in `later.md`.
- [ ] ADR 0007 T4: characters a sprite font lacks are drawn with the ordinary TTF text for now; the SDF text material is not built.
- [ ] ADR 0010: its context names save container version 5, the code is at 10. V1 freezes the replay and snapshot numbers "until the first alpha"; alphas have been released and the numbers are still frozen. Decide which alpha is meant and correct the text.
