# PR #2683: Multi-target cannons choose their further targets as the originals do

Evidence grade: read from the hooks, static (Fleet Operations 3.x, 4.0 and Roots); not measured.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `autoTargetClosest` left out | Fo3, FleetOps4, Fo4 | Off: further targets in the order the units were made | On: the nearest first | The hooks' default is on |
| `hitMode` 1 to 6 and a target the owner's side does not see | Fo3, FleetOps4, Fo4 | Passed over, unless cloaked or `hitInvalid` was 1 or 2 | Taken | The hooks ask sight with `hitMode` 0 only |
| `hitMode` 1 to 6 and a target inside a hiding nebula | Fo3, FleetOps4, Fo4 | Passed over | Taken | The hooks ask the nebula with `hitMode` 0 only |
| `hitCloaked` and a craft whose cloak engages or disengages | Fo3, FleetOps4 | Counted as not cloaked | Counts as cloaked | The hooks test every cloak state; Roots only the full cloak |
| `hitMode` 0 with `ignoreValidAsTarget` and a target whose class sets `invalidAsTarget` | Fo3, FleetOps4, Fo4 | Passed over | Taken | The weapon's key lifts the class's mark as well |
| Reach and order of the further targets | Fo3, FleetOps4, Fo4 | Distance on the plane; a unit across a very wide map could wrap into reach | Distance in 3D, safe at any map size | The hooks measure in 3D |
