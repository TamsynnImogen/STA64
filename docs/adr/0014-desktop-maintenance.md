# ADR 0014: Desktop maintenance

- **Status:** proposed
- **Deciders:** Tammy and Cedric for the optional mod metadata
- **Relates to:** ADR 0001 and ADR 0004 D1, D2, D4, D6 and D10

## Context

A failed renderer must not take the diagnostic UI down with it. The current
desktop entry is the game itself. The existing mod manifest preserves unknown
tables and the VFS already verifies Ed25519 signatures.

## Decision proposed

Use a separate desktop process and a local browser form. Keep a shipped
bootstrap pair and activate verified full versions side by side. A signed
catalogue authorizes the digest of an exact binary pair. Engine signing keys
are independent of mod trust. A player may separately pin an individual mod
publisher. The optional top-level update table is read only by maintenance.
It cannot alter mount order, game rules, network agreement or authorize code.

## Alternatives and consequences

An in-process Bevy form shares the failing renderer. A second native UI
toolkit adds platform packages and another graphics startup path. A browser
requires a functioning local browser, loopback network access, origin checks
and secret handling. The launcher retains a recovery path at the cost of
duplicate disk space. See [desktop maintenance](../MAINTENANCE.md) for the
data, approval and recovery contracts. The optional mod surface requires both
maintainers' review before adoption.
