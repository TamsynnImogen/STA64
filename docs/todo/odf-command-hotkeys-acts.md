# Command hotkeys: the cancel and capture commands

## Needs your check

- [?] Roots: queue several ships at a yard and press the key the install's input map gives the cancel command. One build should go per press, with its refund, and the rest of the queue should go on. With ships selected along with the yard, the same press should also stop the ships.
- [?] Stock Armada II: the cancel key and the Cancel button take one build per press; the button is greyed while nothing is being built or queued.

## Follow-ups

- [ ] `allowBuildQueuePop`: the Fleet Operations hooks refuse a cancel by the class of the queued item, STA64 by the class of the builder (hooks, static). Test the item's class instead (small: the check in `production::cancel_build`, the queue-delete click in `status_gpu.rs` and the stop's queue drop move from `builder.def` to the queued item's def, plus a test per site), then set the key `yes` again. The key is `partial` meanwhile.
- [ ] After a cancel the original closes the build menu unless the first selected producer has more than one entry queued (executable, static); STA64 leaves it open.
- [ ] INTERIM: a second cancel press before the view shows the first one names the same build again, and the sim refuses it, so one of two very quick presses can be lost.
- [ ] Capture outside Roots: STA64 has the attack form of the transport order in Roots only, so the command's pair and button do nothing in the other Armada II family games until the `ASSAULT` bench check in `docs/todo/docs-odf-verdicts-d1-craft-core.md` is done.
- [ ] A producer with a build that is also in a stop press whose key is the cancel key gets no stop at all, so its other stop effects (weapons, a pending deploy) are skipped while the HUD's cancel is what runs; if the HUD gives no cancel on that frame (a gate the orders system does not share), the press does nothing for it. Check that both gates agree (read only, not run).
- [?] Roots, shared key: with only yards selected, nothing in STA64 now clears a whole queue by key (the queue-item clicks and a rebound stop key still do); the original has the same single-item cancel on that key. Confirm that is wanted.
- [?] Cancel on a research station and on an evolving ship: the order is taken from the first job of the production view; check in a running game that a research item cancels and refunds as the original does, and that an evolver's cancel matches.
