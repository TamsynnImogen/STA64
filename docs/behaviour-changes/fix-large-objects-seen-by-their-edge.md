# PR #2878: Large objects are seen by their edge

Evidence grade: read from the executable, static; the engines of the Fleet Operations games and Roots, and their hooks,
leave the rule as Armada II has it. Large: a class radius (the largest shield half axis plus `shieldPad`) of more than a
64th of the map's longer side; Native, which has no class radius, takes the radius ships collide by.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Who sees a large object, and so who may select, attack or automatically target it | Sta2Classic, Fo3, FleetOps4, Fo4, Native | the side that has its middle in sensor range | the side that has any part of its circle in sensor range; a cloaked one still by its middle | the original asks every map square under the circle |
| A regular weapon with `targetLocation` against a target whose middle is out of sight | Sta2Classic, Fo3, FleetOps4, Fo4, Native | could not arise | holds its fire | it fires at the ground under the middle |
| Whether a siege fleet of the computer player or a mission sends a spotter to its target | Sta2Classic, Fo3, FleetOps4, Fo4 | when it does not see the target | when the ground under the target's middle is out of its sight | the original asks that spot, which artillery fires at |
| Planets out of sight, and all units with the fog lifted: which counts as large | Sta2Classic, Fo3, FleetOps4, Fo4, Native | the radius ships collide by | the class radius | as above |
| The same | Sta1Classic | a large one by any part of its circle | every one by its middle | Armada I has no such rule |
| The last-seen copy of a large station | Sta2Classic, Fo3, FleetOps4, Fo4 | appears when its middle goes out of sight | appears when the whole of it does; goes, as before, when its middle comes into sight | as the original |
