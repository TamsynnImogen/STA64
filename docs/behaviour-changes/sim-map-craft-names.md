# PR #2663: A ship keeps the name its map gave it when it is replaced

Evidence grade: read from the executable, static (how a craft's name is loaded from the map and set). Synthetic regression tests.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a name the map file gives a craft or station | A2, FO3, FO4, Roots, STA64's own | only shown; the simulation drew another name | the craft's name, set like a script's: a name in the class's `possibleCraftNames` takes that entry | the engine sets it as it loads the map |
| the same name when the ship is replaced (`replacementKeepName = 1`), promoted, separated or copied | A2, FO3, FO4, Roots, STA64's own | the new ship had the drawn name | it has the map's name | as above |
| `entity.name` of such a craft | FO4, Roots | the drawn name | the map's name | as above |
| a mission empties such a name | A2, FO3, FO4, Roots | the map's name showed again | the ship has no name of its own | as above |

Replays and saves now hold these names.
