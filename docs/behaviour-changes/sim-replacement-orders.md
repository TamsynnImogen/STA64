# PR #2657: A replaced ship carries on with its order

Evidence grade: read from the three Fleet Operations hooks and the engine's order handling (static); that a finished move is not handed on and that a running move and a repair trip are was measured in Roots. Synthetic regression tests.

All rows: `replacementMaintainOrders = 1`, by the order the old ship was carrying out.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| priority repair | FO3, FO4, Roots | became a plain repair | stays a priority repair | the hooks record the order as it is |
| decommission | FO3, FO4, Roots | became a move to the yard | the new ship is decommissioned | as above |
| on its way to a yard for repair | FO3, FO4, Roots | often a move to the yard's centre; a ship just leaving its build yard was sent to repair | a repair order; the ship leaving a yard keeps its own order | as above |
| yard of a repair or decommission trip, moon of a freighter | FO3 | the new ship picked its own | the same yard or moon | the 3.x hook keeps the whole order; 4.0 and Roots drop the target |
| warp move | FO4, Roots | a warp move | a plain move | the engine turns a warp move into a move under way, and these hooks read that |
| move with queued waypoints | FO3, FO4, Roots | a move to the current waypoint | a move straight to the last | the queued waypoints are points of one course, and the hooks record its last point |
| patrol the player gives, of more than two points | FO3, FO4, Roots | a move to its current point | a patrol to its last point | the hooks record the path's last point |
| patrol a mission script gives | FO3, FO4, Roots | a move to its current point, then the next | a move to its last point | the engine flies it as a move along a looped path |
| holding station in a formation move | FO3, FO4, Roots | a move to its slot beside the leader | a move to the leader's goal | the engine turns the order to follow into a move of the ship's own |
| closing in to use a special weapon | FO3, FO4, Roots | nothing | the order before it | the hooks keep their last record |
| transport attack, colonizing, building, trading, beam repair, waiting in a wormhole's queue, an attack without a target | FO4, Roots | a move to where it was heading, or nothing | the order before it | as above |

Every craft with such a weapon now has its last order in the save.
