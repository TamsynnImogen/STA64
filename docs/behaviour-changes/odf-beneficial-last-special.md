# PR #2309: ODF: the last commanded special's beneficial flag

Evidence grade for every row: read from the executable and the three Fleet Operations
hooks, static (the Roots engine leaves these routines unchanged). Native and Armada I
are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `beneficial`, attack order after a beneficial commanded special | A2 (a player's craft), FO 3.x, FO 4 (every craft) | the regular weapons hold for the ordered target while it is out of reach | they fire at the ordered target only while they can reach it, else at the enemy an idle craft picks, until the next commanded special that is not beneficial | the engine keeps the last commanded special's value and runs the same target test for an attack order |
| the same | Roots | fired at other enemies in reach already | unchanged in what it fires at; the flag is kept and saved | Roots's own fallback gives the same pick |
