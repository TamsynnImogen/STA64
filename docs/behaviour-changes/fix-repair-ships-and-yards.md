# PR #2971: Repair ships, yards and systems follow each game

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| What a repair ship repairs | Sta2Classic, Fo3, FleetOps4, Fo4 | Ships only | Own and allied stations too, by order and on its own | Read from the executable, static |
| A repair ship ordered to a repair yard | Sta2Classic, Fo3, FleetOps4, Fo4 | Always docked there | Repairs a damaged yard, docks at a whole one for its own repair | Ours: one order means both |
| A repair ship that cannot get within beam range of a target at rest | all | Kept trying for ever | Beams a station from as near as it gets; otherwise its order ends after a minute without headway, and on its own it leaves that target out | Ours: ships go round solids here |
| `repairRate` left out | Sta2Classic, Fo3, FleetOps4, Fo4 | The repair ship repaired nothing | 0.2 | The engine's default (read from the executable and the hooks, static) |
| A repair ship that waits for its target at medium movement autonomy | Fo4 | Flew on to its last approach point when its autonomy was lowered on the way | Stops | Not read; it does not close in at that autonomy |
| A system that is off and that no hit destroyed | Sta2Classic, Fo3, FleetOps4, Fo4 | Back on with its first mended point | Back on once it is whole and no timer or script holds it | Read from the executable, static |
| Hit location with `cfgFACING_WEIGHT` above 0 | Sta2Classic, Fo3, FleetOps4, Fo4, Native | The facing share was blended with the `*HitPercent` values as written, those of systems out of action included | It is blended with the weights scaled to the whole roll, systems out of action at zero; those hand on only what the blend gave them | Read from the executable, static |
| A team mate's repair yard | Sta2Classic | Offered by the pointer and then refused | Not offered | Read from the executable, static |
| A right-click on a repair yard | all | Not offered to a ship whose engines a weapon holds, though the yard would take it | Offered whenever the yard takes the ship | STA64's own; the offer and the order ask the same question |
| Shields that are down and wait for their return (nebula, cloak, crew transfer, a weapon that holds them down) | Fo3, FleetOps4, Fo4 | Damage a yard repairs | No reason to go to a yard or to stay at one | Read from the hooks, static |
| The special-forces mark of a craft that leaves a yard repaired | Sta2Classic, Fo3, FleetOps4, Fo4 | Kept | Gone, whoever set it | Read from the executable, static |
| Hull at a repair yard | Sta1Classic | 100 times `healthRate`, or a fifth of `shieldRate` | 15 times `shieldRate`, with or without a working shield generator; an empty pool waits out `shieldDelay` first, 15 times as fast | Armada I has no `healthRate` (read from the executable, static) |
| `retreatStrength` | Sta1Classic | A computer player's attacking craft left with the first hit, as if its shields were empty | It leaves once its one pool is below that share; while a nebula or a cloak holds the pool, the points on record count | Read from the executable, static |
| `dockingBuffer` left out at a repair yard | Sta1Classic | 0 | 90 | The engine's default (read from the executable, static) |
