# PR #0000: the computer plays on for a player who left a network game

Evidence grade: not measured (STA64's own rule, decided 2026-12-24; the originals let the players vote, read from data).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A player dropped from a network match (left through the menu, connection lost past the rejoin wait, dropped by the host, removed for a protocol violation) | all | The seat was closed; its ships and stations stayed on the map and took no orders | A computer player (the ordinary skirmish one, medium level, no handicap) plays on for the seat; the seat counts as a computer seat in every rule from the tick of the drop | Decided 2026-12-24 (#2563): nobody is eliminated for leaving |
| A dropped player who had already lost | all | The seat was closed | The same; no computer is started | Nothing is left to play |
| Network protocol | all | 123 | 124: a new command makes the seat a computer seat | Every peer must switch at the same tick, also in a replay and after a resync |
