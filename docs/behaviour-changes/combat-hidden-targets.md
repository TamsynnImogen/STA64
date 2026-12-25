# PR #0000: Searching cannons find hidden craft, and a resource marker places its moon's hidden craft

Profiles: Fo3, FleetOps4, Fo4. Evidence grade: read from the hooks, static; which objects stand on a map is read from the data. Not measured in a running game.

| key / rule | before (STA64) | after |
|---|---|---|
| `hitMode` 1 to 6 on a cannon that searches its own targets | Passed over a target whose class sets `hidden = 1` | Takes it; `validTargets` still decides, and `hitMode` 0 still passes over it |
| A map's resource marker whose `replaceweapon` makes more than the moon (mode 0, `replacement1class0` and on) | Only the moon was placed | The further objects are placed too, at their offset, without an owner |
| Roots: the moons at the start of a match | Unexplored until a ship came near | Each seat, human or computer, has them explored within the first seconds |
| Roots: a freighter of a human seat sent mining without naming a moon | Took the nearest moon its side had seen, which at the start were those near its base | Its side has seen every marked moon, so it takes the nearest one on the map |
| Room at a wormhole exit | Every craft took room | A craft of a `hidden` class takes none |

The reveal at the start of a Roots match follows from the mod's own data once the two rules above hold; who gets it and for how long is read from that data and the hook (static), not measured in the original. A computer player's planning does not change with it: its freighters and its planner never asked whether a moon was seen, its scouts go to random points, and the ground it counts as explored is what its own craft flew over.

A placed hidden craft blocks no path and pushes no ship, cannot be selected or seen, is no automatic target and counts for no victory, defeat or unit limit; a save carries it. Armada I, stock Armada II and Native are unchanged.
