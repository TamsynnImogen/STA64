# PR #2082: Mission fleets: members leave on player orders, drop-outs, leader loss and per-ship warp exit follow the original

Evidence grade: read from the executables, static (stock Armada II; the Fleet Operations hooks;
Roots' engine build); the warp exit also fits bench K1 (stock Armada II). The halt on leader
loss and the per-ship warp exit are results inferred from that reading, not measured. Armada I has no script
fleets. Player groups are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| player moves one fleet ship alone | A2, FO, Roots, Native | the ship stayed in its script fleet and was ordered again at the next send | it leaves its fleet | the engine's single-ship player move leaves the fleet |
| build, mine, colonize order on a fleet ship | Roots | stayed in the fleet | leaves it | Roots' order intake |
| repair, search-and-destroy, scout order on a fleet ship of a human team | Roots | stayed in the fleet | leaves it | Roots' order intake |
| fleet ship attacking another target than its leader | A2, FO, Native (not at high movement autonomy); Roots (low only) | stayed in the fleet | leaves it on the second check in a row | the engine's fleet-action check |
| line ship on its way to a yard for repair | FO 3.2.7, Evolution, Roots | sent to defend a hit fleet ship | not sent | the hook's defender skip |
| line ship repairing another ship | all | sent to defend | not sent | the engine's defender skip |
| fleet leader lost during a stay-in-formation move | A2, FO, Roots, Native | the new leader took the move over and the fleet went on | the fleet stops on its new leader until its next stage order | the engine replaces the leader without re-sending the move for script fleets |
| warp exit of a script fleet's followers | all with warp | held near the leader's pace: they left warp with it | each keeps the fleet's warp pace and leaves warp by its own distance to its own end point, so followers past their slot overshoot the leader | the engine's follower warp pace and per-ship warp check |
| order a mission gives in a player seat's name | all | a plain order command of that seat, told from the seat's player's own by its sequence number | a script order command (appended command tag), applied the same; the sim's order report says it came from the script | the seat's player numbers its commands with a counter of its own, so sequence numbers could collide |
