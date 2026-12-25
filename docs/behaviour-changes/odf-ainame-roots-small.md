# PR #2536: aiName (Roots): damaged-ship key by the read rule (origin on screen, non-producer objects, newest first); mission computer seats for the marker freighter

Evidence grade: read from the Roots executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| damaged-ship key (select-next-ship) | Fo4 | with nothing damaged on screen the selection stayed | the selection is cleared | the routine clears it before it looks |
| the same key | Fo4 | own craft only | every own object that is neither a miner nor a producer: turrets and sensors too; the trading station counts as a producer | the routine's filter has no craft test |
| the same key | Fo4 | id order, up to the selection limit | newest first, up to the routine's own fixed cap | it walks the object list newest first and adds with the engine's capped add |
| the same key | Fo4 | the icon centre had to be on screen, depth-tested | the object's origin projected into the view, edges included, no depth test | the routine projects the origin |
| the same key | Fo4 | shields below the edge were damage, zero shields too | shields at or below the edge are damage; zero shields are not | the routine's comparison and its zero test |
| the same key | Fo4 | a unit with no hull maximum was never damaged | it is damaged | the routine counts a missing maximum as no hull left |
| marker freighter idle mining | Fo4 | a mission's computer seat's freighter went back to mining when idle | it stays idle, as a skirmish computer player's does | the engine asks the seat's AI team flag, which every computer start location sets |
| marker freighter idle mining | Fo4 | a skirmish or scene seat set to Idle or MCP (STA64's own seat kinds, not in the original): its freighter went back to mining when idle | it stays idle | STA64 counts every idle seat as a computer seat (`Sim::computer_seat`), as its other computer-seat rules already do; the original has no such seat |
