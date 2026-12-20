# PR #2247: Combat: the invalid-target mark (forceInvalidateTarget, lodShift) per game

Evidence grade: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `forceInvalidateTarget` (ordnance), regular fire | Sta2Classic, Fo3, FleetOps4, Fo4 | a side fired its regular weapons at a unit its own beam held or its own ordnance hit | the side holds regular fire at the marked unit, its attack order's target included, except on the update of a new order naming it | the engine's regular fire refuses a target marked for the firer's side before it tests the ordered target |
| `forceInvalidateTarget`, automatic picks | Sta2Classic, Fo3, FleetOps4, Fo4 | opportunity fire, an idle craft's own pick, an attack without a target and a guard could pick the marked unit | they pass it over | the engine's valid-target test rejects a unit marked for the picker's side |
| `forceInvalidateTarget` with `switchToAttack`, commanded special | Sta2Classic, Fo3, FleetOps4, Fo4 | the attack without a target that follows the cast could take the special's target | it takes another enemy, or none | the cast marks its target for the caster's side before the follow-up order |
| `ignoreValidAsTarget`, automatic specials | Sta2Classic (the profile STA64 runs automatic specials in) | every enemy was a candidate | a marked enemy is left out unless the weapon sets the key | the computer's special-weapon choice reads the marked-free picks unless the weapon ignores the mark |
| `lodShift` (ordnance) | Fo4 | the key was not read | a computer player's ordnance with the key does not mark a target with more crew than the value; a hit on a craft or station whose shields are below the weapon's `damageBase` row for it is multiplied by the value | the Roots engine's mark gate and damage hook read the key |
| holding and tractor beams, yellow-alert opportunity window | Sta2Classic, Fo3, FleetOps4, Fo4 | a held or towed unit counted as hit by an enemy only when ordnance struck it | every update the beam holds it counts as an enemy hit, so its opportunity window at yellow alert follows the hold | the engine's holding and tractor beams register a hit on their target every update |
| holding and tractor beams, automatic specials' under-attack test | Sta2Classic (the profile STA64 runs automatic specials in) | a held or towed unit was under attack only when ordnance struck it | it is under attack while the beam holds it | as above |
| holding and tractor beams, Roots keep window | Fo4 | (new with the mark) | the window since the last enemy hit runs from the hold's last update | as above |
| attack without a target, only marked enemies in reach | Sta2Classic, Fo3, FleetOps4, Fo4 | (new with the mark) | the order is kept and takes the enemy once the mark is gone; a search and destroy passes the enemy over and roams on | the engine keeps the attack command and picks again every update; its hunt skips marked enemies |
