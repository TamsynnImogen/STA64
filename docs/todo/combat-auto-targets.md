# Which units a craft picks on its own (combat/auto-targets)

## Follow-ups

- [?] Any Armada II family game: ships on red alert beside an enemy derelict leave it alone, and fire at it on an attack order or on search and destroy.
- [ ] `[Roots]` Crewed units without a player: the original's red ships fire at a crewed ship of team 0 until its crew is gone (measured in Roots). STA64 counts a unit without a player as nobody's enemy. Read which relation the original gives team 0 in skirmish and in missions, and what it does to neutral stations and traders, before changing it.
- [ ] `[FO4 Roots]` A `cannonimp` with `hitMode` 0 still hits derelicts beside its target. The original's enemy test leaves them out for a human's craft that is not on search and destroy, unless a flag of its orders is set that is not identified (read from the executable and the hooks, static).
- [ ] `[A1]` Assist, search and destroy and attack without a target do not ask for a hiding nebula, though the idle pick does. Not compared with the original (paused).
