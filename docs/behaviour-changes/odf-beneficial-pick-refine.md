# PR #PRNUM: ODF: the beneficial flag's pick: alert gates, the valid ordered target, captures

Evidence grade for every row: read from the executable and the three Fleet Operations
hooks, static (the Roots engine leaves these routines unchanged). Native and Armada I
are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `beneficial`, attack order after a beneficial special, at green alert | A2 (a player's craft), FO 3.x, FO 4, Roots | the best-scored other enemy became the target: fired at and approached | no target: the craft fires at nothing and keeps closing on its ordered target | the engine's pick returns none at green before it looks at the ordered target |
| the same, at yellow alert | the same | the pick was fired at whatever the alert | the pick is still approached but fired at only while opportunity fire is allowed | the alert gate of the engine's fire code |
| the same, ordered target in reach | the same | kept whenever it was within weapons' reach | kept only while it is also seen, an enemy, not marked invalid and not behind a planet | the engine's valid-target test |
| the same, the assessment's pick | the same | the ordered target was left out of the candidates, other enemies behind a planet were skipped, reach measured on the map plane | the ordered target can be the pick (then the craft closes on it as without the flag), the planet test is skipped, reach measured in three dimensions | the engine's combat assessment |
