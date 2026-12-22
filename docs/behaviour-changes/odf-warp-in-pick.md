# PR #2475: warp-in starts from the original's off-map point

Evidence grade: read from the executable, static (the Fleet Operations hooks call the base game's off-map pick).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `warpIn` start distance | Fo3, FleetOps4, Fo4 | a fixed 1000 units beyond the map edge, the same on every side | a fixed distance beyond the west and east edges and a shorter one beyond the south and north edges | the original's pick uses two distances |
| `warpIn` start side | Fo3, FleetOps4, Fo4 | a random side, a random place along it at any fraction of a unit | a random side, a random whole unit along it | the original draws integers |
| `warpIn` start facing | Fo3, FleetOps4, Fo4 | turned toward the map; `replacement#Class#Position` was rotated by it | unturned (world axes); the offset is not rotated | the original starts from the unrotated pose |
| `warpIn` start height | Fo3, FleetOps4, Fo4 | zero | zero (unchanged) | the original starts at height zero |
| `warpIn` refused result's exit | Fo3, FleetOps4, Fo4 | the same fixed distance on every side | the same two distances as the start | the same pick |
