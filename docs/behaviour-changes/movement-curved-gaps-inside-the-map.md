# PR #2770: A ship in a curved gap between stations flies on instead of standing still

Steering looks for a way round a station that keeps clear of every solid and stays on the map. In a curved gap a straight leg as long as such a detour touches one side or the other, so it found none, and the ship held at speed 0. Two more faults kept such a ship standing.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A ship on a map with an edge that finds no detour clear of every solid | all | Held at speed 0 until its order ended | Flies a detour that stays on the map, first one that no station it touches stops at once. It holds only when every detour leads off the map. A follower in a formation move still holds: it has no planned route of its own, and its group gives it one after a few seconds | Ships must not get stuck; a ship without a map edge flew it already. STA64's own steering, no key |
| A ship at rest whose next point on the way lies within its arrival distance (`tooCloseToTurn`) | all but Native | Counted that point as reached and stood there until the stuck watch planned again | Aims farther on along the same bearing | As above |
| The start of the route of a ship wedged at stations, on a blocked cell of the planner's grid | all | The nearest free cell, even on the far side of a gap it does not fit through | The nearest free cell it gets to in a straight line without pressing into a station; the nearest if there is none | As above |
