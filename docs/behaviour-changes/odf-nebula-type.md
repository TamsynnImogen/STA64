# PR #2424: `nebulaType` 6 blocks station placement in the object layer

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `nebulaType` 6 | Sta2Classic, Fo3, FleetOps4, Fo4 | Station placement skipped the object layer for all nebulae regardless of `nebulaType`. | `nebulaType = 6` nebulae block station placement in the object layer (using the region's `effectRadius` bounding square as an interim stand-in for the object's untraced bounding-sphere radius), even when `canWeBuildInHere = 1`. Type 5 has no reader. | Matches the Armada II family placement object layer (read from the executables, static). |
