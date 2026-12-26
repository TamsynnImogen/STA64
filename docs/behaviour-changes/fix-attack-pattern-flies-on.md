# PR #2896: Ships keep flying their attack pattern

Evidence grade: the first row read from the executables, static; the others are STA64's own rules, not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| circle and cloverleaf patterns, in an attack and in Search and Destroy | Sta2Classic, Fo3, FleetOps4, Fo4 | the next point of the pattern counted as the end of a move order once it lay within `tooCloseToTurn`: round a small target the ship braked, stood there and fired from the spot | the ship steers at the point at `combatSpeed` and never arrives | the pattern routine steers straight at its point, without an arrival test or braking |
| circle and cloverleaf with the next point off the map or inside a solid | Sta2Classic, Fo3, FleetOps4, Fo4 | the ship flew to the map's edge or the solid's and stood there | it flies the free part of a circle to and fro, and goes on with the next free point of a cloverleaf; with no free point (a pattern inside the station it is flown round) it flies along the edge | STA64's own: the ship would otherwise have the point beside itself for good |
| fly-by run on which the ship came to a stand | Sta2Classic, Fo3, FleetOps4, Fo4 | the run went on, so the ship stood, or pushed against the map's edge, until its attack ended | the next run starts from there, on the other side | STA64's own: a run ended only near its last point |
