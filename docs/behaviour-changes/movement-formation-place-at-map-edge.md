# PR #2788: A formation place past the map's edge is moved onto the map

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a follower's place in a formation move that lies outside the map's limits | all with map limits | the craft flew to the nearest free point beside any solid, however far away, and its order ended there; without such a point it stood still | the place is moved to the nearest point inside the limits, and the craft flies there | the original keeps the place on the map (read from the executable, static, Armada II); the other games follow by STA64's own choice |
