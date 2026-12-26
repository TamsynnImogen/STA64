# PR #2859: A ship behind a row of stations gets out again

Evidence grade: STA64's own rule, not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a ship that stands where the planner's map has no free place, and is cut off by stations from every free place nearby | all | the planner took the nearest free place as the ship's own, also when it lay on the other side of a row of stations. It planned from there, and steering pushed the ship back from the stations | once its order has brought it no nearer for 10 seconds, such a place no longer counts as where the ship is. The rules for a ship that is shut in are asked: it looks for a narrow way between the stations, and flies over them where there is none. A ship that gets clear by itself plans as before | the ship circled between the stations and the edge of the map and started none of its orders |
