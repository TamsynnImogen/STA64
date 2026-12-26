# PR #1994: Combat and economy keys from sweep slice M2 follow each game

Evidence grade for every row: read from the executable or its hooks, static. Not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| numbered `shotDelay#` cannon cycle | Fo4 (Roots), Native | the first numbered delay as a fixed reload | the cycle, as in Fleet Operations 4.0 (`saveFireCyclePoint`, `shotCycleResetTime`) | the Roots hook replaces the shot-delay getter like the Evolution hook; Fo3 kept the fixed delay until #2892, which found that its hook runs the cycle too |
| hit roll | Fo4 (Roots) | every shot hit (only sensor interference could make one miss) | the stock roll, with Roots' `hitChanceMod` changes: modes 1 and 2 roll a target that cannot move as stopped, modes 2 and up ignore sensor interference, a chance of one or more hits without a draw | Roots' executable keeps the roll and rewrites it around the key |
| `regularWeaponDelay` | Sta2Classic, Fo3, FleetOps4, Fo4, Native | read, no effect | when a special fires, the craft's non-special weapons (not point defence) wait that many more seconds | the special-fire routines add it to every regular weapon's reload |
| `shieldsReturned` absent | all | the repair team restored no shields | one half | every game's class constructor defaults it to one half |
| black holes (`gravityForce`, `gravityRadius`, `eventRadius`) | Fo3, FleetOps4, Fo4 | not built: no pull, no capture, no warp suppression or routing round them | as in stock Armada II | the Fleet Operations engines run the same black-hole routines |
