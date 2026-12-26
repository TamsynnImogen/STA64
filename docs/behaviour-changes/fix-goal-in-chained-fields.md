# PR #2850: A ship sent into one of several touching asteroid fields finds its way

Evidence grade: STA64's own rule, not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| destination inside a round solid (an asteroid field, a planet) | all | the planner gave no way round the solid the destination lies in, and steering took the ship to its edge | the planner plans the way to the edge, or to the nearest place the ship can reach, until the ship touches that solid; station outlines already worked this way. A point that moves every tick (a follower's place in a formation, a guard's place beside its ward, an attacker's aim, the circle a freighter mines on) is left to steering as before | steering goes round one solid at a time: where several fields touch, it changed sides again and again until the order ended |
