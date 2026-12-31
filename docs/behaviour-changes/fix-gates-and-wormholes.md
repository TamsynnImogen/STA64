# PR #0000: Escorts go through wormholes, and gates at the map's edge take ships in

Evidence grade per row in the last column.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A guard whose ward goes into a wormhole | A2, FO 3.x, FO 4, Roots | stayed behind and flew the whole way to the far side | takes the same gate, whatever the travel switch, and guards on from the far side; one that is through first waits there | read from the executables, static |
| the same, when the gate refuses the guard (engines off, another team's gate, in Roots a class with `percentNebulaWarn = 0`) | A2, FO 3.x, FO 4, Roots | as above | its guard order ends | read from the executables, static |
| the same, when the gate goes before the guard is through | A2, FO 3.x, FO 4, Roots | not applicable | it guards on from where it is | STA64's own rule |
| the same, when the ward turns away again or is lost | A2, FO 3.x, FO 4, Roots | not applicable | the guard turns back to its ward, or stops | STA64's own; the original's flies on into the gate |
| A guard ordered while its ward is already diving into the gate | A2, FO 3.x, FO 4, Roots | as in the first row | goes in as well | STA64's own; the original's waits until the ward is out |
| A fighter whose carrier dives into a wormhole | FO 3.x, FO 4, Roots | was sent back to its carrier over the open map | goes in after it and flies for its carrier on the far side; into a temporary transwarp gate it goes as soon as its carrier is on the way there | read from the hooks, static; the part on temporary gates is STA64's own |
| Order onto a gate at or beyond the map's edge | every game with gates | the ship's goal was moved to the edge and no longer counted as the gate: every ship stopped at the edge | a ship the gate reaches from there goes in; for any other the order ends at the edge, and no route of its own leads it there | STA64's own rule; what the originals do there is not known |
| Gate lost while ships fly to it at warp | every game with gates | could all stop in one spot | each gets a place of its own, as ships on a plain move do | STA64's own rule |
| Absent `ClosedScale`, `OpenScale` | A1 | the gate was drawn at the same size open and closed | the two built-in sizes of the engine, as in the other games | read from the executable, static |
| Which end of a pair sounds `closeSound` | A2, FO 3.x, FO 4, Roots | a gate whose partner was gone kept its note of the last ship out and took it into a new pair | a broken or newly linked pair starts afresh | STA64's own rule; the original's record of the last exit was not read |
| A player's order into a wormhole for a ship in a mission's fleet | Roots | the ship stayed in the fleet, unless it was ordered alone | the ship leaves the fleet | read from the executable, static |
