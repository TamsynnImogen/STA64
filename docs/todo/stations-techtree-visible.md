# Ship-upgrade pods and repair-yard choice per game (#1817, part of #1787)

## Needs your check

- [?] Bench (#1772): in Dominion War a level-2 shield pod raises shield capacity and a level-3 weapon pod raises weapon damage (Fo3, read from the hook, static).
- [?] Bench (#1772): Dominion War weighs a yard's queue 2 seconds per ship (the hook patches the call to its repair-yard routine; static).
- [?] Bench (#1772): in a stock Armada II team game, a ship ordered to repair without a named yard does not pick a team mate's yard; and whether a ship can still be sent to a team mate's yard by naming it (static covers only the choice without a named yard; STA64 now refuses both).

## Follow-ups

- [ ] Armada I below-grid placement (#1787): moons (`scrap` class), the black hole and wormholes default to `moveBelowCombatArea` and sit at the combat floor minus `distanceBelowGrid`; STA64 applies the depth to wormhole transits only. Decide whether the depth moves the sim position or only the drawn one (moons are mining targets). (build-ready: No per-game rule needed for the decision: Armada I places moons (`scrap` class), the black hole and wormholes at the combat floor minus `distanceBelowGrid` when `moveBelowCombatArea` is set (executable, static, #1787); which STA64 position carries the depth (sim or draw) is a STA64 design choice (moons are mining targets, so mining reach must use the same position))
- [x] Fleet Operations repair-yard ties: the replacement routine's score is float; STA64 keeps its fixed-point score and first-tie rule. (accepted: Tie score difference negligible)
- [ ] Ship-upgrade pods in Fo3: two pods of different levels write the same field, so the most recently built pod sets the value; follow the stock engine-pod path (newest pod writes) for Fo3 shield and weapon pods. (build-ready: Fo3: latest built pod wins. Stock A2, FleetOps4, Fo4: keep their existing rules. A1: paused)
