# PR #2972: Chat and the game's own lines are shown during a match

Evidence grade: read from the executables, static (which lines there are, their number, time, place, colour and font);
STA64's own where the table says so.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Chat during a match, the player's own sent lines included | all | shown nowhere since #1200 | top left | an online match needs it; the originals show it there |
| Event texts, flag lines, a lost planet to defend | all | hidden during a match since #1200 | in the same list | the originals write them there |
| Another player is out of the match | stock Armada II, in matches about flags or planets to defend (Fleet Operations follows once STA64 has those match types there); STA64's own profile always | hidden during a match since #1200 | in the same list | the originals write it in those match types only |
| A player left with derelicts alone, in a match about flags or planets to defend | stock Armada II (Fleet Operations likewise, once it has those match types) | "eliminated", and "back in the match" when a ship is crewed again (in the log) | neither; those match types have a rule of their own for who is out | as the originals |
| A player lost the connection, was removed, dropped out, rejoins or is back | all | hidden during a match; a panel names those the match waits for and those who dropped | also a line in the list, which says only that the player dropped out | the originals say that a player left; the other lines are STA64's own |
| Number of lines, time, place, distance, colour | per game | 6 lines, 12 seconds, the theme's place and colours | Armada I: 6 lines, the oldest goes at intervals, all green. Armada II family: 10 lines, each for its own time, chat in the player's colour, the rest green in stock Armada II and white in Fleet Operations | as the originals |
| `SCROLL_INTERVAL`, `DEFAULT_CHAT_TEXT_HEIGHT` | Armada I (`RTS_CFG.h`), Armada II family (`ART_CFG.h`) | not read | time and distance of the lines | as the originals |

Unchanged: every other notice and the centred notices stay hidden during a match, and menus show what they showed.
