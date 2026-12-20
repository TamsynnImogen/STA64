# PR #2368: Pathfinding: removed nebulae stop shaping routes

Evidence grade: Armada I, read from the executable, static (the planner cost of a nebula is set once
when it is placed and nothing withdraws it on removal); not measured. Armada II family: not
established. The effect cover the planner now follows was measured (#1485).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| route round a removed nebula (mission removal, `lifeTimer` expiry) | all (Sta1Classic, Sta2Classic, Fo3, FleetOps4, Fo4, Roots, Native) | still planned round at its map position, though its effect is gone | no longer planned round | routes follow where the nebula's effect acts; a hazard with no effect should not bend routes |
| route round a nebula moved and then removed | all | planned round at its map position only | planned round at its map position and at its last drawn position, where its effect still acts unseen; a class the content does not know (no effects) leaves nothing planned | the leftover the original leaves (reproduced since #1485) damages craft at both places; planning through it routed craft into it |
| route round a nebula only moved | all | planned round at its map position | unchanged | its effect stays at the map position |
