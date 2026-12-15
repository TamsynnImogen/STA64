# PR #NNNN: Roots mission API batch R3 part 2: freighters, resources, mines and wormholes

Evidence grade: read from the loader source and binary, static (the Roots Lua mission loader);
the engine fields and rules it reads are read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `amount`, `resource`, `spaceRemaining`, `maxAmount`, `getMaxAmount`, `droppingOff`, `source`, `station` on freighters | every Lua mission (MMM) | a permissive stub, counted | the freighter's hold and job; `amount` and `resource` writes set the hold | the loader binds them on its freighter class |
| `infinite`, `miner`, `orbitalStation` on resource nodes | every Lua mission (MMM) | a permissive stub, counted | the node's never-depletes flag (written as a sim edit), the freighter working it, its orbital station | the loader's resource interface |
| `infinite`, `miner`, `orbitalStation` on anything else | every Lua mission (MMM) | a permissive stub, counted | nil, counted | the original dereferences a null interface and crashes |
| `oldRace`, `hasShields` on planets | every Lua mission (MMM) | a permissive stub, counted | the holder's race (nil when none); false | the loader binds them on its planet class |
| `orbitalOmega`, `numberOfHoldingBeams` on orbital stations | every Lua mission (MMM) | a permissive stub, counted | the bearing round the planet (a write moves the station); the holding beams on it | the loader binds them on its orbital station class |
| `state`, `timeLeft` on ion storms, `timeLeft` on utritium balls; `IonStorm.State`, `Mine.State` | every Lua mission (MMM) | a permissive stub, counted | the storm's phase and the seconds left of its hold or the ball's life; a write sets them | the loader binds them on its storm and ball classes |
| An ion storm's hold | every profile | its class's `lifeTimer` | what its life leaves after growing and shrinking (the same until a script writes `timeLeft`) | a script write moves the storm's end |
| `allowConstruction` on nebulae | every Lua mission (MMM) | a permissive stub, counted | the class's `canWeBuildInHere`, then what a script wrote | the loader binds it on its nebula class |
| `name` on wormholes | every Lua mission (MMM) | the unit name | the gate's display name, "" until written (127 characters kept) | the loader's wormhole class has its own `name` |
| Resource node "never depletes" | every profile | the node's data only | a mission's write, saved with the match, in place of the data | `ResourceInterface.infinite` writes the engine's flag |
