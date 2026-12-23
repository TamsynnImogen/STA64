# toggle: hologram run-out (PR #2478)

## Follow-ups

- [ ] `toggle` gap, Armada II family beams: the engine drops a switch-off while the beam weapon's shot timer still runs (the hologram has no such test). Needs the value the shot timer is reset to when the beam goes on and how it counts, plus the order of weapon update against the craft update within a tick (not measured; `odf-roots-leftovers-buttons-move.md` has the bench question).
- [x] `toggle` gap, Armada II family: an out-of-reach repeat that cannot be held when ordered (weapon not ready) is kept by the engine as a stored special order and fires when ready; STA64 drops it after the switch-off. What the engine does for a stored order of a weapon that cannot fire is not traced; the "another seat" part is not an engine rule (ownership is checked on the order path). (done: `odf/toggle-transwarp-3d`: out of reach the targeted repeat is held whatever the switch-off did and whether or not the special is ready; in reach it triggers once and the order is spent; the engine does not wait to fire once ready, executable, static)
- [x] `toggle` gap, gate and fusion classes: the update for a targeted repeat is not read; low value, as stock data has no gate that needs a target. (done for a gate with `needTarget = 1`: `odf/roots-gate-reorder`, rule read from the executable, static; the rest in `docs/todo/odf-roots-gate-reorder.md`)
- [ ] `toggle` gap, Fleet Operations hooks: the toggle cannon flips its own active state per request; no shipped Roots cannon sets the key, so a data check of the Fleet Operations 3.x, 4.0 and Evolution content comes first.
- [?] Hologram run-out, bench (#1772): switch a hologram generator off and watch whether the disguise stays for a short moment; whether the model fades is not known (nothing read says it does).
- [x] Test `a_hologram_ordered_on_again_while_running_out_has_no_gap` also passes without the change (a re-order always shows the new projection); assert the projection on the tick between the switch-off and the re-order too, so it fails on a gap.
- [x] Run-out end is not checked by `Federation::valid` on load (a `lapses` far beyond the run-out would be accepted); low, pre-alpha saves need not load.
- [?] The run-out length is inferred (top-up to a minimum remaining time while on); confirm on the bench that it is not longer than the original's.
