# PR #0000: ODF: replace weapon key tail per game

Evidence grade: read from the Fleet Operations hooks (3.x, 4.0, Roots), static, with synthetic ODF regression tests. Armada I, stock Armada II and Native are unchanged.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `replacementInstantPlayer`, `replacementInstantAI`, `replacementInstantDerelict` | FO3, FO4, Roots | the owner's kind was fixed when the object appeared; a unit captured later or left without a side never fired | the triggers are tested every tick against the current owner; player and computer triggers stay off on a crewless derelict craft | the hooks test them every tick |
| `replacementInstantDelay` | FO3, FO4, Roots | counted from the moment the object appeared | counts only on ticks where a trigger holds (Roots: and the owner has the energy) | the hooks count it only then |
| `replacementInstantCycle` | FO4, Roots | scheduled from each activation, counting whatever the owner | the timer starts full with the object, counts only while a trigger holds and after the first activation, and in Roots through an energy wait | the 4.0 and Roots hooks build the timer with the weapon |
| `replacementInstantCycle` | FO3 | counted whatever the owner | counts only while a trigger holds | the 3.x hook counts only then |
| `specialEnergyCost` on instant activations | Roots | instant activations needed and spent no special energy | they wait for it and spend it | the Roots hook tests and spends it on every activation |
| `warpInSpeed` zero | Roots | no effect besides the warp-in speed | an activation short of energy destroys an owner with no live child (a real death) and does nothing otherwise | Roots hook |
| `replacementMaintainOrders` | FO3, FO4, Roots | the attack target, else the move target with the whole waypoint list | the one current command (move without queued waypoints, warp move, patrol, attack, attack on a point, guard, search and destroy, scout, mining, repair request); nothing for a stop | the hooks carry one recorded command |
| `replacementMaintainOrders` transport | FO4, Roots | not carried | a running transport starts again at its target on the new craft | the 4.0 and Roots hooks restart it |
| `isResearchedByYard` | FO3, Roots | a computer player could build such a pod at a research station | only at a yard, as already in FO4 | every hook routes it |
