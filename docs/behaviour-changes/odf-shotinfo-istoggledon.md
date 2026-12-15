# PR #NNNN: Hit events and weapons' starting toggle state follow each game (shotInfo, isToggledOn)

Evidence grade for every row: read from the executables and the Fleet Operations hooks, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `shotInfo` (ordnance) | all | not read: a hit triggered no event | a hit triggers the named event at the unit hit; heard when that unit is the local player's or the event is `Global` | every engine triggers the entry at the target after registering the hit |
| `isToggledOn` (replacement weapon) | FO3, FO4, Roots | not read: the special button starts dark | the special button is lit from the start | the hooks copy the key into the weapon's toggle state as they build it |
