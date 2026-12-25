# Explosion rings and registered hits (combat/blast-rings)

- [ ] The time of the last enemy hit when the shooter is already gone: the original's shot carries its team, so the hit still counts (read from the executable, static); STA64 does not stamp it (`alert.rs`, `record_enemy_hits`). A computer player's and a mission's fleets do count such a hit. Belongs with the work on the last-hit time.
- [ ] Armada I says the under-attack line only for a hit by an enemy; the Armada II family for any attacker (read from the executables, static). STA64 has one rule for all games (`audio/voices.rs`), not compared for ordinary shots.
- [?] Armada I: that the ring which carries a team is the artillery round's is inferred from the code's shape. Bench: an artillery round beside an enemy ship on yellow alert; it should answer.
