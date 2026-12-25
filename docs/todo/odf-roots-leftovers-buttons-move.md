# Roots leftovers: special buttons, hotkeys, avoidance and beneficial specials (PR #2303)

## Follow-ups

- [x] `toggle` switch-off out of reach: when the order cannot be held after the switch-off (the cast not ready, or the seat check fails), STA64 drops it; the engine keeps the order and fires once ready. Hold it in that case too. (done: `odf/toggle-transwarp-3d`: out of reach the targeted repeat is held whatever the switch-off did and whether or not the special is ready; in reach it triggers once and the order is spent; the engine does not wait to fire once ready, executable, static)
- [ ] `toggle` switched off by a repeat order in reach: read whether the engine's may-hit test and its invalid-target mark run on that path; STA64 does neither.
- [x] `toggle` re-order on a gate or fusion special: the wormhole-generator and fusing classes' own update is not read, so STA64 keeps refusing a targeted re-order while their special runs. (done for a gate with `needTarget = 1`: `odf/roots-gate-reorder`; the class default and the fusion moved to `docs/todo/odf-roots-gate-reorder.md`)

- [x] `beneficial`, commanded special: keep the last commanded special's `beneficial` per craft and apply the target test to a later attack order's target (see `docs/todo/odf-roots-target-score.md`); left out of this PR as a scope choice: it needs a per-craft snapshot record (#2049). (done: branch `wp/odf-beneficial-last-special`)
