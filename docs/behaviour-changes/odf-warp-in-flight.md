# PR #2450: ODF: replace weapon results warp in from off the map (Fleet Operations)

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `warpIn` start | Fo3, FleetOps4, Fo4 | Each result started at an open spot beside its source | Each result craft starts at one point off the map picked per activation, its offset turned with that start's facing; `replacementFindOpenSpot` moves it only when set | Read from the hooks, static (off-map pick interim) |
| `warpIn` destination | Fo3, FleetOps4, Fo4 | The aim point plus the offset turned with the source's facing | The enemy target object, else a target point other than the zero vector, else the owner; plus the offset in world axes; then always the open-spot search | Read from the hooks, static (computer owner's side target point, and the point under a target object that is no enemy, interim) |
| `warpIn` flight | Fo3, FleetOps4, Fo4 | The result kept its owner's side, avoided collisions and could be hit | In flight it belongs to no side, has no collision avoidance and ordnance passes through it | Read from the hooks, static |
| `warpInSpeed = -1` | Fo3, FleetOps4, Fo4 | Used as a warp speed (clamped to zero) | Keeps the craft's own warp speed; after arrival every result has its own speed back | Read from the hooks, static |
| `warpIn` arrival | Fo3, FleetOps4, Fo4 | Nothing was tested on arrival | After a fixed wait on arrival: 3.x fleet cap unless `replacementIgnoreFleetCap`, 4.0 and Roots tech test unless `ignoreTechtree`, owner still in the game; pass gives the side back, failure warps the result off the map, where it is removed without a death | Read from the hooks, static |
| `warpIn` without `replacementMaintainOrders` | Fo3, FleetOps4, Fo4 | The source kept its order | The source is told to stop | Read from the hooks, static |
| `warpIn` and `replacementMaintainOrders` | Fo3, FleetOps4, Fo4 | A result that started beside its source could carry the source's order instead of warping | The flight always takes the result over | Read from the hooks, static |
