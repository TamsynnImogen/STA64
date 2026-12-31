# PR #0000: the host can drop a player the game waits for; a match nobody repairs ends

Evidence grade: not measured (STA64's own network layer; the originals' drop box is read from the executable, static, and only its idea is followed).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| A player whose game is frozen while the connection stays up | all | Waited for without end | After 10 seconds the host can drop the player from the waiting box; the others see the box without the button | Nobody should wait without end (#2590); no vote, decided 2026-12-24 |
| A player whose connection is lost | all | Held for a rejoin for 30 seconds, then dropped | The same, and after 10 seconds of waiting the host can end the wait at once | One box for both cases |
| A match stopped by a desync that is not repaired | all | Stayed stopped until every player left by hand | Ends with the reason and the report's path after the repair wait (60 seconds): on a player who waits for the host, and on the host when no repair is under way | A stopped match had no way on |
| Joiner's lobby before the host's first table | all | Could say "No maps found." or name a missing map without a name | "Waiting for the host." | The joiner knows no map yet |
