# PR #2549: aiName: a mission script's switch of a seat's AI team flag reaches the computer-seat idle rules

Evidence grade: read from the executables, static (Roots; stock Armada II, Fleet Operations 3.x and 4.0 share the flag and its flag-back).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `SetIsAITeam(human seat, true)`: idle rules of computer seats (red-alert pursuit, Roots' back-to-work freighter, Roots' buffer attack pattern; under FleetOps4 and Fo4 also the holding beam's automatic cast) | Sta2Classic, Fo3, FleetOps4, Fo4 | the human's craft kept the human rules | the human's craft follow the computer-seat rules until the script sets the flag false again | the engine's computer test reads the seat's AI team flag, which the script call writes and nothing forces back on a human seat |
| `player.isAI = false` on a mission computer seat (Roots loader), and a later `SetIsAITeam` on it | Fo4 (and wherever the Roots loader runs) | its craft kept the computer-seat idle rules | its craft follow the human rules; a later `SetIsAITeam` on that seat decides | the loader writes the flag and the seat's lobby kind, so the engine no longer forces the flag back |
