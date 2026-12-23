# aiName (Roots): the damaged-ship key takes only drawn units; the scavenger's warning (PR #2553)

## Needs your check

- [?] Roots: the damaged-ship key close to a large damaged station or ship that shows at the screen's edge, and with a damaged unit a mission script hides (never taken) (#1772).
- [?] Roots, stock Armada II, Fleet Operations: when a scavenger takes one of your derelicts in tow, the computer's scavenger line is heard once (#2400).

## Follow-ups

- [ ] The original does not draw a craft while a yard recycles it, so the Roots damaged-ship key passes it over; STA64 goes on drawing it, and the key takes it. The view does not say which craft is being recycled (read from the executable, static) (#2400).
- [x] The original also says the scavenger line again when it orders the way home anew after a failed one; STA64 has no failed way home for a tow yet (`odf-ainame-scavenger-tow.md`) (#2400). (done in `odf-ainame-offmap-home.md`'s PR)
- [ ] The original does not draw a unit beyond its class's culling distance, so the Roots damaged-ship key passes it over; STA64 draws units farther out in normal play and takes what it draws (#2400).
- [x] A scavenger that takes a derelict in tow while already at its home steals it at once in the original, without the warning, which goes with the order home; STA64 warns first (`ferengi.rs`, `step_salvage`: send the event only on the way home) (read from the executable, static) (#2400). (done in `odf-ainame-offmap-home.md`'s PR)
