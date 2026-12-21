# PR #2404: ODF: attackPower scores targets per game

Evidence grade: read from the executable (stock Armada II and the Roots engine, the same
routine; the Fleet Operations hooks leave it alone), static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `attackPower`, nearest fallback of an attack without a commanded target (also the guard's pick) | Sta2Classic, Fo3, FleetOps4, Fo4 | the candidate with the nearest centre on the map plane | the candidate with the nearest surface: the 3D centre distance less both bounding radii; ties still go to the lower id | the engine ranks its nearest candidate from surface to surface |
