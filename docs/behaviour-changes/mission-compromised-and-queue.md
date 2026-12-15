# PR #NUMBER: Mission queries: compromised units and build-queue checks follow each game

Evidence grade for every row: read from the executable, static (Armada I and stock Armada II; Evolution and Roots
run the stock routines byte for byte, and the Fleet Operations hooks do not replace them). Not measured in a running game.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `IsCompromised(h, team)` during a temporary takeover (computer override, psionic insanity) | Sta2Classic, Fo3, FleetOps4, Fo4 (Armada I has no such takeover in the sim) | compared the taker as the owner: true for the original team, false for the taker | compares the owner the takeover took the unit from: false for the original team, true for the taker | the engine's true-team getter reads the team stored when the takeover began |
| `GetRealTeam(h)` during a temporary takeover | Sta2Classic, Fo3, FleetOps4, Fo4 | the taker's team | the team the unit was taken from | same getter |
| `InQueue(h)` for a craft in a repair yard's line (near the yard) or a resource-transfer berth's line | every profile | false (only wormhole queues counted) | true | every engine queue manager sets the queue stage `InQueue` reads |
