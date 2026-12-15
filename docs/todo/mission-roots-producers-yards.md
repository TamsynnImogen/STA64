# Roots loader for mods: producers, shipyards and research stations (#2028 R2, part 1)

## Needs your check

- [?] `rallyPoint` with no rally set reads the zero vector. The engine's raw field before any write is not measured; Armada II computes a default rally at each completion, which may also be what the field holds.
- [?] `BuildQueue:pop()` / `clear()` with a build in progress: the engine unlinks the list entry and keeps building, then takes the next entry off when it finishes. STA64 takes that next entry off at once, so `items` differs in between (same outcome).
- [?] `BuildQueue:push()` (Fo4): the loader calls the engine's queue push, which the Roots hook wraps only to count the item in its tech tree; it checks nothing but the queue cap and charges nothing. So a script push appends the item when the queue is below its fixed cap and does nothing otherwise, without research, officer, upgrade, availability or cost checks (a pay-on-queue producer does not charge it; a pay-at-start producer charges when the build starts, as usual). STA64 sends it through the producer's ordinary queue rules: bypass them for this path. (build-ready: Roots: engine push with cap test only, hook callback adds tech-tree bookkeeping, no checks or costs (executable and hook, static). A2, FO 3.x, FO 4: no such Lua call)
- [?] `timeRemaining` and `buildObjectTime` with nothing building read 0; the engine's timers keep their last value (not measured).
- [?] `lastBuilt` is tallied from the moment the script loads and is not saved (no mission save state yet, ADR 0010).

## Follow-ups

- [x] `BuildQueue` edits on an evolver, and on a construction rig that welds nothing, are rejected by the sim (`production/script.rs` admits only producer stations and welding rigs), while the Lua side binds `buildQueue` on both and the handbook lists them. Admit the evolver's one-item queue (pop, clear, remove, complete) or narrow the binding and the handbook (review of #2084).
- [x] The pop test does not tell "keep the started head" from "drop the head" (both leave three entries and a build running); add a case that checks which entry went, and one for pop on a head that has not started (review of #2084).
- [x] Batch R2 part 2: mining and trading stations, repair queues (`dockedShip`, `isShipDocked`, `miningQueue`, `transferRates`, `buildFreighter`, `dockingState`, `dockedFerengi`, `repairingShip`, `repairQueue`, `Queue`, `OrientedQueue`, `repairTarget`).
