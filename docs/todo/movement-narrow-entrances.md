# Pathfinding: a narrow entrance is found when it is the only way

## Follow-ups

- [ ] Narrow gaps: where another way exists, a gap no cell centre lies in is still flown round. Using the opened grid there too would shorten some routes and change every map with solids close together; decide after a playtest.
- [ ] Narrow gaps: a clear strip narrower than about 10 units can still be missed, and so can a gap between one solid and the blocked border of the map (only cells between two solids are searched).
- [ ] An aim point none of whose straight legs keeps the exact clearance is still flown to (`plan` in `nav/mod.rs`, the last fallback): steering has to get the ship round the corner. Aim at the next cell of the path instead, and measure what that does to routes.
- [ ] A move whose goal cannot be reached ends at the nearest point without a message (`Plan::Stop` in `nav/mod.rs`). Raise `OrderBlocked` there, as the stuck-order watch does, after checking what the computer player and mission scripts make of it.
- [ ] Narrow gaps: while a solid drifts beside an entrance that ships are flying into, the opened grid and its costs are built again every tick, as a plain grid is. With 240 ships in a test scene the mean tick rose from 62 to 95 ms (test build, measured before the planner shared one map survey). Keep the search where the drift changes no opened cell the route uses, if it shows in play.
- [ ] A formation follower whose slot jumps far in one tick loses its turn for a look at a narrow way and gets one only when nobody else waits. What a player sees: while many ships look for a narrow way at once, such a follower may stop outside for a while before it flies in.
- [ ] Path planner cache: a match needs one grid per body radius and per stuck-order keep-out. On the largest maps the cache (`GRID_CELLS`) holds 32 of them, and the cache of grids with their narrow ways opened 32 more; a match that needs more in either builds grids again every tick.
- [ ] A formation follower whose place is taken by another ship stands beside it with a point to fly to that it is never sent to, as long as the leader rests (the held follower in `avoid/goal.rs`). The player sees a ship at its place, only its order stays open.
