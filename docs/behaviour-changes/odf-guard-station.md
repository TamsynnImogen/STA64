# PR #2389: ODF: guard orders keep station as in the original

Evidence grade: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Guard order: station point | Sta2Classic, Fo3, FleetOps4, Fo4 | STA64's authored station: a point twice the two radii (at least a minimum) from the ward on the side the guard is on, flown to when it was more than one spacing off and left within half a spacing | The offset taken when the order is given (ward to guard, the larger of a multiple of the two radii and `FORMATION_SPACING`) is read in the ward's facing frame every tick, anchored on the ward's goal while the ward moves; the station turns with the ward's heading | The original's guard keeps station this way |
| Guard order: `avoidanceClass` follow branch | Sta2Classic, Fo3, FleetOps4, Fo4 | The guard's station was never displaced or held by stopped objects | A station point inside a stopped craft, station or planet with a non-zero `avoidanceClass` is turned toward its edge while the ward has an order, and the guard is held while the ward is idle | The original runs the guard's station through the formation followers' routine |
| Guard order: fighting | Sta2Classic, Fo3, FleetOps4, Fo4 | An attacker of the ward within a leash was attacked through an ordinary attack order (the guard chased it) | The guard fires at the ward's recent attacker, or at what an idle craft would pick in its weapon reach, without an attack order; near its far point it only turns toward the enemy, farther away it flies to the point beside the ward toward the enemy | The original's guard never leaves its ward to chase |
| Guard order: far from the ward | Sta2Classic, Fo3, FleetOps4, Fo4 | Flew straight to the authored station | Beyond a fixed planning distance from the point beside the ward, flies there by the path planner | The original paths to that point |
| Guard order: station ward | Sta2Classic, Fo3, FleetOps4, Fo4 | Kept the authored station beside the station | With no enemy, circles the station (not an orbital mining station) as a colony ship circles its planet | The original circles a station ward |
| Guard order: ward out of sight | Fo4 | The order went on | The order ends when the ward is out of the guard's team's sight | Roots' engine adds this check |
| Mission Lua guard command | Sta2Classic, Fo3, FleetOps4, Fo4 | Scripts' guard orders flew STA64's authored station | They follow every row above | The script command gives the same order |
| Skirmish AI guard orders | Sta2Classic, Fo3, FleetOps4, Fo4 | The skirmish AI gives guard orders only under Armada I | Unchanged: no AI guard order reaches the rows above | Listed so the AI is not missed: its Armada I guard rule is untouched |
