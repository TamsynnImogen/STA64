# Attack patterns: ordered and from the buffer slots (fix/ship-buffer-patterns)

## Follow-ups

- [ ] Fleet Operations 3.x and 4.0: a ship with an ordered attack pattern flies in on a far target at combat speed and without warp, as in stock Armada II (read only, the same routine as stock, static; not measured; no difference with the data seen). STA64 closes in as without a pattern there. Measure before changing it (`movement/rules.rs`).
- [ ] Armada II family: a computer's ship at the hard level whose first weapon has a positive `impulseToHitModifier` is given the fly-by when it is created, which wins over the Roots slots (read from the executable, static; open whether its weapons exist by then). STA64 has no such rule.
- [ ] Roots: a ship with a regular `targetLocation` weapon stands and shoots in an attack instead of taking its slot's pattern (read from the executable, static). STA64 flies the pattern. No known content has such a ship.
- [ ] Fleet Operations fighters: Roots' hook sets the cloverleaf once, when the fighter starts, so an order or a formation can clear it (read from the hook, static). STA64 sets it again every update while the fighter has a carrier and removes any pattern while it has none (`fleet_ops4.rs`, `step_fighters`).
- [ ] Stock Armada II: a ship with an ordered attack pattern whose target its side cannot see still flies there at impulse speed in STA64, and at combat speed only once the target is seen (`steer_attackers`). How the original flies to an unseen target with a pattern is not measured.
