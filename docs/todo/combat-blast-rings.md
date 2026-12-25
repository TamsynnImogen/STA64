# Explosion rings and registered hits (combat/blast-rings)

- [x] The time of the last enemy hit when the shooter is already gone. This line was wrong: the original asks a shot for its shooter, so a shot without one does not count; only an artillery round's ring carries a team and does (read from the executable and the hooks, static). (done: `SimEvent::enemy_hit`, combat/registered-hits; the ring in `alert.rs` is an accepted difference, docs/DIFFERENCES.md)
- [ ] Armada I says the under-attack line only for a hit by an enemy; the Armada II family for any attacker (read from the executables, static). STA64 has one rule for all games (`audio/voices.rs`), not compared for ordinary shots.
- [?] Armada I: that the ring which carries a team is the artillery round's is inferred from the code's shape. Bench: an artillery round beside an enemy ship on yellow alert; it should answer.
