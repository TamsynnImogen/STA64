# PR #NNNN: Shots fly to and draw at their rolled hit location

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet
Operations hooks and the Roots engine leave these routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| where a projectile flies | A2, FO | to the target's centre, and lands there | to the aim node of the location it rolled when it was made (the location list's node nearest the shooter's firing node, chosen once), and lands there | the engine sets that node as the ordnance's target point when it makes the shot |
| firing node for the aim and the facing blend (`weaponHardpoints#` with several names) | A2, FO | the list's first name | the list's node nearest the target, per shot | the engine fires each shot from the listed node nearest the target |
| `extraWeaponHardpoints` (and the stock fallback) for the aim and the facing blend | FO (key); A2, FO (fallback) | the first name only | the whole list (the first weapon slot's whole list without the key), node nearest the target | the hooks pass every listed name; the stock fallback is the first slot's whole list |
| reflected shot or beam | A2, FO | kept the location its shot rolled on the reflector and applied it to the shooter | rolls its location on its new target (INTERIM: without a facing share) | the engine rolls a reflected ordnance's location anew when the reflection makes it |
| drawing of two shots of one mount at one target in one frame | A2, FO | both drew to the later shot's location | each draws to its own location | drawing only: each shot's roll is paired with its own fire event |
