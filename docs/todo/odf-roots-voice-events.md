# Unit voice events per game (PR #2325)

## Needs your check

- [?] `constructionVoice` (#1772): in stock Armada II and Roots, cancel a running research at a research station: one line or two (its research-cancelled line, then the construction-cancelled line)? STA64 says both, as the executable reads (#2318).

## Follow-ups

- [ ] Shift press of a special button whose craft all have it on: the original still gives an order with the activate flag (toggle stays on, attack line; an aimed weapon is re-fired); STA64 gives no order and says nothing. Also remove the stale "no Shift variant" INTERIM in `special_voice`.
- [ ] `constructionVoice`: a mission script's build queue removal says no cancel line; its engine path is not compared with the queue delete and the stop, which do.
- [ ] `constructionVoice`: engine cancel paths STA64 does not take: a construction rig that cancels its own running build when its build check fails (probably an invalid site, not traced); a tech assimilator that cancels its running research when its stolen technology changes (research or upgrade line, then the producer line; no Roots class takes it, and STA64 has no such producer); the evolver's cancel sound, said before its cancel line.
- [ ] `constructionVoice`: STA64 drops a running build without a cancel line on paths the engine was not compared on: a move or attack order (the engine not traced for these), other orders, colonising, recycling, detonation, capture and transfer.
- [ ] `insufficientOfficersEvent` and the shortage lines: the hooks compare the dilithium cost times the team's cost modifier against the stock plus one half, and only for races that use dilithium; STA64's refusal test compares the scaled cost against the stock.
- [ ] Shortage lines, Roots: a refused start short of biomatter says no line; the Roots engine reroutes that advisor line by a field of the local player's race that has not been read. Roots data reaches this gap: Roots replacement weapons have biomatter costs (#2328).
