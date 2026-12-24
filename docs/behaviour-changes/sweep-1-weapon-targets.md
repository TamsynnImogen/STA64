# PR #2561: validTargets: every weapon asks it under the Fleet Operations hooks

Evidence grade: read from the hooks and the executables, static (not seen on a bench).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `validTargets`, regular fire | Fo3, FleetOps4, Fo4 | not asked | a weapon fires only at an object whose own class has the full value (its row, else the base value); a craft ordered at another one closes in and does not fire | the hooks ask it for every weapon class in the engine's fire test (hooks and executable, static) |
| `validTargets`, ordered special | Fo3, FleetOps4, Fo4 | not asked | the order is taken and kept, no shot follows, nothing is spent; an engineering team does nothing | the engine takes the order and asks the table only before the shot (static) |
| `validTargets`, computer's special | Fo3, FleetOps4, Fo4 | not asked | a target the table leaves out is not picked | same test (static) |
| multi-target cannon | Fo3, FleetOps4, Fo4 | a candidate it cannot fire at took a place in the count | only candidates it can fire at count | the hook's own scan asks the fire test first (static) |
| `ordnancedefenseweapon` | Fo4 | ran as the stock point-defence laser | runs its own scan: `validTargets` and `hitChance` by the incoming ordnance, no second try after a miss, allies covered, `shotDelay` after each attempt; takes artillery rounds in flight too, unless its owner calls the firing side an ally: the round is gone, with no explosion and no damage; in reach at once, the earlier cell of the search grid goes first, then the older round. The shipped Roots data lists only artillery rounds, so there it no longer shoots torpedoes | the hook's own class (static); the measured reload rule belongs to the laser class and is unchanged |
| `validTargets`, regular artillery | Fo3, FleetOps4, Fo4 | not asked | asked for the craft it shoots at; an ordered place stays open | the same fire test (static) |
| tables with rows (`validTargets`, `hitChance`, `damageBase` and the like) | all | rows on the key's own line and rows without a number were dropped; of two rows with one name the last counted, except in `supplyClasses`, where the first did | both kinds count, no number is zero, and the last of one name counts | the engine's reader (executable, static; Armada I's not read) |
| `unibeam` damage and effects | Fo3, FleetOps4, Fo4 | on the tick it fires | when the beam's life ends | the hook class keeps the engine's beam update (static) |
| `regularWeaponDelay` on point defence | Fo4 | left out | grows the reload of a point defence that is not special | the engine adds it to every weapon that is not special; only Roots' point defence reads that reload (static) |
