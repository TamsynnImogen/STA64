# PR #2309: ODF: the last commanded special's beneficial flag

Evidence grade for every row: read from the executable and the three Fleet Operations
hooks, static (the Roots engine leaves these routines unchanged). Native and Armada I
are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `beneficial`, attack order after a beneficial commanded special | A2 (a player's craft), FO 3.x, FO 4 (every craft) | the craft closes on the ordered target and its regular weapons hold for it | out of reach, the best-scored enemy within scan range becomes its current target: it fires at it and closes on it (stands if it is in reach); with none it closes on the ordered target as before; until the next targeted commanded special that is not beneficial | the engine keeps the last commanded special's value and runs the same target test for an attack order |
| the same | Roots | closed on the ordered target, firing at other enemies in reach | closes on (or stands at) the best-scored enemy in scan range as above | same engine rule |
