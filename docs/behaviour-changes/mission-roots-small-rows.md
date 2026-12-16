# PR #2149: Roots mission Lua: entity.omega rule settled and map nebula handles

Evidence grade for every row: read from the loader source, static (the spin weights also from the
executable, static).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `EntityFinder` results | all with Lua missions | units only | units, then the map's nebulae still there; a map nebula belongs to the neutral team, so a finder for the neutral team lists them too | the loader's finder walks every live object, nebulae included, and its `player` always answers a team |
| map nebula `deltaRoll`, `deltaPitch`, `deltaYaw` | all with Lua missions | no handle to write them on | written on the nebula's handle, a drawn map nebula tumbles by them in place of its own weights | the loader writes the nebula's own weights, which the drawing reads |
