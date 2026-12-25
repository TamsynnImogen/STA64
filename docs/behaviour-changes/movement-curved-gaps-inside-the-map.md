# PR #2770: A ship in a curved gap between stations flies on instead of standing still

Steering looks for a way round a station that keeps clear of every solid and stays on the map. In a curved gap a straight leg as long as such a detour touches one side or the other, so it found none, and the ship held at speed 0.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A ship on a map with an edge that finds no detour clear of every solid | all | Held at speed 0 until its order ended | Flies the detour that stays on the map; collision lets it slide along the side it touches. It holds only when every detour leads off the map | Ships must not get stuck; a ship without a map edge flew it already. STA64's own steering, no key |
