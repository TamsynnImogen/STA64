# PR #2403: ODF: buttonSlot places special-weapon buttons as the original

Evidence grade: read from the executable and the hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `special` on a special weapon | Stock A2, FO 3.x, FO 4, Roots | Every weapon STA64 counts as a special took a place in its craft's special-weapon list and could get a palette button. | A weapon without `special` set (absent or 0) takes no place and has no button; it does not block a place for later weapons. No shipped unit loses a button (its weapons without the flag already had none); only mods with such weapons are affected. | The engine builds the list only from weapons with the flag set. |
