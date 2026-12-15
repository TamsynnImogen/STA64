# PR #2040: Armada I sight checks use the team's own scan

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A1 `IsVisibleToTeam(h, team)` | Armada I scripts | true when the team or a confirmed ally sees the object | true when the team's own scan holds it (its units, its sensors, borrowed line-of-sight) | the original reads the object's own-team seen-by mask; an ally's sight does not set it |
| A1 `CountVisibleUnitsNearObject`, `GetNearestObjectNearMe`, `GetNearestObjectNearPosition` (viewing team), `GetNearestEnemy` | Armada I scripts | the viewing team's allied sight | the viewing team's own scan | same mask as `IsVisibleToTeam` |
| A1 `CountVisibleUnits(viewer, team, perceived, odf)` | Armada I scripts | allied sight; the boolean ignored; derelicts counted | own scan; with `perceived` and a team, the perceived team must match as well; derelicts left out | the call is the near-object counter at any distance |
