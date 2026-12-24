# Command hotkeys: the cancel and capture commands

## Needs your check

- [?] Roots: queue several ships at a yard and press the key the install's input map gives the cancel command. One build should go per press, with its refund, and the rest of the queue should go on. With ships selected along with the yard, the same press should also stop the ships.
- [?] Stock Armada II: the cancel key and the Cancel button take one build per press; the button is greyed while nothing is being built or queued.

## Follow-ups

- [ ] `allowBuildQueuePop`: the Fleet Operations hooks refuse a cancel by the class of the queued item, STA64 by the class of the builder (hooks, static). Test the item's class instead, and set the key's grade again.
- [ ] After a cancel the original closes the build menu unless the first selected producer has more than one entry queued (executable, static); STA64 leaves it open.
- [ ] INTERIM: a second cancel press before the view shows the first one names the same build again, and the sim refuses it, so one of two very quick presses can be lost.
- [ ] Capture outside Roots: STA64 has the attack form of the transport order in Roots only, so the command's pair and button do nothing in the other Armada II family games until the `ASSAULT` bench check in `docs/todo/docs-odf-verdicts-d1-craft-core.md` is done.
