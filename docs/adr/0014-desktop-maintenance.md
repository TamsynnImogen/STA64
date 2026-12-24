# ADR 0014: Desktop maintenance

- **Status:** proposed
- **Date:** 2026-12-14, amended 2026-12-24 (source of updates)
- **Deciders:** Tammy and Cedric for the optional mod metadata. Cedric did not
  approve the first version; the source of updates below is his decision of
  2026-12-24. The ADR stays proposed until the open questions are answered and
  both approve it.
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
bootstrap pair and activate verified full versions side by side. As built, a
signed catalogue authorizes the digest of an exact binary pair, and engine
signing keys are independent of mod trust; whether signing stays is open
question 1. A player may separately pin an individual mod publisher. The
optional top-level update table is read only by maintenance.
It cannot alter mount order, game rules, network agreement or authorize code.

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

## Alternatives and consequences

An update server run by the project was not chosen: it has to be paid for,
kept running and secured, and GitHub Releases already hosts the packages.
Updates then depend on GitHub being reachable; without it the game still plays.

An in-process Bevy form shares the failing renderer. A second native UI
toolkit adds platform packages and another graphics startup path. A browser
requires a functioning local browser, loopback network access, origin checks
and secret handling. The launcher retains a recovery path at the cost of
duplicate disk space. See [desktop maintenance](../MAINTENANCE.md) for the
data, approval and recovery contracts. The optional mod surface requires both
maintainers' review before adoption.

## Open questions

1. **Are engine updates signed with a key of our own?** Today the helper
   refuses an update list without a valid signature.
   *Recommendation:* keep the signature, with the private key kept off GitHub.
   Whoever takes over a GitHub account or token of the project then still
   cannot send code to every player.
   *Catch:* a person has to sign every release by hand, and if the key is lost
   or leaked, every player has to install a new build by hand.
   *Alternative:* do as Refit does: read the list of releases from GitHub and
   check the download against the checksum GitHub states. That is less work per
   release and needs no key, but it protects against damaged downloads only,
   not against a taken-over account, and needs a change to the helper.
2. **Does the project run a relay for bug and crash reports?** The helper can
   send a report, after the player has read and confirmed it, to a small web
   service that opens a GitHub issue. That service is also a server. None is
   running, and without one the helper only saves the report as a file.
   *Recommendation:* run none for now. Keep the saved file, and add a button
   that opens a pre-filled GitHub issue in the browser.
   *Catch:* the player needs a GitHub account and has to attach the file
   themselves, so fewer reports will arrive.
   *Alternative:* run the relay. Reports need no account, but someone has to
   host it, guard it against abuse and answer for the players' data.
