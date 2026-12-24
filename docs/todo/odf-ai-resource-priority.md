# Computer freighters mine by the AI's resource priority (odf/ai-resource-priority)

## Needs your check

- [?] Bench (#1772), stock Armada II: a computer player whose next build-list entries cost mostly latinum, with its dilithium below the engine's target: its freighters should go to latinum nodes first (the build plan outranks the shortage). Read from the executable, not run on the bench.
- [?] Bench (#1772), stock Armada II: a computer player's freighter told to mine a named node should drop it at the station and mine the node nearest the station after unloading. Read from the executable, not run on the bench.

## Follow-ups

- [ ] The build-list position: the engine's AIP keeps a cursor into the build list that its planner advances; STA64's planner has none and takes the first row it has not built enough of, passing for good a row it has sat on for about two minutes of plans in which it could build it (unlocked and paid for) with no unit of it added (interim, an STA64 rule). The pass is for good: a row behind the cursor that later loses its units is not taken up again. A row's goal is the first row of the same unit, so a later row of a unit already built counts as met and the window skips ahead (interim). Roots patches several of the AIP planner's routines, which may move that cursor differently (not read).
- [ ] Timing: the engine ranks with the plan as it stands at the pick; STA64's computer player sends its plan when it changes, so the sim sees it a command delay later (interim).
- [ ] Multi-seed skirmish soak on stock Armada II and on Fleet Operations 3.x, Evolution and Roots installs: check that the computer players still gather every resource their races mine with the new ranking (only a single-seed soak on two stock Armada II maps was run; single games differ by run-to-run noise).
- [ ] Mission computer players (`ScriptedAi`) send no plan: their freighters rank by the team's shortage alone. This reaches missions now that a mission side's freighters choose as a computer player's (economy/mission-freighters). Whether the mission AI should send its AIP's plan as the skirmish AI does: open.
- [ ] Rounding: the engine computes the parts in floating point; STA64 in fixed point, taking the top of the last bit so decimal values convert as the engine's do. A value that lands within a hair of a whole number may still round the other way (interim).
- [ ] The engine treats a team's stock as zero when its per-team record is absent; when that happens was not read (STA64 always has a stock).
