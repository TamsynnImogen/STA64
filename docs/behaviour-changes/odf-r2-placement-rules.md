# PR #1968: Build and repair keys from sweep slice R2 follow each game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `replacementIgnoreFleetCap` | FleetOps4, Fo4 | Admitted a replacement past a full fleet cap | Ignored (executable, static) | The 4.0 and Roots hooks have no reader; only the 3.x hook reads it |
| `ignoreTechtree` | Fo3 | Admitted a replacement past a failing tech requirement | Ignored (executable, static) | The 3.x hook has no reader |
| `ignoreTechtree` | FleetOps4, Fo4 | Skipped the tech test only; a full capacity list still refused | Skips the tech test and the capacity requirements (executable, static) | The 4.0 and Roots tech test includes the capacity requirements |
| `warpIn` on a replacement | Fo3, FleetOps4, Fo4 | Skipped the tech test only | Skips the whole admission test: 3.x its fleet-cap test, 4.0 and Roots the tech-and-capacity test (executable, static) | The hooks admit a `warpIn` slot without testing it |
| `canShipyardRepair`, `repairsShields` | Sta1Classic, Sta2Classic | Read and applied | Ignored (executable, static) | Armada I and stock Armada II have no reader; no stock file sets them |
| `canRepairshipRepair` | Fo3, FleetOps4, Fo4 | Not read | 0 on the target's class keeps repair ships from beaming it, by order or on their own (executable, static) | The hooks test the target class in their repair-ship check |
| Cloaked repair ship | Fo3 | Repaired while cloaked | Repairs nothing while cloaked, as in 4.0 and Roots (executable, static) | The 3.x hook has the same cloak test |
| Nebula and station placement | Sta2Classic, Fo3, FleetOps4, Fo4 | Every nebula blocked building inside a square of half side `effectRadius`, through the object test | Only a nebula with `addToPathPlanner` set and `canWeBuildInHere = 0` blocks, through the station grid, a square larger than `effectRadius` (an engine factor) padded by another `effectRadius` (executable, static) | The engine registers the nebula in the placement grid with that size and padding, or not at all |
| `invincible` in the key coverage list | all | Listed as read | Not listed | STA64 has no reader for it yet |
