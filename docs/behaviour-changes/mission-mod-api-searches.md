# PR #0000: Armada I team strength variables are computed; dead-centre searches answer 0

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `strength_team_1`..`8` engine variables in converted Armada I missions | Armada I scripts | kept the start value (-1), never recomputed | 0 from the mission's start, then every 20 s of game time the sum of the maximum damage pool of the team's craft, dying craft included | the original's AI module recomputes them so (the 0.1 s step is assumed for Armada I, not read) |
| `A1.strength_team_1()`, `A1.strength_team_2()` | Armada I scripts | raised (no strength metric) | the team's sum at the call | the original exports these as data, not functions: a direct call has no original answer, so it reads the variable's rule |
| A1/A2 `GetNearestObject(h)`, `GetNearestVehicle(h)` on a handle naming no live craft or station | all | not bound | 0 | deliberate deviation: the original crashes (reads through a null object) |
