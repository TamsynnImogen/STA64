# Gate sound ties, the build exit radius and the computer's stasis cast (static reads)

## Follow-ups

- [ ] Most-shields pick, ties: the original keeps the first enemy in its spatial-grid scan order among equal shields; STA64 takes the lowest id (close, not the same order).
- [ ] The original leaves enemies cloaked to the caster's team out of the threat, nearest and most-shields picks; check that STA64's assessed enemy list leaves them out too.
- [ ] `openSound` and `closeSound` stay `partial`: the tie rule is settled for the Armada II family, but Roots' audio culling of gate sounds is a bench question and Armada I's rule is not read; regrade per game once those are answered.
- [ ] `buildHardpoint`: Fleet Operations 3.x and Evolution stay `partial` until their build-exit routines are compared with stock (assumed the same).
