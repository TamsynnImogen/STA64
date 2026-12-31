# Micro drain shot path and lost target (PR #2546)

## Follow-ups

- [ ] Micro drain inside a planet (Armada II family): the engine expires the shot when its place is inside a planet; STA64's sim and drawing fly it through (not modelled).
- [ ] Micro drain drawing, target the sim drops but the drawing still holds (review): the drawing decides on its own whether the shot holds its target and reads the class cloak's `phased` flag, not a Fleet Operations cloak control's per-craft phase switch, and does not see the sim's warp-in pass (`Specials::passes_ordnance`); in either case the sim drops the shot with no hit while the drawing waits on the target's aim point until `lifeSpan` (without it, while the target lives) (INTERIM). Fix: put the sim's held special shots in the `WorldView` (as `shot_rows`) and draw a micro drain as lost once the sim no longer holds it.
- [ ] Micro drain tests (review): no test covers the hit where the step crosses a raised shield (and ordnance that ignores shields), the loss on a phase cloaked target, or the dying target reached with no drain.
- [ ] Micro drain in Armada I: its flight was not read; STA64 keeps the plain chase there.
