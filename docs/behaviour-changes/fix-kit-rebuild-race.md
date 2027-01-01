# PR #2997: a failed command no longer closes the game

Evidence grade: not measured (STA64's own program behaviour; no rule of the originals changes).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| a queued command that fails in the running game (in practice: a command for an entity another system removed in the same frame) | all | the program ended with a panic | in a player's session the error is written to the log, once per kind of failure (the command and the error, whatever the entity), and the game goes on; panics and errors that systems return end the program as before, and automated runs (`STA64_AUTOMATED=1`, scripted playtests, frames, footage) still end on a failed command | one stale command is no reason to end a match |
| focus ring and dropdown art of a widget whose screen is redrawn in the same frame | all | the paint command failed on the removed widget and ended the program | nothing is painted for the removed widget; the redrawn one is painted as usual | the widget kit does not own the screens it paints |
| order of the multiplayer room, campaign, in-game menu and save menu redraws and the widget kit | all | not ordered: the kit could handle a screen's old widgets in the frame of the redraw | the redraw comes first, the kit handles the new widgets in the same frame | as the other front-end screens already did |
