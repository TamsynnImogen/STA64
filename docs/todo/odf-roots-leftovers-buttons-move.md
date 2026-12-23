# Roots leftovers: special buttons, hotkeys, avoidance and beneficial specials (PR #2303)

## Needs your check

- [?] `toggle`, Armada II family, beams only (the hologram has no such test): the engine drops a switch-off while the beam weapon's shot timer still runs, so a repeat ordered soon after a toggled beam went on leaves it on in reach, and out of reach switches it off on arrival instead of on at the new target; STA64 switches off at once. Which STA64 timer matches the weapon's shot timer is not established. Bench (#1772): order a tractor beam at a target, then at once at another in reach: does the beam stay on the first?

## Follow-ups

- [x] `toggle` switch-off out of reach: when the order cannot be held after the switch-off (the cast not ready, or the seat check fails), STA64 drops it; the engine keeps the order and fires once ready. Hold it in that case too. (done: `odf/toggle-transwarp-3d`: out of reach the targeted repeat is held whatever the switch-off did and whether or not the special is ready; in reach it triggers once and the order is spent; the engine does not wait to fire once ready, executable, static)
- [ ] `toggle` switch-off in reach: STA64 ends the order without asking whether the special may take the new target, and marks nothing; when the engine's may-hit test and its target mark run on that path is not read.
- [x] `toggle` re-order on a gate or fusion special: the wormhole-generator and fusing classes' own update is not read, so STA64 keeps refusing a targeted re-order while their special runs. (done for a gate with `needTarget = 1`: `odf/roots-gate-reorder`; the class default and the fusion moved to `docs/todo/odf-roots-gate-reorder.md`)

- [x] `beneficial`, commanded special: keep the last commanded special's `beneficial` per craft and apply the target test to a later attack order's target (see `docs/todo/odf-roots-target-score.md`); left out of this PR as a scope choice: it needs a per-craft snapshot record (#2049). (done: branch `wp/odf-beneficial-last-special`)
- [ ] `avoidanceClass`, guard order: the guard's station rule is now read (an offset taken where the guard stood when ordered, read in the ward's facing frame and anchored on the ward's goal while it moves, kept only while no enemy is chosen and the guard is near its far point; the Roots engine adds a visibility check on the ward). Replace STA64's own guard station with it and run the follow branch on that point (#2233).
