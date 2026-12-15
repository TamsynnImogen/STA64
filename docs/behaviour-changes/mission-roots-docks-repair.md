# PR #2092: Roots loader for mods: mining and trading stations, repair queues

Evidence grade: read from the executable, static (the Roots Lua mission loader binary and its
published source; the Armada II transfer berth, trading station, shipyard and repair ship
routines).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `dockedShip`, `isShipDocked`, `miningQueue`, `transferRates` on mining and trading stations | every Lua mission (MMM) | a permissive stub, counted as an unbound field | the craft at the transfer berth, whether there is one, the berth line, the class's unload rates | the loader binds them on its mining station class (not on starbases) |
| `transferRates.<resource> = x` | every Lua mission (MMM) | - | counted, no effect | the engine keeps the rates with the class, so a write changes every station of that class (class data, batch R8) |
| `station:buildFreighter()` | every Lua mission (MMM) | a permissive stub, counted | the class's free freighter at once: no cost, build time or cap, crew from the station; nil without one | the loader calls the routine that makes the free freighter after a weld |
| `dockingState`, `TradingStation.DockingState.*`, `dockedFerengi` on trading stations | every Lua mission (MMM) | a permissive stub, counted | the phase of the trader at the berth (0 with none); the Ferengi trader the station awaits | the loader reads the trading station's fields |
| `repairingShip`, `repairQueue` on yards and starbases | every Lua mission (MMM) | a permissive stub, counted | the ship docked at the repair berth; the repair line | the loader reads the shipyard's fields |
| `repairTarget` on repair ships | every Lua mission (MMM) | a permissive stub, counted | the ordered target; a write of a craft gives it one update of beam work without range, alliance or need checks, and the order stays | the getter reads the repair order's target; the setter writes the engine's one-shot repair pointer |
| `BuildQueue` edits on an evolver or an idle construction rig | every Lua mission (MMM) | rejected by the sim | accepted; they change what there is to change | the loader binds the build queue on both classes |
