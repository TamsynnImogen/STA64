# PR #2449: Let live mining-beam shots finish their lifeSpan after a freighter stops working

Evidence grade: read from the Armada II and Roots executables, static (FO3 and FO4 derived).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `miningRate` | Sta2Classic, Fo3, FleetOps4, Fo4 | A live mining-beam shot stopped mining as soon as its freighter left the mining phase (stop, move, or return to dock). | A live mining-beam shot keeps mining from the freighter's node for the rest of its `lifeSpan` (without firing new shots), ending early only if the freighter or node is gone or the freighter switches to another resource. | Matches the Armada II and Roots executables (read from the executables, static; FO3 and FO4 derived). |
