# PR #2175: Roots keys: aura tag skips and objects below the grid, as in the original

Evidence grade for every row: read from the executable, static.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `avoidanceClass` tags on the weapon enhancer and sensor scrambler auras | Roots (Fo4) | every allied craft in range got both auras | allied craft carrying the enhancer's two tag values skip the weapon aura, those carrying the scrambler's two skip the sensor aura | the Roots aura routines test the class value |
| `moveBelowCombatArea` / `distanceBelowGrid` placement | Armada II, FO 3.x, FO 4, Roots | every object kept the height it was given | a class with the flag true (default: black hole class only) is placed at y = minus `distanceBelowGrid`; the black hole's pull gains a downward part and is weaker at its centre | the object creation step overwrites the height |
| positive `distanceBelowGrid` without the flag | all | no effect | no effect (guard: Roots uses it as an AI tag) | only the flag sinks |
