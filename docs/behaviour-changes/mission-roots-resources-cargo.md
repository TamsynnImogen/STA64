# PR #2097: Roots loader for mods: resource nodes, cargo ships, planets, colony ships and special energy

Evidence grade: read from the loader source and binary, static (the Roots Lua mission loader);
the engine fields it reads are named in the loader source.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `specialEnergyValue = x` | every Lua mission (MMM) | counted, no effect | sets the maximum special energy to `x`, not the energy | the loader's setter writes the maximum (a bug in the loader, kept for compatibility) |
| `maxSpecialEnergy` | every Lua mission (MMM) | a permissive stub, counted as an unbound field | the unit's maximum special energy; a write sets it raw (0 to 1e9); the refill and energy edits clamp to it | the loader reads and writes the raw maximum |
| `resources` on a resource node | every Lua mission (MMM) | a permissive stub, counted | the node's amount of each resource by name and alias; a write sets it (0 to 1e9); `crew` and `officers` read 0, a write to them is counted | the loader's container over the node's per-resource amounts |
| `resources` on anything else | every Lua mission (MMM) | a permissive stub, counted | nil, counted | the original dereferences a null interface and crashes |
| `cargoAmount`, `cargoName`, `currentCargo`, `destinationStation`, `full`, `maxCargo`, `nextCargo`, `startStation`, `trading` on cargo ships | every Lua mission (MMM) | a permissive stub, counted | the ship's hold and trade route | the loader binds them on its cargo ship class |
| `colonyShip`, `maxPopulation`, `population`, `populationLevel` on planets; `Planet.PopulationLevel` | every Lua mission (MMM) | a permissive stub, counted | the colonizing ship, the level's cap, the population (a write is `SetPlanetCivPop`'s), the class level | the loader binds them on its planet class |
| `planet`, `colonists`, `initialColonists`, `initialPopulation` on colony ships | every Lua mission (MMM) | a permissive stub, counted | the counters of the colonize order; a write changes them (counted without an order) | the loader reads and writes the colony ship's raw fields |
