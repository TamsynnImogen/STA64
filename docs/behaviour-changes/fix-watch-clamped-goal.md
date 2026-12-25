# PR #2769: A ship held up at the map's edge ends its order in time

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Stuck-order watch, a move goal at the map's edge beside a stopped ship | Armada II family | the stopped ship pushed the goal off the map, the map's limits put it back, and the watch took that for a new order every tick: the order never ended | the watch runs on, plans another way and ends the order when that does not help, as anywhere else | a fault in STA64's own watch |
