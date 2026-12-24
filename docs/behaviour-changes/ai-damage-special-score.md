# PR #2679: computer players use special weapons that only do damage

Evidence grade: read from the executables and the Roots and Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `damageBase`, `specialEnergyCost`: the computer's score of a special that only does damage | A2, FO3, FO4, Roots | no score, so a computer player never cast it | base damage divided by the energy a shot costs; a shot that costs nothing beats every other special | ordnance without a score of its own takes the base ordnance score, and no hook changes it |
