# PR #1792: Recycling yards and build-item limits follow each game

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II; the Dominion
War and Evolution engines run the stock Armada II yard loader unchanged) and read from the hook, static
(the three Fleet Operations hooks). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `decommissionFacility` absent on a `shipyard` | Sta2Classic, Fo3, FleetOps4, Fo4 | the yard takes no decommissioned ships | it takes them | the Armada II yard loader defaults the key on |
| `decommissionFacility = 1` on a `starbase` | Sta2Classic, Fo3, FleetOps4, Fo4 | the starbase takes decommissioned ships | it does not | the Armada II starbase class turns the flag off after loading |
| `decommissionFacility = 1` on any station | Sta1Classic | the station takes decommissioned ships | the key is not read; no Armada I yard takes them | Armada I has no such key |
| negative `dilithiumRecyclingFraction` / `metalRecyclingFraction` | every profile | clamped to 0: the yard paid nothing back | the yard's race fraction applies | the loader's default is negative and means "use the race's" |
| `buildItem#` past the engine's item count | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | every authored item was offered | items past the engine's fixed count are ignored (Native still reads all) | each engine reads a fixed number of items |
| `pushBuildItem#` | Sta1Classic, Sta2Classic | queued on completion | not read | neither Armada executable has the key |
| `pushBuildItem#` on classes other than shipyard, starbase, research | every profile | queued on completion | not read | the hooks read it only in the shipyard and research station loaders |
