# ADR 0014: Desktop maintenance

- **Status:** proposed; accepted once Tammy and Cedric have both approved #2563
- **Date:** 2026-12-14, amended 2026-12-24 (source of updates, signing, reports)
- **Deciders:** Tammy and Cedric for the optional mod metadata. Cedric did not
  approve the first version; the source of updates, signing and the way
  reports are sent are Cedric's decisions of 2026-12-24.
- **Relates to:** ADR 0001 and ADR 0004 D1, D2, D4, D6 and D10; issue #1990

## Context

A failed renderer must not take the diagnostic UI down with it. The current
desktop entry is the game itself. The existing mod manifest preserves unknown
tables and the VFS already verifies Ed25519 signatures.

## Decision proposed

**Source of updates.** Engine updates come from the GitHub Releases of the
STA64 repository. The project runs no update server.

*Amended 2026-12-24: the first version named no source and left the address of
the update list to the build. Reason: updates from GitHub Releases have worked
well for the Armada II Refit mod.*

Use a separate desktop process and a local browser form. Keep a shipped
bootstrap pair and activate verified full versions side by side. A signed
catalogue authorizes the digest of an exact binary pair. Engine signing keys
are independent of mod trust. A player may separately pin an individual mod
publisher. The optional top-level update table is read only by maintenance.
It cannot alter mount order, game rules, network agreement or authorize code.

**Signing.** Engine updates are signed with the project's own key, and the
private key is kept off GitHub. Whoever takes over a GitHub account or token of
the project then still cannot send code to every player. *(Cedric, 2026-12-24.)*

**Reports.** The project runs no server for bug or crash reports. The helper
saves the report as a file, and a button opens a pre-filled GitHub issue in the
player's browser. *(Cedric, 2026-12-24.)*

## What this means for the code as built

Already compatible with GitHub Releases:

- The helper downloads the update list and the packages from any HTTPS address
  and follows GitHub's redirect to its file storage. An update list kept as a
  release asset under a fixed tag needs only the build variable for its address.
- The release workflow already builds the update packages for Windows and
  Linux. They fit the helper's size limit.
- For mods, the `github` provider already reads its list from a release of the
  mod author's own repository.

Not there yet:

- No update address and no key are configured for release builds, so the
  released alphas cannot update themselves. Their players install one newer
  build by hand.
- Nothing writes, signs or publishes an update list, and every step of that is
  by hand today.
- GitHub's "latest release" address skips pre-releases, and every STA64 release
  so far is one. It cannot be used to find an alpha.
- macOS gets no update package.
- The button for a pre-filled GitHub issue does not exist. The code has an
  optional relay service instead, which is not running.

## Alternatives and consequences

An update server run by the project was not chosen: it has to be paid for,
kept running and secured, and GitHub Releases already hosts the packages.
Updates then depend on GitHub being reachable; without it the game still plays.

Signing costs a step by hand for every release, and if the key is lost or
leaked, every player has to install a new build by hand. Checking downloads
against GitHub's own checksums only, as Refit does, needs no key but protects
against damaged downloads, not against a taken-over account.

A relay would let players report without a GitHub account, but someone has to
host it, guard it against abuse and answer for the players' data. Without it a
player needs an account and attaches the file themselves, so fewer reports will
arrive.

An in-process Bevy form shares the failing renderer. A second native UI
toolkit adds platform packages and another graphics startup path. A browser
requires a functioning local browser, loopback network access, origin checks
and secret handling. The launcher retains a recovery path at the cost of
duplicate disk space. See [desktop maintenance](../MAINTENANCE.md) for the
data, approval and recovery contracts. The optional mod surface requires both
maintainers' review before adoption.

## Open questions

None. Both questions of the first 2026-12-24 text were decided by Cedric on the
same day: signing (yes) and a relay for reports (no); see "Decision proposed".
