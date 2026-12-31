# PR #2958: Fleet Operations 3.x runs its point defence on energy, with the hook's own ordnance defence

Evidence grade: read from the hooks and the executable, static: the whole ordnance defence class of 3.x and of Fleet Operations 4, with the engine routines both call; not measured.

For a player: in Fleet Operations 3 the point defence is now a switch. It starts off, and while it is on it uses special energy. Before, it was always on and cost nothing.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| an ordnance defence (`ordnancedefenseweapon`) and a point defence laser without `special` | Fo3 | always on and free, without a button | off until switched on by its button; costs `specialEnergyCost` a second and goes off when the energy runs out | the class is the one of Fleet Operations 4; the laser is the stock one |
| who else switches it on | Fo3 | nobody had to | a laser without `special`: nobody. An ordnance defence: nobody either, neither a computer player nor the ship's own choice of specials, as already in Fleet Operations 4 | the class's own score asks for a target, which such a weapon does not need |
| ordnance defence, how many shots | Fo3 | one, then `shotDelay` | all it can reach at once | same |
| ordnance defence, which shots | Fo3 | hostile torpedoes aimed at its own craft | torpedoes aimed at its craft or an ally that `validTargets` allows, without those of `beneficial = 1` weapons; `hitChance` decides, and a missed one is not tried again | same |
| other specials of that ship | Fo3 | chosen by the ship itself or a computer player as usual | while an ordnance defence with `special = 1` is switched on, none is chosen automatically; orders work as before | the rule for any special in use, as already in Fleet Operations 4 |
| match check between players | Fo3 | `ordName` did not count | a difference in `ordName` alone counts as different content | the ordnance defence looks shots up by that name |
| point defence laser without `special`, shots | Fo3 | one aimed at its own craft, then `shotDelay` | every one aimed at its own side | the stock routine |
