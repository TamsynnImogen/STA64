# PR #2424: `nebulaType` 4 (AI refuge) and 6 (station placement object layer)

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `nebulaType` 4 | Sta2Classic, Fo3, FleetOps4, Fo4 | Idle green-alert flee ran in Armada I only; `nebulaType = 4` had no consumer in the Armada II family. | Idle green-alert flee runs in the Armada II family as well, and fleeing AI-controlled craft head for the nearest live `nebulaType = 4` nebula when closer than their shipyard (or when they have no shipyard). | Matches the Armada II family executables and Fleet Operations hooks (read from the executables, static). |
| `nebulaType` 6 | Sta2Classic, Fo3, FleetOps4, Fo4 | Station placement skipped the object layer for all nebulae regardless of `nebulaType`. | `nebulaType = 6` nebulae block station placement in the object layer by their bounding sphere, even when `canWeBuildInHere = 1`. Type 5 has no reader. | Matches the Armada II family placement object layer (read from the executables, static). |
