# PR #2691: Ships find a narrow entrance when it is the only way in

Evidence grade: not measured (STA64's own planner).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Route to a goal behind a narrow gap | all | A gap the ship fits through was found only where a planner cell's centre lay in its clear strip, by chance of where the gap lay. Otherwise the goal counted as walled in, and the ship stopped outside | Where the goal cannot be reached, the cells between two solids are searched for clear points, and the ship flies in. A ship whose goal stays out of reach looks again every five seconds. Two ships get such a look per tick, the longest waiting first; a ship beside the nearest point it can reach gives up its order after the second failed look, not at once | A ship reaches every place it fits into |
