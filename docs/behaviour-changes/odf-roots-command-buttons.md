# PR #NNNN: ODF: command button slot and colour keys per game

Evidence grade for every row: read from the executable, static (stock Armada II); the Fleet Operations 3.x, Evolution and Roots engines run the same yard routines unchanged and their hooks run them before their own reads (derived). No shipped unit of any game takes either changed path.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `decommissionFacility = 1` on a `starbase` | Sta2Classic, Fo3, FleetOps4, Fo4 | the starbase takes no decommissioned ships | it takes them; without the key it still takes none | the starbase loader reads the key with its class template's off value as the default |
| `decommissionFacility = 1` on a class other than the yard classes | Sta2Classic, Fo3, FleetOps4, Fo4 | the station takes decommissioned ships | the key has no effect | only the yard loader reads the key |
