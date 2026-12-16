# PR #2151: Computer freighters mine by the AI's resource priority, as in the original

Evidence grade: read from the executables (stock Armada II, the Fleet Operations 3.x and Evolution engines, Roots' engine), static; the ranking routine is the same in all four. Not run on the bench.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Which nodes a computer player's freighter (skirmish or mission) looks at first | Sta2Classic, Fo3, FleetOps4, Fo4 | Only the race rule (stock Armada II) filled the first set; otherwise every node ranked in the fallback | Nodes holding the resource its team ranks highest among those it carries: by the build plan's next entries against the stock, then the stock's shortfall below a fixed target, then the AIP's resource tendencies | The engines' node pick prefers the team's best resource, ranked afresh at each pick |
| Skirmish computer player's Mine orders | Sta2Classic, Fo3, FleetOps4, Fo4 | Named a node per freighter, balancing resources by its own stock and a cap of its own per node | Mine without a node; the freighter's own pick chooses. The computer player sends its build plan and AIP resource tendencies as a command whenever they change | The original computer player orders Mine without a node |
| A computer player's freighter at the station (skirmish and mission computer players alike, including a node a mission script named) | Sta2Classic, Fo3, FleetOps4, Fo4 | Kept its node across trips | Drops its node when it docks to unload and picks again from the station once empty | The engines' drop-off step clears a computer player's freighter's node |
| Mission computer players' freighters | Sta2Classic, Fo3, FleetOps4, Fo4 | The race rule only filled the first set | The mission computer player sends no build plan, so its team ranks by the stock's shortfall alone (interim) | The ranking reads the AIP build plan, which only the skirmish computer player sends so far |
| AIP `resource_dilithium_tendency`, `resource_latinum_tendency`, `resource_metal_tendency` | Sta2Classic, Fo3, FleetOps4, Fo4 | Ignored | The last part of the team's resource ranking | Read by the engines' ranking |
