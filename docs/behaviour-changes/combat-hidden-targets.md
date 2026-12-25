# PR #2821: Searching cannons find hidden craft, and a resource marker places its moon's hidden craft

Profiles: Fo3, FleetOps4, Fo4. Native too: the marker, the replacement and the wormhole rows. Stock Armada II: the planner and the wormhole rows; Armada I: the wormhole row. Evidence grade: read from the hooks (the planner row: from the executable), static; which objects stand on a map is read from the data. Not measured in a running game.

| key / rule | before (STA64) | after |
|---|---|---|
| `hitMode` 1 to 6 on a cannon that searches its own targets | Passed over a target whose class sets `hidden = 1` or `ignoredAsTarget = 1` | Takes it; `validTargets` still decides, and `hitMode` 0 still passes over it |
| `hitMode` 2 to 6 and a unit that is everyone's enemy (`replacementEnemyOfAll`), or a cannon of such a unit | The owners' relation decided | The relation of the two units decides, as with `hitMode` 0: units of different classes are enemies, whoever owns them, and units of one class are not, even when their owners are |
| A map's resource marker whose `replaceweapon` makes more than the moon (mode 0, `replacement1class0` and on) | Only the moon was placed | The further objects are placed too, at their offset, without an owner |
| An object that is no craft or station, such as an effect object (class `u_ball_obj`), with a `replaceweapon` that acts by `replacementInstant*` | Did nothing if its class has no hull, because it counted as dead | Builds its classes, as on any other object. **What you notice:** in Roots the ships such an effect calls in arrive |
| Roots: the moons at the start of a match | Unexplored until a ship came near | A human or idle seat has them explored within the first seconds. For a computer seat the mod places short-lived hidden craft of its own around every moon instead |
| A computer player's planner (Armada II family): what marks ground as explored | Its own and its allies' ships | Every object of theirs that runs a controller: stations and pods too; a ship without a controller no longer does |
| Roots: the ground a computer player's planner takes for explored | Where its own and its allies' ships had been | Also the ground around every marked moon from the first seconds on: goals to attack or to hold resources can stand there at once, and goals to explore start from there too. **What you notice:** computer opponents can aim at the moons, and at whatever stands beside them, from the start of the match instead of only after they have flown there |
| Roots: a freighter of a human seat sent mining without naming a moon | Took the nearest moon its side had seen, which at the start were those near its base | Its side has seen every marked moon, so it takes the nearest one on the map |
| Room at a wormhole exit | Every craft took room | A craft of a `hidden` class takes none |

The reveal at the start of a Roots match follows from the mod's own data once the rules above hold; who gets it and for how long is read from that data and the hook (static), not measured in the original. A computer player's freighters do not ask whether a moon was seen, and its scouts go to random points, both as before.

A placed hidden craft blocks no path and pushes no ship, cannot be selected or seen, is no automatic target and counts for no victory, defeat or unit limit; a save carries it. One that stands in a nebula that does damage dies there at once, as any craft with that little hull.
