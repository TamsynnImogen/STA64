# PR #2039: HUD keys follow each game (interface sprites, button colours, command list, trade labels, editor lists)

Evidence grade for every row: read from the executables and hooks, static (Fleet Operations derived where the
routine is the stock one unchanged). No row changes the simulation, a save, a replay or the content digest.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| GUI sprite lookup order | A1 | the race's `interfaceSprites` table won over the global GUI sprite file for a name both define | the global file wins, as in the Armada II family; `interfaceSpritesOverrideGlobal = 1` still puts the race first | Armada I loads the global file first and keeps the first definition of a name |
| `interfaceSpritesOverrideGlobal` after the race is gone | all | the last race's opt-in stayed on the skin when no local race remained | reset with the race's table | STA64 extension: no race, no opt-in |
| `colorNormal`, `colorMouseOver`, `colorPressed`, `colorDisabled`, `colorActive` in a command ODF | A2, FO3, FO4, Roots, Native | a command ODF's own colour tinted its button | no effect; the shared button ODF's set applies | every game reads one global set from the shared button ODF; no game reads a colour from a command ODF |
| build item and special weapon button colours | A2, FO3, FO4, Roots, Native | STA64's generic tint (special weapons: only the shared active colour) | the shared button ODF's state colours, like the command buttons | the one global set tints every standard button |
| `commandNames` | A2, FO3, FO4, Roots, Native | STA64 loaded a fixed set of command ODFs (attack, stop, rally, harvest, cancel build, colonize, transport, recrew) even where the list leaves them out, and showed their buttons | only the listed command ODFs load; a shared action whose command is not listed has no button; without a list STA64's own set stays | the Armada II family palette loads exactly the listed command ODFs |
| `displayTrade` label | A2, FO3, FO4, Roots | white text at the button's lower right corner | white, Default font, centred across the button, its foot a few pixels above the lower edge | the button's render draws the label centred and bottom-aligned |
| `showOnlyIfHasTech` | FO3 | not read: the special weapon's button showed greyed while its technology was missing | the button is hidden until the team has the technology | the 3.x hook replaces the palette's show test with the technology check for flagged weapons |
