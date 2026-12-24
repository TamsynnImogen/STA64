# PR #2679: ships use special weapons that only do damage on their own

Evidence grade: read from the executables and the Roots and Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `damageBase`, `specialEnergyCost`: the score of a special that only does damage, in the automatic choice of computer players' ships and of a human player's ships on medium or high special-weapon autonomy | A2, FO3, FO4, Roots | no score, so no ship cast it on its own | base damage divided by the energy a shot costs; a shot that costs nothing beats every other special. A computer player's team casts at its interval; a human player's ships cast without it, on medium autonomy only with more than half of their special energy | ordnance without a score of its own takes the base ordnance score, and no hook changes it |
| team slot of two free specials (`specialEnergyCost = 0`) | A2, FO3, FO4, Roots | a wounded or attacking caster's score grew past the other's | they stay equal, so the first caster keeps the slot | the original's score is an infinity, which the multipliers leave as it is |
