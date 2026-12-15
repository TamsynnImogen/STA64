# Roots loader for mods: mining and trading stations, repair queues (#2028 R2, part 2)

## Needs your check

- [?] `miningQueue` / `repairQueue` `direction`, `offset` and `endOffset` come from STA64's dock and repair berth data with the engine's rule (step back 25 units until clear of the station's radius; the end moved back by the diameters in line). The original's vectors are not measured, and whether the craft at the berth still counts in the line's length is not established.
- [?] `repairQueue.entries` includes the ship docked at the repair berth, as STA64's repair line does; whether the engine's queue still lists it once docked is not established.
- [?] `dockedFerengi` turns nil once the Ferengi trader has unloaded; the engine clears it when the trader leaves the berth (one exit step later).
- [?] `dockingState` reads 3 (Exit) while a trader leaves the berth; the engine holds 3 for one update and then resets to 0, while STA64's trader holds the berth until it is clear.
- [?] `transferRates.crew` and `.officers` read 0: STA64 reads no crew or officer transfer rate from the ODF, which the engine does.
- [?] `repairTarget = craft` gives the beam's systems, hull (and, where the beam repairs shields, shield) work for one update; the engine's routine also fires the repair weapon at the craft, which STA64 does not show.
- [?] `buildFreighter()` hands out the freighter as a pending handle (resolved on the next update), like `Entity.add`; the engine answers it at once.
- [?] `buildFreighter()`'s freighter starts as the free freighter after a weld does (it heads for the nearest resource node); the engine's routine adds it to the station's berth line and orders it to queue there (review of #2092).

## Follow-ups

- [ ] `buildFreighter()` skips the spawn-cloak step the weld path runs (`cloak_built_units`): on Roots a freighter class whose cloak engages when built would come out uncloaked; call `cloak_spawned_unit` on the new freighter (review of #2092).
- [ ] `transferRates.<resource> = x` is counted with no effect: the engine's rates belong to the class (batch R8, class data overrides).
- [ ] A `BuildQueue:push()` on an evolver is accepted and changes nothing (STA64's evolver queue admits only the build order's checks); the engine appends up to ten entries.
