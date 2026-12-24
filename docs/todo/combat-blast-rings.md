# Explosion rings and registered hits (combat/blast-rings)

- [ ] The time of the last enemy hit when the shooter is already gone: the original's shot carries its team, so the hit still counts (read from the executable, static); STA64 does not stamp it (`alert.rs`, `record_enemy_hits`). A computer player's and a mission's fleets do count such a hit. Belongs with the work on the last-hit time.
- [ ] Dying phase, Armada I: whether a hit that does no damage shortens the phase is not read; STA64 counts every hit there (`combat/dying.rs`, `harmless_hits_shorten`).
