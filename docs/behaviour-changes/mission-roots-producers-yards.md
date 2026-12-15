# PR #2084: Roots loader for mods: producers, shipyards and research stations

Evidence grade: read from the executable, static (the Roots Lua mission loader binary and its
published source; the Armada II producer build routines).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `buildQueue`, `lastBuilt`, `buildObjectTime` on producers | every Lua mission (MMM) | a permissive stub, counted as an unbound field | the build queue object, the unit last finished, the build time of the build in progress | the loader binds them on its producer class |
| `BuildQueue` `empty`, `items`, `timeRemaining`, `push`, `pop`, `clear`, `remove`, `complete` | every Lua mission (MMM) | no such object | read the queue; change it through a new script edit | the loader calls the engine's queue routines |
| `BuildQueue:pop()` / `clear()` with a build in progress | every Lua mission (MMM) | - | the build in progress keeps going; the entry behind it (pop) or every other entry (clear) goes, nothing is refunded | the engine unlinks list entries only; it keeps building the current class and takes the next entry off when it finishes |
| `builder`, `buildClass` on a station under construction; `constructionObject` on a rig | every Lua mission (MMM) | a permissive stub, counted | the rig, the class being built, the site | STA64 has no separate construction object: the station being welded stands in for it |
| `pods` on a research station, `station` on a pod | every Lua mission (MMM) | a permissive stub, counted | its pods by slot; its station | the loader binds them on its research station and pod classes |
| `rallyPoint` on yards, starbases, trading stations | every Lua mission (MMM) | a permissive stub, counted | the rally point; a write is a rally order; the zero vector with none set | the loader reads and writes the raw rally vector; the unset value is not measured |
