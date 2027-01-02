# Loss costs, invincibility and shield draw per game

## Needs your check

- [x] #1772 #1681 Roots repeat build (zero-ratio missile reflector): what a repeated job does at the head of the queue when resources run short (waits or is dropped). (done: it waits like any other job and blocks the jobs behind it, dropped only when its prerequisites fail; read from the executable and hooks, static; STA64 already does this)
- [?] #2948 #883 A second shield remodulation on an object already remodulated: STA64 extends the running one to the later end; the original creates no second timed effect and gives the second one no time (whether it clears the flag at once is not read). The same question for a craft an FO boarding party has just taken.
- [ ] #883 Armada I (paused) `shieldsReturned`: the engineering team's routine beyond the key read is not traced; STA64 restores the hull pool to the factor, capped at one.

## Follow-ups

- [x] #883 Roots `shieldScale` on the shields-down drawing: the original's shield draw multiplies by it only for an object drawn with its own scale, which craft normally are not (gate static, craft unscaled inferred); STA64 scales the shields-down drawing by it. Settle with the item above. (done: neither the shields-down drawing nor the cap of a craft drawn at its own size is scaled; the craft is scaled only when the strategic camera enlarges a small one, read from the executable, static)
- [x] #883 Roots `shieldScale`: the craft's selection effect is drawn `shieldScale` times larger (executable, static). (done in part, odf/shieldscale-size: the Armada II look's selection bubble; the default Roots marker is open in docs/todo/odf-shieldscale-size.md)
- [x] #883 `shieldGeometryName`: the engine matches the name without regard to letter case, and Armada I knows every Armada II family type but the last (executable, static); STA64's lookup is case-sensitive and gives Armada I only the first two. The lookup is in the shield-hit renderer of #2203: change it after that merges. (done: matched without regard to letter case in Armada I and the Armada II family, Native exact; Armada I knows seven types)
- [x] #1993 `destroyed*Cost`: the charge is scaled by the unit cost modifier times, for a computer seat outside a scripted mission, the resource-cost slider times the seat's difficulty handicap; STA64 has no per-seat computer difficulty, cost slider or unit cost modifier option yet, so it charges the plain value (equal to the original's for human seats and missions with the default modifier). (the difficulty handicaps are applied in PR #2481; what remains, the match options and the other payouts, moved to `docs/todo/odf-ai-handicaps.md`)
