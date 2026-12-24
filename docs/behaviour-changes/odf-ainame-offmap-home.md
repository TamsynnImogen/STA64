# PR #2554: aiName: marauders come from and return to a home off the map

Evidence grade: read from the Roots executable, static; the routines are the same in stock Armada II, Fleet Operations 3.x and 4.0. The Armada I rows are read from its own executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| marauders a match sends in: where they arrive | Sta2Classic, Fo3, FleetOps4, Fo4 | at the middle of a map edge, in plain sight | at a random point outside the map, which is their home; they wait there | the spawner picks such a point, and the salvage controller's home is where its craft came into play |
| the same: where a tow ends | Sta2Classic, Fo3, FleetOps4, Fo4 | at the nearest map edge, where both left the match | at that home; the derelict is gone, the marauder is repaired, stays and comes for the next one | the controller never leaves the match |
| the same: arrival limit | Sta2Classic, Fo3, FleetOps4, Fo4 | a marauder that left with its tow made room for another | it counts until it is destroyed | the spawner counts the live salvage controllers |
| map edge for a scavenger and the derelict it tows | Sta2Classic, Fo3, FleetOps4, Fo4 | held both, if they started on the map | holds neither | the controller lifts the map limit from both on every update |
| a way home with a tow that ends elsewhere | Sta2Classic, Fo3, FleetOps4, Fo4 | the scavenger tried the same home again, silently | it takes a new home at a random point outside the map, and the owner is warned again | the controller does so from the second way home of a tow on |
| the owner's warning when a derelict is taken within reach of the scavenger's home | Sta2Classic, Fo3, FleetOps4, Fo4 | said | not said; the derelict is gone at once | the warning goes with the order home |
| how long a tow lasts, players' and marauders' alike | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 (and Native) | until the tractor ordnance's `lifeSpan` ran out | no time limit: until the target is lost, its engines work again, the break distance is passed or the weapon is switched off | the beam counts that life down but never tests it |
| a seat left with derelicts alone, ships or stations | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, outside scripted missions | stayed in the match | does not count: once the seats that do are all allied they win and it is eliminated, on that tick; while others still fight it keeps its orders and counts again once a derelict is crewed | the last-seat test, run on every update, skips derelicts |
| a seat whose last ship is towed away | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | stayed in the match | is eliminated | it has nothing left to count; in a scripted mission and in Native too, as when that ship is destroyed |
| a seat whose only craft is a replacement result still warping in | Fo3, FleetOps4, Fo4 | was eliminated when it lost its last other unit to damage | is left out until the result arrives, and loses if the others are all allied before that | the result has no side while it flies |
