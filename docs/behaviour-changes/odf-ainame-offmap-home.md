# PR #2554: aiName: marauders come from and return to a home off the map

Evidence grade: read from the Roots executable, static; the routine is the same in stock Armada II, Fleet Operations 3.x and 4.0.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| marauders a match sends in: where they arrive | Sta2Classic, Fo3, FleetOps4, Fo4 | at the middle of a map edge, in plain sight | at a random point outside the map, which is their home; they wait there | the spawner picks such a point, and the salvage controller's home is where its craft came into play |
| the same: where a tow ends | Sta2Classic, Fo3, FleetOps4, Fo4 | at the nearest map edge, where both left the match | at that home; the derelict is gone, the marauder is repaired, stays and comes for the next one | the controller never leaves the match |
| the same: arrival limit | Sta2Classic, Fo3, FleetOps4, Fo4 | a marauder that left with its tow made room for another | it counts until it is destroyed | the spawner counts the live salvage controllers |
| map edge for a scavenger and the derelict it tows | Sta2Classic, Fo3, FleetOps4, Fo4 | held both, if they started on the map | holds neither | the controller lifts the map limit from both on every update |
| a way home with a tow that ends elsewhere | Sta2Classic, Fo3, FleetOps4, Fo4 | the scavenger tried the same home again, silently | it takes a new home at a random point outside the map, and the owner is warned again | the controller does so from the second way home of a tow on |
| the owner's warning when a derelict is taken within reach of the scavenger's home | Sta2Classic, Fo3, FleetOps4, Fo4 | said | not said; the derelict is gone at once | the warning goes with the order home |
