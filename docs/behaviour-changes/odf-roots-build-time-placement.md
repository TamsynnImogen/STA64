# PR #2245: build time and station placement per game

Evidence grade for every row: read from the executable and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `speedModifier` below zero on a `speed_boost` | Fo4 | read as 1 (no effect) | while the producer has it on, its builds and its rig work count the factor's magnitude times over; no speed change | the Roots engine's build update scales the build step by a negative speed enhancer |
| `speedModifier` below zero on a `speed_boost` | Sta2Classic, Fo3, FleetOps4, Native | read as 1 | kept negative; still no speed change and no build boost | the value is kept for Roots; elsewhere it changes nothing, as before |
| speed boost on a station | Sta2Classic, Fo3, FleetOps4, Fo4 | refused (ships only) | a station switches it on | the engines have no station test on the speed boost |
| `footprintAligned` | FleetOps4, Fo4 | not read: the station went up at the clicked point | the site snaps to the station placement grid (cell centre; Roots: corner when the `freighterSize` low byte is zero), in the ghost, the clearance test and the build | the hooks replace the build-position routine |
| `downBuffer` exactly zero | Fo4 | hit effects followed the shields left | the impact explosion is always the shield-hit one and the shield-hit model never takes the critical look | the Roots hook's shield reading returns full for such a class |
