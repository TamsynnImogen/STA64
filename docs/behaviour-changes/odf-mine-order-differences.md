# PR #2147: Mine orders: freighter node and drop-off differences closed

Evidence grade: read from the executables (stock Armada II, the Fleet Operations 3.x and Evolution engines, Roots' engine), static; not run on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Computer player's freighter reaching its station to unload | Sta2Classic, Fo3, FleetOps4, Fo4 | Keeps its node and goes back to it | Drops its node there and picks a node again from the station once empty | The engines' drop-off step clears a computer player's node when it docks |
| Mine order on an enemy mining station, starbase or trading station by a freighter with a weapon for ships | Sta2Classic, Fo3, FleetOps4, Fo4 | Attacks the station with that weapon | Only remembers the station | The engines test for a transfer station before the ships-weapon attack |
| Freighter whose remembered or nearest station is lost on the way home, no node set | Sta2Classic, Fo3, FleetOps4 | Waits with its load | Heads for the nearest other station, or picks a node and mines on with its load | The engines run the no-node mining step every update on the way |
| Computer player's freighter, and Roots freighter of a back-to-work class, whose mining step finds no node | Sta2Classic, Fo3, FleetOps4, Fo4 (marked class: Fo4) | The work ends | Keeps a Mine order without a node, waits where it is and looks for a node every update; forgets its remembered station | The stop handler orders Mine without a node again |
| Roots back-to-work freighter stopped by its player with no node on the map | Fo4 | Stops, its work ended | Stops and keeps looking for a node every update | Same stop handler |
| Mission Lua `Mine(unit, h)` with a live craft or other non-node object | Sta2Classic, Fo3, FleetOps4, Fo4 | Mine without a node | Mine aimed at that object (an enemy craft gets the freighter's ships-weapon attack; otherwise nothing happens) | The engine's script call passes any live object |
| Skirmish computer player's mining orders | Sta2Classic, Fo3, FleetOps4, Fo4 | Names a node by its own ranking and per-node cap | Orders Mine without a node; the freighter's own step picks | The engine's computer player orders Mine without a node |
