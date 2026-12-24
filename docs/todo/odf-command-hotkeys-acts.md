# Command hotkeys: the cancel and capture commands

## Needs your check

- [?] Roots: queue several ships at a yard and press the key the install's input map gives the cancel command. One build should go per press, with its refund, and the rest of the queue should go on. With ships selected along with the yard, the same press should also stop the ships.
- [?] Stock Armada II: the cancel key and the Cancel button take one build per press; the button is greyed while nothing is being built or queued.

## Follow-ups

- [x] `allowBuildQueuePop`: the class of the queued item refuses a cancel, not the builder's (hooks, static), at the cancel command, the queue-item click and the stop's queue drop. The key is `yes` again.
- [x] After a cancel the original closes the build menu unless the first selected producer has more than one entry queued (executable, static); STA64 leaves it open. Done in sweep/2026-12-24-leftovers: the button and the key close it alike.
- [x] INTERIM: a second cancel press before the view shows the first one names the same build again, and the sim refuses it, so one of two very quick presses can be lost. Done in sweep/2026-12-24-leftovers: a build already cancelled is skipped until the view shows it gone; one the sim refused is offered again after a second (STA64's rule).
- [ ] Capture outside Roots: STA64 has the attack form of the transport order in Roots only, so the command's pair and button do nothing in the other Armada II family games until the `ASSAULT` bench check in `docs/todo/docs-odf-verdicts-d1-craft-core.md` is done.
- [x] A producer with a build that is also in a stop press whose key is the cancel key gets no stop at all, so its other stop effects (weapons, a pending deploy) are skipped while the HUD's cancel is what runs; if the HUD gives no cancel on that frame (a gate the orders system does not share), the press does nothing for it. Check that both gates agree (read only, not run). Done in sweep/2026-12-24-leftovers: the orders system hands the producers it left out to the HUD, which gives each its cancel, or the stop when it has no build any more. The other stop effects are still skipped for a producer that takes the cancel, as the original's press is a cancel there.
- [?] Roots, shared key: with only yards selected, nothing in STA64 now clears a whole queue by key (the queue-item clicks and a rebound stop key still do); the original has the same single-item cancel on that key. Confirm that is wanted.
- [?] Cancel on a research station and on an evolving ship: the order is taken from the first job of the production view; check in a running game that a research item cancels and refunds as the original does, and that an evolver's cancel matches.
