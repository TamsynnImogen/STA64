# PR #NNNN: Race colours for raced objects in scripted missions

Evidence grade: read from the executable and the Fleet Operations hooks, static (a mission frame of the original is still to come, #1772).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Hull colour of an object with a race in a scripted mission (`empty`, `borg`, `dominion`, `federation`, `klingon`, `romulan` and every other team colour entry a race is named like) | Sta2Classic, Fo3, FleetOps4, Fo4 | Drawn in its seat's team colour; unowned objects white | Drawn in the team colour entry whose lookup name equals its race's `name` exactly, else the first entry (`empty`); the Fleet Operations profiles look the name up in the hooks' table, so most of their playable races take the first entry. Objects without a race, and every object in a skirmish or multiplayer match, keep the team colour | The original's object draw and colour query give a raced object its race's colour in a scripted mission only |
| Construction effect colour in a scripted mission (yard hull under construction, station blueprint, cocoon) | Sta2Classic, Fo3, FleetOps4, Fo4 | The builder's seat colour | The race colour of the builder's race, as above | The original's construction effect asks the same colour query; what is built takes its builder's race |
