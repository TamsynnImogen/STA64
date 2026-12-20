# PR #2241: ODF: construction rig and map-object defaults per game

Evidence grade for every row: read from the executable, static (stock Armada II; the Fleet Operations builds and
Roots run the same routines unchanged).

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| `numberOfWorkerBees` absent on a construction rig | A1, A2, FO, Roots | no bees | the engine's own count | the rig class reads the key with a default |
| `timeUntilTakeoff`, `timeUntilClosure` absent on a construction rig | A1, A2, FO, Roots | STA64's own default | the engine's own default | the rig class reads the keys with a default |
| bee keys on a class other than the construction rig (evolver, shipyard) | A1, A2, FO, Roots | bees drawn when the ODF set a count | no bees | only the rig class reads the keys |
| `buildAnimation` on a starbase | A2, FO, Roots | ignored | the model follows the starbase's building as a shipyard's does | the starbase's update runs the shipyard's |
| `buildAnimation` yard after a build | A2, FO, Roots (A1 and Native unchanged) | opened as soon as the build ended | holds where it is until the craft it built has left its build output | the shipyard update keeps the flag while the output queue holds a craft |
| `buildAnimation` change of direction | A2, FO, Roots (A1 and Native unchanged) | moved on from the pose it had | restarts from its own end (forward from the first key, back from the last) | each change triggers the animation again |
| `fieldRadius` absent | A2, FO, Roots | STA64's own radius | the engine's own radius | the field class reads the key with a default |
| `fieldRadius` zero or negative | A2, FO, Roots | STA64's own radius | zero (an authored zero is kept, a negative value read as zero) | the engine keeps an authored value |
| `atmosphereTint` light | A2, FO, Roots (Stock look) | the shell's light capped, then tinted | tinted, then capped | the tint scales the shell material's colours before the lit colour is clamped |
| `atmosphereTint` on a planet without ground | A2, FO, Roots (Stock look) | the sim's race and population at once | the drawn race and population, eased as on a planet with ground | the planet eases them whatever it draws |
