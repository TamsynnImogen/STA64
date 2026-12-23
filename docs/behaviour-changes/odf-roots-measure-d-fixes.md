# PR #NNNN: gate sound ties, the Roots build exit radius and the computer's stasis cast beyond range

Evidence grade for every row: read from the executables, static (stock Armada II and Roots run the same routines; no
hook patch found).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| which gate sounds `openSound` or `closeSound` when both ends qualify on the same tick (or neither) | Sta2Classic, Fo3, FleetOps4, Fo4 | the lower id of the pair (interim) | the later-created gate (the higher id) | the original steps the newest object first |
| `collisionRadius` as the build exit, ahead-of-yard fallback and default rally radius | Fo4 | a positive value replaced the class sphere radius | ignored there; the class sphere radius in every profile | the Roots engine writes the key only into the object radius, which the exit never reads |
| `AItargetLocation`, temporal (stasis) weapon: the enemies' mean position beyond the weapon's `range` | Sta2Classic, Fo3, FleetOps4, Fo4 | no score, so no cast (interim) | scored as before and cast at the point at once; the computer's own cast skips the range test | the original fires at the point with no distance test |
