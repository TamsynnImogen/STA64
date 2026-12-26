# PR #2886: Weapon pictures of the selected ship show the weapon's name with its description

Fleet Operations 3.x, Fleet Operations 4 and Roots only; the other games have no weapon pictures.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| tooltip of a weapon picture, short delay | FO3, FO4, Roots | the weapon's `tooltip` | nothing | the pictures set no short text (read from the hooks, static) |
| tooltip of a weapon picture, verbose delay | FO3, FO4, Roots | the `verboseTooltip` alone: the name was gone | the name, the string table's separator and the `verboseTooltip` in one box | the hooks join the two (read from the hooks, static; Roots measured) |
| name of a weapon without `tooltip`, there and on the effect bar | FO3, FO4, Roots | the ODF file name | its `wpnName` | the hooks fall back to it (read from the hooks, static) |
