# Which special weapons STA64 does not know (docs/special-grade)

Rules read from the executables and the hooks, static, unless a line says otherwise.

## Follow-ups

- [ ] `[FO3 FO4]` `special`: a plain launcher or a Fleet Operations cannon with a damaging shot (Uni torpedo, Uni beam, phaser, pulse phaser, photon torpedo, cannon shot) gets no button, order or computer use (#2674).
- [ ] `[FO3 FO4]` The computer's score for Uni ordnance: boarding rate against the target's crew, or the number of enemies without boarding (#2674).
- [x] `[A2 FO3 FO4 Roots]` The computer never casts a special that only does damage; the original scores it by damage per energy (#2673).
- [ ] `[FO3 FO4]` `special`: a Fleet Operations cannon with an ultritium beam makes its object at the ordered place (done: specials/effect-object-launch); with `usePrimaryTarget = 0` the original picks its own targets, which STA64 does not (#2573).
- [x] `[Roots]` `special`: an area missile with a holo-emitter ordnance is unknown. The launcher searches around itself and ignores the unit that was clicked, and it pays before the search (#2574).
- [x] `[A2 FO3 FO4 Roots]` The computer has no score for the hologram emitter, on either area launcher: none below three assessed enemies, otherwise a tenth of their summed `attackPower` plus a random part up to a half (#2574).
- [x] `[Roots]` `special`: an area missile with an energy converter, on an effect object only (#2573). (done: specials/effect-object-launch)
- [ ] `[A2 FO4]` `special`: a plain cannon with a cannon shot is unknown to STA64 as well; what these weapons do was not looked at.
