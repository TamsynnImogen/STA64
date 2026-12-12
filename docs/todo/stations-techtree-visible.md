# Ship-upgrade pods and repair-yard choice per game (#1817, part of #1787)

## Needs your check

- [?] Bench (#1772): in Dominion War a level-2 shield pod raises shield capacity and a level-3 weapon pod raises weapon damage (Fo3, read from the hook, static).
- [?] Bench (#1772): Dominion War runs the hook's repair-yard routine (2 seconds per queued ship): its call site was not confirmed.
- [?] Bench (#1772): in a stock Armada II team game, a ship ordered to repair without a named yard does not pick a team mate's yard.

## Follow-ups

- [ ] Fo3 `buildItem#Availability` / `buildItem#AvailabilityParent` (#1787): build-button visibility by the team's race (flags 1/2), the tech tree (4/8) and the fleet-cap helper's two results (16/32, 64/128), with the parent link (0 takes the parent's visibility, -1 its opposite). The fleet-cap helper's second result (a race-bound vessel class whose race must be alive among the teams) needs tracing before the 64/128 flags can be modelled.
- [ ] Armada I below-grid placement (#1787): moons (`scrap` class), the black hole and wormholes default to `moveBelowCombatArea` and sit at the combat floor minus `distanceBelowGrid`; STA64 applies the depth to wormhole transits only. Decide whether the depth moves the sim position or only the drawn one (moons are mining targets; wait for #1811).
- [ ] Fleet Operations repair-yard ties: the replacement routine's score is float; STA64 keeps its fixed-point score and first-tie rule.
- [ ] Ship-upgrade pods in Fo3: two pods of different levels write the same field in the original, so the later-built one wins; STA64 keeps the higher level while both stand.
