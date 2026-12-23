# PR #2517: Commando team in flight and micro drain life follow the Armada II engine

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shotGeometry` (commando team in flight) | Sta2Classic, Fo3, FleetOps4, Fo4 | drawn as the generic bolt | its model at unit scale, stepping at its target at `shotSpeed`, front along its flight, until `lifeSpan` or the hit (Stock look) | the engine draws the team's own model in flight |
| `lifeSpan` absent (micro drain, sim) | Sta2Classic, Fo3, FleetOps4, Fo4 | the shot expired after one tick and drained nothing unless it started within one step of its target | no time limit: it flies until it hits | the ordnance class default is a time no match reaches |
| `lifeSpan` absent (micro drain, drawing) | Sta2Classic, Fo3, FleetOps4, Fo4 | model drawn for the straight flight time to where the target was at launch | drawn until its hit, or until its target is gone | as above |
| `lifeSpan` of zero or below, or under half a tick (micro drain) | Sta2Classic, Fo3, FleetOps4, Fo4 | lived one tick: a shot next to its target still drained, and the model or bolt was drawn for the flight time | expires at its first update: no move, no hit, no drain, nothing drawn | the engine's update expires a spent shot before it moves or tests a hit |
