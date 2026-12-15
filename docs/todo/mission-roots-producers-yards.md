# Roots loader for mods: producers, shipyards and research stations (#2028 R2, part 1)

## Needs your check

- [?] `rallyPoint` with no rally set reads the zero vector. The engine's raw field before any write is not measured; Armada II computes a default rally at each completion, which may also be what the field holds.
- [?] `BuildQueue:pop()` / `clear()` with a build in progress: the engine unlinks the list entry and keeps building, then takes the next entry off when it finishes. STA64 takes that next entry off at once, so `items` differs in between (same outcome).
- [?] `BuildQueue:push()` goes through the producer's ordinary queue rules (queue limit, research and officer-upgrade checks); the engine's routine checks only its ten-entry cap.
- [?] `timeRemaining` and `buildObjectTime` with nothing building read 0; the engine's timers keep their last value (not measured).
- [?] `lastBuilt` is tallied from the moment the script loads and is not saved (no mission save state yet, ADR 0010).

## Follow-ups

- [ ] Batch R2 part 2: mining and trading stations, repair queues (`dockedShip`, `isShipDocked`, `miningQueue`, `transferRates`, `buildFreighter`, `dockingState`, `dockedFerengi`, `repairingShip`, `repairQueue`, `Queue`, `OrientedQueue`, `repairTarget`).
