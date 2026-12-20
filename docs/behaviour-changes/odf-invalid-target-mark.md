# PR #2247: Combat: the invalid-target mark (forceInvalidateTarget, lodShift) per game

Evidence grade: read from the executables, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `forceInvalidateTarget` (ordnance), regular fire | Sta2Classic, Fo3, FleetOps4, Fo4 | a side fired its regular weapons at a unit its own beam held or its own ordnance hit | the side holds regular fire at the marked unit, its attack order's target included, except on the update of a new order naming it | the engine's regular fire refuses a target marked for the firer's side before it tests the ordered target |
| `forceInvalidateTarget`, automatic picks | Sta2Classic, Fo3, FleetOps4, Fo4 | opportunity fire, an idle craft's own pick, an attack without a target and a guard could pick the marked unit | they pass it over | the engine's valid-target test rejects a unit marked for the picker's side |
| `forceInvalidateTarget` with `switchToAttack`, commanded special | Sta2Classic, Fo3, FleetOps4, Fo4 | the attack without a target that follows the cast could take the special's target | it takes another enemy, or none | the cast marks its target for the caster's side before the follow-up order |
| `ignoreValidAsTarget`, automatic specials | Sta2Classic (the profile STA64 runs automatic specials in) | every enemy was a candidate | a marked enemy is left out unless the weapon sets the key | the computer's special-weapon choice reads the marked-free picks unless the weapon ignores the mark |
