# `hitCondition` from 3 up (combat/hit-condition)

## Follow-ups

- [?] Armada II, Fleet Operations and Roots: a harmful area special without `hitCondition` also hits your own and allied ships and stations beside the caster; with `hitCondition = 2` it spares them.
- [?] Roots: a support ship's energy drain clicked on an enemy drains a damaged ship of your own side in range, or nobody, and pays either way.
- [?] Roots: an area weapon that repairs reaches your own damaged ships and no enemy beside them.
- [ ] `[FO3 FO4]` Bench check: an `areacannon` with `hitCondition` 3 to 5 beside a ship whose cloak is still engaging or disengaging: Fleet Operations 3.x and 4 leave it out (read from the hooks, static); Roots hits it (measured).
- [ ] `[A2 FO3 FO4 Roots]` An `areacannon` with nobody in range fires one shot at a random point at its range (read from the executables, static). STA64 pays and reloads but shows no shot.
- [ ] `[A2 FO3 FO4 Roots]` An `areamissile` takes planets whatever the planet keys say (read from the executable, static). STA64 still asks for an enemy planet and one of the keys.
- [ ] `[A2 FO3 FO4 Roots]` The engine overload and the shield disruptor on an area launcher never ask the planet keys, so an `areacannon` with `targetEnemyPlanetsOnly = 1` still hits ships; the original's cannon hits only planets then, and only with `targetEnemyPlanets = 1` (read from the executable, static).
- [ ] `[A1]` Whether an area launcher's search asks for a cloak was not compared; STA64 leaves out fully cloaked ships for the engine overload and the shield disruptor.
- [x] `[A2 FO3 FO4 Roots]` The computer player's score of an area launcher without `needTarget` does not ask whether anyone is in range, so a computer can pay for a launch that hits nobody. Look up what the original's computer asks.
- [x] `[Roots]` The computer player never casts an area launcher's energy drain: its scores have no entry for the micro drain. Look up whether the original's has one.
