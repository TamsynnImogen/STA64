# PR #3010: Frozen players and the computer that takes over

## the host can drop a player the game waits for; a match nobody repairs ends

Evidence grade: not measured (STA64's own network layer; the originals' drop box is read from the executable, static, and only its idea is followed).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A player whose game is frozen while the connection stays up | all | Waited for without end | After 10 seconds the host can drop the player from the waiting box; the others see the box without the button | Nobody should wait without end (#2590); no vote, decided 2026-12-24 |
| A player whose connection is lost | all | Held for a rejoin for 30 seconds, then dropped | The same, and after 10 seconds of waiting the host can end the wait at once | One box for both cases |
| A match stopped by a desync that is not repaired | all | Stayed stopped until every player left by hand | The host ends it with the reason and the report's path when no repair has been under way for 60 seconds, and the others read the same reason. A player who waits for the host is told after 60 seconds that the repair takes long, and the match ends there only when the host shows no sign for as long as one repair may take (3 minutes) | A stopped match had no way on; a late repair still counts |
| The waiting box after a desync that was repaired | all | Never shown again in that match | Shown as before the desync; the time waited starts after the stop | A player who froze later was waited for without end |
| A player who leaves a running match through the menu | all | Read as a lost connection: held for a rejoin for 30 seconds while everybody waited | The others read that the player left and the seat is dropped at once | A player who left does not come back |
| Joiner's lobby before the host's first table | all | Could say "No maps found." or name a missing map without a name | "Waiting for the host." | The joiner knows no map yet |

## the computer plays on for a player who left a network game

Evidence grade: not measured (STA64's own rule, decided 2026-12-24; the originals let the players vote, read from data).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A player dropped from a network match (left through the menu, connection lost past the rejoin wait, dropped by the host, removed for a protocol violation) | all | The seat was closed; its ships and stations stayed on the map and took no orders | A computer player (the ordinary skirmish one, medium level, no handicap) plays on for the seat; the seat counts as a computer seat in every rule from the tick of the drop | Decided 2026-12-24 (#2563): nobody is eliminated for leaving |
| A dropped player who had already lost | all | The seat was closed | The same; no computer is started | Nothing is left to play |
| Network protocol | all | 123 | 124: a new command makes the seat a computer seat | Every peer must switch at the same tick, also in a replay and after a resync |
