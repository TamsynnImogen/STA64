# PR #2667: What missions set on a craft follows the engine

Evidence grade: read from the executables and the Fleet Operations hooks, static; not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `CraftCannotDie`: hull | Fo3, FleetOps4, Fo4 | Down to one point | Down to a tenth of the maximum, for hits, nebulae and a mission's own damage and health writes | One routine writes the health in all four engines |
| `CraftCannotDie`: hull under a timed hull drain | Sta2Classic, Fo3, FleetOps4, Fo4 | Down to one point | Down to a tenth of the maximum | The same routine |
| `CraftCannotDie`: a script's `hullValue` below the current hull | Sta2Classic, Fo3, FleetOps4, Fo4 | Ignored | Taken, down to a tenth of the maximum | The same routine |
| `CraftCannotDie`: engines, hits and a script's damage | Fo3, FleetOps4, Fo4 | Damaged and destroyed | Passed over, unless `ButItCanBeDerelicted` is set | The engine tests both flags |
| `CraftCannotDie`: engines, timed effects | Sta2Classic, Fo3, FleetOps4, Fo4 | Switched off | Keep running; a repulsion wave still pushes the craft | The engine refuses the timed switch-off |
| `SetCurrentHealth` above the maximum | Fo3, FleetOps4, Fo4 | Held at the maximum | Taken as written | The health write has no upper limit |
| `DisableShieldGenerator` | Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4 | Took the shields to zero | Only stops their regeneration; the shields left absorb hits | The call writes only the generator's switch |
| `CraftCanRepair`, `ButItCanBeDerelicted` on a station | Fo3, FleetOps4, Fo4 | No effect | As on a ship | The calls ask only for a craft, and stations are |
| `SetSpecialForcesFlag`, `RecruitSpecialForces` on a station | Sta2Classic, Fo3, FleetOps4, Fo4 | No effect, answered 0 | As on a ship | The same |
| `SetCrew` on a producer planet without crew | Fo3, FleetOps4, Fo4 | No effect | Sets its garrison | The same; planets are crafts too |
| `DisableWeapons` under a cloak | Sta2Classic, Fo3, FleetOps4 | The weapons came back when the cloak lifted | They stay off | A cloak never writes the weapon switch. Armada I and Roots already did so here |
| `EnableWeapons` under a cloak that leaves the weapons on | Fo4 | A destroyed weapons system came on again | It stays off; a whole one comes on at the next step | The ordinary rule for a script's switch. The other profiles already did so |
