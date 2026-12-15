# PR #2057: Mission command calls follow each game

Evidence grade for every row: read from the executable, static (the stock Armada II craft command
handler; Fleet Operations and Roots run the same handler), and, for `giveOrder`, the MMM loader
source of Roots (read). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `CommandAllShips` with GET_REPAIR, SEARCH_AND_DESTROY, SCOUT, the three alerts or the six autonomy levels | Armada II family | raised and counted | each listed craft gets that order (autonomy: the level, then stop) | the engine gives these commands without a target and its handler reads none |
| `SetCommandWhatWhoVO` with STOP, GET_REPAIR, SEARCH_AND_DESTROY, SCOUT, an alert or an autonomy level | Armada II family | raised and counted | that order; the object is ignored (it must still be live) | the handler does not read the target of these commands |
| `SetCommandWhatWhoVO` with GO_SINGLE, GO_WARP or GO_WARP_SINGLE | Armada II family | raised and counted | a move to the object (GO_WARP: one that asks for warp) | GO_SINGLE is GO for a lone craft; GO_WARP is `Goto(unit, object, true)` |
| `SetCommandWhatWhoParamVO` with a command that ignores its target | Armada II family | raised and counted | that order, the parameter ignored | as above |
| `giveOrder(Order.Scout, ...)` | Roots | a move to the given point; no point: counted | the scout order, whatever the target | the engine's SCOUT reads no target |
| `giveOrder(Order.SearchAndDestroy, ...)` | Roots | an attack on the given unit; no unit: counted | the search-and-destroy order, whatever the target | the engine's SEARCH_AND_DESTROY reads no target |
| `giveOrder(Order.Attack, Vector)` | Roots | counted (no target unit) | a point attack, as `AI_Attack(unit, Vector)` | MMM passes the point to the engine's ATTACK |
| `giveOrder(Order.GoWarp / GoWarpSingle, point)` | Roots | a plain move | a move that asks for warp | GO_WARP is the warp form of GO |
| `giveOrder(Order.Go / GoWarp, Path(name))`, `giveOrder(Order.Patrol, Path(name))` | Roots | counted ("no point") | the path's points in order (as `Goto`), or a patrol of the path | MMM passes the path to the engine's command |
| `giveOrder(Order.Repair)` | Roots | counted | a repair order, no yard named | the order is the engine's GET_REPAIR |
